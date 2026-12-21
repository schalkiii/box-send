//! 上传表单解析、字段构造、分类/图片/区域匹配与站点规则落地。
//!
//! 从 `reseed.rs` 拆出；所有函数仍在父模块的命名空间里复用同一套类型。

use super::*;

// ---------------- 目标站上传表单 ----------------

/// 上传表单里要提交的一对键值
pub type Field = (String, String);

/// 上传表单块：action 含 takeupload / 含文件上传框的 `<form>…</form>`。
/// 页面导航条常带搜索表单（search_area 一类），字段解析必须限定在上传表单里。
/// 找不到候选返回 None——页面上根本没有静态上传表单。
pub fn upload_form_block(page: &str) -> Option<&str> {
    let lower = page.to_ascii_lowercase();
    let mut best: Option<(usize, usize, u8)> = None;
    let mut i = 0;
    while let Some(p) = lower[i..].find("<form") {
        let start = i + p;
        let open_end = lower[start..]
            .find('>')
            .map(|j| start + j + 1)
            .unwrap_or(page.len());
        let close = lower[open_end..]
            .find("</form>")
            .map(|j| open_end + j)
            .unwrap_or(page.len());
        let bl = &lower[start..close];
        let score = if bl.contains("type=\"file\"") || bl.contains("type='file'") {
            3u8
        } else if bl.contains("takeupload") {
            2
        } else if bl.contains("new_offer=1")
            || bl.contains("add_offer=1")
            || bl.contains("isoffer=1")
        {
            // 候选表单没有种子文件框（青蛙 offers.php 只交标题/海报/简介文本），
            // 但仍是需要解析 action 和字段的提交表单。
            2
        } else if bl.contains("upload") {
            1
        } else {
            0
        };
        if score > 0 && best.map(|(_, _, s)| score > s).unwrap_or(true) {
            best = Some((start, close, score));
        }
        i = open_end;
    }
    best.map(|(s, e, _)| &page[s..e])
}

/// 解析上传表单页：hidden 透传 + select 默认值（模拟浏览器首轮提交）。
/// 只看上传表单块内（导航搜索表单的 search_area 等不掺进来）。
pub fn parse_form_fields(page: &str) -> Vec<Field> {
    let page = upload_form_block(page).unwrap_or(page);
    let mut fields: Vec<Field> = Vec::new();
    // hidden inputs（to_ascii_lowercase 找偏移、切原串：字节长度一致才安全）
    let lower = page.to_ascii_lowercase();
    let mut i = 0;
    while let Some(p) = lower[i..].find("<input") {
        let start = i + p;
        let end = lower[start..]
            .find('>')
            .map(|j| start + j + 1)
            .unwrap_or(page.len());
        let tag = &page[start..end];
        let tl = tag.to_ascii_lowercase();
        if tl.contains("type=\"hidden\"") || tl.contains("type='hidden'") {
            if let Some(name) = attr(tag, "name") {
                let value = attr(tag, "value").unwrap_or_default();
                if !fields.iter().any(|(n, _)| *n == name) {
                    fields.push((name, value));
                }
            }
        }
        i = end;
    }
    // select 默认值（selected 项，无则首项）。带 [n] 下标的质量下拉
    // （medium_sel[4] 一类）浏览器同样会提交，这里一并透传
    let mut rest = page;
    while let Some(p) = rest.to_ascii_lowercase().find("<select") {
        let after = &rest[p..];
        let close = after
            .to_ascii_lowercase()
            .find("</select>")
            .unwrap_or(after.len());
        let block = &after[..close.min(after.len())];
        if let Some(name) = attr(block, "name") {
            if !fields.iter().any(|(n, _)| *n == name) {
                let value = select_default(block);
                fields.push((name, value));
            }
        }
        rest = &after[(close + 9).min(after.len())..];
    }
    fields
}

pub(super) fn select_default(block: &str) -> String {
    let mut first: Option<String> = None;
    let mut selected: Option<String> = None;
    let mut rest = block;
    while let Some(p) = rest.to_ascii_lowercase().find("<option") {
        let after = &rest[p..];
        let end = after.find('>').map(|j| j + 1).unwrap_or(after.len());
        let tag = &after[..end];
        let v = attr(tag, "value").unwrap_or_default();
        if first.is_none() {
            first = Some(v.clone());
        }
        if tag.to_ascii_lowercase().contains("selected") {
            selected = Some(v);
            break;
        }
        rest = &after[end..];
    }
    selected.or(first).unwrap_or_default()
}

pub(super) fn attr(tag: &str, name: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let key = format!("{name}={quote}");
        if let Some(p) = tag.find(&key) {
            let rest = &tag[p + key.len()..];
            let end = rest.find(quote)?;
            return Some(decode_entities(&rest[..end]));
        }
    }
    // HTML 允许无引号属性（NexusPHP 的 `<select name=type>`、`<input name=name>` 实测就是这样）。
    // 只认前面是空白或标签开头的独立属性，避免把 `data-name=` / `filename=` 当成 `name=`。
    let lower = tag.to_ascii_lowercase();
    let key = format!("{}=", name.to_ascii_lowercase());
    let mut search_from = 0;
    while let Some(rel) = lower[search_from..].find(&key) {
        let p = search_from + rel;
        let boundary_ok = p == 0 || tag[..p].chars().last().is_some_and(|c| c.is_whitespace());
        if boundary_ok {
            let rest = tag[p + key.len()..].trim_start();
            if !rest.starts_with('"') && !rest.starts_with('\'') {
                let end = rest
                    .find(|c: char| c.is_whitespace() || c == '>')
                    .unwrap_or(rest.len());
                if end > 0 {
                    return Some(decode_entities(&rest[..end]));
                }
            }
        }
        search_from = p + key.len();
    }
    None
}

/// 简介里已经缺了哪类条目链接就补哪类；链接本来就在时不重复加。
fn append_missing_media_links(descr: String, info: &ReleaseInfo) -> String {
    let lower = descr.to_lowercase();
    let mut lines: Vec<String> = Vec::new();
    if !lower.contains("imdb.com") {
        if let Some(tt) = &info.imdb {
            lines.push(format!("IMDb：https://www.imdb.com/title/{tt}/"));
        }
    }
    if !lower.contains("douban.com") {
        if let Some(db) = &info.douban {
            lines.push(format!("豆瓣：https://movie.douban.com/subject/{db}/"));
        }
    }
    if !lower.contains("themoviedb.org") {
        if let Some(tm) = &info.tmdb {
            lines.push(format!("TMDB：{tm}"));
        }
    }
    if lines.is_empty() {
        return descr;
    }
    format!(
        "{}\n\n[quote][b]条目链接[/b]\n{}[/quote]",
        descr.trim_end(),
        lines.join("\n")
    )
}

/// 业务字段：在 hidden/select 默认值之上覆盖标题/副标题/简介/MediaInfo/链接/标签，
/// 并按发布名做选档回填（分类/媒介/编码/音频/分辨率）。返回
/// (提交字段, 实际勾选的标签值, 选档提示)。
pub fn build_upload_fields(
    info: &ReleaseInfo,
    page: &str,
    tags_wanted: &[&str],
) -> (Vec<Field>, Vec<String>, Vec<String>) {
    let mut fields = parse_form_fields(page);

    // 标题 / 副标题（Gazelle 系如 dicmusic 用 title/subtitle）
    let (title_field, title_val) = if form_has(page, "name") {
        ("name", info.name.clone())
    } else if form_has(page, "title") {
        ("title", info.name.clone())
    } else {
        ("", String::new())
    };
    if !title_field.is_empty() {
        set_field(&mut fields, title_field, title_val);
    }
    if !info.subtitle.is_empty() {
        if form_has(page, "small_descr") {
            set_field(&mut fields, "small_descr", info.subtitle.clone());
        } else if form_has(page, "subtitle") {
            set_field(&mut fields, "subtitle", info.subtitle.clone());
        }
    }

    // MediaInfo 独立文本域（新版 NexusPHP）；没有就内嵌简介
    let media_field = ["technical_info", "media_info", "media_bdinfo", "mediainfo"]
        .iter()
        .find(|f| form_has(page, f))
        .copied();
    let embed_media = match media_field {
        Some(f) if !info.mediainfo.is_empty() => {
            set_field(&mut fields, f, info.mediainfo.clone());
            false
        }
        _ => !info.mediainfo.is_empty(),
    };
    // 目标站有独立 MediaInfo 栏时，简介里不能再留源站的技术块；否则 LuckPT 的
    // 官方预审会判“简介包含 MediaInfo 文本”（2026-11-30 多份草稿实测）。
    let mut descr_base = info.descr.clone();
    if media_field.is_some() && crate::gates::descr_has_mediainfo_block(&descr_base) {
        descr_base = crate::gates::strip_mediainfo_block(&descr_base);
    }
    let descr = if embed_media && !info.mediainfo.is_empty() {
        format!(
            "{}\n\n[quote][b]MediaInfo[/b]\n[code]{}[/code][/quote]",
            descr_base.trim_end(),
            info.mediainfo
        )
    } else {
        descr_base
    };
    // 剪掉 MediaInfo 时，链接可能正好在同一个技术块里被一起带走；按源页已知 id 补回。
    let descr = append_missing_media_links(descr, info);
    // 简介字段：NexusPHP 是 descr；Gazelle 系（dicmusic）是 release_desc
    if let Some(f) = ["descr", "release_desc", "description", "content"]
        .iter()
        .find(|f| form_has(page, f))
        .copied()
    {
        // WAF 实测：简介里的内联事件属性（onload/onclick 等）按出现次数计分，
        // 真实上传同样会被拦（luckpt 实测 HTTP 403）——提交前统一剥掉，正文不动。
        set_field(&mut fields, f, strip_event_handlers(&descr));
    }

    // 条目链接字段
    if let Some(tt) = &info.imdb {
        for f in ["imdbid", "imdb_url", "url"] {
            if form_has(page, f) {
                let v = if f == "imdbid" {
                    tt.clone()
                } else {
                    format!("https://www.imdb.com/title/{tt}/")
                };
                set_field(&mut fields, f, v);
                break;
            }
        }
    }
    if let Some(db) = &info.douban {
        for f in ["douban", "douban_id", "douban_url"] {
            if form_has(page, f) {
                let v = if f.ends_with("url") {
                    format!("https://movie.douban.com/subject/{db}/")
                } else {
                    db.clone()
                };
                set_field(&mut fields, f, v);
                break;
            }
        }
    }

    // 标签：checkbox 组（tags[] 一类）按文案匹配
    let mut picked: Vec<String> = Vec::new();
    for want in tags_wanted {
        let mut hit = false;
        for (name, value) in match_checkboxes(page, want) {
            if !fields.iter().any(|(n, v)| n == &name && v == &value) {
                fields.push((name, value));
                hit = true;
            }
        }
        // picked_tags stores the requested tag label, not the form value.
        // luckpt uses numeric values (6/5); checking values for "中字" always fails.
        if hit && !picked.iter().any(|p| p == want) {
            picked.push((*want).to_string());
        }
    }

    // 匿名发布默认 no（TTG 等必填）
    if page.to_lowercase().contains("<select")
        && page.contains("name=\"anonymity\"")
        && !fields.iter().any(|(n, _)| n == "anonymity")
    {
        set_field(&mut fields, "anonymity", "no".into());
    }
    // 选档回填：分类/媒介/编码/音频/分辨率（词元唯一配对才填）
    let notes = fill_selects(&mut fields, page, info);
    (fields, picked, notes)
}

/// audiences 的站规要求 MediaInfo 放在 `[mediainfo]` 代码内；通用内嵌块用的是
/// `[code]`，预览端点会明确报“必须包含完整的 Mediainfo/BDInfo 信息，并放入
/// [Mediainfo] 代码内”。只改这一个站的最终简介，其他站继续用 `[code]`。
fn rewrite_audiences_mediainfo_tag(fields: &mut [Field]) {
    let Some((_, descr)) = fields.iter_mut().find(|(name, _)| name == "descr") else {
        return;
    };
    let Some(marker) = descr.rfind("[b]MediaInfo[/b]") else {
        return;
    };
    let Some(open_rel) = descr[marker..].find("[code]") else {
        return;
    };
    let open = marker + open_rel;
    let Some(close_rel) = descr[open..].find("[/code]") else {
        return;
    };
    let close = open + close_rel;
    let mut next = String::with_capacity(descr.len() + 8);
    next.push_str(&descr[..open]);
    next.push_str("[mediainfo]");
    next.push_str(&descr[open + "[code]".len()..close]);
    next.push_str("[/mediainfo]");
    next.push_str(&descr[close + "[/code]".len()..]);
    *descr = next;
}

/// UBits 的站规格式：简介 = 转载引用 + `[ptgen]豆瓣链接[/ptgen]` + 截图。
/// 详情页的海报和豆瓣字段都由 `[ptgen]` 渲染；只贴源站全文和截图会被审核
/// 判“缺海报图”（2026-12-06 383138 现场，管理员改完要求参考这个格式）。
/// 已有 `[ptgen]` 时沿用原标签再按同一格式整理；没有豆瓣 id 时不动。
pub(super) fn rewrite_ubits_ptgen_descr(fields: &mut [Field], info: &ReleaseInfo) {
    let Some((_, descr)) = fields.iter_mut().find(|(name, _)| name == "descr") else {
        return;
    };
    // 源简介自带 ptgen 时沿用它的豆瓣链接；没有才按豆瓣 id 生成。
    let existing = extract_ptgen_tag(descr);
    let tag = if let Some(tag) = existing {
        tag
    } else if let Some(douban) = info
        .douban
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        format!("[ptgen]https://movie.douban.com/subject/{douban}/[/ptgen]")
    } else {
        return;
    };
    // UBits 的标准格式就是「转载/制作声明 + ptgen + 截图」，源站整段豆瓣字段和
    // 剧情由 ptgen 重新生成。这里只保留 quote 块和图片，避免和 ptgen 重复。
    // 源站用 HTML `<fieldset>` 写声明时先转 BBCode，否则会把整段声明一起丢掉。
    let normalized = super::html_to_bbcode(descr);
    let quotes = extract_quote_blocks(&normalized);
    let mut without_quotes = normalized.clone();
    for quote in &quotes {
        without_quotes = without_quotes.replacen(quote, "", 1);
    }
    let images = image_urls_from_descr(&without_quotes);
    let mut parts = quotes;
    parts.push(tag);
    parts.extend(images.iter().map(|url| format!("[img]{url}[/img]")));
    let mut text = parts.join("\n\n");
    while text.contains("\n\n\n") {
        text = text.replace("\n\n\n", "\n\n");
    }
    *descr = text.trim().to_string();
}

/// 取出已有的 `[ptgen]...[/ptgen]` 整块（大小写不敏感）。
fn extract_ptgen_tag(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let start = lower.find("[ptgen]")?;
    let close = lower[start..].find("[/ptgen]")?;
    let end = start + close + "[/ptgen]".len();
    Some(text[start..end].to_string())
}

/// 按出现顺序取出 `[quote]...[/quote]` 整块（含首尾标签）。
fn extract_quote_blocks(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(rel) = text[pos..].find("[quote") {
        let start = pos + rel;
        let Some(open_rel) = text[start..].find(']') else {
            break;
        };
        let body_start = start + open_rel + 1;
        let Some(close_rel) = text[body_start..].find("[/quote]") else {
            break;
        };
        let end = body_start + close_rel + "[/quote]".len();
        out.push(text[start..end].to_string());
        pos = end;
    }
    out
}

/// 动态插入 `cname` / `ename` / `specificcat`，上传页静态 HTML 里没有这三个控件；
/// 只提交通用字段会被 takeupload.php 以“上传失败！”拒绝。
pub fn build_upload_fields_for_site(
    info: &ReleaseInfo,
    page: &str,
    tags_wanted: &[&str],
    site_id: &str,
) -> (Vec<Field>, Vec<String>, Vec<String>) {
    // 标题按目标站规范改写后再参与选档；否则 qingwa 的 `Blu-ray` 会被站点
    // 审核要求改成 `BluRay`，而且改写后仍要用同一份标题匹配下拉/标签。
    let mut site_info = info.clone();
    site_info.name = title_for_site(info, site_id);
    site_info.mediainfo = super::bdinfo_for_site(&site_info.mediainfo, site_id);
    let (mut fields, picked, mut notes) = build_upload_fields(&site_info, page, tags_wanted);
    if matches!(site_id, "agsvpt" | "qingwa") {
        // AGSVPT/青蛙站规要求 MediaInfo 只放独立栏，正文里的「编码参数」技术块
        // 会被审核判成“简介中的 MediaInfo”（2026-12-12《伪装者》552129、
        // 2026-12-15 青蛙 208575）。
        strip_encoded_params_field(&mut fields);
    }
    if site_id == "qingwa" {
        // 青蛙退审文案明确要求“感谢和说明使用 quote 标签放开头”；只包第一段，
        // 不动海报和后面的影片信息。
        quote_qingwa_thanks(&mut fields);
    }
    if site_id == "longpt" {
        fill_longpt_quality_fields(&mut fields, page, &mut notes);
    }
    if site_id == "shuioudao" {
        fill_shuioudao_subtitle(&mut fields, &site_info, &mut notes);
    }
    if site_id == "audiences" {
        rewrite_audiences_mediainfo_tag(&mut fields);
    }
    if site_id == "qingwa" && is_bdinfo_block(&site_info.mediainfo) {
        // 青蛙站规：蓝光原盘/DIY 交 BDInfo 时，音频下拉通常选 Other，具体音轨
        // 让审核看 BDInfo。但站点会自动比对标题里的音频关键字：标题写了
        // `DTS-HD MA` 而下拉选 `Other` 会被退审（Bitter Moon 208692 现场）。
        // 所以标题能认出的音频优先按标题选，认不出才回退 Other。
        let title_audio = qingwa_audio_label(&site_info.name);
        let selected = title_audio
            .and_then(|label| {
                force_select_label(&mut fields, page, "audiocodec_sel", &[label])
                    .map(|(field, label)| (field, label, true))
            })
            .or_else(|| {
                force_select_label(&mut fields, page, "audiocodec_sel", &["Other", "其他"])
                    .map(|(field, label)| (field, label, false))
            });
        if let Some((field, label, from_title)) = selected {
            if from_title {
                notes.push(format!("{field}：按标题音频关键字选「{label}」"));
            } else {
                notes.push(format!("{field}：按青蛙蓝光规则选「{label}」"));
            }
        }
    }
    if site_id == "ubits" {
        rewrite_ubits_ptgen_descr(&mut fields, &site_info);
        fill_ubits_quality_fields(&mut fields, &site_info, page);
    }
    if site_id == "lajidui" {
        fill_lajidui_quality_fields(&mut fields, &site_info, page);
    }
    if site_id == "ptzone" {
        fill_ptzone_quality_fields(&mut fields, page);
    }
    if site_id == "qilin" {
        fill_qilin_quality_fields(&mut fields, &site_info, page, &mut notes);
    }
    if site_id == "panda" {
        fill_panda_quality_fields(&mut fields, page, &mut notes);
    }
    if site_id == "xingyunge" {
        fill_xingyunge_quality_fields(&mut fields, page);
    }
    if site_id == "hdfans" {
        fill_hdfans_quality_fields(&mut fields, &site_info, page, &mut notes);
    }
    if site_id == "ptba" {
        fill_ptba_quality_fields(&mut fields, &site_info, page, &mut notes);
    }
    if site_id == "kufei" {
        fill_kufei_quality_fields(&mut fields, &site_info, page, &mut notes);
    }
    if site_id == "qingwa" {
        fill_qingwa_quality_fields(&mut fields, page, &mut notes);
    }
    if site_id == "dragonhd" {
        fill_dragonhd_quality_fields(&mut fields, page, &mut notes);
    }
    if site_id == "city13" {
        fill_city13_quality_fields(&mut fields, &site_info, page, &mut notes);
    }
    if site_id == "ptlgs" {
        fill_ptlgs_quality_fields(&mut fields, page, &mut notes);
    }
    if site_id == "cyanbug" {
        fill_cyanbug_quality_fields(&mut fields, page, &mut notes);
    }
    if site_id == "luckpt" {
        fill_luckpt_quality_fields(&mut fields, page, &mut notes);
    }
    if site_id == "tjupt" {
        finalize_tjupt_fields(&mut fields, &site_info);
    }
    (fields, picked, notes)
}

/// LongPT 的媒介档把重编码归 `Encode`，不是 `HDTV` 或 `Blu-ray`。
/// 2026-12-11《伪装者》51992 被站点退审：标题检测媒介为 Encode、选择媒介为 HDTV。
/// 2026-12-20 52449《下一个素熙》被站点退审：标题检测媒介为 Encode、选择媒介为 Blu-ray；
/// 标题是 `1080p Blu-ray AVC ...` 且没有 DIY/Remux/原盘字样，按蓝光重编码归 Encode。
fn fill_longpt_quality_fields(fields: &mut Vec<Field>, page: &str, notes: &mut Vec<String>) {
    let name = field_lookup(fields, "name").unwrap_or_default();
    let lower = name.to_ascii_lowercase();
    let hdtv = lower.contains("hdtv");
    let bluray_encode = !hdtv
        && (lower.contains("blu-ray") || lower.contains("bluray"))
        && !lower.contains("remux")
        && !lower.contains("diy")
        && !lower.contains("原盘")
        && ["avc", "hevc", "x264", "x265", "h.264", "h.265"]
            .iter()
            .any(|codec| lower.contains(codec));
    if !hdtv && !bluray_encode {
        return;
    }
    if let Some((field, label)) = force_select_label(fields, page, "medium_sel", &["Encode"]) {
        let reason = if hdtv {
            "HDTV 重编码"
        } else {
            "蓝光重编码"
        };
        notes.push(format!(
            "{field}：LongPT 把{reason}归「{label}」，不选原媒介档"
        ));
    }
}

/// 水管站 AI 审种要求副标题必须带中文名。
/// 2026-12-11《广告狂人》75027 被退：副标题缺少中文名。
/// 只在副标题完全没有汉字时补，已有中文名（哪怕和英文名混排）不重复加。
fn fill_shuioudao_subtitle(fields: &mut [Field], info: &ReleaseInfo, notes: &mut Vec<String>) {
    let Some((field, current)) = fields.iter_mut().find(|(name, _)| name == "small_descr") else {
        return;
    };
    if has_cjk(current) {
        return;
    }
    let Some(cn_name) = main_title_names(info)
        .into_iter()
        .find(|name| has_cjk(name))
    else {
        return;
    };
    let original = current.trim().to_string();
    *current = if original.is_empty() {
        cn_name.clone()
    } else {
        format!("{cn_name} / {original}")
    };
    notes.push(format!(
        "{field}：Shuioudao 要求副标题带中文名，补「{cn_name}」"
    ));
}

/// 北洋园候选页的管理要求：副标题不再重复主标题已有的中英文名，
/// MediaInfo 用 `[mediainfo]` 包起来并放在第一张图之前。
fn finalize_tjupt_fields(fields: &mut [Field], info: &ReleaseInfo) {
    if let Some((_, subtitle)) = fields.iter_mut().find(|(name, _)| name == "small_descr") {
        *subtitle = tjupt_subtitle_without_main_names(subtitle, info);
    }
    if info.mediainfo.is_empty() {
        return;
    }
    let Some((_, descr)) = fields.iter_mut().find(|(name, _)| name == "descr") else {
        return;
    };
    let base = strip_tjupt_mediainfo(descr);
    let block = format!("[mediainfo]{}[/mediainfo]", info.mediainfo.trim());
    let lower = base.to_ascii_lowercase();
    let image_at = ["[img", "<img"]
        .iter()
        .filter_map(|marker| lower.find(marker))
        .min();
    *descr = if let Some(pos) = image_at {
        format!(
            "{}\n\n{}\n\n{}",
            base[..pos].trim_end(),
            block,
            base[pos..].trim_start()
        )
    } else {
        format!("{}\n\n{}", base.trim_end(), block)
    };
}

/// 主标题中文名取自简介的 `◎译名/中文名` 行；英文名从发布名里年份之前那段取。
/// 只删副标题名称区里的同名片名，不碰 `| 4K | 类型 | 导演` 这些尾部信息。
fn tjupt_subtitle_without_main_names(subtitle: &str, info: &ReleaseInfo) -> String {
    // 没有 `| 4K | 类型` 尾部时，整段都是名称区；不能因为找不到分隔符就原样放过。
    let (head, tail) = match subtitle.find(['|', '｜']) {
        Some(pos) => subtitle.split_at(pos),
        None => (subtitle, ""),
    };
    let main_names = main_title_names(info);
    let parts: Vec<&str> = head.split(['/', '／']).map(str::trim).collect();
    let kept: Vec<&str> = parts
        .into_iter()
        .filter(|part| {
            let same = main_names
                .iter()
                .any(|name| part.eq_ignore_ascii_case(name.as_str()));
            !part.is_empty() && !same
        })
        .collect();
    // 名称区全是主标题同名时，只留尾部，避免把重复名又原样放回去。
    if kept.is_empty() {
        return tail.trim_start_matches(['|', '｜']).trim().to_string();
    }
    let names = kept.join(" / ");
    if tail.trim().is_empty() {
        names
    } else {
        format!("{names} {}", tail.trim_start())
    }
}

/// 主标题里可识别的中英文名：中文名先取副标题名称区第一段（与 tjupt
/// `cname` 同源），没有才回退简介 `◎译名/中文名/片名` 行；英文名取发布名
/// 年份前那段。门禁和 tjupt 副标题去重共用这一份。
pub(crate) fn main_title_names(info: &ReleaseInfo) -> Vec<String> {
    let mut names = Vec::new();
    // 中文名优先按 tjupt `cname` 的同一套来源取：先副标题名称区，再看简介。
    // 不能直接先看 `◎片名`：实际简介里 `◎片名 坠入` 在 `◎译名 坠落` 前面，
    // 但站上主标题用的是副标题第一段 `坠落`；搞反会把该留的别名删掉。
    // 名称区第一段不是中文（`1917 / 一九一七`）时不能把后面的别名当主标题名。
    let head = info
        .subtitle
        .split(['|', '｜'])
        .next()
        .unwrap_or(&info.subtitle);
    let first = head
        .split(['/', '／', '、', '，', ','])
        .next()
        .unwrap_or(head)
        .trim();
    let cn = first_bracket_name(&info.subtitle)
        .filter(|name| has_cjk(name))
        .or_else(|| {
            if has_cjk(first) {
                clean_chinese_name(first)
            } else {
                None
            }
        })
        .or_else(|| chinese_name_from_descr(&info.descr));
    if let Some(name) = cn {
        names.push(name);
    }
    if let Some(name) = main_english_name(&info.name) {
        if !names.iter().any(|seen| seen.eq_ignore_ascii_case(&name)) {
            names.push(name);
        }
    }
    names
}

fn main_english_name(name: &str) -> Option<String> {
    let tokens: Vec<&str> = name
        .split(['.', '_', ' '])
        .map(|part| part.trim_matches(['[', ']', '(', ')']))
        .filter(|part| !part.is_empty())
        .collect();
    let is_four_digit = |token: &str| token.len() == 4 && token.chars().all(|c| c.is_ascii_digit());
    // 数字片名：1917.2019.2160p、2012.1080p。第一个四位数字就是片名，
    // 后面跟年份或分辨率时不能把它当成年份截断。
    if let Some(first) = tokens.first() {
        if is_four_digit(first) {
            match tokens.get(1) {
                None => return Some((*first).to_string()),
                Some(next) if is_four_digit(next) || super::tech_rank(next).is_some() => {
                    return Some((*first).to_string());
                }
                _ => {}
            }
        }
    }
    let start = tokens
        .iter()
        .position(|token| token.chars().any(|c| c.is_ascii_alphabetic()))?;
    let mut out: Vec<&str> = Vec::new();
    for token in &tokens[start..] {
        let is_year = is_four_digit(token);
        if is_year && !out.is_empty() {
            break;
        }
        if !out.is_empty() && super::tech_rank(token).is_some() {
            break;
        }
        if token.chars().any(|c| c.is_ascii_alphabetic()) {
            out.push(token);
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out.join(" "))
    }
}

/// 去掉此前内嵌的 MediaInfo 块（通用 `[quote][b]MediaInfo[/b]` 或本站 `[mediainfo]`），
/// 避免重排后出现两份。只移除技术块本身，正文和图片保持原样。
fn strip_tjupt_mediainfo(descr: &str) -> String {
    let mut out = descr.to_string();
    loop {
        let lower = out.to_ascii_lowercase();
        let Some(start) = lower.find("[mediainfo]") else {
            break;
        };
        let Some(close) = lower[start..].find("[/mediainfo]") else {
            break;
        };
        let end = start + close + "[/mediainfo]".len();
        out.replace_range(start..end, "");
    }
    loop {
        let lower = out.to_ascii_lowercase();
        let Some(start) = lower.find("[quote][b]mediainfo[/b]") else {
            break;
        };
        let Some(close) = lower[start..].find("[/quote]") else {
            break;
        };
        let end = start + close + "[/quote]".len();
        out.replace_range(start..end, "");
    }
    out.trim().to_string()
}

/// 青蛙音频下拉的文案与标题里的常见写法。顺序从长到短，避免 `DTS-HD MA`
/// 先被 `DTS` 命中、`DDP` 先被 `DD` 命中。
fn qingwa_audio_label(name: &str) -> Option<&'static str> {
    const RULES: &[(&[&str], &str)] = &[
        (&["DTS-HD MA"], "DTS-HD MA"),
        (&["DTS-HD HRA"], "DTS-HD HRA"),
        (&["DTS:X", "DTS-X"], "DTS:X"),
        (&["TRUEHD ATMOS", "TRUEHD/ATMOS"], "TrueHD Atmos"),
        (&["TRUEHD"], "TrueHD"),
        (&["DDP", "E-AC3", "EAC3", "DD+"], "DDP/E-AC3"),
        (&["DTS"], "DTS"),
        (&["LPCM", "PCM"], "LPCM"),
        (&["DOLBY DIGITAL", "AC3", "AC-3", "DD "], "DD/AC3"),
        (&["FLAC"], "FLAC"),
        (&["AAC"], "AAC"),
        (&["APE"], "APE"),
        (&["WAV"], "WAV"),
        (&["MP3"], "MP3"),
        (&["M4A"], "M4A"),
        (&["OPUS"], "OPUS"),
    ];
    let upper = name.to_ascii_uppercase().replace(['.', '_'], " ");
    RULES
        .iter()
        .find(|(needles, _)| needles.iter().any(|needle| upper.contains(needle)))
        .map(|(_, label)| *label)
}

/// LuckPT 的 `team_sel[4]` 留 0（请选择）不符合站规；源组不是驻站组时选 Other。
fn fill_luckpt_quality_fields(fields: &mut Vec<Field>, page: &str, notes: &mut Vec<String>) {
    if let Some(name) = select_field_names(fields, "team_sel").into_iter().next() {
        if field_lookup(fields, &name).is_some_and(|v| v.is_empty() || v == "0")
            && fill_select_by_label(fields, page, "team_sel", "Other")
        {
            notes.push(format!("{name}：按 LuckPT 规则选「Other」（源组不在站内）"));
        }
    }
}

/// LuckPT 影视要求至少一个内容标签；标签判定完成后才能知道有没有命中，
/// 不能为了过审去勾「中字/原创/DIY」凑数。
pub(super) fn fill_luckpt_tag_note(page: &str, picked: &[String], notes: &mut Vec<String>) {
    if picked.is_empty() && page.contains("name=\"tags[4][]\"") {
        notes.push(
            "LuckPT 要求至少一个内容标签，但源内容没有可匹配的标签；不要勾「中字/原创/DIY」凑数，需人工决定是否走复核"
                .into(),
        );
    }
}

/// 目标站实际提交的标题：先按站点写法规整，再按站点习惯补年份。
/// 审阅/门禁也用这一个函数，避免“表单已改写、门禁还拿旧标题比对”。
pub(super) fn title_for_site(info: &ReleaseInfo, site_id: &str) -> String {
    let mut site_info = info.clone();
    site_info.name = normalize_title_for_site(&site_info.name, site_id);
    if matches!(
        site_id,
        "ptzone" | "qilin" | "dragonhd" | "qingwa" | "novahd" | "cyanbug"
    ) {
        site_info.name = add_release_year(&site_info);
    }
    if site_id == "cyanbug" {
        site_info.name = add_complete_series_range(&site_info);
    }
    if matches!(site_id, "qilin" | "dragonhd" | "qingwa" | "novahd") {
        site_info.name = add_series_marker(&site_info);
    }
    if matches!(site_id, "qingwa" | "novahd") {
        site_info.name = move_series_before_year(&site_info.name);
    }
    site_info.name
}

/// 青蛙站规要求剧集标题里 `Sxx` 排在年份前；NovaHD 站内现有标题
/// 也是 `S01 2020` 这种顺序。源标题是 `... 2020 S01 ...` 时，
/// 改成 `... S01 2020 ...`；已经符合顺序的标题保持不动。
fn move_series_before_year(name: &str) -> String {
    let sep = if name.contains(' ') {
        ' '
    } else if name.contains('.') {
        '.'
    } else {
        return name.to_string();
    };
    let mut parts: Vec<String> = name
        .split(sep)
        .filter(|t| !t.is_empty())
        .map(ToString::to_string)
        .collect();
    let Some(series_at) = parts.iter().position(|t| is_series_marker(t)) else {
        return name.to_string();
    };
    let Some(year_at) = parts.iter().position(|t| is_year_token(t)) else {
        return name.to_string();
    };
    if series_at < year_at {
        return name.to_string();
    }
    let series = parts.remove(series_at);
    parts.insert(year_at, series);
    parts.join(&sep.to_string())
}

fn is_series_marker(token: &str) -> bool {
    let t = token.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    let b = t.as_bytes();
    b.len() >= 2 && b[0] == b'S' && b[1].is_ascii_digit()
}

fn is_year_token(token: &str) -> bool {
    let t = token.trim_matches(|c: char| !c.is_ascii_digit());
    t.len() == 4
        && t.parse::<u16>()
            .is_ok_and(|year| (1900..=2099).contains(&year))
}

/// ptlgs 的 `team_sel` 留 0（请选择）会被 takeupload.php 原样打回上传页。
/// 源组不是站内驻站组时，有 Other 就选 Other，不冒充驻站组。
fn fill_ptlgs_quality_fields(fields: &mut Vec<Field>, page: &str, notes: &mut Vec<String>) {
    if let Some(name) = select_field_names(fields, "team_sel").into_iter().next() {
        if field_lookup(fields, &name).is_some_and(|v| v.is_empty() || v == "0")
            && fill_select_by_label(fields, page, "team_sel", "Other")
        {
            notes.push(format!("{name}：按 ptlgs 规则选「Other」（源组不在站内）"));
        }
    }
}

/// 大青虫的 `team_sel[4]` 默认「请选择一项」；源组 JING 不在站内列表，
/// 按站内规则选 Other，不能把 0 直接提交。
fn fill_cyanbug_quality_fields(fields: &mut Vec<Field>, page: &str, notes: &mut Vec<String>) {
    if let Some(name) = select_field_names(fields, "team_sel").into_iter().next() {
        if field_lookup(fields, &name).is_some_and(|v| v.is_empty() || v == "0")
            && fill_select_by_label(fields, page, "team_sel", "Other")
        {
            notes.push(format!("{name}：按大青虫规则选「Other」（源组不在站内）"));
        }
    }
}

/// qilin / dragonhd 的剧集标题规范是「名称 年份 S**E** ...」；源标题只有
/// `Complete`、正规化时又被去掉时，补一个 `S01`，避免整季合集发成没有季集的标题。
/// 副标题里没有「全 N 集 / 第 N 季 / SxxExx」这类信号就保持原样，不猜。
fn add_series_marker(info: &ReleaseInfo) -> String {
    let name = info.name.trim();
    if name.is_empty() || has_episode_marker(name) || !has_episode_marker(&info.subtitle) {
        return name.to_string();
    }
    let sep = if name.contains(' ') {
        ' '
    } else if name.contains('.') {
        '.'
    } else {
        return name.to_string();
    };
    let mut parts: Vec<String> = name
        .split(sep)
        .filter(|t| !t.is_empty())
        .map(ToString::to_string)
        .collect();
    let Some(at) = parts.iter().position(|t| super::tech_rank(t).is_some()) else {
        return name.to_string();
    };
    parts.insert(at, "S01".to_string());
    parts.join(&sep.to_string())
}

/// ptzone / qilin 的标题习惯带发行年份；源标题没有年份时，从副标题/简介/MediaInfo
/// 抽一个四位年份，插在第一个技术参数前。抽不到就保持原样，不硬编年份。
fn add_release_year(info: &ReleaseInfo) -> String {
    let name = info.name.trim();
    if name.is_empty() || name.contains('[') || has_release_year(name) {
        return name.to_string();
    }
    let Some(year) = release_year(info) else {
        return name.to_string();
    };
    let sep = if name.contains(' ') {
        ' '
    } else if name.contains('.') {
        '.'
    } else {
        return name.to_string();
    };
    let mut parts: Vec<String> = name
        .split(sep)
        .filter(|t| !t.is_empty())
        .map(ToString::to_string)
        .collect();
    let Some(at) = parts.iter().position(|t| super::tech_rank(t).is_some()) else {
        return name.to_string();
    };
    parts.insert(at, year.to_string());
    parts.join(&sep.to_string())
}

/// Cyanbug 的电视剧标题规范是「名称 [年份] S**E**」。整季合集源标题常只有
/// 英文名和 `Complete`，没有季集信息；副标题写「全 41 集」时补成
/// `S01E01-E41`，避免站点按“标题命名不明确”退回。没有整季集数信号就保持原样。
fn add_complete_series_range(info: &ReleaseInfo) -> String {
    let name = info.name.trim();
    if name.is_empty() || has_episode_marker(name) {
        return name.to_string();
    }
    let Some(range) = complete_series_range(&info.subtitle) else {
        return name.to_string();
    };
    let sep = if name.contains(' ') {
        ' '
    } else if name.contains('.') {
        '.'
    } else {
        return name.to_string();
    };
    let mut parts: Vec<String> = name
        .split(sep)
        .filter(|t| !t.is_empty())
        .map(ToString::to_string)
        .collect();
    let Some(at) = parts.iter().position(|t| super::tech_rank(t).is_some()) else {
        return name.to_string();
    };
    parts.insert(at, range);
    parts.join(&sep.to_string())
}

/// 从副标题里读「全 41 集 / 共 41 集」这类整季集数，返回 `S01E01-E41`。
/// 只认 `全/共` 紧跟数字再跟「集」，不拿简介里的分集表或年份猜。
fn complete_series_range(subtitle: &str) -> Option<String> {
    let chars: Vec<char> = subtitle.chars().collect();
    for i in 0..chars.len() {
        if !matches!(chars[i], '全' | '共') {
            continue;
        }
        let mut j = i + 1;
        while j < chars.len() && chars[j].is_whitespace() {
            j += 1;
        }
        let start = j;
        while j < chars.len() && chars[j].is_ascii_digit() {
            j += 1;
        }
        if j == start || j >= chars.len() || chars[j] != '集' {
            continue;
        }
        let total: usize = chars[start..j].iter().collect::<String>().parse().ok()?;
        if total < 2 {
            return None;
        }
        return Some(format!("S01E01-E{total:02}"));
    }
    None
}

/// qilin 的 `processing_sel[4]` 是发行年代，不是文件容器；留 0 会被站点
/// 原样打回。按标题/副标题/简介里的年份选对应档，源组不是驻站组时选 Other。
fn fill_qilin_quality_fields(
    fields: &mut Vec<Field>,
    info: &ReleaseInfo,
    page: &str,
    notes: &mut Vec<String>,
) {
    if let Some(name) = select_field_names(fields, "processing_sel")
        .into_iter()
        .next()
    {
        if field_lookup(fields, &name).is_some_and(|v| v.is_empty() || v == "0") {
            if let Some(year) = release_year(info) {
                let year = year.to_string();
                if fill_select_by_label(fields, page, "processing_sel", &year) {
                    notes.push(format!("{name}：按发行年份选「{year}」"));
                } else if fill_select_by_label(fields, page, "processing_sel", "Earlier")
                    || fill_select_by_label(fields, page, "processing_sel", "更早")
                {
                    notes.push(format!(
                        "{name}：发行年份 {year} 早于站点年代档，选「Earlier/更早」"
                    ));
                } else {
                    notes.push(format!("{name}：站点年代档没有「{year}」，需人工选择"));
                }
            } else {
                notes.push(format!("{name}：源内容抽不到发行年份，需人工选择"));
            }
        }
    }
    if let Some(name) = select_field_names(fields, "team_sel").into_iter().next() {
        if field_lookup(fields, &name).is_some_and(|v| v.is_empty() || v == "0")
            && fill_select_by_label(fields, page, "team_sel", "Other")
        {
            notes.push(format!("{name}：按 qilin 规则选「Other」（源组不在站内）"));
        }
    }
}

/// 熊猫的 `team_sel[4]` 默认是「请选择一项」；源组不是熊猫自家组时选 Other，
/// 不能留空。2026-12-02 预检《怪宴》时发现 `team_sel=0`，站点有 Other=5。
fn fill_panda_quality_fields(fields: &mut Vec<Field>, page: &str, notes: &mut Vec<String>) {
    if let Some(name) = select_field_names(fields, "team_sel").into_iter().next() {
        if field_lookup(fields, &name).is_some_and(|v| v.is_empty() || v == "0")
            && fill_select_by_label(fields, page, "team_sel", "Other")
        {
            notes.push(format!("{name}：按熊猫规则选「Other」（源组不在站内）"));
        }
    }
}

/// ptzone 的 `team_sel` 只有少数驻站组；源组不在列表里时不能留“请选择一项”，
/// 按站内选项选 Other，避免冒充驻站组。
pub(super) fn fill_ptzone_quality_fields(fields: &mut Vec<Field>, page: &str) {
    if let Some(name) = select_field_names(fields, "team_sel").into_iter().next() {
        if field_lookup(fields, &name).is_some_and(|v| v.is_empty() || v == "0") {
            fill_select_by_label(fields, page, "team_sel", "Other");
        }
    }
}

/// 星云阁的 `team_sel` 同样默认「请选择一项」；源组不在站内列表时选 Other，
/// 不能把 0 直接提交。
fn fill_xingyunge_quality_fields(fields: &mut Vec<Field>, page: &str) {
    if let Some(name) = select_field_names(fields, "team_sel").into_iter().next() {
        if field_lookup(fields, &name).is_some_and(|v| v.is_empty() || v == "0") {
            fill_select_by_label(fields, page, "team_sel", "Other");
        }
    }
}

/// UBits 的 `team_sel`（制作组）没有默认值：源组不是 UBits 自家组，按 Other 提交，
/// 避免冒充驻站组。`source_sel`（地区）由通用地区匹配回填。
pub(super) fn fill_ubits_quality_fields(fields: &mut Vec<Field>, _info: &ReleaseInfo, _page: &str) {
    if fields.iter().any(|(n, _)| n == "team_sel[4]") {
        set_field(fields, "team_sel[4]", "5".to_string());
    }
}

/// lajidui 的 `processing_sel` 是文件容器（MP4/MKV），`team_sel` 配不上落 Other；
/// `source_sel`（地区）由通用地区匹配回填。
/// 2026-11-26 两条误发种子（85084/85085）都卡在这三项。
pub(super) fn fill_lajidui_quality_fields(fields: &mut Vec<Field>, info: &ReleaseInfo, page: &str) {
    let container_hay = format!("{} {}", info.name, info.mediainfo).to_ascii_lowercase();
    let container = if container_hay.contains(".mp4") || container_hay.contains("mpeg-4") {
        Some("MP4")
    } else if container_hay.contains(".mkv") || container_hay.contains("matroska") {
        Some("MKV")
    } else {
        None
    };
    if let Some(container) = container {
        fill_select_by_label(fields, page, "processing_sel", container);
    }

    let matched = release_group(&info.name)
        .map(|group| fill_select_by_label(fields, page, "team_sel", &group))
        .unwrap_or(false);
    if !matched {
        // 站点没有这个组时不能冒充驻站组；有 Other 就选 Other。
        fill_select_by_label(fields, page, "team_sel", "Other");
    }
}

/// 红豆饭的质量档用的是「BD原盘 / BD DIY / BD Remux / 1080P/i压制」这套，
/// 通用按 Blu-ray 词元配不上，会留成「请选择」。2026-12-02 预检《女权之声》
/// 时 medium/processing/team 全是 0；这里按标题和简介补齐，仍只填 0/空。
fn fill_hdfans_quality_fields(
    fields: &mut Vec<Field>,
    info: &ReleaseInfo,
    page: &str,
    notes: &mut Vec<String>,
) {
    let hay = format!("{} {}", info.name, info.subtitle);
    let lower = hay.to_ascii_lowercase();
    let uhd = ["2160", "4k", "uhd"].iter().any(|t| lower.contains(t));
    let remux = lower.contains("remux");
    let diy = lower.contains("diy");
    let medium = if uhd {
        if remux {
            Some("UHD Remux")
        } else if diy {
            Some("UHD DIY")
        } else {
            Some("UHD原盘")
        }
    } else if remux {
        Some("BD Remux")
    } else if diy {
        Some("BD DIY")
    } else if lower.contains("blu") || lower.contains("bdrip") {
        Some("BD原盘")
    } else if lower.contains("web") {
        Some("WEB-DL")
    } else if lower.contains("hdtv") {
        Some("HDTV")
    } else {
        None
    };
    if let Some(medium) = medium {
        if let Some(name) = select_field_names(fields, "medium_sel").into_iter().next() {
            if field_lookup(fields, &name).is_some_and(|v| v.is_empty() || v == "0")
                && fill_select_by_label(fields, page, "medium_sel", medium)
            {
                notes.push(format!("{name}：按红豆饭质量档选「{medium}」"));
            }
        }
    }

    // 红豆饭的 processing_sel 是地区（CN/HK/US/UK…），不是处理方式。
    if let Some(name) = select_field_names(fields, "processing_sel")
        .into_iter()
        .next()
    {
        if field_lookup(fields, &name).is_some_and(|v| v.is_empty() || v == "0") {
            let options = select_options(page, &name);
            // 只认产地/国家行，避免 MPAA 分级里的「III(香港)」抢先命中；
            // 产地行没有可识别国家时再退回标题+简介全文。
            let region_hay = region_from_metadata(&info.descr)
                .map(str::to_string)
                .unwrap_or_else(|| format!("{} {}", hay, info.descr));
            if let Some((value, label)) = match_region_option(&options, &region_hay) {
                set_field(fields, &name, value);
                notes.push(format!("{name}：按红豆饭地区档选「{label}」"));
            }
        }
    }

    // `-DIY@Audies` 这类组名在 @ 后面，通用 release_group 只认最后一个连字符。
    if let Some(name) = select_field_names(fields, "team_sel").into_iter().next() {
        if field_lookup(fields, &name).is_some_and(|v| v.is_empty() || v == "0") {
            if let Some(group) = release_group(&info.name) {
                let options = select_options(page, &name);
                if let Some(value) = match_option(&options, &group) {
                    set_field(fields, &name, value);
                    notes.push(format!("{name}：按源组选「{group}」"));
                }
            }
        }
    }
}

/// 苦啡（kufei）的蓝光档写成「BD 原盘 / BD DIY / BD Remux / UHD原盘」，
/// 通用「Blu-ray」别名配不上，2026-12-12《女权之声》预检时 medium_sel 留 0。
/// 按标题和介质结构决定具体档位，不用「Blu-ray」泛词硬套。
fn fill_kufei_quality_fields(
    fields: &mut Vec<Field>,
    info: &ReleaseInfo,
    page: &str,
    notes: &mut Vec<String>,
) {
    let hay = format!("{} {}", info.name, info.subtitle).to_ascii_lowercase();
    let is_blu = hay.contains("blu-ray")
        || hay.contains("bluray")
        || hay.contains("bdrip")
        || info.mediainfo.contains("Blu-ray");
    if !is_blu {
        return;
    }
    let uhd = hay.contains("2160")
        || hay.contains("4k")
        || hay.contains("uhd")
        || info.mediainfo.contains("3840");
    let diy = hay.contains("diy");
    let remux = hay.contains("remux");
    let label = if uhd {
        if diy {
            "UHD DIY"
        } else if remux {
            "UHD Remux"
        } else {
            "UHD原盘"
        }
    } else if diy {
        "BD DIY"
    } else if remux {
        "BD Remux"
    } else {
        "BD 原盘"
    };
    if let Some((field, picked)) = force_select_label(fields, page, "medium_sel", &[label]) {
        notes.retain(|n| !(n.starts_with("medium_sel：名里有") && n.contains("选项没配对")));
        notes.push(format!("{field}：按苦啡蓝光档选「{picked}」"));
    }
}

/// 1PTBA 的 `source_sel` / `medium_sel` 是「Blu-ray/DIY」这类复合档，
/// `processing_sel` 是 Raw/Encode。2026-12-02 预检《女权之声》时通用匹配
/// 只填到 Blu-ray 原盘、processing/team 留 0；DIY 标题要落到 DIY 档。
fn fill_ptba_quality_fields(
    fields: &mut Vec<Field>,
    info: &ReleaseInfo,
    page: &str,
    notes: &mut Vec<String>,
) {
    let hay = format!("{} {}", info.name, info.subtitle).to_ascii_lowercase();
    let diy = hay.contains("diy");
    let remux = hay.contains("remux");
    if diy {
        let want = if hay.contains("uhd") || hay.contains("2160") || hay.contains("4k") {
            "UHD Blu-ray/DIY"
        } else {
            "Blu-ray/DIY"
        };
        for prefix in ["source_sel", "medium_sel"] {
            if let Some((field, label)) = force_select_label(fields, page, prefix, &[want]) {
                notes.push(format!("{field}：按 1PTBA 规则选「{label}」"));
            }
        }
    } else if remux {
        if let Some((field, label)) = force_select_label(fields, page, "source_sel", &["REMUX"]) {
            notes.push(format!("{field}：按 1PTBA 规则选「{label}」"));
        }
    }

    if let Some(name) = select_field_names(fields, "processing_sel")
        .into_iter()
        .next()
    {
        if field_lookup(fields, &name).is_some_and(|v| v.is_empty() || v == "0") {
            let label = if diy || remux { "Raw" } else { "Encode" };
            if fill_select_by_label(fields, page, "processing_sel", label) {
                notes.push(format!("{name}：按 1PTBA 规则选「{label}」"));
            }
        }
    }

    if let Some(name) = select_field_names(fields, "team_sel").into_iter().next() {
        if field_lookup(fields, &name).is_some_and(|v| v.is_empty() || v == "0")
            && fill_select_by_label(fields, page, "team_sel", "Other")
        {
            notes.push(format!("{name}：按 1PTBA 规则选「Other」（源组不在站内）"));
        }
    }
}

/// 青蛙的制作组下拉没有默认值；源组不是 FROG/FROGE/FROGWeb 等驻站组时选 Other。
/// 2026-12-02 预检《弥留之国的爱丽丝》时 `team_sel=0`，站点有 Other=5。
fn fill_qingwa_quality_fields(fields: &mut Vec<Field>, page: &str, notes: &mut Vec<String>) {
    if let Some(name) = select_field_names(fields, "team_sel").into_iter().next() {
        if field_lookup(fields, &name).is_some_and(|v| v.is_empty() || v == "0")
            && fill_select_by_label(fields, page, "team_sel", "Other")
        {
            notes.push(format!("{name}：按青蛙规则选「Other」（源组不在站内）"));
        }
    }
}

/// 龙之家的 `team_sel` 默认是「请选择」；源组 JING 不在站内列表时选 Other，
/// 不能留空。2026-12-02 预检《伪装者》时发现 `team_sel=0`，站点有 Other=8。
fn fill_dragonhd_quality_fields(fields: &mut Vec<Field>, page: &str, notes: &mut Vec<String>) {
    if let Some(name) = select_field_names(fields, "team_sel").into_iter().next() {
        if field_lookup(fields, &name).is_some_and(|v| v.is_empty() || v == "0")
            && fill_select_by_label(fields, page, "team_sel", "Other")
        {
            notes.push(format!("{name}：按龙之家规则选「Other」（源组不在站内）"));
        }
    }
}

/// 城市 13 的 `processing_sel` 不是处理方式，而是地区（中国/日本/韩国/欧美…）。
/// 通用选档把它当处理方式，2026-12-02 预检《广告狂人》时留在“请选择”；
/// 这里只在选项确实是地区时，按简介里的产地行补。
fn fill_city13_quality_fields(
    fields: &mut Vec<Field>,
    info: &ReleaseInfo,
    page: &str,
    notes: &mut Vec<String>,
) {
    if let Some(name) = select_field_names(fields, "processing_sel")
        .into_iter()
        .next()
    {
        if field_lookup(fields, &name).is_some_and(|v| v.is_empty() || v == "0") {
            let options = select_options(page, &name);
            if options_are_regions(&options) {
                let hay = format!("{} {} {}", info.name, info.subtitle, info.descr);
                if let Some((value, label)) = match_region_option(&options, &hay) {
                    set_field(fields, &name, value);
                    notes.push(format!("{name}：按城市 13 地区档选「{label}」"));
                }
            }
        }
    }
    // 制作组默认「请选择一项」；源组不是站内组时选 Other，不能留 0。
    if let Some(name) = select_field_names(fields, "team_sel").into_iter().next() {
        if field_lookup(fields, &name).is_some_and(|v| v.is_empty() || v == "0")
            && fill_select_by_label(fields, page, "team_sel", "Other")
        {
            notes.push(format!("{name}：按城市 13 规则选「Other」（源组不在站内）"));
        }
    }
}

/// 只填当前为空/0 的同前缀下拉；选项文案必须真实存在。
pub(super) fn fill_select_by_label(
    fields: &mut Vec<Field>,
    page: &str,
    prefix: &str,
    label: &str,
) -> bool {
    let Some(name) = select_field_names(fields, prefix).into_iter().next() else {
        return false;
    };
    let cur = field_lookup(fields, &name).unwrap_or("").to_string();
    if !cur.is_empty() && cur != "0" {
        return true;
    }
    let options = select_options(page, &name);
    if let Some(value) = match_option(&options, label) {
        set_field(fields, &name, value);
        return true;
    }
    false
}

/// 剧集类型/地区归类线索（标题/简介命中即归类；归不出走兜底「其他」）。
/// 这里是站点下拉/快捷选项的既有标签，先于简介里的产地行匹配。
pub(super) const SERIES_REGIONS: &[&str] =
    &["大陆", "港台", "美剧", "日剧", "韩剧", "英剧", "泰剧"];

/// 简介里明确写出的产地/国家行。标题里的地名可能只是片名（如《美国往事》），
/// 不能压过 `◎产　　地　德国` 这类明确元数据；因此只在带“产地/国家/地区”
/// 字样的行里找，且放在 [`SERIES_REGIONS`] 之后做兜底。
const METADATA_REGION_ALIASES: &[(&str, &[&str])] = &[
    ("大陆", &["中国大陆", "大陆", "Mainland China"]),
    ("香港", &["香港", "Hong Kong", "HK"]),
    ("台湾", &["台湾", "台灣", "Taiwan"]),
    ("德国", &["德国", "德國", "Germany", "Deutschland"]),
    ("法国", &["法国", "法國", "France"]),
    ("英国", &["英国", "英國", "United Kingdom", "UK"]),
    ("美国", &["美国", "美國", "United States", "USA"]),
    ("日本", &["日本", "Japan"]),
    ("韩国", &["韩国", "韓國", "South Korea", "Korea"]),
    ("印度", &["印度", "India"]),
    ("泰国", &["泰国", "泰國", "Thailand"]),
    ("澳大利亚", &["澳大利亚", "澳洲", "Australia"]),
    ("新西兰", &["新西兰", "紐西蘭", "New Zealand"]),
    ("加拿大", &["加拿大", "Canada"]),
    ("意大利", &["意大利", "Italy"]),
    ("西班牙", &["西班牙", "Spain"]),
    ("俄罗斯", &["俄罗斯", "俄羅斯", "Russia"]),
    ("波兰", &["波兰", "Poland"]),
    ("丹麦", &["丹麦", "Denmark"]),
    ("瑞典", &["瑞典", "Sweden"]),
    ("挪威", &["挪威", "Norway"]),
    ("芬兰", &["芬兰", "Finland"]),
    ("荷兰", &["荷兰", "Netherlands"]),
    ("比利时", &["比利时", "Belgium"]),
    ("奥地利", &["奥地利", "Austria"]),
    ("瑞士", &["瑞士", "Switzerland"]),
];

/// 从简介的产地/国家/地区行里取国家名。
///
/// 只扫描带标签的行，避免标题里的地名（片名）被当成产地；`◎产　　地　德国`
/// 中间是全角空格，先去掉空白再匹配标签和别名。一行写多个国家时取最先出现的那一个，
/// 不按别名表顺序取。
pub(super) fn region_from_metadata(hay: &str) -> Option<&'static str> {
    for line in hay.lines() {
        let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
        let lower = compact.to_lowercase();
        let labelled = ["产地", "國家", "国家", "地区", "地區", "country"]
            .iter()
            .any(|k| compact.contains(k) || lower.contains(k));
        if !labelled {
            continue;
        }
        let mut first: Option<(usize, &'static str)> = None;
        for (label, aliases) in METADATA_REGION_ALIASES {
            for alias in *aliases {
                if let Some(pos) = alias_position(&compact, alias) {
                    if first.is_none_or(|(best, _)| pos < best) {
                        first = Some((pos, label));
                    }
                }
            }
        }
        if let Some((_, label)) = first {
            return Some(label);
        }
    }
    None
}

/// 别名在文本里的位置。`hay` 传入的是已去掉空白的行（见 [`region_from_metadata`]），
/// 英文别名也按去空白后的形式匹配；按整词边界匹配，避免 `UK` 命中 `Ukraine`、
/// `Korea` 命中 `Korean`；中文别名直接按子串匹配。
fn alias_position(hay: &str, alias: &str) -> Option<usize> {
    if !alias.is_ascii() {
        return hay.find(alias);
    }
    let lower = hay.to_ascii_lowercase();
    let needle: String = alias
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    let mut from = 0;
    while let Some(pos) = lower[from..].find(&needle) {
        let abs = from + pos;
        let before = lower[..abs].chars().next_back();
        let after = lower[abs + needle.len()..].chars().next();
        let boundary = |c: Option<char>| c.is_none_or(|c| !c.is_ascii_alphanumeric());
        if boundary(before) && boundary(after) {
            return Some(abs);
        }
        from = abs + needle.len();
    }
    None
}

/// 从简介的「译名/又名/别名」行取备选片名，用来按别名再查一次目标站。
///
/// 豆瓣格式是 `◎译　　名　中文名 / 英文名 / 别名(台)`：标签中间夹全角空格，
/// 所以先按第一个「名」字切出标签，再去掉空白认「译 / 又 / 别 / 其他译」。
/// 以 `/`（全角也算）分词，去掉末尾 `(台)` 这类地区备注；最多取 2 个：
/// 第一个名字（通常是中文名）加第一个纯英文名。韩文原名等其余别名不查，
/// 避免多花检索预算又查不到中文站常用的英文发布名。
pub(super) fn alternate_titles(descr: &str) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for line in descr.lines() {
        let Some(rest) = line.trim_start().strip_prefix('◎') else {
            continue;
        };
        let Some(pos) = rest.find('名') else {
            continue;
        };
        let label: String = rest[..pos].chars().filter(|c| !c.is_whitespace()).collect();
        if !matches!(
            label.as_str(),
            "译" | "又" | "别" | "其他译" | "其它译" | "其他別" | "其它別"
        ) {
            continue;
        }
        let value = rest[pos + '名'.len_utf8()..].trim_start_matches([' ', '　', ':', '：', '\t']);
        for part in value.split(['/', '／']) {
            let title = clean_alternate_title(part);
            if !title.is_empty() && !all.iter().any(|t| t.eq_ignore_ascii_case(&title)) {
                all.push(title);
            }
        }
    }
    let mut picked: Vec<String> = Vec::new();
    if let Some(first) = all.first() {
        picked.push(first.clone());
    }
    // 第一个是中文名时再补一个英文名；第一个已经是英文名就不重复查。
    if !picked.iter().any(|t| t.is_ascii()) {
        if let Some(latin) = all
            .iter()
            .find(|t| t.is_ascii() && !t.chars().all(|c| c.is_ascii_digit()))
        {
            picked.push(latin.clone());
        }
    }
    picked
}

/// 单个备选片名：去掉首尾空白、方括号和末尾的 `(台)/(港)` 地区备注；
/// 太短、太长或带链接的丢弃，避免把简介里的说明文字当片名去检索。
fn clean_alternate_title(part: &str) -> String {
    let stripped: String = part
        .chars()
        .filter(|c| !matches!(c, '【' | '】' | '《' | '》' | '"' | '“' | '”'))
        .collect();
    let mut title = stripped.trim();
    let last = title.chars().last();
    if matches!(last, Some(')') | Some('）')) {
        let close = last.unwrap();
        let open = if close == '）' { '（' } else { '(' };
        if let Some(i) = title.rfind(open) {
            let inner = &title[i + open.len_utf8()..title.len() - close.len_utf8()];
            if !inner.is_empty() && inner.chars().count() <= 12 {
                title = title[..i].trim();
            }
        }
    }
    let count = title.chars().count();
    if !(4..=80).contains(&count)
        || title.contains("http")
        || title.contains('[')
        || title.contains(']')
        || title.contains('=')
    {
        return String::new();
    }
    title.to_string()
}

/// 按站点规则补分类下 JS 异步注入的附加必填字段。
///
/// 静态上传页里没有这些控件（页面 JS 再从分类片段接口拉）；规则由
/// [`SiteRules.category_rules`](crate::gates::SiteRules) 声明。能拉到分类片段时，
/// 以片段里的真实控件名为准；派生不出中文名/英文名就记缺口落人工，不发空值。
pub fn prepare_category_fields(
    target: &NexusPhp,
    prep: &mut PreparedUpload,
    info: &ReleaseInfo,
    rules: &crate::gates::SiteRules,
) {
    let Some(type_val) = field_lookup(&prep.fields, "type") else {
        return;
    };
    let Some(rule) = rules.category_rules.iter().find(|r| r.category == type_val) else {
        return;
    };
    // 拉分类控件定义片段；拉不到就不猜字段名，记缺口落人工。
    let fragment: Option<String> = match &rule.detail_endpoint {
        Some(template) => {
            let rel = template.replace("{catid}", type_val);
            let url = resolve_url(&rel, &target.base);
            match target.fetch_html(&url, &prep.form_url) {
                Ok(html) => Some(html),
                Err(e) => {
                    prep.required_gaps.push(format!(
                        "必填缺失：分类 {type_val} 的附加字段定义片段拉取失败（{e:#}），落人工核对"
                    ));
                    return;
                }
            }
        }
        None => None,
    };
    let controls_html = fragment.as_deref().unwrap_or(&prep.form_html);
    apply_category_rule_fields(
        &mut prep.fields,
        &mut prep.required_gaps,
        info,
        controls_html,
        rule,
    );
}

/// 纯逻辑部分：按规则把派生值补进字段；控件不在片段/页面里、或派生不出值就记缺口。
pub(super) fn apply_category_rule_fields(
    fields: &mut Vec<Field>,
    gaps: &mut Vec<String>,
    info: &ReleaseInfo,
    controls_html: &str,
    rule: &crate::gates::CategoryRule,
) {
    let hay = format!("{} {} {}", info.subtitle, info.descr, info.name);
    for f in &rule.fields {
        // 只认真实控件；片段/静态页里都没有这个字段名就不臆造。
        if !form_has(controls_html, &f.field) {
            gaps.push(format!(
                "必填缺失：{}（分类 {} 的异步控件里找不到该字段）",
                f.field, rule.category
            ));
            continue;
        }
        let cur = field_lookup(fields, &f.field)
            .unwrap_or("")
            .trim()
            .to_string();
        match f.kind {
            crate::gates::CategoryFieldKind::ChineseName => {
                if !cur.is_empty() {
                    continue;
                }
                let cname = chinese_name_from_plain_subtitle(&info.subtitle)
                    .or_else(|| {
                        first_bracket_name(&info.subtitle)
                            .filter(|v| !looks_like_release_tag(v) && !is_language_tag(v))
                    })
                    .or_else(|| chinese_name_from_descr(&info.descr));
                match cname {
                    Some(v) => set_field(fields, &f.field, v),
                    None => gaps.push(format!(
                        "必填缺失：{}（派生不出中文名，落人工核对）",
                        f.field
                    )),
                }
            }
            crate::gates::CategoryFieldKind::EnglishName => {
                if !cur.is_empty() {
                    continue;
                }
                let ename = info.name.trim().to_string();
                if ename.is_empty() {
                    gaps.push(format!(
                        "必填缺失：{}（主标题为空，派生不出英文名，落人工核对）",
                        f.field
                    ));
                } else {
                    set_field(fields, &f.field, ename);
                }
            }
            crate::gates::CategoryFieldKind::SpecificCat => {
                if !cur.is_empty() {
                    continue;
                }
                let region = SERIES_REGIONS
                    .iter()
                    .find(|r| hay.contains(**r))
                    .map(|r| r.to_string())
                    .or_else(|| region_from_metadata(&hay).map(str::to_string));
                let value = region_or_default(region, &f.default);
                set_field(fields, &f.field, value);
            }
            crate::gates::CategoryFieldKind::District => {
                if !cur.is_empty() {
                    continue;
                }
                // 电影分类只认简介里的产地/国家行；标题里的地名可能只是片名，
                // 剧集标签（美剧/英剧）也不是站点电影分类接受的地区值。
                let region = region_from_metadata(&info.descr).map(str::to_string);
                let value = region_or_default(region, &f.default);
                set_field(fields, &f.field, value);
            }
            crate::gates::CategoryFieldKind::Checkbox => {
                if fields.iter().any(|(n, _)| n == &f.field) {
                    continue;
                }
                let value = f.default.clone().unwrap_or_else(|| f.field.clone());
                fields.push((f.field.clone(), value));
            }
        }
    }
}

/// 地区字段的兜底：先用来简介/站点标签推出的值，再用规则默认值，最后才是“其他”。
/// `SpecificCat` 和 `District` 共用，避免两处默认值以后改漏一处。
fn region_or_default(region: Option<String>, default: &Option<String>) -> String {
    region
        .or_else(|| default.clone())
        .unwrap_or_else(|| "其他".to_string())
}

/// 副标题没有 `【...】` 时，从“中文名/英文名/别名”里取第一段像片名的中文。
/// 只看 `|` 前面的名称区，避免把「类型:」「导演:」或 4K/制作组当成中文名。
fn chinese_name_from_plain_subtitle(s: &str) -> Option<String> {
    let head = s.split(['|', '｜']).next().unwrap_or(s);
    // 剧集源站常写 `国产剧--伪装者[无台标完整版 全41集1080P]`：
    // `--` 前是分类、方括号里是版本说明，真正的中文名在中间。
    let head = head.rsplit("--").next().unwrap_or(head);
    let head = head.split(['[', '【']).next().unwrap_or(head);
    head.split(['/', '、', '，', ','])
        .map(str::trim)
        .find_map(clean_chinese_name)
}

/// 方括号里常写的是版本/画质说明，不是片名。`【大侦探波洛】` 这类才算名字；
/// `[无台标完整版 全41集1080P]` 不能塞进北洋园 `cname`。
fn looks_like_release_tag(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    name.contains('集')
        || name.contains("台标")
        || name.contains("完整版")
        || name.contains("国配")
        || name.contains("中字")
        || lower.contains("1080p")
        || lower.contains("2160p")
        || lower.contains("4k")
        || lower.contains("hdr")
        || lower.contains("web-dl")
}

/// 方括号里只有单个语言/国家字（`[英|评论音轨]`、`[国]`）时不是片名。
fn is_language_tag(name: &str) -> bool {
    matches!(
        name.trim(),
        "英" | "国" | "粤" | "中" | "台" | "日" | "韩" | "美" | "法" | "德"
    )
}

/// 简介只在明确的 `◎译名/◎中文名/◎片名` 行里找中文名。
/// 不能扫任意含汉字的行：跨站简介开头的 `[quote]`、`ARDTU工具自动发布`
/// 或 HTML 引用块都会先命中，把广告写进 tjupt 的 `cname`。
fn chinese_name_from_descr(descr: &str) -> Option<String> {
    const LABELS: [&str; 5] = ["译　　名", "译名", "中文名", "片　　名", "片名"];
    for line in descr.lines() {
        let line = line.trim().trim_start_matches(['●', '◎']).trim();
        let Some(rest) = LABELS
            .iter()
            .find_map(|label| line.strip_prefix(*label))
            .map(str::trim)
        else {
            continue;
        };
        let rest = rest.trim_start_matches([':', '：']).trim();
        if let Some(name) = rest
            .split(['/', '、', '，', ','])
            .map(str::trim)
            .find_map(clean_chinese_name)
        {
            return Some(name);
        }
    }
    None
}

fn clean_chinese_name(s: &str) -> Option<String> {
    let name = s
        .trim()
        .trim_matches(|c| matches!(c, '【' | '】' | '[' | ']' | '《' | '》' | '“' | '”' | '"'));
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 || !has_cjk(name) {
        return None;
    }
    if name.contains('<')
        || name.contains('>')
        || name.contains('[')
        || name.contains(']')
        || name.contains("http")
        || name.starts_with("类型")
        || name.starts_with("导演")
        || name.starts_with("主演")
        || name.starts_with("产地")
        || name.starts_with("语言")
        || name.starts_with("字幕")
    {
        return None;
    }
    Some(name.to_string())
}

pub(super) fn first_bracket_name(s: &str) -> Option<String> {
    for (open, close) in [('【', '】'), ('[', ']'), ('《', '》')] {
        if let Some(start) = s.find(open) {
            let body_start = start + open.len_utf8();
            if let Some(end) = s[body_start..].find(close) {
                let body = &s[body_start..body_start + end];
                // `【中文名/英文名/别名】` 只取第一段做中文名；整串塞给
                // 站点会把英文名和别名一起写进主标题（tjupt 652794 现场）。
                // 如果英文名排在前面，优先取含汉字的那一段，避免把英文名
                // 当成 cname。
                let mut fallback = None;
                for part in body.split(['/', '|', '｜']).map(str::trim) {
                    if part.is_empty() {
                        continue;
                    }
                    if has_cjk(part) {
                        return Some(part.to_string());
                    }
                    if fallback.is_none() {
                        fallback = Some(part.to_string());
                    }
                }
                if let Some(name) = fallback {
                    return Some(name);
                }
            }
        }
    }
    None
}

/// 覆盖式设置字段：同名先删再推
pub(super) fn set_field(fields: &mut Vec<Field>, name: &str, value: String) {
    fields.retain(|(n, _)| n != name);
    fields.push((name.to_string(), value));
}

/// 表单控件里有没有这个名字的字段（input/textarea/select 的 name 属性）。
/// 只认真控件：`<meta name="description">` 与 JS 里的同名字符串不算（hdcity 实测踩过）。
pub(super) fn form_has(page: &str, name: &str) -> bool {
    let lower = page.to_ascii_lowercase();
    for tag_name in ["<input", "<textarea", "<select"] {
        let mut i = 0;
        while let Some(p) = lower[i..].find(tag_name) {
            let start = i + p;
            let end = lower[start..]
                .find('>')
                .map(|j| start + j + 1)
                .unwrap_or(page.len());
            if attr(&page[start..end], "name").as_deref() == Some(name) {
                return true;
            }
            i = end;
        }
    }
    false
}

/// 从简介里按出现顺序抽图片 URL：HTML `<img src>`、BBCode `[img]…[/img]`
/// 与带尺寸的 `[img=宽x高]…[/img]` 都认。只接受绝对 http(s) 地址；重复图只留
/// 第一处，避免海报和截图字段重复提交。
pub(crate) fn image_urls_from_descr(descr: &str) -> Vec<String> {
    let mut urls: Vec<String> = Vec::new();
    let mut push = |u: &str| {
        let u = u.trim();
        if (u.starts_with("http://") || u.starts_with("https://")) && !urls.iter().any(|x| x == u) {
            urls.push(u.to_string());
        }
    };
    let lower = descr.to_ascii_lowercase();
    let mut pos = 0;
    while pos < lower.len() {
        let html_at = lower[pos..].find("<img");
        let bbcode_at = lower[pos..].find("[img");
        let (relative, is_html) = match (html_at, bbcode_at) {
            (Some(html), Some(bbcode)) if html <= bbcode => (html, true),
            (Some(_), Some(bbcode)) => (bbcode, false),
            (Some(html), None) => (html, true),
            (None, Some(bbcode)) => (bbcode, false),
            (None, None) => break,
        };
        let start = pos + relative;
        if is_html {
            let end = lower[start..]
                .find('>')
                .map(|offset| start + offset + 1)
                .unwrap_or(descr.len());
            if let Some(src) = attr(&descr[start..end], "src") {
                push(&src);
            }
            pos = end.max(start + 4);
            continue;
        }

        let Some(open_end) = lower[start..].find(']') else {
            pos = start + 4;
            continue;
        };
        let open_end = start + open_end;
        let open = &lower[start..=open_end];
        if open != "[img]" && !open.starts_with("[img=") {
            pos = start + 4;
            continue;
        }
        let content_start = open_end + 1;
        let tail = &lower[content_start..];
        let end = tail.find("[/img]");
        let next_opener = ["<img", "[img"]
            .iter()
            .filter_map(|marker| tail.find(marker))
            .min();
        // 当前 opener 没有闭合，或闭合前又出现新的图片 opener：放弃当前片段，
        // 从内容起点继续扫，不能把后一张图一起吞掉。
        if next_opener.is_some_and(|next| end.is_none_or(|close| next < close)) {
            pos = content_start;
            continue;
        }
        let Some(end) = end else {
            pos = content_start;
            continue;
        };
        push(&descr[content_start..content_start + end]);
        pos = content_start + end + "[/img]".len();
    }
    urls
}

/// 上传页把海报/截图放在独立字段时，从简介图片里抽出来填入。
/// 只填页面真实存在的字段；配置里的旧字段名（站点改版后已消失）不会硬塞。
pub(super) fn fill_image_fields(
    fields: &mut Vec<Field>,
    page: &str,
    descr: &str,
    poster_field: Option<&str>,
    screenshot_field: Option<&str>,
) {
    let urls = image_urls_from_descr(descr);
    if urls.is_empty() {
        if let Some(name) = poster_field {
            if form_has(page, name) {
                fields.retain(|(n, _)| n != name);
            }
        }
        if let Some(name) = screenshot_field {
            if form_has(page, name) {
                fields.retain(|(n, _)| n != name);
            }
        }
        return;
    }
    let mut poster_used = false;
    if let Some(name) = poster_field {
        if form_has(page, name) {
            set_field(fields, name, urls[0].clone());
            poster_used = true;
        }
    }
    if let Some(name) = screenshot_field {
        if form_has(page, name) {
            let shots = if poster_used { &urls[1..] } else { &urls[..] };
            if !shots.is_empty() {
                set_field(fields, name, shots.join("\n"));
            } else {
                fields.retain(|(n, _)| n != name);
            }
        }
    }
}

/// 从构造结果拆出（海报张数，截图张数）：独立字段有值按字段算；没有独立字段时
/// 第一张简介图算海报，其余算截图。门禁按站点底线分别核对。
pub fn image_split_counts(prep: &PreparedUpload) -> (usize, usize) {
    let descr = submitted_descr(prep, "");
    let descr_imgs = image_urls_from_descr(descr).len();
    // UBits 这类站的海报由 `[ptgen]` 豆瓣标签渲染，不在 `[img]` 里；
    // 有 ptgen 时把它算 1 张海报，简介里的图全部算截图。
    let has_ptgen = descr.to_ascii_lowercase().contains("[ptgen]");
    let poster = prep
        .poster_field
        .as_deref()
        .and_then(|f| field_lookup(&prep.fields, f))
        .filter(|v| !v.trim().is_empty())
        .map(|_| 1)
        .unwrap_or(usize::from(has_ptgen || descr_imgs > 0));
    let shots = prep
        .screenshot_field
        .as_deref()
        .and_then(|f| field_lookup(&prep.fields, f))
        .filter(|v| !v.trim().is_empty())
        .map(|v| v.lines().filter(|l| !l.trim().is_empty()).count())
        .unwrap_or(if has_ptgen {
            descr_imgs
        } else {
            descr_imgs.saturating_sub(poster)
        });
    (poster, shots)
}

// ---------------- 选档映射（发布名/副标题 → 分类与质量下拉） ----------------

/// 媒介词元（最长优先；重叠的短词自动跳过：WEB-DL 吃掉 WEB）
pub(super) const MEDIUM_KEYWORDS: &[&str] = &[
    "UHD Blu-ray",
    "UHD BluRay",
    "Blu-ray REMUX",
    "BluRay REMUX",
    "WEB-DL",
    "WEBRip",
    "Blu-ray",
    "BluRay",
    "BDRip",
    "BRRip",
    "DVDRip",
    "HDTV",
    "REMUX",
    "WEB",
    "UHD",
    "DVD",
];

pub(super) const CODEC_KEYWORDS: &[&str] = &[
    "H.265", "H.264", "H265", "H264", "x265", "x264", "HEVC", "AVC", "XviD", "DivX", "AV1", "VC-1",
    "VC1", "MPEG-2", "MPEG2", "MPEG4", "VP9",
];

pub(super) const AUDIO_KEYWORDS: &[&str] = &[
    "DTS-HD MA",
    "DTS-HD",
    "DTS-X",
    "TrueHD",
    "E-AC-3",
    "DD+",
    "DDP",
    "DPP",
    "EAC3",
    "EC3",
    "Atmos",
    "AC-3",
    "FLAC",
    "LPCM",
    "ALAC",
    "AAC",
    "AC3",
    "DTS",
    "APE",
    "WAV",
    "MP3",
    "Opus",
    "DD",
];

pub(super) const STANDARD_KEYWORDS: &[&str] = &[
    "3840x2160",
    "1920x1080",
    "1280x720",
    "2160p",
    "1080p",
    "1080i",
    "720p",
    "576p",
    "480p",
    "8K",
    "4K",
];

pub(super) const PROCESSING_KEYWORDS: &[&str] =
    &["REMUX", "REPACK", "PROPER", "INTERNAL", "UNCUT", "RESTORED"];

/// 地区下拉：标题/简介里的地区线索词 → 选项标签同义词。
/// 顺序即归类优先级，先命中先归；归不出再落 Other/其它。
pub(super) const REGION_GROUPS: &[(&[&str], &[&str])] = &[
    (
        &["国产", "大陆", "内地", "中国大陆"],
        &["大陆", "内地", "中国大陆", "国产", "中国", "chn", "cn"],
    ),
    (&["香港", "港剧", "港片"], &["香港", "hkg", "hk"]),
    (&["台湾", "台剧", "台片"], &["台湾", "twn", "tw"]),
    (&["日本", "日剧", "日影", "日漫"], &["日本", "jpn"]),
    (&["韩国", "韩剧", "韩影"], &["韩国", "kor"]),
    (
        &[
            "欧美",
            "欧洲",
            "美国",
            "英国",
            "美剧",
            "英剧",
            "法国",
            "德国",
            "意大利",
            "西班牙",
            "荷兰",
            "比利时",
            "奥地利",
            "瑞士",
            "丹麦",
            "瑞典",
            "挪威",
            "芬兰",
            "波兰",
            "加拿大",
            "澳大利亚",
        ],
        &["欧洲", "欧美", "west", "eu", "美国", "英国", "usa", "uk"],
    ),
    (&["印度"], &["印度", "ind"]),
    (&["俄国", "俄罗斯"], &["俄国", "俄罗斯", "rus"]),
    (&["泰国", "泰剧"], &["泰国", "tha"]),
];

/// 选项标签属于哪一组地区；不属于任何地区组返回 None。
pub(super) fn label_region_group(label: &str) -> Option<usize> {
    REGION_GROUPS
        .iter()
        .position(|(_, syns)| syns.iter().any(|s| label_relates(label, s)))
}

/// 选项集是不是地区下拉：至少一个选项对得上地区同义词，且没有媒介片源标签
/// （单选项地区下拉也认；片源下拉的 Blu-ray/WEB-DL 一类不误判）。
pub(super) fn options_are_regions(options: &[(String, String)]) -> bool {
    let real: Vec<&(String, String)> = options.iter().filter(|(v, _)| v != "0").collect();
    if real.is_empty() {
        return false;
    }
    let region_n = real
        .iter()
        .filter(|(_, l)| label_region_group(l).is_some())
        .count();
    let medium_n = real
        .iter()
        .filter(|(_, l)| MEDIUM_KEYWORDS.iter().any(|k| label_relates(l, k)))
        .count();
    region_n >= 1 && medium_n == 0
}

/// 从标题/简介线索判定属于哪一组地区；归不出返回 None。
pub(super) fn detect_region_group(hay: &str) -> Option<usize> {
    let h = hay.to_ascii_lowercase();
    REGION_GROUPS
        .iter()
        .position(|(clues, _)| clues.iter().any(|c| h.contains(&c.to_ascii_lowercase())))
}

/// 地区下拉配对：先按线索找同组选项；找不到同组就落 Other/其它；都没有留空。
pub(super) fn match_region_option(
    options: &[(String, String)],
    hay: &str,
) -> Option<(String, String)> {
    if let Some(gi) = detect_region_group(hay) {
        // 同一组里可能合并了多个国家（欧美 = 美国/英国…）。站点把国家和
        // 「欧美」分成不同选项时，先按简介里实际出现的国家词精确配，
        // 不能因为选项顺序先撞上「US/美国」。
        let h = hay.to_ascii_lowercase();
        for clue in REGION_GROUPS[gi].0 {
            if h.contains(&clue.to_ascii_lowercase()) {
                if let Some(hit) = options.iter().find(|(_, l)| label_relates(l, clue)) {
                    return Some(hit.clone());
                }
            }
        }
        let syns = REGION_GROUPS[gi].1;
        for syn in syns {
            if let Some(hit) = options.iter().find(|(_, l)| label_relates(l, syn)) {
                return Some(hit.clone());
            }
        }
    }
    options
        .iter()
        .find(|(_, l)| matches!(norm_token(l).as_str(), "other" | "其它" | "其他"))
        .cloned()
}

/// 年代档选项标签：四位年份（19xx/20xx）或「xx 年代」一类。
pub(super) fn label_is_year_option(label: &str) -> bool {
    let t = label.trim();
    if t.contains("年代") {
        return true;
    }
    t.len() == 4
        && t.chars().all(|c| c.is_ascii_digit())
        && (t.starts_with("19") || t.starts_with("20"))
}

/// 选项集是不是发行年代下拉：至少两个真实选项是年份/年代档。
pub(super) fn options_are_years(options: &[(String, String)]) -> bool {
    let real: Vec<&(String, String)> = options.iter().filter(|(v, _)| v != "0").collect();
    real.len() >= 2 && real.iter().filter(|(_, l)| label_is_year_option(l)).count() >= 2
}

/// 从一段文本里抽四位年份（19xx/20xx）；手动扫 ASCII 数字，不引正则。
pub(super) fn extract_year(text: &str) -> Option<u16> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i + 4 <= bytes.len() {
        if bytes[i].is_ascii_digit()
            && bytes[i + 1].is_ascii_digit()
            && bytes[i + 2].is_ascii_digit()
            && bytes[i + 3].is_ascii_digit()
        {
            // 年份前后不能贴着字母/数字：图片链接里的 p1957898530 这类长串
            // 不能截出 1957 当发行年（波洛合集现场）。
            let prev_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            let next_ok = i + 4 == bytes.len() || !bytes[i + 4].is_ascii_digit();
            let digits = &text[i..i + 4];
            if prev_ok && next_ok && (digits.starts_with("19") || digits.starts_with("20")) {
                return digits.parse().ok();
            }
        }
        i += 1;
    }
    None
}

/// 发行年份：按标题 → 副标题 → 简介 → MediaInfo 顺序抽，先命中为准。
pub(super) fn release_year(info: &ReleaseInfo) -> Option<u16> {
    [&info.name, &info.subtitle, &info.descr, &info.mediainfo]
        .into_iter()
        .find_map(|hay| extract_year(hay))
}

/// 发布名里的词元：最长优先贪心去重叠，带词边界（大小写不敏感）
pub(super) fn find_keywords(hay: &str, keywords: &[&str]) -> Vec<String> {
    let h = hay.to_ascii_lowercase();
    let mut hits: Vec<(usize, &str)> = Vec::new();
    for kw in keywords {
        let k = kw.to_ascii_lowercase();
        let mut from = 0;
        while let Some(p) = h[from..].find(&k) {
            let at = from + p;
            let end = at + k.len();
            let pre_ok = at == 0 || !h.as_bytes()[at - 1].is_ascii_alphanumeric();
            let post_ok = end >= h.len()
                || !h.as_bytes()[end].is_ascii_alphanumeric()
                // 音频码常紧跟声道：DDP5.1 / DTS5.1 / AAC2.0
                || h.as_bytes()[end].is_ascii_digit();
            if pre_ok && post_ok {
                hits.push((at, kw));
                from = end;
            } else {
                from = at + 1;
            }
        }
    }
    // 长词优先，位置次之；与已取区间重叠的短词跳过
    hits.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));
    let mut taken: Vec<(usize, usize)> = Vec::new();
    let mut out: Vec<String> = Vec::new();
    for (at, kw) in hits {
        let end = at + kw.len();
        if taken.iter().any(|(s, e)| at < *e && end > *s) {
            continue;
        }
        taken.push((at, end));
        // 同一关键词出现多次也只算一个词元
        if !out.iter().any(|k| k.eq_ignore_ascii_case(kw)) {
            out.push(kw.to_string());
        }
    }
    out
}

/// 规范化词元：小写 + 只留 ASCII 字母数字（`WEB-DL` → `webdl`；标签带中文尾缀也全等）
pub(super) fn norm_token(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// 词元 → 选项的配对结论
pub(super) enum Pairing {
    /// 唯一命中：选项 value
    Hit(String),
    /// 多个候选（含同名重复项）：不猜
    Ambiguous,
    /// 与选项无关
    Miss,
}

/// 在选项里找词元：规范化全等优先，其次标签里的分隔子串；命中多个不猜
pub(super) fn pair_option(options: &[(String, String)], token: &str) -> Pairing {
    let tn = norm_token(token);
    if !tn.is_empty() {
        let exact: Vec<&(String, String)> = options
            .iter()
            .filter(|(_, l)| norm_token(l) == tn)
            .collect();
        if exact.len() == 1 {
            return Pairing::Hit(exact[0].0.clone());
        }
        if exact.len() > 1 {
            // 同名重复项按文档顺序取首个（muxuege 实测：普通 AAC 值 6 在普通编码组，
            // 同名 AAC 值 14 在全景声同组；靠前的普通组才是无全景声音轨该选的档）。
            return Pairing::Hit(exact[0].0.clone());
        }
    }
    // 分隔子串（中文词元没有 ASCII 边界概念，子串即命中）
    let tl = token.to_ascii_lowercase();
    let ascii_kw = tl
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b' ' || b == b'-' || b == b'.' || b == b'+');
    let sub: Vec<&(String, String)> = options
        .iter()
        .filter(|(_, l)| {
            let ll = l.to_ascii_lowercase();
            let mut from = 0;
            while let Some(p) = ll[from..].find(&tl) {
                let at = from + p;
                let end = at + tl.len();
                if !ascii_kw {
                    return true;
                }
                let pre_ok = at == 0 || !ll.as_bytes()[at - 1].is_ascii_alphanumeric();
                let post_ok = end >= ll.len() || !ll.as_bytes()[end].is_ascii_alphanumeric();
                if pre_ok && post_ok {
                    return true;
                }
                from = at + 1;
            }
            false
        })
        .collect();
    if sub.len() == 1 {
        return Pairing::Hit(sub[0].0.clone());
    }
    // 同名重复项（两个 AAC 一类）不猜
    let dup_label = sub.iter().any(|o| {
        sub.iter()
            .any(|x| x.1 != o.1 && norm_token(x.1.as_str()) == norm_token(o.1.as_str()))
    });
    if dup_label {
        return Pairing::Ambiguous;
    }
    if sub.is_empty() {
        return Pairing::Miss;
    }
    // 嵌套标签：一个规范化标签包含另一个（如「UHD Blu-ray」含「Blu-ray」），
    // 取最具体的最长标签；互不包含的并列候选仍判歧义，不猜。
    let nested = sub.iter().find(|o| {
        let on = norm_token(o.1.as_str());
        sub.iter().all(|x| {
            let xn = norm_token(x.1.as_str());
            x.1 == o.1 || (on != xn && on.contains(&xn))
        })
    });
    match nested {
        Some(o) => Pairing::Hit(o.0.clone()),
        None => Pairing::Ambiguous,
    }
}

pub(super) fn match_option(options: &[(String, String)], token: &str) -> Option<String> {
    match pair_option(options, token) {
        Pairing::Hit(v) => Some(v),
        _ => None,
    }
}

/// 重编码片的媒介档：优先英文「Encode」，没有就认中文「压制 / 重编码」。
/// hdfans 的选项是「1080P/i压制」「720P压制」，还同时有两档；必须按标题分辨率
/// 选对应档，不能看到「压制」就随便挑一个。
pub(super) fn pick_encode_option(options: &[(String, String)], hay: &str) -> Option<String> {
    if let Some(v) = match_option(options, "Encode") {
        return Some(v);
    }
    let lower = hay.to_ascii_lowercase();
    let resolution = if ["2160", "4k", "uhd"].iter().any(|t| lower.contains(t)) {
        Some("2160")
    } else if ["1080"].iter().any(|t| lower.contains(t)) {
        Some("1080")
    } else if ["720"].iter().any(|t| lower.contains(t)) {
        Some("720")
    } else {
        None
    };
    let candidates: Vec<&(String, String)> = options
        .iter()
        .filter(|(_, label)| {
            let l = label.to_ascii_lowercase();
            l.contains("压制") || l.contains("重编码") || l.contains("重編碼")
        })
        .collect();
    if let Some(res) = resolution {
        if let Some((v, _)) = candidates
            .iter()
            .find(|(_, label)| label.to_ascii_lowercase().contains(res))
        {
            return Some(v.clone());
        }
    }
    if candidates.len() == 1 {
        return Some(candidates[0].0.clone());
    }
    None
}

/// Remux 的介质档要优先命中「Remux」本身，不能先按 Blu-ray/BD 泛匹配。
/// hdfans/kufei 有「BD Remux」，ptzone/hdvideo/city13 只有「Remux」，
/// ptsbao 没有 Remux 档（但 processing/source 已标 Remux）则回退 BluRay。
/// 4K 优先 UHD Remux；站点没有 UHD Remux 时选通用 Remux，避免误选 UHD 原盘。
pub(super) fn pick_remux_option(options: &[(String, String)], hay: &str) -> Option<String> {
    let lower = hay.to_ascii_lowercase();
    let uhd = lower.contains("uhd") || lower.contains("2160") || lower.contains("4k");
    let candidates: &[&str] = if uhd {
        &["UHD Remux", "Remux", "UHD Blu-ray", "UHD BluRay"]
    } else {
        &[
            "BD Remux",
            "Blu-ray Remux",
            "BluRay Remux",
            "Bluray Remux",
            "Remux",
            "BluRay",
            "Blu-ray",
            "BD",
        ]
    };
    for c in candidates {
        if let Some(v) = match_option(options, c) {
            return Some(v);
        }
    }
    None
}

/// 选项标签与词元是否有关系（规范化全等或任一方向的子串）：域判定用，宁可偏宽
pub(super) fn label_relates(label: &str, token: &str) -> bool {
    let ln = norm_token(label);
    let tn = norm_token(token);
    if !ln.is_empty() && ln == tn {
        return true;
    }
    let ll = label.to_ascii_lowercase();
    let tl = token.to_ascii_lowercase();
    if tl.is_empty() || ll.is_empty() {
        return false;
    }
    ll.contains(&tl) || tl.contains(&ll)
}

/// 选项集是否属于该词表的域：防「source_sel 是地区」「audiocodec_sel 是电子书格式」
/// 这类同名不同义的下拉被误配/误报
pub(super) fn options_in_domain(options: &[(String, String)], kws: &[&str]) -> bool {
    options.iter().any(|(_, l)| {
        kws.iter().any(|kw| {
            std::iter::once(*kw)
                .chain(token_aliases(kw).iter().copied())
                .any(|t| label_relates(l, t))
        })
    })
}

/// `source_sel` 的选项是不是「大类-子类」二级分类（ptsbao 实测：电影-WEB-DL /
/// 剧集-美剧 / 音乐-无损）。按‘-’前的中文大类判断，至少两个不同大类才算；
/// 这样 `Blu-ray` 的 `Blu-ray` 前缀、`UHD Blu-ray` 不会被误认成分类。
pub(super) fn looks_like_secondary_category(options: &[(String, String)]) -> bool {
    const CATEGORY_PREFIXES: &[&str] = &[
        "电影",
        "剧集",
        "电视剧",
        "音乐",
        "动漫",
        "动画",
        "综艺",
        "纪录片",
        "体育",
        "游戏",
        "软件",
        "其他",
        "其它",
        "书籍",
        "期刊",
        "教育",
        "学习",
        "资料",
        "写真",
        "禁片",
        "MV",
        "晚会",
        "讲座",
        "个人",
    ];
    let mut prefixes = std::collections::BTreeSet::new();
    for (_, label) in options {
        let Some((prefix, _)) = label.split_once('-') else {
            continue;
        };
        let prefix = prefix.trim();
        if CATEGORY_PREFIXES.contains(&prefix) {
            prefixes.insert(prefix.to_string());
        }
    }
    prefixes.len() >= 2
}

/// 词元直配不上时的别名回退（同一制式的不同写法；含实测站点的简写与中文标签）
pub(super) fn token_aliases(token: &str) -> &'static [&'static str] {
    const EAC3_ALIASES: &[&str] = &[
        "DD+",
        "E-AC-3",
        "EAC3",
        "EC3",
        "DDP",
        "DDP/E-AC3",
        "DDP/EAC3",
        "DDP Atmos/EAC3",
    ];
    let norm = norm_token(token);
    // norm_token 会吃掉加号；DD+ 仍是 E-AC3，不能和裸 DD 一起归到 AC3。
    if norm == "dd" && token.contains('+') {
        return EAC3_ALIASES;
    }
    match norm.as_str() {
        "x264" | "h264" | "avc" => &["x264", "H.264", "AVC", "H264"],
        "x265" | "h265" | "hevc" => &["x265", "H.265", "HEVC", "H265"],
        "2160p" | "4k" | "uhd" => &["2160p", "2160", "4K", "UHD"],
        // ptsbao 实测分辨率选项是 480/576/720/1080/2K/4K 裸数字
        "1080p" => &["1080p", "1920x1080", "1080"],
        "1080i" => &["1080i", "1920x1080", "1080"],
        "720p" => &["720p", "1280x720", "720"],
        "576p" => &["576p", "576"],
        "480p" => &["480p", "480"],
        // aling/ptcafe 实测媒介选项写「TV」，繁体站写「電視」
        "hdtv" => &["TV", "TVRip", "HDTVRip", "Television", "电视", "電視"],
        "eac3" | "ddp" | "dpp" | "dd+" | "ec3" => EAC3_ALIASES,
        // AC3 不能靠子串：会同时命中 DD/AC3 与 DDP/E-AC3
        // iloli 的表单把顺序写成 AC3/DD，不能只认 DD/AC3 一种写法。
        // 裸 DD 是 Dolby Digital（AC3），不能因为后缀加号省略就归到 E-AC3；
        // 这里不把 AC3 当别名，避免只有 DDP/E-AC3 的站把 DD 误配过去。
        "ac3" => &["DD/AC3", "DD/AC-3", "AC3/DD", "AC3"],
        "dd" => &["DD/AC3", "DD/AC-3", "AC3/DD", "DD"],
        "truehd" => &["TrueHD", "TrueHD Atmos", "TrueHD_Atmos"],
        "dtshdma" => &["DTS-HD MA", "DTS-HD", "DTS_HD|MA", "DTS"],
        "dtshd" => &["DTS-HD", "DTS_HD|HR", "DTS"],
        "webdl" => &["WEB-DL", "WEB"],
        "webrip" => &["WEBRip", "WEB"],
        "bluray" => &["BluRay", "Blu-ray"],
        "uhdbluray" => &["UHD Blu-ray", "UHD BluRay"],
        // 原盘 REMUX：站点有 Remux 选项时归 Remux，不归 Blu-ray
        "blurayremux" | "remux" => &["Remux", "REMUX"],
        _ => &[],
    }
}

/// UHD + Blu-ray 同时出现时合成「UHD Blu-ray」复合词元，优先命中最具体的
/// UHD 蓝光标签（而不是让 UHD/Blu-ray 各自子串命中多个标签判歧义留空）。
pub(super) fn compound_medium_token(tokens: &[String]) -> Option<String> {
    let has_uhd = tokens
        .iter()
        .any(|t| t.to_ascii_lowercase().contains("uhd"));
    let has_bd = tokens.iter().any(|t| {
        let l = t.to_ascii_lowercase();
        l.contains("bluray") || l.contains("blu-ray") || l.contains("bdrip") || l.contains("brrip")
    });
    (has_uhd && has_bd).then(|| "UHD Blu-ray".to_string())
}

/// `<select name=field>` 的全部 (value, label)；跳过 value 空/0 的占位项。
/// 同名多块（分类分支的第二套 type）合并读——选项 value 是全局分类 id，合并配对安全。
///
/// 部分站点把下拉换成 `ui-dropdown` 小部件：真实选项在 `<ul>` 的
/// `<a data-value="…">文案</a>` 里，提交值放在同名 hidden input。
/// 这类小部件没有 `<select>`，必须一并读，否则字段全是 0、分类/质量门禁
/// 还会误判成“已命中”（audiences 2026-12-04 现场）。
pub(super) fn select_options(page: &str, field: &str) -> Vec<(String, String)> {
    let page = upload_form_block(page).unwrap_or(page);
    let mut out = Vec::new();
    for block in select_blocks(page, field) {
        let mut rest = block;
        while let Some(p) = rest.to_ascii_lowercase().find("<option") {
            let after = &rest[p..];
            let end = after.find('>').map(|j| j + 1).unwrap_or(after.len());
            let tag = &after[..end];
            let v = attr(tag, "value").unwrap_or_default();
            let text_end = after[end..]
                .find('<')
                .map(|i| end + i)
                .unwrap_or(after.len());
            let label = strip_tags(&after[end..text_end]).trim().to_string();
            if !v.is_empty() && v != "0" {
                out.push((v, label));
            }
            rest = &after[end..];
        }
    }
    for block in custom_dropdown_blocks(page, field) {
        let mut rest = block;
        while let Some(p) = rest.to_ascii_lowercase().find("<a") {
            let after = &rest[p..];
            let end = after.find('>').map(|j| j + 1).unwrap_or(after.len());
            let tag = &after[..end];
            let v = attr(tag, "data-value").unwrap_or_default();
            let text_end = after[end..]
                .find("</a>")
                .map(|i| end + i)
                .unwrap_or(after.len());
            let label = strip_tags(&after[end..text_end]).trim().to_string();
            if !v.is_empty() && v != "0" && !out.iter().any(|(ev, el)| *ev == v && *el == label) {
                out.push((v, label));
            }
            rest = &after[end..];
        }
    }
    out
}

/// `ui-dropdown` 小部件里 `name=field` 的选项区（hidden input 之后到 `</ul>`）。
/// 只认带 `ui-dropdown-value` 的 hidden input，普通 hidden 不掺进来。
pub(super) fn custom_dropdown_blocks<'a>(page: &'a str, field: &str) -> Vec<&'a str> {
    let page = upload_form_block(page).unwrap_or(page);
    let lower = page.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(p) = lower[i..].find("<input") {
        let start = i + p;
        let end = lower[start..]
            .find('>')
            .map(|j| start + j + 1)
            .unwrap_or(page.len());
        let tag = &page[start..end];
        let tl = tag.to_ascii_lowercase();
        if tl.contains("ui-dropdown-value") && attr(tag, "name").as_deref() == Some(field) {
            let close = lower[end..]
                .find("</ul>")
                .map(|j| end + j)
                .unwrap_or_else(|| {
                    lower[end..]
                        .find("</div>")
                        .map(|j| end + j)
                        .unwrap_or(page.len())
                });
            out.push(&page[end..close]);
        }
        i = end;
    }
    out
}

/// `ui-dropdown` 小部件里全部 hidden input 的 name（提交值字段）。
pub(super) fn custom_dropdown_names(page: &str) -> Vec<String> {
    let page = upload_form_block(page).unwrap_or(page);
    let lower = page.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(p) = lower[i..].find("<input") {
        let start = i + p;
        let end = lower[start..]
            .find('>')
            .map(|j| start + j + 1)
            .unwrap_or(page.len());
        let tag = &page[start..end];
        if tag.to_ascii_lowercase().contains("ui-dropdown-value") {
            if let Some(name) = attr(tag, "name") {
                if !out.contains(&name) {
                    out.push(name);
                }
            }
        }
        i = end;
    }
    out
}

/// 分类联动隐藏行里的下拉名集合：`<tr class="mode_<分类id>" relation="mode_<分类id>">`
/// 这类行按所选分类由页面 JS 显隐（xingtan 实测 328 行，只有当前分类那行可见）。
/// 静态演练时其余分类行不可见，它们的空下拉不该记成缺口。
pub(super) fn hidden_mode_select_names(page: &str) -> std::collections::HashSet<String> {
    let page = upload_form_block(page).unwrap_or(page);
    let lower = page.to_ascii_lowercase();
    let mut out = std::collections::HashSet::new();
    let mut from = 0;
    while let Some(p) = lower[from..].find("<tr") {
        let start = from + p;
        let tag_end = lower[start..]
            .find('>')
            .map(|j| start + j + 1)
            .unwrap_or(page.len());
        let tag = &page[start..tag_end];
        let tag_l = tag.to_ascii_lowercase();
        let is_mode_row = tag_l.contains("class=\"mode_") || tag_l.contains("relation=\"mode_");
        let close = lower[start..]
            .find("</tr>")
            .map(|j| start + j)
            .unwrap_or(page.len());
        if is_mode_row {
            let mut s = tag_end;
            while let Some(q) = lower[s..close].find("<select") {
                let sel_start = s + q;
                let sel_end = lower[sel_start..]
                    .find('>')
                    .map(|j| sel_start + j + 1)
                    .unwrap_or(close);
                if let Some(name) = attr(&page[sel_start..sel_end], "name") {
                    out.insert(name);
                }
                s = sel_end;
            }
        }
        from = close;
    }
    out
}

/// 表单里全部 `<select name=…>` 的名字（演练核对缺口用；只看上传表单块）
pub(super) fn select_names(page: &str) -> Vec<String> {
    let page = upload_form_block(page).unwrap_or(page);
    let lower = page.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(p) = lower[i..].find("<select") {
        let start = i + p;
        let end = lower[start..]
            .find('>')
            .map(|j| start + j + 1)
            .unwrap_or(page.len());
        if let Some(name) = attr(&page[start..end], "name") {
            if !out.contains(&name) {
                out.push(name);
            }
        }
        i = end;
    }
    for name in custom_dropdown_names(page) {
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// 演练选项表：上传表单每个下拉的全量 (value, label)（供 formcheck.json 落盘）。
/// 只看上传表单块；导航搜索表单的 search_area 一类不掺进来。
pub fn drill_select_options(page: &str) -> Vec<(String, Vec<(String, String)>)> {
    select_names(page)
        .into_iter()
        .map(|name| {
            let opts = select_options(page, &name);
            (name, opts)
        })
        .filter(|(_, opts)| !opts.is_empty())
        .collect()
}

/// 前缀匹配 select 字段名：`medium_sel` 或 `medium_sel[4]`
/// 所有匹配前缀的下拉名：NexusPHP 参数化质量下拉按分类分组会出现多套
/// （`medium_sel[4]` 视频分支与 `medium_sel[9]` AV 分支要各自独立配对）
pub(super) fn select_field_names(fields: &[Field], prefix: &str) -> Vec<String> {
    fields
        .iter()
        .map(|(n, _)| n)
        .filter(|n| *n == prefix || (n.starts_with(prefix) && n[prefix.len()..].starts_with('[')))
        .cloned()
        .collect()
}

/// 按页面真实选项文案强制改下拉：用于站点规则明确要求的“Other/其他”。
/// 文案匹配不区分大小写；选项不存在就不写，返回 None（不硬造值）。
pub(super) fn force_select_label(
    fields: &mut Vec<Field>,
    page: &str,
    prefix: &str,
    labels: &[&str],
) -> Option<(String, String)> {
    for name in select_field_names(fields, prefix) {
        for (value, label) in select_options(page, &name) {
            if labels
                .iter()
                .any(|want| label.trim().eq_ignore_ascii_case(want))
            {
                set_field(fields, &name, value.clone());
                return Some((name, label));
            }
        }
    }
    None
}

/// 发布组：名尾 `-GROUP`（`x264-JING` → JING）；常见非组词缀剔除
pub(super) fn release_group(name: &str) -> Option<String> {
    const NOT_GROUP: &[&str] = &[
        "10bit", "8bit", "hdr", "hdr10", "dv", "remux", "repack", "proper", "complete", "internal",
        "uncut", "restored", "subs", "multi", "dual",
    ];
    let p = name.rfind('-')?;
    let tail = &name[p + 1..];
    // `-DIY@Audies` 的组名在 @ 后面；只取 @ 后的最后一段。
    let g = tail.rsplit('@').next().unwrap_or(tail);
    if !(2..=20).contains(&g.len()) || !g.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    if NOT_GROUP.iter().any(|x| x.eq_ignore_ascii_case(g)) {
        return None;
    }
    Some(g.to_string())
}

/// 大小写不敏感的标记命中：拉丁词要求词边界，CJK 子串即命中
pub(super) fn marker_contains(hay_lower: &str, marker: &str) -> bool {
    let m = marker.to_ascii_lowercase();
    let ascii_kw = m
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b' ' || b == b'-' || b == b'.');
    let mut from = 0;
    while let Some(p) = hay_lower[from..].find(&m) {
        let at = from + p;
        let end = at + m.len();
        if !ascii_kw {
            return true;
        }
        let pre_ok = at == 0 || !hay_lower.as_bytes()[at - 1].is_ascii_alphanumeric();
        let post_ok = end >= hay_lower.len() || !hay_lower.as_bytes()[end].is_ascii_alphanumeric();
        if pre_ok && post_ok {
            return true;
        }
        from = at + 1;
    }
    false
}

/// 集数/季标记：S01 / E01 / 全41集 / 第N季
pub(super) fn has_episode_marker(hay: &str) -> bool {
    let b = hay.as_bytes();
    for i in 0..b.len() {
        let c = b[i] | 0x20;
        if c == b's' || c == b'e' {
            if i > 0 && b[i - 1].is_ascii_alphanumeric() {
                continue;
            }
            if i + 2 < b.len() && b[i + 1].is_ascii_digit() && b[i + 2].is_ascii_digit() {
                // `S01` 本身就是季标记；`S01E01` 的 S 后面紧跟 E，
                // 不能因为 E 是字母就把整段判成没有集数标记。
                if i + 3 >= b.len() || !b[i + 3].is_ascii_alphanumeric() {
                    return true;
                }
                if (b[i + 3] | 0x20) == b'e'
                    && i + 5 < b.len()
                    && b[i + 4].is_ascii_digit()
                    && b[i + 5].is_ascii_digit()
                {
                    return true;
                }
            }
        }
    }
    for (i, c) in hay.char_indices() {
        if c == '全' || c == '第' {
            let rest = &hay[i + c.len_utf8()..];
            let digits: String = rest.chars().take_while(|x| x.is_ascii_digit()).collect();
            if !digits.is_empty()
                && (rest[digits.len()..].starts_with('集')
                    || rest[digits.len()..].starts_with('季'))
            {
                return true;
            }
        }
    }
    false
}

/// 分类推断：返回 (依次尝试的选项短语, 类别同义词兜底)。没把握返回 None——不猜。
pub(super) fn infer_type_candidates(
    name: &str,
    subtitle: &str,
) -> Option<(Vec<&'static str>, &'static [&'static str])> {
    const TV: &[&str] = &[
        "电视剧",
        "剧集",
        "连续剧",
        "電視劇",
        "TV Series",
        "TVSeries",
        "TV",
        "Drama",
    ];
    const MOVIE: &[&str] = &["电影", "影片", "Movie", "Film"];
    const ANIME: &[&str] = &["动画", "动漫", "Anime", "Animation"];
    const DOC: &[&str] = &["纪录", "Documentary"];
    const VARIETY: &[&str] = &["综艺", "Variety", "真人秀", "脱口秀"];
    const MUSIC: &[&str] = &["音乐", "MV", "Concert", "演唱会"];
    const SPORT: &[&str] = &["体育", "Sport", "赛事"];
    // (名里的标记, 选项短语, 类别同义词)：短语唯一命中优先，类别词唯一命中兜底
    const MARKERS: &[(&str, &[&str], &[&str])] = &[
        ("国产剧", &["国产剧", "华语剧"], TV),
        ("港台剧", &["港台剧", "港剧", "台剧"], TV),
        ("国产电影", &["国产电影", "华语电影", "大陆电影"], MOVIE),
        ("电视剧", &["电视剧", "剧集"], TV),
        ("美剧", &["美剧"], TV),
        ("日剧", &["日剧"], TV),
        ("韩剧", &["韩剧"], TV),
        ("英剧", &["英剧"], TV),
        ("泰剧", &["泰剧"], TV),
        ("tv series", &["电视剧", "剧集"], TV),
        ("tvshow", &["电视剧", "剧集"], TV),
        ("纪录片", &["纪录片", "纪录"], DOC),
        ("documentary", &["纪录片", "纪录"], DOC),
        ("国家地理", &["纪录片", "纪录"], DOC),
        ("剧场版", &["剧场版"], ANIME),
        ("动漫", &["动漫", "动画"], ANIME),
        // 「动画」只是题材词，不等于动漫分类：欧美动画电影仍归电影。
        // 日本动画由简介产地或 Anime/OVA/剧场版 标记识别。
        ("anime", &["动漫", "动画"], ANIME),
        ("ova", &["动漫", "动画"], ANIME),
        ("综艺", &["综艺"], VARIETY),
        ("脱口秀", &["综艺"], VARIETY),
        ("真人秀", &["综艺"], VARIETY),
        ("variety", &["综艺"], VARIETY),
        ("演唱会", &["演唱会", "音乐", "MV"], MUSIC),
        ("concert", &["演唱会", "音乐", "MV"], MUSIC),
        ("体育", &["体育"], SPORT),
        ("nba", &["体育"], SPORT),
        ("ufc", &["体育"], SPORT),
        ("movie", &["电影"], MOVIE),
        ("film", &["电影"], MOVIE),
        ("剧情片", &["电影"], MOVIE),
        ("电影", &["电影"], MOVIE),
    ];
    let h = format!("{name} {subtitle}").to_ascii_lowercase();
    for (marker, phrases, syns) in MARKERS {
        if marker_contains(&h, marker) {
            return Some((phrases.to_vec(), syns));
        }
    }
    if has_episode_marker(&h) {
        return Some((vec!["电视剧", "剧集"], TV));
    }
    // 电影惯用命名：`Title.1998.1080p.BluRay...`——有年份、无集数/季标记。
    // 属强信号但仍只是推断：官方预审与站点规范门禁是最终闸门。
    if has_release_year(&h) {
        return Some((vec!["电影", "Movie"], MOVIE));
    }
    None
}

/// 源站简介里「类型: 喜剧 / 动画 / 短片」这种明确题材行，优先于片名年份推断。
/// 只认动画，避免把简介正文里偶尔出现的「动画」误当分类。
/// 动画题材不自动等于「动漫」：欧美动画电影在 tjupt 这类站点仍归电影，
/// 只有片名自带动漫标记或产地是日本时才按动漫处理。
pub(super) fn infer_type_from_descr(
    descr: &str,
    name: &str,
    subtitle: &str,
) -> Option<(Vec<&'static str>, &'static [&'static str])> {
    const ANIME: &[&str] = &["动画", "动漫", "Anime", "Animation"];
    let plain = strip_html_tags(descr).to_lowercase();
    let start = plain.find("类型")?;
    let tail = &plain[start..];
    let end = ["制片国家", "语言", "上映日期", "片长", "又名", "imdb"]
        .iter()
        .filter_map(|marker| tail.find(marker))
        .min()
        .unwrap_or(tail.len().min(120));
    let genre_line = &tail[..end];
    if !ANIME
        .iter()
        .any(|word| genre_line.contains(&word.to_lowercase()))
    {
        return None;
    }
    let named = format!("{name} {subtitle}").to_lowercase();
    let anime_marked = ["anime", "动漫", "ova", "剧场版"]
        .iter()
        .any(|word| named.contains(word));
    let japanese = tail.lines().any(|line| {
        let compact = line.replace([' ', '\u{3000}', '\t', ':', '：', '/'], "");
        (compact.contains("制片国家") || compact.contains("产地")) && compact.contains("日本")
    });
    if anime_marked || japanese {
        Some((vec!["动画", "动漫", "Anime", "Animation"], ANIME))
    } else {
        None
    }
}

/// 发布名里是否带 19xx/20xx 年份（要求两侧非数字）
pub(super) fn has_release_year(h: &str) -> bool {
    let b = h.as_bytes();
    for i in 0..b.len().saturating_sub(3) {
        if !b[i].is_ascii_digit()
            || !b[i + 1].is_ascii_digit()
            || !b[i + 2].is_ascii_digit()
            || !b[i + 3].is_ascii_digit()
        {
            continue;
        }
        if i > 0 && b[i - 1].is_ascii_digit() {
            continue;
        }
        if i + 4 < b.len() && b[i + 4].is_ascii_digit() {
            continue;
        }
        let y = (b[i] - b'0') as u32 * 1000
            + (b[i + 1] - b'0') as u32 * 100
            + (b[i + 2] - b'0') as u32 * 10
            + (b[i + 3] - b'0') as u32;
        if (1900..=2099).contains(&y) {
            return true;
        }
    }
    false
}

/// 样本类型在该站分类里没有对应项（垂直站，如曲艺/有声书/音乐站）：
/// 留空不算表单缺口。推断不出样本类型不算垂直站——那是名字信息不足，仍是硬缺口。
pub(super) fn type_niche_miss(options: &[(String, String)], info: &ReleaseInfo) -> bool {
    let Some((_, syns)) = infer_type_candidates(&info.name, &info.subtitle) else {
        return false;
    };
    !options
        .iter()
        .any(|(_, l)| syns.iter().any(|s| label_relates(l, s)))
}

/// 上传表单是 JS 自定义界面：只有种子文件与隐藏字段，没有可静态回填的文本框
/// （hdcity 实测：name 都是 hidden，简介/MediaInfo 由网页 JS 延后生成）
pub(super) fn js_driven_form(form: &str) -> bool {
    let lower = form.to_ascii_lowercase();
    if !(lower.contains("type=\"file\"") || lower.contains("type='file'")) {
        return false;
    }
    if lower.contains("<textarea") {
        return false;
    }
    const SKIP: &[&str] = &[
        "type=\"hidden\"",
        "type='hidden'",
        "type=\"file\"",
        "type='file'",
        "type=\"submit\"",
        "type='submit'",
        "type=\"button\"",
        "type='button'",
        "type=\"image\"",
        "type='image'",
        "type=\"reset\"",
        "type='reset'",
        "type=\"checkbox\"",
        "type='checkbox'",
        "type=\"radio\"",
        "type='radio'",
    ];
    let mut i = 0;
    while let Some(p) = lower[i..].find("<input") {
        let start = i + p;
        let end = lower[start..]
            .find('>')
            .map(|j| start + j + 1)
            .unwrap_or(form.len());
        let tag = &lower[start..end];
        if !SKIP.iter().any(|s| tag.contains(s)) {
            return false;
        }
        i = end;
    }
    true
}

/// MediaInfo 文本里的视频宽/高（`Width : 1 290 pixels`；只认第一个 Width/Height）
pub(super) fn mediainfo_dimension(mediainfo: &str, key: &str) -> Option<u32> {
    mediainfo.lines().find_map(|line| {
        let (k, v) = line.split_once(':')?;
        if !k.trim().eq_ignore_ascii_case(key) {
            return None;
        }
        let digits: String = v.chars().filter(|c| c.is_ascii_digit()).collect();
        digits.parse().ok()
    })
}

/// 由 MediaInfo 宽高反推站点标准分辨率档；BDRip 常裁掉黑边（1290x696），
/// 用长边分档比按高度更稳（1920x800 仍是 1080p）。
pub(super) fn resolution_from_mediainfo(mediainfo: &str) -> Option<&'static str> {
    let w = mediainfo_dimension(mediainfo, "Width")?;
    let h = mediainfo_dimension(mediainfo, "Height")?;
    let long = w.max(h);
    Some(match long {
        3200.. => "2160p",
        2200..=3199 => "1440p",
        1600..=2199 => "1080p",
        1100..=1599 => "720p",
        900..=1099 => "576p",
        600..=899 => "480p",
        _ => return None,
    })
}

pub(super) fn pick_resolution_option(options: &[(String, String)], hay: &str) -> Option<String> {
    let low = hay.to_ascii_lowercase();
    let res = [
        "2160p", "1080p", "1080i", "720p", "576p", "480p", "4320p", "8k", "4k",
    ]
    .iter()
    .find(|r| low.contains(**r))?;
    let fps = [
        "120fps", "60fps", "50fps", "48fps", "30fps", "25fps", "24fps",
    ]
    .iter()
    .find(|f| low.contains(**f));
    let candidates: Vec<&(String, String)> = options
        .iter()
        .filter(|(_, label)| label.to_ascii_lowercase().contains(res))
        .collect();
    if let Some(fps) = fps {
        if let Some((value, _)) = candidates
            .iter()
            .find(|(_, label)| label.to_ascii_lowercase().contains(fps))
        {
            return Some(value.clone());
        }
    }
    // 没写帧率时优先不带帧率的普通档，避免默认落到 60Fps/120Fps。
    if let Some((value, _)) = candidates.iter().find(|(_, label)| {
        let ll = label.to_ascii_lowercase();
        ![
            "120fps", "60fps", "50fps", "48fps", "30fps", "25fps", "24fps",
        ]
        .iter()
        .any(|f| ll.contains(f))
    }) {
        return Some(value.clone());
    }
    candidates.first().map(|(value, _)| value.clone())
}

/// 选档回填：发布名/副标题词元 → 分类与质量下拉。只动当前值为 0/空的下拉，
/// 词元与选项唯一配对才填；有词元配不上、或推断不唯一，留提示不猜。
/// 同前缀多组下拉（`medium_sel[4]`/`medium_sel[9]`）各自独立配对全填。
/// 返回提示清单（审阅/演练里展示）。
pub(super) fn fill_selects(fields: &mut Vec<Field>, page: &str, info: &ReleaseInfo) -> Vec<String> {
    let mut notes = Vec::new();
    let hay = format!("{} {}", info.name, info.subtitle);
    let audio_hay = format!("{} {}", hay, info.mediainfo);
    let region_hay = match region_from_metadata(&info.descr) {
        // 简介里的“产地/国家”是硬事实，优先于片名别名和 MPAA 分级里的地名。
        // 例：美国片《绝世天劫》别名写“绝世天劫(港)”、分级写“IIA(香港)”，
        // 不能因此把地区档填成中国香港。
        Some(region) => region.to_string(),
        None => format!("{} {} {}", info.name, info.subtitle, info.descr),
    };
    // source_sel 在不同站分别是来源媒介或地区，域无关的下拉自动跳过不误报
    let cats: &[(&str, &[&str])] = &[
        ("source_sel", MEDIUM_KEYWORDS),
        ("medium_sel", MEDIUM_KEYWORDS),
        ("codec_sel", CODEC_KEYWORDS),
        ("audiocodec_sel", AUDIO_KEYWORDS),
        ("standard_sel", STANDARD_KEYWORDS),
        ("processing_sel", PROCESSING_KEYWORDS),
    ];
    let codec_tokens = find_keywords(&hay, CODEC_KEYWORDS);
    // 只有 x264/x265 明确是重编码；AVC/HEVC 也可能是原盘（Bitter Moon 实测：
    // Blu-ray AVC DTS-HD MA 标 Encode 被预审判「媒介与标题不匹配」）。
    let reencoded = codec_tokens
        .iter()
        .any(|t| matches!(t.to_ascii_lowercase().as_str(), "x264" | "x265"));
    for (prefix, kws) in cats {
        let names = select_field_names(fields, prefix);
        if names.is_empty() {
            continue;
        }
        let title_tokens = find_keywords(&hay, kws);
        // 音频：标题里已有码（DTS/DD+/AAC…）就以标题为准；不要再把 MediaInfo
        // 的多音轨混进来，否则会因多个候选而留空（国际市场/玻璃樽实测）。
        let mut tokens = if *prefix == "audiocodec_sel" && title_tokens.is_empty() {
            find_keywords(&audio_hay, kws)
        } else {
            title_tokens
        };
        // MediaInfo 的 Commercial name 会写“Dolby TrueHD with Dolby Atmos”，
        // 标题却常常只写 TrueHD；只按标题先命中 TrueHD 会被 LongPT 自动审核退回。
        // 标题已选 TrueHD 且音频信息里明确有 Atmos 时，优先升到 TrueHD Atmos 档。
        let truehd_atmos = *prefix == "audiocodec_sel"
            && tokens.iter().any(|t| norm_token(t) == "truehd")
            && !find_keywords(&audio_hay, &["Atmos"]).is_empty();
        // 分辨率：标题/副标题常只有 BDRip、没有 1080p/720p。此时从 MediaInfo
        // 的 Width/Height 反推标准档（BDRip 1290x696 → 720p），不凭标题猜。
        if *prefix == "standard_sel" && tokens.is_empty() {
            if let Some(r) = resolution_from_mediainfo(&info.mediainfo) {
                tokens.push(r.to_string());
            }
        }
        if matches!(*prefix, "source_sel" | "medium_sel") {
            if let Some(c) = compound_medium_token(&tokens) {
                tokens.insert(0, c);
                // 短语命中后重叠规则会吃掉独立部件词；补回 BluRay/UHD 部件，
                // 便于站点没有「UHD Blu-ray」标签时回退到普通蓝光标签。
                for part in ["BluRay", "UHD"] {
                    if !tokens.iter().any(|t| t.eq_ignore_ascii_case(part)) {
                        tokens.push(part.to_string());
                    }
                }
            }
        }
        let mut relevant_seen = false;
        let mut filled_seen = false;
        let mut ambiguous_tok: Option<String> = None;
        let mut audio_other_note: Option<String> = None;
        for fname in &names {
            let cur = field_lookup(fields, fname).unwrap_or("").to_string();
            if !cur.is_empty() && cur != "0" {
                filled_seen = true;
                continue;
            }
            let options = select_options(page, fname);
            if options.is_empty() {
                continue;
            }
            // ptsbao 实测：source_sel 不是片源，是「剧集-美剧 / 电影-WEB-DL」二级分类。
            // 它的选项里也含 WEB-DL/Blu-ray 字样，按片源匹配会错填到「电影-WEB-DL」；
            // 这里先认出来跳过，等 type 选完再由 fill_secondary_category 按父子关系填。
            if *prefix == "source_sel" && looks_like_secondary_category(&options) {
                continue;
            }
            // 地区下拉（iloli/ubits/lajidui 实测）：按标题/简介地区词配对，归不出落 Other。
            if *prefix == "source_sel" && options_are_regions(&options) {
                if let Some((v, _)) = match_region_option(&options, &region_hay) {
                    set_field(fields, fname, v);
                    filled_seen = true;
                }
                continue;
            }
            // 年代档下拉（muxuege 实测 processing_sel 是发行年代 2010=14…2015=19）：
            // 从标题/简介抽年份配对；抽不到年份就留空，不按 REMUX/REPACK 这类处理标记硬填。
            if *prefix == "processing_sel" && options_are_years(&options) {
                if let Some(year) = release_year(info) {
                    if let Some(v) = match_option(&options, &year.to_string()) {
                        set_field(fields, fname, v);
                        filled_seen = true;
                    }
                }
                continue;
            }
            if !options_in_domain(&options, kws) {
                continue;
            }
            relevant_seen = true;
            let mut picked = if *prefix == "standard_sel" {
                pick_resolution_option(&options, &hay)
            } else if truehd_atmos {
                match_option(&options, "TrueHD Atmos")
                    .or_else(|| match_option(&options, "TrueHD_Atmos"))
            } else {
                None
            };
            // 原盘/光盘源 + 有损重编码 → 站点规范通常归「Encode」而非「Blu-ray 原盘」
            // （luckpt 官方预审实测：x265 10bit 标 Blu-ray 会报「媒介与标题不匹配」）。
            // 只在站点确实提供 Encode 选项时生效；REMUX/HDTV 不受影响。
            let disc_source = tokens.iter().any(|t| {
                let l = t.to_ascii_lowercase();
                l.contains("blu")
                    || l.contains("bluray")
                    || l.contains("bdrip")
                    || l.contains("brrip")
                    || l.contains("dvdrip")
                    || l == "dvd"
            });
            let is_remux = tokens
                .iter()
                .any(|t| t.to_ascii_lowercase().contains("remux"));
            // Remux 介质档优先精确命中「Remux」/「BD Remux」，再回退 BluRay；
            // 不能让 Blu-ray 泛匹配把「BD 原盘 / BD DIY / BD Remux」算成歧义而留空。
            if picked.is_none() && is_remux && *prefix == "medium_sel" {
                picked = pick_remux_option(&options, &hay);
            }
            if reencoded && disc_source && !is_remux {
                picked = pick_encode_option(&options, &hay);
            }
            // HDTV.x264/x265 属重编码发布：站点若没有 HDTV/TV 类媒介但有 Encode，
            // 归 Encode 是正确的（ptfans 实测：选项 Other/Encode/Blu-ray/Web-DL/…）。
            // 只在带 x264/x265 且有 Encode 选项时生效；音乐站（无 Encode）不受影响。
            let hdtv_source = tokens
                .iter()
                .any(|t| t.to_ascii_lowercase().contains("hdtv"));
            let has_hdtv_option = options.iter().any(|(_, l)| {
                let ll = l.to_ascii_lowercase();
                ll.contains("hdtv")
                    || ll.contains("tvrip")
                    || ll == "tv"
                    || l.contains("电视")
                    || l.contains("電視")
            });
            if picked.is_none() && reencoded && hdtv_source && !is_remux && !has_hdtv_option {
                picked = pick_encode_option(&options, &hay);
            }
            // WEB-DL/WEBRip 重编码：站点没有 WEB-DL 选项但有 Encode 时归 Encode
            // （oshen 实测：媒介只有 Track/CD/DVDR/HDTV/MiniBD/Encode/Remux/HD DVD/Blu-ray，
            //  WEB-DL 4K 留空会被发布检查拦成「medium_sel 未选」）。
            if picked.is_none() && *prefix == "medium_sel" && !is_remux {
                let web_source = tokens
                    .iter()
                    .any(|t| t.to_ascii_lowercase().starts_with("web"));
                let has_web_option = options
                    .iter()
                    .any(|(_, l)| l.to_ascii_lowercase().contains("web"));
                if web_source && !has_web_option {
                    picked = pick_encode_option(&options, &hay);
                }
            }
            'tok: for t in &tokens {
                if picked.is_some() {
                    break 'tok;
                }
                for c in std::iter::once(t.as_str()).chain(token_aliases(t).iter().copied()) {
                    match pair_option(&options, c) {
                        Pairing::Hit(v) => {
                            picked = Some(v);
                            break 'tok;
                        }
                        Pairing::Ambiguous => {
                            ambiguous_tok.get_or_insert_with(|| t.clone());
                        }
                        Pairing::Miss => {}
                    }
                }
            }
            // DDP/E-AC-3 在部分站点的音频下拉里没有独立档（ptcafe、ptlgs 实测只有
            // AAC/AC3/Other）。这时不能冒充 AC3，也不能留空卡住发布门禁；有 Other
            // 就按 Other 提交，让审核从 MediaInfo 看真实音轨。
            let has_ddp = tokens.iter().any(|t| {
                matches!(
                    norm_token(t).as_str(),
                    "eac3" | "ddp" | "dpp" | "dd+" | "ec3"
                )
            });
            if picked.is_none() && *prefix == "audiocodec_sel" && has_ddp {
                if let Some(v) = match_option(&options, "Other")
                    .or_else(|| match_option(&options, "其他"))
                    .or_else(|| match_option(&options, "其它"))
                {
                    picked = Some(v);
                    audio_other_note.get_or_insert_with(|| {
                        format!("{fname}：站点没有 DDP/E-AC-3 档，按「Other」提交（不冒充 AC3）")
                    });
                }
            }
            if let Some(v) = picked {
                set_field(fields, fname, v);
                filled_seen = true;
            }
        }
        if let Some(note) = audio_other_note {
            notes.push(note);
        }
        // 只有一组都没配对时才点名；歧义与「标签没配对」分开说
        if tokens.is_empty() || filled_seen || !relevant_seen {
            continue;
        }
        if let Some(t) = ambiguous_tok {
            notes.push(format!(
                "{prefix}：「{t}」在该站有多个同名候选选项，留空不猜"
            ));
        } else {
            notes.push(format!(
                "{prefix}：名里有「{}」但选项没配对（该站标签可能用了别的写法）",
                tokens.join("/")
            ));
        }
    }
    // 制作组（名尾 -GROUP）→ team_sel；配不上不响（词尾误判代价低）
    if let Some(group) = release_group(&info.name) {
        for fname in select_field_names(fields, "team_sel") {
            let cur = field_lookup(fields, &fname).unwrap_or("").to_string();
            if cur.is_empty() || cur == "0" {
                let options = select_options(page, &fname);
                if let Some(v) = match_option(&options, &group) {
                    set_field(fields, &fname, v);
                }
            }
        }
    }
    // 分类（同名多块的分类分支合并配；value 是全局分类 id，填进 type 即可）
    let type_cur = field_lookup(fields, "type").unwrap_or("").to_string();
    if type_cur.is_empty() || type_cur == "0" {
        let options = select_options(page, "type");
        if !options.is_empty() {
            let mut picked = None;
            let inferred = infer_type_from_descr(&info.descr, &info.name, &info.subtitle)
                .or_else(|| infer_type_candidates(&info.name, &info.subtitle));
            if let Some((phrases, syns)) = inferred {
                for ph in &phrases {
                    if let Some(v) = match_option(&options, ph) {
                        picked = Some(v);
                        break;
                    }
                }
                // 同义词按序逐个试，第一个「唯一命中」就用（短词如 TV 会同时
                // 命中「TV Series/电视剧」与「TV Shows/综艺」，不能混在一起数）
                if picked.is_none() {
                    'syn: for s in syns {
                        let hits: Vec<&(String, String)> =
                            options.iter().filter(|(_, l)| l.contains(*s)).collect();
                        if hits.len() == 1 {
                            picked = Some(hits[0].0.clone());
                            break 'syn;
                        }
                    }
                }
            }
            match picked {
                Some(v) => {
                    set_field(fields, "type", v);
                }
                None => {
                    if type_niche_miss(&options, info) {
                        notes.push(
                            "分类：样本类型在该站分类里没有对应项（垂直站/分类体系不同），留空需人工判断"
                                .into(),
                        );
                    } else {
                        notes.push(
                            "分类：从名/副标题推断不出来或配不上选项，留空等人工选（官方预审会点名）"
                                .into(),
                        );
                    }
                }
            }
        }
    }
    // 少数站（ptsbao 实测）把 `source_sel` 当二级分类：`剧集-美剧` / `电影-1080`。
    // 它跟 type 的选项文案是父子关系，不能按片源词匹配；type 选好后按标题/副标题归子类。
    if let Some(note) = fill_secondary_category(fields, page, info) {
        notes.push(note);
    }
    notes
}

/// `source_sel` 是二级分类时的子类映射（fulfilled type 后调用）。
/// 只处理选项文案形如 `{type_label}-{子类}` 的下拉；普通地区/片源下拉原样跳过。
pub(super) fn fill_secondary_category(
    fields: &mut Vec<Field>,
    page: &str,
    info: &ReleaseInfo,
) -> Option<String> {
    let type_value = field_lookup(fields, "type").unwrap_or("").to_string();
    if type_value.is_empty() || type_value == "0" {
        return None;
    }
    let type_label = select_option_meta(page, "type", &type_value)?.0;
    let mut saw_category_style = false;
    for fname in select_field_names(fields, "source_sel") {
        let current = field_lookup(fields, &fname).unwrap_or("").to_string();
        let options = select_options(page, &fname);
        let prefix = format!("{type_label}-");
        if !options.iter().any(|(_, l)| l.starts_with(&prefix)) {
            continue;
        }
        saw_category_style = true;
        if !current.is_empty() && current != "0" {
            continue;
        }
        let Some(sub) = secondary_category_label(&type_label, info) else {
            continue;
        };
        let wanted = format!("{prefix}{sub}");
        if let Some((value, _)) = options.iter().find(|(_, label)| label == &wanted) {
            set_field(fields, &fname, value.clone());
            return None;
        }
    }
    saw_category_style
        .then(|| "分类：source_sel 是二级分类，无法从标题/副标题判断子类，留空等人工选".into())
}

/// 二级分类子类：只认明确信号，不凭「名里有中文」乱猜国别。
pub(super) fn secondary_category_label(
    type_label: &str,
    info: &ReleaseInfo,
) -> Option<&'static str> {
    let hay = format!("{} {}", info.name, info.subtitle).to_ascii_lowercase();
    if type_label.contains("剧集") || type_label.contains("电视剧") || type_label.contains("TV")
    {
        const BRANCHES: &[(&str, &str)] = &[
            ("美剧", "美剧"),
            ("英剧", "英剧"),
            ("日剧", "日剧"),
            ("韩剧", "韩剧"),
            ("港剧", "港台"),
            ("台剧", "港台"),
            ("国产剧", "大陆"),
            ("大陆剧", "大陆"),
            ("内地剧", "大陆"),
            ("tvb", "港台"),
            ("bbc", "英剧"),
            ("nhk", "日剧"),
            ("kbs", "韩剧"),
            ("cctv", "大陆"),
        ];
        for (marker, branch) in BRANCHES {
            if marker_contains(&hay, marker) {
                return Some(branch);
            }
        }
        // `全73集` 是国产剧的强信号；没有这个信号就不猜国别（英文剧的中文副标题不算）。
        if info.is_completed_series() && has_cjk(&info.subtitle) {
            return Some("大陆");
        }
        return None;
    }
    if type_label.contains("电影") || type_label == "Movie" {
        if hay.contains("remux") {
            return Some("Remux");
        }
        if hay.contains("2160") || hay.contains("4k") || hay.contains("uhd") {
            return Some("4K");
        }
        if hay.contains("1080") {
            return Some("1080");
        }
        if hay.contains("720") {
            return Some("720");
        }
        if hay.contains("hdtv") {
            return Some("HDTV");
        }
        if hay.contains("web-dl") || hay.contains("webrip") {
            return Some("WEB-DL");
        }
        if hay.contains("blu") || hay.contains("bdrip") || hay.contains("dvd") {
            return Some("原盘");
        }
    }
    None
}

pub(super) fn has_cjk(s: &str) -> bool {
    s.chars().any(|c| {
        let u = c as u32;
        (0x3400..=0x4DBF).contains(&u) || (0x4E00..=0x9FFF).contains(&u)
    })
}

/// 选档摘要：`分类=剧集 媒介=HDTV 编码=x264 …`（只列已选中的下拉）
pub(super) fn select_summary(prep: &PreparedUpload) -> String {
    const KINDS: [(&str, &str); 8] = [
        ("type", "分类"),
        ("source_sel", "来源"),
        ("medium_sel", "媒介"),
        ("codec_sel", "编码"),
        ("standard_sel", "分辨率"),
        ("audiocodec_sel", "音频"),
        ("processing_sel", "处理"),
        ("team_sel", "制作组"),
    ];
    let mut parts = Vec::new();
    for (prefix, label) in KINDS {
        // 多组下拉（medium_sel[4]/[9]）取第一组已选中的展示
        let picked = select_field_names(&prep.fields, prefix)
            .into_iter()
            .find_map(|fname| {
                let v = field_lookup(&prep.fields, &fname).unwrap_or("").to_string();
                if v.is_empty() || v == "0" {
                    None
                } else {
                    Some((fname, v))
                }
            });
        let Some((fname, v)) = picked else {
            continue;
        };
        let name = select_option_meta(&prep.form_html, &fname, &v)
            .map(|(l, _)| l)
            .unwrap_or(v);
        parts.push(format!("{label}={name}"));
    }
    parts.join(" ")
}

/// 明显不是上传处理页的端点 basename：导航搜索/奖励/登录/索引/列表/详情一类。
/// 命中即中止提交——绝不能把种子 POST 到错误接口（捐款 `bonusrain.php`、
/// 搜索 `search.php` 就是这类误配）。
pub(super) const NON_UPLOAD_ENDPOINTS: &[&str] = &[
    "search.php",
    "bonusrain.php",
    "login.php",
    "index.php",
    "torrents.php",
    "browse.php",
    "details.php",
    "signup.php",
    "register.php",
    "user.php",
    "usercp.php",
    "rules.php",
    "faq.php",
];

/// action 是否落在明显非上传端点上。站外地址由 `form_action` 提前拒绝；这里只判断
/// 本站端点。返回命中的 basename 写进错误提示。
pub(super) fn non_upload_endpoint(action: &str, base: &Url) -> Option<&'static str> {
    let url = Url::parse(action).ok()?;
    if url.host_str() != base.host_str() {
        return None;
    }
    let name = url.path().rsplit('/').next().unwrap_or("");
    NON_UPLOAD_ENDPOINTS
        .iter()
        .find(|e| name.eq_ignore_ascii_case(e))
        .copied()
}

/// 上传表单的绝对提交地址。相对路径以当前上传页为基准；空 action、`?`、`#`
/// 都保留当前页，站外地址明确拒绝。只在上传表单块内取 action，避免误配导航表单。
pub(super) fn form_action(page: &str, base: &Url) -> Result<Option<String>> {
    let Some(scope) = upload_form_block(page) else {
        return Ok(None);
    };
    let lower = scope.to_ascii_lowercase();
    let p = lower
        .find("<form")
        .context("上传表单块缺少 form 开始标签")?;
    let end = lower[p..]
        .find('>')
        .map(|j| p + j + 1)
        .unwrap_or(scope.len());
    let tag = &scope[p..end];
    let action = attr(tag, "action").unwrap_or_default();
    let action = action.trim();
    if action.is_empty() || action == "?" || action == "#" {
        return Ok(Some(base.to_string()));
    }
    let resolved = base
        .join(action)
        .with_context(|| format!("上传表单 action 无法解析：{action}（当前页 {base}）"))?;
    if resolved.origin() != base.origin() {
        bail!("上传表单 action 指向站外地址：{resolved}（当前页 {base}），已拒绝提交");
    }
    Ok(Some(resolved.to_string()))
}

/// 把切片下标回退到最近的 UTF-8 字符边界（`end+80` 一类定长窗口可能切在汉字中间）
pub(super) fn floor_char_boundary(s: &str, i: usize) -> usize {
    let mut i = i.min(s.len());
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

/// 复选框文案：优先取同一个 `<label>...</label>` 里的内容；没有 label 时取到
/// 下一个 `<input>` 之前。label 内的文字可能在控件前，也可能在控件后；窗口
/// 截断在未闭合标签中间时丢掉半截标签，避免把 `<img src="...` 当成文案。
fn checkbox_label(page: &str, end: usize) -> String {
    let before = page[..end].to_ascii_lowercase();
    if let Some(open) = before.rfind("<label") {
        if let Some(gt) = page[open..].find('>') {
            let body_start = open + gt + 1;
            // 当前控件必须在这个 label 内：label 起点和控件之间不能再出现闭合标签。
            if !page[body_start..end]
                .to_ascii_lowercase()
                .contains("</label>")
            {
                let after = page[end..].to_ascii_lowercase();
                if let Some(close) = after.find("</label>") {
                    return strip_tags(&page[body_start..end + close])
                        .trim()
                        .to_string();
                }
            }
        }
    }
    let rest = &page[end..];
    let lower = rest.to_ascii_lowercase();
    let close = lower.find("</label>");
    let next_input = lower.find("<input");
    let (cut, closed) = match (close, next_input) {
        (Some(c), Some(n)) if c < n => (c, true),
        (_, Some(n)) => (n, false),
        (Some(c), None) => (c, true),
        (None, None) => (floor_char_boundary(page, end + 80) - end, false),
    };
    let mut raw = &rest[..cut];
    if !closed {
        if let Some(i) = raw.rfind('<') {
            if !raw[i..].contains('>') {
                raw = &raw[..i];
            }
        }
    }
    strip_tags(raw).trim().to_string()
}

/// checkbox 文案匹配：`<input type=checkbox …>` 后面同一 label 里含关键词就算选中
pub(super) fn match_checkboxes(page: &str, keyword: &str) -> Vec<Field> {
    let mut out = Vec::new();
    let mut exact: Vec<Field> = Vec::new();
    let lower = page.to_ascii_lowercase();
    let kw = keyword.to_lowercase();
    let mut i = 0;
    while let Some(p) = lower[i..].find("<input") {
        let start = i + p;
        let end = lower[start..]
            .find('>')
            .map(|j| start + j + 1)
            .unwrap_or(page.len());
        let tag = &page[start..end];
        let tl = tag.to_ascii_lowercase();
        if tl.contains("type=\"checkbox\"")
            || tl.contains("type='checkbox'")
            || tl.contains("type=checkbox")
        {
            let label = checkbox_label(page, end).to_lowercase();
            if label.trim() == kw {
                if let Some(name) = attr(tag, "name") {
                    let value = attr(tag, "value").unwrap_or_else(|| "yes".into());
                    exact.push((name, value));
                }
            } else if label.contains(&kw) {
                if let Some(name) = attr(tag, "name") {
                    let value = attr(tag, "value").unwrap_or_else(|| "yes".into());
                    out.push((name, value));
                }
            }
        }
        i = end;
    }
    // 文案全等优先：避免「HDR10」把「HDR10+」也勾上（互斥冲突）。
    if !exact.is_empty() {
        exact
    } else {
        out
    }
}

/// 上传表单里的标签复选框：字段名第一段是 `tags`（`tags[]`、`tags[4][]` 都算）。
/// 返回 `(字段名, value, 页面文案)`；文案取控件后到下一个 `<input>` 之间的可见文字。
pub(super) fn tag_checkbox_options(page: &str) -> Vec<(String, String, String)> {
    let page = upload_form_block(page).unwrap_or(page);
    let lower = page.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(p) = lower[i..].find("<input") {
        let start = i + p;
        let end = lower[start..]
            .find('>')
            .map(|j| start + j + 1)
            .unwrap_or(page.len());
        let tag = &page[start..end];
        let tl = tag.to_ascii_lowercase();
        if tl.contains("type=\"checkbox\"")
            || tl.contains("type='checkbox'")
            || tl.contains("type=checkbox")
        {
            if let Some(name) = attr(tag, "name") {
                let is_tag = name
                    .split('[')
                    .next()
                    .is_some_and(|head| head.eq_ignore_ascii_case("tags"));
                if is_tag {
                    let label = checkbox_label(page, end);
                    let value = attr(tag, "value").unwrap_or_else(|| "on".into());
                    out.push((name, value, label));
                }
            }
        }
        i = end;
    }
    out
}

// ---------------- 上传提交 ----------------

#[derive(Debug)]
pub struct UploadResult {
    pub detail_url: Option<String>,
    /// SPA 接口直接给出的种子下载地址（普通站为空，仍从详情页解析）
    pub download_url: Option<String>,
    pub message: String,
    /// 站点回「种子已存在」：视为已覆盖，不算本次转种
    pub duplicate: bool,
    /// 回包认不出来或 POST 网络中断：站点可能已经收下，也可能只是拒绝页。
    /// 不直接记失败、也不原样重投；交给发后定位按名称+总大小站内核对，
    /// 核对不到落 `posted_unresolved`。
    pub uncertain: bool,
    /// 站点已收下候选（不是正式发布）：只用于 `waitcheck=1` 的受控候选提交
    pub candidate: bool,
    /// 回包正文原文（发后定位只从中提取自带链接，不做检索）
    pub body: String,
    /// 最终跳转 URL（跟随重定向后）
    pub final_url: String,
}

/// 上传准备：抓 upload.php 表单 + 构造提交字段（不 POST）。
/// `upload_release`（真提交）与 `review_reseed`（审阅）共用这一段。
pub struct PreparedUpload {
    /// 表单 action 解析出的绝对提交地址
    pub action: String,
    /// upload.php 页面地址（作 Referer）
    pub form_url: String,
    pub fields: Vec<Field>,
    pub picked_tags: Vec<String>,
    pub tag_warn: Option<String>,
    /// 选档映射提示（词元配不上选项、分类没把握等；只提示不阻断）
    pub select_notes: Vec<String>,
    /// 规则判定的必填字段缺口（每条文案含「必填缺失」）；非空时门禁拒绝发布
    pub required_gaps: Vec<String>,
    /// 表单页原文（官方预审要从中取 LUCK_AUDIT_USER / 选项文案）
    pub form_html: String,
    /// 上传页独立海报字段名（配置 `posterField`）
    pub poster_field: Option<String>,
    /// 上传页独立截图字段名（配置 `screenshotField`）
    pub screenshot_field: Option<String>,
    /// SPA 接口站的提交计划；普通表单站为 None
    pub spa: Option<super::spa::SpaUpload>,
}

/// 取最终要提交的简介（`apply_site_rules` 可能已剪死图/转 BBCode）。
/// 门禁必须看最终值，不能看源页原文，否则死图剪掉后仍会按旧图数量误判。
pub fn submitted_descr<'a>(prep: &'a PreparedUpload, fallback: &'a str) -> &'a str {
    for name in ["descr", "release_desc", "description", "content"] {
        if let Some((_, v)) = prep.fields.iter().find(|(n, _)| n == name) {
            return v;
        }
    }
    fallback
}

/// 取最终要提交的副标题；门禁必须看 `apply_site_rules` / tjupt 收尾后的值，
/// 不能看源页原始副标题，否则重复片名被删掉后仍会按旧值误判。
pub fn submitted_subtitle<'a>(prep: &'a PreparedUpload, fallback: &'a str) -> &'a str {
    prep.fields
        .iter()
        .find(|(n, _)| n == "small_descr")
        .map(|(_, v)| v.as_str())
        .unwrap_or(fallback)
}

/// 按站点 `descrOrder` 装配简介所需的源站上下文。
/// 只有规则配了分段顺序的站才用得到；其余站传 `None`，简介与旧版逐字节一致。
#[derive(Debug, Clone)]
pub struct DescrOrderCtx {
    /// 源站名（【转载出处】段正文）
    pub source_label: String,
    /// 源详情页 URL
    pub source_url: String,
    /// 目标站名（制作说明取不到组名时兜底）
    pub target_label: String,
    /// 发布要素（标题/简介/MediaInfo 等）
    pub info: ReleaseInfo,
}

/// 已知在站点侧打不开的图床：本机探测可能 200，但站点服务器会判死图。
/// 这些域名即使探测可达也直接剪掉，避免“本机预检通过、站点审核退回”。
pub(super) fn blocked_image_host(src: &str, site_url: &str) -> bool {
    let lower = src.to_ascii_lowercase();
    let global = ["i.imgur.com", "imgur.com", "hdsky.me", "img.hdsky.me"];
    if global.iter().any(|h| lower.contains(*h)) {
        return true;
    }
    // UBits 审核明确报过 imgbox 图床域名失效；该站只认 pixhost，外站热链海报也不要带过去。
    if site_url.contains("ubits") && (lower.contains("imgbox.com") || lower.contains("blu-ray.com"))
    {
        return true;
    }
    false
}

/// 本机抽帧后上传到 pixhost 的图是发布时注入的可信资产，不参与死图探测。
/// gifyu 的图片节点只对浏览器 TLS 友好，Python/OpenSSL 探活会误判；手工用它
/// 传大图时也不要让本机探活把图剪掉（站点侧能否显示需单独看审核结果）。
pub(super) fn trusted_image_host(src: &str) -> bool {
    let lower = src.to_ascii_lowercase();
    lower.contains("pixhost.to/") || lower.contains("pixhost.cc/") || lower.contains("gifyu.com/")
}

/// 剪掉简介里不可访问的 `<img>`（预审逐图校验；只处理绝对 URL）。
/// 先剪 HTML，再剪 BBCode；`site_url` 用于按站点追加禁用图床。
pub fn prune_dead_images_with_site(
    html: &str,
    site_url: &str,
    probe: &mut dyn FnMut(&str) -> bool,
) -> (String, usize) {
    let (html_out, html_removed) = prune_dead_html_images_with_site(html, site_url, &mut *probe);
    let (bb_out, bb_removed) = prune_dead_bbcode_images_with_site(&html_out, site_url, &mut *probe);
    // 删图后原来的空行分隔会留在原地，一张图被剪就多一串空行；统一压成一个空行。
    (collapse_blank_lines(&bb_out), html_removed + bb_removed)
}

/// 连续空行压成一个（最多保留一个空行）。
pub(super) fn collapse_blank_lines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending_blank = false;
    for line in text.lines() {
        if line.trim().is_empty() {
            pending_blank = true;
            continue;
        }
        if pending_blank && !out.is_empty() {
            out.push('\n');
        }
        pending_blank = false;
        out.push_str(line);
        out.push('\n');
    }
    out.trim_end().to_string()
}

pub(super) fn prune_dead_html_images_with_site(
    html: &str,
    site_url: &str,
    probe: &mut dyn FnMut(&str) -> bool,
) -> (String, usize) {
    let mut out = String::with_capacity(html.len());
    let mut i = 0usize;
    let mut removed = 0usize;
    let lower = html.to_ascii_lowercase();
    while let Some(p) = lower[i..].find("<img") {
        let start = i + p;
        out.push_str(&html[i..start]);
        let end = html[start..]
            .find('>')
            .map(|j| start + j + 1)
            .unwrap_or(html.len());
        let tag = &html[start..end];
        let src = attr(tag, "src").unwrap_or_default();
        if image_should_keep(&src, site_url, &mut *probe) {
            out.push_str(tag);
        } else {
            removed += 1;
        }
        i = end;
    }
    out.push_str(&html[i..]);
    (out, removed)
}

/// BBCode 图片（`[img]…[/img]`、`[img=尺寸]…[/img]`）也逐张探测，
/// 避免只处理 HTML 时源站热链图原样带到目标站。
pub(super) fn prune_dead_bbcode_images_with_site(
    text: &str,
    site_url: &str,
    probe: &mut dyn FnMut(&str) -> bool,
) -> (String, usize) {
    let mut out = String::with_capacity(text.len());
    let mut i = 0usize;
    let mut removed = 0usize;
    let lower = text.to_ascii_lowercase();
    while let Some(p) = lower[i..].find("[img") {
        let start = i + p;
        let open_end = text[start..].find(']').map(|j| start + j + 1);
        let Some(open_end) = open_end else {
            break;
        };
        let open_tag = &text[start..open_end];
        // `[imgs]` 不是图片标签，跳过。
        let rest = &open_tag[4..];
        if !rest.starts_with(']') && !rest.starts_with('=') {
            out.push_str(&text[i..open_end]);
            i = open_end;
            continue;
        }
        let Some(close_rel) = lower[open_end..].find("[/img]") else {
            out.push_str(&text[i..open_end]);
            i = open_end;
            continue;
        };
        let close_end = open_end + close_rel + "[/img]".len();
        let src = text[open_end..open_end + close_rel].trim();
        out.push_str(&text[i..start]);
        if image_should_keep(src, site_url, &mut *probe) {
            out.push_str(&text[start..close_end]);
        } else {
            removed += 1;
        }
        i = close_end;
    }
    out.push_str(&text[i..]);
    (out, removed)
}

pub(super) fn image_should_keep(
    src: &str,
    site_url: &str,
    probe: &mut dyn FnMut(&str) -> bool,
) -> bool {
    !src.is_empty()
        && src.starts_with("http")
        && !blocked_image_host(src, site_url)
        && (trusted_image_host(src) || probe(src))
}

/// 兼容旧调用的无站点版本（单测和不带站点上下文的探测用）。
pub fn prune_dead_images_with(html: &str, probe: &mut dyn FnMut(&str) -> bool) -> (String, usize) {
    prune_dead_images_with_site(html, "", probe)
}

/// 图片响应是否可当图床资源：2xx 且 content-type 是图片（或二进制流）。
/// 防盗链图床常回 2xx 但正文是 text/html 验证页/418 页，只看状态码会误判成可达；
/// 这里按最终响应的 content-type 排除 HTML/JSON 拦截页。CT 缺失时放行（部分图床不回 CT）。
pub(super) fn content_type_is_image(ct: Option<&str>) -> bool {
    match ct.map(|s| s.trim().to_ascii_lowercase()) {
        Some(c) => c.starts_with("image/") || c == "application/octet-stream",
        None => true,
    }
}

/// 图片可达性探测器；一次构造复用连接，Referer 按目标站上传页/详情页带。
pub(super) struct ImageProbe {
    client: reqwest::blocking::Client,
}

impl ImageProbe {
    pub(super) fn new(referer: &str) -> Option<Self> {
        let mut builder = reqwest::blocking::Client::builder()
            .user_agent(crate::sites::nexusphp::DEFAULT_UA)
            .no_proxy()
            .timeout(std::time::Duration::from_secs(8));
        // 防盗链图床（豆瓣图床实测裸请求 418 回 HTML，带 Referer 才出图）：
        // 探测时带上目标站上传页/详情页 Referer，与浏览器从页面插图的行为一致。
        if !referer.is_empty() {
            let mut headers = HeaderMap::new();
            if let Ok(v) = HeaderValue::from_str(referer) {
                headers.insert(REFERER, v);
            }
            builder = builder.default_headers(headers);
        }
        builder.build().ok().map(|client| Self { client })
    }

    pub(super) fn reachable(&self, url: &str) -> bool {
        self.client
            .get(url)
            .send()
            .map(|r| {
                r.status().is_success()
                    && content_type_is_image(
                        r.headers().get(CONTENT_TYPE).and_then(|v| v.to_str().ok()),
                    )
            })
            .unwrap_or(false)
    }

    /// 首图能不能当海报：能打开，且不是明显横版截图。
    /// 源站有时把 16:9 截图放在第一张；只看“能打开”会把横图留作封面，
    /// 再追加 3 张截图，目标站仍会认为没有海报。宽高比读不出来时按可保留处理，
    /// 不因为解码失败把原本能用的图丢掉。
    pub(super) fn poster_like(&self, url: &str) -> bool {
        let Ok(response) = self.client.get(url).send() else {
            return false;
        };
        if !response.status().is_success()
            || !content_type_is_image(
                response
                    .headers()
                    .get(CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok()),
            )
        {
            return false;
        }
        let Ok(bytes) = response.bytes() else {
            return true;
        };
        image_looks_like_poster(&bytes).unwrap_or(true)
    }
}

fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") || !bytes[12..16].eq(b"IHDR") {
        return None;
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    (width > 0 && height > 0).then_some((width, height))
}

fn jpeg_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut i = 2;
    while i + 1 < bytes.len() {
        if bytes[i] != 0xFF {
            i += 1;
            continue;
        }
        let mut marker_at = i + 1;
        while marker_at < bytes.len() && bytes[marker_at] == 0xFF {
            marker_at += 1;
        }
        if marker_at >= bytes.len() {
            return None;
        }
        let marker = bytes[marker_at];
        // 无长度的独立标记：TEM、RST0..RST7、SOI、EOI。
        if marker == 0x01 || (0xD0..=0xD9).contains(&marker) {
            i = marker_at + 1;
            continue;
        }
        if marker_at + 2 >= bytes.len() {
            return None;
        }
        let len = u16::from_be_bytes([bytes[marker_at + 1], bytes[marker_at + 2]]) as usize;
        if len < 2 {
            return None;
        }
        if matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF)
            && marker_at + 7 < bytes.len()
        {
            let height = u16::from_be_bytes([bytes[marker_at + 4], bytes[marker_at + 5]]) as u32;
            let width = u16::from_be_bytes([bytes[marker_at + 6], bytes[marker_at + 7]]) as u32;
            return (width > 0 && height > 0).then_some((width, height));
        }
        i = marker_at + 1 + len;
    }
    None
}

fn gif_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 10 || !(bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        return None;
    }
    let width = u16::from_le_bytes([bytes[6], bytes[7]]) as u32;
    let height = u16::from_le_bytes([bytes[8], bytes[9]]) as u32;
    (width > 0 && height > 0).then_some((width, height))
}

fn webp_u24(bytes: &[u8], at: usize) -> u32 {
    u32::from(bytes[at]) | (u32::from(bytes[at + 1]) << 8) | (u32::from(bytes[at + 2]) << 16)
}

fn webp_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 20 || !bytes.starts_with(b"RIFF") || &bytes[8..12] != b"WEBP" {
        return None;
    }
    let mut at = 12;
    while at + 8 <= bytes.len() {
        let fourcc = &bytes[at..at + 4];
        let size = u32::from_le_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]])
            as usize;
        let payload = at + 8;
        let end = payload.checked_add(size)?;
        if end > bytes.len() {
            return None;
        }
        match fourcc {
            b"VP8X" if size >= 10 => {
                let width = webp_u24(bytes, payload + 4) + 1;
                let height = webp_u24(bytes, payload + 7) + 1;
                return (width > 0 && height > 0).then_some((width, height));
            }
            b"VP8 " if size >= 10 && bytes[payload + 3..payload + 6] == [0x9D, 0x01, 0x2A] => {
                let width = u32::from(
                    u16::from_le_bytes([bytes[payload + 6], bytes[payload + 7]]) & 0x3FFF,
                );
                let height = u32::from(
                    u16::from_le_bytes([bytes[payload + 8], bytes[payload + 9]]) & 0x3FFF,
                );
                return (width > 0 && height > 0).then_some((width, height));
            }
            b"VP8L" if size >= 5 && bytes[payload] == 0x2F => {
                let bits = u32::from_le_bytes([
                    bytes[payload + 1],
                    bytes[payload + 2],
                    bytes[payload + 3],
                    bytes[payload + 4],
                ]);
                let width = (bits & 0x3FFF) + 1;
                let height = ((bits >> 14) & 0x3FFF) + 1;
                return (width > 0 && height > 0).then_some((width, height));
            }
            _ => {}
        }
        // RIFF 的块按偶数字节对齐；奇数长度的块后面有一个填充字节。
        at = end + (size & 1);
    }
    None
}

fn be_u32(bytes: &[u8], at: usize) -> Option<u32> {
    let raw: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
    Some(u32::from_be_bytes(raw))
}

/// HEIF/AVIF 的尺寸藏在 ISO BMFF 的 `meta/iprp/ipco/ispe` 里。
/// 这里只认标准盒结构，不按裸 `ispe` 字样猜，避免把图片数据误当尺寸。
fn iso_bmff_dimensions_at(
    bytes: &[u8],
    start: usize,
    end: usize,
    depth: usize,
) -> Option<(u32, u32)> {
    if depth > 4 || start >= end {
        return None;
    }
    let mut at = start;
    while at.checked_add(8)? <= end {
        let size32 = be_u32(bytes, at)? as usize;
        let kind = bytes.get(at + 4..at + 8)?;
        let mut header = 8usize;
        let box_end = match size32 {
            0 => end,
            1 => {
                let large = bytes.get(at + 8..at + 16)?;
                let size = u64::from_be_bytes(large.try_into().ok()?);
                header = 16;
                at.checked_add(usize::try_from(size).ok()?)?
            }
            size => at.checked_add(size)?,
        };
        if box_end <= at || box_end > end {
            return None;
        }
        let payload = at.checked_add(header)?;
        if kind == b"ispe" {
            // FullBox：version/flags 4 字节，然后各 4 字节的宽高。
            if payload.checked_add(12)? <= box_end {
                let width = be_u32(bytes, payload + 4)?;
                let height = be_u32(bytes, payload + 8)?;
                if width > 0 && height > 0 {
                    return Some((width, height));
                }
            }
        } else if matches!(
            kind,
            b"meta" | b"iprp" | b"ipco" | b"moov" | b"trak" | b"mdia"
        ) {
            // meta 是 FullBox，子盒从 version/flags 之后开始；其余是普通容器。
            let child_start = if kind == b"meta" {
                payload.checked_add(4)?
            } else {
                payload
            };
            if child_start <= box_end {
                if let Some(dimensions) =
                    iso_bmff_dimensions_at(bytes, child_start, box_end, depth + 1)
                {
                    return Some(dimensions);
                }
            }
        }
        at = box_end;
    }
    None
}

fn iso_bmff_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.get(4..8)? != b"ftyp" {
        return None;
    }
    let ftyp_size = be_u32(bytes, 0)? as usize;
    if ftyp_size < 16 || ftyp_size > bytes.len() {
        return None;
    }
    let major = bytes.get(8..12)?;
    let compatible = bytes.get(16..ftyp_size).unwrap_or_default();
    let is_heif = |brand: &[u8]| {
        matches!(
            brand,
            b"avif"
                | b"avis"
                | b"heic"
                | b"heix"
                | b"heim"
                | b"heis"
                | b"hevc"
                | b"hevx"
                | b"mif1"
                | b"msf1"
        )
    };
    let compatible = compatible.as_chunks::<4>().0;
    if !is_heif(major) && !compatible.iter().any(|brand| is_heif(brand)) {
        return None;
    }
    iso_bmff_dimensions_at(bytes, ftyp_size, bytes.len(), 0)
}

fn image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    png_dimensions(bytes)
        .or_else(|| jpeg_dimensions(bytes))
        .or_else(|| gif_dimensions(bytes))
        .or_else(|| webp_dimensions(bytes))
        .or_else(|| iso_bmff_dimensions(bytes))
}

/// `Some(true)` 是海报/方图，`Some(false)` 是明显横版截图，`None` 是读不出尺寸。
pub(super) fn image_looks_like_poster(bytes: &[u8]) -> Option<bool> {
    image_dimensions(bytes).map(|(width, height)| u64::from(width) * 100 <= u64::from(height) * 115)
}

pub(super) fn prune_dead_images(html: &str, referer: &str) -> (String, usize) {
    let Some(probe) = ImageProbe::new(referer) else {
        return (html.to_string(), 0);
    };
    prune_dead_images_with_site(html, referer, &mut |url| probe.reachable(url))
}

/// 标签归一：小写、去空白与标点（保留中文等 Unicode 字母数字；与 `norm_token` 不同，后者只留 ASCII）
pub(super) fn norm_label(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// 标签同义词组：同一控件在不同站点的写法（中字/简中、国语/国配…）
pub(super) fn label_aliases(label: &str) -> &'static [&'static str] {
    match norm_label(label).as_str() {
        "中字" | "简中" | "简体" | "中文字幕" | "简繁中字" => {
            &["中字", "简中", "简体", "中文字幕", "简繁中字"]
        }
        "国语" | "国配" | "普通话" | "国语配音" | "普通话配音" => {
            &["国语", "国配", "普通话", "国语配音", "普通话配音"]
        }
        _ => &[],
    }
}

/// 页面标签与配置标签归一匹配：大小写/全半角/空白标点不敏感；全等优先，其次双向子串，再走别名
pub(super) fn label_matches(page_label: &str, want: &str) -> bool {
    let pl = norm_label(page_label);
    let wl = norm_label(want);
    if pl.is_empty() || wl.is_empty() {
        return false;
    }
    if pl == wl || pl.contains(&wl) || wl.contains(&pl) {
        return true;
    }
    label_aliases(want).iter().any(|a| {
        let an = norm_label(a);
        !an.is_empty() && (pl == an || pl.contains(&an) || an.contains(&pl))
    })
}

/// 表单里某前缀下的 input 控件（radio/checkbox）：(name, value, 标签文案, 是否 checked)
pub(super) fn input_controls(
    page: &str,
    prefix: &str,
    kind: &str,
) -> Vec<(String, String, String, bool)> {
    let page = upload_form_block(page).unwrap_or(page);
    let lower = page.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(p) = lower[i..].find("<input") {
        let start = i + p;
        let end = lower[start..]
            .find('>')
            .map(|j| start + j + 1)
            .unwrap_or(page.len());
        let tag = &page[start..end];
        let tl = tag.to_ascii_lowercase();
        let type_attr = format!("type=\"{kind}\"");
        let type_attr_q = format!("type='{kind}'");
        if !(tl.contains(&type_attr) || tl.contains(&type_attr_q)) {
            i = end;
            continue;
        }
        if let Some(name) = attr(tag, "name") {
            if name == prefix || (name.starts_with(prefix) && name[prefix.len()..].starts_with('['))
            {
                let after = &page[end..floor_char_boundary(page, end + 80)];
                let next = after
                    .to_ascii_lowercase()
                    .find("<input")
                    .unwrap_or(after.len());
                let label = strip_tags(&after[..next]).trim().to_string();
                // 浏览器对无 value 的复选框/单选框默认提交 `on`；真实站点多带数字编码 value
                let value = attr(tag, "value").unwrap_or_else(|| "on".into());
                let checked = tl.contains("checked");
                out.push((name, value, label, checked));
            }
        }
        i = end;
    }
    out
}

/// 前缀下在页面上出现过的全部控件名（select + radio/checkbox），用于缺口点名
pub(super) fn prefix_control_names(page: &str, prefix: &str) -> Vec<String> {
    let mut names: Vec<String> = select_names(page)
        .into_iter()
        .filter(|n| n == prefix || (n.starts_with(prefix) && n[prefix.len()..].starts_with('[')))
        .collect();
    for kind in ["radio", "checkbox"] {
        for (n, _, _, _) in input_controls(page, prefix, kind) {
            if !names.contains(&n) {
                names.push(n);
            }
        }
    }
    names
}

/// 前缀下是否已有已选值：fields 里非空/非 0，或页面控件带 checked 且 value 非空
pub(super) fn prefix_selected(fields: &[Field], page: &str, prefix: &str) -> bool {
    if select_field_names(fields, prefix).iter().any(|n| {
        let v = field_lookup(fields, n).unwrap_or("");
        !v.is_empty() && v != "0"
    }) {
        return true;
    }
    for kind in ["radio", "checkbox"] {
        if input_controls(page, prefix, kind)
            .iter()
            .any(|(_, v, _, c)| *c && !v.is_empty() && v != "0")
        {
            return true;
        }
    }
    false
}

/// 应用逐站显式选档覆盖（`reseedRules.<site>.selectPicks`）：只在字段当前为空/0 时写入，
/// 且 value 必须是该站表单真实存在的选项（防旧规则在新版表单上写无效值）。
/// `multiPicks` 按页面标签勾选复选框/多选组；`requiredFields` 校验必填前缀，
/// 未选即记 `required_gaps`，由门禁拒绝发布（不带空值 POST）。
pub fn apply_site_rules(
    prep: &mut PreparedUpload,
    rules: &crate::gates::SiteRules,
    ctx: Option<&DescrOrderCtx>,
) {
    // 剪死图是硬规则：不分站点、不看配置。站点官方预审逐图校验，死链会直接退回整条种子。
    if let Some(field) = ["descr", "release_desc", "description", "content"]
        .iter()
        .find(|f| field_lookup(&prep.fields, f).is_some())
        .copied()
    {
        // 跨站复制简介会把源站的免责声明、保种提示一起带过来；这些是源站广告，
        // 目标站规则通常明确禁止。先洗一遍 BBCode；HTML 源站等 `apply_site_rules_tail`
        // 转成 BBCode 后会再洗一遍，避免 1PTBA 这类 HTML 简介漏掉。
        strip_cross_site_boilerplate_field(prep);
        let cur = field_lookup(&prep.fields, field).unwrap_or("").to_string();
        let before_images = crate::gates::image_count(&cur);
        let (next, removed) = prune_dead_images(&cur, &prep.form_url);
        if removed > 0 {
            let after_images = crate::gates::image_count(&next);
            set_field(&mut prep.fields, field, next);
            prep.select_notes.push(format!(
                "简介剪掉 {removed} 张不可用图片（{before_images}→{after_images}；逐图探测 + 已知失效图床，硬规则）"
            ));
            // 剪前有图、剪后 0 张：即使站点没配图数门槛也不能发。
            // 2026-11-26 实测白色巨塔 #100 和 Disguiser #54 都被剪成 0 图仍过预检。
            if before_images > 0 && after_images == 0 {
                prep.required_gaps
                    .push("简介图片全被剪掉（0 张可用）：先补可达的海报/截图再发布".into());
            }
        }
    }
    apply_site_rules_tail(prep, rules);
    // 配了 descrOrder 的站：按站点段标题装配简介（没配的站这里直接返回，一字不动）。
    assemble_descr_by_order(prep, rules, ctx);
    // 财神这类站的结构硬规则：MediaInfo 独立栏、简介不带 MediaInfo、图片不包 URL。
    // 放在装配之后检查，确保看的是最终要提交的简介。
    enforce_structural_rules(prep, rules);
    // 剪死图 / 转 BBCode 之后再抽一次独立图片字段：尽量只提交最终简介里真正留下的图。
    let descr = submitted_descr(prep, "").to_string();
    fill_image_fields(
        &mut prep.fields,
        &prep.form_html,
        &descr,
        prep.poster_field.as_deref(),
        prep.screenshot_field.as_deref(),
    );
}

/// 幸运站（LuckPT）LuckAudit 硬断言：有中文字幕就必须真的勾上「中字」。
/// 标签判据可能因为页面没有该复选框、或勾选结构不认识而不产生这个字段；
/// 最终以 `picked_tags` 为准，没勾上就写 `required_gaps`，上传前硬拦。
pub fn enforce_chinese_sub_tag(prep: &mut PreparedUpload, info: &ReleaseInfo, site_id: &str) {
    if site_id != "luckpt" || !info.has_chinese_subs() {
        return;
    }
    if !prep.picked_tags.iter().any(|t| t.contains("中字")) {
        prep.required_gaps
            .push("必填缺失：LuckPT 检测到中文字幕，必须勾「中字」标签（LuckAudit 会退回）".into());
    }
}

/// 站点结构硬规则（目前财神启用）：MediaInfo 必须落独立栏、简介里不能带
/// MediaInfo/BDInfo 块、图片外面不能包 `[url]`/`<a>`。检查最终提交值，缺了就写
/// `required_gaps`；手动 `reseed` 和自动发种都会在上传前中止。
pub(super) fn enforce_structural_rules(prep: &mut PreparedUpload, rules: &crate::gates::SiteRules) {
    if rules.separate_mediainfo() {
        let has_separate = ["technical_info", "media_info", "media_bdinfo", "mediainfo"]
            .iter()
            .any(|f| {
                field_lookup(&prep.fields, f)
                    .map(|v| !v.trim().is_empty())
                    .unwrap_or(false)
            });
        if !has_separate {
            prep.required_gaps
                .push("必填缺失：MediaInfo 必须填在独立栏，不能只放简介".into());
        }
    }
    let descr = submitted_descr(prep, "").to_string();
    if rules.descr_no_mediainfo() && crate::gates::descr_has_mediainfo_block(&descr) {
        prep.required_gaps
            .push("必填缺失：简介里仍带 MediaInfo/BDInfo 块（技术信息只放独立栏）".into());
    }
    if rules.descr_no_linked_images() && crate::gates::has_url_wrapped_image(&descr) {
        prep.required_gaps
            .push("必填缺失：简介里有图片外层再包 [url]/<a>（站点要求图片裸放）".into());
    }
}

/// 门禁里不需要联网的部分（转 BBCode、选档、必填校验）。单测走这里，避免打外网图。
pub(super) fn apply_site_rules_tail(prep: &mut PreparedUpload, rules: &crate::gates::SiteRules) {
    // 站点只吃 BBCode 时（NexusPHP 的简介框是 BBCode 编辑器），源站 HTML 原样提交
    // 会被转义成字面 `<fieldset>`，审核端既看不到排版也看不到图。缺省就转 BBCode；
    // 只有规则显式 descrFormat=html 才保持 HTML。先剪死图，再转。
    if rules.descr_is_bbcode() {
        if let Some(field) = ["descr", "release_desc", "description", "content"]
            .iter()
            .find(|f| field_lookup(&prep.fields, f).is_some())
            .copied()
        {
            let cur = field_lookup(&prep.fields, field).unwrap_or("").to_string();
            if looks_like_html(&cur) {
                let next = crate::reseed::strip_empty_url_wrappers(&html_to_bbcode(&cur));
                if next != cur {
                    set_field(&mut prep.fields, field, next);
                    prep.select_notes
                        .push("简介：HTML 已转 BBCode（descrFormat）".into());
                }
            }
        }
    }
    // 已经就是 BBCode 的简介也要清一次：源站可能原样留着 `[url=图片][/url]` 空壳。
    if let Some(field) = ["descr", "release_desc", "description", "content"]
        .iter()
        .find(|f| field_lookup(&prep.fields, f).is_some())
        .copied()
    {
        let cur = field_lookup(&prep.fields, field).unwrap_or("").to_string();
        let next = crate::reseed::strip_empty_url_wrappers(&cur);
        if next != cur {
            set_field(&mut prep.fields, field, next);
            prep.select_notes
                .push("简介：清掉空图片外链（[url]…[/url]）".into());
        }
    }
    // HTML 转 BBCode 之后，源站的 BDInfo/MediaInfo 才可能被包成 `[quote]`；
    // 目标站有独立技术栏时在这里再剪一次，避免官方预审判“简介包含 MediaInfo 文本”。
    // 北洋园是例外：站规要求简介里有 `[mediainfo]` 块并放在截图前，不能按独立栏再剪掉。
    let has_media_field = ["technical_info", "media_info", "media_bdinfo", "mediainfo"]
        .iter()
        .any(|f| form_has(&prep.form_html, f));
    if has_media_field && !rules.mediainfo_before_images() {
        if let Some(field) = ["descr", "release_desc", "description", "content"]
            .iter()
            .find(|f| field_lookup(&prep.fields, f).is_some())
            .copied()
        {
            let cur = field_lookup(&prep.fields, field).unwrap_or("").to_string();
            let next = crate::gates::strip_mediainfo_block(&cur);
            if next != cur {
                set_field(&mut prep.fields, field, next);
                prep.select_notes
                    .push("简介：转 BBCode 后剪掉 MediaInfo/BDInfo 技术块".into());
            }
        }
    }
    // HTML 简介转成 BBCode 之后，源站 `[quote]...[/quote]` 才现形；这里必须再洗一次。
    strip_cross_site_boilerplate_field(prep);
    if prep.form_url.contains("qingwapt.com") {
        // 源站免责声明可能先占着开头 quote；洗掉后再确认感谢/说明有没有包住。
        quote_qingwa_thanks(&mut prep.fields);
    }
    if rules.poster_first.unwrap_or(false) {
        apply_poster_first(prep);
    }
    for (prefix, want) in &rules.select_picks {
        for name in select_field_names(&prep.fields, prefix) {
            let cur = field_lookup(&prep.fields, &name).unwrap_or("").to_string();
            // 分类是站点级硬口径（如 iloli 只收动画），允许显式覆盖自动推断；
            // 但只纠正「动漫」这个含糊分支，不能把电影/剧集也硬改成动画。
            // 质量档仍只在空/0 时填，避免站点规则把已正确推出来的档位改坏。
            if prefix == "type" {
                if !cur.is_empty() && cur != "0" {
                    let label = select_options(&prep.form_html, &name)
                        .into_iter()
                        .find(|(v, _)| v == &cur)
                        .map(|(_, l)| l)
                        .unwrap_or_default();
                    if !label.contains("动漫") {
                        prep.select_notes.push(format!(
                            "{name}：自动分类「{label}」不是动漫类，拒绝套用站点 type 覆盖"
                        ));
                        continue;
                    }
                }
            } else if !cur.is_empty() && cur != "0" {
                continue;
            }
            let valid = select_options(&prep.form_html, &name)
                .iter()
                .any(|(v, _)| v == want);
            if valid {
                set_field(&mut prep.fields, &name, want.clone());
                prep.select_notes
                    .push(format!("{name}：按站点显式规则选 value={want}"));
            }
        }
    }

    // G1 分类白名单：手动 `reseed` 不走 gates::evaluate，必须在构造字段时就落成
    // 必填缺口，否则「电影→405」这类绕过会直接从审阅走到提交。自动发种也共用这里。
    if !rules.allowed_types.is_empty() {
        if let Some(name) = select_field_names(&prep.fields, "type").into_iter().next() {
            let cur = field_lookup(&prep.fields, &name).unwrap_or("").to_string();
            if !cur.is_empty() && cur != "0" {
                let label = select_options(&prep.form_html, &name)
                    .into_iter()
                    .find(|(v, _)| v == &cur)
                    .map(|(_, l)| l)
                    .unwrap_or_default();
                if !rules
                    .allowed_types
                    .iter()
                    .any(|t| label.contains(t.as_str()))
                {
                    prep.required_gaps.push(format!(
                        "分类「{label}」不在站点白名单（{}）",
                        rules.allowed_types.join("/")
                    ));
                }
            }
        }
    }

    // multiPicks：复选框/多选组按页面真实标签勾选；匹配不到不臆造、保持未选。
    // 标签字段（`tags...`）只由 `tags.rs` 的逐项判据决定，不能再让旧的
    // multiPicks 配置绕过“每个标签都必须有判据”的门槛。
    let mut unmatched: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for (prefix, wants) in &rules.multi_picks {
        if super::tags::is_tag_field(prefix) {
            if !wants.is_empty() {
                prep.select_notes.push(format!(
                    "{prefix}：标签由上传页逐项判据决定，忽略 multiPicks 配置"
                ));
            }
            continue;
        }
        let controls = input_controls(&prep.form_html, prefix, "checkbox");
        let mut miss: Vec<String> = Vec::new();
        for want in wants {
            let hit = controls
                .iter()
                .find(|(_, _, label, _)| label_matches(label, want));
            match hit {
                Some((name, value, label, _)) => {
                    if !prep.fields.iter().any(|(n, v)| n == name && v == value) {
                        prep.fields.push((name.clone(), value.clone()));
                    }
                    prep.select_notes
                        .push(format!("{name}：按规则勾选「{label}」（multiPicks）"));
                }
                None => miss.push(want.clone()),
            }
        }
        if !miss.is_empty() {
            unmatched.insert(prefix.clone(), miss);
        }
    }

    // requiredTags：配置声明上传必须勾选的标签（如 agsvpt ⛵方舟 value=52；
    // 13 是杜比、51 是合并）。这是站点级显式规则，允许按配置强制勾；
    // 页面没有对应控件时记缺口、上传前阻断，不臆造字段。
    // 标签字段的普通内容判据仍由 `tags.rs` 决定，`multiPicks.tags` 不能绕过。
    for req in &rules.required_tags {
        let controls = input_controls(&prep.form_html, &req.field, "checkbox");
        let hit = controls.iter().find(|(_, value, label, _)| {
            req.value.as_deref().is_some_and(|v| v == value)
                || req
                    .label
                    .as_deref()
                    .is_some_and(|l| label_matches(label, l))
        });
        match hit {
            Some((name, value, label, _)) => {
                if !prep.fields.iter().any(|(n, v)| n == name && v == value) {
                    prep.fields.push((name.clone(), value.clone()));
                }
                prep.select_notes.push(format!(
                    "{name}：按规则勾选必需标签「{label}」（requiredTags）"
                ));
            }
            None => {
                let want = req
                    .label
                    .clone()
                    .or_else(|| req.value.clone())
                    .unwrap_or_else(|| req.field.clone());
                prep.required_gaps.push(format!(
                    "必填缺失：{}（必需标签「{}」未勾选）",
                    req.field, want
                ));
            }
        }
    }

    // requiredFields：必填前缀任一未选即记缺口；门禁据此拒绝发布，绝不带空值 POST
    for prefix in &rules.required_fields {
        if prefix_selected(&prep.fields, &prep.form_html, prefix) {
            continue;
        }
        let name = prefix_control_names(&prep.form_html, prefix)
            .into_iter()
            .next()
            .unwrap_or_else(|| prefix.clone());
        let gap = match unmatched.get(prefix) {
            Some(miss) if !miss.is_empty() => {
                format!("必填缺失：{name}（配置标签未命中：{}）", miss.join("/"))
            }
            _ => format!("必填缺失：{name}"),
        };
        prep.required_gaps.push(gap);
    }
}

/// AGSVPT/青蛙的简介只保留影片信息和截图；正文里的「编码参数」技术块要删掉，
/// 技术信息统一放 `technical_info` 独立栏。没有这个块时原样返回。
fn strip_encoded_params_field(fields: &mut [Field]) {
    let Some((_, descr)) = fields.iter_mut().find(|(name, _)| name == "descr") else {
        return;
    };
    let cleaned = strip_encoded_params_section(descr);
    if cleaned != *descr {
        *descr = cleaned;
    }
}

/// 青蛙要求简介开头的感谢/说明用 `[quote]` 包住；只处理第一段，
/// 避免把海报或影片信息一起包进引用块。
fn quote_qingwa_thanks(fields: &mut [Field]) {
    let Some((_, descr)) = fields.iter_mut().find(|(name, _)| name == "descr") else {
        return;
    };
    let trimmed = descr.trim_start();
    let lower_start = trimmed.to_ascii_lowercase();
    if lower_start.starts_with("[quote]") || lower_start.starts_with("[quote=") {
        return;
    }
    let first_end = trimmed
        .find("\r\n\r\n")
        .into_iter()
        .chain(trimmed.find("\n\n"))
        .min()
        .unwrap_or(trimmed.len());
    let first = trimmed[..first_end].trim();
    let lower = first.to_ascii_lowercase();
    if first.is_empty()
        || !(first.contains("感谢") || first.starts_with("说明"))
        || lower.contains("[img")
        || lower.contains("<img")
    {
        return;
    }
    let next = format!("[quote]{first}[/quote]{}", &trimmed[first_end..]);
    if next != *descr {
        *descr = next;
    }
}

fn strip_encoded_params_section(descr: &str) -> String {
    let mut out = String::with_capacity(descr.len());
    let mut skipping = false;
    let mut found = false;
    for line in descr.split_inclusive('\n') {
        let plain = line.trim();
        if !skipping && plain.contains("编码参数") && plain.chars().count() <= 40 {
            skipping = true;
            found = true;
            continue;
        }
        if skipping {
            let low = plain.to_ascii_lowercase();
            if is_screenshot_heading(plain) || low.starts_with("[img") || low.starts_with("<img") {
                skipping = false;
                out.push_str(line);
            }
            continue;
        }
        out.push_str(line);
    }
    if found {
        out.trim().to_string()
    } else {
        descr.to_string()
    }
}

fn is_screenshot_heading(line: &str) -> bool {
    ["视频截图", "影片截图", "截图"]
        .iter()
        .any(|marker| line.contains(marker))
        && line.chars().count() <= 40
}

/// 把简介里的第一张 BBCode 图片移到最前面，其余内容原样接在后面。
/// 只处理 `[img]...[/img]` / `[img=...]...[/img]`；第一张图已经在开头时返回 None，
/// 保证合规简介不被无意义改写。青蛙、AGSVPT 的审核明确要求海报在文字之前。
fn promote_first_image(descr: &str) -> Option<String> {
    let lower = descr.to_ascii_lowercase();
    let start = lower.find("[img]").or_else(|| lower.find("[img="))?;
    let end_rel = lower[start..].find("[/img]")?;
    let end = start + end_rel + "[/img]".len();
    let image = &descr[start..end];
    let before = descr[..start].trim();
    if before.is_empty() {
        return None;
    }
    let after = descr[end..].trim();
    let rest = if after.is_empty() {
        before.to_string()
    } else {
        format!("{before}\n\n{after}")
    };
    Some(format!("{image}\n\n{rest}"))
}

/// 从当前简介字段里洗掉跨站复制过来的源站免责声明/保种提示。
/// 单独抽出来是因为 HTML 简介要先转 BBCode，源站引用块才会现形；调用点要能洗两次。
fn strip_cross_site_boilerplate_field(prep: &mut PreparedUpload) {
    let Some(field) = ["descr", "release_desc", "description", "content"]
        .iter()
        .find(|f| field_lookup(&prep.fields, f).is_some())
        .copied()
    else {
        return;
    };
    let cur = field_lookup(&prep.fields, field).unwrap_or("").to_string();
    let (next, removed) = strip_cross_site_boilerplate(&cur, &prep.form_url);
    let (next, stray_closers) = drop_unmatched_quote_closers(&next);
    if removed == 0 && stray_closers == 0 {
        return;
    }
    set_field(&mut prep.fields, field, next);
    if removed > 0 {
        prep.select_notes.push(format!(
            "简介删掉 {removed} 段源站免责声明/保种提示（跨站复制清洗）"
        ));
    }
    if stray_closers > 0 {
        prep.select_notes.push(format!(
            "简介清掉 {stray_closers} 个多余的 [/quote] 结束标签"
        ));
    }
}

/// 删掉没有对应开标签的 `[/quote]` 行。
/// HTML 转 BBCode 时，有些源站会多带一个闭合标签；留在简介开头会被目标站原样显示。
pub(super) fn drop_unmatched_quote_closers(descr: &str) -> (String, usize) {
    let mut kept = Vec::new();
    let mut depth = 0usize;
    let mut removed = 0usize;
    for line in descr.lines() {
        let opens = line.matches("[quote]").count();
        let closes = line.matches("[/quote]").count();
        if line.trim() == "[/quote]" && depth == 0 {
            removed += 1;
            continue;
        }
        depth = depth.saturating_add(opens).saturating_sub(closes);
        kept.push(line);
    }
    let mut out = kept.join("\n");
    if removed > 0 {
        while out.contains("\n\n\n") {
            out = out.replace("\n\n\n", "\n\n");
        }
        out = out.trim().to_string();
    }
    (out, removed)
}

/// 删掉从别的站点复制过来的免责声明/保种提示。只处理 `[quote]...[/quote]`
/// 里同时出现“本站(/您的保种是(/免责声明/小提示”和另一个站点域名标签的块；
/// 字幕说明、普通引用和本目标站自己的提示不删。
pub(super) fn strip_cross_site_boilerplate(descr: &str, form_url: &str) -> (String, usize) {
    let Some(target_host) = crate::sites::url_host(form_url) else {
        return (descr.to_string(), 0);
    };
    let target_label = target_host
        .trim_start_matches("www.")
        .split('.')
        .next()
        .unwrap_or("");
    let mut out = String::with_capacity(descr.len());
    let mut rest = descr;
    let mut removed = 0usize;
    while let Some(start) = rest.find("[quote]") {
        let Some(end_rel) = rest[start..].find("[/quote]") else {
            break;
        };
        let end = start + end_rel + "[/quote]".len();
        let block = &rest[start..end];
        let lower = block.to_lowercase();
        let has_promo = [
            "本站(",
            "本站所有资源均为网友上传",
            "您的保种是",
            "免责声明",
            "小提示",
            "csauto",
            "工具自动发布",
        ]
        .iter()
        .any(|p| lower.contains(p));
        let mut foreign = false;
        // 源站常见“本站所有资源均为网友上传”“您的保种是PT站…”这类固定声明，
        // 即使没写源站域名/英文名，也只在块里没有目标站标识时按源站残留清掉。
        let generic_source_promo = lower.contains("本站所有资源均为网友上传")
            || lower.contains("您的保种是pt站")
            // CSAUTO / 其他自动发布工具会在源站简介里留工具签名；
            // 这类引用块不是内容说明，跨站复制时整段清掉。
            || lower.contains("csauto")
            || lower.contains("工具自动发布");
        if has_promo {
            if generic_source_promo && !lower.contains(&target_label.to_lowercase()) {
                foreign = true;
            }
            for site in crate::sites::builtin_sites() {
                let Some(host) = crate::sites::url_host(site.url) else {
                    continue;
                };
                if host == target_host {
                    continue;
                }
                let label = host
                    .trim_start_matches("www.")
                    .split('.')
                    .next()
                    .unwrap_or("");
                if label.len() >= 4 && label != target_label && lower.contains(label) {
                    foreign = true;
                    break;
                }
            }
        }
        if foreign {
            out.push_str(&rest[..start]);
            removed += 1;
        } else {
            out.push_str(&rest[..end]);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    if removed > 0 {
        while out.contains("\n\n\n") {
            out = out.replace("\n\n\n", "\n\n");
        }
        out = out.trim().to_string();
    }
    (out, removed)
}

/// 青蛙专用：简介开头已有 `[quote]` 时，把第一张图提到引用块之后、
/// 其余正文之前，既保住 quote 开头，又让海报在影片信息前。
fn promote_first_image_after_quote(descr: &str) -> Option<String> {
    let trimmed = descr.trim_start();
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("[quote]") || lower.starts_with("[quote=")) {
        return promote_first_image(descr);
    }
    let quote_end = lower.find("[/quote]")? + "[/quote]".len();
    let header = trimmed[..quote_end].trim();
    let rest = trimmed[quote_end..].trim_start();
    let rest_lower = rest.to_ascii_lowercase();
    if rest_lower.starts_with("[img]")
        || rest_lower.starts_with("[img=")
        || rest_lower.starts_with("<img")
    {
        return None;
    }
    let start = rest_lower
        .find("[img]")
        .or_else(|| rest_lower.find("[img="))
        .or_else(|| rest_lower.find("<img"))?;
    let end = if rest_lower[start..].starts_with("<img") {
        start + rest_lower[start..].find('>')? + 1
    } else {
        start + rest_lower[start..].find("[/img]")? + "[/img]".len()
    };
    let image = &rest[start..end];
    let before = rest[..start].trim();
    let after = rest[end..].trim();
    let mut parts = vec![header.to_string(), image.to_string()];
    if !before.is_empty() {
        parts.push(before.to_string());
    }
    if !after.is_empty() {
        parts.push(after.to_string());
    }
    Some(parts.join("\n\n"))
}

/// 按 `posterFirst` 规则把第一张图提到简介最前；找不到简介字段或图已在最前就不动。
fn apply_poster_first(prep: &mut PreparedUpload) {
    let Some(field) = ["descr", "release_desc", "description", "content"]
        .iter()
        .find(|f| field_lookup(&prep.fields, f).is_some())
        .copied()
    else {
        return;
    };
    let cur = field_lookup(&prep.fields, field).unwrap_or("").to_string();
    let next = if prep.form_url.contains("qingwapt.com") {
        // 青蛙要求感谢/说明用 [quote] 放开头；海报只能提到这个引用块之后，
        // 不能再把图塞到 quote 前面。
        promote_first_image_after_quote(&cur)
    } else {
        promote_first_image(&cur)
    };
    if let Some(next) = next {
        set_field(&mut prep.fields, field, next);
        prep.select_notes
            .push("简介：第一张图已提到正文最前（posterFirst）".into());
    }
}
