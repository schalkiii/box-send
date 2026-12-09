//! qB 全量/增量同步基准：同一份配置连跑三次 `list_torrents_cached`。
//! 第一次建缓存（全量），第二次吃增量，第三次空跑；每轮打印实际写盘字节。
//! 用法：cargo run --release -p bsend --example qb-sync-bench -- <boxsend.json>

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::Path;
use std::time::{Instant, SystemTime};

use bsend::config::Config;
use bsend::QBittorrent;

/// 缓存目录里每个文件的大小和修改时间；修改时间变了就认为这轮重写过。
fn cache_state(cache: &Path) -> HashMap<String, (u64, SystemTime)> {
    let mut out = HashMap::new();
    let Ok(entries) = fs::read_dir(cache) else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("qb-sync-") {
            continue;
        }
        if let Ok(meta) = entry.metadata() {
            let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            out.insert(name, (meta.len(), mtime));
        }
    }
    out
}

fn written_bytes(
    before: &HashMap<String, (u64, SystemTime)>,
    after: &HashMap<String, (u64, SystemTime)>,
) -> u64 {
    after
        .iter()
        .filter(|(name, (_, mtime))| {
            before
                .get(*name)
                .is_none_or(|(_, old_mtime)| old_mtime != mtime)
        })
        .map(|(_, (len, _))| *len)
        .sum()
}

fn main() {
    let cfg_path = env::args()
        .nth(1)
        .expect("用法：qb-sync-bench <boxsend.json>");
    let cfg = Config::load(Path::new(&cfg_path)).expect("读取配置失败");
    let qb = QBittorrent::new(
        &cfg.downloader.url,
        &cfg.downloader.username,
        &cfg.downloader.password,
    )
    .expect("构建 qB 客户端失败");
    let cache = cfg.qb_sync_cache_dir();
    for round in 1..=3 {
        let before = cache_state(&cache);
        let t = Instant::now();
        let torrents = qb.list_torrents_cached(&cache).expect("拉取种子清单失败");
        let elapsed = t.elapsed();
        let after = cache_state(&cache);
        let written = written_bytes(&before, &after);
        let mut snapshot = 0;
        let mut patch = 0;
        for (name, (len, _)) in &after {
            if name.ends_with(".torrents.json") {
                snapshot = *len;
            } else if name.ends_with(".patches.json") {
                patch = *len;
            }
        }
        println!(
            "round={round} torrents={} elapsed_ms={} written_kb={} snapshot_kb={} patch_kb={}",
            torrents.len(),
            elapsed.as_millis(),
            written / 1024,
            snapshot / 1024,
            patch / 1024
        );
    }
}
