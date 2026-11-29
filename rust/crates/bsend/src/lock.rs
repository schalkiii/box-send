//! 跨进程运行锁：同一个 dataDir 只允许一个长写任务（跑一轮 / 自动发种）在跑。
//!
//! 为什么需要：日限额是「读审计 → 判定 → 发布 → 追加审计」，两个进程（计划任务 CLI +
//! 开着的 GUI）会各自读到同样的 posted_today，把额度用超；coverage.json 并发写则是
//! 后写覆盖先写，丢格子结论。
//!
//! 实现用 `create_new` 独占创建锁文件（跨平台、无额外依赖）；Drop 删除。
//! 进程崩溃会留下陈旧锁：超过 `STALE_SECS` 视为陈旧，自动接管（PT 运营是低频任务，
//! 2 小时足够覆盖最长的校验等待）。

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError};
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
    path: PathBuf,
    token: String,
    stop: Option<mpsc::Sender<()>>,
    heartbeat: Option<JoinHandle<()>>,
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
}

pub fn coverage_lock(cfg: &Config) -> Result<CoverageLock> {
    let path = cfg.coverage_state_path();
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    Ok(CoverageLock {
        inner: RunLock::acquire(dir, "state")?,
    })
}

impl RunLock {
    /// 取锁。`name` 用固定词（如 `state`），同一 dataDir 下同名互斥。
    /// 拿不到时给出**可操作**的错误：谁在跑、锁在哪、确认无进程后怎么清。
    pub fn acquire(dir: &Path, name: &str) -> Result<Self> {
        Self::acquire_with_heartbeat(dir, name, Duration::from_secs(HEARTBEAT_SECS))
    }

    fn acquire_with_heartbeat(dir: &Path, name: &str, heartbeat_every: Duration) -> Result<Self> {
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
                    let _ = writeln!(f, "pid={}\ntoken={}", std::process::id(), token);
                    drop(f);
                    let (stop, rx) = mpsc::channel();
                    let hb_path = path.clone();
                    let heartbeat = std::thread::spawn(move || loop {
                        match rx.recv_timeout(heartbeat_every) {
                            Err(RecvTimeoutError::Timeout) => {
                                if touch(&hb_path).is_err() {
                                    return;
                                }
                            }
                            // Drop 主动断开，或发送端异常结束
                            _ => return,
                        }
                    });
                    return Ok(Self {
                        path,
                        token,
                        stop: Some(stop),
                        heartbeat: Some(heartbeat),
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if attempt == 0 && is_stale(&path) {
                        // 陈旧锁：先原子改名，再重试创建。两个进程同时看到同一把
                        // 陈旧锁时，只有一个能改名成功，另一个会看到缺失或新锁，
                        // 不会把对方刚创建的新锁删掉。
                        let _ = take_over_stale(&path);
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
        &self.path
    }
}

impl Drop for RunLock {
    fn drop(&mut self) {
        // 先断开心跳线程再删文件，避免它在线程结束前把时间又刷回来
        drop(self.stop.take());
        if let Some(h) = self.heartbeat.take() {
            let _ = h.join();
        }
        // 锁可能已经被当成残留接管、换成了别人的锁；只删自己 token 的那把
        if self.owns_lock() {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

impl RunLock {
    fn owns_lock(&self) -> bool {
        let Ok(content) = std::fs::read_to_string(&self.path) else {
            return false;
        };
        let want = format!("token={}", self.token);
        content.lines().any(|l| l.trim() == want)
    }
}

fn new_token() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{}-{nanos}", std::process::id())
}

fn touch(path: &Path) -> std::io::Result<()> {
    let file = std::fs::OpenOptions::new().append(true).open(path)?;
    file.set_modified(SystemTime::now())
}

fn is_stale(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    SystemTime::now()
        .duration_since(modified)
        .map(|d| d > Duration::from_secs(STALE_SECS))
        .unwrap_or(false)
}

/// 把陈旧锁原子改名到唯一名字，再删除改名后的文件。改名是抢占点：
/// 同一把陈旧锁只有一个进程能改名成功，其他进程不会碰到新锁。
///
/// 但“看到陈旧 → 改名”不是原子的：A 改名并建好新锁后，B 仍可能拿着刚才的
/// 判断去改名，把 A 的新锁抢走。这里再加一把 `.takeover` 边车锁，把整个
/// “再确认 + 改名”串行化；只有拿到边车锁的进程才能动主锁。
fn take_over_stale(path: &Path) -> std::io::Result<()> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("bsend-state.lock");
    let guard_path = path.with_file_name(format!("{name}.takeover"));
    let mut guard_file = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&guard_path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            // 接管本身只做几次文件操作，正常不会超过 60 秒；超过就当成
            // 上次接管进程崩溃留下的边车，清掉后让下一轮重试。
            if is_older_than(&guard_path, Duration::from_secs(60)) {
                let _ = std::fs::remove_file(&guard_path);
            }
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    let _ = writeln!(guard_file, "pid={}", std::process::id());
    drop(guard_file);
    let _guard = TakeoverGuard { path: guard_path };
    // 拿到边车锁后再确认一次：可能别的进程已经接管并建好了新锁。
    if !is_stale(path) {
        return Ok(());
    }
    let stale = path.with_file_name(format!("{name}.stale-{}", new_token()));
    std::fs::rename(path, &stale)?;
    let _ = std::fs::remove_file(&stale);
    Ok(())
}

/// 接管边车锁的 RAII 清理；无论成功失败都删掉，避免下一次接管被永久挡住。
struct TakeoverGuard {
    path: PathBuf,
}

impl Drop for TakeoverGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn is_older_than(path: &Path, age: Duration) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    SystemTime::now()
        .duration_since(modified)
        .map(|d| d > age)
        .unwrap_or(false)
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
        std::thread::sleep(Duration::from_millis(200));
        let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
        assert!(
            modified.duration_since(old).unwrap() > Duration::from_secs(60),
            "持锁期间必须刷新锁文件时间：{modified:?}"
        );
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
        std::fs::write(&path, "pid=2\ntoken=fresh-owner\n").unwrap();
        take_over_stale(&path).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "pid=2\ntoken=fresh-owner\n",
            "拿到边车锁后要重新确认，不能抢新锁"
        );
        assert!(!d.join("bsend-state.lock.takeover").exists());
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
        let err = RunLock::acquire(&d, "state").unwrap_err();
        assert!(format!("{err:#}").contains("已有长任务在跑"), "{err:#}");
    }
}
