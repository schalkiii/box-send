//! SPA 站点（当前只有肉丝 PeerGo）的发种适配。
//!
//! 普通表单站走 `upload.rs` 的抓页/填表；SPA 站没有静态表单，必须：
//! 1. 从接口拉分类和 facet，按标题/简介推断必填项；
//! 2. 把最终简介里的图片下载成本地文件，作为 multipart 的 `screenshots`；
//! 3. 在提交时把种子字节写成临时 `.torrent`，交给 `PeergoClient` 做本地校验和 POST。
//!
//! 这一层只做「把现有发布要素翻译成接口字段」，不改变标题/简介/图片的既有规则。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{anyhow, bail, Context, Result};

use super::form::{self, Field, PreparedUpload, UploadResult};
use super::{search_names_match, sizes_close_with_slack, title_for_site};
use crate::config::Config;
use crate::coverage::now_unix;
use crate::sites::nexusphp::{NexusPhp, NoSuchTorrent, PeerListSummary, ReviewMark, TorrentPage};
use crate::sites::peergo::{
    detail_id, Facet, PeergoClient, SearchItem, SubmitInput, TorrentInfo, FACET_GENRE,
    FACET_REGION, FACET_RESOLUTION,
};

type FacetSelection = BTreeMap<String, Vec<String>>;
type SeedingReview = Option<(ReviewMark, String)>;
type SeedingPage = (TorrentPage, SeedingReview);
type RecoveredSeeding = (String, TorrentPage, SeedingReview);

/// 肉丝接口的发布计划。只存字段选择，不存 Cookie/CSRF。
#[derive(Debug, Clone)]
pub struct SpaUpload {
    pub category_id: String,
    pub category_name: String,
    pub facets: FacetSelection,
    /// 推断依据和降级说明；进审阅报告，真发时也写日志。
    pub notes: Vec<String>,
}

/// 判断一个站是不是当前已实现的 PeerGo SPA 上传站。
pub(super) fn is_peergo_site(cfg: &Config, site_id: &str) -> bool {
    cfg.site_conf(site_id)
        .and_then(|site| site.api_key_style.as_deref())
        .is_some_and(|style| style == "peergo")
}

/// 构造 SPA 上传准备：拉接口、推断分类/facet、生成与普通表单同名的字段，
/// 让后面的门禁、审阅和日志继续用同一套字段名。
pub(super) fn prepare_spa_upload(
    cfg: &Config,
    target: &NexusPhp,
    info: &super::ReleaseInfo,
) -> Result<PreparedUpload> {
    let client = PeergoClient::from_config(cfg, &target.site_id)?;
    let mut notes = vec![format!(
        "肉丝接口账号：{}（邮箱已验证={}）",
        client.session().username,
        client.session().email_verified
    )];
    if !client.can_submit()? {
        bail!("[no_permission] 肉丝接口没有 torrent.submit 权限，不能自动发种");
    }
    let categories = client.categories()?;
    let category = choose_category(&categories, info, &mut notes)?;
    let facets = client.facets(&category.id)?;
    let (selected, mut facet_notes) = infer_facets(&facets, info)?;
    notes.append(&mut facet_notes);
    if !selected.is_empty() {
        let mut picked = Vec::new();
        for facet in &facets {
            let Some(keys) = selected.get(&facet.id) else {
                continue;
            };
            let labels: Vec<&str> = keys
                .iter()
                .map(|key| {
                    facet
                        .options
                        .iter()
                        .find(|option| option.id == *key)
                        .map(|option| option.name.as_str())
                        .unwrap_or(key.as_str())
                })
                .collect();
            picked.push(format!("{}={}", facet.name, labels.join("/")));
        }
        if !picked.is_empty() {
            notes.push(format!("接口已选：{}", picked.join("；")));
        }
    }

    let source_images = form::image_urls_from_descr(&info.descr);
    let required_gaps = if source_images.is_empty() {
        vec!["必填缺失：肉丝接口至少要 1 张截图，当前简介里没有图片".to_string()]
    } else {
        Vec::new()
    };
    let mut fields: Vec<Field> = vec![
        ("name".into(), info.name.clone()),
        ("small_descr".into(), info.subtitle.clone()),
        ("descr".into(), info.descr.clone()),
        ("mediainfo".into(), info.mediainfo.clone()),
        ("type".into(), category.name.clone()),
        ("anonymous".into(), "false".into()),
    ];
    // 链接字段按普通表单同名放进去，审阅/自检仍能显示；SPA 提交时再取 id。
    for (name, value) in [
        ("imdbid", info.imdb.clone()),
        ("douban_id", info.douban.clone()),
        ("tmdb_id", info.tmdb.clone()),
    ] {
        if let Some(value) = value.filter(|value| !value.trim().is_empty()) {
            fields.push((name.into(), value));
        }
    }
    Ok(PreparedUpload {
        action: format!("{}/api/v1/torrents", client.base_url()),
        form_url: format!("{}/upload.php", target.base.as_str().trim_end_matches('/')),
        fields,
        picked_tags: Vec::new(),
        tag_warn: None,
        select_notes: notes.clone(),
        required_gaps,
        form_html: String::new(),
        poster_field: None,
        screenshot_field: None,
        spa: Some(SpaUpload {
            category_id: category.id,
            category_name: category.name,
            facets: selected,
            notes,
        }),
    })
}

/// 真提交。只在 `submit_upload_with_config` 里调用；没有配置或不是 PeerGo 站会报错。
#[allow(clippy::too_many_arguments)]
pub(super) fn submit_spa_upload(
    cfg: &Config,
    target: &NexusPhp,
    prep: &PreparedUpload,
    spa: &SpaUpload,
    torrent_data: &[u8],
    filename: &str,
    dump_dir: Option<&Path>,
) -> Result<UploadResult> {
    let client = PeergoClient::from_config(cfg, &target.site_id)?;
    let torrent_name = crate::bencode::info_name(torrent_data).unwrap_or_default();
    // 肉丝会核对标题和种子里的内容名；站点自己的标题就是 `info.name` 去掉
    // 扩展名的原样字符串（技术参数里的 5.1、H.265 不拆开），所以标题直接用
    // 种子名，不再把点号一律换成空格。
    let title = if torrent_name.trim().is_empty() {
        field_value(prep, "name")
    } else {
        torrent_name.trim().to_string()
    };
    if title.trim().is_empty() {
        bail!("肉丝接口提交前发现标题为空");
    }
    let subtitle = field_value(prep, "small_descr");
    let description = super::submitted_descr(prep, "");
    if description.trim().is_empty() {
        bail!("肉丝接口提交前发现简介为空");
    }
    let media_info = field_value(prep, "mediainfo");
    let image_urls = screenshot_urls(description);
    if image_urls.is_empty() {
        bail!("肉丝接口要求 1–6 张截图，最终简介里没有图片");
    }
    let (screenshot_urls, shot_note) = select_screenshots(image_urls);

    let work_dir = spa_work_dir(dump_dir, filename);
    fs::create_dir_all(&work_dir)
        .with_context(|| format!("创建 SPA 上传临时目录失败：{}", work_dir.display()))?;
    let torrent_path = work_dir.join(torrent_file_name(&torrent_name));
    // 肉丝接口会把外站 comment / created by / creation date 当成非法种子内容，
    // 直接回 HTTP 400 invalid_torrent_submission；提交前只留 announce + info。
    let upload_torrent = crate::torrent_rewrite::keep_only_announce_and_info(torrent_data)
        .context("清理肉丝上传种子的外站顶层字段失败")?;
    fs::write(&torrent_path, upload_torrent)
        .with_context(|| format!("写 SPA 临时种子失败：{}", torrent_path.display()))?;

    let mut screenshots = Vec::with_capacity(screenshot_urls.len());
    for (index, url) in screenshot_urls.iter().enumerate() {
        let (bytes, mime) = client
            .fetch_external_image(url)
            .with_context(|| format!("第 {} 张截图下载失败，未提交", index + 1))?;
        let suffix = image_suffix(url, &mime);
        let path = work_dir.join(format!("screenshot-{}.{}", index + 1, suffix));
        fs::write(&path, &bytes).with_context(|| format!("写 SPA 截图失败：{}", path.display()))?;
        screenshots.push(path);
    }

    let input = SubmitInput {
        category_id: spa.category_id.clone(),
        title,
        subtitle,
        description: description.to_string(),
        media_info,
        anonymous: false,
        imdb_id: external_id(prep, &["imdbid", "imdb_url"], true),
        tmdb_id: external_id(prep, &["tmdb_id", "tmdb_url"], false),
        douban_id: external_id(prep, &["douban_id", "douban_url"], false),
        facets: spa.facets.clone(),
        screenshots,
        torrent: torrent_path,
    };
    let plan = client
        .plan(input)
        .context("肉丝接口提交前本地校验没通过，未 POST")?;
    // 留下真正提交的字段，排查 400 时不用再靠日志猜标题/分类。
    let fields_dump = format!(
        "category_id={}\ntitle={}\nsubtitle={}\nanonymous={}\nfacets={:?}\n",
        plan.category.id, plan.input.title, plan.input.subtitle, plan.input.anonymous, plan.facets
    );
    let _ = fs::write(work_dir.join("submit-fields.txt"), fields_dump);
    let mut notes: Vec<String> = plan.warnings.clone();
    notes.extend(shot_note);
    let receipt = match client.submit(&plan) {
        Ok(receipt) => receipt,
        Err(error) => {
            let message = format!("{error:#}");
            if looks_like_duplicate(&message) {
                return Ok(UploadResult {
                    detail_url: None,
                    download_url: None,
                    message: format!("肉丝接口判定种子已存在：{message}"),
                    duplicate: true,
                    uncertain: false,
                    candidate: false,
                    body: String::new(),
                    final_url: String::new(),
                });
            }
            // 4xx 是站点明确拒绝，POST 不会收下；不能当成“可能已送达”去发后定位。
            // 只有网络中断、超时和 5xx 才交回未确认，交给发后按名称+大小核对。
            if let Some(status) = http_status_from_message(&message) {
                if (400..500).contains(&status) && status != 408 && status != 429 {
                    return Err(anyhow!(
                        "肉丝接口拒绝（HTTP {status}），未创建种子：{message}"
                    ));
                }
            }
            // POST 已经发出，网络中断/超时可能站点已经收下；不能当硬失败重投。
            return Ok(UploadResult {
                detail_url: None,
                download_url: None,
                message: format!("肉丝接口提交结果未确认（POST 可能已送达）：{message}"),
                duplicate: false,
                uncertain: true,
                candidate: false,
                body: String::new(),
                final_url: String::new(),
            });
        }
    };

    let detail_url = receipt
        .detail_url
        .clone()
        .or_else(|| receipt.id.as_deref().map(|id| client.detail_url_for(id)));
    let download_url = detail_url
        .as_deref()
        .and_then(detail_id)
        .map(|id| format!("{}/api/v1/torrents/{id}/download", client.base_url()));
    let mut message = format!(
        "肉丝接口已收下（HTTP {}）：{}",
        receipt.status, receipt.message
    );
    if !notes.is_empty() {
        message.push('；');
        message.push_str(&notes.join("；"));
    }
    if download_url.is_none() {
        message.push_str("；回包没给种子 id，详情/下载链接未确认，按名称+大小站内核对");
    }
    let uncertain = download_url.is_none();
    Ok(UploadResult {
        detail_url,
        download_url,
        message,
        duplicate: false,
        uncertain,
        candidate: false,
        body: receipt.body,
        final_url: receipt.detail_url.unwrap_or_default(),
    })
}

/// 判重：用接口检索按标题+大小找已有条目。找不到返回 None；接口故障返回 Err，
/// 由调用方决定是继续发布还是转人工（当前策略：记录并继续，让接口 409 兜底）。
pub(super) fn find_duplicate(
    cfg: &Config,
    target: &NexusPhp,
    info: &super::ReleaseInfo,
    expected_size: Option<i64>,
    log: &mut dyn FnMut(&str),
) -> Result<Option<(String, String)>> {
    let client = PeergoClient::from_config(cfg, &target.site_id)?;
    let expected_title = title_for_site(info, &target.site_id);
    let items = client.search(&expected_title, 50)?;
    let hit = pick_search_hit(&items, &expected_title, expected_size);
    if let Some(item) = &hit {
        log(&format!(
            "肉丝接口判重命中：{}（{} 字节）→ {}",
            item.name,
            item.size_bytes.unwrap_or_default(),
            client.detail_url_for(&item.id)
        ));
    }
    Ok(hit.map(|item| {
        let detail = client.detail_url_for(&item.id);
        (detail, item.name.clone())
    }))
}

/// 发后定位：回包没有 id 时按发布名+总大小检索，并下载站点种。
pub(super) fn locate_posted(
    cfg: &Config,
    target: &NexusPhp,
    info: &super::ReleaseInfo,
    expected_size: Option<i64>,
    log: &mut dyn FnMut(&str),
) -> Option<(String, Vec<u8>)> {
    let client = PeergoClient::from_config(cfg, &target.site_id).ok()?;
    let expected_title = title_for_site(info, &target.site_id);
    let items = match client.search(&expected_title, 50) {
        Ok(items) => items,
        Err(error) => {
            log(&format!("肉丝接口发后定位检索失败（{error:#}）"));
            return None;
        }
    };
    let item = pick_search_hit(&items, &expected_title, expected_size)?;
    let detail = client.detail_url_for(&item.id);
    match client.download_by_detail(&detail) {
        Ok(data) => {
            log(&format!("肉丝接口发后定位命中：{detail}（{}）", item.name));
            Some((detail, data))
        }
        Err(error) => {
            log(&format!(
                "肉丝接口发后定位命中但下载失败（{error:#}）：{detail}"
            ));
            None
        }
    }
}

/// 详情页对应的接口下载地址；详情页是 SPA 外壳，不能抓 HTML 里的 download.php。
pub(super) fn download_url_for_detail(cfg: &Config, site_id: &str, detail: &str) -> Result<String> {
    let client = PeergoClient::from_config(cfg, site_id)?;
    let id = detail_id(detail).with_context(|| format!("肉丝详情页里没有种子 id：{detail}"))?;
    Ok(format!(
        "{}/api/v1/torrents/{id}/download",
        client.base_url()
    ))
}

/// 按详情页地址下载站点种；判重复核和发后补位共用。
pub(crate) fn download_for_detail(cfg: &Config, site_id: &str, detail: &str) -> Result<Vec<u8>> {
    PeergoClient::from_config(cfg, site_id)?.download_by_detail(detail)
}

/// 发后自检：肉丝详情页是 SPA，HTML 自检没有意义；改为看接口状态。
/// 返回给日志的说明；接口读不到时只提示，不推翻发布结论。
pub(super) fn verify_posted_state(cfg: &Config, site_id: &str, detail: &str) -> Option<String> {
    let client = PeergoClient::from_config(cfg, site_id).ok()?;
    posted_state_note(&client, detail)
}

/// 发后自检的接口状态说明。走 `torrent_info` 而不是旧的 `torrent_state`：
/// 详情接口 404 是「站上还没有这条种子」（发布可能还没生效），要单独说清，
/// 不能和超时、断连这类“读不到”混成同一句话。
fn posted_state_note(client: &PeergoClient, detail: &str) -> Option<String> {
    let id = detail_id(detail)?;
    Some(match client.torrent_info(&id) {
        Ok(Some(info)) => format!("肉丝接口状态：{}", info.state),
        Ok(None) => {
            "肉丝接口上找不到这条种子（详情接口 HTTP 404）：发布可能还没生效或已被删除，稍后回访再核对"
                .to_string()
        }
        Err(error) => format!("肉丝接口状态读不到：{error:#}"),
    })
}

/// 审核回访用：把接口 `state` 翻译成回访能识别的审核标记。
/// SPA 详情页是前端壳，不能像 NexusPHP 那样从 HTML 找“未审/通过”。
pub(crate) fn review_mark(
    cfg: &Config,
    site_id: &str,
    detail: &str,
) -> Result<Option<(ReviewMark, String)>> {
    let client = PeergoClient::from_config(cfg, site_id)?;
    review_mark_with_client(&client, detail)
}

/// 审核回访的实际读取：详情接口 404 必须落成 `NoSuchTorrent`（回访据此记
/// “站上已找不到”）；若把 404 当普通接口错误，会让 404 一直被当成
/// “打不开”，格子停在原状态。
fn review_mark_with_client(
    client: &PeergoClient,
    detail: &str,
) -> Result<Option<(ReviewMark, String)>> {
    let id = detail_id(detail).with_context(|| format!("肉丝详情页里没有种子 id：{detail}"))?;
    let Some(info) = client.torrent_info(&id)? else {
        return Err(anyhow::Error::new(NoSuchTorrent {
            detail_url: detail.to_string(),
            what: "详情接口返回 HTTP 404".to_string(),
        }));
    };
    review_mark_for_state(&info.state, detail)
}

/// 做种核验用：详情页内容从接口读，不抓 SPA 外壳。
/// 返回的 `TorrentPage` 只填接口能确认的字段；认不出的字段保持 None。
pub(crate) fn seeding_page(cfg: &Config, site_id: &str, detail: &str) -> Result<SeedingPage> {
    let client = PeergoClient::from_config(cfg, site_id)?;
    let id = detail_id(detail).with_context(|| format!("肉丝详情页里没有种子 id：{detail}"))?;
    seeding_page_for_id(&client, detail, &id)
}

/// 缺详情 URL 的做种核验找回：按名称+大小检索，下载站点种核对 hash 后才认。
/// 复用同一个客户端，避免搜索、下载、详情各读一次会话。
pub(crate) fn recover_seeding_url(
    cfg: &Config,
    site_id: &str,
    name: &str,
    total_size: i64,
    expected_hash: &str,
    log: &mut dyn FnMut(&str),
) -> Result<Option<RecoveredSeeding>> {
    let client = PeergoClient::from_config(cfg, site_id)?;
    let items = client.search(name, 50)?;
    log(&format!("肉丝接口找回检索：{} 条（{name}）", items.len()));
    let Some(item) = pick_search_hit(&items, name, Some(total_size)) else {
        log(&format!(
            "肉丝接口找回没有同名同大小的命中（{name}，{total_size} 字节）"
        ));
        return Ok(None);
    };
    let detail = client.detail_url_for(&item.id);
    log(&format!(
        "肉丝接口找回命中：{}（{} 字节）→ {detail}",
        item.name,
        item.size_bytes.unwrap_or_default()
    ));
    let data = client.download_by_detail(&detail)?;
    if crate::bencode::info_hash_v1(&data).as_deref() != Some(expected_hash) {
        log(&format!(
            "肉丝接口找回命中但 info hash 不一致，不能写账本（{name} → {detail}）"
        ));
        return Ok(None);
    }
    let (page, review) = seeding_page_for_id(&client, &detail, &item.id)?;
    Ok(Some((detail, page, review)))
}

fn seeding_page_for_id(client: &PeergoClient, detail: &str, id: &str) -> Result<SeedingPage> {
    let Some(info) = client.torrent_info(id)? else {
        return Err(anyhow::Error::new(NoSuchTorrent {
            detail_url: detail.to_string(),
            what: "详情接口返回 HTTP 404".to_string(),
        }));
    };
    let review = review_mark_for_state(&info.state, detail)?;
    Ok((seeding_page_from_info(client, id, info), review))
}

fn seeding_page_from_info(client: &PeergoClient, id: &str, info: TorrentInfo) -> TorrentPage {
    torrent_page_from_info(client.base_url(), id, &client.session().username, info)
}

fn torrent_page_from_info(
    base_url: &str,
    id: &str,
    current_name: &str,
    info: TorrentInfo,
) -> TorrentPage {
    TorrentPage {
        name: info.name,
        download_url: format!("{base_url}/api/v1/torrents/{id}/download"),
        size_bytes: info.size_bytes,
        size_slack_bytes: None,
        uploader_uid: None,
        uploader_name: info.uploader_name,
        current_uid: None,
        current_name: (!current_name.is_empty()).then(|| current_name.to_string()),
    }
}

/// 做种核验用：同伴表从接口读，按会话用户名判断当前账号在不在做种。
pub(crate) fn seeding_peerlist(
    cfg: &Config,
    site_id: &str,
    detail: &str,
) -> Result<PeerListSummary> {
    let client = PeergoClient::from_config(cfg, site_id)?;
    let id = detail_id(detail).with_context(|| format!("肉丝详情页里没有种子 id：{detail}"))?;
    let self_name = client.session().username.clone();
    let summary = client.peer_summary(&id, &self_name)?;
    Ok(PeerListSummary {
        seeders: summary.seeders,
        leechers: summary.leechers,
        self_seeding: summary.self_seeding,
    })
}

fn review_mark_for_state(state: &str, detail: &str) -> Result<SeedingReview> {
    let why = format!("肉丝接口 state={state}");
    match state {
        "pending_review" | "pending" => Ok(Some((ReviewMark::Pending, why))),
        "published" | "approved" => Ok(Some((ReviewMark::Approved, why))),
        "rejected" | "review_rejected" | "denied" => Ok(Some((ReviewMark::Rejected, why))),
        "deleted" | "removed" | "gone" => Err(anyhow::Error::new(NoSuchTorrent {
            detail_url: detail.to_string(),
            what: why,
        })),
        other => bail!("肉丝接口返回未知审核状态 {other}：{detail}"),
    }
}

fn field_value(prep: &PreparedUpload, name: &str) -> String {
    prep.fields
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.clone())
        .unwrap_or_default()
}

fn choose_category(
    categories: &[crate::sites::peergo::Category],
    info: &super::ReleaseInfo,
    notes: &mut Vec<String>,
) -> Result<crate::sites::peergo::Category> {
    // 正文里可能顺口提“纪录片/综艺”，只看标题、副标题和简介前 1000 字，降低误判。
    let hay = format!(
        "{} {} {}",
        info.name,
        info.subtitle,
        info.descr.chars().take(1000).collect::<String>()
    );
    let wanted = if contains_any(&hay, &["纪录片", "紀錄片", "documentary"]) {
        "documentary"
    } else if contains_any(&hay, &["综艺", "真人秀", "脱口秀", "选秀"]) {
        "variety"
    } else if super::season_range(&info.name).is_some()
        || (info.name.contains('全') && info.name.contains('集'))
    {
        "tv"
    } else {
        "movies"
    };
    if let Some(category) = categories.iter().find(|category| category.id == wanted) {
        notes.push(format!(
            "分类按标题/简介推断为 {}（{}）",
            category.name, category.id
        ));
        return Ok(category.clone());
    }
    let fallback = categories
        .iter()
        .find(|category| category.id == "movies")
        .or_else(|| categories.first())
        .with_context(|| "肉丝接口没有返回任何分类")?;
    notes.push(format!(
        "推断分类 {wanted} 不在肉丝分类里，退回 {}（{}）",
        fallback.name, fallback.id
    ));
    Ok(fallback.clone())
}

fn infer_facets(
    facets: &[Facet],
    info: &super::ReleaseInfo,
) -> Result<(FacetSelection, Vec<String>)> {
    let mut selected: FacetSelection = BTreeMap::new();
    let mut notes = Vec::new();
    for facet in facets.iter().filter(|facet| facet.required) {
        let values = match facet.id.as_str() {
            FACET_GENRE => choose_genre(facet, info, &mut notes)?,
            FACET_REGION => choose_region(facet, info, &mut notes)?,
            FACET_RESOLUTION => choose_resolution(facet, info, &mut notes)?,
            other => bail!("肉丝分类必填字段 {other} 还没有自动推导规则，不能自动发种"),
        };
        selected.insert(facet.id.clone(), values);
    }
    infer_source_requirement(facets, info, &mut selected, &mut notes);
    Ok((selected, notes))
}

/// 肉丝把「来源 / 发布类型」做成二选一的 `requirement_group=source`：两个字段
/// 各自 `required=false`，但整组必须选一个，前端会在提交前拦。接口同样会回
/// HTTP 400 `invalid_torrent_submission`，所以这里按标题/简介补一个。
fn infer_source_requirement(
    facets: &[Facet],
    info: &super::ReleaseInfo,
    selected: &mut FacetSelection,
    notes: &mut Vec<String>,
) {
    if selected.contains_key("source-medium") || selected.contains_key("release-type") {
        return;
    }
    let hay = format!(
        "{} {} {}",
        info.name,
        info.subtitle,
        info.descr.chars().take(800).collect::<String>()
    )
    .to_ascii_lowercase();
    let wants_uhd = hay.contains("2160p")
        || hay.contains("4k")
        || hay.contains("uhd")
        || hay.contains("3840x2160");
    let bluray = hay.contains("blu-ray")
        || hay.contains("bluray")
        || hay.contains("bdrip")
        || hay.contains("remux")
        || hay.contains("原盘")
        || hay.contains("bdmv");
    let (facet_id, option_keys): (&str, &[&str]) =
        if hay.contains("web-dl") || hay.contains("webrip") {
            ("release-type", &["web-dl"])
        } else if hay.contains("hdtv") {
            ("release-type", &["hdtv"])
        } else if hay.contains("dvdrip") {
            ("release-type", &["dvdrip"])
        } else if hay.contains("cam") {
            ("release-type", &["cam"])
        } else if bluray {
            (
                "source-medium",
                if wants_uhd {
                    &["uhd-blu-ray", "blu-ray", "other"]
                } else {
                    &["blu-ray", "other"]
                },
            )
        } else {
            ("source-medium", &["other"])
        };
    let Some(facet) = facets.iter().find(|facet| facet.id == facet_id) else {
        return;
    };
    let picked = option_keys
        .iter()
        .find(|key| facet.options.iter().any(|option| option.id == **key));
    let Some(picked) = picked else {
        return;
    };
    selected.insert(facet.id.clone(), vec![picked.to_string()]);
    let label = facet
        .options
        .iter()
        .find(|option| option.id == *picked)
        .map(|option| option.name.as_str())
        .unwrap_or(picked);
    notes.push(format!(
        "接口必选组「来源」按标题/简介推断为 {}={label}",
        facet.name
    ));
}

fn choose_genre(
    facet: &Facet,
    info: &super::ReleaseInfo,
    notes: &mut Vec<String>,
) -> Result<Vec<String>> {
    let keys: Vec<&str> = facet
        .options
        .iter()
        .map(|option| option.id.as_str())
        .collect();
    let mut picked: Vec<String> = Vec::new();
    // 豆瓣简介里的「◎类　　别　剧情 / 科幻」比标题可靠：只扫带分类字样的行。
    for line in info.descr.lines() {
        let compact: String = line
            .chars()
            .filter(|ch| !ch.is_whitespace() && *ch != '　')
            .collect();
        let is_type_line = compact.contains("类型")
            || compact.contains("類別")
            || compact.contains("类别")
            || (compact.trim_start_matches('◎').starts_with('类') && compact.contains('别'));
        if !is_type_line {
            continue;
        }
        for key in &keys {
            if compact.contains(key) && !picked.iter().any(|value| value == key) {
                picked.push((*key).to_string());
            }
        }
        if !picked.is_empty() {
            break;
        }
    }
    if picked.is_empty() {
        for key in &keys {
            if info.name.contains(key) && !picked.iter().any(|value| value == key) {
                picked.push((*key).to_string());
            }
        }
    }
    if picked.is_empty() {
        for fallback in ["剧情", "其它"] {
            if let Some(key) = keys.iter().find(|key| **key == fallback) {
                picked.push((*key).to_string());
                notes.push(format!(
                    "类型按简介/标题都推断不出，先用「{fallback}」；有准确类型请在站点上改"
                ));
                break;
            }
        }
    }
    if picked.is_empty() {
        if let Some(first) = keys.first() {
            picked.push((*first).to_string());
            notes.push(format!("类型推断不出，先用接口第一个选项「{first}」"));
        }
    }
    if !facet.multiple {
        picked.truncate(1);
    } else {
        picked.truncate(3);
    }
    if picked.is_empty() {
        bail!("肉丝类型字段没有可选项，不能自动发种");
    }
    Ok(picked)
}

fn production_region(descr: &str) -> Option<&'static str> {
    // 豆瓣/IMDb 简介的「◎产　　地　英国」「制片国家/地区: 英国」是明确字段，
    // 比扫正文里的国家词可靠；只看前 80 行，避免把剧情里的地名当制片地区。
    for line in descr.lines().take(80) {
        let compact: String = line.chars().filter(|ch| !ch.is_whitespace()).collect();
        let is_region_line = compact.contains("制片国家")
            || compact.contains("制片地区")
            || compact.contains("国家/地区")
            || compact.contains("产地");
        if !is_region_line {
            continue;
        }
        if let Some(key) = detect_region_key(&compact) {
            return Some(key);
        }
    }
    None
}

fn choose_region(
    facet: &Facet,
    info: &super::ReleaseInfo,
    notes: &mut Vec<String>,
) -> Result<Vec<String>> {
    let hay = format!(
        "{}\n{}\n{}",
        info.name,
        info.subtitle,
        info.descr.chars().take(2000).collect::<String>()
    );
    let wanted = production_region(&info.descr)
        .or_else(|| detect_region_key(&hay))
        .unwrap_or("other");
    let pick = facet
        .options
        .iter()
        .find(|option| option.id == wanted)
        .or_else(|| facet.options.iter().find(|option| option.id == "other"))
        .or_else(|| facet.options.first())
        .with_context(|| "肉丝地区字段没有可选项")?;
    if pick.id != wanted {
        notes.push(format!(
            "地区推断为 {wanted}，接口没有这个选项，改用「{}」",
            pick.name
        ));
    } else if wanted == "other" {
        notes.push("地区没认出，先选「其他」；有准确地区请在站点上改".to_string());
    }
    Ok(vec![pick.id.clone()])
}

fn resolution_key(hay: &str) -> Option<&'static str> {
    let hay = hay.to_ascii_lowercase();
    if hay.contains("2160p")
        || hay.contains("4k")
        || hay.contains("uhd")
        || (hay.contains("3840") && hay.contains("2160"))
    {
        Some("2160p")
    } else if hay.contains("1080i") {
        Some("1080i")
    } else if hay.contains("1080p") || (hay.contains("1920") && hay.contains("1080")) {
        Some("1080p")
    } else if hay.contains("720p") {
        Some("720p")
    } else if hay.contains("576p") || hay.contains("480p") || hay.contains("dvdrip") {
        Some("sd")
    } else {
        None
    }
}

fn choose_resolution(
    facet: &Facet,
    info: &super::ReleaseInfo,
    notes: &mut Vec<String>,
) -> Result<Vec<String>> {
    // 标题里的分辨率是发布者明确写的，优先于 MediaInfo：MediaInfo 里可能同时出现
    // 原片 4K 修复、缩放前的分辨率等字样，不能反客为主。
    let wanted = resolution_key(&info.name)
        .or_else(|| resolution_key(&info.mediainfo))
        .unwrap_or("other");
    let pick = facet
        .options
        .iter()
        .find(|option| option.id == wanted)
        .or_else(|| facet.options.iter().find(|option| option.id == "other"))
        .or_else(|| facet.options.first())
        .with_context(|| "肉丝分辨率字段没有可选项")?;
    if pick.id != wanted {
        notes.push(format!(
            "分辨率推断为 {wanted}，接口没有这个选项，改用「{}」",
            pick.name
        ));
    } else if wanted == "other" {
        notes.push("分辨率没认出，先选「其他」；有准确分辨率请在站点上改".to_string());
    }
    Ok(vec![pick.id.clone()])
}

fn detect_region_key(hay: &str) -> Option<&'static str> {
    // 顺序从具体到宽泛；「大陆」必须排在「美国」前，避免「中国内地」被误判。
    const MAP: &[(&[&str], &str)] = &[
        (
            &["中国大陆", "大陆", "内地", "国产", "中国"],
            "mainland-china",
        ),
        (&["香港", "港剧", "港片"], "hong-kong"),
        (&["台湾", "台剧", "台片"], "taiwan"),
        (&["日本", "日剧", "日影", "日漫"], "japan"),
        (&["韩国", "韩剧", "韩影"], "south-korea"),
        (&["美国", "美剧", "美影"], "usa"),
        (&["英国", "英剧"], "uk"),
        (&["法国", "法剧"], "france"),
        (&["德国", "德剧"], "germany"),
        (&["意大利"], "italy"),
        (&["西班牙"], "spain"),
        (&["俄罗斯", "俄国"], "russia"),
        (&["新西兰"], "new-zealand"),
        (&["加拿大"], "canada"),
        (&["印度"], "india"),
        (&["泰国", "泰剧"], "thailand"),
        (&["澳大利亚", "澳洲"], "australia"),
    ];
    MAP.iter()
        .find(|(clues, _)| clues.iter().any(|clue| hay.contains(clue)))
        .map(|(_, key)| *key)
}

fn contains_any(hay: &str, needles: &[&str]) -> bool {
    let lower = hay.to_ascii_lowercase();
    needles
        .iter()
        .any(|needle| lower.contains(&needle.to_ascii_lowercase()))
}

fn pick_search_hit<'a>(
    items: &'a [SearchItem],
    expected_title: &str,
    expected_size: Option<i64>,
) -> Option<&'a SearchItem> {
    items.iter().find(|item| {
        let title_ok = search_names_match(&item.name, expected_title, true);
        let size_ok = match (item.size_bytes, expected_size) {
            (Some(actual), Some(expected)) => sizes_close_with_slack(actual, expected, Some(0)),
            _ => true,
        };
        title_ok && size_ok
    })
}

fn screenshot_urls(description: &str) -> Vec<String> {
    let mut urls: Vec<String> = Vec::new();
    for url in form::image_urls_from_descr(description) {
        if !urls.iter().any(|seen| seen == &url) {
            urls.push(url);
        }
    }
    urls
}

/// 接口没有独立的封面字段，`screenshots` 数组的第一张就是封面。
/// 因此简介第一张图必须保留在数组第一位，不能像旧逻辑那样当“封面”删掉；
/// 只有超过 6 张时才截断，否则会丢封面或把截图数量算少。
fn select_screenshots(mut urls: Vec<String>) -> (Vec<String>, Vec<String>) {
    let mut notes = Vec::new();
    if urls.len() > 6 {
        notes.push(format!(
            "简介有 {} 张候选截图，接口最多 6 张，取前 6 张",
            urls.len()
        ));
        urls.truncate(6);
    }
    (urls, notes)
}

fn torrent_file_name(name: &str) -> String {
    let mut stem = name
        .chars()
        .map(|ch| {
            if matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                '_'
            } else {
                ch
            }
        })
        .take(120)
        .collect::<String>();
    stem = stem.trim().trim_end_matches('.').trim_end().to_string();
    if stem.is_empty() {
        stem = "upload".to_string();
    }
    // Windows 把 CON、PRN、AUX、NUL、COM1–9、LPT1–9 当成设备名，
    // 即使带扩展名也拒绝写入；首段命中时加下划线前缀。
    let first = stem
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    if WINDOWS_RESERVED_NAMES.contains(&first.as_str()) {
        stem = format!("_{stem}");
    }
    format!("{stem}.torrent")
}

const WINDOWS_RESERVED_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

fn spa_work_dir(dump_dir: Option<&Path>, filename: &str) -> PathBuf {
    static NEXT_WORK_DIR: AtomicU64 = AtomicU64::new(0);
    let root = dump_dir
        .map(Path::to_path_buf)
        .unwrap_or_else(std::env::temp_dir);
    let stem = Path::new(filename)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("upload")
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_'))
        .take(40)
        .collect::<String>();
    let sequence = NEXT_WORK_DIR.fetch_add(1, Ordering::Relaxed);
    root.join("spa-uploads").join(format!(
        "{}-{}-{}-{}",
        if stem.is_empty() { "upload" } else { &stem },
        now_unix(),
        std::process::id(),
        sequence
    ))
}

fn image_suffix(url: &str, mime: &str) -> &'static str {
    // 已经按文件头识别过 MIME，优先用它；URL 后缀只作兜底。
    match mime.to_ascii_lowercase().as_str() {
        "image/jpeg" => return "jpg",
        "image/png" => return "png",
        "image/webp" => return "webp",
        "image/gif" => return "gif",
        _ => {}
    }
    let path = url::Url::parse(url)
        .ok()
        .map(|parsed| parsed.path().to_ascii_lowercase())
        .unwrap_or_default();
    for (suffix, value) in [
        (".jpg", "jpg"),
        (".jpeg", "jpeg"),
        (".png", "png"),
        (".webp", "webp"),
        (".gif", "gif"),
    ] {
        if path.ends_with(suffix) {
            return value;
        }
    }
    "jpg"
}

/// 从字段里找 `tt` + 5–13 位数字。不能只找第一个 `tt`：
/// 完整 IMDb URL 的 `https` 里也有 `tt`，必须先跳过再继续找。
fn imdb_id(value: &str) -> Option<String> {
    let lower = value.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut i = 0;
    while i + 2 < bytes.len() {
        if bytes[i] == b't' && bytes[i + 1] == b't' {
            let mut j = i + 2;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            let digits = j - (i + 2);
            if (5..=13).contains(&digits) {
                return Some(lower[i..j].to_string());
            }
            i = if digits > 0 { j } else { i + 2 };
        } else {
            i += 1;
        }
    }
    None
}

fn external_id(prep: &PreparedUpload, names: &[&str], imdb: bool) -> Option<String> {
    for name in names {
        let value = field_value(prep, name);
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        if imdb {
            if let Some(id) = imdb_id(value) {
                return Some(id);
            }
        } else {
            let id: String = value
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or("")
                .chars()
                .filter(|ch| ch.is_ascii_digit())
                .collect();
            if !id.is_empty() {
                return Some(id);
            }
        }
    }
    None
}

fn looks_like_duplicate(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    (message.contains("HTTP 400") || message.contains("HTTP 409") || message.contains("HTTP 422"))
        && (lower.contains("exist")
            || message.contains("已存在")
            || message.contains("重复")
            || lower.contains("duplicate"))
}

/// 从 `接口拒绝（HTTP 400）：…` 这类错误串里取出状态码；网络错误没有状态码。
fn http_status_from_message(message: &str) -> Option<u16> {
    let rest = message.split("HTTP ").nth(1)?;
    let digits: String = rest.chars().take_while(|ch| ch.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// 公开给测试的推断结果，避免测试为了一个纯函数构造整份配置。
#[cfg(test)]
pub(super) fn infer_for_test(
    facets: &[Facet],
    info: &super::ReleaseInfo,
) -> Result<BTreeMap<String, Vec<String>>> {
    Ok(infer_facets(facets, info)?.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sites::peergo::FacetOption;

    fn facet(id: &str, multiple: bool, options: &[&str]) -> Facet {
        Facet {
            id: id.into(),
            name: id.into(),
            required: true,
            multiple,
            options: options
                .iter()
                .map(|option| FacetOption {
                    id: (*option).into(),
                    name: (*option).into(),
                })
                .collect(),
        }
    }

    fn info(name: &str, subtitle: &str, descr: &str) -> super::super::ReleaseInfo {
        super::super::ReleaseInfo {
            name: name.into(),
            subtitle: subtitle.into(),
            descr: descr.into(),
            ..Default::default()
        }
    }

    #[test]
    fn torrent_page_from_info_builds_api_download_and_current_user() {
        let info = TorrentInfo {
            id: "10571".to_string(),
            name: "Bitter Moon 1992 1080p ESP Blu-ray AVC DTS-HD MA 2.0".to_string(),
            size_bytes: Some(40338327962),
            state: "published".to_string(),
            uploader_name: Some("Schalkiii".to_string()),
        };
        let page = torrent_page_from_info("https://rousi.pro", "10571", "Schalkiii", info);
        assert_eq!(
            page.name,
            "Bitter Moon 1992 1080p ESP Blu-ray AVC DTS-HD MA 2.0"
        );
        assert_eq!(
            page.download_url,
            "https://rousi.pro/api/v1/torrents/10571/download"
        );
        assert_eq!(page.size_bytes, Some(40338327962));
        assert_eq!(page.current_name.as_deref(), Some("Schalkiii"));
        assert_eq!(page.uploader_name.as_deref(), Some("Schalkiii"));

        let info = TorrentInfo {
            id: "2".to_string(),
            name: "Another".to_string(),
            size_bytes: None,
            state: "pending".to_string(),
            uploader_name: None,
        };
        let page = torrent_page_from_info("https://rousi.pro", "2", "", info);
        assert!(page.current_name.is_none());
    }

    #[test]
    fn recovery_detail_404_maps_to_no_such_torrent() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::thread;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let mut request_lines = Vec::new();
            for (status, body) in [
                (
                    200,
                    r#"{"csrf_token":"csrf-test","user":{"username":"tester"}}"#,
                ),
                (404, r#"{"error":"not found"}"#),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0u8; 4096];
                let n = stream.read(&mut request).unwrap();
                request_lines.push(
                    String::from_utf8_lossy(&request[..n])
                        .lines()
                        .next()
                        .unwrap_or_default()
                        .to_string(),
                );
                let response = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).unwrap();
            }
            request_lines
        });

        let client =
            PeergoClient::new(&format!("http://{addr}"), None, "bsend-test", None).unwrap();
        let error =
            seeding_page_for_id(&client, "https://rousi.pro/torrents/404", "404").unwrap_err();
        assert!(error.downcast_ref::<NoSuchTorrent>().is_some());
        let request_lines = handle.join().unwrap();
        assert_eq!(
            request_lines,
            [
                "GET /api/v1/session HTTP/1.1",
                "GET /api/v1/torrents/404 HTTP/1.1"
            ]
        );
    }

    #[test]
    fn review_404_maps_to_no_such_torrent() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::thread;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let mut request_lines = Vec::new();
            for (status, body) in [
                (
                    200,
                    r#"{"csrf_token":"csrf-test","user":{"username":"tester"}}"#,
                ),
                (
                    404,
                    r#"{"error":"该种子不存在、尚未发布或已经停止公开访问"}"#,
                ),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0u8; 4096];
                let n = stream.read(&mut request).unwrap();
                request_lines.push(
                    String::from_utf8_lossy(&request[..n])
                        .lines()
                        .next()
                        .unwrap_or_default()
                        .to_string(),
                );
                let response = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).unwrap();
            }
            request_lines
        });

        let client =
            PeergoClient::new(&format!("http://{addr}"), None, "bsend-test", None).unwrap();
        let error =
            review_mark_with_client(&client, "https://rousi.pro/torrents/10674").unwrap_err();
        assert!(
            error.downcast_ref::<NoSuchTorrent>().is_some(),
            "回访 404 必须归到站上已找不到：{error:#}"
        );
        let request_lines = handle.join().unwrap();
        assert_eq!(
            request_lines,
            [
                "GET /api/v1/session HTTP/1.1",
                "GET /api/v1/torrents/10674 HTTP/1.1"
            ]
        );
    }

    #[test]
    fn posted_state_note_reports_404_as_missing_and_reads_state() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::thread;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            for (status, body) in [
                (
                    200,
                    r#"{"csrf_token":"csrf-test","user":{"username":"tester"}}"#,
                ),
                (
                    404,
                    r#"{"error":"该种子不存在、尚未发布或已经停止公开访问"}"#,
                ),
                (
                    200,
                    r#"{"id":10674,"title":"Bitter Moon","state":"approved"}"#,
                ),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0u8; 4096];
                let _ = stream.read(&mut request).unwrap();
                let response = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).unwrap();
            }
        });

        let client =
            PeergoClient::new(&format!("http://{addr}"), None, "bsend-test", None).unwrap();
        let missing = posted_state_note(&client, "https://rousi.pro/torrents/10674").unwrap();
        assert!(missing.contains("HTTP 404"), "{missing}");
        assert!(missing.contains("找不到"), "{missing}");
        assert!(missing.contains("稍后回访再核对"), "{missing}");

        let present = posted_state_note(&client, "https://rousi.pro/torrents/10674").unwrap();
        assert_eq!(present, "肉丝接口状态：approved");
        assert!(
            posted_state_note(&client, "https://rousi.pro/").is_none(),
            "详情页里没有种子 id 时不查接口"
        );
        handle.join().unwrap();
    }

    #[test]
    fn detail_200_parse_failure_is_not_no_such_torrent() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::thread;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            for (status, body) in [
                (
                    200,
                    r#"{"csrf_token":"csrf-test","user":{"username":"tester"}}"#,
                ),
                (200, r#"{}"#),
                (
                    200,
                    r#"{"csrf_token":"csrf-test","user":{"username":"tester"}}"#,
                ),
                (200, r#"{"id":"1","title":""}"#),
            ] {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0u8; 4096];
                let _ = stream.read(&mut request).unwrap();
                let response = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).unwrap();
            }
        });

        for (detail, id) in [
            ("https://rousi.pro/torrents/empty", "empty"),
            ("https://rousi.pro/torrents/no-title", "no-title"),
        ] {
            let client =
                PeergoClient::new(&format!("http://{addr}"), None, "bsend-test", None).unwrap();
            let error = seeding_page_for_id(&client, detail, id).unwrap_err();
            assert!(
                error.downcast_ref::<NoSuchTorrent>().is_none(),
                "解析失败不能当成 404：{error:#}"
            );
            assert!(format!("{error:#}").contains("缺少 id 或标题"), "{error:#}");
        }
        handle.join().unwrap();
    }

    #[test]
    fn peergo_state_maps_to_review_marks_and_missing() {
        let pending = review_mark_for_state("pending", "https://rousi.pro/torrents/1")
            .unwrap()
            .unwrap();
        assert_eq!(pending.0, ReviewMark::Pending);
        let published = review_mark_for_state("published", "https://rousi.pro/torrents/1")
            .unwrap()
            .unwrap();
        assert_eq!(published.0, ReviewMark::Approved);
        let rejected = review_mark_for_state("rejected", "https://rousi.pro/torrents/1")
            .unwrap()
            .unwrap();
        assert_eq!(rejected.0, ReviewMark::Rejected);
        let missing = review_mark_for_state("deleted", "https://rousi.pro/torrents/1").unwrap_err();
        assert!(missing.downcast_ref::<NoSuchTorrent>().is_some());
        assert!(review_mark_for_state("unknown", "https://rousi.pro/torrents/1").is_err());
    }

    #[test]
    fn duplicate_error_is_recognized_but_auth_error_is_not() {
        assert!(looks_like_duplicate(
            "接口拒绝（HTTP 409）：torrent already exists"
        ));
        assert!(looks_like_duplicate("接口拒绝（HTTP 400）：种子已存在"));
        assert!(looks_like_duplicate(
            "接口拒绝（HTTP 422）：duplicate torrent"
        ));
        assert!(!looks_like_duplicate("接口拒绝（HTTP 401）：请先登录"));
        assert!(!looks_like_duplicate(
            "接口拒绝（HTTP 500）：torrent already exists"
        ));
    }

    #[test]
    fn http_status_is_read_only_when_present() {
        assert_eq!(
            http_status_from_message("接口拒绝（HTTP 400）：invalid_torrent_submission"),
            Some(400)
        );
        assert_eq!(
            http_status_from_message("接口拒绝（HTTP 503）：服务暂不可用"),
            Some(503)
        );
        assert_eq!(http_status_from_message("提交接口没通：连接超时"), None);
    }

    #[test]
    fn category_ignores_documentary_word_deep_in_body() {
        let categories = vec![
            crate::sites::peergo::Category {
                id: "movies".into(),
                name: "电影".into(),
            },
            crate::sites::peergo::Category {
                id: "documentary".into(),
                name: "纪录片".into(),
            },
        ];
        let mut descr = "剧情".repeat(1200);
        descr.push_str("纪录片");
        let mut notes = Vec::new();
        let picked = choose_category(
            &categories,
            &info("Demo.2024.1080p", "", &descr),
            &mut notes,
        )
        .unwrap();
        assert_eq!(picked.id, "movies");
    }

    #[test]
    fn genre_reads_douban_type_line() {
        let facets = vec![facet(FACET_GENRE, true, &["剧情", "科幻", "动作"])];
        let got = infer_for_test(
            &facets,
            &info(
                "Demo.2026",
                "",
                "◎类　　别　科幻 / 动作\n◎简　　介 剧情简介",
            ),
        )
        .unwrap();
        assert_eq!(got[FACET_GENRE], vec!["科幻", "动作"]);
    }

    #[test]
    fn region_prefers_specific_country_over_usa_group() {
        let facets = vec![facet(
            FACET_REGION,
            false,
            &["mainland-china", "usa", "uk", "other"],
        )];
        let got = infer_for_test(&facets, &info("Demo", "英国电影", "◎制片国家 英国")).unwrap();
        assert_eq!(got[FACET_REGION], vec!["uk"]);
    }

    #[test]
    fn source_requirement_group_fills_bluray_or_webdl() {
        let facets = vec![
            Facet {
                id: "source-medium".into(),
                name: "来源".into(),
                required: false,
                multiple: false,
                options: ["blu-ray", "uhd-blu-ray", "other"]
                    .iter()
                    .map(|key| FacetOption {
                        id: (*key).into(),
                        name: (*key).into(),
                    })
                    .collect(),
            },
            Facet {
                id: "release-type".into(),
                name: "发布类型".into(),
                required: false,
                multiple: false,
                options: ["web-dl", "hdtv", "dvdrip", "cam"]
                    .iter()
                    .map(|key| FacetOption {
                        id: (*key).into(),
                        name: (*key).into(),
                    })
                    .collect(),
            },
        ];
        let bluray = infer_for_test(&facets, &info("Demo.1080p.BluRay.AVC", "", "")).unwrap();
        assert_eq!(bluray["source-medium"], vec!["blu-ray"]);
        let web = infer_for_test(&facets, &info("Demo.1080p.WEB-DL.H264", "", "")).unwrap();
        assert_eq!(web["release-type"], vec!["web-dl"]);
        let other = infer_for_test(&facets, &info("Demo.2026", "", "")).unwrap();
        assert_eq!(other["source-medium"], vec!["other"]);
    }

    #[test]
    fn resolution_falls_back_to_other() {
        let facets = vec![facet(FACET_RESOLUTION, false, &["1080p", "other"])];
        let got = infer_for_test(&facets, &info("Demo", "", "")).unwrap();
        assert_eq!(got[FACET_RESOLUTION], vec!["other"]);
    }

    #[test]
    fn resolution_prefers_title_over_mediainfo() {
        let facets = vec![facet(FACET_RESOLUTION, false, &["2160p", "1080p", "other"])];
        let mut release = info("Demo.1080p.BluRay.x265", "", "");
        release.mediainfo = "Width: 3840 pixels\nHeight: 2160 pixels\n4K remaster".into();
        let got = infer_for_test(&facets, &release).unwrap();
        assert_eq!(got[FACET_RESOLUTION], vec!["1080p"]);
    }

    #[test]
    fn resolution_uses_mediainfo_when_title_has_none() {
        let facets = vec![facet(FACET_RESOLUTION, false, &["2160p", "1080p", "other"])];
        let mut release = info("Demo.BluRay.x265", "", "");
        release.mediainfo = "Width: 3840 pixels\nHeight: 2160 pixels".into();
        let got = infer_for_test(&facets, &release).unwrap();
        assert_eq!(got[FACET_RESOLUTION], vec!["2160p"]);
    }

    #[test]
    fn region_prefers_production_line_over_story_mentions() {
        let facets = vec![facet(
            FACET_REGION,
            false,
            &["mainland-china", "uk", "other"],
        )];
        let got = infer_for_test(
            &facets,
            &info(
                "Demo",
                "",
                "◎产　　地　英国\n◎简　　介 故事发生在中国上海。",
            ),
        )
        .unwrap();
        assert_eq!(got[FACET_REGION], vec!["uk"]);
    }

    #[test]
    fn screenshots_keep_cover_first_and_cap_at_six() {
        let urls = (0..8).map(|i| format!("https://img/{i}.jpg")).collect();
        let (shots, notes) = select_screenshots(urls);
        assert_eq!(shots.len(), 6);
        assert_eq!(shots[0], "https://img/0.jpg");
        assert!(notes[0].contains("最多 6 张"));
    }

    #[test]
    fn screenshots_keep_single_image_as_cover() {
        let (shots, notes) = select_screenshots(vec!["https://img/only.jpg".into()]);
        assert_eq!(shots, vec!["https://img/only.jpg"]);
        assert!(notes.is_empty());
    }

    #[test]
    fn screenshot_suffix_prefers_mime_then_url() {
        assert_eq!(image_suffix("https://img/a.PNG?x=1", "image/jpeg"), "jpg");
        assert_eq!(image_suffix("https://img/a", "image/webp"), "webp");
        assert_eq!(image_suffix("https://img/a", "text/html"), "jpg");
    }

    fn prep(fields: &[(&str, &str)]) -> PreparedUpload {
        PreparedUpload {
            action: String::new(),
            form_url: String::new(),
            fields: fields
                .iter()
                .map(|(name, value)| ((*name).into(), (*value).into()))
                .collect(),
            picked_tags: Vec::new(),
            tag_warn: None,
            select_notes: Vec::new(),
            required_gaps: Vec::new(),
            form_html: String::new(),
            poster_field: None,
            screenshot_field: None,
            spa: None,
        }
    }

    fn search_item(id: &str, name: &str, size_bytes: Option<i64>) -> SearchItem {
        SearchItem {
            id: id.into(),
            name: name.into(),
            subtitle: String::new(),
            size_bytes,
            category_id: None,
        }
    }

    #[test]
    fn search_hit_requires_matching_title_and_size() {
        let expected = "Demo.2024.1080p.BluRay.x264-GRP";
        let size = 100 * 1024 * 1024;
        let items = vec![
            search_item("wrong-title", "Other.2023.720p.WEB-DL.x264-GRP", Some(size)),
            search_item("wrong-size", expected, Some(size * 2)),
            search_item("missing-size", expected, None),
        ];
        let hit = pick_search_hit(&items, expected, Some(size)).unwrap();
        assert_eq!(hit.id, "missing-size");
        assert!(pick_search_hit(&items[..2], expected, Some(size)).is_none());
    }

    #[test]
    fn external_id_takes_first_non_empty_and_strips_url() {
        let p = prep(&[
            ("imdbid", ""),
            ("imdb_url", " tt0133093 "),
            ("douban_id", ""),
            ("douban_url", "https://movie.douban.com/subject/1292052/"),
            ("tmdb_url", "https://www.themoviedb.org/movie/603"),
        ]);
        assert_eq!(
            external_id(&p, &["imdbid", "imdb_url"], true),
            Some("tt0133093".into())
        );
        assert_eq!(
            external_id(&p, &["douban_id", "douban_url"], false),
            Some("1292052".into())
        );
        assert_eq!(
            external_id(&p, &["tmdb_id", "tmdb_url"], false),
            Some("603".into())
        );
        assert_eq!(
            external_id(
                &prep(&[("imdbid", ""), ("douban_id", "")]),
                &["imdbid"],
                true
            ),
            None
        );
        let url = prep(&[("imdb_url", "https://www.imdb.com/title/tt1234567/")]);
        assert_eq!(
            external_id(&url, &["imdb_url"], true),
            Some("tt1234567".into())
        );
        let no_id = prep(&[("imdb_url", "https://example.com/title/")]);
        assert_eq!(external_id(&no_id, &["imdb_url"], true), None);
    }

    #[test]
    fn torrent_file_name_sanitizes_truncates_and_falls_back() {
        assert_eq!(
            torrent_file_name(r#"A/B\C:D*E?F"G<H>I|J"#),
            "A_B_C_D_E_F_G_H_I_J.torrent"
        );
        assert_eq!(torrent_file_name(""), "upload.torrent");
        assert_eq!(torrent_file_name("   "), "upload.torrent");
        assert_eq!(torrent_file_name("测试.2024"), "测试.2024.torrent");
        assert_eq!(torrent_file_name("CON"), "_CON.torrent");
        assert_eq!(torrent_file_name("con.txt"), "_con.txt.torrent");
        assert_eq!(torrent_file_name("Movie."), "Movie.torrent");
        let long = "a".repeat(130);
        assert_eq!(
            torrent_file_name(&long),
            format!("{}.torrent", "a".repeat(120))
        );
    }

    #[test]
    fn spa_work_dir_sanitizes_stem_and_keeps_fallback() {
        let root = std::env::temp_dir().join("bsend-spa-work-dir-test");
        let dir = spa_work_dir(Some(&root), "Demo 2024 x?.torrent");
        assert!(dir.starts_with(root.join("spa-uploads")));
        let name = dir.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with("Demo2024x-"), "got {name}");

        let empty = spa_work_dir(Some(&root), "");
        let name = empty.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with("upload-"), "got {name}");

        let dirs: std::collections::HashSet<_> = (0..50)
            .map(|_| spa_work_dir(Some(&root), "Same.Title.torrent"))
            .collect();
        assert_eq!(dirs.len(), 50);
    }

    #[test]
    fn screenshot_urls_keeps_first_occurrence_order() {
        let descr = "[img]https://img/1.jpg[/img]\n[img]https://img/2.jpg[/img]\n[img]https://img/1.jpg[/img]";
        assert_eq!(
            screenshot_urls(descr),
            vec!["https://img/1.jpg", "https://img/2.jpg"]
        );
    }
}
