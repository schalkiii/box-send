//! BoxSend 辅种引擎（Rust 版）：内容索引 → 源种定位 → 转种/辅种一体化。
//!
//! 与 Swift 版 `BoxSendKit` 的关系：判定口径（`matcher`）、bencode 语义（`bencode`）、
//! qB 字段兼容（`qbittorrent`）、NexusPHP 检索启发式（`sites::nexusphp`）全部逐函数对齐；
//! 编排层（`coverage`）：内容级索引、站点 worker 并发、
//! 辅种真推下载器、转种出草稿并经 `autopost` 门禁发布。
//! 设计与审计文档见 `doc/ARCHITECTURE.md` 与 `doc/ROADMAP.md`。

pub mod autopost;
pub mod bencode;
pub mod config;
pub mod cookiecloud;
pub mod coverage;
pub mod doctor;
pub mod gates;
pub mod imagebed;
pub mod inbox;
pub mod index;
pub mod kimi;
pub mod layout;
pub mod lock;
pub mod manifest;
pub mod matcher;
pub mod mediainfo;
pub mod models;
pub mod piecesapi;
pub mod poststats;
pub mod qbittorrent;
pub mod report;
pub mod reseed;
pub mod resolver;
pub mod review;
pub mod sites;
pub mod throttle;
pub mod torrent_rewrite;

pub use config::{Config, CookieEntry, CoverageSettings, DownloaderSettings, ReseedMode, SiteConf};
pub use cookiecloud::{CookieCloud, CookieCloudSettings};
pub use coverage::{run_round, DraftItem, Event, RoundOptions, RoundReport};
pub use doctor::{summarize_log, wake_advice, LogSummary};
pub use gates::{GateInput, GateResult, SiteRules, Verdict};
pub use index::{
    ContentEntry, ContentIndex, CoverageStatus, ScanDelta, SiteCoverage, SourceRecord, TorrentMeta,
};
pub use layout::AddLayout;
pub use models::{JudgeLevel, Layout, LocalTorrent, TorrentFingerprint};
pub use qbittorrent::{AddTorrentResult, QBittorrent};
pub use report::CoverageReport;
pub use resolver::{resolve_source, ResolveOutcome, SiteClient, SourceSite};
pub use sites::{builtin_sites, url_host, Framework, SiteDef};
pub use throttle::{BudgetKind, SiteThrottle};

/// 取互斥锁，遇到持锁线程 panic 留下的 poison 时取回内部值继续。
/// 计数器、队列、缓存没有跨字段不变量，继续用比整轮任务一起 panic 更安全。
pub(crate) fn lock_unpoisoned<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// 原子写的临时文件序号：多个线程/进程同时写同一目标时，不能共用固定的 `.tmp` 名。
static ATOMIC_TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Windows 上并发 rename 到同一目标时，目标可能正被另一个线程或索引器短暂持有，
/// MoveFileEx 会回 Access denied / sharing violation；这几类错误稍后重试就能过。
#[cfg(windows)]
fn is_transient_rename_error(err: &std::io::Error) -> bool {
    matches!(err.raw_os_error(), Some(code) if matches!(code, 5 | 32 | 33))
}

#[cfg(windows)]
fn rename_with_retry(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    // Windows 上同进程多线程同时替换同一目标也可能互相撞上共享冲突，先在进程内串行 rename。
    static RENAME_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let mut delay_ms = 5u64;
    for attempt in 0..10 {
        let result = {
            let _guard = lock_unpoisoned(&RENAME_LOCK);
            std::fs::rename(from, to)
        };
        match result {
            Ok(()) => return Ok(()),
            Err(e) if attempt < 9 && is_transient_rename_error(&e) => {
                std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                delay_ms = (delay_ms * 2).min(200);
            }
            Err(e) => return Err(e),
        }
    }
    unreachable!("最后一次尝试一定已经返回")
}

#[cfg(not(windows))]
fn rename_with_retry(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    std::fs::rename(from, to)
}

/// 原子写：先写 `.tmp` 再 rename（进程中断/磁盘满时旧文件保持完好）。
/// 索引/配置已有各自的实现；pieces-cache、formcheck/gatecheck 等台账统一走这里。
pub fn atomic_write(path: &std::path::Path, body: &[u8]) -> anyhow::Result<()> {
    use anyhow::Context as _;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).ok();
    }
    let seq = ATOMIC_TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = path.with_extension(format!("json.{}.{}.tmp", std::process::id(), seq));
    if let Err(e) = std::fs::write(&tmp, body) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("写不进 {}", tmp.display()));
    }
    if let Err(e) = rename_with_retry(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("落盘 {} 失败", path.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::lock_unpoisoned;
    use std::sync::{Arc, Mutex};

    #[test]
    fn lock_unpoisoned_recovers_after_holder_panics() {
        let counter = Arc::new(Mutex::new(0usize));
        let poisoner = Arc::clone(&counter);
        let handle = std::thread::spawn(move || {
            let mut guard = poisoner.lock().expect("先拿到锁");
            *guard += 1;
            panic!("持锁线程故意 panic，留下 poison");
        });
        assert!(handle.join().is_err());

        let mut recovered = lock_unpoisoned(&counter);
        assert_eq!(*recovered, 1, "panic 前写入的值不能丢");
        *recovered += 1;
        assert_eq!(*recovered, 2, "恢复后还能继续写");
    }

    #[test]
    fn atomic_write_survives_concurrent_writers() {
        let dir = std::env::temp_dir().join(format!(
            "bsend-atomic-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.json");
        let handles: Vec<_> = (0..4)
            .map(|worker| {
                let path = path.clone();
                std::thread::spawn(move || {
                    for i in 0..50 {
                        let body = format!("{{\"worker\":{worker},\"round\":{i}}}");
                        super::atomic_write(&path, body.as_bytes()).unwrap();
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert!(value.get("worker").is_some(), "最终文件必须是完整 JSON");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn transient_rename_errors_cover_windows_sharing_codes() {
        for code in [5, 32, 33] {
            assert!(super::is_transient_rename_error(
                &std::io::Error::from_raw_os_error(code)
            ));
        }
        for code in [2, 3, 183] {
            assert!(!super::is_transient_rename_error(
                &std::io::Error::from_raw_os_error(code)
            ));
        }
    }

    #[test]
    fn atomic_write_removes_temp_file_when_rename_fails() {
        let dir = std::env::temp_dir().join(format!(
            "bsend-atomic-fail-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        // 目标位置先放一个目录，rename 文件到目录上会失败
        let path = dir.join("state.json");
        std::fs::create_dir(&path).unwrap();
        assert!(super::atomic_write(&path, b"{\"ok\":true}").is_err());
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "失败后不能留下临时文件");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
