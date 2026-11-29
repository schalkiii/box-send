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
use std::time::{Duration, SystemTime};

use anyhow::{bail, Context as _, Result};

use crate::config::Config;

/// 陈旧锁判定：锁文件超过该时长未更新即视为进程已崩溃
const STALE_SECS: u64 = 2 * 3600;

#[derive(Debug)]
pub struct RunLock {
    path: PathBuf,
}

/// 覆盖记录（coverage.json）专用锁：所有会写它的命令共用 `state` 这把锁，
/// 和自动发种、扫描、回访、补挂互斥，避免后结束的进程用启动时快照覆盖先写结论。
pub fn coverage_lock(cfg: &Config) -> Result<RunLock> {
    let path = cfg.coverage_state_path();
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    RunLock::acquire(dir, "state")
}

impl RunLock {
    /// 取锁。`name` 用固定词（如 `state`），同一 dataDir 下同名互斥。
    /// 拿不到时给出**可操作**的错误：谁在跑、锁在哪、确认无进程后怎么清。
    pub fn acquire(dir: &Path, name: &str) -> Result<Self> {
        std::fs::create_dir_all(dir).ok();
        let path = dir.join(format!("bsend-{name}.lock"));
        for attempt in 0..2 {
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut f) => {
                    let _ = writeln!(f, "pid={}", std::process::id());
                    return Ok(Self { path });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if attempt == 0 && is_stale(&path) {
                        // 陈旧锁：接管一次（删掉重试）
                        let _ = std::fs::remove_file(&path);
                        continue;
                    }
                    let holder = std::fs::read_to_string(&path)
                        .ok()
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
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
        let _ = std::fs::remove_file(&self.path);
    }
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
