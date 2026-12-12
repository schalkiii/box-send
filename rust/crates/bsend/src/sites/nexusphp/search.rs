//! NexusPHP 查询词与名称判定：查询词逐级放宽、名称互含、归一化。
//! 从 `nexusphp.rs` 拆出，行为不变。

use std::collections::HashSet;

use super::{decode_entities, strip_tags};

// ---------- 查询词阶梯 ----------

/// 候选 (查询词, 匹配基准)：全名 → 去组标签名 → 去标点词元查询 → 前 32 字截短 → 副标题（中文名）。
/// 已有种子的组标签/细节/语言可能不同，逐级放宽；严格模式只取前三条（命中要求都高，多查白等）。
pub fn query_pairs(name: &str, subtitle: &str, relaxed: bool) -> Vec<(String, String)> {
    let mut pairs = vec![(name.to_string(), name.to_string())];
    // 名字末段的组标签（-GROUP）：位置在 10 字符之后才剥，避免把标题里正常的连字符段当组标签
    if let Some(dash) = name.rfind('-') {
        if name[..dash].chars().count() > 10 {
            pairs.push((name[..dash].to_string(), name.to_string()));
        }
    }
    // 站点检索多是按词匹配，标题里的点/连字符会把一个词劈成两半：站内把 Blu-ray 写成
    // BluRay 时整名查询一条也查不到。补一条「去标点、只取前几个词」的查询词，
    // 命中与否仍由后面的名称匹配判，不会因为查询变宽就认错种子。
    if let Some(soft) = word_query(name, 6, 3, 60) {
        pairs.push((soft, name.to_string()));
    }
    if name.chars().count() > 32 {
        pairs.push((name.chars().take(32).collect(), name.to_string()));
    }
    // 副标题截到第一个括号类字符（副标题常带【中字】一类的备注尾巴）
    let mut sub = subtitle.to_string();
    for pat in ['[', '【', '（', '('] {
        if let Some(i) = sub.find(pat) {
            sub.truncate(i);
        }
    }
    let sub = sub.trim();
    if sub.chars().count() >= 6 && sub != name {
        pairs.push((sub.to_string(), sub.to_string()));
    }
    if !relaxed {
        pairs.truncate(3);
    }
    pairs
}

/// 参与名称复核的名字：查询词本身 + 发布名（归一化后同一个就不用列两遍）
pub fn match_names(queried: &str, release_name: &str) -> Vec<String> {
    if normalize_search_name(queried) == normalize_search_name(release_name) {
        vec![release_name.to_string()]
    } else {
        vec![queried.to_string(), release_name.to_string()]
    }
}

/// 查询词：只取前几个词、去掉所有标点（`wordQuery`）
pub fn word_query(
    name: &str,
    max_words: usize,
    min_words: usize,
    max_length: usize,
) -> Option<String> {
    let words: Vec<String> = name_tokens(name)
        .into_iter()
        .filter(|w| w.chars().count() >= 3)
        .collect();
    if words.len() < min_words {
        return None;
    }
    let q = words
        .iter()
        .take(max_words)
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    if q.chars().count() < 10 {
        return None;
    }
    Some(q.chars().take(max_length).collect())
}

// ---------- 名称判定 ----------

/// 两个名称是否指同一种子：归一化互含为准，`token_tolerant` 时补一条词元包含判定
pub fn search_names_match(candidate: &str, release_name: &str, token_tolerant: bool) -> bool {
    let c = normalize_search_name(candidate);
    let t = normalize_search_name(release_name);
    if c.chars().count() < 8 || t.chars().count() < 8 {
        return false;
    }
    if c.contains(&t) || (t.chars().count() >= 15 && t.contains(&c)) {
        return true;
    }
    if !token_tolerant {
        return false;
    }
    name_tokens_contained(release_name, candidate)
}

/// 发布名的每个词元都能在候选名里找到（允许缺 1 个非关键字元）。
/// 站点常见差异：截断尾部（丢组名）、标题里多插 2Audios 一类备注——都不改变「同一种子」的事实。
pub fn name_tokens_contained(name: &str, other: &str) -> bool {
    let target = comparable_name_tokens(name);
    let cand: Vec<String> = comparable_name_tokens(other);
    let cand_set: HashSet<&String> = cand.iter().collect();
    if target.len() < 4 || cand.len() < 4 {
        return false;
    }
    let mut missing: Vec<&String> = target.iter().filter(|t| !cand_set.contains(*t)).collect();
    // 站上常用「Complete」代替季集范围，并且不写年份；同一部剧的整包会被这种写法漏掉。
    // 只在“Complete 一侧没有年份、另一侧是连续季集范围”时把季集范围和年份视为等价，
    // 其他情况仍按季/集/年份关键字卡死。
    let cand_has_complete = cand.iter().any(|t| t == "complete");
    let target_has_complete = target.iter().any(|t| t == "complete");
    let cand_has_year = cand.iter().any(|t| is_year_token(t));
    let target_has_year = target.iter().any(|t| is_year_token(t));
    let complete_pack_bridge =
        (cand_has_complete && !cand_has_year && target.iter().any(|t| is_episode_range_token(t)))
            || (target_has_complete
                && !target_has_year
                && cand.iter().any(|t| is_episode_range_token(t)));
    if complete_pack_bridge {
        missing.retain(|t| !is_episode_range_token(t) && !is_year_token(t));
    }
    missing.len() <= 1 && !missing.iter().any(|t| is_discriminating_token(t))
}

fn is_year_token(t: &str) -> bool {
    let b = t.as_bytes();
    b.len() == 4
        && (t.starts_with("19") || t.starts_with("20"))
        && b[2..].iter().all(|c| c.is_ascii_digit())
}

/// 连续季集/季范围：`S01E01E41`、`S01S13`（连字符已被分词去掉）。
/// 单个 `S01E01` 只是一个季集单元，不算范围，不能拿来和 Complete 整包互相替代。
fn is_episode_range_token(t: &str) -> bool {
    let b = t.as_bytes();
    if b.len() < 4 || b[0] != b's' {
        return false;
    }
    let mut groups = 0usize;
    let mut digits_in_group = 0usize;
    let mut separators: Vec<u8> = Vec::new();
    for &c in &b[1..] {
        if c.is_ascii_digit() {
            digits_in_group += 1;
            if digits_in_group > 3 {
                return false;
            }
        } else if (c == b'e' || c == b's') && digits_in_group > 0 {
            groups += 1;
            separators.push(c);
            digits_in_group = 0;
        } else {
            return false;
        }
    }
    if digits_in_group > 0 {
        groups += 1;
    }
    groups >= 3 || (groups == 2 && separators.first() == Some(&b's'))
}

/// 季集范围里的连字符要保住：`S01E01-E41`、`S01-S13`、`E01-E41` 是同一个范围，
/// 拆成 `s01e01` + `e41` 会让 Complete 整包等价判断缺词。
fn is_episode_range_left(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    if b.get(i).is_some_and(|c| *c == b's') {
        i += 1;
        let start = i;
        while b.get(i).is_some_and(|c| c.is_ascii_digit()) {
            i += 1;
        }
        if i == start || i - start > 2 {
            return false;
        }
        if b.get(i).is_some_and(|c| *c == b'e') {
            i += 1;
            let start = i;
            while b.get(i).is_some_and(|c| c.is_ascii_digit()) {
                i += 1;
            }
            return i > start && i - start <= 3 && i == b.len();
        }
        return i == b.len();
    }
    if b.get(i).is_some_and(|c| *c == b'e') {
        i += 1;
        let start = i;
        while b.get(i).is_some_and(|c| c.is_ascii_digit()) {
            i += 1;
        }
        return i > start && i - start <= 3 && i == b.len();
    }
    false
}

fn is_episode_range_right(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    if b.get(i).is_some_and(|c| matches!(*c, b'e' | b's')) {
        i += 1;
        let start = i;
        while b.get(i).is_some_and(|c| c.is_ascii_digit()) {
            i += 1;
        }
        return i > start && i - start <= 3 && i == b.len();
    }
    let start = i;
    while b.get(i).is_some_and(|c| c.is_ascii_digit()) {
        i += 1;
    }
    i > start && i - start <= 3 && i == b.len()
}

fn normalize_hyphens(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '-' {
            let left_start = out
                .rfind(|c: char| !c.is_alphanumeric())
                .map(|p| p + c_len(&out[p..]))
                .unwrap_or(0);
            let left = out[left_start..].to_lowercase();
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_alphanumeric() {
                j += 1;
            }
            let right: String = chars[i + 1..j].iter().collect::<String>().to_lowercase();
            if !(is_episode_range_left(&left) && is_episode_range_right(&right)) {
                out.push(' ');
            }
            i += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn c_len(s: &str) -> usize {
    s.chars().next().map(char::len_utf8).unwrap_or(1)
}

/// 发布名分词：连字符在常见介质写法里当连接符（Blu-ray / WEB-DL / DTS-HD 各站写法不一），
/// 季集范围里的连字符也要保住；其他位置仍当分隔符——`x264-JING`、`AAC-JING` 必须拆成
/// 编码和组名，不能粘成 `x264jing` 这种只有一边存在的词元（否则 Complete 整包判重永远缺词）。
pub fn name_tokens(s: &str) -> Vec<String> {
    let base = strip_tags(s).to_lowercase();
    let joined = base
        .replace("blu-ray", "bluray")
        .replace("blu ray", "bluray")
        .replace("web-dl", "webdl")
        .replace("dts-hd", "dtshd")
        .replace("hd-dvd", "hddvd");
    normalize_hyphens(&joined)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| t.chars().count() >= 2)
        .map(|t| t.to_string())
        .collect()
}

/// 比对用的词元（Lagoon 压成 lagon 就查不到站点了，所以只在比对时压）
pub fn comparable_name_tokens(s: &str) -> Vec<String> {
    name_tokens(s)
        .into_iter()
        .map(|t| fold_doubled_letters(&t))
        .collect()
}

/// 站点对同一介质常有两种写法：Blu-ray / Blu Ray / BluRay。去掉分隔符后前两种都是
/// bluray，最后一种成了 blurray，「关键字元对不上」会把同一种子判成两个版本。
/// 比对用的串里压掉连续重复的字母（两边同样处理；数字不压，2006、1080p 保持原样）。
pub fn fold_doubled_letters(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev = '\0';
    for c in s.chars() {
        if c == prev && c.is_ascii_alphabetic() {
            continue;
        }
        out.push(c);
        prev = c;
    }
    out
}

/// 关键字元：季/集/年份/分辨率/编码音频对不上，说明是两个不同种子，不能算「已存在」
const DISCRIMINATING_TOKENS: &[&str] = &[
    "x264",
    "x265",
    "hevc",
    "h264",
    "h265",
    "avc",
    "vc1",
    "mpeg2",
    "av1",
    "vp9",
    "vp8",
    "xvid",
    "divx",
    "prores",
    "bluray",
    "remux",
    "webdl",
    "webrip",
    "hdtv",
    "bdrip",
    "dvdrip",
    "dvd",
    "hdcam",
    "flac",
    "lpcm",
    "pcm",
    "wav",
    "aac",
    "ac3",
    "eac3",
    "dts",
    "dtshd",
    "dtsma",
    "truehd",
    "atmos",
    "mp3",
    "opus",
    "hdr10",
    "dolbyvision",
    "imax",
    "3d",
];

pub fn is_discriminating_token(t: &str) -> bool {
    if DISCRIMINATING_TOKENS.contains(&t) {
        return true;
    }
    is_shape_token(t)
}

/// 形状字元：`^(?:s\d{1,2}|e\d{1,3}|\d{1,2}x\d{1,3}|19\d{2}|20\d{2}|\d{3,4}p|4k|uhd|sdr|hdr)$`
/// （Swift 版是正则，这里手写等价判定——不引 regex 依赖）
fn is_shape_token(t: &str) -> bool {
    if matches!(t, "4k" | "uhd" | "sdr" | "hdr") {
        return true;
    }
    let b = t.as_bytes();
    if b.is_empty() {
        return false;
    }
    let digits = |s: &[u8]| s.iter().all(|c| c.is_ascii_digit());
    // s\d{1,2} / e\d{1,3}
    if ((b[0] == b's' && b.len() <= 3) || (b[0] == b'e' && b.len() <= 4))
        && b.len() >= 2
        && digits(&b[1..])
    {
        return true;
    }
    // 连续季集/季范围：S01E01-E41 去掉连字符后是 s01e01e41，
    // S01-S13 是 s01s13。不能把这种整段当普通词元放过去，
    // 否则 relaxed 判重会把不同集数范围当成同一条。
    if b[0] == b's' && b.len() >= 4 {
        let mut groups = 0usize;
        let mut digits_in_group = 0usize;
        let mut valid = true;
        for &c in &b[1..] {
            if c.is_ascii_digit() {
                digits_in_group += 1;
                if digits_in_group > 3 {
                    valid = false;
                    break;
                }
            } else if (c == b'e' || c == b's') && digits_in_group > 0 {
                groups += 1;
                digits_in_group = 0;
            } else {
                valid = false;
                break;
            }
        }
        if valid && digits_in_group > 0 {
            groups += 1;
        }
        if valid && groups >= 2 {
            return true;
        }
    }
    // 19\d{2} | 20\d{2}
    if b.len() == 4 && (t.starts_with("19") || t.starts_with("20")) && digits(&b[2..]) {
        return true;
    }
    // \d{3,4}p
    if (b.len() == 4 || b.len() == 5) && b[b.len() - 1] == b'p' && digits(&b[..b.len() - 1]) {
        return true;
    }
    // \d{1,2}x\d{1,3}
    if let Some(x) = b.iter().position(|c| *c == b'x') {
        let tail = b.len() - x - 1;
        if (1..=2).contains(&x) && (1..=3).contains(&tail) && digits(&b[..x]) && digits(&b[x + 1..])
        {
            return true;
        }
    }
    false
}

/// 搜索名称归一化：去标签/实体、小写、只留字母数字（CJK 按字母保留）、压连续重复字母
pub fn normalize_search_name(s: &str) -> String {
    let t = decode_entities(&strip_tags(s)).to_lowercase();
    let filtered: String = t.chars().filter(|c| c.is_alphanumeric()).collect();
    fold_doubled_letters(&filtered)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_tokens_split_group_suffix_but_keep_media_hyphens() {
        assert_eq!(
            name_tokens("Show.S01.1080p.WEB-DL.x264-GROUP"),
            vec!["show", "s01", "1080p", "webdl", "x264", "group"]
        );
        assert_eq!(
            name_tokens("Movie.2023.Blu-ray.DTS-HD.MA.5.1"),
            vec!["movie", "2023", "bluray", "dtshd", "ma"]
        );
    }

    #[test]
    fn name_tokens_keep_episode_range_but_not_single_episode() {
        assert_eq!(
            name_tokens("Show.S01E01-E41.1080p"),
            vec!["show", "s01e01e41", "1080p"]
        );
        assert_eq!(
            name_tokens("Show.S01-S13.1080p"),
            vec!["show", "s01s13", "1080p"]
        );
        assert_eq!(
            name_tokens("Show.S01E01.1080p"),
            vec!["show", "s01e01", "1080p"]
        );
    }

    #[test]
    fn episode_range_token_does_not_treat_single_episode_as_range() {
        assert!(is_episode_range_token("s01e01e41"));
        assert!(is_episode_range_token("s01s13"));
        assert!(!is_episode_range_token("s01e01"));
        assert!(!is_episode_range_token("s01"));
    }
}
