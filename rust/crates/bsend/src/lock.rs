//! 跨进程运行锁：同一个 dataDir 只允许一个长写任务（跑一轮 / 自动发种）在跑。
//!
//! 为什么需要：日限额是「读审计 → 判定 → 发布 → 追加审计」，两个进程（计划任务 CLI +
//! 开着的 GUI）会各自读到同样的 posted_today，把额度用超；coverage.json 并发写则是
//! 后写覆盖先写，丢格子结论。
//!
//! 实现用 `create_new` 独占创建锁文件（跨平台、无额外依赖）；Drop 删除。
//! 进程崩溃会留下陈旧锁：超过 `STALE_SECS` 视为陈旧，自动接管（PT 运营是低频任务，
//! 2 小时足够覆盖最长的校验等待）。

use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{bail, Context as _, Result};

use crate::config::Config;

/// 陈旧锁判定：锁文件超过该时长未更新即视为进程已崩溃
const STALE_SECS: u64 = 2 * 3600;

/// 持锁期间每隔这么久刷新一次锁文件时间，避免超过 `STALE_SECS` 的长任务被当成崩溃残留
const HEARTBEAT_SECS: u64 = 60;

#[derive(Debug)]
pub struct RunLock {
    guard: Arc<LockGuard>,
    stop: Option<mpsc::Sender<()>>,
    heartbeat: Option<JoinHandle<()>>,
}

/// 可共享给 worker 的锁凭据。心跳发现 token 丢失后，主任务和 worker 都会 fail-closed。
#[derive(Debug, Clone)]
pub struct LockGuard {
    path: PathBuf,
    token: String,
    lost: Arc<AtomicBool>,
}

impl LockGuard {
    pub fn ensure_owned(&self) -> Result<()> {
        if self.lost.load(Ordering::SeqCst) || !lock_has_token(&self.path, &self.token) {
            self.lost.store(true, Ordering::SeqCst);
            bail!(
                "已失去运行锁（{}）：token 不再属于当前任务，停止后续下载器/站点操作和索引写入",
                self.path.display()
            );
        }
        Ok(())
    }
}

// 同一进程可能同时有多个任务曾持有同一把锁（例如测试或旧任务失锁后接管）。
// 保存时要求所有仍存活的凭据都归自己所有，避免新凭据替旧任务“洗白”。
static ACTIVE_GUARDS: LazyLock<Mutex<HashMap<PathBuf, Vec<Arc<LockGuard>>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn register_guard(guard: &Arc<LockGuard>) {
    let mut active = ACTIVE_GUARDS.lock().unwrap_or_else(|e| e.into_inner());
    active
        .entry(guard.path.clone())
        .or_default()
        .push(Arc::clone(guard));
}

fn unregister_guard(guard: &Arc<LockGuard>) {
    let mut active = ACTIVE_GUARDS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(guards) = active.get_mut(&guard.path) {
        guards.retain(|registered| !Arc::ptr_eq(registered, guard));
        if guards.is_empty() {
            active.remove(&guard.path);
        }
    }
}

pub(crate) fn ensure_config_lock_owned(cfg: &Config) -> Result<()> {
    let path = cfg.coverage_state_path();
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    ensure_state_lock_owned(dir)
}

/// 当前进程若正持有该目录的 state 锁，保存前复核所有凭据；没有锁的纯内存/测试路径放行。
pub(crate) fn ensure_state_lock_owned(dir: &Path) -> Result<()> {
    let path = dir.join("bsend-state.lock");
    let guards = {
        let active = ACTIVE_GUARDS.lock().unwrap_or_else(|e| e.into_inner());
        active.get(&path).cloned().unwrap_or_default()
    };
    for guard in guards {
        guard.ensure_owned()?;
    }
    Ok(())
}

/// 覆盖记录（coverage.json）专用锁：所有会写它的命令共用 `state` 这把锁，
/// 和自动发种、扫描、回访、补挂互斥，避免后结束的进程用启动时快照覆盖先写结论。
///
/// 这是一个独立的凭据类型：必须先拿它，再读 `coverage.json`，再交给
/// `coverage::run_round_locked`。这样“读文件”和“写文件”都在锁内。
#[derive(Debug)]
pub struct CoverageLock {
    inner: RunLock,
}

impl CoverageLock {
    pub fn path(&self) -> &Path {
        self.inner.path()
    }

    pub fn ensure_owned(&self) -> Result<()> {
        self.inner.ensure_owned()
    }

    pub fn guard(&self) -> LockGuard {
        self.inner.guard()
    }
}

pub fn coverage_lock(cfg: &Config) -> Result<CoverageLock> {
    let path = cfg.coverage_state_path();
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let lock = RunLock::acquire(dir, "state")?;
    // CLI/GUI 的扫描与回访都先取这把锁再连下载器；在这里验证账本，
    // 才能保证坏账本在 qB/站点请求之前被拦截。
    crate::index::ContentIndex::load(&path).ensure_loaded()?;
    Ok(CoverageLock { inner: lock })
}

impl RunLock {
    /// 取锁。`name` 用固定词（如 `state`），同一 dataDir 下同名互斥。
    /// 拿不到时给出**可操作**的错误：谁在跑、锁在哪、确认无进程后怎么清。
    pub fn acquire(dir: &Path, name: &str) -> Result<Self> {
        Self::acquire_with_heartbeat(dir, name, Duration::from_secs(HEARTBEAT_SECS))
    }

    fn acquire_with_heartbeat(dir: &Path, name: &str, heartbeat_every: Duration) -> Result<Self> {
        Self::acquire_with_heartbeat_and_writer(dir, name, heartbeat_every, write_lock_token)
    }

    fn acquire_with_heartbeat_and_writer(
        dir: &Path,
        name: &str,
        heartbeat_every: Duration,
        mut writer: impl FnMut(&mut std::fs::File, &str) -> std::io::Result<()>,
    ) -> Result<Self> {
        std::fs::create_dir_all(dir).ok();
        let path = dir.join(format!("bsend-{name}.lock"));
        for attempt in 0..2 {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut f) => {
                    let token = new_token();
                    if let Err(error) = writer(&mut f, &token) {
                        drop(f);
                        let _ = std::fs::remove_file(&path);
                        return Err(error).with_context(|| {
                            format!(
                                "写入运行锁 token 失败，已删除新建锁文件：{}",
                                path.display()
                            )
                        });
                    }
                    drop(f);
                    let guard = Arc::new(LockGuard {
                        path: path.clone(),
                        token,
                        lost: Arc::new(AtomicBool::new(false)),
                    });
                    register_guard(&guard);
                    let (stop, rx) = mpsc::channel();
                    let hb_guard = Arc::clone(&guard);
                    let heartbeat = std::thread::spawn(move || loop {
                        match rx.recv_timeout(heartbeat_every) {
                            Err(RecvTimeoutError::Timeout) => {
                                match touch_owned(&hb_guard.path, &hb_guard.token) {
                                    Ok(TouchOutcome::Refreshed | TouchOutcome::GuardBusy) => {}
                                    Ok(TouchOutcome::Lost) | Err(_) => {
                                        hb_guard.lost.store(true, Ordering::SeqCst);
                                        return;
                                    }
                                }
                            }
                            // Drop 主动断开，或发送端异常结束
                            _ => return,
                        }
                    });
                    return Ok(Self {
                        guard,
                        stop: Some(stop),
                        heartbeat: Some(heartbeat),
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if attempt == 0 && is_stale(&path) {
                        // 陈旧锁：先原子改名，再重试创建。两个进程同时看到同一把
                        // 陈旧锁时，只有一个能改名成功，另一个会看到缺失或新锁，
                        // 不会把对方刚创建的新锁删掉。
                        take_over_stale(&path)?;
                        continue;
                    }
                    // 并发接管的空档里文件可能已经被别人移走，给下一次创建机会。
                    if attempt == 0 && !path.exists() {
                        continue;
                    }
                    let holder = std::fs::read_to_string(&path)
                        .ok()
                        .and_then(|s| {
                            s.lines()
                                .map(str::trim)
                                .find(|l| !l.is_empty())
                                .map(str::to_string)
                        })
                        .map(|s| format!("，持有者 {s}"))
                        .unwrap_or_default();
                    bail!(
                        "已有长任务在跑（锁文件 {}{}）。若确认没有 bsend/GUI 进程，删除该文件后重试",
                        path.display(),
                        holder
                    );
                }
                Err(e) => {
                    return Err(e).with_context(|| format!("创建运行锁失败：{}", path.display()))
                }
            }
        }
        bail!("拿不到运行锁：{}", path.display())
    }

    pub fn path(&self) -> &Path {
        &self.guard.path
    }

    pub fn ensure_owned(&self) -> Result<()> {
        self.guard.ensure_owned()
    }

    pub fn guard(&self) -> LockGuard {
        self.guard.as_ref().clone()
    }
}

impl Drop for RunLock {
    fn drop(&mut self) {
        // 先断开心跳线程再删文件，避免它在线程结束前把时间又刷回来
        drop(self.stop.take());
        if let Some(h) = self.heartbeat.take() {
            let _ = h.join();
        }
        // 释放也要和接管共用边车锁，否则“确认属于自己 → 删除”之间可能插入一次
        // 接管和新建，旧持有者就会删掉新锁。拿不到边车时宁可留陈旧锁，也不能冒险删。
        if let Ok(Some(_guard)) = try_mutation_guard(self.path()) {
            if lock_has_token(self.path(), &self.guard.token) {
                let _ = std::fs::remove_file(self.path());
            }
        }
        unregister_guard(&self.guard);
    }
}

fn lock_has_token(path: &Path, token: &str) -> bool {
    let Ok(content) = std::fs::read_to_string(path) else {
        return false;
    };
    let want = format!("token={token}");
    content.lines().any(|line| line.trim() == want)
}

fn write_lock_token(file: &mut std::fs::File, token: &str) -> std::io::Result<()> {
    writeln!(file, "pid={}\ntoken={}", std::process::id(), token)?;
    file.flush()
}

fn new_token() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}-{nanos}", std::process::id())
}

enum TouchOutcome {
    Refreshed,
    GuardBusy,
    Lost,
}

/// 只有锁文件仍属于当前 token 时才刷新。token 检查和时间刷新放在同一个边车
/// 临界区里，避免旧持有者在接管者换锁后按路径把新锁续命。
fn touch_owned(path: &Path, token: &str) -> std::io::Result<TouchOutcome> {
    let _guard = match try_mutation_guard(path) {
        Ok(Some(guard)) => guard,
        Ok(None) => {
            // 边车正被释放/接管占用：这一轮不刷新，下一轮再试，不能因此停掉心跳。
            return Ok(TouchOutcome::GuardBusy);
        }
        Err(error) => return Err(error),
    };
    if !lock_has_token(path, token) {
        return Ok(TouchOutcome::Lost);
    }
    let file = std::fs::OpenOptions::new().append(true).open(path)?;
    file.set_modified(SystemTime::now())?;
    Ok(TouchOutcome::Refreshed)
}

fn is_stale(path: &Path) -> bool {
    is_stale_with_liveness(path, process_is_alive)
}

/// 锁是否可接管：超过 `STALE_SECS` 没刷新，或锁里记录的进程已经不存在。
///
/// 只看 mtime 会把崩溃后 2 小时内的锁都当成“有人正在跑”，用户只能手动删锁；
/// 因此在锁还没到时间阈值时，再核对一次 `pid=` 是否仍活着。进程号可能被复用，
/// 所以“活着”时仍然保守地视为不可接管，宁可等满 2 小时。
fn is_stale_with_liveness(path: &Path, alive: impl Fn(u32) -> bool) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    let old = SystemTime::now()
        .duration_since(modified)
        .map(|d| d > Duration::from_secs(STALE_SECS))
        .unwrap_or(false);
    if old {
        return true;
    }
    match lock_owner_pid(path) {
        Some(pid) if pid != std::process::id() && pid > 0 => !alive(pid),
        _ => false,
    }
}

fn lock_owner_pid(path: &Path) -> Option<u32> {
    let content = std::fs::read_to_string(path).ok()?;
    content.lines().find_map(|line| {
        line.trim()
            .strip_prefix("pid=")
            .and_then(|value| value.trim().parse().ok())
    })
}

#[cfg(windows)]
fn process_is_alive(pid: u32) -> bool {
    // tasklist 在所有受支持的 Windows 上都存在；查询失败时按“还活着”处理，
    // 避免因为一次系统调用失败误抢别人的锁。
    let Ok(output) = std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH", "/FO", "CSV"])
        .output()
    else {
        return true;
    };
    if !output.status.success() {
        return true;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines()
        .any(|line| line.contains(&format!("\"{pid}\"")))
}

#[cfg(target_os = "linux")]
fn process_is_alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

#[cfg(all(unix, not(target_os = "linux")))]
fn process_is_alive(_pid: u32) -> bool {
    // macOS 没有 /proc；没有额外依赖时宁可按“还活着”处理，仍由 2 小时阈值兜底。
    true
}

#[cfg(not(any(windows, unix)))]
fn process_is_alive(_pid: u32) -> bool {
    true
}

/// 把陈旧锁原子改名到唯一名字，再删除改名后的文件。改名是抢占点：
/// 同一把陈旧锁只有一个进程能改名成功，其他进程不会碰到新锁。
///
/// 但“看到陈旧 → 改名”不是原子的：A 改名并建好新锁后，B 仍可能拿着刚才的
/// 判断去改名，把 A 的新锁抢走。这里再加一把 `.takeover` 边车锁，把接管、释放和
/// 心跳刷新串行化；只有拿到边车锁的进程才能动主锁。
fn take_over_stale(path: &Path) -> std::io::Result<()> {
    let _guard = match try_mutation_guard(path) {
        Ok(Some(guard)) => guard,
        Ok(None) => {
            let sidecar = mutation_guard_path(path);
            return Err(std::io::Error::new(
                std::io::ErrorKind::WouldBlock,
                format!(
                    "运行锁变更边车已存在：{}；请人工确认没有 bsend/GUI 进程后删除该边车，再重试",
                    sidecar.display()
                ),
            ));
        }
        Err(error) => return Err(error),
    };
    // 拿到边车锁后再确认一次：可能别的进程已经接管并建好了新锁。
    if !is_stale(path) {
        return Ok(());
    }
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("bsend-state.lock");
    let stale = path.with_file_name(format!("{name}.stale-{}", new_token()));
    let original = std::fs::read(path)?;
    std::fs::rename(path, &stale)?;
    // 只删改名后内容仍与刚读到的旧锁完全一致的唯一文件；不按路径盲删边车或新锁。
    if std::fs::read(&stale).is_ok_and(|content| content == original) {
        let _ = std::fs::remove_file(&stale);
    }
    Ok(())
}

fn mutation_guard_path(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("bsend-state.lock");
    path.with_file_name(format!("{name}.takeover"))
}

/// 非阻塞获取边车锁。边车存在就失败关闭，过期也不自动删除：
/// 单凭 mtime 无法证明持有者已退出，盲删会与真正持有者竞态。token 写入失败会清理
/// 本次新建的边车并返回错误，避免留下永久锁死。
fn try_mutation_guard(path: &Path) -> std::io::Result<Option<MutationGuard>> {
    try_mutation_guard_with_writer(path, write_lock_token)
}

fn try_mutation_guard_with_writer(
    path: &Path,
    writer: impl FnOnce(&mut std::fs::File, &str) -> std::io::Result<()>,
) -> std::io::Result<Option<MutationGuard>> {
    let guard_path = mutation_guard_path(path);
    let mut file = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&guard_path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => return Ok(None),
        Err(error) => return Err(error),
    };
    let token = new_token();
    if let Err(error) = writer(&mut file, &token) {
        drop(file);
        let _ = std::fs::remove_file(&guard_path);
        return Err(std::io::Error::new(
            error.kind(),
            format!(
                "写入运行锁变更边车 token 失败，已删除新建边车：{}：{error}",
                guard_path.display()
            ),
        ));
    }
    drop(file);
    Ok(Some(MutationGuard {
        path: guard_path,
        token,
    }))
}

/// 主锁变更边车锁的 RAII 清理；只删自己创建的边车，避免误删别人的锁。
struct MutationGuard {
    path: PathBuf,
    token: String,
}

impl Drop for MutationGuard {
    fn drop(&mut self) {
        if lock_has_token(&self.path, &self.token) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("bsend-lock-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn fail_after_partial_token(file: &mut std::fs::File, _token: &str) -> std::io::Result<()> {
        use std::io::Write as _;
        writeln!(file, "pid=partial")?;
        Err(std::io::Error::other("injected token write failure"))
    }

    #[test]
    fn mutation_guard_write_failure_removes_new_sidecar() {
        let d = dir("sidecar-write-failure");
        let path = d.join("bsend-state.lock");
        std::fs::write(&path, "pid=1\ntoken=owner\n").unwrap();
        let sidecar = mutation_guard_path(&path);

        let error = try_mutation_guard_with_writer(&path, fail_after_partial_token)
            .err()
            .expect("写入失败必须返回错误");
        assert!(format!("{error}").contains("injected token write failure"));
        assert!(!sidecar.exists(), "写失败不能留下永久边车锁");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "pid=1\ntoken=owner\n"
        );
        assert!(
            try_mutation_guard(&path).unwrap().is_some(),
            "之后必须能重新取边车锁"
        );
    }

    #[test]
    fn main_lock_token_write_failure_closes_and_removes_new_lock() {
        let d = dir("main-write-failure");
        let path = d.join("bsend-state.lock");
        let error = RunLock::acquire_with_heartbeat_and_writer(
            &d,
            "state",
            Duration::from_secs(60),
            fail_after_partial_token,
        )
        .unwrap_err();
        assert!(format!("{error:#}").contains("injected token write failure"));
        assert!(!path.exists(), "主锁 token 写失败必须删掉本次新建文件");
        let lock = RunLock::acquire(&d, "state").unwrap();
        lock.ensure_owned().unwrap();
    }

    #[test]
    fn second_acquire_fails_until_drop() {
        let d = dir("exclusive");
        let first = RunLock::acquire(&d, "state").unwrap();
        let err = RunLock::acquire(&d, "state").unwrap_err();
        assert!(format!("{err:#}").contains("已有长任务在跑"), "{err:#}");
        assert!(
            format!("{err:#}").contains("pid="),
            "错误里要带锁持有者：{err:#}"
        );
        drop(first);
        // 释放后可再取
        let _again = RunLock::acquire(&d, "state").unwrap();
    }

    #[test]
    fn different_names_do_not_collide() {
        let d = dir("names");
        let _a = RunLock::acquire(&d, "round").unwrap();
        let _b = RunLock::acquire(&d, "autopost").unwrap();
    }

    fn wait_for(timeout: Duration, mut condition: impl FnMut() -> bool) -> bool {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            if condition() {
                return true;
            }
            if std::time::Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn heartbeat_refreshes_lock_file_while_held() {
        let d = dir("heartbeat");
        let lock = RunLock::acquire_with_heartbeat(&d, "state", Duration::from_millis(30)).unwrap();
        let path = lock.path().to_path_buf();
        let old = SystemTime::now() - Duration::from_secs(3 * 3600);
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(old)
            .unwrap();
        assert!(
            wait_for(Duration::from_secs(2), || {
                std::fs::metadata(&path)
                    .and_then(|meta| meta.modified())
                    .is_ok_and(|modified| {
                        modified.duration_since(old).unwrap_or_default() > Duration::from_secs(60)
                    })
            }),
            "持锁期间必须在超时前刷新锁文件时间"
        );
    }

    #[test]
    fn old_owner_heartbeat_marks_shared_loss_and_does_not_touch_replaced_lock() {
        let d = dir("heartbeat-ownership");
        let lock = RunLock::acquire_with_heartbeat(&d, "state", Duration::from_millis(20)).unwrap();
        let shared = lock.guard();
        let path = lock.path().to_path_buf();
        let old = SystemTime::now() - Duration::from_secs(3 * 3600);
        std::fs::write(&path, "pid=999\ntoken=new-owner\n").unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(old)
            .unwrap();

        assert!(
            wait_for(Duration::from_secs(2), || {
                lock.heartbeat.as_ref().unwrap().is_finished() && shared.ensure_owned().is_err()
            }),
            "token 丢失后旧心跳必须退出，并把失锁状态共享给主任务"
        );
        assert!(lock.ensure_owned().is_err(), "主任务必须知道已经失锁");
        assert_eq!(
            std::fs::metadata(&path).unwrap().modified().unwrap(),
            old,
            "旧心跳不能刷新新锁时间"
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "pid=999\ntoken=new-owner\n"
        );
    }

    #[test]
    fn ensure_owned_detects_replaced_token_without_waiting_for_heartbeat() {
        let d = dir("ensure-owned");
        let lock = RunLock::acquire_with_heartbeat(&d, "state", Duration::from_secs(60)).unwrap();
        let shared = lock.guard();
        std::fs::write(lock.path(), "pid=999\ntoken=new-owner\n").unwrap();
        assert!(lock.ensure_owned().is_err());
        assert!(shared.ensure_owned().is_err(), "共享凭据必须立即看到失锁");
    }

    #[test]
    fn lost_state_lock_blocks_index_save() {
        let d = dir("lost-index-save");
        let path = d.join("coverage.json");
        let index = crate::index::ContentIndex::load(&path);
        index.save().unwrap();
        let lock = RunLock::acquire(&d, "state").unwrap();
        std::fs::write(lock.path(), "pid=999\ntoken=new-owner\n").unwrap();
        let err = index.save().unwrap_err();
        assert!(format!("{err:#}").contains("失去运行锁"), "{err:#}");
    }

    #[test]
    fn takeover_rechecks_staleness_and_keeps_fresh_lock() {
        let d = dir("stale-recheck");
        let path = d.join("bsend-state.lock");
        std::fs::write(&path, "pid=1\n").unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(3 * 3600))
            .unwrap();
        assert!(is_stale(&path), "先确认原锁是陈旧的");
        // 模拟另一个进程在“看到陈旧”和“真正改名”之间完成了接管：
        // 同一路径已经是新锁，后来的进程不能再把它抢走。
        std::fs::write(
            &path,
            format!("pid={}\ntoken=fresh-owner\n", std::process::id()),
        )
        .unwrap();
        take_over_stale(&path).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            format!("pid={}\ntoken=fresh-owner\n", std::process::id()),
            "拿到边车锁后要重新确认，不能抢新锁"
        );
        assert!(!d.join("bsend-state.lock.takeover").exists());
    }

    #[test]
    fn expired_takeover_sidecar_blocks_concurrent_takeover_without_deletion() {
        use std::sync::{Arc, Barrier};

        let d = dir("stale-sidecar-race");
        let path = d.join("bsend-state.lock");
        let sidecar = d.join("bsend-state.lock.takeover");
        std::fs::write(&path, "pid=1\ntoken=stale-owner\n").unwrap();
        std::fs::write(&sidecar, "pid=2\ntoken=sidecar-owner\n").unwrap();
        let old = SystemTime::now() - Duration::from_secs(3 * 3600);
        for file in [&path, &sidecar] {
            std::fs::OpenOptions::new()
                .write(true)
                .open(file)
                .unwrap()
                .set_modified(old)
                .unwrap();
        }

        let barrier = Arc::new(Barrier::new(3));
        let (tx, rx) = mpsc::channel();
        let mut handles = Vec::new();
        for _ in 0..2 {
            let d = d.clone();
            let barrier = Arc::clone(&barrier);
            let tx = tx.clone();
            handles.push(std::thread::spawn(move || {
                barrier.wait();
                tx.send(RunLock::acquire(&d, "state")).unwrap();
            }));
        }
        drop(tx);
        barrier.wait();
        let first = rx.recv().unwrap();
        let second = rx.recv().unwrap();
        for result in [&first, &second] {
            let err = result.as_ref().unwrap_err();
            let message = format!("{err:#}");
            assert!(message.contains("takeover"), "{message}");
            assert!(message.contains("人工"), "{message}");
            assert!(
                message.contains(&sidecar.display().to_string()),
                "{message}"
            );
        }
        assert_eq!(
            std::fs::read_to_string(&sidecar).unwrap(),
            "pid=2\ntoken=sidecar-owner\n",
            "过期边车也必须保留，不能无身份校验删除"
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "pid=1\ntoken=stale-owner\n"
        );
        for handle in handles {
            handle.join().unwrap();
        }
    }

    #[test]
    fn stale_lock_is_taken_over() {
        let d = dir("stale");
        let path = d.join("bsend-state.lock");
        std::fs::write(&path, "pid=1\n").unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(3 * 3600))
            .unwrap();
        let lock = RunLock::acquire(&d, "state").unwrap();
        assert_eq!(lock.path(), path);
        assert!(
            !d.read_dir()
                .unwrap()
                .filter_map(|e| e.ok())
                .any(|e| e.file_name().to_string_lossy().contains(".stale-")),
            "接管后不能留下陈旧锁临时文件"
        );
        assert!(
            !d.join("bsend-state.lock.takeover").exists(),
            "接管后不能留下边车锁"
        );
    }

    #[test]
    fn dead_owner_pid_is_stale_before_age_timeout() {
        let d = dir("dead-pid-fresh");
        let path = d.join("bsend-state.lock");
        std::fs::write(&path, "pid=999999\ntoken=crashed\n").unwrap();
        // 锁文件刚写过，年龄还没到 2 小时；只有 PID 死亡这一条线索。
        assert!(is_stale_with_liveness(&path, |_| false));
        assert!(
            !is_stale_with_liveness(&path, |_| true),
            "PID 还活着时不能按陈旧锁抢走"
        );
    }

    #[test]
    fn stale_check_ignores_self_pid_and_missing_pid() {
        let d = dir("stale-pid-edges");
        let path = d.join("bsend-state.lock");
        // 自身 PID、pid=0、非法 PID、读不出 PID 都不能按存活线索接管（与 Python 侧判定一致）。
        std::fs::write(&path, format!("pid={}\ntoken=self\n", std::process::id())).unwrap();
        assert!(
            !is_stale_with_liveness(&path, |_| false),
            "自己进程持有的锁不能按 PID 存活线索被接管"
        );
        for body in [
            "pid=0\ntoken=zero\n",
            "pid=oops\ntoken=bad\n",
            "token=no-pid\n",
        ] {
            std::fs::write(&path, body).unwrap();
            assert!(
                !is_stale_with_liveness(&path, |_| false),
                "缺少有效 PID 时不能猜成陈旧锁：{body:?}"
            );
        }
    }

    #[test]
    fn concurrent_stale_takeover_leaves_one_lock() {
        use std::sync::{Arc, Barrier};

        let d = dir("stale-race");
        let path = d.join("bsend-state.lock");
        std::fs::write(&path, "pid=1\n").unwrap();
        std::fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_modified(SystemTime::now() - Duration::from_secs(3 * 3600))
            .unwrap();

        let barrier = Arc::new(Barrier::new(3));
        let (tx, rx) = mpsc::channel();
        let mut handles = Vec::new();
        for _ in 0..2 {
            let d = d.clone();
            let barrier = Arc::clone(&barrier);
            let tx = tx.clone();
            handles.push(std::thread::spawn(move || {
                barrier.wait();
                let result = RunLock::acquire(&d, "state");
                tx.send(result).unwrap();
            }));
        }
        drop(tx);
        barrier.wait();
        let first = rx.recv().unwrap();
        let second = rx.recv().unwrap();
        let won = [&first, &second].iter().filter(|r| r.is_ok()).count();
        assert_eq!(won, 1, "同一把陈旧锁只能有一个接管者");
        drop(first);
        drop(second);
        for h in handles {
            h.join().unwrap();
        }
    }

    #[test]
    fn drop_does_not_remove_a_lock_replaced_by_another_owner() {
        let d = dir("ownership");
        let lock = RunLock::acquire(&d, "state").unwrap();
        let path = lock.path().to_path_buf();
        // 模拟旧锁被当残留接管：文件换成另一个持有者的 token
        std::fs::write(&path, "pid=999\ntoken=other-owner\n").unwrap();
        drop(lock);
        assert!(path.exists(), "旧持有者不能删掉接管者的新锁");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn release_and_stale_takeover_are_serialized() {
        use std::sync::{Arc, Barrier};

        for attempt in 0..8 {
            let d = dir(&format!("release-takeover-{attempt}"));
            let path = d.join("bsend-state.lock");
            let lock = RunLock::acquire(&d, "state").unwrap();
            std::fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .unwrap()
                .set_modified(SystemTime::now() - Duration::from_secs(3 * 3600))
                .unwrap();
            let barrier = Arc::new(Barrier::new(3));
            let takeover_path = path.clone();
            let takeover_barrier = Arc::clone(&barrier);
            let takeover = std::thread::spawn(move || {
                takeover_barrier.wait();
                take_over_stale(&takeover_path)
            });
            let release_barrier = Arc::clone(&barrier);
            let release = std::thread::spawn(move || {
                release_barrier.wait();
                drop(lock);
            });
            barrier.wait();
            let takeover_result = takeover.join().unwrap();
            if let Err(error) = &takeover_result {
                assert!(
                    format!("{error:#}").contains("takeover"),
                    "边车被正常释放占用时只能失败关闭：{error:#}"
                );
            }
            release.join().unwrap();
            assert!(!path.exists(), "旧锁释放和陈旧接管不能留下主锁");
            assert!(
                !d.join("bsend-state.lock.takeover").exists(),
                "边车锁必须释放"
            );
        }
    }

    #[test]
    fn coverage_lock_uses_state_lock_in_data_dir() {
        use crate::config::{CoverageSettings, DownloaderSettings};

        let d = dir("coverage");
        let cfg = Config {
            config_path: d.join("boxsend.json"),
            data_dir: Some(d.clone()),
            downloader: DownloaderSettings {
                url: String::new(),
                username: String::new(),
                password: String::new(),
                save_path: None,
                category: None,
                default_up_limit: 0,
                site_up_limits: std::collections::HashMap::new(),
            },
            sites: Vec::new(),
            coverage: CoverageSettings::default(),
            user_agent: "test".into(),
            cookies: std::collections::HashMap::new(),
            cookie_cloud: None,
            skipped_sites: Vec::new(),
        };
        let lock = coverage_lock(&cfg).unwrap();
        assert_eq!(lock.path(), d.join("bsend-state.lock"));
        lock.ensure_owned().unwrap();
        let err = RunLock::acquire(&d, "state").unwrap_err();
        assert!(format!("{err:#}").contains("已有长任务在跑"), "{err:#}");
        std::fs::write(lock.path(), "pid=999\ntoken=new-owner\n").unwrap();
        assert!(
            lock.ensure_owned().is_err(),
            "CoverageLock 也必须暴露失锁检查"
        );
    }
}
