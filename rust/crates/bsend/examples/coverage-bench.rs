//! 覆盖索引加载/保存/空跑合并基准：复制一份真实 coverage.json 到临时目录，只测 Rust 读写。
//! 用法：cargo run -p bsend --example coverage-bench -- <coverage.json>

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process;
use std::time::Instant;

use bsend::index::ContentIndex;
use bsend::models::LocalTorrent;

fn main() {
    let src = env::args()
        .nth(1)
        .expect("用法：coverage-bench <coverage.json>");
    let src = PathBuf::from(src);
    let tmp = env::temp_dir().join(format!("bsend-coverage-bench-{}.json", process::id()));
    fs::copy(&src, &tmp).expect("复制覆盖索引失败");
    let src_bytes = fs::metadata(&tmp).expect("读文件大小失败").len();

    let t = Instant::now();
    let mut index = ContentIndex::load(&tmp);
    let load_ms = t.elapsed().as_millis();

    let t = Instant::now();
    index.save().expect("保存覆盖索引失败");
    let save_ms = t.elapsed().as_millis();
    let out_bytes = fs::metadata(&tmp).expect("读输出大小失败").len();

    // 用索引自己的成员还原一份 qB 清单，模拟“什么都没变”的空跑扫描。
    let mut torrents = Vec::new();
    let mut now = 0;
    for entry in index.contents.values() {
        for (hash, meta) in &entry.torrents {
            now = now.max(meta.last_seen);
            torrents.push(LocalTorrent::new(
                hash,
                meta.hash_v2.as_deref(),
                &entry.name,
                &meta.save_path,
                meta.category.as_deref(),
                Vec::new(),
                entry.total_size,
                1.0,
                meta.tracker_hosts.clone(),
                meta.added_on,
            ));
        }
    }
    let t = Instant::now();
    let delta = index.merge_scan(&torrents, |_| None, now, 30);
    let merge_ms = t.elapsed().as_millis();

    println!(
        "src_bytes={src_bytes} out_bytes={out_bytes} contents={} members={} load_ms={load_ms} save_ms={save_ms} merge_ms={merge_ms} idle_changed={}",
        index.contents.len(),
        torrents.len(),
        delta.changed
    );

    let _ = fs::remove_file(&tmp);
}
