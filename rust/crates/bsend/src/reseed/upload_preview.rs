//! 站点自带的只读发布预览（`upload_preview.php`）。
//!
//! 上传页带 `upload-preview.js` 时，页面上的“预览效果”会把同一份表单和种子文件
//! POST 到预览端点；端点只做校验和渲染，不落库、不发布。它能在真正提交前拿到
//! 站点自己的检查结论，包括“会进入候选区等待审核”。
//!
//! 这里只把预览当“提交前核对”：预览服务本身没跑通不挡发布；预览明确报 error
//! 或明确说会进候选区时才停，避免把候选回包当成正式发种。

use super::*;
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewCheck {
    pub level: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreviewVerdict {
    pub ok: bool,
    pub checks: Vec<PreviewCheck>,
    /// 预览端点解析出的种子名/信息哈希；只作证据，不参与判重
    pub file_name: Option<String>,
    pub file_info_hash: Option<String>,
}

impl PreviewVerdict {
    /// 预览明确要求停下的原因；没有就返回 None。
    /// `ok=false` 不在这里拦：它通常表示预览服务自己失败（登录失效/非 JSON），
    /// 交给调用方记警告，避免一个坏掉的预览把全站发布都挡死。
    pub fn blocking_reason(&self) -> Option<String> {
        self.blocking_reason_with_mode(false)
    }

    /// `allow_candidate=true` 时，预览确认“会进候选区”不算阻断；
    /// 真正的 error 仍然阻断。只有用户明确要求候选提交才会这样调用。
    pub fn blocking_reason_with_mode(&self, allow_candidate: bool) -> Option<String> {
        if !self.ok {
            return None;
        }
        if let Some(err) = self.checks.iter().find(|check| check.level == "error") {
            return Some(format!("官方预览报错：{}", err.text));
        }
        let all_text = self
            .checks
            .iter()
            .map(|check| check.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        if let Some(note) = audit::candidate_only_notice(&all_text) {
            if allow_candidate {
                return None;
            }
            return Some(format!("官方预览确认：{note}"));
        }
        None
    }

    /// 人可以看的简短结论（写日志/审阅用）
    pub fn summary(&self) -> String {
        let errors = self
            .checks
            .iter()
            .filter(|check| check.level == "error")
            .count();
        let warnings = self
            .checks
            .iter()
            .filter(|check| check.level == "warn")
            .count();
        format!(
            "ok={}，错误 {}，警告 {}，检查 {} 条",
            self.ok,
            errors,
            warnings,
            self.checks.len()
        )
    }
}

/// 从上传页找预览端点：优先读按钮上的 `data-preview-endpoint`，
/// 没有就按站点 JS 的默认相对路径 `upload_preview.php`。页面没有预览脚本/
/// 按钮时返回 None，不猜别的站。
pub fn endpoint(form_html: &str, form_url: &str) -> Option<String> {
    let trigger = upload_preview_trigger(form_html);
    let raw = trigger.and_then(preview_endpoint_attr).or_else(|| {
        form_html
            .contains("upload-preview.js")
            .then_some("upload_preview.php")
    })?;
    let base = Url::parse(form_url).ok()?;
    base.join(raw).ok().map(|url| url.to_string())
}

fn upload_preview_trigger(form_html: &str) -> Option<&str> {
    let pos = form_html.find("upload-preview-trigger")?;
    let start = form_html[..pos].rfind('<')?;
    let end = pos + form_html[pos..].find('>')?;
    form_html.get(start..=end)
}

fn preview_endpoint_attr(tag: &str) -> Option<&str> {
    let marker = "data-preview-endpoint=";
    let pos = tag.find(marker)? + marker.len();
    let rest = tag.get(pos..)?;
    let quote = rest.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let rest = rest.get(1..)?;
    let end = rest.find(quote)?;
    let value = rest.get(..end)?.trim();
    (!value.is_empty()).then_some(value)
}

/// 把当前字段和种子文件提交到只读预览端点。返回 `ok=false` 也照常返回，
/// 由调用方决定只记警告；网络/HTTP/JSON 解析失败才返回 Err。
pub fn fetch(
    target: &NexusPhp,
    endpoint: &str,
    fields: &[Field],
    torrent_data: &[u8],
    filename: &str,
    referer: &str,
) -> Result<PreviewVerdict> {
    let mut preview_fields = fields.to_vec();
    preview_fields.retain(|(name, _)| name != "action");
    preview_fields.push(("action".to_string(), "full".to_string()));
    let resp = target
        .post_upload(
            endpoint,
            &preview_fields,
            "file",
            filename,
            torrent_data,
            referer,
        )
        .map_err(|error| anyhow!("预览请求没通：{error}"))?;
    if !(200..300).contains(&resp.status) {
        bail!("预览端点返回 HTTP {}", resp.status);
    }
    parse_payload(&resp.body)
}

/// 预览端点约定返回 JSON `{ok, checks, html, file}`；非 JSON 或结构不对都算
/// “预览没跑通”，不能把一段 HTML 当成通过。
pub fn parse_payload(body: &str) -> Result<PreviewVerdict> {
    let value: Value = serde_json::from_str(body).context("预览端点返回的不是 JSON")?;
    let ok = value
        .get("ok")
        .and_then(Value::as_bool)
        .context("预览 JSON 缺 ok")?;
    let mut checks = Vec::new();
    if let Some(items) = value.get("checks").and_then(Value::as_array) {
        for item in items {
            let level = item
                .get("level")
                .and_then(Value::as_str)
                .unwrap_or("info")
                .to_string();
            let text = item
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string();
            if !text.is_empty() {
                checks.push(PreviewCheck { level, text });
            }
        }
    }
    let file = value.get("file");
    Ok(PreviewVerdict {
        ok,
        checks,
        file_name: file
            .and_then(|f| f.get("name"))
            .and_then(Value::as_str)
            .map(str::to_string),
        file_info_hash: file
            .and_then(|f| f.get("info_hash"))
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endpoint_uses_trigger_override_and_default() {
        let html = r#"<script src="js/upload-preview.js"></script>
            <button class="upload-preview-trigger" data-preview-endpoint="preview.php">预览</button>"#;
        assert_eq!(
            endpoint(html, "https://site.example/upload.php").as_deref(),
            Some("https://site.example/preview.php")
        );

        let html = r#"<script src="js/upload-preview.js"></script>
            <button class="upload-preview-trigger">预览</button>"#;
        assert_eq!(
            endpoint(html, "https://site.example/upload.php").as_deref(),
            Some("https://site.example/upload_preview.php")
        );

        assert!(endpoint("<form></form>", "https://site.example/upload.php").is_none());
    }

    #[test]
    fn candidate_preview_blocks_with_site_evidence() {
        let verdict = parse_payload(
            r#"{"ok":true,"checks":[{"level":"info","text":"按当前规则，这个种子会进入候选区等待审核"}],"file":{"name":"x","info_hash":"abc"}}"#,
        )
        .unwrap();
        assert_eq!(verdict.file_info_hash.as_deref(), Some("abc"));
        let reason = verdict.blocking_reason().expect("候选区必须拦");
        assert!(reason.contains("官方预览确认"), "{reason}");
    }

    #[test]
    fn preview_error_blocks_but_plain_warning_does_not() {
        let error = parse_payload(
            r#"{"ok":true,"checks":[{"level":"error","text":"简介缺少 Mediainfo"}]}"#,
        )
        .unwrap();
        assert!(error
            .blocking_reason()
            .unwrap()
            .contains("简介缺少 Mediainfo"));

        let warn =
            parse_payload(r#"{"ok":true,"checks":[{"level":"warn","text":"图片可能较慢"}]}"#)
                .unwrap();
        assert!(warn.blocking_reason().is_none());

        let broken = parse_payload(r#"{"ok":false,"message":"登录会话已失效"}"#).unwrap();
        assert!(
            broken.blocking_reason().is_none(),
            "预览服务自身失败只记警告"
        );
    }
}
