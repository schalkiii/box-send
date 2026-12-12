//! PeerGo（肉丝）JSON 上传接口。
//!
//! 肉丝的上传页是纯前端 SPA，传统 `upload.php` 抓不到表单。真正的提交入口是
//! `POST /api/v1/torrents`：multipart，带 `X-CSRF-Token` 和 `Idempotency-Key`。
//! 本模块只负责接口客户端、字段校验和 multipart 构造；不解析 HTML，也不发站内信。
//!
//! CSRF 只存在内存里，不实现 `Debug`/`Display` 输出；错误信息也不带 Cookie 和请求头。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use reqwest::blocking::multipart::{Form, Part};
use reqwest::blocking::Client;
use serde_json::Value;

use crate::bencode;
use crate::config::Config;

/// 肉丝前端限制：种子文件 ≤16 MiB。
pub const TORRENT_LIMIT: usize = 16 * 1024 * 1024;
/// 截图 1–6 张。
pub const SCREENSHOT_LIMIT: usize = 6;
/// 标题/副标题/简介的上限（前端按 4 MiB 拦）。
pub const TEXT_LIMIT: usize = 4 * 1024 * 1024;
/// MediaInfo 上限（前端按 16 MiB 拦）。
pub const MEDIA_INFO_LIMIT: usize = 16 * 1024 * 1024;
/// 外部图床单张图片上限（肉丝前端不单独拦，这里防误抓整页 HTML/超大文件）。
pub const IMAGE_LIMIT: usize = 10 * 1024 * 1024;

/// 肉丝必填 facet 的 id（只读接口实探；不是配置文件里的字段名）。
pub const FACET_GENRE: &str = "genre";
pub const FACET_REGION: &str = "region";
pub const FACET_RESOLUTION: &str = "resolution";

const ACCEPT_VALUE: &str = "application/json, application/problem+json";
const IMAGE_SUFFIXES: [&str; 5] = [".jpg", ".jpeg", ".png", ".webp", ".gif"];

/// 只看文件头，不信任图床的 Content-Type：有的图床把 404 页面当 200 返回。
fn image_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("image/png");
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    None
}

fn looks_like_image(bytes: &[u8]) -> bool {
    image_mime(bytes).is_some()
}
/// 会话信息。CSRF 不公开，避免被顺手打印进日志。
pub struct PeergoSession {
    csrf_token: String,
    pub username: String,
    pub email_verified: bool,
}

impl std::fmt::Debug for PeergoSession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PeergoSession")
            .field("username", &self.username)
            .field("email_verified", &self.email_verified)
            .field("csrf_token", &"<redacted>")
            .finish()
    }
}

/// 肉丝分类。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Category {
    pub id: String,
    pub name: String,
}

/// 分类下的一个必填/可选字段。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facet {
    pub id: String,
    pub name: String,
    pub required: bool,
    pub multiple: bool,
    pub options: Vec<FacetOption>,
}

/// 分类字段的可选值。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FacetOption {
    pub id: String,
    pub name: String,
}

/// 一次待提交的发布内容。字段值与文件都在这里，提交前统一校验。
#[derive(Debug, Clone)]
pub struct SubmitInput {
    pub category_id: String,
    pub title: String,
    pub subtitle: String,
    pub description: String,
    pub media_info: String,
    pub anonymous: bool,
    pub imdb_id: Option<String>,
    pub tmdb_id: Option<String>,
    pub douban_id: Option<String>,
    pub facets: BTreeMap<String, Vec<String>>,
    pub screenshots: Vec<PathBuf>,
    pub torrent: PathBuf,
}

/// 本地种子的硬校验结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentCheck {
    pub path: PathBuf,
    pub bytes: usize,
    pub name: String,
    pub size_bytes: i64,
    pub num_pieces: usize,
    pub private: bool,
    pub pure_v1: bool,
    pub info_hash_v1: String,
}

/// 本地截图文件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenshotFile {
    pub path: PathBuf,
    pub name: String,
    pub bytes: u64,
    pub mime: String,
}

/// 提交前计划：所有字段和文件都已经过本地校验，不包含 CSRF。
#[derive(Debug)]
pub struct UploadPlan {
    pub action: String,
    pub category: Category,
    pub facets: BTreeMap<String, Vec<String>>,
    pub input: SubmitInput,
    pub torrent: TorrentCheck,
    pub screenshots: Vec<ScreenshotFile>,
    pub idempotency_key: String,
    pub warnings: Vec<String>,
}

/// 接口回执。`detail_url` 只在站点回包明确给出链接时才有，不猜详情页格式。
#[derive(Debug)]
pub struct SubmitReceipt {
    pub status: u16,
    pub id: Option<String>,
    pub detail_url: Option<String>,
    pub message: String,
    pub body: String,
}

/// 站内检索命中的一条种子。只保留判重和发后定位要用的字段。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchItem {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub size_bytes: Option<i64>,
    pub category_id: Option<String>,
}

/// 详情接口返回的种子信息。做种核验和审核回访共用，不从 SPA 外壳猜。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentInfo {
    pub id: String,
    pub name: String,
    pub size_bytes: Option<i64>,
    pub state: String,
    pub uploader_name: Option<String>,
}

/// `/api/v1/torrents/{id}/peers` 的汇总。只关心做种者总数和当前账号在不在里面。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PeerSummary {
    pub seeders: Option<usize>,
    pub leechers: Option<usize>,
    pub self_seeding: bool,
}

/// 肉丝接口客户端。
pub struct PeergoClient {
    base: String,
    cookie: Option<String>,
    user_agent: String,
    client: Client,
    session: PeergoSession,
}

impl PeergoClient {
    /// 按 `boxsend.json` 的肉丝配置建客户端。只接受 `apiKeyStyle=peergo`。
    pub fn from_config(cfg: &Config, site_id: &str) -> Result<Self> {
        let site = cfg
            .site_conf(site_id)
            .with_context(|| format!("站点 {site_id} 不在当前配置的参与列表里"))?;
        if site.api_key_style.as_deref() != Some("peergo") {
            bail!(
                "站点 {site_id} 的 apiKeyStyle 不是 peergo；当前只实现肉丝接口，不能按普通表单发"
            );
        }
        let base = site.api_base.as_deref().unwrap_or(&site.url);
        let cookie = cfg.cookie_header_for(site.primary_host());
        let ua = site.user_agent.as_deref().unwrap_or(&cfg.user_agent);
        Self::new(base, cookie.as_deref(), ua, site.proxy.as_deref())
    }

    /// 直接用地址和 Cookie 建客户端，便于只读检查与测试。
    pub fn new(
        base: &str,
        cookie: Option<&str>,
        user_agent: &str,
        proxy: Option<&str>,
    ) -> Result<Self> {
        let base = base.trim().trim_end_matches('/').to_string();
        if base.is_empty() {
            bail!("PeerGo 接口地址为空");
        }
        let client = build_client(proxy, 60)?;
        let session = fetch_session(&client, &base, cookie, user_agent)?;
        Ok(Self {
            base,
            cookie: cookie.map(str::to_string),
            user_agent: user_agent.to_string(),
            client,
            session,
        })
    }

    pub fn session(&self) -> &PeergoSession {
        &self.session
    }

    pub fn base_url(&self) -> &str {
        &self.base
    }

    /// 当前账号是否有 `torrent.submit` 权限。
    pub fn can_submit(&self) -> Result<bool> {
        let value = self.get_json("/api/v1/me/capabilities")?;
        Ok(items(&value).iter().any(|item| {
            item.get("action")
                .and_then(Value::as_str)
                .is_some_and(|action| action == "torrent.submit")
        }))
    }

    pub fn categories(&self) -> Result<Vec<Category>> {
        let value = self.get_json("/api/v1/categories")?;
        Ok(items(&value).iter().filter_map(category_from).collect())
    }

    pub fn facets(&self, category_id: &str) -> Result<Vec<Facet>> {
        let value = self.get_json(&format!("/api/v1/categories/{category_id}/facets"))?;
        Ok(items(&value).iter().filter_map(facet_from).collect())
    }

    /// 站内检索。肉丝搜索页也是 SPA，普通 HTML 检索抓不到结果，判重和发后定位
    /// 都必须走这个 JSON 接口。`query` 为空时按接口默认列表返回。
    pub fn search(&self, keyword: &str, limit: usize) -> Result<Vec<SearchItem>> {
        let limit = limit.clamp(1, 100).to_string();
        // 前端实际用 `query`；`keyword` 会被忽略，返回默认列表（实测 9329 条全量）。
        let value = self.get_json_with_query(
            "/api/v1/torrents",
            &[("query", keyword), ("limit", limit.as_str())],
        )?;
        Ok(items(&value).iter().filter_map(search_item_from).collect())
    }

    /// 详情页规范地址。肉丝前端路由是 `/torrents/{id}`（只读验证过 200）。
    pub fn detail_url_for(&self, id: &str) -> String {
        format!("{}/torrents/{id}", self.base)
    }

    /// 按详情页地址下载站点生成的种子。只认 `/torrents/{id}` 和 `?id=...`，
    /// 不从页面 HTML 猜下载链接（详情页本身是 SPA 外壳）。
    pub fn download_by_detail(&self, detail_url: &str) -> Result<Vec<u8>> {
        let id = detail_id(detail_url).with_context(|| {
            format!("详情页地址里没有种子 id，不能走肉丝下载接口：{detail_url}")
        })?;
        self.get_bytes(&format!("/api/v1/torrents/{id}/download"))
    }

    /// 读取接口里的种子状态；发后核对用，不下载文件。
    pub fn torrent_state(&self, id: &str) -> Result<Option<String>> {
        let value = self.get_json(&format!("/api/v1/torrents/{id}"))?;
        Ok(value
            .get("state")
            .and_then(Value::as_str)
            .map(str::to_string))
    }

    /// 读取详情接口；只有 404 返回 None。200 但回包缺 id/标题属于接口结构错误，
    /// 必须上抛，不能和“站上已删除”混在一起。
    pub fn torrent_info(&self, id: &str) -> Result<Option<TorrentInfo>> {
        let Some(value) = self.get_json_or_missing(&format!("/api/v1/torrents/{id}"))? else {
            return Ok(None);
        };
        let info = torrent_info_from(&value)
            .with_context(|| format!("详情接口回包缺少 id 或标题，不能当成 404（{id}）"))?;
        Ok(Some(info))
    }

    /// 读取同伴接口并汇总；当前账号用会话用户名核对。
    pub fn peer_summary(&self, id: &str, self_name: &str) -> Result<PeerSummary> {
        let value = self.get_json(&format!("/api/v1/torrents/{id}/peers"))?;
        Ok(peer_summary_from(&value, self_name))
    }

    /// 抓外部图床图片。故意不带本站 Cookie：截图可能放在任意图床，
    /// 不能把肉丝登录态发给第三方。
    /// 图床偶发超时或截断时最多再试 2 次，三次都失败才交给上层中止。
    pub fn fetch_external_image(&self, url: &str) -> Result<(Vec<u8>, String)> {
        let mut last_error = None;
        for attempt in 1..=3 {
            match self.fetch_external_image_once(url) {
                Ok(value) => return Ok(value),
                Err(error) => {
                    last_error = Some(error);
                    if attempt < 3 {
                        std::thread::sleep(Duration::from_millis(800));
                    }
                }
            }
        }
        Err(last_error.expect("至少尝试过一次"))
            .with_context(|| format!("截图连续 3 次没取到：{url}"))
    }

    fn fetch_external_image_once(&self, url: &str) -> Result<(Vec<u8>, String)> {
        let response = self
            .client
            .get(url)
            .header(reqwest::header::USER_AGENT, &self.user_agent)
            .send()
            .with_context(|| format!("截图下载没通：{url}"))?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            bail!("截图下载失败（HTTP {status}）：{url}");
        }
        let mime = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        let bytes = response
            .bytes()
            .with_context(|| format!("截图内容读取失败：{url}"))?
            .to_vec();
        if bytes.is_empty() {
            bail!("截图是空文件：{url}");
        }
        if bytes.len() > IMAGE_LIMIT {
            bail!(
                "截图超过 {} MiB，先压缩再发：{url}",
                IMAGE_LIMIT / 1024 / 1024
            );
        }
        if !looks_like_image(&bytes) {
            bail!("截图内容不是 JPEG/PNG/WebP/GIF（可能被图床换成网页）：{url}");
        }
        // 以文件头为准，避免图床把 JPEG 标成 PNG 或统一返回 octet-stream。
        let mime = image_mime(&bytes).map(str::to_string).unwrap_or(mime);
        Ok((bytes, mime))
    }

    /// 校验一个待提交内容，拉分类/facet 并核对必填项；不 POST。
    pub fn plan(&self, input: SubmitInput) -> Result<UploadPlan> {
        let categories = self.categories()?;
        let category = categories
            .into_iter()
            .find(|item| item.id == input.category_id)
            .with_context(|| format!("分类 {} 不在肉丝分类里", input.category_id))?;
        let facets = self.facets(&category.id)?;
        validate_facets(&facets, &input.facets)?;
        validate_text(&input)?;
        let torrent = inspect_torrent(&input.torrent)?;
        let screenshots = inspect_screenshots(&input.screenshots)?;
        let mut warnings = Vec::new();
        if !self.can_submit()? {
            bail!("当前账号没有 torrent.submit 权限，不能提交");
        }
        if !self.session.email_verified {
            warnings.push("当前账号邮箱未验证；站点可能拒收".to_string());
        }
        Ok(UploadPlan {
            action: format!("{}/api/v1/torrents", self.base),
            category,
            facets: input.facets.clone(),
            input,
            torrent,
            screenshots,
            idempotency_key: new_idempotency_key(),
            warnings,
        })
    }

    /// 真提交。只发一次；网络中断不重投，交给调用方按名称和大小核对。
    pub fn submit(&self, plan: &UploadPlan) -> Result<SubmitReceipt> {
        let mut form = Form::new()
            .text("category_id", plan.category.id.clone())
            .text("title", plan.input.title.clone())
            .text("subtitle", plan.input.subtitle.clone())
            .text("description", plan.input.description.clone())
            .text("media_info", plan.input.media_info.clone())
            .text(
                "anonymous",
                if plan.input.anonymous {
                    "true"
                } else {
                    "false"
                },
            );
        for (index, body) in facet_selection_bodies(&plan.facets)?
            .into_iter()
            .enumerate()
        {
            let part = Part::bytes(body.into_bytes())
                .file_name(format!("facet-selection-{}.json", index + 1))
                .mime_str("application/json")
                .context("facet_selections mime 类型构造失败")?;
            form = form.part("facet_selections", part);
        }
        if let Some(value) = &plan.input.imdb_id {
            form = form.text("imdb_id", value.clone());
        }
        if let Some(value) = &plan.input.tmdb_id {
            form = form.text("tmdb_id", value.clone());
        }
        if let Some(value) = &plan.input.douban_id {
            form = form.text("douban_id", value.clone());
        }
        for shot in &plan.screenshots {
            let bytes = fs::read(&shot.path)
                .with_context(|| format!("读取截图失败：{}", shot.path.display()))?;
            let part = Part::bytes(bytes)
                .file_name(shot.name.clone())
                .mime_str(&shot.mime)
                .context("截图 mime 类型构造失败")?;
            form = form.part("screenshots", part);
        }
        let torrent = fs::read(&plan.input.torrent)
            .with_context(|| format!("读取种子失败：{}", plan.input.torrent.display()))?;
        // 独立 `upload-api --apply` 和转种流水线共用这里：肉丝会把外层
        // comment / created by / creation date 当非法内容回 HTTP 400，
        // 发包前统一只保留 announce + info；info 字节不动，hash 不变。
        let torrent = crate::torrent_rewrite::keep_only_announce_and_info(&torrent)
            .context("清理肉丝上传种子的外站顶层字段失败")?;
        let part = Part::bytes(torrent)
            .file_name(
                plan.input
                    .torrent
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("upload.torrent")
                    .to_string(),
            )
            .mime_str("application/x-bittorrent")
            .context("种子 mime 类型构造失败")?;
        form = form.part("torrent_file", part);

        let mut request = self
            .client
            .post(&plan.action)
            .timeout(Duration::from_secs(300))
            .header("X-CSRF-Token", &self.session.csrf_token)
            .header("Idempotency-Key", &plan.idempotency_key)
            .header(reqwest::header::ACCEPT, ACCEPT_VALUE)
            .header(reqwest::header::USER_AGENT, &self.user_agent)
            .header(
                reqwest::header::REFERER,
                format!("{}/upload.php", self.base),
            )
            .multipart(form);
        if let Some(cookie) = &self.cookie {
            request = request.header(reqwest::header::COOKIE, cookie);
        }
        let response = request.send().with_context(|| {
            format!(
                "提交接口没通：{}；不重投，先按名称和大小站内核对",
                plan.action
            )
        })?;
        let status = response.status().as_u16();
        let body = response
            .text()
            .with_context(|| format!("提交回包读取失败（HTTP {status}）；不重投"))?;
        let value = serde_json::from_str::<Value>(&body).ok();
        if !(200..300).contains(&status) {
            let detail = value
                .as_ref()
                .map(api_error_message)
                .unwrap_or_else(|| truncate(&body, 300));
            bail!(
                "接口拒绝（HTTP {status}）：{detail}；原始回包：{}",
                truncate(&body, 1200)
            );
        }
        let id = value.as_ref().and_then(response_id);
        let detail_url = value
            .as_ref()
            .and_then(|value| response_detail_url(value, &self.base));
        let message = if id.is_some() {
            "已提交到肉丝接口".to_string()
        } else {
            "接口回 2xx，但没解析出种子 id；先按名称和大小站内核对".to_string()
        };
        Ok(SubmitReceipt {
            status,
            id,
            detail_url,
            message,
            body,
        })
    }

    fn get_json(&self, path: &str) -> Result<Value> {
        self.get_json_with_query(path, &[])
    }

    /// 同 `get_json`，但把 404 当作“站上已没有这条种子”，不和其他接口错误混在一起。
    fn get_json_or_missing(&self, path: &str) -> Result<Option<Value>> {
        let url = format!("{}{}", self.base, path);
        let mut request = self
            .client
            .get(&url)
            .header(reqwest::header::ACCEPT, ACCEPT_VALUE)
            .header(reqwest::header::USER_AGENT, &self.user_agent);
        if let Some(cookie) = &self.cookie {
            request = request.header(reqwest::header::COOKIE, cookie);
        }
        let response = request
            .send()
            .with_context(|| format!("接口请求没通：{path}"))?;
        let status = response.status().as_u16();
        let body = response
            .text()
            .with_context(|| format!("接口回包读取失败：{path}"))?;
        if status == 404 {
            return Ok(None);
        }
        if !(200..300).contains(&status) {
            let detail = serde_json::from_str::<Value>(&body)
                .ok()
                .as_ref()
                .map(api_error_message)
                .unwrap_or_else(|| truncate(&body, 200));
            bail!("接口请求失败（HTTP {status}）：{path}：{detail}");
        }
        let value =
            serde_json::from_str(&body).with_context(|| format!("接口返回不是 JSON：{path}"))?;
        Ok(Some(value))
    }

    fn get_json_with_query(&self, path: &str, query: &[(&str, &str)]) -> Result<Value> {
        let body = self.get_text(path, query)?;
        serde_json::from_str(&body).with_context(|| format!("接口返回不是 JSON：{path}"))
    }

    fn get_bytes(&self, path: &str) -> Result<Vec<u8>> {
        let url = format!("{}{}", self.base, path);
        let mut request = self
            .client
            .get(&url)
            .header(reqwest::header::ACCEPT, ACCEPT_VALUE)
            .header(reqwest::header::USER_AGENT, &self.user_agent);
        if let Some(cookie) = &self.cookie {
            request = request.header(reqwest::header::COOKIE, cookie);
        }
        let response = request
            .send()
            .with_context(|| format!("接口请求没通：{path}"))?;
        let status = response.status().as_u16();
        let content_type = response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .to_string();
        let data = response
            .bytes()
            .with_context(|| format!("接口回包读取失败：{path}"))?
            .to_vec();
        if !(200..300).contains(&status) {
            let detail = serde_json::from_slice::<Value>(&data)
                .ok()
                .as_ref()
                .map(api_error_message)
                .unwrap_or_else(|| truncate(&String::from_utf8_lossy(&data), 200));
            bail!("接口请求失败（HTTP {status}）：{path}：{detail}");
        }
        if content_type
            .split(';')
            .next()
            .is_some_and(|kind| kind.trim() == "text/html")
        {
            bail!("接口返回 HTML 而不是种子文件（登录态可能失效）：{path}");
        }
        Ok(data)
    }

    fn get_text(&self, path: &str, query: &[(&str, &str)]) -> Result<String> {
        let url = format!("{}{}", self.base, path);
        let mut request = self
            .client
            .get(&url)
            .query(query)
            .header(reqwest::header::ACCEPT, ACCEPT_VALUE)
            .header(reqwest::header::USER_AGENT, &self.user_agent);
        if let Some(cookie) = &self.cookie {
            request = request.header(reqwest::header::COOKIE, cookie);
        }
        let response = request
            .send()
            .with_context(|| format!("接口请求没通：{path}"))?;
        let status = response.status().as_u16();
        let body = response
            .text()
            .with_context(|| format!("接口回包读取失败：{path}"))?;
        if !(200..300).contains(&status) {
            let detail = serde_json::from_str::<Value>(&body)
                .ok()
                .as_ref()
                .map(api_error_message)
                .unwrap_or_else(|| truncate(&body, 200));
            bail!("接口请求失败（HTTP {status}）：{path}：{detail}");
        }
        Ok(body)
    }
}

fn build_client(proxy: Option<&str>, timeout_secs: u64) -> Result<Client> {
    let mut builder = Client::builder()
        .timeout(Duration::from_secs(timeout_secs.max(1)))
        .http1_only();
    match proxy.map(str::trim).filter(|value| !value.is_empty()) {
        Some(raw) => {
            let proxy =
                reqwest::Proxy::all(raw).with_context(|| format!("站点代理地址不合法：{raw}"))?;
            builder = builder.proxy(proxy);
        }
        None => builder = builder.no_proxy(),
    }
    builder.build().context("构建 PeerGo HTTP 客户端失败")
}

fn fetch_session(
    client: &Client,
    base: &str,
    cookie: Option<&str>,
    user_agent: &str,
) -> Result<PeergoSession> {
    let url = format!("{base}/api/v1/session");
    let mut request = client
        .get(&url)
        .header(reqwest::header::ACCEPT, ACCEPT_VALUE)
        .header(reqwest::header::USER_AGENT, user_agent);
    if let Some(cookie) = cookie {
        request = request.header(reqwest::header::COOKIE, cookie);
    }
    let response = request
        .send()
        .with_context(|| format!("读取会话没通：{url}"))?;
    let status = response.status().as_u16();
    let body = response
        .text()
        .with_context(|| format!("会话回包读取失败：{url}"))?;
    if !(200..300).contains(&status) {
        bail!("读取会话失败（HTTP {status}）。Cookie 可能已失效；不输出 CSRF/Cookie");
    }
    let value: Value = serde_json::from_str(&body).context("会话接口返回不是 JSON")?;
    let csrf_token = value
        .get("csrf_token")
        .and_then(Value::as_str)
        .filter(|token| !token.is_empty())
        .context("会话没有返回 csrf_token；登录态可能已失效")?
        .to_string();
    let user = value.get("user").unwrap_or(&Value::Null);
    Ok(PeergoSession {
        csrf_token,
        username: user
            .get("username")
            .or_else(|| user.get("display_name"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        email_verified: user
            .get("email_verified")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

fn items(value: &Value) -> &[Value] {
    value
        .get("items")
        .and_then(Value::as_array)
        .or_else(|| value.as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn category_from(value: &Value) -> Option<Category> {
    Some(Category {
        id: value_id(value)?,
        name: value_name(value).unwrap_or_else(|| value_id(value).unwrap_or_default()),
    })
}

fn search_item_from(value: &Value) -> Option<SearchItem> {
    Some(SearchItem {
        id: value_id(value)?,
        name: value
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        subtitle: value
            .get("subtitle")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        size_bytes: value.get("size_bytes").and_then(Value::as_i64),
        category_id: value
            .get("category")
            .and_then(|category| category.get("id"))
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

fn torrent_info_from(value: &Value) -> Option<TorrentInfo> {
    Some(TorrentInfo {
        id: value_id(value)?,
        name: value
            .get("title")
            .or_else(|| value.get("content_name"))
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())?
            .to_string(),
        size_bytes: json_i64(value, "total_size_bytes")
            .or_else(|| json_i64(value, "payload_size_bytes"))
            .or_else(|| json_i64(value, "size_bytes")),
        state: value
            .get("state")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        uploader_name: value
            .get("uploader_display_name")
            .and_then(Value::as_str)
            .filter(|name| !name.is_empty())
            .map(str::to_string),
    })
}

fn peer_summary_from(value: &Value, self_name: &str) -> PeerSummary {
    let mut seeders = 0usize;
    let mut leechers = 0usize;
    let mut self_seeding = false;
    for item in items(value) {
        let seeding = json_i64(item, "seeding_connections").unwrap_or(0) > 0;
        let leeching = json_i64(item, "leeching_connections").unwrap_or(0) > 0;
        if seeding {
            seeders += 1;
        }
        if leeching {
            leechers += 1;
        }
        if seeding && !self_name.is_empty() {
            let username = item.get("username").and_then(Value::as_str);
            let display_name = item.get("display_name").and_then(Value::as_str);
            if username == Some(self_name) || display_name == Some(self_name) {
                self_seeding = true;
            }
        }
    }
    PeerSummary {
        seeders: Some(seeders),
        leechers: Some(leechers),
        self_seeding,
    }
}

fn json_i64(value: &Value, key: &str) -> Option<i64> {
    value.get(key).and_then(|item| {
        item.as_i64()
            .or_else(|| item.as_str().and_then(|text| text.parse().ok()))
    })
}

/// 从详情页地址拿种子 id。只认已只读验证过的两种形状：
/// `/torrents/{id}` 和任何带 `id=` 查询参数的详情地址。
pub fn detail_id(detail_url: &str) -> Option<String> {
    let parsed = url::Url::parse(detail_url).ok()?;
    if let Some(rest) = parsed.path().strip_prefix("/torrents/") {
        let id = rest.split('/').next().unwrap_or("");
        if !id.is_empty() && id.chars().all(|ch| ch.is_ascii_digit()) {
            return Some(id.to_string());
        }
    }
    parsed
        .query_pairs()
        .find(|(key, value)| key == "id" && !value.is_empty())
        .map(|(_, value)| value.into_owned())
}

fn facet_from(value: &Value) -> Option<Facet> {
    let id = value_id(value)?;
    let options = value
        .get("options")
        .or_else(|| value.get("values"))
        .or_else(|| value.get("choices"))
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(facet_option_from).collect())
        .unwrap_or_default();
    Some(Facet {
        id,
        name: value_name(value).unwrap_or_default(),
        required: value
            .get("required")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        multiple: value
            .get("multiple")
            .and_then(Value::as_bool)
            .unwrap_or_else(|| {
                matches!(
                    value.get("selection_mode").and_then(Value::as_str),
                    Some("multi_option") | Some("multiple")
                )
            }),
        options,
    })
}

fn facet_option_from(value: &Value) -> Option<FacetOption> {
    let id = value_id(value)
        .or_else(|| value.get("key").and_then(Value::as_str).map(str::to_string))
        .or_else(|| {
            value
                .get("value")
                .and_then(Value::as_str)
                .map(str::to_string)
        })?;
    Some(FacetOption {
        id,
        name: value_name(value).unwrap_or_default(),
    })
}

fn value_id(value: &Value) -> Option<String> {
    value
        .get("id")
        .and_then(|id| {
            id.as_str()
                .map(str::to_string)
                .or_else(|| id.as_i64().map(|n| n.to_string()))
        })
        .filter(|id| !id.is_empty())
}

fn value_name(value: &Value) -> Option<String> {
    ["name", "label", "display_name", "title"]
        .iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))
        .map(str::to_string)
        .filter(|name| !name.is_empty())
}

fn validate_text(input: &SubmitInput) -> Result<()> {
    check_text("title", &input.title, TEXT_LIMIT)?;
    check_text("subtitle", &input.subtitle, TEXT_LIMIT)?;
    check_text("description", &input.description, TEXT_LIMIT)?;
    check_text("media_info", &input.media_info, MEDIA_INFO_LIMIT)?;
    Ok(())
}

fn check_text(name: &str, value: &str, limit: usize) -> Result<()> {
    if value.trim().is_empty() {
        bail!("{name} 不能为空");
    }
    if value.len() > limit {
        bail!("{name} 有 {} 字节，超过上限 {limit} 字节", value.len());
    }
    Ok(())
}

fn validate_facets(facets: &[Facet], selected: &BTreeMap<String, Vec<String>>) -> Result<()> {
    for facet in facets.iter().filter(|facet| facet.required) {
        if selected
            .get(&facet.id)
            .is_none_or(|values| values.iter().all(|value| value.trim().is_empty()))
        {
            bail!("分类必填字段还没选：{}（{}）", facet.id, facet.name);
        }
    }
    for (key, values) in selected {
        let facet = facets
            .iter()
            .find(|facet| facet.id == *key)
            .with_context(|| format!("分类没有字段 {key}，不能提交"))?;
        if values.is_empty() {
            bail!("分类字段 {key} 选值为空");
        }
        if !facet.multiple && values.len() > 1 {
            bail!("分类字段 {key} 只能单选，实际传了 {} 个值", values.len());
        }
        if facet.options.is_empty() {
            continue;
        }
        for value in values {
            if !facet.options.iter().any(|option| option.id == *value) {
                let available: Vec<&str> = facet
                    .options
                    .iter()
                    .map(|option| option.id.as_str())
                    .collect();
                bail!(
                    "分类字段 {key} 没有选项 {value}；可用：{}",
                    available.join("、")
                );
            }
        }
    }
    Ok(())
}

fn inspect_torrent(path: &Path) -> Result<TorrentCheck> {
    let data = fs::read(path).with_context(|| format!("读取种子失败：{}", path.display()))?;
    inspect_torrent_bytes(&data, path)
}

fn inspect_torrent_bytes(data: &[u8], path: &Path) -> Result<TorrentCheck> {
    if data.len() > TORRENT_LIMIT {
        bail!(
            "种子 {} 有 {} 字节，超过肉丝 16 MiB 上限",
            path.display(),
            data.len()
        );
    }
    let info_hash_v1 = bencode::info_hash_v1(data)
        .with_context(|| format!("种子缺少可计算的 v1 info：{}", path.display()))?;
    let name = bencode::info_name(data)
        .with_context(|| format!("种子缺少 info.name：{}", path.display()))?;
    let pieces = bencode::pieces(data)
        .with_context(|| format!("种子缺少 info.pieces：{}", path.display()))?;
    if pieces.is_empty() || pieces.len() % 20 != 0 {
        bail!("种子 pieces 为空或长度不是 20 的倍数：{}", path.display());
    }
    let private = bencode::info_int(data, "private") == Some(1);
    if !private {
        bail!(
            "肉丝只收私有种子：{} 的 info.private 不是 1",
            path.display()
        );
    }
    let pure_v1 = !bencode::info_has_key(data, "file tree")
        && bencode::info_int(data, "meta version").is_none_or(|version| version == 1);
    if !pure_v1 {
        bail!(
            "肉丝只收纯 v1 种子：{} 带 file tree 或 meta version≠1",
            path.display()
        );
    }
    Ok(TorrentCheck {
        path: path.to_path_buf(),
        bytes: data.len(),
        name,
        size_bytes: bencode::total_length(data).unwrap_or(0),
        num_pieces: pieces.len() / 20,
        private,
        pure_v1,
        info_hash_v1,
    })
}

fn inspect_screenshots(paths: &[PathBuf]) -> Result<Vec<ScreenshotFile>> {
    if paths.is_empty() {
        bail!("至少需要 1 张截图；肉丝的 screenshots 是必填");
    }
    if paths.len() > SCREENSHOT_LIMIT {
        bail!(
            "截图 {} 张，超过肉丝上限 {SCREENSHOT_LIMIT} 张",
            paths.len()
        );
    }
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        let meta = fs::metadata(path).with_context(|| format!("截图不存在：{}", path.display()))?;
        if !meta.is_file() {
            bail!("截图不是文件：{}", path.display());
        }
        if meta.len() == 0 {
            bail!("截图是空文件：{}", path.display());
        }
        let suffix = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| format!(".{}", ext.to_ascii_lowercase()))
            .unwrap_or_default();
        if !IMAGE_SUFFIXES.contains(&suffix.as_str()) {
            bail!("截图格式不支持：{}；只收 jpeg/png/webp/gif", path.display());
        }
        let mime = match suffix.as_str() {
            ".jpg" | ".jpeg" => "image/jpeg",
            ".png" => "image/png",
            ".webp" => "image/webp",
            ".gif" => "image/gif",
            _ => "application/octet-stream",
        };
        out.push(ScreenshotFile {
            path: path.clone(),
            name: path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("screenshot")
                .to_string(),
            bytes: meta.len(),
            mime: mime.to_string(),
        });
    }
    Ok(out)
}

/// 肉丝前端把每个已选 facet 作为独立 multipart 分片提交，每片一个对象：
/// `{"facet_id":"genre","option_keys":["科幻"]}`。不是把所有选择合成一个 JSON。
fn facet_selection_bodies(facets: &BTreeMap<String, Vec<String>>) -> Result<Vec<String>> {
    let mut out = Vec::with_capacity(facets.len());
    for (facet_id, option_keys) in facets {
        if option_keys.is_empty() {
            continue;
        }
        out.push(
            serde_json::to_string(&serde_json::json!({
                "facet_id": facet_id,
                "option_keys": option_keys,
            }))
            .context("facet_selections 序列化失败")?,
        );
    }
    Ok(out)
}

fn new_idempotency_key() -> String {
    let mut bytes: [u8; 16] = rand::random();
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15]
    )
}

fn response_id(value: &Value) -> Option<String> {
    let direct = ["id", "torrent_id", "torrentId"]
        .iter()
        .find_map(|key| value.get(*key).and_then(value_as_id));
    if direct.is_some() {
        return direct;
    }
    value
        .get("data")
        .and_then(|data| data.get("id").and_then(value_as_id))
        .or_else(|| {
            value
                .get("data")
                .and_then(|data| data.get("torrent"))
                .and_then(|torrent| torrent.get("id"))
                .and_then(value_as_id)
        })
}

fn value_as_id(value: &Value) -> Option<String> {
    value
        .as_i64()
        .map(|id| id.to_string())
        .or_else(|| value.as_str().map(str::to_string))
        .filter(|id| !id.is_empty())
}

fn response_detail_url(value: &Value, base: &str) -> Option<String> {
    let direct = ["detail_url", "detailUrl", "url", "href"]
        .iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str));
    let nested = value.get("data").and_then(|data| {
        ["detail_url", "detailUrl", "url", "href"]
            .iter()
            .find_map(|key| data.get(*key).and_then(Value::as_str))
    });
    direct.or(nested).map(|url| {
        if url.starts_with("http://") || url.starts_with("https://") {
            url.to_string()
        } else if let Some(rest) = url.strip_prefix('/') {
            format!("{base}/{rest}")
        } else {
            format!("{base}/{url}")
        }
    })
}

fn api_error_message(value: &Value) -> String {
    for key in ["detail", "message", "title", "error"] {
        if let Some(text) = value.get(key).and_then(Value::as_str) {
            if !text.trim().is_empty() {
                return truncate(text, 300);
            }
        }
    }
    if let Some(errors) = value.get("errors") {
        let text = serde_json::to_string(errors).unwrap_or_default();
        if !text.is_empty() {
            return truncate(&text, 300);
        }
    }
    truncate(&value.to_string(), 300)
}

fn truncate(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn torrent_bytes(private: i64, meta_version: Option<i64>, file_tree: bool) -> Vec<u8> {
        let mut info =
            String::from("d6:lengthi131072e4:name4:test12:piece lengthi16384e6:pieces20:");
        info.push_str(&"a".repeat(20));
        info.push_str(&format!("7:privatei{private}e"));
        if let Some(version) = meta_version {
            info.push_str(&format!("12:meta versioni{version}e"));
        }
        if file_tree {
            info.push_str("9:file treede");
        }
        info.push('e');
        format!("d4:info{info}e").into_bytes()
    }

    fn sample_input(torrent: PathBuf, screenshots: Vec<PathBuf>) -> SubmitInput {
        SubmitInput {
            category_id: "movies".into(),
            title: "测试标题".into(),
            subtitle: "测试副标题".into(),
            description: "测试简介".into(),
            media_info: "General\n".into(),
            anonymous: false,
            imdb_id: None,
            tmdb_id: None,
            douban_id: None,
            facets: BTreeMap::from([
                ("genre".to_string(), vec!["sci-fi".to_string()]),
                ("region".to_string(), vec!["usa".to_string()]),
                ("resolution".to_string(), vec!["1080p".to_string()]),
            ]),
            screenshots,
            torrent,
        }
    }

    #[test]
    fn image_sniff_rejects_html_and_accepts_common_formats() {
        assert!(looks_like_image(&[0xFF, 0xD8, 0xFF, 0xE0]));
        assert!(looks_like_image(b"\x89PNG\r\n\x1a\nrest"));
        assert!(looks_like_image(b"GIF89a-rest"));
        assert!(looks_like_image(b"RIFF1234WEBP"));
        assert!(!looks_like_image(b"<!DOCTYPE html><html>blocked</html>"));
    }

    #[test]
    fn session_debug_never_prints_csrf() {
        let session = PeergoSession {
            csrf_token: "secret-token".into(),
            username: "Schalkiii".into(),
            email_verified: true,
        };
        let text = format!("{session:?}");
        assert!(text.contains("Schalkiii"));
        assert!(text.contains("<redacted>"));
        assert!(!text.contains("secret-token"));
    }

    #[test]
    fn torrent_info_and_peer_summary_parse_detail_api() {
        let info = json!({
            "id": 10571,
            "title": "Bitter Moon 1992 1080p ESP Blu-ray AVC DTS-HD MA 2.0",
            "state": "published",
            "total_size_bytes": 40338327962_i64,
            "uploader_display_name": "Schalkiii"
        });
        let info = torrent_info_from(&info).unwrap();
        assert_eq!(info.id, "10571");
        assert_eq!(info.state, "published");
        assert_eq!(info.size_bytes, Some(40338327962));
        assert_eq!(info.uploader_name.as_deref(), Some("Schalkiii"));

        let peers = json!({
            "items": [
                {"username": "Schalkiii", "display_name": "Schalkiii",
                 "seeding_connections": 1, "leeching_connections": 0},
                {"username": "other", "display_name": "other",
                 "seeding_connections": 1, "leeching_connections": 0},
                {"username": "downloader", "display_name": "downloader",
                 "seeding_connections": "0", "leeching_connections": "1"}
            ]
        });
        let summary = peer_summary_from(&peers, "Schalkiii");
        assert_eq!(summary.seeders, Some(2));
        assert_eq!(summary.leechers, Some(1));
        assert!(summary.self_seeding);
        assert!(!peer_summary_from(&peers, "nobody").self_seeding);
    }

    #[test]
    fn categories_and_facets_parse_items() {
        let value = json!({
            "items": [
                {"id": "movies", "name": "电影"},
                {"id": "tv", "display_name": "电视剧"}
            ]
        });
        let categories: Vec<Category> = items(&value).iter().filter_map(category_from).collect();
        assert_eq!(
            categories[0],
            Category {
                id: "movies".into(),
                name: "电影".into()
            }
        );
        assert_eq!(categories[1].id, "tv");
        assert_eq!(categories[1].name, "电视剧");

        let value = json!({
            "items": [{
                "id": "genre",
                "name": "类型",
                "required": true,
                "selection_mode": "multi_option",
                "options": [{"key": "科幻", "label": "科幻"}]
            }]
        });
        let facets: Vec<Facet> = items(&value).iter().filter_map(facet_from).collect();
        assert_eq!(facets[0].id, "genre");
        assert!(facets[0].required);
        assert!(facets[0].multiple);
        assert_eq!(facets[0].options[0].id, "科幻");
        assert_eq!(facets[0].options[0].name, "科幻");
    }

    #[test]
    fn required_facets_must_be_selected() {
        let facets = vec![Facet {
            id: "genre".into(),
            name: "类型".into(),
            required: true,
            multiple: true,
            options: vec![FacetOption {
                id: "sci-fi".into(),
                name: "科幻".into(),
            }],
        }];
        let mut selected = BTreeMap::new();
        assert!(validate_facets(&facets, &selected).is_err());
        selected.insert("genre".into(), vec!["sci-fi".into()]);
        assert!(validate_facets(&facets, &selected).is_ok());
        selected.insert("genre".into(), vec!["unknown".into()]);
        assert!(validate_facets(&facets, &selected).is_err());
    }

    #[test]
    fn single_select_facet_rejects_multiple_values() {
        let facets = vec![Facet {
            id: "region".into(),
            name: "地区".into(),
            required: true,
            multiple: false,
            options: vec![
                FacetOption {
                    id: "usa".into(),
                    name: "美国".into(),
                },
                FacetOption {
                    id: "japan".into(),
                    name: "日本".into(),
                },
            ],
        }];
        let selected = BTreeMap::from([(
            "region".to_string(),
            vec!["usa".to_string(), "japan".to_string()],
        )]);
        assert!(validate_facets(&facets, &selected).is_err());
    }

    #[test]
    fn private_pure_v1_torrent_passes() {
        let data = torrent_bytes(1, None, false);
        let check = inspect_torrent_bytes(&data, Path::new("x.torrent")).unwrap();
        assert!(check.private);
        assert!(check.pure_v1);
        assert_eq!(check.num_pieces, 1);
        assert_eq!(check.name, "test");
        assert_eq!(check.size_bytes, 131072);
    }

    #[test]
    fn non_private_torrent_is_rejected() {
        let data = torrent_bytes(0, None, false);
        let error = inspect_torrent_bytes(&data, Path::new("x.torrent")).unwrap_err();
        assert!(error.to_string().contains("私有种子"));
    }

    #[test]
    fn hybrid_torrent_is_rejected() {
        let data = torrent_bytes(1, None, true);
        let error = inspect_torrent_bytes(&data, Path::new("x.torrent")).unwrap_err();
        assert!(error.to_string().contains("纯 v1"));
    }

    #[test]
    fn v2_meta_version_is_rejected() {
        let data = torrent_bytes(1, Some(2), false);
        let error = inspect_torrent_bytes(&data, Path::new("x.torrent")).unwrap_err();
        assert!(error.to_string().contains("纯 v1"));
    }

    #[test]
    fn text_limits_are_checked() {
        let input = sample_input(PathBuf::from("x.torrent"), vec![PathBuf::from("x.jpg")]);
        assert!(validate_text(&input).is_ok());
        let mut empty = input.clone();
        empty.title = "  ".into();
        assert!(validate_text(&empty).is_err());
        let mut too_long = input;
        too_long.media_info = "x".repeat(MEDIA_INFO_LIMIT + 1);
        assert!(validate_text(&too_long).is_err());
    }

    #[test]
    fn screenshots_require_one_to_six_supported_files() {
        let dir = std::env::temp_dir().join(format!("bsend-peergo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = dir.join("a.png");
        std::fs::write(&png, b"not-a-real-png").unwrap();
        let ok = inspect_screenshots(std::slice::from_ref(&png)).unwrap();
        assert_eq!(ok[0].mime, "image/png");
        assert!(inspect_screenshots(&[]).is_err());

        let txt = dir.join("a.txt");
        std::fs::write(&txt, b"x").unwrap();
        assert!(inspect_screenshots(&[txt]).is_err());

        let seven: Vec<PathBuf> = (0..7).map(|_| png.clone()).collect();
        assert!(inspect_screenshots(&seven).is_err());
    }

    #[test]
    fn facet_selection_bodies_are_one_part_per_facet() {
        let facets = BTreeMap::from([
            ("region".to_string(), vec!["usa".to_string()]),
            ("genre".to_string(), vec!["科幻".to_string()]),
        ]);
        let bodies = facet_selection_bodies(&facets).unwrap();
        assert_eq!(bodies.len(), 2);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&bodies[0]).unwrap(),
            serde_json::json!({"facet_id": "genre", "option_keys": ["科幻"]})
        );
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&bodies[1]).unwrap(),
            serde_json::json!({"facet_id": "region", "option_keys": ["usa"]})
        );
    }

    #[test]
    fn submit_sends_repeated_facet_parts_and_headers() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::thread;

        let dir = std::env::temp_dir().join(format!("bsend-peergo-submit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let torrent = dir.join("a.torrent");
        let shot = dir.join("a.png");
        std::fs::write(&torrent, torrent_bytes(1, None, false)).unwrap();
        std::fs::write(&shot, b"not-a-real-png").unwrap();
        let input = sample_input(torrent.clone(), vec![shot.clone()]);
        let plan = UploadPlan {
            action: String::new(),
            category: Category {
                id: "movies".into(),
                name: "电影".into(),
            },
            facets: input.facets.clone(),
            input,
            torrent: inspect_torrent(&torrent).unwrap(),
            screenshots: inspect_screenshots(&[shot]).unwrap(),
            idempotency_key: "00000000-0000-4000-8000-000000000000".into(),
            warnings: Vec::new(),
        };

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 8192];
            let header_end = loop {
                let n = stream.read(&mut chunk).unwrap();
                assert!(n > 0);
                buf.extend_from_slice(&chunk[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos + 4;
                }
            };
            let head = String::from_utf8_lossy(&buf[..header_end]).to_ascii_lowercase();
            let length = head
                .lines()
                .find_map(|line| line.strip_prefix("content-length:"))
                .and_then(|value| value.trim().parse::<usize>().ok())
                .unwrap();
            while buf.len() < header_end + length {
                let n = stream.read(&mut chunk).unwrap();
                assert!(n > 0);
                buf.extend_from_slice(&chunk[..n]);
            }
            stream
                .write_all(
                    b"HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: 15\r\nConnection: close\r\n\r\n{\"id\":\"abc123\"}",
                )
                .unwrap();
            String::from_utf8_lossy(&buf).to_string()
        });

        let client = PeergoClient {
            base: format!("http://{addr}"),
            cookie: Some("sid=secret".into()),
            user_agent: "bsend-test".into(),
            client: build_client(None, 5).unwrap(),
            session: PeergoSession {
                csrf_token: "csrf-test".into(),
                username: "Schalkiii".into(),
                email_verified: true,
            },
        };
        let plan = UploadPlan {
            action: format!("http://{addr}/api/v1/torrents"),
            ..plan
        };
        let receipt = client.submit(&plan).unwrap();
        assert_eq!(receipt.status, 201);
        assert_eq!(receipt.id.as_deref(), Some("abc123"));
        let request = handle.join().unwrap();
        let lower = request.to_ascii_lowercase();
        assert!(lower.starts_with("post /api/v1/torrents "));
        assert!(lower.contains("x-csrf-token: csrf-test"));
        assert!(lower.contains("idempotency-key: 00000000-0000-4000-8000-000000000000"));
        assert!(lower.contains("cookie: sid=secret"));
        assert_eq!(request.matches("name=\"facet_selections\"").count(), 3);
        assert!(request.contains("facet-selection-1.json"));
        assert!(request.contains("name=\"screenshots\""));
        assert!(request.contains("name=\"torrent_file\""));
    }

    #[test]
    fn idempotency_key_is_uuid_shaped() {
        let key = new_idempotency_key();
        assert_eq!(key.len(), 36);
        assert_eq!(key.as_bytes()[8], b'-');
        assert_eq!(key.as_bytes()[13], b'-');
        assert_eq!(key.as_bytes()[18], b'-');
        assert_eq!(key.as_bytes()[23], b'-');
        assert_eq!(&key[14..15], "4");
        assert!(matches!(&key[19..20], "8" | "9" | "a" | "b"));
    }

    #[test]
    fn response_id_and_detail_url_are_optional() {
        let value = json!({"id": 42, "url": "/torrents/42"});
        assert_eq!(response_id(&value).as_deref(), Some("42"));
        assert_eq!(
            response_detail_url(&value, "https://rousi.pro").as_deref(),
            Some("https://rousi.pro/torrents/42")
        );
        let value = json!({"data": {"torrent": {"id": 7}}});
        assert_eq!(response_id(&value).as_deref(), Some("7"));
        assert!(response_detail_url(&value, "https://rousi.pro").is_none());
    }
}
