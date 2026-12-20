//! 上传表单提交与失败回包解析。

use super::*;

pub fn prepare_upload(target: &NexusPhp, info: &ReleaseInfo) -> Result<PreparedUpload> {
    prepare_upload_inner(None, target, info, false)
}

/// 带配置的上传准备。SPA 站需要配置里的接口地址/Cookie 拉分类和 facet；
/// 没有配置时仍走原来的表单页路径（只读演练/审计用）。
pub fn prepare_upload_with_config(
    cfg: &Config,
    target: &NexusPhp,
    info: &ReleaseInfo,
) -> Result<PreparedUpload> {
    prepare_upload_inner(Some(cfg), target, info, false)
}

/// 候选入口的上传准备。tjupt 的候选表单在 `upload.php?isoffer=1`，
/// 提交地址是 `takeupload.php?isoffer=1`；其他站没有这个页面时回退普通上传页。
pub fn prepare_upload_candidate_with_config(
    cfg: &Config,
    target: &NexusPhp,
    info: &ReleaseInfo,
) -> Result<PreparedUpload> {
    prepare_upload_inner(Some(cfg), target, info, true)
}

/// 抓站点单独的候选表单（tjupt 的 `upload.php?isoffer=1`）。
/// 只有页面确实是静态上传表单、提交地址带 `isoffer=1` 时才认；
/// 其他站没有这个入口就回退普通上传页，避免把普通页强行当候选页。
fn fetch_candidate_upload_page(target: &NexusPhp) -> Option<(String, Url)> {
    let candidate_url = resolve_url("upload.php?isoffer=1", &target.base);
    let (html, final_url) = target
        .fetch_html_with_url(&candidate_url, target.base.as_str())
        .ok()?;
    if classify_upload_page(&html) != UploadPageKind::StaticForm {
        return None;
    }
    let action = form_action(&html, &target.base).ok().flatten()?;
    if !action.to_ascii_lowercase().contains("isoffer=1") {
        return None;
    }
    Some((html, final_url))
}

fn prepare_upload_inner(
    cfg: Option<&Config>,
    target: &NexusPhp,
    info: &ReleaseInfo,
    candidate: bool,
) -> Result<PreparedUpload> {
    let normal_url = resolve_url("upload.php", &target.base);
    let (form_html, final_form_url) = if candidate {
        match fetch_candidate_upload_page(target) {
            Some(page) => page,
            None => target
                .fetch_html_with_url(&normal_url, target.base.as_str())
                .context("抓目标站上传表单失败")?,
        }
    } else {
        target
            .fetch_html_with_url(&normal_url, target.base.as_str())
            .context("抓目标站上传表单失败")?
    };
    let form_url = final_form_url.to_string();
    let kind = classify_upload_page(&form_html);
    if kind == UploadPageKind::SpaApi {
        if let Some(cfg) = cfg {
            if spa::is_peergo_site(cfg, &target.site_id) {
                return spa::prepare_spa_upload(cfg, target, info);
            }
        }
    }
    if let Some(msg) = gate_error_message(kind, &target.site_id, &form_url, &form_html) {
        bail!("{msg}");
    }
    if let Some(notice) = crate::sites::nexusphp::block_notice(&form_html) {
        bail!("目标站限流（{notice}）：{form_url}");
    }

    let (mut fields, _, mut select_notes) =
        build_upload_fields_for_site(info, &form_html, &[], &target.site_id);
    let tag_plan = tags::apply_tag_plan(&mut fields, &form_html, &target.site_id, info);
    let picked_tags = tag_plan.picked.clone();
    if target.site_id == "luckpt" {
        form::fill_luckpt_tag_note(&form_html, &picked_tags, &mut select_notes);
    }
    if std::env::var("BSEND_DEBUG_TAGS").is_ok() {
        eprintln!(
            "[tags] chinese_subs={} completed={} english_audio={} picked={:?} unknown={:?}",
            info.has_chinese_subs(),
            info.is_completed_series(),
            info.has_english_audio(),
            picked_tags,
            tag_plan.unknown
        );
    }
    fill_image_fields(
        &mut fields,
        &form_html,
        &info.descr,
        target.poster_field.as_deref(),
        target.screenshot_field.as_deref(),
    );
    // 页面上的每个标签都必须有判据；出现没见过的文案就阻断，不再静默留空。
    let mut required_gaps = Vec::new();
    let tag_warn = if tag_plan.unknown.is_empty() {
        None
    } else {
        let msg = format!(
            "[{}] 上传页有未配置判据的标签：{}；已中止发布，补 tags.rs 映射后重试",
            target.site_id,
            tag_plan.unknown.join("、")
        );
        required_gaps.push(format!("必填缺失：{msg}"));
        Some(msg)
    };

    let form_base = Url::parse(&form_url).context("上传页 URL 不合法")?;
    let action = form_action(&form_html, &form_base)?.unwrap_or_else(|| form_url.clone());
    if let Some(bad) = non_upload_endpoint(&action, &target.base) {
        bail!("上传表单 action 不是上传处理页：{action}（命中 {bad}），已中止提交");
    }
    let prep = PreparedUpload {
        action,
        form_url,
        fields,
        picked_tags,
        tag_warn,
        select_notes,
        required_gaps,
        form_html,
        poster_field: target.poster_field.clone(),
        screenshot_field: target.screenshot_field.clone(),
        spa: None,
    };
    if candidate && target.site_id == "qingwa" {
        return qingwa_offer_candidate_prep(target, prep);
    }
    Ok(prep)
}

/// 青蛙的候选入口不在 `upload.php?isoffer=1`，而是独立的 `offers.php?add_offer=1`
/// 表单（`action="?new_offer=1"`），只收 `type/name/picture/body` 四个文本字段，
/// 没有种子文件框。这里保留普通上传页构造好的标题/分类/简介字段供审阅和站点规则
/// 复用，同时把提交地址、表单页和最终简介来源切到候选页；真正提交时只发送
/// `offers.php` 认识的四个字段（见 `offers_form_fields`）。
fn qingwa_offer_candidate_prep(
    target: &NexusPhp,
    mut prep: PreparedUpload,
) -> Result<PreparedUpload> {
    let offer_url = resolve_url("offers.php?add_offer=1", &target.base);
    let (offer_html, final_offer_url) = target
        .fetch_html_with_url(&offer_url, target.base.as_str())
        .context("抓青蛙候选表单 offers.php?add_offer=1 失败")?;
    if classify_upload_page(&offer_html) != UploadPageKind::StaticForm {
        bail!(
            "[candidate] 青蛙 offers.php?add_offer=1 不是可提交的静态候选表单：{final_offer_url}"
        );
    }
    let action = form_action(&offer_html, &final_offer_url)
        .ok()
        .flatten()
        .ok_or_else(|| anyhow!("[candidate] 青蛙候选页没有找到表单提交地址"))?;
    if !action.to_ascii_lowercase().contains("new_offer=1") {
        bail!("[candidate] 青蛙候选页提交地址不是 new_offer=1：{action}");
    }
    for required in ["type", "name", "body"] {
        if !form::form_has(&offer_html, required) {
            bail!("[candidate] 青蛙候选页缺少必填字段 {required}：{final_offer_url}");
        }
    }
    let descr = submitted_descr(&prep, "").to_string();
    if descr.trim().is_empty() {
        bail!("[candidate] 青蛙候选表单需要简介正文，但普通上传页没有构造出简介");
    }
    let picture = form::image_urls_from_descr(&descr)
        .into_iter()
        .next()
        .unwrap_or_default();
    // 只保留候选页认识的字段会丢掉审阅阶段要看的 descr；保留普通字段，
    // 在提交前由 offers_form_fields 重新裁剪成 type/name/picture/body。
    set_form_field(&mut prep.fields, "body", descr.clone());
    set_form_field(&mut prep.fields, "picture", picture);
    prep.action = action;
    prep.form_url = final_offer_url.to_string();
    prep.form_html = offer_html;
    prep.poster_field = None;
    prep.screenshot_field = None;
    prep.select_notes.push(
        "青蛙候选入口：offers.php?add_offer=1 只交 type/name/picture/body 文本，不上传种子文件；批准后再补种子".into(),
    );
    Ok(prep)
}

fn set_form_field(fields: &mut Vec<Field>, name: &str, value: String) {
    if let Some((_, old)) = fields.iter_mut().find(|(n, _)| n == name) {
        *old = value;
    } else {
        fields.push((name.to_string(), value));
    }
}

pub(super) fn is_offers_form(prep: &PreparedUpload) -> bool {
    let action = prep.action.to_ascii_lowercase();
    let form_url = prep.form_url.to_ascii_lowercase();
    action.contains("new_offer=1")
        || (form_url.contains("offers.php") && form_url.contains("add_offer=1"))
}

/// 站点规则改完简介后刷新候选表单展示的 body/picture，避免审阅和预检看到
/// 旧的 HTML 简介或旧海报直链，跟真正提交的四字段对不上。
pub(super) fn refresh_offers_form_fields(prep: &mut PreparedUpload) {
    if !is_offers_form(prep) {
        return;
    }
    for (name, value) in offers_form_fields(prep) {
        if name == "body" || name == "picture" {
            set_form_field(&mut prep.fields, &name, value);
        }
    }
}

/// 青蛙 offers.php 只收这四个字段；`body` 取已经过站点规则处理后的最终简介，
/// `picture` 取简介第一张图（候选页要求图标/海报直链，不要 BBCode）。
fn offers_form_fields(prep: &PreparedUpload) -> Vec<Field> {
    let descr = submitted_descr(prep, "").to_string();
    let name = field_lookup(&prep.fields, "name").unwrap_or("").to_string();
    let type_value = field_lookup(&prep.fields, "type").unwrap_or("").to_string();
    let picture = form::image_urls_from_descr(&descr)
        .into_iter()
        .next()
        .unwrap_or_default();
    vec![
        ("type".to_string(), type_value),
        ("name".to_string(), name),
        ("picture".to_string(), picture),
        ("body".to_string(), descr),
    ]
}

/// 提交到目标站 upload.php。一次任务只发一次 multipart POST；回包中断时交回
/// “发布结果未确认”，由发后定位核对，绝不原样重投。
pub fn upload_release(
    target: &NexusPhp,
    info: &ReleaseInfo,
    torrent_data: &[u8],
    filename: &str,
    dump_dir: Option<&Path>,
) -> Result<UploadResult> {
    let prep = prepare_upload(target, info)?;
    submit_upload(target, &prep, torrent_data, filename, dump_dir)
}

/// 上传回包调试落盘开关：仅 `BSEND_DUMP_UPLOAD=1/true/on` 时开启，默认关闭。
/// 抽成纯函数便于单测，开关判定不直接读环境变量本身。
pub(super) fn dump_upload_enabled(env: Option<&str>) -> bool {
    matches!(
        env.map(|s| s.trim().to_ascii_lowercase()).as_deref(),
        Some("1") | Some("true") | Some("on")
    )
}

pub(super) fn upload_dump_enabled() -> bool {
    dump_upload_enabled(std::env::var("BSEND_DUMP_UPLOAD").ok().as_deref())
}

/// 把上传回包（状态 / 最终 URL / 非凭据响应头 / 提交字段名 / 正文）写到数据目录
/// `upload-debug/<site>-<unix>-a<attempt>.html`。开关关闭或目录不可用时静默跳过，
/// 不影响主流程；快照已剔除 Cookie/Set-Cookie，正文不含 passkey。
pub(super) fn dump_upload_response(
    dump_dir: Option<&Path>,
    site_id: &str,
    resp: &crate::sites::nexusphp::UploadResponse,
    action: &str,
    fields: &[Field],
    attempt: u8,
) {
    if !upload_dump_enabled() {
        return;
    }
    let Some(dir) = dump_dir else { return };
    let dir = dir.join("upload-debug");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let stamp = now_unix();
    let file = dir.join(format!("{site_id}-{stamp}-a{attempt}.html"));
    let field_names: Vec<&str> = fields.iter().map(|(n, _)| n.as_str()).collect();
    let mut preamble = String::new();
    preamble.push_str("<!-- BoxSend upload debug dump\n");
    preamble.push_str(&format!("site: {site_id}\n"));
    preamble.push_str(&format!("time_unix: {stamp}\n"));
    preamble.push_str(&format!("attempt: {attempt}\n"));
    preamble.push_str(&format!("action: {action}\n"));
    preamble.push_str(&format!("status: {}\n", resp.status));
    preamble.push_str(&format!("final_url: {}\n", resp.final_url));
    preamble.push_str("headers:\n");
    for (k, v) in &resp.headers {
        preamble.push_str(&format!("  {k}: {v}\n"));
    }
    preamble.push_str(&format!(
        "submitted_field_names: {}\n",
        field_names.join(", ")
    ));
    preamble.push_str("-->\n");
    let body = format!("{preamble}{}", resp.body);
    let _ = std::fs::write(&file, body);
}

/// 上传被拒且没解析出具体原因时，把回包正文落到系统临时目录，供事后查拒因。
/// 文件名 `bsend-upload-<站点id>-<毫秒时间戳>.html`，UTF-8 原样写。
/// 写盘失败静默忽略（不把原本的错误吃掉）；成功才返回绝对路径。
pub(super) fn dump_upload_body_to_temp(site_id: &str, body: &str) -> Option<PathBuf> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?
        .as_millis();
    let mut file = std::env::temp_dir();
    file.push(format!("bsend-upload-{site_id}-{stamp}.html"));
    std::fs::write(&file, body.as_bytes()).ok()?;
    Some(file)
}

/// 剥掉 HTML 标签、折叠空白后取前 max 个字符的可见文字；剥不出返回空串。
pub(super) fn visible_text_snippet(html: &str, max: usize) -> String {
    let collapsed: String = strip_tags(html)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    collapsed.chars().take(max).collect()
}

/// 这些是站点没给出明确拒因的兜底结论：回包正文另落临时目录备查。
pub(super) fn is_generic_upload_error(msg: &str) -> bool {
    msg.starts_with("站点拒绝（回包未展开具体原因）：")
        || (msg.starts_with("HTTP ") && msg.contains("未识别的返回"))
}

/// HTTP 200 但回包认不出来：这是「未确认发布」，不是明确的站点拒绝。
/// 403/404 等状态码有明确含义，空回包按后端超时处理，都不走这条兜底。
///
/// 站点上传成功但回包仍是上传表单（既不跳详情页，也没有成功提示）时，
/// 旧兜底会把它当成“必填字段缺失”；站点可能已经建种，只能按未确认处理，
/// 再靠发布名 + 总大小站内核对。
pub(super) fn is_unconfirmed_http_200(msg: &str) -> bool {
    msg.starts_with("HTTP 200 未识别的返回")
        || msg == "服务器未跳转到详情页（必填字段缺失或校验失败）"
}

/// 兜底拒因：把回包正文落临时目录，并在错误信息里附路径和一小段可见文字。
/// 已能解析出具体原因的错误不走这里，文案与行为不变；写盘失败静默忽略。
pub(super) fn augment_upload_error_with_dump(site_id: &str, body: &str, msg: &str) -> String {
    if !is_generic_upload_error(msg) {
        return msg.to_string();
    }
    let Some(path) = dump_upload_body_to_temp(site_id, body) else {
        return msg.to_string();
    };
    let snippet = visible_text_snippet(body, 200);
    if snippet.is_empty() {
        format!("{msg}；回包已存 {}", path.display())
    } else {
        format!("{msg}；回包已存 {}；可见文字：{snippet}", path.display())
    }
}

/// 已实测到的站点种子体积上限（字节）。只放有回包证据的站；没证据的站不猜。
pub(super) fn known_torrent_limit(site_id: &str) -> Option<usize> {
    match site_id {
        // itzmx 回 `torrent_too_large` 的实测上限：266,240 bytes。
        "itzmx" => Some(266_240),
        _ => None,
    }
}

/// 用已构造好的字段提交（`prepare_upload` 的产出）。官方预审、审阅与
/// 正式转种共用同一份字段，永不漂移。
pub fn submit_upload(
    target: &NexusPhp,
    prep: &PreparedUpload,
    torrent_data: &[u8],
    filename: &str,
    dump_dir: Option<&Path>,
) -> Result<UploadResult> {
    if prep.spa.is_some() {
        bail!("SPA 站点提交必须带配置，走 submit_upload_with_config");
    }
    submit_form_upload(target, prep, torrent_data, filename, dump_dir, false)
}

/// 带配置提交：SPA 站走接口，普通站仍走表单。
pub fn submit_upload_with_config(
    cfg: &Config,
    target: &NexusPhp,
    prep: &PreparedUpload,
    torrent_data: &[u8],
    filename: &str,
    dump_dir: Option<&Path>,
) -> Result<UploadResult> {
    if let Some(spa) = prep.spa.as_ref() {
        return spa::submit_spa_upload(cfg, target, prep, spa, torrent_data, filename, dump_dir);
    }
    submit_form_upload(target, prep, torrent_data, filename, dump_dir, false)
}

/// 带配置的真实候选提交；SPA 站没有 `waitcheck` 语义，明确拒绝，不猜接口。
pub fn submit_upload_candidate_with_config(
    _cfg: &Config,
    target: &NexusPhp,
    prep: &PreparedUpload,
    torrent_data: &[u8],
    filename: &str,
    dump_dir: Option<&Path>,
) -> Result<UploadResult> {
    if prep.spa.is_some() {
        bail!("SPA 站点没有候选复选框，不能走 submit_upload_candidate_with_config");
    }
    submit_form_upload(target, prep, torrent_data, filename, dump_dir, true)
}

pub(super) fn candidate_fields(prep: &PreparedUpload) -> Result<Vec<(String, String)>> {
    // 两种候选入口：
    // 1. 普通上传页带 `waitcheck` 复选框（audiences 等），勾上才进候选；
    // 2. tjupt 单独的候选表单 `upload.php?isoffer=1`，提交地址本身带 `isoffer=1`，
    //    没有 waitcheck 复选框，不能再按第 1 种硬要复选框。
    let mut fields = prep.fields.clone();
    if form::form_has(&prep.form_html, "waitcheck") {
        match fields.iter_mut().find(|(name, _)| name == "waitcheck") {
            Some((_, value)) => *value = "1".to_string(),
            None => fields.push(("waitcheck".to_string(), "1".to_string())),
        }
        return Ok(fields);
    }
    if is_offer_candidate_form(prep) {
        return Ok(fields);
    }
    if is_offers_form(prep) {
        return Ok(offers_form_fields(prep));
    }
    bail!("[candidate] 上传页既没有 waitcheck 复选框，也不是 isoffer=1 / offers.php 候选表单，不能走候选提交")
}

fn is_offer_candidate_form(prep: &PreparedUpload) -> bool {
    prep.action.to_ascii_lowercase().contains("isoffer=1")
        || prep.form_url.to_ascii_lowercase().contains("isoffer=1")
}

/// 青蛙 `offers.php?new_offer=1` 候选表单提交：只有文本字段，没有 multipart 文件。
/// 回包若回候选列表或候选详情页才算提交成功；仍停在 add_offer 表单页时只能算未确认，
/// 不能把“还停在表单页”误报成候选已提交。
fn submit_offers_form(
    target: &NexusPhp,
    prep: &PreparedUpload,
    fields: &[Field],
    dump_dir: Option<&Path>,
) -> Result<UploadResult> {
    let resp = target.post_form_html(&prep.action, fields, &prep.form_url)?;
    dump_upload_response(dump_dir, &target.site_id, &resp, &prep.action, fields, 0);
    let body = resp.body.clone();
    let final_url = resp.final_url.clone();
    let note_suffix = prep
        .tag_warn
        .as_deref()
        .map(|w| format!("；{w}"))
        .unwrap_or_default();
    if !(200..300).contains(&resp.status) {
        let last_err = extract_upload_error(&body, resp.status);
        let last_err = augment_upload_error_with_dump(&target.site_id, &body, &last_err);
        bail!("候选提交未成功：{last_err}");
    }
    let lower_url = final_url.to_ascii_lowercase();
    let still_on_form = lower_url.contains("add_offer=1") || lower_url.contains("new_offer=1");
    if let Some(marker) = candidate_marker(&final_url, &body) {
        let offer_url = candidate_offer_url(&final_url, &body, &prep.action);
        return Ok(UploadResult {
            detail_url: offer_url,
            download_url: None,
            message: format!("候选已提交（证据：{marker}；等站点审核，不是正式发布）{note_suffix}"),
            duplicate: false,
            uncertain: false,
            candidate: true,
            body,
            final_url,
        });
    }
    let last_err = extract_upload_error(&body, resp.status);
    if still_on_form && !is_unconfirmed_http_200(&last_err) {
        let last_err = augment_upload_error_with_dump(&target.site_id, &body, &last_err);
        bail!("候选提交未成功：{last_err}");
    }
    // 青蛙实际提交后回包可能仍停在 new_offer=1 且不带候选页跳转；
    // 这时只读查一次候选列表，按标题找到刚提交的条目才算候选成功。
    let offer_name = fields
        .iter()
        .find(|(name, _)| name == "name")
        .map(|(_, value)| value.trim())
        .unwrap_or("");
    if let Some(offer_url) = find_offer_url_by_title(target, offer_name) {
        return Ok(UploadResult {
            detail_url: Some(offer_url.clone()),
            download_url: None,
            message: format!(
                "候选已提交（证据：候选列表新增同标题条目 {offer_url}；等站点审核，不是正式发布）{note_suffix}"
            ),
            duplicate: false,
            uncertain: false,
            candidate: true,
            body,
            final_url,
        });
    }
    let offer_url = candidate_offer_url(&final_url, &body, &prep.action);
    Ok(UploadResult {
        detail_url: offer_url,
        download_url: None,
        message: format!("候选提交结果未确认（回包没有候选证据，不能当正式发布）{note_suffix}"),
        duplicate: false,
        uncertain: true,
        candidate: true,
        body,
        final_url,
    })
}

/// 从候选列表里按标题找候选详情页链接；只读取列表，不点投票/评论。
fn find_offer_url_by_title(target: &NexusPhp, title: &str) -> Option<String> {
    let title = title.trim();
    if title.is_empty() {
        return None;
    }
    let list_url = resolve_url("offers.php", &target.base);
    let (html, final_url) = target
        .fetch_html_with_url(&list_url, target.base.as_str())
        .ok()?;
    let base = final_url;
    let escaped_title = title.replace('&', "&amp;").replace('"', "&quot;");
    let mut from = 0usize;
    while let Some(rel) = html[from..].find("off_details=1") {
        let at = from + rel;
        let tag_start = html[..at].rfind("<a ").unwrap_or(at);
        let tag_end = html[at..].find('>').map(|x| at + x).unwrap_or(at);
        let tag = &html[tag_start..tag_end];
        let title_matches = tag.contains(&escaped_title) || tag.contains(title);
        if title_matches {
            let lower = tag.to_ascii_lowercase();
            if let Some(href_at) = lower.find("href=") {
                let rest = tag[href_at + 5..].trim_start();
                let quote = rest.chars().next()?;
                if quote == '"' || quote == '\'' {
                    if let Some(end) = rest[1..].find(quote) {
                        let raw = rest[1..1 + end].replace("&amp;", "&");
                        if let Ok(url) = base.join(&raw) {
                            return Some(url.to_string());
                        }
                    }
                }
            }
        }
        from = at + "off_details=1".len();
    }
    None
}

fn submit_form_upload(
    target: &NexusPhp,
    prep: &PreparedUpload,
    torrent_data: &[u8],
    filename: &str,
    dump_dir: Option<&Path>,
    allow_candidate: bool,
) -> Result<UploadResult> {
    if let Some(limit) = known_torrent_limit(&target.site_id) {
        if torrent_data.len() > limit {
            bail!(
                "[too_large] 站点判定种子过大：{} 字节超过已知上限 {} 字节（offers.php 候选入口）；未提交上传，程序不自动重试",
                torrent_data.len(),
                limit
            );
        }
    }
    // 候选提交：站点用 `waitcheck=1` 复选框决定“发到候选区”。普通发种绝不替用户
    // 勾选；只有显式候选入口才加，而且站点没有这个复选框时直接拒绝，避免把普通
    // 发种误当候选、或把候选回包误当正式发布。
    let fields = if allow_candidate {
        candidate_fields(prep)?
    } else {
        prep.fields.clone()
    };
    if allow_candidate && is_offers_form(prep) {
        return submit_offers_form(target, prep, &fields, dump_dir);
    }
    // 上传页带只读预览时，先把同一份字段和种子交给站点自己检查。预览明确报错
    // 或明说会进候选区就不提交正式种子；预览服务本身没跑通只记警告，不能因为
    // 一个坏掉的预览把整站发布挡死。
    if let Some(preview_endpoint) = upload_preview::endpoint(&prep.form_html, &prep.form_url) {
        match upload_preview::fetch(
            target,
            &preview_endpoint,
            &fields,
            torrent_data,
            filename,
            &prep.form_url,
        ) {
            Ok(verdict) => {
                let blocking = if allow_candidate {
                    verdict.blocking_reason_with_mode(true)
                } else {
                    verdict.blocking_reason()
                };
                if let Some(reason) = blocking {
                    bail!("[official_preview] {reason}；没有提交正式种子");
                }
                if verdict.ok {
                    let file_note = match (&verdict.file_name, &verdict.file_info_hash) {
                        (Some(name), Some(hash)) => {
                            format!("；站点识别：{name} / {hash}")
                        }
                        _ => String::new(),
                    };
                    eprintln!("官方预览通过：{}{file_note}", verdict.summary());
                } else {
                    eprintln!(
                        "官方预览没通过（{}）；继续按本地门禁提交",
                        verdict.summary()
                    );
                }
            }
            Err(error) => {
                eprintln!("官方预览没跑通（{error:#}）；继续按本地门禁提交");
            }
        }
    }
    // 成功消息末尾追加标签警告（若有）
    let note_suffix = prep
        .tag_warn
        .as_deref()
        .map(|w| format!("；{w}"))
        .unwrap_or_default();
    let resp = match target.post_upload(
        &prep.action,
        &fields,
        "file",
        filename,
        torrent_data,
        &prep.form_url,
    ) {
        Ok(resp) => resp,
        Err(error) if error.is_uncertain() => {
            // 网络层超时/断连，或 2xx 正文读取中断，都不能像站点拒绝那样直接判死；
            // 但也**不能原样重投**：第一次 POST 可能已经被站点收下，只是回包在链路上
            // 断了；再投一次会命中 `existed=1`，把刚发的新种误判成旧种。
            // 这里只交回“未确认”，由发后定位按名称+总大小站内核对：找到就挂回，
            // 找不到才落 posted_unresolved 待人工，绝不靠重投去猜。
            return Ok(UploadResult {
                detail_url: None,
                download_url: None,
                message: format!(
                    "提交上传或读取回包时连接中断（{error:#}）；不重投，先按名称+总大小站内核对是否已被站点收下"
                ),
                duplicate: false,
                uncertain: true,
                candidate: false,
                body: String::new(),
                final_url: String::new(),
            });
        }
        Err(error) => return Err(anyhow!("上传未成功：{error:#}")),
    };
    dump_upload_response(dump_dir, &target.site_id, &resp, &prep.action, &fields, 0);
    let body = resp.body.clone();
    let final_url = resp.final_url.clone();
    let last_err = extract_upload_error(&body, resp.status);
    let last_err = augment_upload_error_with_dump(&target.site_id, &body, &last_err);
    // 5xx 不等于“站点明确拒绝”：有的站会在已经建种后仍回 500，正文还是上传页
    // 或错误模板。ptzone 2026-12-05 的《绝世天劫》就是这种：站点实际建了 200341，
    // 但回包没跳详情页、状态是服务端错误。只要正文仍是上传表单（没有具体拒因），
    // 就按未确认处理，交给发后按名称+总大小核对；403/404 这类明确状态仍直接失败。
    let form_return = body.contains("<form") && body.contains("upload.php");
    let unconfirmed = ((200..300).contains(&resp.status) || resp.status >= 500)
        && (is_unconfirmed_http_200(&last_err)
            || (resp.status >= 500
                && form_return
                && last_err == "服务器未跳转到详情页（必填字段缺失或校验失败）"));
    if !(200..300).contains(&resp.status) && !unconfirmed {
        return Err(anyhow!("上传未成功：{last_err}"));
    }
    // 候选提交的专门回包：NexusPHP 通常跳到 offers.php 或回包挂候选链接。
    // 必须在「已存在 / 正式发布成功」之前判，否则候选页里的 details 链接会被
    // 误当成正式发布，覆盖记录就会凭空多一条“已转种”。
    if allow_candidate {
        if let Some(marker) = candidate_marker(&final_url, &body) {
            let offer_url = candidate_offer_url(&final_url, &body, &prep.action);
            return Ok(UploadResult {
                detail_url: offer_url.clone(),
                download_url: None,
                message: format!(
                    "候选已提交（证据：{marker}；等站点审核，不是正式发布）{note_suffix}"
                ),
                duplicate: false,
                uncertain: false,
                candidate: true,
                body,
                final_url,
            });
        }
        // 候选模式只认候选证据。站点没回候选页、也没写候选标记时，绝不能
        // 掉进下面的“正式发布成功”分支：那会立刻下载并挂 qB，把候选当成
        // 正式种。先按候选待审记下，回访再确认；宁可多一次人工核对，也不能
        // 误挂一个还没批准的种子。
        let offer_url = candidate_offer_url(&final_url, &body, &prep.action);
        return Ok(UploadResult {
            detail_url: offer_url,
            download_url: None,
            message: format!("候选提交结果未确认（回包没有候选证据，不能当正式发布）{note_suffix}"),
            duplicate: false,
            uncertain: true,
            candidate: true,
            body,
            final_url,
        });
    }
    // 有些站按账号等级/候选积分自动把普通提交放进候选区，上传页并不要求勾
    // waitcheck。这里也必须按候选证据拦下，绝不能因为没走 --candidate 就当成
    // 正式发布去下载挂 qB。
    if let Some(marker) = candidate_marker(&final_url, &body) {
        let offer_url = candidate_offer_url(&final_url, &body, &prep.action);
        return Ok(UploadResult {
            detail_url: offer_url,
            download_url: None,
            message: format!(
                "站点把本次提交放进候选区（证据：{marker}；不是正式发布，等站点审核）{note_suffix}"
            ),
            duplicate: false,
            uncertain: false,
            candidate: true,
            body,
            final_url,
        });
    }
    // 「已存在」先判：站点常跳回已有种子详情页，先判成功会误报转种成功。
    // 只认结构性证据（existed=1 跳转 / errorbox），整页自由文本不能当重复，
    // 否则普通校验失败页里的模板措辞会被误判成「站点已有」。
    if let Some(marker) = exist_marker(&final_url, &body) {
        let dup_url = sole_detail_url(&body, &final_url, &prep.action);
        return Ok(UploadResult {
            detail_url: dup_url,
            download_url: None,
            message: format!(
                "站点提示种子已存在（证据：{marker}；视为已覆盖，不算本次转种）{note_suffix}"
            ),
            duplicate: true,
            uncertain: false,
            candidate: false,
            body,
            final_url,
        });
    }
    // 成功：跳到详情页 / 发布成功提示
    if let Some(u) = redirect_detail_url(&final_url, &prep.action) {
        return Ok(UploadResult {
            detail_url: Some(u),
            download_url: None,
            message: format!("发布成功（跳转详情页）{note_suffix}"),
            duplicate: false,
            uncertain: false,
            candidate: false,
            body,
            final_url,
        });
    }
    // 部分站点成功后不发 Location 跳转，回包正文挂新种详情页链接（kufei 实测：
    // 提交后 final_url 仍是上传页，正文带 details.php?id=）。回包不是上传表单
    // 重填页、且正文只有唯一 details.php?id=N 时视为成功。这里只放宽「成功
    // 识别方式」：existed 判定与判重口径不变。
    if let Some(u) = body_detail_success_url(&body, &final_url, &prep.action) {
        return Ok(UploadResult {
            detail_url: Some(u),
            download_url: None,
            message: format!("发布成功（回包正文详情链接）{note_suffix}"),
            duplicate: false,
            uncertain: false,
            candidate: false,
            body,
            final_url,
        });
    }
    // HTTP 200 但页面认不出来：先别判失败。站点可能已经收下种，只是成功页/拒绝页
    // 没有可识别的结构；交给发后定位按名称+总大小检索，找到就挂回，找不到落
    // `posted_unresolved` 待人工确认。403/404 和空回包仍有明确含义，不走这条。
    if unconfirmed {
        return Ok(UploadResult {
            detail_url: None,
            download_url: None,
            message: format!("上传回包未识别（{last_err}）；未确认发布，继续按名称+总大小站内核对"),
            duplicate: false,
            uncertain: true,
            candidate: false,
            body,
            final_url,
        });
    }
    Err(anyhow!("上传未成功：{last_err}"))
}

/// 上传未成功时提取错误（errorbox → 常见错误特征 → 兜底）
/// 站点把失败原因放在 `<h1>上传失败！</h1>` 后面的 `<p>` 里（UBits 实测）。
/// 这种页面的 `<title>` 也含“上传失败”，按普通关键词截取只会拿到标题，
/// 必须从 h1 后面取正文，才能把“黑名单图床”这类真实原因带进审计。
pub(super) fn upload_failure_detail(body: &str) -> Option<String> {
    let h1 = body.find("<h1")?;
    let open_end = h1 + body[h1..].find('>')?;
    let close = open_end + body[open_end..].find("</h1>")?;
    let heading = strip_tags(&body[open_end + 1..close]);
    if !heading.contains("上传失败") && !heading.contains("发布失败") {
        return None;
    }
    let tail = &body[close + 5..];
    let end = tail
        .find("</td>")
        .or_else(|| tail.find("</div>"))
        .unwrap_or_else(|| tail.len().min(800));
    let text = strip_tags(&tail[..end]);
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    if line.is_empty()
        || line == "上传失败！"
        || line == "发布失败！"
        || line.contains("Powered by NexusPHP")
    {
        return None;
    }
    Some(format!("站点拒绝：{line}"))
}

/// 站点用通用错误页拒绝（北洋园上传实测：`<h2>错误！</h2>` 后接
/// “系统检测到以下禁止发布的内容 … 规则编号：47”）。这不是未知回包：
/// 页面已经明确说不能发，必须按站点拒绝记，不能落到 `posted_unresolved`
/// 再让人去猜是否已经建种。
pub(super) fn site_error_page_detail(body: &str) -> Option<String> {
    let heading_end = [
        "<h2>错误！</h2>",
        "<h2>错误</h2>",
        "<h1>错误！</h1>",
        "<h1>错误</h1>",
    ]
    .iter()
    .find_map(|tag| body.find(tag).map(|i| i + tag.len()))?;
    let tail = &body[heading_end..];
    let end = tail
        .find("</table>")
        .unwrap_or_else(|| tail.len().min(2_000));
    let text = strip_tags(&tail[..end]);
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if !lines
        .iter()
        .any(|line| line.contains("禁止发布") || line.contains("规则编号"))
    {
        return None;
    }
    let detail: String = lines.join("；").chars().take(300).collect();
    Some(format!("站点拒绝：{detail}"))
}

pub(super) fn extract_upload_error(body: &str, status: u16) -> String {
    // 种子过大：NexusPHP 系不回错误框，而是回一个 `torrent_too_large` 表单自动跳
    // offers.php（候选区）。这是结构性信号，优先于空壳判断：表单本身没有可见文本，
    // 按普通“未识别返回”记会把站点明确的结论埋掉。
    if body.contains("torrent_too_large") || body.contains("add_offer=1") {
        return "站点判定种子过大（torrent_too_large），要求改走候选（offers.php）；不自动重试"
            .into();
    }
    // 空回包不是“未知页面”：tjupt 对超大种子处理到后端超时后会回 HTTP 200、
    // 正文 0 字节；有的站只回一个没有可见文本的 HTML 空壳。两种都按“后端没给结论”
    // 记，不能混成站点拒绝，也不能让人误以为站点静默通过。
    let visible = strip_tags(body);
    if body.trim().is_empty() || visible.trim().is_empty() {
        return format!(
            "HTTP {status} 空回包（站点后端没有返回内容，通常是处理超时或崩溃；本次未确认发布）"
        );
    }
    if let Some(t) = div_inner_by_key(body, "errorbox") {
        let t = strip_tags(&t).trim().to_string();
        if !t.is_empty() {
            return t;
        }
    }
    if let Some(detail) = site_error_page_detail(body) {
        return detail;
    }
    if let Some(detail) = upload_failure_detail(body) {
        return detail;
    }
    // 缺必填项类拒绝：站点明写某项没填（tjupt 编辑页实测回“有项目没有填写”）。
    // 和后端超时分开报：这是站点明确的校验拒绝，回包里有正文；超时是没有结论。
    const MISSING_FIELD_MARKERS: &[&str] = &[
        "有项目没有填写",
        "没有填写",
        "请填写必填",
        "必填项目",
        "必填字段",
    ];
    if let Some(marker) = MISSING_FIELD_MARKERS.iter().find(|m| body.contains(**m)) {
        let snippet = visible
            .lines()
            .find(|l| l.contains(*marker))
            .unwrap_or(marker)
            .trim()
            .to_string();
        return format!("站点提示缺少必填项：{snippet}");
    }
    for marker in ["已经上传", "已存在", "被人上传", "上传失败", "发布失败"] {
        if let Some(p) = body.find(marker) {
            let seg = strip_tags(&body[p..floor_char_boundary(body, p + 120)]);
            let line = seg.lines().next().unwrap_or("").trim().to_string();
            if !line.is_empty() {
                return format!("站点拒绝（回包未展开具体原因）：{line}");
            }
        }
    }
    if body.to_lowercase().contains("takelogin.php") || body.contains("signinhandler") {
        return "会话失效（返回登录页），请重新导入该站 cookie".into();
    }
    if body.contains("<form") && body.contains("upload.php") {
        return "服务器未跳转到详情页（必填字段缺失或校验失败）".into();
    }
    format!("HTTP {status} 未识别的返回")
}

/// 上传错误信息是不是“站点嫌种子太大、要求走候选”（终态，不重试）。
pub(super) fn site_rejects_size(msg: &str) -> bool {
    msg.contains("torrent_too_large") || msg.contains("种子过大")
}

/// 站点「种子已存在」判定。返回命中的证据描述（写进审计，便于回溯）。
///
/// 只认两类结构性证据：
/// 1. 跳转落到 `details.php?id=…&existed=1`（NexusPHP 重复上传的标准动作）；
/// 2. `errorbox` 里出现重复措辞。
///
/// 过去是整页 `contains`，结果把导航/表单说明/帮助文案里的「已存在」也算命中：
/// 一旦上传页因必填项校验失败被原样返回，就会被记成「站点已有」，凭空造出一条
/// 并不存在的详情页链接。注意：`existed=1` 也只证明「站点认为重复」，不证明
/// 那个 id 是本次内容的条目——回包 id 在实测里 6/6 不可信，仍需逐条核对。
pub(super) fn exist_marker(final_url: &str, body: &str) -> Option<&'static str> {
    if final_url.to_ascii_lowercase().contains("existed=1") {
        return Some("跳转 URL 带 existed=1");
    }
    // 有些站把「该种子已存在！」放在重填页的提示区，正文仍带 multipart 上传表单；
    // 单看 errorbox 或短页面会漏掉。这里只认带「该种子」的完整句子，避免把
    // 上传页帮助文案里的「重复资源会提示种子已存在」误判成重复。
    const EXACT_NOTICES: &[&str] = &[
        "该种子已存在！",
        "该种子已经存在！",
        "该种子已存在",
        "该种子已经存在",
        // 少数站只写“已存在！”；带感叹号比裸“已存在”更像站点提示，
        // 放在精确句后面兜底，避免长页面/重填页漏判。
        "已存在！",
        "已经存在！",
    ];
    const MARKERS: &[&str] = &[
        "已经上传",
        "已存在",
        "被人上传",
        "already exists",
        "Torrent already",
    ];
    // 错误框里的明确重复措辞优先：有的站会把错误框和上传表单一起返回（重填页），
    // 不能因为看到 multipart 就忽略站点说过的「已存在」。
    if let Some(boxed) = div_inner_by_key(body, "errorbox") {
        if let Some(m) = MARKERS.iter().find(|m| boxed.contains(**m)) {
            return Some(*m);
        }
    }
    // 返回体还是上传表单（multipart）：这是校验失败重填，不是重复提示；
    // 但若重填页的普通提示区写着带「该种子」的完整句子，仍要认成重复。
    if body.contains("multipart/form-data") {
        if let Some(m) = EXACT_NOTICES.iter().find(|m| body.contains(**m)) {
            return Some(*m);
        }
        return None;
    }
    // 提示页通常很短；长页面里的零散措辞多半是模板/简介文本
    if body.len() <= 8192 {
        if let Some(m) = MARKERS.iter().find(|m| body.contains(**m)) {
            return Some(*m);
        }
    }
    // 有的站长页面（带页头页脚、超过 8KB）只放一句「该种子已存在！」，
    // 没有 errorbox 也没有 multipart；这时仍按精确完整句认重复。
    if let Some(m) = EXACT_NOTICES.iter().find(|m| body.contains(**m)) {
        return Some(*m);
    }
    None
}

/// 候选提交回包的结构性证据。只认候选页跳转或候选提示页，
/// 不拿上传页帮助文案里的“候选区”三个字当成功。
pub(super) fn candidate_marker(final_url: &str, body: &str) -> Option<&'static str> {
    let lower_url = final_url.to_ascii_lowercase();
    // 候选表单页本身也住在 offers.php 下（add_offer=1 / new_offer=1）：
    // 停在表单页说明页面只是原样返回或校验失败，不能算跳转候选页。
    let still_on_offer_form =
        lower_url.contains("add_offer=1") || lower_url.contains("new_offer=1");
    if !still_on_offer_form && (lower_url.contains("offers.php") || lower_url.contains("offer.php"))
    {
        return Some("跳转候选页");
    }
    if body.contains("multipart/form-data") || upload_form_block(body).is_some() {
        return None;
    }
    // 详情页也走 `details.php`；候选证据必须和详情表里的“候选种子”或
    // “种子状态为候选”一致，不能把导航/侧边栏里的“候选种子”字样当证据。
    if crate::sites::nexusphp::candidate_mark_in(body).is_some() {
        return Some("详情页标候选种子");
    }
    let has_candidate_word = body.contains("候选区") || body.contains("候選區");
    let has_success_word = body.contains("已提交")
        || body.contains("提交成功")
        || body.contains("等待审核")
        || body.contains("等待審核");
    if has_candidate_word && has_success_word {
        return Some("回包提示候选区");
    }
    None
}

/// 候选页地址：优先最终跳转，其次回包里的 offers.php / offer.php 链接。
/// 找不到就返回 None，不自己拼一个没证据的地址。
pub(super) fn candidate_offer_url(final_url: &str, body: &str, action: &str) -> Option<String> {
    let lower_url = final_url.to_ascii_lowercase();
    let still_on_offer_form =
        lower_url.contains("add_offer=1") || lower_url.contains("new_offer=1");
    if !still_on_offer_form && (lower_url.contains("offers.php") || lower_url.contains("offer.php"))
    {
        return Some(final_url.to_string());
    }
    // audiences 实测：候选回包跳的是 details.php，但页面标“候选种子”；
    // 这个详情页仍是候选的证据页，审核通过前不能下载。
    if lower_url.contains("details.php?id=") {
        return Some(final_url.to_string());
    }
    for needle in ["offers.php?id=", "offer.php?id="] {
        if let Some(raw) = href_around(body, needle) {
            let cleaned = raw.replace("&amp;", "&");
            if let Ok(base) = Url::parse(action) {
                if let Ok(url) = base.join(&cleaned) {
                    return Some(url.to_string());
                }
            }
            if cleaned.starts_with("http") {
                return Some(cleaned);
            }
        }
    }
    // 少数站不跳转，只在 200 回包正文里给详情页链接；候选详情页也算证据页。
    sole_detail_url(body, final_url, action)
}

fn href_around(body: &str, needle: &str) -> Option<String> {
    let lower = body.to_ascii_lowercase();
    let pos = lower.find(needle)?;
    let before = &lower[..pos];
    let href = before.rfind("href=")?;
    let rest = body[href + 5..].trim_start();
    let quote = rest.chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let after = &rest[1..];
    let end = after.find(quote)?;
    Some(after[..end].trim().to_string())
}

/// 最终 URL / 响应体里的详情页链接（details.php?id=N）
pub(super) fn redirect_detail_url(final_url: &str, action: &str) -> Option<String> {
    if final_url == action {
        return None;
    }
    let lower = final_url.to_lowercase();
    if lower.contains("details.php?id=") || lower.contains("torrents.php?id=") {
        // 不能是登录页/上传页；`&uploaded=1` 是成功标记（sbpt 实测），
        // 不能因为查询串里带 upload 就把详情页误判成上传页。
        let path = Url::parse(final_url)
            .map(|u| u.path().to_ascii_lowercase())
            .unwrap_or_default();
        if !path.contains("upload") && !lower.contains("login") {
            return Some(final_url.to_string());
        }
    }
    None
}

/// 成功但没跳转：从回包正文取唯一详情页链接。上传表单重填页（校验失败回显，
/// multipart 或仍含文件上传框）不参与——侧边栏挂的旧种链接不能当新种证据。
pub(super) fn body_detail_success_url(body: &str, final_url: &str, action: &str) -> Option<String> {
    if body.contains("multipart/form-data") || upload_form_block(body).is_some() {
        return None;
    }
    sole_detail_url(body, final_url, action)
}

pub(super) fn sole_detail_url(body: &str, final_url: &str, action: &str) -> Option<String> {
    if let Some(u) = redirect_detail_url(final_url, action) {
        return Some(u);
    }
    // 响应体里唯一的 details.php?id=N；`userdetails.php?id=` 是用户主页，不算。
    let base = Url::parse(final_url).or_else(|_| Url::parse(action)).ok()?;
    let mut found: Vec<(String, String)> = Vec::new();
    collect_id_links(body, &base, "details.php?id=", &mut found);
    if found.len() == 1 {
        found.pop().map(|(_, url)| url)
    } else {
        None
    }
}

// ---------------- 审阅模式（不提交） ----------------

/// 审阅时已取到的发布侧载荷：源/目标适配器与源页。
/// 发布器直接复用它们，既不再抓源页/上传页，也保证提交字段与门禁判定是同一份。
pub(crate) struct ReviewCarry {
    pub(super) src: NexusPhp,
    pub(super) tgt: NexusPhp,
    pub(super) page: TorrentPage,
}
