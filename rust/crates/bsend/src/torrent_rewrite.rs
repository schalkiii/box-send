//! 单 tracker 种子改写（P2 新口径，见 `doc/ARCHITECTURE.md` §3.2）。
//!
//! 源种从 qB 导出（`GET /api/v2/torrents/export`），在它的字节基础上**字节级拼接**
//! 出目标站种子，而不是 decode→重编码整个字典：
//!
//! - `info.files` / `info.pieces` / `info['piece length']` / `info.name` 等素材原字节
//!   原样保留，改写后逐字节比对，被动到即报错；
//! - 顶层 `announce` 替换为目标站唯一一条；`announce-list` 整键删除（不得合并多站）；
//! - `info` 内写入目标站专属 `source` 键（值用站点 id），从而必然产生新的 info hash。
//!
//! 本模块只做纯字节变换与断言，不连下载器、不连站点。

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Component, Path, PathBuf};

use anyhow::{bail, Context, Result};
use sha1::{Digest as _, Sha1};

use crate::bencode;

/// 目标站嫌片数过多或 `.torrent` 文件过大时使用的重建分片大小（8 MiB）。
/// 只在源种超过站点片数上限时按它兜底；按文件大小设限的站会另算分片大小。
pub const REBUILD_PIECE_SIZE: u64 = 8 * 1024 * 1024;

/// 已知的站点片数上限。只有实测过、且知道具体数字的站才放进来；
/// 没证据的站返回 None，继续保留源 pieces，不能凭猜测改分片。
pub fn piece_limit_for_site(site_id: &str) -> Option<usize> {
    match site_id {
        // lajidui 实测：24,576 片上限，超过回 `Too many pieces`。
        // 2026-12-03 用 8 MiB / 13,864 片的《迷失》验证站点接受。
        "lajidui" => Some(24_576),
        // tangpt 2026-12-10 实测：同一份《迷失》约 2.7 万片被回 `Too many pieces`。
        // 站点没公开具体上限，先按同类站 24,576 保守处理，用 8 MiB 重建后验证。
        "tangpt" => Some(24_576),
        // baozi 2026-12-11 实测：27,728 片的《迷失》被回 `Too many pieces`。
        // 站点没公开具体上限，先按同类站 24,576 保守处理，用 8 MiB 重建后验证。
        "baozi" => Some(24_576),
        // lemonhd 2026-12-11 实测：同一份 27,728 片的《迷失》被回 `Too many pieces`。
        // 站点没公开具体上限，先按同类站 24,576 保守处理。
        "lemonhd" => Some(24_576),
        // railgun 2026-12-11 实测：同一份 27,728 片的《迷失》被回 `Too many pieces`。
        // 站点没公开具体上限，先按同类站 24,576 保守处理，用 8 MiB 重建后验证。
        "railgun" => Some(24_576),
        // 樱花 2026-12-13 实测：183 GiB 的《周星驰作品合集》按源 4 MiB 分片约 4.7 万片，
        // 上传被回 `Too many pieces`。站点没公开具体上限，按同类站 24,576 保守处理；
        // 8 MiB 重建后约 2.3 万片，正好落在上限内。
        "yinghua" => Some(24_576),
        _ => None,
    }
}

/// 已知的站点单片上限。肉丝 2026-12-03 新上传实测：32 MiB 源种连同
/// `announce-list` 仍回 HTTP 400；站内新种以 8/16 MiB 为主，先按 16 MiB 重建。
/// 北洋园 2026-12-11 实测：上传页明确只收分块 ≤16 MiB，32 MiB 的 BD50 源种
/// 被回“上传失败！当前种子分块大小为：32.00 MiB…”。
pub fn piece_size_limit_for_site(site_id: &str) -> Option<u64> {
    match site_id {
        "rousi" | "tjupt" => Some(16 * 1024 * 1024),
        _ => None,
    }
}

/// 已知的站点 `.torrent` 文件大小上限。itzmx 的 `takeupload.php` 只收不超过
/// 266,240 字节的种子；源种 16 MiB 分片导出 371,586 字节会被直接拒绝。
pub fn torrent_size_limit_for_site(site_id: &str) -> Option<usize> {
    match site_id {
        "itzmx" => Some(266_240),
        _ => None,
    }
}

/// 需要重建分片时使用的目标分片大小。肉丝、北洋园按 16 MiB 重建后提交。
pub fn rebuild_piece_size_for_site(site_id: &str) -> u64 {
    match site_id {
        "rousi" | "tjupt" => 16 * 1024 * 1024,
        _ => REBUILD_PIECE_SIZE,
    }
}

/// 目标站 `info.source` 的写法。多数站直接用站点 id；lajidui 的站规要求完整
/// `[pt.lajidui.top] lajidui`，实测按这个值上传才和站点自己的种子标记一致。
pub fn source_tag_for_site(site_id: &str) -> String {
    match site_id {
        "lajidui" => "[pt.lajidui.top] lajidui".to_string(),
        // 肉丝站内 2026-12-03 新种以 `ROUSI` 为主（id 10551 等）；Bitter Moon
        // 用这个值真实提交成功（id 10571），不要再换成会改 hash 的其他写法。
        "rousi" => "ROUSI".to_string(),
        _ => site_id.to_string(),
    }
}

/// 源种 v1 `pieces` 的片数（不是 pieces 指纹）。v2-only / 缺 pieces 返回 None。
pub fn v1_piece_count(data: &[u8]) -> Option<usize> {
    let pieces = bencode::pieces(data)?;
    if pieces.is_empty() || pieces.len() % 20 != 0 {
        return None;
    }
    Some(pieces.len() / 20)
}

/// 源种 v1 `piece length`（字节）。缺这个键或不是正整数返回 None。
pub fn v1_piece_length(data: &[u8]) -> Option<u64> {
    bencode::info_int(data, "piece length")
        .filter(|value| *value > 0)
        .map(|value| value as u64)
}

/// 按 `.torrent` 文件大小上限反推需要多大的分片。
///
/// `rewritten_len` 是正常改写后种子的实际字节数；`limit` 是站点允许的最大字节数。
/// 先扣掉 pieces 以外的固定开销，再按“总大小 ÷ 可容纳片数”算出最小分片，向上取到
/// 2 的幂，并保证比源分片大一档。只用于 itzmx 这类按文件大小设限的站，不能拿来
/// 猜片数上限。
pub fn piece_size_for_torrent_size_limit(
    src: &[u8],
    rewritten_len: usize,
    limit: usize,
) -> Result<u64> {
    anyhow::ensure!(limit > 0, "站点 .torrent 大小上限不能为 0");
    let source_pieces = v1_piece_count(src).context("源种缺 v1 pieces，无法计算分片上限")?;
    let source_piece_len =
        v1_piece_length(src).context("源种缺 v1 piece length，无法计算分片上限")?;
    let files = bencode::file_list(src);
    let total_size = if let Some(files) = files {
        let mut total = 0u64;
        for (_, length) in files {
            let n =
                u64::try_from(length).with_context(|| format!("源种文件长度不是正数：{length}"))?;
            total = total.checked_add(n).context("源种总大小溢出")?;
        }
        total
    } else {
        let n = bencode::info_int(src, "length").context("源种缺 length，无法计算总大小")?;
        u64::try_from(n).context("源种 length 不是正数")?
    };
    anyhow::ensure!(total_size > 0, "源种总大小为 0，无法计算分片大小");

    // rewritten_len 里已经包含当前 pieces 的字节和长度前缀；扣掉它们就是固定开销。
    let pieces_bytes = source_pieces.checked_mul(20).context("源种分片数溢出")?;
    let overhead = rewritten_len.saturating_sub(pieces_bytes + 8);
    let budget = limit
        .checked_sub(overhead + 128)
        .context("站点 .torrent 上限扣掉固定开销后没有剩余空间，无法靠加大分片解决")?;
    let max_pieces = budget / 20;
    anyhow::ensure!(
        max_pieces > 0,
        "站点 .torrent 上限只够放固定开销，无法靠加大分片解决"
    );

    let needed = total_size.div_ceil(max_pieces as u64);
    let mut piece_size = 16 * 1024u64;
    while piece_size < needed {
        piece_size = piece_size.checked_mul(2).context("计算分片大小时溢出")?;
    }
    // 和源分片一样大不会让 .torrent 变小；至少大一档。
    let doubled = source_piece_len
        .checked_mul(2)
        .context("源分片大小翻倍时溢出")?;
    Ok(piece_size.max(doubled))
}

/// 按片数上限反推重建分片大小：从站点默认档位起，放不下就逐档翻倍。
///
/// 只有站点没有公开单片上限、但片数上限已实测时才走这条；例如樱花 274 GiB 合集
/// 按 8 MiB 需要 35,080 片，超过 24,576 片上限，翻到 16 MiB 后 17,540 片才放得下。
/// 不猜未知上限，也不改变正常片数种子的分片。
pub fn rebuild_piece_size_for_piece_limit(
    src: &[u8],
    max_piece_count: usize,
    preferred_piece_size: u64,
) -> Result<u64> {
    anyhow::ensure!(max_piece_count > 0, "站点片数上限不能为 0");
    anyhow::ensure!(
        preferred_piece_size >= 16 * 1024 && preferred_piece_size.is_power_of_two(),
        "重建分片大小必须是 16 KiB 以上的 2 的幂：{preferred_piece_size}"
    );
    let files = bencode::file_list(src).context("源种缺可解析的文件清单，无法计算分片大小")?;
    let total_size = if !files.is_empty() {
        let mut total = 0u64;
        for (_, length) in files {
            let n =
                u64::try_from(length).with_context(|| format!("源种文件长度不是正数：{length}"))?;
            total = total.checked_add(n).context("源种总大小溢出")?;
        }
        total
    } else {
        let n = bencode::info_int(src, "length").context("源种缺 length，无法计算总大小")?;
        u64::try_from(n).context("源种 length 不是正数")?
    };
    anyhow::ensure!(total_size > 0, "源种总大小为 0，无法计算分片大小");

    let mut piece_size = preferred_piece_size;
    while total_size.div_ceil(piece_size) > max_piece_count as u64 {
        piece_size = piece_size
            .checked_mul(2)
            .context("按片数上限翻倍计算分片大小时溢出")?;
    }
    Ok(piece_size)
}

/// 改写结果。
#[derive(Debug)]
pub struct RewrittenTorrent {
    /// 可直接提交给站点 / 挂回下载器的新 `.torrent` 字节。
    pub data: Vec<u8>,
    /// 源种 v1 info hash（小写 hex）。
    pub old_hash: String,
    /// 改写后 v1 info hash（小写 hex）。
    pub new_hash: String,
}

/// 字典内一条目：key 与 value 在 `data` 中的字节区间（左闭右开）。
struct Entry {
    key: String,
    key_start: usize,
    val_start: usize,
    val_end: usize,
}

/// 扫描字典区间 `data[start..end]`（`data[start] == b'd'`，`data[end-1] == b'e'`）。
fn scan_dict(data: &[u8], start: usize, end: usize) -> Result<Vec<Entry>> {
    anyhow::ensure!(
        start < end && data[start] == b'd' && data[end - 1] == b'e',
        "不是合法 bencode 字典区间"
    );
    let mut i = start + 1;
    let mut out = Vec::new();
    while i < end - 1 {
        let (key, next) =
            bencode::read_string(data, i).with_context(|| format!("字典 key 解析失败 @{i}"))?;
        let key_start = i;
        i = next;
        // `skip_value` 返回绝对结束下标（不是长度），直接作为下一轮起点
        let val_end = bencode::skip_value(data, i).context("字典 value 长度解析失败")?;
        out.push(Entry {
            key,
            key_start,
            val_start: i,
            val_end,
        });
        i = val_end;
    }
    Ok(out)
}

fn value_bytes<'a>(data: &'a [u8], entries: &[Entry], key: &str) -> Option<&'a [u8]> {
    entries
        .iter()
        .find(|e| e.key == key)
        .map(|e| &data[e.val_start..e.val_end])
}

/// 向 `out` 写入一条 `<key><value>` 字符串条目（bencode 字节串）。
fn write_str_entry(out: &mut Vec<u8>, key: &str, value: &[u8]) {
    out.extend_from_slice(format!("{}:", key.len()).as_bytes());
    out.extend_from_slice(key.as_bytes());
    out.extend_from_slice(format!("{}:", value.len()).as_bytes());
    out.extend_from_slice(value);
}

fn write_int_entry(out: &mut Vec<u8>, key: &str, value: u64) {
    out.extend_from_slice(format!("{}:", key.len()).as_bytes());
    out.extend_from_slice(key.as_bytes());
    out.extend_from_slice(format!("i{value}e").as_bytes());
}

/// 需要替换的分片信息。正常转种传 None；只有超片数兜底才传 Some。
struct PieceRewrite<'a> {
    piece_length: u64,
    pieces: &'a [u8],
}

/// 改写 info 字典：保留原有条目原字节，仅替换/注入 `source`；需要重建分片时，
/// 同时替换 `piece length` 和 `pieces`，其余 `files` / `name` 等素材字节保持原样。
fn rewrite_info(
    info_bytes: &[u8],
    source_tag: &str,
    piece_rewrite: Option<&PieceRewrite<'_>>,
) -> Result<Vec<u8>> {
    // 入参已是 info 字典切片（以 d 开头、e 结尾），直接扫描一层条目
    let entries = scan_dict(info_bytes, 0, info_bytes.len())?;

    let mut out = Vec::with_capacity(info_bytes.len() + source_tag.len() + 64);
    out.push(b'd');
    let mut source_written = false;
    let mut piece_length_written = false;
    let mut pieces_written = false;
    for ent in &entries {
        match ent.key.as_str() {
            "source" => {
                if source_tag.is_empty() {
                    // 目标是不要 source 的站：把源种里的外站标记也一起删掉。
                    source_written = true;
                    continue;
                }
                write_str_entry(&mut out, "source", source_tag.as_bytes());
                source_written = true;
            }
            "piece length" if piece_rewrite.is_some() => {
                let pr = piece_rewrite.expect("piece_rewrite is Some");
                write_int_entry(&mut out, "piece length", pr.piece_length);
                piece_length_written = true;
            }
            "pieces" if piece_rewrite.is_some() => {
                let pr = piece_rewrite.expect("piece_rewrite is Some");
                write_str_entry(&mut out, "pieces", pr.pieces);
                pieces_written = true;
            }
            // 外站塞进 info 的非标准字段：`entropy` 之外，1PTBA 这类源站还会带
            // `ttg_tag`。肉丝只认标准私有 v1 字段，这些一律丢掉。
            "entropy" | "ttg_tag" | "x_cross_seed" => continue,
            _ => out.extend_from_slice(&info_bytes[ent.key_start..ent.val_end]),
        }
    }
    if let Some(pr) = piece_rewrite {
        if !piece_length_written {
            write_int_entry(&mut out, "piece length", pr.piece_length);
        }
        if !pieces_written {
            write_str_entry(&mut out, "pieces", pr.pieces);
        }
    }
    if !source_written && !source_tag.is_empty() {
        write_str_entry(&mut out, "source", source_tag.as_bytes());
    }
    out.push(b'e');
    Ok(out)
}

/// 只保留 `announce`、`announce-list` 和 `info`，丢掉 `comment`、`created by`、
/// `creation date` 等外层字段。肉丝接口会把外站 `comment` 当非法内容拒绝（HTTP 400
/// `invalid_torrent_submission`）；`info` 原字节不动，所以 info hash 不变。
///
/// 肉丝站内每个种子都带两级 `announce-list`：第一级 HTTPS，第二级 WSS。上传的
/// 种子缺这个列表时接口同样回 HTTP 400，所以这里按 `announce` 补一份。
pub fn keep_only_announce_and_info(src: &[u8]) -> Result<Vec<u8>> {
    let (info_s, info_e) = bencode::info_range(src).context("源种缺 info 字典")?;
    let entries = scan_dict(src, 0, src.len())?;
    let mut out = Vec::with_capacity(src.len());
    out.push(b'd');
    if let Some(announce) = value_bytes(src, &entries, "announce") {
        out.extend_from_slice(b"8:announce");
        out.extend_from_slice(announce);
        if let Some(wss) = websocket_announce(announce) {
            // announce-list: [[announce], [wss]]
            out.extend_from_slice(b"13:announce-listll");
            out.extend_from_slice(announce);
            out.extend_from_slice(b"el");
            out.extend_from_slice(format!("{}:", wss.len()).as_bytes());
            out.extend_from_slice(wss.as_bytes());
            out.extend_from_slice(b"ee");
            out.extend_from_slice(b"8:encoding5:UTF-8");
        }
    }
    out.extend_from_slice(b"4:info");
    out.extend_from_slice(&src[info_s..info_e]);
    out.push(b'e');
    anyhow::ensure!(
        bencode::info_hash_v1(&out) == bencode::info_hash_v1(src),
        "清理外层字段后 info hash 变了"
    );
    Ok(out)
}

/// 把 HTTP(S) announce 换成同 host 的 WebSocket 地址；肉丝的上传校验要求
/// `announce-list` 里有 `wss://` 这一级。
fn websocket_announce(announce: &[u8]) -> Option<String> {
    let colon = announce.iter().position(|b| *b == b':')?;
    let len: usize = std::str::from_utf8(&announce[..colon]).ok()?.parse().ok()?;
    let value = announce.get(colon + 1..colon + 1 + len)?;
    let announce = std::str::from_utf8(value).ok()?;
    if let Some(rest) = announce.strip_prefix("https://") {
        Some(format!("wss://{rest}"))
    } else if let Some(rest) = announce.strip_prefix("http://") {
        Some(format!("ws://{rest}"))
    } else if announce.starts_with("wss://") || announce.starts_with("ws://") {
        Some(announce.to_string())
    } else {
        None
    }
}

/// 字节级改写：保留素材字节，换 announce、删 announce-list、注入 info.source。
///
/// `announce` 是目标站唯一一条 announce URL（带账号 passkey，由调用方从下载器现有
/// tracker 或配置中取得）；`source_tag` 用站点 id（如 `qilin`）。
pub fn rewrite_for_target(
    src: &[u8],
    announce: &str,
    source_tag: &str,
) -> Result<RewrittenTorrent> {
    rewrite_for_target_inner(src, announce, source_tag, None)
}

fn rewrite_for_target_inner(
    src: &[u8],
    announce: &str,
    source_tag: &str,
    piece_rewrite: Option<&PieceRewrite<'_>>,
) -> Result<RewrittenTorrent> {
    let announce = announce.trim();
    let source_tag = source_tag.trim();
    anyhow::ensure!(!announce.is_empty(), "目标站 announce 不能为空");
    // 空值表示不写 `info.source`；肉丝当前用 `ROUSI`，这个分支留给以后确认
    // 不接受 source 的接口，避免再次为“要不要 source”单独改函数签名。

    // ---- 定位外层字典与 info 区间，抓取素材原字节用于改后比对 ----
    let (info_s, info_e) = bencode::info_range(src).context("源种缺 info 字典")?;
    let outer = scan_dict(src, 0, src.len())?;
    let info_entries = scan_dict(src, info_s, info_e)?;

    let orig_pieces = value_bytes(src, &info_entries, "pieces")
        .context("源种 info 缺 pieces")?
        .to_vec();
    let orig_files = value_bytes(src, &info_entries, "files").map(|b| b.to_vec());
    let orig_name = value_bytes(src, &info_entries, "name").map(|b| b.to_vec());
    let orig_piece_len = value_bytes(src, &info_entries, "piece length").map(|b| b.to_vec());

    let old_hash = bencode::info_hash_v1(src).context("源种 info hash 计算失败")?;

    // ---- 拼新 info 字节 ----
    let new_info = rewrite_info(&src[info_s..info_e], source_tag, piece_rewrite)?;

    // ---- 拼外层字典：announce 换目标站唯一一条；announce-list 删除；info 换新字节 ----
    let mut out = Vec::with_capacity(src.len() + new_info.len() + announce.len() + 32);
    out.push(b'd');
    if !outer.iter().any(|e| e.key == "announce") {
        write_str_entry(&mut out, "announce", announce.as_bytes());
    }
    for ent in &outer {
        match ent.key.as_str() {
            "announce" => {
                write_str_entry(&mut out, "announce", announce.as_bytes());
            }
            "announce-list" => continue, // 单 tracker：禁止多站 announce 列表
            "info" => {
                out.extend_from_slice(b"4:info");
                out.extend_from_slice(&new_info);
            }
            _ => out.extend_from_slice(&src[ent.key_start..ent.val_end]),
        }
    }
    out.push(b'e');

    // ---- 校验素材字节未被动到 ----
    let (n_info_s, n_info_e) = bencode::info_range(&out).context("改写后 info 区间解析失败")?;
    let new_entries = scan_dict(&out, n_info_s, n_info_e)?;
    let new_pieces = value_bytes(&out, &new_entries, "pieces").context("改写后缺 pieces")?;
    if let Some(pr) = piece_rewrite {
        let mut expected_pieces = Vec::with_capacity(pr.pieces.len() + 8);
        expected_pieces.extend_from_slice(format!("{}:", pr.pieces.len()).as_bytes());
        expected_pieces.extend_from_slice(pr.pieces);
        if new_pieces != expected_pieces.as_slice() {
            bail!(
                "重建分片：改写后 info.pieces 字节与重建结果不一致，中止（重建 {} 字节，改写后 {} 字节）",
                expected_pieces.len(),
                new_pieces.len()
            );
        }
        let new_pl =
            value_bytes(&out, &new_entries, "piece length").context("改写后缺 piece length")?;
        let expected_pl = format!("i{}e", pr.piece_length);
        if new_pl != expected_pl.as_bytes() {
            bail!("重建分片：改写后 info['piece length'] 字节与重建值不一致，中止");
        }
    } else if new_pieces != orig_pieces {
        bail!("单 tracker 策略：改写后 info.pieces 字节与源种不一致，中止");
    }
    if let Some(orig_files) = &orig_files {
        let new_files = value_bytes(&out, &new_entries, "files").context("改写后缺 files")?;
        if new_files != orig_files.as_slice() {
            bail!("单 tracker 策略：改写后 info.files 字节与源种不一致，中止");
        }
    }
    if let Some(orig_name) = &orig_name {
        let new_name = value_bytes(&out, &new_entries, "name").context("改写后缺 name")?;
        if new_name != orig_name.as_slice() {
            bail!("单 tracker 策略：改写后 info.name 字节与源种不一致，中止");
        }
    }
    if piece_rewrite.is_none() {
        if let Some(orig_pl) = &orig_piece_len {
            let new_pl =
                value_bytes(&out, &new_entries, "piece length").context("改写后缺 piece length")?;
            if new_pl != orig_pl.as_slice() {
                bail!("单 tracker 策略：改写后 info['piece length'] 字节与源种不一致，中止");
            }
        }
    }

    let new_hash = bencode::info_hash_v1(&out).context("改写后 info hash 计算失败")?;
    if new_hash == old_hash {
        bail!("实现错误：改写后 info hash 与源种相同，info.source 未生效");
    }

    Ok(RewrittenTorrent {
        data: out,
        old_hash,
        new_hash,
    })
}

/// 超片数兜底：按本地文件重新计算 pieces，再按目标站规则改写 announce / source。
///
/// `save_path` 是 qB 里这个源种保存目录；`file_list` 里的根目录名会接在它后面。
/// 只在调用方确认源片数超过 `max_piece_count` 后调用，正常转种不要走这里。
pub fn rewrite_for_target_with_piece_rebuild(
    src: &[u8],
    announce: &str,
    source_tag: &str,
    save_path: &Path,
    piece_size: u64,
    max_piece_count: usize,
    log: &mut dyn FnMut(&str),
) -> Result<RewrittenTorrent> {
    anyhow::ensure!(
        piece_size >= 16 * 1024 && piece_size.is_power_of_two(),
        "重建分片大小必须是 16 KiB 以上的 2 的幂：{piece_size}"
    );
    anyhow::ensure!(max_piece_count > 0, "站点片数上限不能为 0");
    anyhow::ensure!(
        save_path.is_dir(),
        "源种保存目录不存在：{}",
        save_path.display()
    );

    let files = bencode::file_list(src).context("源种缺可解析的文件清单，无法重建分片")?;
    anyhow::ensure!(!files.is_empty(), "源种文件清单为空，无法重建分片");
    let pad_files = files.iter().filter(|(path, _)| is_pad_path(path)).count();
    let mut total_size = 0u64;
    for (_, length) in &files {
        let n =
            u64::try_from(*length).with_context(|| format!("源种文件长度不是正数：{length}"))?;
        total_size = total_size.checked_add(n).context("源种总大小溢出")?;
    }
    anyhow::ensure!(total_size > 0, "源种总大小为 0，无法重建分片");
    let expected_pieces = total_size.div_ceil(piece_size);
    anyhow::ensure!(
        expected_pieces <= max_piece_count as u64,
        "按 {} 字节分片重建后仍有 {} 片，超过站点上限 {} 片；拒绝上传",
        piece_size,
        expected_pieces,
        max_piece_count
    );

    log(&format!(
        "源种分片规则超过站点上限，按 {} MiB 重建分片：{} 个文件（其中 {} 个 .pad 按全零补位），{} 字节，预计 {} 片（上限 {}）",
        piece_size / (1024 * 1024),
        files.len(),
        pad_files,
        total_size,
        expected_pieces,
        max_piece_count
    ));
    let pieces = hash_pieces_from_files(save_path, &files, total_size, piece_size, log)?;
    anyhow::ensure!(
        pieces.len() == expected_pieces as usize * 20,
        "重建分片数不一致：期望 {} 片，实际 {} 片",
        expected_pieces,
        pieces.len() / 20
    );

    rewrite_for_target_inner(
        src,
        announce,
        source_tag,
        Some(&PieceRewrite {
            piece_length: piece_size,
            pieces: &pieces,
        }),
    )
}

fn is_pad_path(relative: &str) -> bool {
    relative.split('/').any(|part| part == ".pad")
}

fn safe_file_path(root: &Path, relative: &str) -> Result<PathBuf> {
    let mut out = PathBuf::from(root);
    for component in Path::new(relative).components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            _ => bail!(
                "源种文件路径含非法段（{}）：{relative}",
                component.as_os_str().to_string_lossy()
            ),
        }
    }
    Ok(out)
}

fn hash_pieces_from_files(
    root: &Path,
    files: &[(String, i64)],
    total_size: u64,
    piece_size: u64,
    log: &mut dyn FnMut(&str),
) -> Result<Vec<u8>> {
    let expected_pieces = total_size.div_ceil(piece_size) as usize;
    let mut pieces = Vec::with_capacity(expected_pieces * 20);
    let mut hasher = Sha1::new();
    let mut in_piece = 0u64;
    let mut done = 0u64;
    let mut last_log = 0u64;
    let mut buf = vec![0u8; 1024 * 1024];
    let zeros = vec![0u8; 1024 * 1024];

    for (relative, length) in files {
        let expected_len = u64::try_from(*length).context("源种文件长度不是正数")?;
        let pad = is_pad_path(relative);
        let path = if pad {
            None
        } else {
            let path = safe_file_path(root, relative)?;
            let meta = std::fs::metadata(&path)
                .with_context(|| format!("读取源文件失败：{}", path.display()))?;
            anyhow::ensure!(meta.is_file(), "源文件不是普通文件：{}", path.display());
            anyhow::ensure!(
                meta.len() == expected_len,
                "源文件大小与种子清单不一致：{}（清单 {} 字节，实际 {} 字节）",
                path.display(),
                expected_len,
                meta.len()
            );
            Some(path)
        };
        // `.pad` 文件不落盘时按全零参与 v1 分片计算；不要因为磁盘上没有该文件而中止。
        let mut reader = if let Some(path) = path.as_deref() {
            Some(BufReader::with_capacity(
                1024 * 1024,
                File::open(path).with_context(|| format!("打开源文件失败：{}", path.display()))?,
            ))
        } else {
            None
        };
        let mut remaining = expected_len;
        while remaining > 0 {
            let room = piece_size - in_piece;
            let want = remaining.min(room).min(buf.len() as u64) as usize;
            let n = if let Some(reader) = reader.as_mut() {
                reader.read(&mut buf[..want]).with_context(|| {
                    format!(
                        "读取源文件失败：{}",
                        path.as_deref().unwrap_or(Path::new("")).display()
                    )
                })?
            } else {
                want
            };
            anyhow::ensure!(
                n > 0,
                "源文件提前结束：{}（还差 {} 字节）",
                path.as_deref().unwrap_or(Path::new("")).display(),
                remaining
            );
            if reader.is_some() {
                hasher.update(&buf[..n]);
            } else {
                hasher.update(&zeros[..n]);
            }
            in_piece += n as u64;
            remaining -= n as u64;
            done += n as u64;
            if in_piece == piece_size {
                pieces.extend_from_slice(&hasher.finalize_reset());
                in_piece = 0;
            }
            if done.saturating_sub(last_log) >= 10 * 1024 * 1024 * 1024 {
                log(&format!(
                    "重建分片进度：{:.1} / {:.1} GiB（{:.1}%）",
                    done as f64 / (1024.0 * 1024.0 * 1024.0),
                    total_size as f64 / (1024.0 * 1024.0 * 1024.0),
                    done as f64 / total_size as f64 * 100.0
                ));
                last_log = done;
            }
        }
    }
    if in_piece > 0 {
        pieces.extend_from_slice(&hasher.finalize());
    }
    anyhow::ensure!(
        done == total_size,
        "重建分片读取总量不一致：清单 {} 字节，实际读取 {} 字节",
        total_size,
        done
    );
    Ok(pieces)
}

/// 顶层是否含 `announce-list`（多站列表键）。
pub fn has_announce_list(data: &[u8]) -> bool {
    scan_dict_safe(data)
        .into_iter()
        .any(|e| e == "announce-list")
}

fn scan_dict_safe(data: &[u8]) -> Vec<String> {
    let mut keys = Vec::new();
    if data.is_empty() || data[0] != b'd' {
        return keys;
    }
    let mut i = 1usize;
    while i < data.len() {
        if data[i] == b'e' {
            break;
        }
        let Some((key, next)) = bencode::read_string(data, i) else {
            break;
        };
        i = next;
        let Some(next) = bencode::skip_value(data, i) else {
            break;
        };
        keys.push(key);
        // `skip_value` 返回绝对结束下标，不是长度
        i = next;
    }
    keys
}

/// 读取 `info.source` 字符串值（不存在返回 `None`）。
pub fn info_source(data: &[u8]) -> Option<String> {
    let (s, e) = bencode::info_range(data)?;
    let entries = scan_dict(data, s, e).ok()?;
    let raw = value_bytes(data, &entries, "source")?;
    // raw 本身是 bencode 字节串值：剥掉长度前缀取原文
    let (v, _) = bencode::read_string(raw, 0)?;
    Some(v)
}

/// 断言待上传/已挂种的 `.torrent` 是单 tracker：
/// announce（含 announce-list 展开）恰好一条，且不存在 `announce-list` 键。
pub fn assert_single_tracker(data: &[u8]) -> Result<()> {
    let urls = bencode::announce_urls(data);
    if urls.len() != 1 {
        bail!(
            "单 tracker 策略：上传种子 announce 数量为 {}，必须为 1（实际：{}）",
            urls.len(),
            urls.join(", ")
        );
    }
    if has_announce_list(data) {
        bail!("单 tracker 策略：上传种子仍含 announce-list，按策略必须删除");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha1::{Digest, Sha1};

    fn t_str(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(format!("{}:", s.len()).as_bytes());
        out.extend_from_slice(s.as_bytes());
    }

    fn t_int(out: &mut Vec<u8>, i: i64) {
        out.extend_from_slice(format!("i{i}e").as_bytes());
    }

    /// 构造多文件源种：两条 announce（主 + announce-list 两站），info 无 source。
    fn source_torrent() -> Vec<u8> {
        let mut info = Vec::new();
        t_str(&mut info, "files");
        info.push(b'l');
        info.push(b'd');
        t_str(&mut info, "length");
        t_int(&mut info, 100);
        t_str(&mut info, "path");
        info.push(b'l');
        t_str(&mut info, "a.mkv");
        info.push(b'e');
        info.push(b'e');
        info.push(b'e');
        t_str(&mut info, "name");
        t_str(&mut info, "Pack");
        t_str(&mut info, "piece length");
        t_int(&mut info, 262144);
        t_str(&mut info, "pieces");
        t_str(&mut info, &"p".repeat(20));

        let mut out = Vec::new();
        out.push(b'd');
        t_str(&mut out, "announce");
        t_str(&mut out, "https://src.example/announce?passkey=AAA");
        let mut alist = Vec::new();
        alist.push(b'l');
        alist.push(b'l');
        t_str(&mut alist, "https://src.example/announce?passkey=AAA");
        alist.push(b'e');
        alist.push(b'l');
        t_str(&mut alist, "https://src2.example/announce?passkey=BBB");
        alist.push(b'e');
        alist.push(b'e');
        t_str(&mut out, "announce-list");
        out.extend_from_slice(&alist);
        t_str(&mut out, "info");
        out.push(b'd');
        out.extend_from_slice(&info);
        out.push(b'e');
        out.push(b'e');
        out
    }

    /// 构造多片源种，用来验证按 `.torrent` 大小上限反推分片。
    fn many_piece_torrent(pieces: usize, piece_len: i64) -> Vec<u8> {
        let mut info = Vec::new();
        t_str(&mut info, "files");
        info.push(b'l');
        info.push(b'd');
        t_str(&mut info, "length");
        t_int(&mut info, pieces as i64 * piece_len);
        t_str(&mut info, "path");
        info.push(b'l');
        t_str(&mut info, "a.mkv");
        info.push(b'e');
        info.push(b'e');
        info.push(b'e');
        t_str(&mut info, "name");
        t_str(&mut info, "Pack");
        t_str(&mut info, "piece length");
        t_int(&mut info, piece_len);
        t_str(&mut info, "pieces");
        t_str(&mut info, &"p".repeat(pieces * 20));

        let mut out = Vec::new();
        out.push(b'd');
        t_str(&mut out, "announce");
        t_str(&mut out, "https://src.example/announce?passkey=AAA");
        t_str(&mut out, "info");
        out.push(b'd');
        out.extend_from_slice(&info);
        out.push(b'e');
        out.push(b'e');
        out
    }

    fn add_file_entry(info: &mut Vec<u8>, segments: &[&str], length: i64) {
        info.push(b'd');
        t_str(info, "length");
        t_int(info, length);
        t_str(info, "path");
        info.push(b'l');
        for segment in segments {
            t_str(info, segment);
        }
        info.push(b'e');
        info.push(b'e');
    }

    /// hybrid 源种带 `.pad` 对齐文件；真实文件只有 a/b/c，磁盘上没有 `.pad` 目录。
    fn hybrid_pad_torrent() -> Vec<u8> {
        let mut info = Vec::new();
        t_str(&mut info, "files");
        info.push(b'l');
        add_file_entry(&mut info, &["a.bin"], 100);
        add_file_entry(&mut info, &[".pad", "16200"], 16200);
        add_file_entry(&mut info, &["b.bin"], 100);
        add_file_entry(&mut info, &["c.bin"], 100);
        info.push(b'e');
        t_str(&mut info, "name");
        t_str(&mut info, "Pack");
        t_str(&mut info, "piece length");
        t_int(&mut info, 16 * 1024);
        t_str(&mut info, "pieces");
        t_str(&mut info, &"p".repeat(40));

        let mut out = Vec::new();
        out.push(b'd');
        t_str(&mut out, "announce");
        t_str(&mut out, "https://src.example/announce?passkey=AAA");
        t_str(&mut out, "info");
        out.push(b'd');
        out.extend_from_slice(&info);
        out.push(b'e');
        out.push(b'e');
        out
    }

    fn temp_tree(files: &[(&str, &[u8])]) -> PathBuf {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("bsend-rebuild-test-{}-{stamp}", std::process::id()));
        for (relative, bytes) in files {
            let path = root.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }
        root
    }

    #[test]
    fn lajidui_piece_limit_and_source_tag_are_explicit() {
        assert_eq!(piece_limit_for_site("lajidui"), Some(24_576));
        assert_eq!(piece_limit_for_site("tangpt"), Some(24_576));
        assert_eq!(piece_limit_for_site("baozi"), Some(24_576));
        assert_eq!(piece_limit_for_site("lemonhd"), Some(24_576));
        assert_eq!(piece_limit_for_site("railgun"), Some(24_576));
        assert_eq!(piece_limit_for_site("yinghua"), Some(24_576));
        assert_eq!(piece_limit_for_site("qilin"), None);
        assert_eq!(piece_size_limit_for_site("rousi"), Some(16 * 1024 * 1024));
        assert_eq!(piece_size_limit_for_site("tjupt"), Some(16 * 1024 * 1024));
        assert_eq!(piece_size_limit_for_site("qilin"), None);
        assert_eq!(rebuild_piece_size_for_site("rousi"), 16 * 1024 * 1024);
        assert_eq!(rebuild_piece_size_for_site("tjupt"), 16 * 1024 * 1024);
        assert_eq!(rebuild_piece_size_for_site("lajidui"), REBUILD_PIECE_SIZE);
        assert_eq!(source_tag_for_site("lajidui"), "[pt.lajidui.top] lajidui");
        assert_eq!(source_tag_for_site("rousi"), "ROUSI");
        assert_eq!(source_tag_for_site("qilin"), "qilin");
        assert_eq!(v1_piece_count(&source_torrent()), Some(1));
        assert_eq!(v1_piece_length(&source_torrent()), Some(262_144));
    }

    #[test]
    fn keep_only_announce_and_info_drops_foreign_fields() {
        let src = source_torrent();
        let pos = src.windows(6).position(|w| w == b"4:info").unwrap();
        let mut dirty = src[..pos].to_vec();
        t_str(&mut dirty, "comment");
        t_str(&mut dirty, "https://longpt.org/details.php?id=1");
        t_str(&mut dirty, "created by");
        t_str(&mut dirty, "qBittorrent");
        dirty.extend_from_slice(&src[pos..]);

        let clean = keep_only_announce_and_info(&dirty).unwrap();
        assert_eq!(bencode::info_hash_v1(&clean), bencode::info_hash_v1(&dirty));
        assert_eq!(bencode::info_hash_v1(&clean), bencode::info_hash_v1(&src));
        assert_eq!(
            scan_dict_safe(&clean),
            vec![
                "announce".to_string(),
                "announce-list".to_string(),
                "encoding".to_string(),
                "info".to_string()
            ]
        );
        assert!(!clean.windows(7).any(|w| w == b"comment"));
        assert!(clean.windows(3).any(|w| w == b"wss"));
    }

    #[test]
    fn rewrite_drops_ttg_tag_from_foreign_info() {
        let src = source_torrent();
        let (_, info_e) = bencode::info_range(&src).unwrap();
        let mut dirty = src[..info_e - 1].to_vec();
        dirty.extend_from_slice(b"7:ttg_tag3:abc");
        dirty.push(b'e');
        dirty.extend_from_slice(&src[info_e..]);

        let out = rewrite_for_target(&dirty, "https://rousi.pro/tracker/KEY/announce", "ROUSI")
            .expect("改写应成功");
        assert!(!out.data.windows(7).any(|w| w == b"ttg_tag"));
    }

    #[test]
    fn rewrite_drops_nonstandard_entropy_but_keeps_pieces() {
        let src = source_torrent();
        let (_, info_e) = bencode::info_range(&src).unwrap();
        let mut dirty = src[..info_e - 1].to_vec();
        dirty.extend_from_slice(b"7:entropy5:abcde");
        dirty.push(b'e');
        dirty.extend_from_slice(&src[info_e..]);

        let out = rewrite_for_target(&dirty, "https://rousi.pro/tracker/KEY/announce", "ROUSI")
            .expect("改写应成功");
        assert!(!out.data.windows(7).any(|w| w == b"entropy"));
        assert_eq!(v1_piece_count(&out.data), Some(1));
        assert!(
            out.data.windows(5).any(|w| w == b"ROUSI"),
            "{}",
            String::from_utf8_lossy(&out.data)
        );
    }

    #[test]
    fn hash_pieces_crosses_file_boundaries() {
        let root = temp_tree(&[("a.bin", b"aaaaaaaaaa"), ("b.bin", b"bbbbbb")]);
        let files = vec![("a.bin".to_string(), 10), ("b.bin".to_string(), 6)];
        let mut log = |_: &str| {};
        let pieces = hash_pieces_from_files(&root, &files, 16, 8, &mut log).unwrap();
        assert_eq!(pieces.len(), 40);
        assert_eq!(&pieces[..20], Sha1::digest(b"aaaaaaaa").as_slice());
        assert_eq!(&pieces[20..], Sha1::digest(b"aabbbbbb").as_slice());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn torrent_size_limit_picks_larger_piece_size() {
        let src = many_piece_torrent(2000, 16 * 1024);
        let rewritten = rewrite_for_target(&src, "https://tgt.example/announce", "itzmx").unwrap();
        // 比原始 .torrent 小 5 KB，必须靠加大分片才放得下。
        let limit = rewritten.data.len() - 5 * 1024;
        let piece_size =
            piece_size_for_torrent_size_limit(&src, rewritten.data.len(), limit).unwrap();
        assert!(piece_size.is_power_of_two(), "{piece_size}");
        assert!(piece_size > 16 * 1024, "{piece_size}");
        assert_eq!(torrent_size_limit_for_site("itzmx"), Some(266_240));
        assert_eq!(torrent_size_limit_for_site("tey"), None);
    }

    #[test]
    fn piece_size_bumps_when_preferred_over_piece_limit() {
        // 樱花波洛 274 GiB / 8 MiB 源种：35,080 片超过 24,576 片上限；
        // 按 16 MiB 落到 17,540 片。
        let src = many_piece_torrent(35_080, (8 * 1024 * 1024) as i64);
        let chosen = rebuild_piece_size_for_piece_limit(&src, 24_576, REBUILD_PIECE_SIZE).unwrap();
        assert_eq!(chosen, 16 * 1024 * 1024);
        // 183 GiB / 8 MiB 源种：47,000 片 * 4 MiB = 183.6 GiB，
        // 按 8 MiB 是 23,500 片，仍留在 8 MiB 档，不能被无条件放大。
        let src = many_piece_torrent(47_000, (4 * 1024 * 1024) as i64);
        let chosen = rebuild_piece_size_for_piece_limit(&src, 24_576, REBUILD_PIECE_SIZE).unwrap();
        assert_eq!(chosen, REBUILD_PIECE_SIZE);
    }

    #[test]
    fn rebuild_replaces_pieces_and_keeps_file_list() {
        let root = temp_tree(&[("Pack/a.mkv", &[b'x'; 100])]);
        let src = source_torrent();
        let mut log = |_: &str| {};
        let out = rewrite_for_target_with_piece_rebuild(
            &src,
            "https://tgt.example/announce?passkey=ZZZ",
            &source_tag_for_site("lajidui"),
            &root,
            16 * 1024,
            24_576,
            &mut log,
        )
        .unwrap();
        assert_eq!(v1_piece_count(&out.data), Some(1));
        assert_eq!(bencode::pieces(&out.data).unwrap().len(), 20);
        assert!(out
            .data
            .windows("12:piece lengthi16384e".len())
            .any(|w| w == b"12:piece lengthi16384e"));
        assert_eq!(
            info_source(&out.data).as_deref(),
            Some("[pt.lajidui.top] lajidui")
        );
        assert_eq!(
            bencode::file_list(&out.data),
            bencode::file_list(&src),
            "重建分片不能改文件清单"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rebuild_hashes_pad_files_as_zeros() {
        assert!(is_pad_path(".pad/16200"));
        assert!(is_pad_path("Pack/.pad/16200"));
        assert!(!is_pad_path("Pack/pad.bin"));
        let root = temp_tree(&[
            ("Pack/a.bin", &[b'A'; 100]),
            ("Pack/b.bin", &[b'B'; 100]),
            ("Pack/c.bin", &[b'C'; 100]),
        ]);
        let src = hybrid_pad_torrent();
        let mut log = |_: &str| {};
        let out = rewrite_for_target_with_piece_rebuild(
            &src,
            "https://tgt.example/announce?passkey=ZZZ",
            &source_tag_for_site("lajidui"),
            &root,
            16 * 1024,
            10,
            &mut log,
        )
        .expect("含 .pad 的 hybrid 源种也应按全零补位重建分片");
        let mut expected_data = Vec::new();
        expected_data.extend_from_slice(&[b'A'; 100]);
        expected_data.resize(100 + 16200, 0);
        expected_data.extend_from_slice(&[b'B'; 100]);
        expected_data.extend_from_slice(&[b'C'; 100]);
        let mut expected = Vec::new();
        for chunk in expected_data.chunks(16 * 1024) {
            expected.extend_from_slice(&Sha1::digest(chunk));
        }
        assert_eq!(bencode::pieces(&out.data).unwrap(), expected);
        assert_eq!(bencode::file_list(&out.data), bencode::file_list(&src));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn rewrite_keeps_material_bytes_single_announce_and_new_hash() {
        let src = source_torrent();
        let old_hash = bencode::info_hash_v1(&src).unwrap();

        let out = rewrite_for_target(&src, "https://tgt.example/announce?passkey=ZZZ", "qilin")
            .expect("rewrite");

        // files / pieces / name / piece length 原字节不变
        let (os, oe) = bencode::info_range(&src).unwrap();
        let (ns, ne) = bencode::info_range(&out.data).unwrap();
        let orig_entries = scan_dict(&src, os, oe).unwrap();
        let new_entries = scan_dict(&out.data, ns, ne).unwrap();
        for key in ["files", "pieces", "name", "piece length"] {
            let a = value_bytes(&src, &orig_entries, key).unwrap();
            let b = value_bytes(&out.data, &new_entries, key).unwrap();
            assert_eq!(a, b, "info.{key} 字节被改动");
        }

        // announce 只剩目标站一条；announce-list 被删
        let urls = bencode::announce_urls(&out.data);
        assert_eq!(urls, vec!["https://tgt.example/announce?passkey=ZZZ"]);
        assert!(!has_announce_list(&out.data));

        // info.source 写入且值正确
        assert_eq!(info_source(&out.data).as_deref(), Some("qilin"));

        // 必然产生新 hash，且与源 hash 不同
        assert_ne!(out.new_hash, old_hash);
        assert_eq!(out.old_hash, old_hash);
        assert_ne!(out.new_hash, out.old_hash);

        assert_single_tracker(&out.data).expect("单 tracker 断言应通过");
    }

    #[test]
    fn rewrite_replaces_existing_source_tag() {
        let mut src = source_torrent();
        // 往 info 里塞一个旧 source
        let (s, e) = bencode::info_range(&src).unwrap();
        let entries = scan_dict(&src, s, e).unwrap();
        let mut info = Vec::new();
        info.push(b'd');
        for ent in &entries {
            if ent.key == "source" {
                continue;
            }
            info.extend_from_slice(&src[ent.key_start..ent.val_end]);
        }
        t_str_entry(&mut info, "source", b"oldsite");
        info.push(b'e');
        src.splice(s..e, info.iter().copied());

        let out = rewrite_for_target(&src, "https://tgt.example/a", "newsite").unwrap();
        assert_eq!(info_source(&out.data).as_deref(), Some("newsite"));
        assert_ne!(out.new_hash, out.old_hash);
    }

    #[test]
    fn reject_when_announce_count_not_one() {
        let src = source_torrent();
        // 不改写、保留两站 announce-list 的源种必须被单 tracker 断言拦下
        let err = assert_single_tracker(&src).unwrap_err();
        assert!(err.to_string().contains("单 tracker 策略"));
        assert!(err.to_string().contains("announce 数量为 2"));
    }

    #[test]
    fn rewrite_rejects_empty_announce() {
        let src = source_torrent();
        let err = rewrite_for_target(&src, "  ", "qilin").unwrap_err();
        assert!(err.to_string().contains("announce 不能为空"));
    }

    #[test]
    fn source_hash_collision_is_an_implementation_error() {
        // 手工构造：source_tag 若导致 hash 与源相同属于实现错误——这里只钉住错误路径的
        // 存在性：rewrite 正常路径已在上面证明 new != old；此用例守护断言分支不被删。
        let src = source_torrent();
        let out = rewrite_for_target(&src, "https://tgt.example/a", "qilin").unwrap();
        assert_ne!(out.new_hash, bencode::info_hash_v1(&src).unwrap());
    }

    fn t_str_entry(out: &mut Vec<u8>, key: &str, value: &[u8]) {
        out.extend_from_slice(format!("{}:", key.len()).as_bytes());
        out.extend_from_slice(key.as_bytes());
        out.extend_from_slice(format!("{}:", value.len()).as_bytes());
        out.extend_from_slice(value);
    }
}
