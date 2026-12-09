//! qB 全量/增量同步基准：同一份配置连跑三次 `list_torrents_cached`。
//! 第一次建缓存（全量），第二次吃增量，第三次空跑。
//! 用法：cargo run --release -p bsend --example qb-sync-bench -- <boxsend.json>

use std::env;
use std::path::Path;
use std::time::Instant;

use bsend::config::Config;
use bsend::QBittorrent;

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
        let t = Instant::now();
        let torrents = qb.list_torrents_cached(&cache).expect("拉取种子清单失败");
        println!(
            "round={round} torrents={} elapsed_ms={}",
            torrents.len(),
            t.elapsed().as_millis()
        );
    }
}
