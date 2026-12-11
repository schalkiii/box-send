//! Kimi WebBridge 检索通道。
//!
//! 大部分 PT 站可以直接用带 cookie 的 HTTP 请求检索；audiences 的检索页额外挂了
//! Cloudflare Turnstile，脚本请求会被判“搜索人机验证未通过”。这里改成驱动用户
//! 已经登录的真实浏览器：直接打开搜索 URL，再读结果页 DOM。这样搜索由浏览器自己
//! 发起，带的是真实登录态和 Turnstile 结果。
//!
//! 不要退回页面内 `fetch`：没有 token 时站点会忽略 search 参数，返回整页种子列表，
//! 响应能到 1 MB 以上，WebBridge 会截断成“未知错误”，还可能把整页列表误当搜索结果。
//! daemon 不可用、页面没进结果页或标签页在后台时返回明确错误，不伪造“站内没有”。

use std::thread::sleep;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use reqwest::blocking::Client;
use serde_json::{json, Value};

const DEFAULT_ENDPOINT: &str = "http://127.0.0.1:10086/command";

pub struct KimiBrowser {
    endpoint: String,
    session: String,
    client: Client,
}

impl KimiBrowser {
    pub fn new(session: &str) -> Result<Self> {
        let client = Client::builder()
            .timeout(Duration::from_secs(60))
            .no_proxy()
            .build()
            .context("构建 Kimi WebBridge HTTP 客户端失败")?;
        Ok(Self {
            endpoint: std::env::var("KIMI_WEBBRIDGE_URL")
                .unwrap_or_else(|_| DEFAULT_ENDPOINT.to_string()),
            session: session.to_string(),
            client,
        })
    }

    fn command(&self, action: &str, args: Value) -> Result<Value> {
        let body = json!({
            "action": action,
            "args": args,
            "session": self.session,
        });
        let payload = serde_json::to_string(&body).context("Kimi 请求体转 JSON 失败")?;
        let resp = self
            .client
            .post(&self.endpoint)
            .header("Content-Type", "application/json")
            .body(payload)
            .send()
            .with_context(|| format!("Kimi WebBridge 没连上：{}", self.endpoint))?;
        let status = resp.status();
        let text = resp
            .text()
            .with_context(|| format!("Kimi WebBridge 返回内容读不出来（HTTP {status}）"))?;
        let value: Value = serde_json::from_str(&text)
            .with_context(|| format!("Kimi WebBridge 返回的不是 JSON（HTTP {status}）：{text}"))?;
        if value.get("ok") != Some(&Value::Bool(true)) {
            let err = value
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("未知错误");
            return Err(anyhow!("Kimi WebBridge 执行失败：{err}"));
        }
        Ok(value.get("data").cloned().unwrap_or(Value::Null))
    }

    fn evaluate_string(&self, code: &str) -> Result<String> {
        let data = self.command("evaluate", json!({ "code": code }))?;
        let value = data.get("value").cloned().unwrap_or(Value::Null);
        match value {
            Value::String(s) => Ok(s),
            other => Err(anyhow!("Kimi evaluate 返回类型异常：{other}")),
        }
    }

    /// 找当前会话里用户正在看的同站标签页，优先复用它，避免每次新建后台标签页。
    fn active_tab_for(&self, base: &str) -> Option<String> {
        let data = self.command("list_tabs", json!({})).ok()?;
        let tabs = data.get("tabs")?.as_array()?;
        tabs.iter()
            .find(|t| {
                t.get("active").and_then(|v| v.as_bool()) == Some(true)
                    && t.get("url")
                        .and_then(|v| v.as_str())
                        .map(|u| u.starts_with(base))
                        .unwrap_or(false)
            })
            .and_then(|t| t.get("url").and_then(|v| v.as_str()).map(str::to_string))
    }

    /// 确认当前会话里有可用的同站标签页；没有就打开种子列表页建一个。
    /// 搜索本身由 [`fetch_search_html`](Self::fetch_search_html) 直接导航到结果页，
    /// 不依赖列表页预先拿到 Turnstile token。
    pub fn prepare_search_page(&self, base_url: &str) -> Result<()> {
        let base = base_url.trim_end_matches('/');
        let list_url = format!("{base}/torrents.php");
        if let Some(active_url) = self.active_tab_for(base) {
            let _ = self.command("find_tab", json!({ "url": active_url, "active": true }));
            return Ok(());
        }
        // 页面有长连接，navigate 可能报 30 秒超时，但标签页其实已经打开并在加载。
        // 超时先不判失败，下面按页面状态确认；只有状态一直不对才报错。
        let _ = self.command(
            "navigate",
            json!({ "url": list_url, "newTab": true, "group_title": "BoxSend 观众站判重" }),
        );
        let state_code = r#"(() => JSON.stringify({
            ready: document.readyState === 'complete',
            visible: document.visibilityState,
            href: location.href
        }))()"#;
        let mut last = String::new();
        for _ in 0..40 {
            last = self.evaluate_string(state_code).unwrap_or_default();
            if let Ok(state) = serde_json::from_str::<Value>(&last) {
                let ready = state.get("ready") == Some(&Value::Bool(true));
                let href = state.get("href").and_then(|v| v.as_str()).unwrap_or("");
                if ready && href.starts_with(base) {
                    return Ok(());
                }
            }
            sleep(Duration::from_millis(500));
        }
        let hidden = serde_json::from_str::<Value>(&last)
            .ok()
            .and_then(|v| {
                v.get("visible")
                    .and_then(|x| x.as_str())
                    .map(str::to_string)
            })
            .as_deref()
            == Some("hidden");
        Err(wait_timeout_error(&last, hidden))
    }

    /// 用真实浏览器打开搜索 URL，再把结果页压成一小段 HTML 返回。
    /// 搜索由页面导航触发，站点自己带 Turnstile 结果，不需要脚本伪造 token。
    /// 只保留含详情链接的结果行，并限行数/字符数，避免 WebBridge 截断。
    pub fn fetch_search_html(&self, url: &str) -> Result<String> {
        // 导航超时可能只是页面长连接没结束，先记下错误，页面状态对得上就继续。
        let nav_error = self
            .command("navigate", json!({ "url": url, "newTab": false }))
            .err();
        let code = r#"(() => {
            const detail = 'a[href*="details.php?id="]';
            const rows = [...document.querySelectorAll('tr')].filter((tr) => tr.querySelector(detail));
            let picked = rows.slice(0, 120).map((tr) => tr.outerHTML).join('\n');
            if (!picked) {
                picked = [...document.querySelectorAll(detail)].slice(0, 120).map((a) => a.outerHTML).join('\n');
            }
            picked = picked.slice(0, 120000);
            const plain = (document.body ? document.body.textContent : '')
                .replace(/\s+/g, ' ')
                .replace(/</g, '&lt;')
                .slice(0, 3000);
            return JSON.stringify({
                status: 200,
                url: location.href,
                title: document.title,
                rows: rows.length,
                visible: document.visibilityState,
                html: picked + '\n<div>' + plain + '</div>'
            });
        })()"#;
        let raw = self.evaluate_string(code)?;
        let value: Value = serde_json::from_str(&raw).context("Kimi 搜索页返回不是 JSON")?;
        let html = value
            .get("html")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        let title = value.get("title").and_then(|v| v.as_str()).unwrap_or("");
        let final_url = value.get("url").and_then(|v| v.as_str()).unwrap_or("");
        let rows = value.get("rows").and_then(|v| v.as_u64()).unwrap_or(0);
        let visible = value.get("visible").and_then(|v| v.as_str()).unwrap_or("");
        if visible == "hidden" {
            return Err(anyhow!(
                "audiences 搜索标签页在后台（document.visibilityState=hidden），先切到前台再重试"
            ));
        }
        if !final_url.contains("search=") || (!title.contains("搜索结果") && rows > 120) {
            let detail = nav_error
                .map(|e| format!("；导航报错：{e:#}"))
                .unwrap_or_default();
            return Err(anyhow!(
                "audiences 搜索没有进入结果页（当前 {final_url}，标题“{title}”，{rows} 行详情链接）{detail}；先完成页面上的“请验证您是真人”再重试"
            ));
        }
        if html.contains("搜索人机验证未通过") {
            return Err(anyhow!(
                "audiences 搜索人机验证仍未通过：请先在浏览器里完成一次“请验证您是真人”，再重试"
            ));
        }
        Ok(html)
    }
}

/// 40 轮等待仍未拿到 token 时的错误：页面在后台和普通未验证分开提示，
/// 现场能直接知道要不要切前台，不用猜。
fn wait_timeout_error(last: &str, hidden: bool) -> anyhow::Error {
    if hidden {
        anyhow!(
            "Kimi 打开的 audiences 标签页被浏览器判为后台（document.visibilityState=hidden），Cloudflare Turnstile 不会生成验证框；请把该标签页切到前台、让页面可见后重试（当前状态：{last}）"
        )
    } else {
        anyhow!(
            "audiences 搜索需要人工完成一次 Cloudflare 人机验证：请在 Kimi 打开的浏览器窗口里勾选“请验证您是真人”，然后重试（当前状态：{last}）"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    /// 极简 Kimi WebBridge 假服务：读一次请求体，按 handler 返回 JSON 正文。
    fn mock_bridge<F>(handler: F) -> String
    where
        F: Fn(&str) -> String + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock bridge");
        let addr = listener.local_addr().expect("mock bridge addr");
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().expect("clone"));
                let mut request_line = String::new();
                if reader.read_line(&mut request_line).is_err() {
                    continue;
                }
                let mut content_length = 0usize;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).is_err() {
                        break;
                    }
                    if line == "\r\n" || line.is_empty() {
                        break;
                    }
                    if let Some((name, value)) = line.split_once(':') {
                        if name.eq_ignore_ascii_case("content-length") {
                            content_length = value.trim().parse().unwrap_or(0);
                        }
                    }
                }
                let mut body = vec![0u8; content_length];
                let _ = reader.read_exact(&mut body);
                let request = String::from_utf8_lossy(&body).to_string();
                let response = handler(&request);
                let out = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{}",
                    response.len(),
                    response
                );
                let mut stream = stream;
                let _ = stream.write_all(out.as_bytes());
            }
        });
        format!("http://{addr}")
    }

    fn browser_at(endpoint: &str) -> KimiBrowser {
        let mut b = KimiBrowser::new("bsend-test").unwrap();
        b.endpoint = endpoint.to_string();
        b
    }

    #[test]
    fn browser_session_name_is_stable() {
        let b = KimiBrowser::new("bsend-audiences").unwrap();
        assert_eq!(b.session, "bsend-audiences");
        assert!(b.endpoint.starts_with("http://127.0.0.1:"));
    }

    #[test]
    fn command_rejects_bridge_error_and_non_json() {
        let fail = mock_bridge(|_| r#"{"ok":false,"error":"bridge says no"}"#.into());
        let err = browser_at(&fail)
            .evaluate_string("x")
            .unwrap_err()
            .to_string();
        assert!(err.contains("bridge says no"), "{err}");

        let bad = mock_bridge(|_| "not-json".into());
        let err = browser_at(&bad)
            .evaluate_string("x")
            .unwrap_err()
            .to_string();
        assert!(err.contains("不是 JSON"), "{err}");
    }

    #[test]
    fn evaluate_string_rejects_non_string_value() {
        let endpoint = mock_bridge(|_| json!({"ok": true, "data": {"value": 123}}).to_string());
        let err = browser_at(&endpoint)
            .evaluate_string("x")
            .unwrap_err()
            .to_string();
        assert!(err.contains("类型异常"), "{err}");
    }

    /// 搜索通道会先 navigate 再 evaluate。假服务按请求里的 action 分别回包。
    fn search_bridge(nav_ok: bool, eval_value: Value) -> String {
        mock_bridge(move |request| {
            if request.contains("\"action\":\"navigate\"") {
                if nav_ok {
                    json!({"ok": true, "data": {"success": true, "url": "https://audiences.example/search"}})
                        .to_string()
                } else {
                    json!({"ok": false, "error": "navigate: page load timeout (30s)"}).to_string()
                }
            } else {
                json!({"ok": true, "data": {"value": eval_value.to_string()}}).to_string()
            }
        })
    }

    fn search_page_value(title: &str, rows: u64, html: &str) -> Value {
        json!({
            "status": 200,
            "url": "https://audiences.example/torrents.php?search=tt0114996",
            "title": title,
            "rows": rows,
            "visible": "visible",
            "html": html
        })
    }

    #[test]
    fn fetch_search_html_rejects_listing_page_and_captcha_text() {
        let listing = search_bridge(
            true,
            search_page_value(
                "Audiences :: 种子 - Powered by NexusPHP",
                303,
                "<div>list</div>",
            ),
        );
        let err = browser_at(&listing)
            .fetch_search_html("https://audiences.example/torrents.php?search=tt0114996")
            .unwrap_err()
            .to_string();
        assert!(err.contains("没有进入结果页"), "{err}");
        assert!(err.contains("303"), "{err}");

        let captcha = search_bridge(
            true,
            search_page_value("Audiences :: 搜索结果 - tt0114996", 0, "搜索人机验证未通过"),
        );
        let err = browser_at(&captcha)
            .fetch_search_html("https://audiences.example/torrents.php?search=tt0114996")
            .unwrap_err()
            .to_string();
        assert!(err.contains("人机验证仍未通过"), "{err}");
    }

    #[test]
    fn fetch_search_html_rejects_hidden_tab() {
        let hidden = search_bridge(
            true,
            json!({
                "status": 200,
                "url": "https://audiences.example/torrents.php?search=tt0114996",
                "title": "Audiences :: 搜索结果 - tt0114996",
                "rows": 1,
                "visible": "hidden",
                "html": "<table>hit</table>"
            }),
        );
        let err = browser_at(&hidden)
            .fetch_search_html("https://audiences.example/torrents.php?search=tt0114996")
            .unwrap_err()
            .to_string();
        assert!(err.contains("后台"), "{err}");
    }

    #[test]
    fn fetch_search_html_returns_results_after_nav_timeout() {
        let endpoint = search_bridge(
            false,
            search_page_value(
                "Audiences :: 搜索结果 - tt0114996 - Powered by NexusPHP",
                1,
                "<table>hit</table>",
            ),
        );
        let html = browser_at(&endpoint)
            .fetch_search_html("https://audiences.example/torrents.php?search=tt0114996")
            .expect("导航超时但结果页已打开时要返回正文");
        assert_eq!(html, "<table>hit</table>");
    }

    #[test]
    fn active_tab_prefers_same_site_active_tab() {
        let endpoint = mock_bridge(|_| {
            json!({
                "ok": true,
                "data": {"tabs": [
                    {"active": false, "url": "https://audiences.example/torrents.php"},
                    {"active": true, "url": "https://other.example/x"},
                    {"active": true, "url": "https://audiences.example/torrents.php"}
                ]}
            })
            .to_string()
        });
        assert_eq!(
            browser_at(&endpoint).active_tab_for("https://audiences.example"),
            Some("https://audiences.example/torrents.php".into())
        );
    }

    #[test]
    fn wait_timeout_error_distinguishes_hidden_tab() {
        let hidden = r#"{"ready":true,"token":"","challenge":true,"visible":"hidden"}"#;
        let err = wait_timeout_error(hidden, true).to_string();
        assert!(err.contains("后台"), "{err}");
        assert!(err.contains("切到前台"), "{err}");

        let visible = r#"{"ready":true,"token":"","challenge":true,"visible":"visible"}"#;
        let err = wait_timeout_error(visible, false).to_string();
        assert!(err.contains("人机验证"), "{err}");
        assert!(!err.contains("后台"), "{err}");
    }
}
