//! 收件箱只读巡检：打开各站 `messages.php`，列出最近消息的标题、发件人、时间、
//! 已读/未读和粗分类。默认只 GET 列表页；带 `--bodies` 时只打开审核不通过、
//! 删种、警告、下载受限这几类消息读正文，不发站内信、不点“标记已读”、不改覆盖记录。
//!
//! 这里不把标题关键词当成审核结论：真正的状态仍以详情页审核标记为准。分类只用于
//! 让人先看到“审核通过/不通过、删种、下载受限、警告的苗头”，避免批量发种前漏看收件箱。

use std::collections::HashMap;
use std::sync::{mpsc, Arc, Mutex};

use anyhow::{anyhow, Result};
use scraper::{ElementRef, Html, Selector};
use serde::Serialize;
use url::Url;

use crate::sites::nexusphp::NexusPhp;

/// 消息粗分类。只按列表行文字判断，不读正文，不能替代详情页审核结论。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InboxKind {
    ReviewApproved,
    ReviewRejected,
    TorrentRemoved,
    DownloadRestricted,
    Warning,
    Other,
}

impl InboxKind {
    pub fn label(self) -> &'static str {
        match self {
            InboxKind::ReviewApproved => "审核通过（提示）",
            InboxKind::ReviewRejected => "审核不通过",
            InboxKind::TorrentRemoved => "删种/断种",
            InboxKind::DownloadRestricted => "下载受限",
            InboxKind::Warning => "警告/违规",
            InboxKind::Other => "其他",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxMessage {
    pub id: String,
    pub title: String,
    pub sender: String,
    pub at: String,
    pub unread: bool,
    pub kind: InboxKind,
    pub url: String,
    /// 消息正文的一行纯文本摘要；默认不打开消息，只有 `--bodies` 读到的才有。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InboxSiteReport {
    pub site: String,
    /// `ok` 或 `error`。
    pub status: String,
    pub title: String,
    /// 登录态疑似失效时为 true；错误原文仍在 `error` 里。
    pub login_expired: bool,
    pub error: String,
    pub messages: Vec<InboxMessage>,
}

/// 只保留未读消息，返回被筛掉的已读条数。终端和 JSON 都按筛完的结果输出，
/// 所以加 `--unread` 时不必再逐处判断已读标记。
pub fn retain_unread(reports: &mut [InboxSiteReport]) -> usize {
    let mut dropped = 0;
    for report in reports {
        let before = report.messages.len();
        report.messages.retain(|m| m.unread);
        dropped += before - report.messages.len();
    }
    dropped
}

/// 并发扫描一组站点。每个站最多取 `limit` 条消息；只打开 `messages.php`。
pub fn scan_sites(
    adapters: &[Arc<NexusPhp>],
    limit: usize,
    concurrency: usize,
) -> Vec<InboxSiteReport> {
    if adapters.is_empty() {
        return Vec::new();
    }
    let queue = Arc::new(Mutex::new(adapters.to_vec()));
    let (tx, rx) = mpsc::channel();
    let workers = concurrency.clamp(1, 12).min(adapters.len());
    std::thread::scope(|scope| {
        for _ in 0..workers {
            let queue = Arc::clone(&queue);
            let tx = tx.clone();
            scope.spawn(move || loop {
                let adapter = {
                    let mut q = queue.lock().unwrap_or_else(|e| e.into_inner());
                    q.pop()
                };
                let Some(adapter) = adapter else {
                    break;
                };
                if tx.send(scan_one(&adapter, limit)).is_err() {
                    break;
                }
            });
        }
        drop(tx);
    });
    let mut rows: Vec<InboxSiteReport> = rx.iter().collect();
    rows.sort_by(|a, b| a.site.cmp(&b.site));
    rows
}

fn scan_one(adapter: &NexusPhp, limit: usize) -> InboxSiteReport {
    let url = match adapter.base.join("messages.php") {
        Ok(u) => u,
        Err(e) => {
            return InboxSiteReport {
                site: adapter.site_id.clone(),
                status: "error".to_string(),
                title: String::new(),
                login_expired: false,
                error: format!("收件箱地址拼不出来：{e}"),
                messages: Vec::new(),
            }
        }
    };
    match adapter.fetch_html(url.as_str(), adapter.base.as_str()) {
        Ok(html) => InboxSiteReport {
            site: adapter.site_id.clone(),
            status: "ok".to_string(),
            title: page_title(&html),
            login_expired: false,
            error: String::new(),
            messages: parse_messages(&html, adapter.base.as_str(), limit),
        },
        Err(e) => {
            // `{e:#}` 把 anyhow 的上下文链一起带出来：只打 `{e}` 会只剩「请求没通」，
            // 看不到底层是 DNS、超时还是连接被重置。
            let error = format!("{e:#}");
            let login_expired = ["登录", "login", "signin", "returnto="]
                .iter()
                .any(|m| error.to_lowercase().contains(&m.to_lowercase()));
            InboxSiteReport {
                site: adapter.site_id.clone(),
                status: "error".to_string(),
                title: String::new(),
                login_expired,
                error,
                messages: Vec::new(),
            }
        }
    }
}

fn page_title(html: &str) -> String {
    let doc = Html::parse_document(html);
    let Ok(sel) = Selector::parse("title") else {
        return String::new();
    };
    doc.select(&sel)
        .next()
        .map(|e| collapse(e.text().collect::<Vec<_>>().join(" ")))
        .unwrap_or_default()
}

/// 解析 `messages.php` 列表。NexusPHP 的常见行是：
/// 已读图标 / 标题链接 / 发件人 / 时间 / 复选框。发件人取第 3 个 `td`，
/// 时间优先取 `span[title]`，没有再用第 4 个 `td`；不同主题列序不一致时
/// 这两项可能留空，但不拿错列硬填。
pub fn parse_messages(html: &str, base: &str, limit: usize) -> Vec<InboxMessage> {
    let doc = Html::parse_document(html);
    let Ok(link_sel) = Selector::parse("a[href*='viewmessage']") else {
        return Vec::new();
    };
    let Ok(td_sel) = Selector::parse("td") else {
        return Vec::new();
    };
    let Ok(span_sel) = Selector::parse("span[title]") else {
        return Vec::new();
    };
    let Ok(img_sel) = Selector::parse("img") else {
        return Vec::new();
    };
    let Ok(status_sel) = Selector::parse(".pm-item__status") else {
        return Vec::new();
    };
    let Ok(user_sel) = Selector::parse(".pm-item__user") else {
        return Vec::new();
    };
    let Ok(base_url) = Url::parse(base) else {
        return Vec::new();
    };

    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for link in doc.select(&link_sel) {
        let href = link.value().attr("href").unwrap_or("").trim();
        if !href.contains("action=viewmessage") {
            continue;
        }
        let title = collapse(link.text().collect::<Vec<_>>().join(" "));
        if title.is_empty() {
            continue;
        }
        let full = base_url.join(href).ok();
        let id = full
            .as_ref()
            .and_then(|u| {
                u.query_pairs()
                    .find(|(k, _)| k == "id")
                    .map(|(_, v)| v.to_string())
            })
            .or_else(|| {
                href.split("id=")
                    .nth(1)
                    .map(|s| s.split('&').next().unwrap_or(s).to_string())
            })
            .unwrap_or_default();
        if id.is_empty() || !seen.insert(id.clone()) {
            continue;
        }
        let row = link
            .ancestors()
            .filter_map(ElementRef::wrap)
            .find(|e| e.value().name() == "tr" || is_pm_item_row(e));
        // audiences 这类主题不用表格行：一条消息包在 `div.pm-item-row` 里，
        // 再往上找 `tr` 会把整张消息列表当“本行文字”，分类全被别的行带偏。
        let div_row = row.is_some_and(|r| r.value().name() != "tr");
        let cells: Vec<String> = if div_row {
            Vec::new()
        } else {
            row.map(|r| {
                r.select(&td_sel)
                    .map(|td| collapse(td.text().collect::<Vec<_>>().join(" ")))
                    .collect()
            })
            .unwrap_or_default()
        };
        let row_text = if div_row {
            title.clone()
        } else {
            row.map(|r| collapse(r.text().collect::<Vec<_>>().join(" ")))
                .unwrap_or_else(|| title.clone())
        };
        let sender = if div_row {
            row.and_then(|r| {
                r.select(&user_sel)
                    .next()
                    .map(|u| collapse(u.text().collect::<Vec<_>>().join(" ")))
            })
            .unwrap_or_default()
        } else {
            cells.get(2).cloned().unwrap_or_default()
        };
        // 发件人等级也常写成 `<span title="种审员">`；不能拿行内第一个
        // `span[title]` 当时间，否则 dubhe 这类主题会把“种审员”写进 at。
        // 只认日期样式的 title，找不到再退到单元格里的日期，最后才用第 4 列。
        let at = row
            .and_then(|r| {
                r.select(&span_sel)
                    .filter_map(|s| s.value().attr("title"))
                    .find(|t| looks_like_date(t))
                    .map(str::to_string)
            })
            .or_else(|| cells.iter().rev().find(|c| looks_like_date(c)).cloned())
            .or_else(|| cells.get(3).cloned())
            .unwrap_or_default();
        let unread = row.is_some_and(|r| {
            r.select(&img_sel).any(|img| {
                let class = img.value().attr("class").unwrap_or("").to_lowercase();
                let alt = img.value().attr("alt").unwrap_or("").to_lowercase();
                let title = img.value().attr("title").unwrap_or("");
                class.contains("unread") || alt.contains("unread") || title.contains("未读")
            }) || r
                .select(&status_sel)
                .filter_map(|s| s.value().attr("title"))
                .any(|t| t.contains("未读"))
        });
        let kind = classify(&format!("{title} {row_text}"));
        out.push(InboxMessage {
            id,
            title,
            sender,
            at,
            unread,
            kind,
            url: full
                .map(|u| u.to_string())
                .unwrap_or_else(|| href.to_string()),
            body: None,
        });
        if limit > 0 && out.len() >= limit {
            break;
        }
    }
    out
}

fn classify(text: &str) -> InboxKind {
    let t = text.to_lowercase();
    const REJECT: &[&str] = &[
        "审核不通过",
        "审核未通过",
        "未通过审核",
        "审核拒绝",
        "拒绝原因",
        "驳回",
        "不合格",
    ];
    const REMOVED: &[&str] = &[
        "删种",
        "删除种子",
        "种子被删除",
        "已被删除",
        "被删除",
        "断种",
        "候选超时",
    ];
    const APPROVED: &[&str] = &["审核通过", "通过审核", "审核完成"];
    const RESTRICTED: &[&str] = &["下载权限", "权限已被", "限制下载", "禁止下载", "没有该权限"];
    const WARNING: &[&str] = &["警告", "违规", "处罚", "申诉", "提醒", "自动审核"];
    if REJECT.iter().any(|m| t.contains(m)) {
        InboxKind::ReviewRejected
    } else if REMOVED.iter().any(|m| t.contains(m)) {
        InboxKind::TorrentRemoved
    } else if APPROVED.iter().any(|m| t.contains(m)) {
        InboxKind::ReviewApproved
    } else if RESTRICTED.iter().any(|m| t.contains(m)) {
        InboxKind::DownloadRestricted
    } else if WARNING.iter().any(|m| t.contains(m)) {
        InboxKind::Warning
    } else {
        InboxKind::Other
    }
}

fn collapse(s: String) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// 只给这几类消息读正文：审核不通过要看原因，删种要看是不是因为没做种，
/// 警告和下载受限也要看具体条款。审核通过、系统通知不读，省请求。
fn wants_body(kind: InboxKind) -> bool {
    matches!(
        kind,
        InboxKind::ReviewRejected
            | InboxKind::TorrentRemoved
            | InboxKind::Warning
            | InboxKind::DownloadRestricted
    )
}

/// 从站内信详情页抽正文：先找 `td.text` 这类正文单元格，找不到再退到 `td[colspan]`。
/// 青蛙这类主题会把整个页面包在 `td#nav_block.text` 里，必须先把导航/页脚排除，
/// 否则“最长单元格”永远是整页菜单。抽不出像样文字就返回 None。
pub fn extract_message_body(html: &str) -> Option<String> {
    let doc = Html::parse_document(html);
    let mut best: Option<String> = None;
    for sel in [
        "td.text",
        "div.text",
        "td[class*='text']",
        ".pm-view__body",
        "#message",
    ] {
        let Ok(sel) = Selector::parse(sel) else {
            continue;
        };
        for el in doc.select(&sel) {
            if let Some(text) = body_text_of(el) {
                if best
                    .as_ref()
                    .is_none_or(|b| text.chars().count() > b.chars().count())
                {
                    best = Some(text);
                }
            }
        }
    }
    if best.is_none() {
        if let Ok(sel) = Selector::parse("td[colspan]") {
            for el in doc.select(&sel) {
                if let Some(text) = body_text_of(el) {
                    if best
                        .as_ref()
                        .is_none_or(|b| text.chars().count() > b.chars().count())
                    {
                        best = Some(text);
                    }
                }
            }
        }
    }
    best.map(|t| truncate_chars(&t, 400))
}

/// 单个元素是否像正文：排除页面外壳和导航，过滤太短或明显是菜单的文字。
fn body_text_of(el: ElementRef) -> Option<String> {
    if is_page_chrome(&el) {
        return None;
    }
    let text = clean_body_text(&collapse(el.text().collect::<Vec<_>>().join(" ")));
    if text.chars().count() < 8 || looks_like_page_chrome(&text) {
        return None;
    }
    Some(text)
}

/// 结构上明显是页面外壳的单元格：`#outer`、`#nav_block`、`#footer`，
/// 或 class 里带 outer（不少 NexusPHP 主题用 `<td class="outer">` 包整页）。
fn is_page_chrome(el: &ElementRef) -> bool {
    let id = el.value().id().unwrap_or("");
    let class = el.value().attr("class").unwrap_or("");
    matches!(id, "outer" | "nav_block" | "footer" | "header")
        || class.split_whitespace().any(|c| c == "outer")
}

/// 观众站这类主题用 `div.pm-item-row` 包一条消息，不是表格行。
fn is_pm_item_row(el: &ElementRef) -> bool {
    el.value()
        .attr("class")
        .map(|c| {
            c.split_whitespace()
                .any(|t| t == "pm-item-row" || t == "pm-item")
        })
        .unwrap_or(false)
}

/// 纯文字兜底：整页导航混进来时通常同时出现多个站点菜单词，正文不会连中两个。
fn looks_like_page_chrome(text: &str) -> bool {
    if text.chars().count() < 500 {
        return false;
    }
    const MENU_WORDS: &[&str] = &[
        "首页",
        "论坛",
        "规则",
        "控制面板",
        "退出",
        "登录",
        "注册",
        "发种",
    ];
    MENU_WORDS.iter().filter(|w| text.contains(*w)).count() >= 2
}

/// 站点把换行转义成 `&lt;br&gt;` 时会以字面量 `<br>` 出现在正文里，换成空格；
/// 其余尖括号标签（如 `<b>S**E**</b>`）直接去掉，只留人话。
fn clean_body_text(text: &str) -> String {
    let text = text
        .replace("<br>", " ")
        .replace("<br/>", " ")
        .replace("<br />", " ");
    let mut out = String::with_capacity(text.len());
    let mut in_tag = false;
    for ch in text.chars() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    out.push('…');
    out
}

/// 只读打开一条消息的详情页，取正文摘要；不发回信、不点“标记已读”。
pub fn fetch_message_body(adapter: &NexusPhp, url: &str) -> Result<String> {
    let html = adapter.fetch_html(url, adapter.base.as_str())?;
    extract_message_body(&html).ok_or_else(|| anyhow!("消息页里没找到正文：{url}"))
}

/// 给最需要看正文的消息补 `body`：未读优先，每个站最多试 `max` 条。返回读失败的说明，
/// 单条读不到不影响其它条。
pub fn attach_bodies(
    reports: &mut [InboxSiteReport],
    adapters: &[Arc<NexusPhp>],
    max: usize,
) -> Vec<String> {
    if max == 0 {
        return Vec::new();
    }
    let by_site: HashMap<&str, &Arc<NexusPhp>> =
        adapters.iter().map(|a| (a.site_id.as_str(), a)).collect();
    let mut errors = Vec::new();
    for report in reports.iter_mut() {
        if report.status != "ok" {
            continue;
        }
        let site = report.site.clone();
        let Some(adapter) = by_site.get(site.as_str()) else {
            continue;
        };
        let mut idx: Vec<usize> = (0..report.messages.len())
            .filter(|&i| wants_body(report.messages[i].kind))
            .collect();
        // 未读排前面：管理员刚回的拒绝原因比历史消息更值得先看。
        idx.sort_by_key(|&i| !report.messages[i].unread);
        for i in idx.into_iter().take(max) {
            let msg = &mut report.messages[i];
            match fetch_message_body(adapter, &msg.url) {
                Ok(body) => msg.body = Some(body),
                Err(e) => errors.push(format!("{site} 消息 {}：{e:#}", msg.id)),
            }
        }
    }
    errors
}

/// 站内信时间列常见 `2026-11-28 10:00:00` / `2026/11/28`；发件人等级、
/// “1小时前”这类相对时间都不算，避免拿错列。
fn looks_like_date(s: &str) -> bool {
    let s = s.trim();
    let b = s.as_bytes();
    b.len() >= 8
        && b[..4].iter().all(u8::is_ascii_digit)
        && (b[4] == b'-' || b[4] == b'/')
        && b[5..7].iter().all(u8::is_ascii_digit)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
<html><head><title>库非 :: 收件箱</title></head><body>
<table>
<tr>
  <td class=rowfollow align=center><img class="unreadpm" src="pic/trans.gif" alt="Unread" title=未读 /></td>
  <td class=rowfollow align=left><a href="messages.php?action=viewmessage&amp;id=42">审核不通过：缺少截图</a></td>
  <td class=rowfollow align=left>管理组</td>
  <td class=rowfollow nowrap><span title="2026-11-28 10:00:00">1小时前</span></td>
  <td class=rowfollow><input type=checkbox name="messages[]" value="42"></td>
</tr>
<tr>
  <td class=rowfollow align=center><img class="readpm" src="pic/trans.gif" alt="Read" title=已读 /></td>
  <td class=rowfollow align=left><a href="messages.php?action=viewmessage&amp;id=41">2026-10 认领结算</a></td>
  <td class=rowfollow align=left>系统</td>
  <td class=rowfollow nowrap><span title="2026-11-01 00:00:23">27天3时前</span></td>
  <td class=rowfollow><input type=checkbox name="messages[]" value="41"></td>
</tr>
</table></body></html>"#;

    #[test]
    fn parses_rows_and_marks_unread() {
        let rows = parse_messages(SAMPLE, "https://example.test/", 10);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, "42");
        assert_eq!(rows[0].sender, "管理组");
        assert_eq!(rows[0].at, "2026-11-28 10:00:00");
        assert!(rows[0].unread);
        assert_eq!(rows[0].kind, InboxKind::ReviewRejected);
        assert_eq!(
            rows[0].url,
            "https://example.test/messages.php?action=viewmessage&id=42"
        );
        assert!(!rows[1].unread);
        assert_eq!(rows[1].kind, InboxKind::Other);
    }

    #[test]
    fn limit_and_duplicate_ids_are_handled() {
        let rows = parse_messages(SAMPLE, "https://example.test/", 1);
        assert_eq!(rows.len(), 1);
        let duplicated = SAMPLE.replace("id=41", "id=42");
        let rows = parse_messages(&duplicated, "https://example.test/", 10);
        assert_eq!(rows.len(), 1, "同一 id 只保留一条");
    }

    #[test]
    fn classifies_removed_and_warning() {
        assert_eq!(classify("候选超时，种子已删除"), InboxKind::TorrentRemoved);
        assert_eq!(classify("种子被删除"), InboxKind::TorrentRemoved);
        assert_eq!(classify("管理员警告：简介违规"), InboxKind::Warning);
        assert_eq!(
            classify("【LongPT种子自动审核】标签缺失"),
            InboxKind::Warning
        );
        assert_eq!(classify("认领结算"), InboxKind::Other);
    }

    #[test]
    fn classifies_approval_and_download_restriction() {
        assert_eq!(classify("种子审核通过"), InboxKind::ReviewApproved);
        assert_eq!(classify("已通过审核"), InboxKind::ReviewApproved);
        assert_eq!(
            classify("下载权限已被临时限制"),
            InboxKind::DownloadRestricted
        );
        assert_eq!(classify("你没有该权限！"), InboxKind::DownloadRestricted);
        assert_eq!(
            classify("审核不通过：审核通过后请补截图"),
            InboxKind::ReviewRejected,
            "同一行同时出现两种措辞时，拒绝优先"
        );
    }

    #[test]
    fn parses_div_based_rows_without_pulling_in_other_messages() {
        // audiences 实机：一条消息是 `div.pm-item-row`，外层还套着大表格；
        // 若按最近的 `tr` 取行文字，会把整张列表都算进来，“认领结算通知”被误判成删种。
        let html = r#"
<html><body><table><tr><td>
<div class="pm-item-row"><div class="pm-item">
  <input class="pm-item__check" type="checkbox" name="messages[]" value="1">
  <span class="pm-item__status" title="已读"></span>
  <a class="pm-item__subject" href="messages.php?action=viewmessage&amp;id=1">&#039;种子认领结算通知&#039;</a>
  <span class="pm-item__user"><i class="fas fa-user"></i>系统</span>
  <span class="pm-item__time"><span title="2026-12-01 06:26:30">13天前</span></span>
</div></div>
<div class="pm-item-row"><div class="pm-item">
  <input class="pm-item__check" type="checkbox" name="messages[]" value="2">
  <span class="pm-item__status" title="未读"></span>
  <a class="pm-item__subject" href="messages.php?action=viewmessage&amp;id=2">种子被删除</a>
  <span class="pm-item__user"><i class="fas fa-user"></i>系统</span>
  <span class="pm-item__time"><span title="2026-12-04 18:01:53">10天前</span></span>
</div></div>
</td></tr></table></body></html>"#;
        let rows = parse_messages(html, "https://audiences.test/", 10);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].kind, InboxKind::Other, "认领结算通知不能算删种");
        assert_eq!(rows[0].sender, "系统");
        assert_eq!(rows[0].at, "2026-12-01 06:26:30");
        assert!(!rows[0].unread);
        assert_eq!(rows[1].kind, InboxKind::TorrentRemoved);
        assert!(rows[1].unread);
    }

    #[test]
    fn sender_rank_span_is_not_used_as_time() {
        // dubhe 实机：发件人等级先出现 `<span title="种审员">`，真正的日期在后面。
        let html = r#"
<html><body><table><tr>
  <td><img class="readpm" src="pic/trans.gif" alt="Read" /></td>
  <td><a href="messages.php?action=viewmessage&amp;id=7445">赠送三枚临邀名额</a></td>
  <td><span title="种审员">种审员</span></td>
  <td><span title="2025-01-12 09:30:00">很久以前</span></td>
</tr></table></body></html>"#;
        let rows = parse_messages(html, "https://dubhe.site/", 10);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].at, "2025-01-12 09:30:00");
        assert_eq!(rows[0].sender, "种审员");
    }

    #[test]
    fn empty_page_returns_no_messages() {
        assert!(parse_messages(
            "<html><body>没有消息</body></html>",
            "https://example.test/",
            10
        )
        .is_empty());
    }

    #[test]
    fn extracts_message_body_from_text_cell() {
        let html = r#"
<html><body><table>
<tr><td class="heading">审核结果</td></tr>
<tr><td class="text" colspan="2">审核不通过：<br />简介缺少 3 张截图，请补图后重新提交。</td></tr>
<tr><td class="text">回复</td></tr>
</table></body></html>"#;
        let body = extract_message_body(html).expect("应能抽出正文");
        assert!(body.contains("审核不通过"));
        assert!(body.contains("3 张截图"));
        assert!(body.starts_with('审'), "正文开头应是消息内容：{body}");
    }

    #[test]
    fn falls_back_to_widest_colspan_cell() {
        let html = r#"
<html><body><table>
<tr><td colspan="2">站内信</td></tr>
<tr><td colspan="2">种子因为断种过久被系统删除，如需重发请先做种。</td></tr>
</table></body></html>"#;
        let body = extract_message_body(html).expect("没有 td.text 时退回 colspan 单元格");
        assert!(body.contains("断种过久"));
    }

    #[test]
    fn skips_page_wrapper_cell_when_reading_body() {
        // 青蛙实机：整页包在 `<td id="nav_block" class="text">` 里，正文另起一个 colspan 单元格。
        let nav = format!(
            "<td id=\"nav_block\" class=\"text\">首页 论坛 规则 控制面板 退出 {} </td>",
            "导航 ".repeat(400)
        );
        let html = format!(
            r#"<html><body><table><tr>{nav}</tr></table>
<table><tr><td colspan="2" align="left">你的种子：Bitter Moon 被管理员审核拒绝，原因：标题勾选错误&lt;br&gt;修改后重新提交</td></tr></table></body></html>"#
        );
        let body = extract_message_body(&html).expect("应跳过整页外壳抽到正文");
        assert!(body.contains("原因：标题勾选错误"), "{body}");
        assert!(!body.contains("首页"), "不能把导航当正文：{body}");
        assert!(
            body.contains("勾选错误 修改后重新提交"),
            "字面量 <br> 应换成空格：{body}"
        );
    }

    #[test]
    fn clean_body_text_drops_literal_tags() {
        assert_eq!(
            clean_body_text("标题未包含 <b>S**E**</b> 请确认<br>修改后重提"),
            "标题未包含 S**E** 请确认 修改后重提"
        );
    }

    #[test]
    fn reads_pm_view_body_from_custom_theme() {
        // audiences 实机：正文在 `div.pm-view__body`，既没有 td.text 也没有 colspan。
        let html = r#"<html><body>
<div class="pm-page"><div class="pm-hero"><h1 class="pm-hero__title">种子被删除</h1></div>
<article class="pm-view"><div class="pm-view__body">你上传的种子'Poirot S01-S13 Collection'被管理员删除。原因：禁转合集</div></article>
</div></body></html>"#;
        let body = extract_message_body(html).expect("应能读 pm-view__body");
        assert!(body.contains("禁转合集"), "{body}");
    }

    #[test]
    fn missing_body_returns_none() {
        assert!(extract_message_body("<html><body><p>没有消息</p></body></html>").is_none());
    }

    #[test]
    fn long_body_is_truncated() {
        let filler = "字".repeat(600);
        let html = format!(
            "<html><body><table><tr><td class=\"text\">{filler}</td></tr></table></body></html>"
        );
        let body = extract_message_body(&html).expect("应有正文");
        assert_eq!(body.chars().count(), 401, "400 字 + 省略号");
        assert!(body.ends_with('…'));
    }

    #[test]
    fn attach_bodies_with_zero_limit_touches_nothing() {
        let mut reports = vec![InboxSiteReport {
            site: "demo".to_string(),
            status: "ok".to_string(),
            title: String::new(),
            login_expired: false,
            error: String::new(),
            messages: vec![InboxMessage {
                id: "1".to_string(),
                title: "审核不通过".to_string(),
                sender: "管理组".to_string(),
                at: String::new(),
                unread: true,
                kind: InboxKind::ReviewRejected,
                url: "https://example.test/messages.php?action=viewmessage&id=1".to_string(),
                body: None,
            }],
        }];
        let errors = attach_bodies(&mut reports, &[], 0);
        assert!(errors.is_empty());
        assert!(reports[0].messages[0].body.is_none());
    }

    fn report_with(site: &str, unread_flags: &[bool]) -> InboxSiteReport {
        InboxSiteReport {
            site: site.to_string(),
            status: "ok".to_string(),
            title: String::new(),
            login_expired: false,
            error: String::new(),
            messages: unread_flags
                .iter()
                .enumerate()
                .map(|(i, unread)| InboxMessage {
                    id: i.to_string(),
                    title: format!("消息{i}"),
                    sender: "管理组".to_string(),
                    at: String::new(),
                    unread: *unread,
                    kind: InboxKind::Other,
                    url: String::new(),
                    body: None,
                })
                .collect(),
        }
    }

    #[test]
    fn retain_unread_keeps_unread_and_reports_dropped() {
        let mut reports = vec![
            report_with("a", &[true, false, true]),
            report_with("b", &[false, false]),
            report_with("c", &[]),
        ];
        let dropped = retain_unread(&mut reports);
        assert_eq!(dropped, 3);
        assert_eq!(reports[0].messages.len(), 2);
        assert!(reports[0].messages.iter().all(|m| m.unread));
        assert!(reports[1].messages.is_empty());
        assert!(reports[2].messages.is_empty());
        assert_eq!(reports[1].status, "ok", "筛消息不改站点状态");
    }
}
