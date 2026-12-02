//! NexusPHP 结果页/详情页解析：详情链接、种子大小、上传者、审核标记。
//! 从 `nexusphp.rs` 拆出，行为不变。

use scraper::{ElementRef, Html, Selector};
use url::Url;

use super::{
    decode_entities, name_tokens_contained, normalize_search_name, review_mark_in,
    sizes_close_with_slack, strip_tags, ReviewMark, SearchHit, TorrentPage,
};

// ---------- 结果页 / 详情页解析 ----------

/// 详情链接判定。等价 Swift `(?<![a-zA-Z_])details\.php\?id=\d+|/torrents\.php\?id=\d+`：
/// 「details 前不能是字母/下划线」是必须的——「发布成功」页里的 userdetails.php?id=
/// 是用户主页，不排除会把用户主页当成刚发的种子链接。
pub fn is_detail_href(href: &str) -> bool {
    if let Some(i) = href.find("/torrents.php?id=") {
        if href
            .as_bytes()
            .get(i + 17)
            .is_some_and(|c| c.is_ascii_digit())
        {
            return true;
        }
    }
    const D: &str = "details.php?id=";
    for (i, _) in href.match_indices(D) {
        let before_ok = href[..i]
            .chars()
            .next_back()
            .is_none_or(|c| !(c.is_ascii_alphabetic() || c == '_'));
        let after = &href[i + D.len()..];
        if before_ok && after.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            return true;
        }
    }
    false
}

/// 详情页 id（`id=(\d+)`）
pub(crate) fn detail_id(detail_url: &str) -> Option<u64> {
    let i = detail_url.find("id=")?;
    let rest = &detail_url[i + 3..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse().ok()
}

/// 相对链接补成绝对（结果页常写 details.php?id=123，不补就无法推给下载器）
pub fn resolve_url(reference: &str, base: &Url) -> String {
    match Url::parse(reference) {
        Ok(u) => u.to_string(),
        Err(_) => base
            .join(reference)
            .map(|u| u.to_string())
            .unwrap_or_else(|_| format!("{base}{reference}")),
    }
}

/// 全部 `<a>`（文档序）：href 原值 + 锚文本
fn all_anchors(doc: &Html) -> Vec<(String, String)> {
    let sel = Selector::parse("a").expect("固定选择器 a 必须能解析");
    doc.select(&sel)
        .filter_map(|el| {
            let href = el.value().attr("href")?.to_string();
            let text: String = el.text().collect::<String>();
            Some((href, text))
        })
        .collect()
}

/// 候选匹配打分（越高越优先）：精确相等 3 > 候选包含发布名 2 > 发布名包含候选 1 >
/// 中文别名常常只有 4–6 个字，`candidate_score` 的 8 字下限会直接拒掉。
/// 这类名字只做“整段包含”判断，且要求至少 4 个非 ASCII 字符，
/// 避免两三个字的常用词命中无关标题。
fn short_cjk_name_contained(candidate: &str, name: &str) -> bool {
    let c = normalize_search_name(candidate);
    let n = normalize_search_name(name);
    n.chars().count() >= 4 && n.chars().all(|ch| !ch.is_ascii()) && c.contains(&n)
}

/// 词元容忍 0。同档按覆盖比例（更接近发布名者优先）。None = 不匹配。
/// 多候选择优：同一查询常同时命中同一部片的不同版本/合集，优先取名称最贴近的。
fn candidate_score(candidate: &str, release_name: &str, relaxed: bool) -> Option<(u8, f64)> {
    let c = normalize_search_name(candidate);
    let t = normalize_search_name(release_name);
    if c.chars().count() < 8 || t.chars().count() < 8 {
        return None;
    }
    let c_len = c.chars().count() as f64;
    let t_len = t.chars().count() as f64;
    if c == t {
        return Some((3, 1.0));
    }
    if c.contains(&t) {
        return Some((2, t_len / c_len));
    }
    if t.chars().count() >= 15 && t.contains(&c) {
        return Some((1, c_len / t_len));
    }
    if relaxed && name_tokens_contained(release_name, candidate) {
        return Some((0, 0.0));
    }
    None
}

/// 结果页一行里的大小：先截取详情锚所在 `<tr>` 的上下文，再剥标签找 `12.34 GB`。
/// 版式不固定时找不到就返回 None，后续由详情页大小复核兜底。
fn result_row_size(html: &str, href: &str) -> Option<DisplaySize> {
    // 选择器把 `&amp;` 还原成 `&`，原始 HTML 里仍是转义写法；
    // 两种都要试，否则 `details.php?id=1&amp;hit=1` 永远定位不到行。
    let escaped;
    let pos = match html.find(href) {
        Some(pos) => pos,
        None => {
            escaped = href.replace('&', "&amp;");
            html.find(&escaped)?
        }
    };
    // 卡片式布局（LuckPT）把标题和大小拆在两层 `<tr>`，锚后第一个 `</tr>`
    // 落在大小列之前，按整行截会永远读不到大小；先认同行的 `data-col="size"`。
    if let Some(offset) = html[pos..].find("data-col=\"size\"") {
        let cell_start = pos + offset;
        let cell_end = html[cell_start..]
            .find("</td>")
            .map(|i| cell_start + i + 5)
            .unwrap_or_else(|| (cell_start + 240).min(html.len()));
        if let Some(size) = human_size_in_text(&strip_cells(&html[cell_start..cell_end])) {
            return Some(size);
        }
    }
    let start = html[..pos]
        .rfind("<tr")
        .unwrap_or_else(|| pos.saturating_sub(600));
    let end = html[pos..]
        .find("</tr>")
        .map(|i| pos + i + 5)
        .unwrap_or_else(|| (pos + 800).min(html.len()));
    human_size_in_text(&strip_cells(&html[start..end]))
}

/// 剥标签前给单元格之间补空格：`</td><td>` 直接相连会把标题尾部的 `5.1`
/// 和大小 `2.00` 粘成 `5.12.00`，解析出 12 GB 这种假大小。
fn strip_cells(html: &str) -> String {
    let spaced = html.replace("</td>", "</td> ").replace("</tr>", "</tr> ");
    strip_tags(&spaced)
}

fn human_size_in_text(text: &str) -> Option<DisplaySize> {
    let cleaned = text.replace(',', " ");
    let words: Vec<&str> = cleaned.split_whitespace().collect();
    for (i, word) in words.iter().enumerate() {
        // 结果行剥标签后经常长这样：`...GROUP1.00 GB`，数字和标题粘在一起。
        // 标题里也可能有数字（S01、1080p、5.1），所以词内每个数字串都要试，
        // 只接受数字后面紧接单位、或者数字就是词尾（单位在下一个词）的候选。
        for (num, suffix) in numeric_token_parts(word) {
            let unit = if suffix.is_empty() {
                words.get(i + 1).copied().unwrap_or("")
            } else {
                suffix
            };
            if unit.chars().any(|c| c.is_ascii_alphabetic()) {
                if let Some(v) = parse_human_size_display(&format!("{num} {unit}")) {
                    return Some(v);
                }
            }
        }
    }
    // 兼容 `1.00 GB` 这种数字与单位分成两个词的常规情况
    for w in words.windows(2) {
        if !w[0].chars().any(|c| c.is_ascii_digit()) {
            continue;
        }
        if let Some(v) = parse_human_size_display(&format!("{} {}", w[0], w[1])) {
            return Some(v);
        }
    }
    None
}

/// 从 token 里拆出所有“词尾数字 + 后面的单位片段”候选；`GROUP1.00` -> (`1.00`, ``)，
/// `1080p` -> (`1080`, `p`)。标题中的数字不会阻断后面真正的 `1.00 GB`。
fn numeric_token_parts(token: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    for (start, c) in token.char_indices() {
        if !c.is_ascii_digit() {
            continue;
        }
        let mut end = start;
        let mut seen_dot = false;
        for (idx, ch) in token[start..].char_indices() {
            let at = start + idx;
            if ch.is_ascii_digit() {
                end = at + ch.len_utf8();
            } else if ch == '.' && !seen_dot {
                seen_dot = true;
                end = at + 1;
            } else {
                break;
            }
        }
        if end == start {
            continue;
        }
        let num = &token[start..end];
        let rest = &token[end..];
        // 只保留“数字后就是词尾”或“数字后全是字母”的片段；带其他符号说明数字
        // 只是标题的一部分（如 5.1-GROUP），继续找后面的数字串。
        if rest.is_empty() || rest.chars().all(|c| c.is_ascii_alphabetic()) {
            out.push((num, rest));
        }
    }
    out
}

/// 结果页里的详情锚候选：(href, 文本, 行内大小)。
/// `title` 比锚文本更完整时在同 href 后面再补一条——与 Swift anchorText 的顺序一致。
fn result_candidates(html: &str) -> Vec<(String, String, Option<DisplaySize>)> {
    let doc = Html::parse_document(html);
    let sel = Selector::parse("a").expect("固定选择器 a 必须能解析");
    let mut candidates: Vec<(String, String, Option<DisplaySize>)> = Vec::new();
    for el in doc.select(&sel) {
        let Some(href) = el.value().attr("href") else {
            continue;
        };
        if !is_detail_href(href) {
            continue;
        }
        let size = result_row_size(html, href);
        let text: String = el.text().collect::<String>().trim().to_string();
        candidates.push((href.to_string(), text.clone(), size));
        if let Some(t) = el.value().attr("title") {
            let t = t.trim();
            // title 至少 12 字符且比锚文本完整才补（{12,} 且 count > text.count）
            if t.chars().count() >= 12 && t.chars().count() > text.chars().count() {
                candidates.push((href.to_string(), t.to_string(), size));
            }
        }
    }
    candidates
}

/// 搜索结果页里按名称匹配已存在种子：先按归一化互含，`relaxed` 时再按词元包含放宽。
/// 结果行的 title 属性也参与判定（站内常截断锚文本，完整名只在 title 里）。
/// 多个候选都命中时取 `candidate_score` 最高者，而不是文档序第一个。
pub fn search_name_in_results(
    html: &str,
    release_names: &[String],
    base: &Url,
    relaxed: bool,
    expected_size: Option<i64>,
) -> Option<SearchHit> {
    let candidates = result_candidates(html);
    let mut best: Option<(u8, f64, usize)> = None;
    for (idx, cand) in candidates.iter().enumerate() {
        if let (Some(expected), Some(actual)) = (expected_size, cand.2) {
            if !sizes_close_with_slack(actual.bytes, expected, Some(actual.slack_bytes)) {
                continue;
            }
        }
        for name in release_names {
            let Some((rank, ratio)) = candidate_score(&cand.1, name, relaxed) else {
                continue;
            };
            let better = match best {
                None => true,
                Some((br, brt, _)) => rank > br || (rank == br && ratio > brt),
            };
            if better {
                best = Some((rank, ratio, idx));
            }
        }
    }
    let hit = &candidates[best?.2];
    Some(SearchHit {
        detail_url: resolve_url(&hit.0, base),
        title: hit.1.clone(),
        size_bytes: hit.2.map(|s| s.bytes),
        size_slack_bytes: hit.2.map(|s| s.slack_bytes),
    })
}

/// 结果页里“同名但大小对不上”的其他版本。只给发种前人工核对做提示，
/// 不参与“站内已有”判定，也不改覆盖记录。
/// 结果行没解析出大小的不列入——没有大小就无法证明是另一个版本，宁可不说。
pub fn other_versions_in_results(
    html: &str,
    release_names: &[String],
    base: &Url,
    expected_size: Option<i64>,
) -> Vec<SearchHit> {
    let Some(expected) = expected_size else {
        return Vec::new();
    };
    let mut out: Vec<SearchHit> = matched_results(html, release_names, base)
        .into_iter()
        .filter(|hit| {
            let Some(actual) = hit.size_bytes else {
                return false;
            };
            !sizes_close_with_slack(actual, expected, hit.size_slack_bytes)
        })
        .collect();
    out.truncate(5);
    out
}

/// 结果页里名称命中（含中文短名）的所有条目，保留原始大小供调用方区分
/// “同一条”和“另一个版本”。大小没解析出来的也保留，由调用方决定是否忽略。
pub fn matched_results(html: &str, release_names: &[String], base: &Url) -> Vec<SearchHit> {
    let mut out: Vec<(String, SearchHit)> = Vec::new();
    for (href, text, size) in result_candidates(html) {
        if !release_names.iter().any(|name| {
            candidate_score(&text, name, false).is_some() || short_cjk_name_contained(&text, name)
        }) {
            continue;
        }
        let url = resolve_url(&href, base);
        let hit = SearchHit {
            detail_url: url.clone(),
            title: text.clone(),
            size_bytes: size.map(|s| s.bytes),
            size_slack_bytes: size.map(|s| s.slack_bytes),
        };
        // 同一个详情页的锚文本和 title 各来一条：保留更长的那条标题
        match out.iter_mut().find(|(seen, _)| *seen == url) {
            Some((_, existing)) if hit.title.chars().count() <= existing.title.chars().count() => {}
            Some((_, existing)) => *existing = hit,
            None => out.push((url, hit)),
        }
    }
    out.into_iter().map(|(_, hit)| hit).collect()
}

/// `h1#top` 是提示语而不是种子名：`existed=1` 页面会写“该种子已存在！”。
fn is_notice_h1(text: &str) -> bool {
    let t = text.trim();
    t.contains("该种子已存在")
        || t.contains("种子已存在")
        || t.contains("种子不存在")
        || t.contains("没有该ID")
        || t.contains("错误")
}

/// 详情页解析：标题阶梯（h1#top → #hdarea 首链 → 同 id 详情锚 → `<title>` 清洗）
/// 以及下载链接阶梯（同 id 的 download 锚 → 文本含关键词的 download.php → 空 text 的
/// download.php → .torrent 文本锚（TTG）→ 表单 → 兜底任意 download.php）。
/// Swift 里还有 override 的 torrentLinkPattern/titleStrip（站定制的最后手段），v1 不移植。
pub fn parse_torrent_page(html: &str, detail_url: &str, base: &Url) -> Option<TorrentPage> {
    parse_classic_torrent_page(html, detail_url, base)
}

/// FluxTorrent（Next.js 单页站，如好学）的详情页兜底解析。
///
/// 这类页面没有 `download.php?id=` 锚点，种子下载走
/// `GET /api/v1/torrents/<id>/download`；审核角标是页面上的“审核中”徽标。
/// 只在页面带 FluxTorrent 标记时启用，避免把普通站点的非种子页面误当详情页。
pub fn parse_flux_torrent_page(html: &str, detail_url: &str, base: &Url) -> Option<TorrentPage> {
    if !html.contains("td-head__name") && !html.contains("FluxTorrent") {
        return None;
    }
    let doc = Html::parse_document(html);
    let name_sel = Selector::parse("h1.td-head__name").ok()?;
    let mut name = doc
        .select(&name_sel)
        .next()
        .map(|el| collapse_spaces(&el.text().collect::<String>()))
        .filter(|t| !t.is_empty() && !is_notice_h1(t));
    if name.is_none() {
        let h1_sel = Selector::parse("h1").ok()?;
        name = doc
            .select(&h1_sel)
            .map(|el| collapse_spaces(&el.text().collect::<String>()))
            .find(|t| !t.is_empty() && !is_notice_h1(t));
    }
    if name.is_none() {
        let title_sel = Selector::parse("title").ok()?;
        let raw = doc.select(&title_sel).next()?.text().collect::<String>();
        let cleaned = clean_title_tag(&raw);
        // 好学的 <title> 形如 “发布名 | 好学”，站点名不是标题的一部分
        let cleaned = cleaned
            .split_once(" | ")
            .map(|(left, _)| left.trim().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or(cleaned);
        if !cleaned.is_empty() && !is_notice_h1(&cleaned) {
            name = Some(cleaned);
        }
    }
    let name = name?;
    let id: u64 = detail_url
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .and_then(|tail| tail.split(['?', '#']).next())
        .and_then(|id| id.parse().ok())?;
    let download_url = base
        .join(&format!("/api/v1/torrents/{id}/download"))
        .ok()?
        .to_string();
    Some(TorrentPage {
        name,
        download_url,
        size_bytes: None,
        size_slack_bytes: None,
        uploader_uid: None,
        uploader_name: None,
        current_uid: None,
        current_name: None,
    })
}

/// FluxTorrent 详情页的审核标记：只看页面里的详情主体，不碰 <script> 里的转义副本。
pub fn flux_review_mark(html: &str) -> Option<(ReviewMark, String)> {
    if !html.contains("td-head__name") && !html.contains("FluxTorrent") {
        return None;
    }
    let doc = Html::parse_document(html);
    let sel = Selector::parse("article.td-page, .td-head, h1.td-head__name").ok()?;
    for el in doc.select(&sel) {
        if let Some(mark) = review_mark_in(&el.html()) {
            return Some(mark);
        }
    }
    None
}

fn parse_classic_torrent_page(html: &str, detail_url: &str, base: &Url) -> Option<TorrentPage> {
    let doc = Html::parse_document(html);
    let anchors = all_anchors(&doc);
    let id = detail_id(detail_url).filter(|i| *i > 100);

    // ---- 下载链接 ----
    let mut download_url: Option<String> = None;
    let mut name_from_anchor = String::new();
    let clean = |href: &str| resolve_url(href, base);
    // 1) href 同时含 download 与当前详情页 id 的锚点（最可靠，不受版式改版影响）
    if let Some(id) = id {
        for (href, text) in &anchors {
            let t = text.trim();
            if href.contains("download")
                && href.contains(&format!("id={id}"))
                && !t.to_lowercase().starts_with("http")
            {
                name_from_anchor = t.to_string();
                download_url = Some(clean(href));
                break;
            }
        }
    }
    // 2) 文本含关键词的 download.php 锚点
    if download_url.is_none() {
        for (href, text) in &anchors {
            let t = text.trim().to_lowercase();
            if !href.contains("download.php") || t.starts_with("http") {
                continue;
            }
            if t.contains("torrent") || t.contains("种子") || t.contains("下载") {
                name_from_anchor = text.trim().to_string();
                download_url = Some(clean(href));
                break;
            }
        }
    }
    // 3) 纯图标的 download.php 锚点（新版式锚内只有 <img>，text 为空）
    if download_url.is_none() {
        for (href, text) in &anchors {
            if href.contains("download.php") && text.trim().is_empty() {
                download_url = Some(clean(href));
                break;
            }
        }
    }
    // 4) 锚文本就是 .torrent 文件名（TTG 的 /dl/<id>/<随机号> 里没有 download.php）；
    //    zip 附件的锚文本以 .zip 结尾，不会误取
    if download_url.is_none() {
        if let Some(id_str) = detail_id(detail_url).map(|i| i.to_string()) {
            for (href, text) in &anchors {
                let t = text.trim().to_lowercase();
                if t.ends_with(".torrent")
                    && href.contains(&id_str)
                    && !t.starts_with("javascript:")
                {
                    name_from_anchor = text.trim().to_string();
                    download_url = Some(clean(href));
                    break;
                }
            }
        }
    }
    // 5) 兜底：任意含 download.php 的 href
    if download_url.is_none() {
        for (href, _) in &anchors {
            if href.contains("download.php") {
                download_url = Some(clean(href));
                break;
            }
        }
    }
    let download_url = download_url?;

    // ---- 标题 ----
    let mut name: Option<String> = None;
    // 1) <h1 id="top">（LuckPT 等改版 NexusPHP）。`existed=1` 页面会把 h1 换成
    //    “该种子已存在！”这类提示，不能当种子名；跳过并走后面的真实标题兜底。
    if let Ok(sel) = Selector::parse("h1") {
        for el in doc.select(&sel) {
            if el.value().attr("id") == Some("top") {
                let t: String = collapse_spaces(&el.text().collect::<String>());
                if !t.is_empty() && !is_notice_h1(&t) {
                    name = Some(t);
                    break;
                }
            }
        }
    }
    // 2) #hdarea 内第一个链接（经典 NexusPHP）
    if name.is_none() {
        if let Ok(sel) = Selector::parse("#hdarea a") {
            if let Some(el) = doc.select(&sel).next() {
                let t: String = collapse_spaces(&el.text().collect::<String>());
                if !t.is_empty() {
                    name = Some(t);
                }
            }
        }
    }
    // 3) 页面无 h1/#hdarea 时，标题在同 id 的详情锚点内（<a title="名称" href="details.php?id=N"><b>名称</b></a>）
    if name.is_none() {
        if let Some(id) = id {
            let mine = format!("details.php?id={id}");
            let mine2 = format!("/torrents.php?id={id}");
            for (href, text) in &anchors {
                if !(href.starts_with(&mine) || href.starts_with(&mine2)) {
                    continue;
                }
                // 页内锚点（TTG 的 &filelist=1#filelist）文案是「[完整列表]」这类 UI 标签，不是标题
                if href.contains('#') {
                    continue;
                }
                let t = text.trim();
                if t.starts_with('[') && t.ends_with(']') {
                    continue;
                }
                if t.chars().count() > 2 {
                    name = Some(t.to_string());
                    break;
                }
            }
        }
    }
    // 4) <title> 清洗（"站名 :: 种子详情 \"X\" - Powered by NexusPHP" → X）
    if name.is_none() {
        if let Ok(sel) = Selector::parse("title") {
            if let Some(el) = doc.select(&sel).next() {
                let t = clean_title_tag(&el.text().collect::<String>());
                if !t.is_empty() {
                    name = Some(t);
                }
            }
        }
    }
    let name = name.unwrap_or_else(|| name_from_anchor.clone());
    if name.is_empty() {
        return None;
    }
    let (uploader_uid, uploader_name) = page_uploader(html);
    let (current_uid, current_name) = page_current_user(html);
    let size = page_size_display(html);
    Some(TorrentPage {
        name,
        download_url,
        size_bytes: size.map(|s| s.bytes),
        size_slack_bytes: size.map(|s| s.slack_bytes),
        uploader_uid,
        uploader_name,
        current_uid,
        current_name,
    })
}

/// 人类可读大小 → 字节 + 显示精度（0.01 个显示单位）。支持
/// B / KiB / KB / MiB / MB / GiB / GB / TiB / TB（1024 进制）；解析不出返回 None。
/// 站点详情页大小文本形如 `12.34 GiB` / `1,024 MB`。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DisplaySize {
    pub(super) bytes: i64,
    pub(super) slack_bytes: i64,
}

/// 只认“数字 + 显式单位”：数字前可以有不含数字的前缀（`大小：77.43`），
/// 单位可以和数字粘连（`77.43GB`）。没有单位的纯数字是日期、做种数、分辨率这类计数，
/// 一律不当大小；单位只看紧随其后的一个词，下一个词不是单位就说明这个数字不是大小。
pub(super) fn parse_human_size_display(text: &str) -> Option<DisplaySize> {
    let cleaned = text.replace(',', "");
    let tokens: Vec<&str> = cleaned.split_whitespace().collect();
    for (i, token) in tokens.iter().enumerate() {
        let Some((num, glued)) = number_with_optional_unit(token) else {
            continue;
        };
        let unit = if glued.is_empty() {
            tokens.get(i + 1)?.trim_end_matches('.')
        } else {
            glued
        };
        let Some(factor) = unit_factor(unit) else {
            continue;
        };
        let bytes = (num * factor).round() as i64;
        if bytes > 0 {
            // 站点通常只保留两位小数；0.01 个显示单位就是它的舍入粒度。
            let slack_bytes = (factor * 0.01).round() as i64;
            return Some(DisplaySize { bytes, slack_bytes });
        }
    }
    None
}

/// 把一个词拆成“数字 + 紧跟的字母后缀”：`77.43` -> (77.43, ``)，`77.43GB` -> (77.43, `GB`)，
/// `大小：77.43` -> (77.43, ``)。数字前面还带数字的词（`2024-11-23`、`S01E02`）和
/// 数字后面不是纯字母的词（`5.1-GROUP`、`1080p.x264`）都返回 None：那只是标题或日期的一部分。
fn number_with_optional_unit(token: &str) -> Option<(f64, &str)> {
    let glued_len = token
        .bytes()
        .rev()
        .take_while(|b| b.is_ascii_alphabetic())
        .count();
    let head = &token[..token.len() - glued_len];
    let start = head
        .char_indices()
        .rev()
        .take_while(|(_, c)| c.is_ascii_digit() || *c == '.')
        .last()
        .map(|(i, _)| i)?;
    if token[..start].bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    let num = head[start..].trim_end_matches('.');
    num.parse::<f64>()
        .ok()
        .map(|n| (n, &token[token.len() - glued_len..]))
}

/// 大小单位 → 字节倍数（1024 进制）；不是大小单位返回 None。
fn unit_factor(unit: &str) -> Option<f64> {
    match unit.to_ascii_lowercase().as_str() {
        "b" => Some(1.0),
        "kib" | "kb" => Some(1024.0),
        "mib" | "mb" => Some(1024.0f64.powi(2)),
        "gib" | "gb" => Some(1024.0f64.powi(3)),
        "tib" | "tb" => Some(1024.0f64.powi(4)),
        _ => None,
    }
}

/// 人类可读大小 → 字节；解析不出返回 None。
pub fn parse_human_size(text: &str) -> Option<i64> {
    parse_human_size_display(text).map(|s| s.bytes)
}

/// 从详情页 HTML 提取总大小（字节 + 显示精度）。
///
/// 先找带标签的：以「大小 / 体积 / Size」开头的单元格，取标签后的第一个带单位大小。
/// 标准 NexusPHP 把大小和类型、媒介写在同一格，整格远超下面的长度上限，只靠短单元格取不到。
/// 没有带标签的，再退回“整格只有一个带单位大小”的短单元格（值独占一格的版式）。
/// 没有单位的纯数字是日期、做种数、分辨率，一律不当大小；页眉的“上传量：1.35 TB”、
/// MediaInfo 的 `Size : 7.99 GiB`（单个文件的体积）、文件列表每一行的体积都不是种子总大小，都跳过。
pub(super) fn page_size_display(html: &str) -> Option<DisplaySize> {
    let doc = Html::parse_document(html);
    let sel = Selector::parse("td,th,span,div,li").ok()?;
    let mut bare = None;
    for el in doc.select(&sel) {
        let t: String = el.text().collect::<String>();
        let t = t.trim();
        // 没有数字的文本不可能带大小，先挡掉，省掉后面的解析。
        if t.is_empty() || !t.contains(|c: char| c.is_ascii_digit()) {
            continue;
        }
        let labelled = after_size_label(t);
        let bare_hit = if bare.is_none() && t.chars().count() <= 40 {
            bare_cell_size(t)
        } else {
            None
        };
        if labelled.is_none() && bare_hit.is_none() {
            continue;
        }
        if in_mediainfo(el) {
            continue;
        }
        if let Some(size) = labelled {
            return Some(size);
        }
        if !in_file_list_row(el) {
            bare = bare_hit;
        }
    }
    bare
}

/// 值独占一格的版式：整格必须以数字开头、就是一个带单位的大小，单位后面不能再有别的数字。
/// `77.43 GB` / `370.69GiB` / `1,024 MB` 算；`上传量:1.353 TB`、`4.945 TB 100.15 GB 50.557`
/// 是页眉的账户统计，不算。
fn bare_cell_size(text: &str) -> Option<DisplaySize> {
    let mut tokens = text.split_whitespace();
    let first = tokens.next()?;
    if !first.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let size = parse_human_size_display(text)?;
    let glued = number_with_optional_unit(first)
        .map(|(_, unit)| !unit.is_empty())
        .unwrap_or(false);
    // 单位和数字分在两个词时，第二个词是单位，不算“后面的内容”。
    if !glued {
        tokens.next();
    }
    if tokens.any(|w| w.chars().any(|c| c.is_ascii_digit())) {
        return None;
    }
    Some(size)
}

/// 单元格文本里出现「大小 / 体积 / Size」这类总大小标签时，返回标签之后的部分。
/// 不要求标签在开头：HDWinG 把类型、媒介、大小塞在同一个 `<li>` 里，只认开头会漏掉，
/// 退到后面的“相关种子”表格时就会把别的版本（16.49 GB）当成这条的大小。
fn after_size_label(text: &str) -> Option<DisplaySize> {
    const LABELS: &[&str] = &["文件大小", "file size", "大小", "体积", "容量", "size"];
    let lower = text.to_ascii_lowercase();
    for label in LABELS {
        let Some(pos) = lower.find(label) else {
            continue;
        };
        let rest = text[pos + label.len()..]
            .trim_start_matches(|c: char| c.is_whitespace() || c == ':' || c == '：');
        if let Some(size) = parse_human_size_prefix(rest) {
            return Some(size);
        }
    }
    None
}

/// 从一段文本的开头解析“数字 + 单位”，允许单位后面紧跟别的字
/// （HDWinG：`6.26 GB制作组：其他`，单位后没有空格）。
fn parse_human_size_prefix(text: &str) -> Option<DisplaySize> {
    let cleaned = text.replace(',', "");
    let bytes = cleaned.as_bytes();
    let mut i = 0;
    while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
        i += 1;
    }
    let num = cleaned[..i].trim_end_matches('.').parse::<f64>().ok()?;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let unit_start = i;
    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
        i += 1;
    }
    let factor = unit_factor(&cleaned[unit_start..i])?;
    let bytes = (num * factor).round() as i64;
    (bytes > 0).then(|| DisplaySize {
        bytes,
        slack_bytes: (factor * 0.01).round() as i64,
    })
}

/// 判断单元格是否落在 MediaInfo 块里。MediaInfo 文本块固定以 `General` 段开头，所以：
/// 往上三层内有以 `General` 开头的容器，或者自身 / 上一层带至少两个 MediaInfo 字段
/// （`Container`、`Bit rate`、`Duration`…），或者往上 8 层内有 class / id 含 `mediainfo` 的容器。
/// 标记只往上看一层：再往上就是整张信息表，简介里的 MediaInfo 也在里面，会把真正的大小那一格误伤。
fn in_mediainfo(el: ElementRef<'_>) -> bool {
    const MARKERS: &[&str] = &[
        "Complete name",
        "Container",
        "Bit rate",
        "Duration",
        "Stream size",
    ];
    let mut node = Some(el);
    for depth in 0..8 {
        let Some(cur) = node else {
            return false;
        };
        let tagged = cur
            .value()
            .classes()
            .chain(cur.value().id())
            .any(|v| v.to_ascii_lowercase().contains("mediainfo"));
        if tagged {
            return true;
        }
        if depth <= 3 {
            let text: String = cur.text().collect();
            let starts_with_general = text.trim_start().starts_with("General");
            let marker_hits = if depth <= 1 {
                MARKERS.iter().filter(|m| text.contains(**m)).count()
            } else {
                0
            };
            if starts_with_general || marker_hits >= 2 {
                return true;
            }
        }
        node = cur.parent().and_then(ElementRef::wrap);
    }
    false
}

/// 文件列表每一行都是「文件名 + 单个体积」，短小又带单位，但不是种子总大小。
/// 只看父元素这一层：同一行里出现视频文件扩展名，就说明这是文件列表。
fn in_file_list_row(el: ElementRef<'_>) -> bool {
    const EXTENSIONS: &[&str] = &[
        ".mkv", ".mp4", ".m2ts", ".ts", ".avi", ".m4v", ".iso", ".mov", ".wmv", ".mpg", ".mpeg",
        ".webm", ".flv",
    ];
    let Some(parent) = el.parent().and_then(ElementRef::wrap) else {
        return false;
    };
    let text: String = parent.text().collect();
    let lower = text.to_ascii_lowercase();
    EXTENSIONS.iter().any(|ext| lower.contains(ext))
}

/// 从详情页 HTML 提取总大小（字节）。只认带单位的大小文本；纯数字不当大小。
pub fn page_size_bytes(html: &str) -> Option<i64> {
    page_size_display(html).map(|s| s.bytes)
}

/// 从详情页 HTML 提取上传者 `(uid, 展示名)`。排除种子详情锚点本身：
/// 只认用户主页链接（`usercp.php?id=` / `userdetails.php?id=` / `details.php?uploader=`）。
pub fn page_uploader(html: &str) -> (Option<String>, Option<String>) {
    let doc = Html::parse_document(html);
    let sel = Selector::parse("a").expect("固定选择器 a 必须能解析");
    for el in doc.select(&sel) {
        let Some(href) = el.value().attr("href") else {
            continue;
        };
        let uid = uploader_uid_from_href(href);
        if let Some(uid) = uid {
            let name: String = el.text().collect::<String>().trim().to_string();
            return (Some(uid), (!name.is_empty()).then_some(name));
        }
    }
    (None, None)
}

/// 从详情页页眉识别当前登录账号 `(uid, 展示名)`。
///
/// NexusPHP 页眉通常是“欢迎回来, <a href="userdetails.php?id=…">名字</a>”。
/// 不能拿 `page_uploader` 的结果代替：那是种子发布者，别人发的种子和当前账号不是同一个人。
pub fn page_current_user(html: &str) -> (Option<String>, Option<String>) {
    for marker in [
        "欢迎回来",
        "歡迎回來",
        "Welcome back",
        "Welcome Back",
        // TJUPT 页眉是“欢迎, <a …>Schalkiii</a>”，没有“回来”两个字。
        "欢迎,",
        "歡迎,",
    ] {
        let Some(pos) = html.find(marker) else {
            continue;
        };
        if let Some((uid, name)) = user_link_after(&html[pos..]) {
            return (Some(uid), name);
        }
    }
    // 没有页眉问候语的主题：优先认 NexusPHP 标准的当前账号容器
    // `#userlink` / `#curuser`。南洋 PT 的页眉没有“欢迎回来”，但左侧用户栏和
    // 点赞区都用这两个 id 包着当前账号；不能退回“第一个用户链接”，那可能是发布者。
    let doc = Html::parse_document(html);
    let current_sel = Selector::parse("#userlink a, #curuser a")
        .expect("固定选择器 #userlink/#curuser 必须能解析");
    for el in doc.select(&current_sel) {
        let Some(href) = el.value().attr("href") else {
            continue;
        };
        if let Some(uid) = uploader_uid_from_href(href) {
            let name: String = el.text().collect::<String>().trim().to_string();
            return (Some(uid), (!name.is_empty()).then_some(name));
        }
    }
    // 再认带“用户信息/个人资料”标题的页眉图标链接。
    // 不能随便拿第一个用户链接——那可能是种子发布者。
    let title_sel = Selector::parse("a[title]").expect("固定选择器 a[title] 必须能解析");
    for el in doc.select(&title_sel) {
        let title = el.value().attr("title").unwrap_or("").to_lowercase();
        if !(title.contains("用户信息")
            || title.contains("个人资料")
            || title.contains("user details")
            || title.contains("profile"))
        {
            continue;
        }
        let Some(href) = el.value().attr("href") else {
            continue;
        };
        if let Some(uid) = uploader_uid_from_href(href) {
            return (Some(uid), None);
        }
    }
    // 认不出就返回空：宁可这轮不确认，也不能拿发布者当当前账号去同伴表里“看到自己”。
    (None, None)
}

/// 从一段 HTML 里找第一个用户主页链接，返回 `(uid, 展示名)`。
fn user_link_after(html: &str) -> Option<(String, Option<String>)> {
    const PATTERNS: &[&str] = &["userdetails.php?id=", "usercp.php?id=", "user.php?id="];
    let (start, pat_len) = PATTERNS
        .iter()
        .filter_map(|pat| html.find(pat).map(|i| (i, pat.len())))
        .min_by_key(|(i, _)| *i)?;
    let after = &html[start + pat_len..];
    let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let link_end = after.find("</a>").unwrap_or(after.len());
    let link = &after[..link_end];
    let name = link
        .find('>')
        .map(|i| strip_tags(&link[i + 1..]))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    Some((digits, name))
}

/// 站点同伴表（`viewpeerlist.php`）的摘要。只关心“当前账号在不在做种者列表里”。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PeerListSummary {
    /// 页面上写的做种者总数；解析不出为 None
    pub seeders: Option<usize>,
    /// 页面上写的下载者总数；解析不出为 None
    pub leechers: Option<usize>,
    /// 当前账号是否出现在做种者表格里
    pub self_seeding: bool,
}

/// 解析 `viewpeerlist.php` 返回的同伴表。
///
/// 页面结构：`<b>N 做种者</b>` → 做种者表 → `<b>M 下载者</b>` → 下载者表。
/// 优先认表头同时写着“用户”和“客户端”的表，避开带当前账号链接的页眉/导航表；
/// 认不出表头再退回第一张表。只看做种者表，避免把“当前账号正在下载”误当成“正在做种”。
pub fn parse_peerlist(
    html: &str,
    self_uid: Option<&str>,
    self_name: Option<&str>,
) -> PeerListSummary {
    let doc = Html::parse_document(html);
    let count = |suffixes: &[&str]| -> Option<usize> {
        let sel = Selector::parse("b").expect("固定选择器 b 必须能解析");
        doc.select(&sel).find_map(|el| {
            let text: String = el.text().collect::<String>();
            let text = text.trim();
            suffixes.iter().find_map(|suffix| {
                let head = text.strip_suffix(suffix)?.trim();
                head.parse::<usize>().ok()
            })
        })
    };
    let seeders = count(&["做种者", "做種者"]);
    let leechers = count(&["下载者", "下載者"]);
    // 认不出做种者数字时不能猜：第一张表可能是下载者表，猜错会把“正在下载”当成“正在做种”。
    if seeders.unwrap_or(0) == 0 {
        return PeerListSummary {
            seeders,
            leechers,
            self_seeding: false,
        };
    }
    let table_sel = Selector::parse("table").expect("固定选择器 table 必须能解析");
    let colhead_sel = Selector::parse("td.colhead").expect("固定选择器 td.colhead 必须能解析");
    let tables: Vec<_> = doc.select(&table_sel).collect();
    // 有页眉/导航表的主题，第一张表可能只是导航，里面也带当前账号链接；
    // 先认表头同时写着“用户”和“客户端”的同伴表，认不出再退回第一张（紧凑页面没有表头）。
    let table = tables
        .iter()
        .find(|t| {
            let headers: String = t
                .select(&colhead_sel)
                .map(|c| c.text().collect::<String>())
                .collect();
            headers.contains("用户") && headers.contains("客户端")
                || headers.contains("用戶") && headers.contains("用戶端")
        })
        .or_else(|| tables.first());
    let Some(table) = table else {
        return PeerListSummary {
            seeders,
            leechers,
            self_seeding: false,
        };
    };
    let row_sel = Selector::parse("tr").expect("固定选择器 tr 必须能解析");
    let link_sel = Selector::parse("a").expect("固定选择器 a 必须能解析");
    let cell_sel = Selector::parse("td").expect("固定选择器 td 必须能解析");
    let mut self_seeding = false;
    for row in table.select(&row_sel) {
        let link = row.select(&link_sel).find_map(|link| {
            let href = link.value().attr("href")?;
            let uid = uploader_uid_from_href(href)?;
            let name: String = link.text().collect::<String>().trim().to_string();
            Some((uid, name))
        });
        let uid_hit = matches!((link.as_ref().map(|(uid, _)| uid.as_str()), self_uid), (Some(a), Some(b)) if a == b);
        let name_hit = link
            .as_ref()
            .map(|(_, name)| name.as_str())
            .filter(|name| !name.is_empty())
            .is_some_and(|name| self_name.is_some_and(|n| name.eq_ignore_ascii_case(n.trim())));
        // 有些站点把当前账号做成纯文本（ubits 的同伴表就不给“自己”挂主页链接），
        // 只看 <a> 会漏掉自己。第一列是用户列，纯文本精确等于当前展示名也算命中。
        let cell_name = row
            .select(&cell_sel)
            .next()
            .map(|cell| cell.text().collect::<String>())
            .map(|text| text.split_whitespace().next().unwrap_or("").to_string())
            .filter(|name| !name.is_empty());
        let cell_hit = cell_name
            .as_deref()
            .is_some_and(|name| self_name.is_some_and(|n| name.eq_ignore_ascii_case(n.trim())));
        if uid_hit || name_hit || cell_hit {
            self_seeding = true;
            break;
        }
    }
    PeerListSummary {
        seeders,
        leechers,
        self_seeding,
    }
}

/// 从链接 href 里取上传者 uid；种子详情锚（`details.php?id=`）与导航链接不参与。
fn uploader_uid_from_href(href: &str) -> Option<String> {
    const PATTERNS: &[&str] = &[
        "usercp.php?id=",
        "userdetails.php?id=",
        "user.php?id=",
        "details.php?uploader=",
    ];
    for pat in PATTERNS {
        if let Some(p) = href.find(pat) {
            let after = &href[p + pat.len()..];
            let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() {
                return Some(digits);
            }
        }
    }
    None
}

/// 从 Cookie 头提取当前账号 uid：NexusPHP 家族常见 `c_secure_uid=` / `uid=` / `myuid=`。
/// 提取不到返回 None（上传者维度跳过核对，不算冲突）。
pub fn current_uid_from_cookie(cookie: &str) -> Option<String> {
    for pair in cookie.split(';') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        let k = k.trim().to_ascii_lowercase();
        if matches!(k.as_str(), "c_secure_uid" | "uid" | "myuid") {
            let digits: String = v
                .trim()
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if !digits.is_empty() {
                return Some(digits);
            }
        }
    }
    None
}

pub(super) fn collapse_spaces(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// `<title>` 文本清洗（Swift parseDetail 的 title 兜底段）
fn clean_title_tag(raw: &str) -> String {
    let mut t = collapse_spaces(&decode_entities(raw));
    // "站名 :: 种子详情 \"X\"" / TTG 的 "TTG :: 种子 \"X\" 的详情"：优先取引号里的
    let trimmed = t.trim();
    let quoted = |open: char, close: char| -> Option<String> {
        let s = trimmed.find(open)?;
        let e = trimmed[s + open.len_utf8()..].find(close)? + s + open.len_utf8();
        Some(trimmed[s + open.len_utf8()..e].trim().to_string())
    };
    if let Some(q) = quoted('"', '"').or_else(|| quoted('“', '”')) {
        if !q.is_empty() {
            t = q;
        }
    } else {
        // "站名 :: " 前缀
        if let Some(i) = t.find("::") {
            t = t[i + 2..].trim().to_string();
        }
        if let Some(i) = t.find("种子详情") {
            t = t[i + "种子详情".len()..].trim().to_string();
        }
        if let Some(i) = t.rfind("的详情") {
            t.truncate(i);
        }
        if let Some(i) = t.find("- Powered by NexusPHP") {
            t.truncate(i);
        }
    }
    t.trim_matches(|c: char| matches!(c, '"' | '“' | '”' | '\'' | ' '))
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_user_comes_from_welcome_header_not_uploader() {
        let html = r#"
            <div>欢迎回来, <span class="nowrap"><a href="https://pandapt.net/userdetails.php?id=10265" class='User_Name'><b>Schalkiii</b></a></span> [<a href="logout.php">退出</a>]</div>
            <div>由 <a href="https://pandapt.net/userdetails.php?id=999" class='User_Name'><b>someone-else</b></a> 发布</div>
        "#;
        assert_eq!(
            page_current_user(html),
            (Some("10265".to_string()), Some("Schalkiii".to_string()))
        );
    }

    #[test]
    fn current_user_accepts_tjupt_welcome_without_back() {
        let html = r#"
            <td class="bottom">欢迎, <span class="nowrap"><a href="userdetails.php?id=78172" target="_blank" class='PowerUser_Name'><b>Schalkiii</b></a></span> [<a href='logout.php'>退出</a>]</td>
            <div>由 <a href="userdetails.php?id=999">someone-else</a> 发布</div>
        "#;
        assert_eq!(
            page_current_user(html),
            (Some("78172".to_string()), Some("Schalkiii".to_string()))
        );
    }

    #[test]
    fn current_user_and_peerlist_support_traditional_theme() {
        let html = r#"
            <div>歡迎回來, <span class="nowrap"><a href="userdetails.php?id=22292" class='User_Name'><b>Schalkiiii</b></a></span> [<a href="logout.php">退出</a>]</div>
            <b>1 做種者</b>
            <table>
              <tr><td class="colhead">用戶</td><td class="colhead">可連接</td><td class="colhead">用戶端</td></tr>
              <tr><td><a href="userdetails.php?id=22292" class="User_Name"><b>Schalkiiii</b></a></td><td>是</td><td>qBittorrent/5.3.0</td></tr>
            </table>
            <b>0 下載者</b>
        "#;
        assert_eq!(
            page_current_user(html),
            (Some("22292".to_string()), Some("Schalkiiii".to_string()))
        );
        let summary = parse_peerlist(html, Some("22292"), Some("Schalkiiii"));
        assert_eq!(summary.seeders, Some(1));
        assert_eq!(summary.leechers, Some(0));
        assert!(summary.self_seeding);
    }

    #[test]
    fn current_user_can_come_from_header_icon_title() {
        let html = r#"
            <a href="usercp.php" title="控制面板"></a>
            <a href="/userdetails.php?id=100510" title="用户信息"></a>
            <div>由 <a href="/userdetails.php?id=999" title="用户信息"></a> 发布</div>
        "#;
        assert_eq!(page_current_user(html), (Some("100510".to_string()), None));
    }

    #[test]
    fn current_user_comes_from_nexusphp_userlink_container() {
        // 南洋 PT 没有“欢迎回来”，左侧用户栏用 #userlink 包当前账号；
        // 页面上还有发布者链接，不能把发布者当成当前账号。
        let html = r#"
            <td class="leftside">
              <span id="userlink"><span class="nowrap"><a href="userdetails.php?id=18687" class='CrazyUser_Name'><b>Schalkiii</b></a></span></span>
            </td>
            <div>由 <a href="userdetails.php?id=999" class='CrazyUser_Name'><b>someone-else</b></a> 发布于 2026-12-02</div>
        "#;
        assert_eq!(
            page_current_user(html),
            (Some("18687".to_string()), Some("Schalkiii".to_string()))
        );
    }

    #[test]
    fn peerlist_reads_seeders_table_only() {
        let html = r#"
            <b>2 做种者</b>
            <table>
              <tr><td><a href="userdetails.php?id=1" class="User_Name"><b>alice</b></a></td></tr>
              <tr><td><a href="userdetails.php?id=10265" class="User_Name"><b>Schalkiii</b></a></td></tr>
            </table>
            <b>1 下载者</b>
            <table>
              <tr><td><a href="userdetails.php?id=999" class="User_Name"><b>bob</b></a></td></tr>
            </table>
        "#;
        let summary = parse_peerlist(html, Some("10265"), Some("Schalkiii"));
        assert_eq!(summary.seeders, Some(2));
        assert_eq!(summary.leechers, Some(1));
        assert!(summary.self_seeding);
    }

    #[test]
    fn peerlist_leecher_self_does_not_count_as_seeding() {
        let html = r#"
            <b>1 做种者</b>
            <table><tr><td><a href="userdetails.php?id=1" class="User_Name"><b>alice</b></a></td></tr></table>
            <b>1 下载者</b>
            <table><tr><td><a href="userdetails.php?id=10265" class="User_Name"><b>Schalkiii</b></a></td></tr></table>
        "#;
        let summary = parse_peerlist(html, Some("10265"), Some("Schalkiii"));
        assert_eq!(summary.seeders, Some(1));
        assert!(!summary.self_seeding);
    }

    #[test]
    fn peerlist_matches_self_name_without_profile_link() {
        // ubits 会把“自己”的用户名渲染成纯文本，不给主页链接；只按 <a> 找会漏掉。
        let html = r#"
            <b>1 做种者</b>
            <table>
              <tr><td>Schalkiii</td><td>上海</td><td>100%</td><td>qBittorrent/5.3.0</td></tr>
            </table>
            <b>0 下载者</b>
        "#;
        let summary = parse_peerlist(html, Some("10537"), Some("Schalkiii"));
        assert_eq!(summary.seeders, Some(1));
        assert!(summary.self_seeding);
    }

    #[test]
    fn peerlist_skips_nav_table_before_seeders_table() {
        let html = r#"
            <b>1 做种者</b>
            <table>
              <tr><td><a href="userdetails.php?id=10265" class="User_Name"><b>Schalkiii</b></a></td></tr>
            </table>
            <table>
              <tr><td class="colhead">用户</td><td class="colhead">可连接</td><td class="colhead">客户端</td></tr>
              <tr><td><a href="userdetails.php?id=1" class="User_Name"><b>alice</b></a></td><td>是</td><td>qBittorrent</td></tr>
            </table>
            <b>0 下载者</b>
        "#;
        let summary = parse_peerlist(html, Some("10265"), Some("Schalkiii"));
        assert_eq!(summary.seeders, Some(1));
        // 第一张表只是带当前账号链接的导航表，不能据此确认在做种。
        assert!(!summary.self_seeding);
    }

    #[test]
    fn peerlist_zero_seeders_never_confirms() {
        let html = r#"
            <b>0 做种者</b>
            <b>1 下载者</b>
            <table><tr><td><a href="userdetails.php?id=10265" class="User_Name"><b>Schalkiii</b></a></td></tr></table>
        "#;
        let summary = parse_peerlist(html, Some("10265"), Some("Schalkiii"));
        assert_eq!(summary.seeders, Some(0));
        assert!(!summary.self_seeding);
    }

    #[test]
    fn hdwing_detail_uses_h2_title_and_hash_download_link() {
        // HDWinG 详情页标题在 <h2 id="top">，下载链接是 download.php?hash=…（没有 id=…）。
        // 标题走 <title> 引号清洗，下载走「文本含下载」那一级；不能因为缺 h1 就判解析失败。
        let url = "https://hdwing.org/details.php?id=837121";
        let base = Url::parse(url).unwrap();
        let name = "Resident.Evil.2026.REPACK.1080p.AMZN.WEB-DL.DDP5.1.Atmos.H.264-Kitsune";
        let html = format!(
            r#"<html><head><title>HDWinG :: 种子详情 &quot;{name}&quot;</title></head><body>
            <h2 id="top">{name}</h2>
            <a title="下载种子" href="download.php?hash=MQo4MzcxMjEKMzI3NTU5.abc"><b>下载种子</b></a>
            <li><i><b>类型：</b>电影Movie(1080p)</i><i><b>媒介：</b>WEB-DL</i><i><b>大小：</b>6.26 GB</i><i><b>制作组：</b>其他</i></li>
            <table class="more"><tr><td><a href="details.php?id=838488">4K 版本</a></td><td>16.49 GB</td></tr></table>
            </body></html>"#
        );
        let page = parse_torrent_page(&html, url, &base).expect("HDWinG 详情页应能解析");
        assert_eq!(page.name, name);
        assert_eq!(
            page.size_bytes,
            Some((6.26_f64 * 1024.0 * 1024.0 * 1024.0) as i64),
            "应取主信息里的 6.26 GB，不能取相关种子表格的 16.49 GB"
        );
        assert_eq!(
            page.download_url,
            "https://hdwing.org/download.php?hash=MQo4MzcxMjEKMzI3NTU5.abc"
        );
    }

    #[test]
    fn flux_torrent_page_without_download_anchor_is_parsed() {
        let url = "https://www.hxpt.org/torrent/23943";
        let base = Url::parse(url).unwrap();
        let name = "The Story Of Ming Lan 2018 2160P WEB-DL H.265 60fps 10bit AAC-HDSWEB";
        let html = format!(
            r#"<html><head><title>{name} | 好学</title></head><body>
            <h1 class="td-head__name font-display">{name}</h1>
            <span class="ui-badge ui-badge--warn">审核中</span>
            </body></html>"#
        );
        let page = parse_flux_torrent_page(&html, url, &base).expect("FluxTorrent 页面应能解析");
        assert_eq!(page.name, name);
        assert_eq!(
            page.download_url,
            "https://www.hxpt.org/api/v1/torrents/23943/download"
        );
        assert_eq!(
            crate::sites::nexusphp::review_mark(&html, &page.name),
            Some((
                crate::sites::nexusphp::ReviewMark::Pending,
                "审核中".to_string()
            ))
        );
        let slash_url = "https://www.hxpt.org/torrent/23943/";
        let slash_base = Url::parse(slash_url).unwrap();
        let slash_page =
            parse_flux_torrent_page(&html, slash_url, &slash_base).expect("带尾斜杠也应能解析");
        assert_eq!(
            slash_page.download_url,
            "https://www.hxpt.org/api/v1/torrents/23943/download"
        );
    }

    #[test]
    fn flux_parser_does_not_take_plain_pages() {
        let url = "https://www.hxpt.org/torrent/23943";
        let base = Url::parse(url).unwrap();
        assert!(
            parse_flux_torrent_page("<html><body>普通页面</body></html>", url, &base).is_none()
        );
    }
}

#[cfg(test)]
mod result_size_tests {
    use super::*;

    #[test]
    fn card_row_size_ignores_title_numbers() {
        // 标题尾部 `5.1` 和大小 `2.00` 在 `</td><td>` 处直接相连，
        // 旧版会粘成 `5.12.00 GB` 解析出 12 GB；必须在单元格之间补空格。
        let html = r#"<table><tr><td><a href="details.php?id=7002">Next Sohee 2022 1080p FRA Blu-ray AVC DTS-HD MA 5.1</a></td><td>2.00 GB</td></tr></table>"#;
        let size = result_row_size(html, "details.php?id=7002").unwrap();
        assert_eq!(size.bytes, 2 * 1024 * 1024 * 1024);
    }

    #[test]
    fn card_row_size_prefers_size_cell_after_title_row_closed() {
        // LuckPT 卡片布局：锚所在 `</tr>` 在大小列之前，大小在后面的
        // `data-col="size"` 单元格里，不能只看第一段。
        let html = r#"<table>
        <tr><td><a title="Show.Name.2026.2160p" href="details.php?id=3010&amp;hit=1">Show.Name.2026</a></td></tr>
        <tr><td class="rowfollow" data-col="size" data-label="大小">8.88<br />GB</td></tr>
        </table>"#;
        let size = result_row_size(html, "details.php?id=3010&hit=1").unwrap();
        assert_eq!(
            size.bytes,
            (8.88f64 * 1024.0 * 1024.0 * 1024.0).round() as i64
        );
    }
}
