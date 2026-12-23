//! qBittorrent Web API (v2) 客户端。与 Swift 版 `Downloader/QBittorrent.swift` 逐段对齐，
//! 保留它的全部兼容性补丁（同一条注释里写明为什么）：
//! - 登录 200+"Ok." 或 204（qB 5.2+ 已有会话）都算成功；
//! - `/torrents/files` 参数名 `hashes`→`hash` 两版都试，响应可能是 `[file]` 或 `[[file]]`；
//! - `/torrents/trackers` 参数名 `hash`→`infohash` 两版都试（qB 5.x 只认前者）。
//!
//! 单 tracker 策略（`doc/ARCHITECTURE.md` §3.3）：本客户端**没有**任何写 tracker
//! 的接口；同 hash 已存在的种子一律跳过、不改动。

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use reqwest::blocking::Client;
use reqwest::cookie::{CookieStore, Jar};
use reqwest::header::{HeaderMap, HeaderValue, REFERER};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use url::Url;

use crate::bencode;
use crate::lock_unpoisoned;
use crate::models::LocalTorrent;

/// qB `torrents/trackers` 里真实 http(s) tracker 的最小快照。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackerInfo {
    pub url: String,
    /// qB 原始状态：0 未启用、1 未联系、2 已工作、3 未工作、4 报错。
    pub status: i32,
    pub message: String,
    pub num_seeds: i64,
    pub num_leeches: i64,
    pub num_downloaded: i64,
}

fn parse_tracker_entries(text: &str) -> Result<Vec<TrackerInfo>> {
    let Value::Array(arr) = serde_json::from_str::<Value>(text)? else {
        bail!("trackers 回包不是数组");
    };
    Ok(arr
        .into_iter()
        .filter_map(|t| {
            let url = t.get("url")?.as_str()?.trim();
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                return None;
            }
            let mut status = t.get("status").and_then(Value::as_i64).unwrap_or(-1) as i32;
            let mut message = t
                .get("msg")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let mut num_seeds = t.get("num_seeds").and_then(Value::as_i64).unwrap_or(-1);
            let mut num_leeches = t.get("num_leeches").and_then(Value::as_i64).unwrap_or(-1);
            let mut num_downloaded = t
                .get("num_downloaded")
                .and_then(Value::as_i64)
                .unwrap_or(-1);
            // qB 5.3 的顶层 tracker 可能仍是 1（未联系），真正的连接在 endpoints 里：
            // 有些 endpoint 已经 status=2 并带回同伴数。只看顶层会把“已回包”误判成
            // “还没回包”，让种子永远卡在“校验中”。
            if status != 2 {
                if let Some(endpoint) =
                    t.get("endpoints")
                        .and_then(Value::as_array)
                        .and_then(|eps| {
                            eps.iter()
                                .find(|e| e.get("status").and_then(Value::as_i64) == Some(2))
                        })
                {
                    status = 2;
                    message = endpoint
                        .get("msg")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string();
                    num_seeds = endpoint
                        .get("num_seeds")
                        .and_then(Value::as_i64)
                        .unwrap_or(num_seeds);
                    num_leeches = endpoint
                        .get("num_leeches")
                        .and_then(Value::as_i64)
                        .unwrap_or(num_leeches);
                    num_downloaded = endpoint
                        .get("num_downloaded")
                        .and_then(Value::as_i64)
                        .unwrap_or(num_downloaded);
                }
            }
            Some(TrackerInfo {
                url: url.to_string(),
                status,
                message,
                num_seeds,
                num_leeches,
                num_downloaded,
            })
        })
        .collect())
}

/// qB 执行日志里的一条。`level` 沿用 qB 的位值：1 普通、2 信息、4 警告、8 严重。
/// WebUI 的“执行日志”页读的就是这份；做种异常时先看它，比逐条查 tracker 快得多。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QbLogEntry {
    pub id: i64,
    pub timestamp: i64,
    pub level: i32,
    pub message: String,
}

impl QbLogEntry {
    /// 这条日志是不是“系统唤醒后重新向全部 tracker 广播”。
    /// qB 中文界面写“检测到系统唤醒事件。正重新向所有 Tracker 广播...”，
    /// 英文界面写 “System wake-up event detected. Re-announcing all torrents...”。
    pub fn is_wake_broadcast(&self) -> bool {
        let text = self.message.to_lowercase();
        self.message.contains("系统唤醒")
            || text.contains("wake-up event")
            || text.contains("system wake")
    }
}

impl QBittorrent {
    /// 读 qB 执行日志（只读）。`last_known_id=-1` 取最近一批；qB 最多回 20000 条。
    /// 单条缺字段时跳过，不因为一条坏记录让整个体检失败。
    pub fn log_entries(&self, last_known_id: i64) -> Result<Vec<QbLogEntry>> {
        self.login()?;
        let value = self.get_json(&format!(
            "/api/v2/log/main?normal=true&info=true&warning=true&critical=true&last_known_id={last_known_id}"
        ))?;
        let Value::Array(arr) = value else {
            bail!("qB 日志回包不是数组");
        };
        Ok(arr
            .into_iter()
            .filter_map(|e| {
                Some(QbLogEntry {
                    id: e.get("id")?.as_i64()?,
                    timestamp: e.get("timestamp")?.as_i64()?,
                    level: e.get("type").and_then(Value::as_i64).unwrap_or(1) as i32,
                    message: e.get("message").and_then(Value::as_str)?.to_string(),
                })
            })
            .collect())
    }
}

/// 把 tracker 快照翻成一句人能直接写进审计/覆盖记录的话。
/// 只有 `status=2` 才是 tracker 真回包；`status=1` 只能写“没回包”，
/// 不能因为 qB 里 progress=1 就写成“站点已看见做种”。
pub fn tracker_status_note(infos: &[TrackerInfo]) -> String {
    if let Some(t) = infos.iter().find(|t| t.status == 2) {
        return format!(
            "tracker 已回包（做种 {} / 下载 {}）",
            t.num_seeds.max(0),
            t.num_leeches.max(0)
        );
    }
    if tracker_is_banned(infos) {
        let why = infos
            .iter()
            .find_map(|t| {
                let message = t.message.trim();
                (!message.is_empty() && is_banned_client_text(message)).then_some(message)
            })
            .unwrap_or("站点未给出原因");
        return format!("tracker 拒绝当前客户端（{why}），换站点允许的客户端后再试");
    }
    if let Some(t) = infos.iter().find(|t| t.status == 4) {
        let why = if t.message.trim().is_empty() {
            "未知错误"
        } else {
            t.message.trim()
        };
        return format!("tracker 报错：{why}");
    }
    "tracker 还没回包".to_string()
}

/// 站点是否真的看见这条做种：只有 qB tracker 明确回报 `status=2` 才算。
/// `progress=1` 只证明本地校验完成，不能替代站点回包。
pub fn tracker_confirms_seeding(infos: &[TrackerInfo]) -> bool {
    infos.iter().any(|t| t.status == 2)
}

/// tracker 明确拒绝当前客户端（qB 5.3 在 hdvideo / ptzone / sbpt / pthome 遇到过）。
/// 这类格子不能靠站点同伴表“看到自己”来确认，因为 tracker 根本没接收这次 announce。
pub fn tracker_is_banned(infos: &[TrackerInfo]) -> bool {
    infos.iter().any(|t| is_banned_client_text(&t.message))
}

fn is_banned_client_text(text: &str) -> bool {
    let text = text.to_lowercase();
    [
        "banned client",
        "anti-cheater",
        "客户端被禁用",
        "客户端被禁止",
    ]
    .iter()
    .any(|needle| text.contains(needle))
}

/// 增量同步基础快照：只存 BoxSend 真正要用的字段，不存 qB 的整份 98 MB 原始回包。
/// 43k 条种子压到约 17 MB，启动读盘比重新拉全量快一个量级。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct SyncSnapshot {
    version: u32,
    base_url: String,
    /// 基础快照代次：补丁日志必须带同一代次才能合并，否则说明中间压过实，直接回退全量。
    #[serde(default)]
    generation: u64,
    torrents: HashMap<String, LocalTorrent>,
}

/// 一条增量补丁：本次同步变更/新增的种子，以及被删的 hash。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct SyncPatch {
    #[serde(default)]
    torrents: HashMap<String, LocalTorrent>,
    #[serde(default)]
    removed: Vec<String>,
}

/// 补丁日志：自基础快照以来所有增量，按时间顺序合并。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct SyncPatchLog {
    version: u32,
    base_url: String,
    generation: u64,
    #[serde(default)]
    patches: Vec<SyncPatch>,
}

/// 增量同步游标：SID 和 rid 必须一起存。只存 rid、每次重新登录，qB 会判成新会话
/// 并强制 `full_update`，省不下流量。
#[derive(Debug, Clone, Serialize, Deserialize)]
struct SyncState {
    version: u32,
    base_url: String,
    cookie: Option<String>,
    rid: i64,
}

const SYNC_CACHE_VERSION: u32 = 2;
/// 补丁日志超过这个大小就压实成新基础快照，避免无限增长。
const SYNC_PATCH_MAX_BYTES: usize = 4 * 1024 * 1024;

/// 补丁日志是否该压实。单独抽出来是为了能测边界，不用真造 4 MB 日志。
fn should_compact_sync_log(len: usize) -> bool {
    len > SYNC_PATCH_MAX_BYTES
}

fn sync_cache_paths(cache_dir: &Path, base_url: &str) -> (PathBuf, PathBuf, PathBuf) {
    // base_url 只用来分文件，不参与鉴权；把非字母数字换成下划线，再限长，
    // 避免 Windows 路径里出现 `:`、`/` 等非法字符。
    let mut key: String = base_url
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    key.truncate(96);
    let state = cache_dir.join(format!("qb-sync-{key}.state.json"));
    let snapshot = cache_dir.join(format!("qb-sync-{key}.torrents.json"));
    let patch = cache_dir.join(format!("qb-sync-{key}.patches.json"));
    (state, snapshot, patch)
}

fn load_sync_state(path: &Path, base_url: &str) -> Option<SyncState> {
    let body = std::fs::read_to_string(path).ok()?;
    let state: SyncState = serde_json::from_str(&body).ok()?;
    (state.version == SYNC_CACHE_VERSION && state.base_url == base_url).then_some(state)
}

fn load_sync_snapshot(path: &Path, base_url: &str) -> Option<SyncSnapshot> {
    let body = std::fs::read(path).ok()?;
    let snapshot: SyncSnapshot = serde_json::from_slice(&body).ok()?;
    (snapshot.version == SYNC_CACHE_VERSION && snapshot.base_url == base_url).then_some(snapshot)
}

fn load_sync_patch_log(path: &Path, base_url: &str) -> Option<SyncPatchLog> {
    let body = std::fs::read(path).ok()?;
    let log: SyncPatchLog = serde_json::from_slice(&body).ok()?;
    (log.version == SYNC_CACHE_VERSION && log.base_url == base_url).then_some(log)
}

fn save_sync_state(path: &Path, state: &SyncState) -> Result<()> {
    let body = serde_json::to_vec(state).context("qB 同步游标序列化失败")?;
    crate::atomic_write(path, &body)
}

fn save_sync_snapshot(path: &Path, snapshot: &SyncSnapshot) -> Result<()> {
    let body = serde_json::to_vec(snapshot).context("qB 同步快照序列化失败")?;
    crate::atomic_write(path, &body)
}

fn save_sync_patch_log(path: &Path, log: &SyncPatchLog) -> Result<()> {
    let body = serde_json::to_vec(log).context("qB 补丁日志序列化失败")?;
    crate::atomic_write(path, &body)
}

/// 把补丁日志依次合进基础快照。补丁里存的是“当时完整的那条种子”，
/// 不是字段级 diff；删除按 hash 直接抹掉。
fn apply_patch_log(torrents: &mut HashMap<String, LocalTorrent>, log: &SyncPatchLog) {
    for patch in &log.patches {
        for (hash, torrent) in &patch.torrents {
            torrents.insert(hash.clone(), torrent.clone());
        }
        for hash in &patch.removed {
            torrents.remove(hash);
        }
    }
}

/// 写一份全新基础快照 + 空补丁日志。先写基础再写日志：中途失败时代次对不上，
/// 下次会回退全量，不会拿残缺缓存算身份。
fn save_fresh_sync_cache(
    snapshot_path: &Path,
    patch_path: &Path,
    base_url: &str,
    generation: u64,
    torrents: &HashMap<String, LocalTorrent>,
) -> Result<()> {
    let snapshot = SyncSnapshot {
        version: SYNC_CACHE_VERSION,
        base_url: base_url.to_string(),
        generation,
        torrents: torrents.clone(),
    };
    save_sync_snapshot(snapshot_path, &snapshot)?;
    let log = SyncPatchLog {
        version: SYNC_CACHE_VERSION,
        base_url: base_url.to_string(),
        generation,
        patches: Vec::new(),
    };
    save_sync_patch_log(patch_path, &log)
}

/// 写增量：补丁日志没超阈值就只写补丁；超了就压实成新基础快照 + 空日志。
fn persist_sync_delta(
    snapshot_path: &Path,
    patch_path: &Path,
    base_url: &str,
    base_generation: u64,
    log: &mut SyncPatchLog,
    torrents: &HashMap<String, LocalTorrent>,
    patch: SyncPatch,
) -> Result<()> {
    log.patches.push(patch);
    let body = serde_json::to_vec(log).context("qB 补丁日志序列化失败")?;
    if !should_compact_sync_log(body.len()) {
        return crate::atomic_write(patch_path, &body);
    }
    let generation = base_generation.saturating_add(1);
    save_fresh_sync_cache(snapshot_path, patch_path, base_url, generation, torrents)?;
    *log = SyncPatchLog {
        version: SYNC_CACHE_VERSION,
        base_url: base_url.to_string(),
        generation,
        patches: Vec::new(),
    };
    Ok(())
}

/// 全量重建用新代次。取当前时间纳秒，避免和旧快照/旧日志撞代次。
fn fresh_sync_generation() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1)
}

/// 缓存里的种子数一下子少太多时先停下：qB 刚启动、还在加载种子时会先回一部分，
/// 把它当全量写进缓存，后面的覆盖扫描就会把“qB 里明明有”看成“没有”，
/// 甚至去站点重发。少于 500 条的小库、或删除比例不超过 10% 的情况不拦。
const SHRINK_GUARD_MIN_BASE: usize = 500;
const SHRINK_GUARD_MAX_PERCENT: usize = 10;

/// 判断这次全量要不要因为“缩水太多”中止。`allowed` 由环境变量
/// `BOX_SEND_ALLOW_QB_SHRINK=1` 打开：确认真删了这么多条时才用。
fn sync_shrink_guard(prev: usize, new: usize, allowed: bool) -> Option<String> {
    if allowed || prev < SHRINK_GUARD_MIN_BASE {
        return None;
    }
    if new * 100 >= prev * (100 - SHRINK_GUARD_MAX_PERCENT) {
        return None;
    }
    let lost = prev - new;
    let percent = lost as f64 * 100.0 / prev as f64;
    Some(format!(
        "qB 只回了 {new} 条种子，缓存里有 {prev} 条，少了 {lost} 条（{percent:.1}%）。qB 刚启动或还在加载种子时会先回一部分，这时不能把它当全量覆盖缓存，否则覆盖扫描会把站上已有的当成没有。等 qB 加载完再跑；确认真的删了这么多条，设环境变量 BOX_SEND_ALLOW_QB_SHRINK=1 再跑。"
    ))
}

fn shrink_guard_allowed() -> bool {
    std::env::var("BOX_SEND_ALLOW_QB_SHRINK")
        .map(|v| v == "1")
        .unwrap_or(false)
}

/// 全量结果落盘前的统一闸门：缩水太多就报错，旧缓存保持不动。
fn ensure_sync_not_shrunk(prev: usize, new: usize) -> Result<()> {
    match sync_shrink_guard(prev, new, shrink_guard_allowed()) {
        Some(msg) => Err(anyhow!(msg)),
        None => Ok(()),
    }
}

pub struct QBittorrent {
    client: Client,
    base_url: String,
    /// 解析后的 base_url，用来往 cookie jar 里塞/读 SID。
    base: Url,
    /// 自己持有 cookie jar：跨进程复用增量同步时，要把 SID 从缓存里恢复回来。
    jar: Arc<Jar>,
    username: String,
    password: String,
    /// 已登录（SID 在 cookie store 里）。免得每个 API 调用都重打一次 /auth/login，
    /// 把对下载器的请求数翻倍
    logged_in: AtomicBool,
    /// `/torrents/files` 认哪个参数名（qB 5.3 只认 `hash`，4.x 认 `hashes`）。
    /// 命中一次就记住，别每次都先撞一发 400——首扫 4 万条种子就是 4 万次白跑。
    files_param: Mutex<Option<&'static str>>,
}

/// 推种结果：`id` 是 v1 info hash（.torrent 解不出时为空），`note` 给人看（已存在/补挂/限速未生效…），
/// `already` 区分「下载器里早有这个种」（409/补挂）与「本次新加」——新加即使带 note 也要走校验流程
#[derive(Debug, Clone)]
pub struct AddTorrentResult {
    pub id: String,
    pub note: String,
    pub already: bool,
}

/// 下载器里处于错误态的一条种子。`state` 是 qB 的原始值（如 `missingFiles`），
/// `save_path` 用来判断是盘符没挂上还是目录被移走。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TorrentError {
    pub hash: String,
    pub name: String,
    pub state: String,
    pub save_path: String,
}

/// boxsend 添加/接管的种子统一打这个标签：下载器里可一眼筛出「引擎辅种/转种」的条目
pub const BOXSEND_TAG: &str = "Boxsend";

/// `torrents/add` 的表单字段；单独抽出以便单测 qB 5.3 的 seedMode 语义。
fn add_form_fields(
    save_path: &str,
    category: Option<&str>,
    skip_checking: bool,
    up_limit: i64,
    paused: bool,
    content_layout: Option<&str>,
) -> Vec<(&'static str, String)> {
    let mut f = vec![
        ("savepath", save_path.to_string()),
        ("category", category.unwrap_or("").to_string()),
        // qB 5.3 / WebAPI 2.16 已移除 skip_checking，改用 seedMode：
        // 只做种、不先校验/下载。两个参数都发，兼容 4.x 与 5.x。
        (
            "skip_checking",
            if skip_checking { "true" } else { "false" }.to_string(),
        ),
        (
            "seedMode",
            if skip_checking { "true" } else { "false" }.to_string(),
        ),
        ("upLimit", up_limit.to_string()),
        // 校验期间 1 B/s 下载兜底：内容对不上时不会开始狂下（通过后由 setDownloadLimit 解除）
        ("dlLimit", "1".to_string()),
        // 启停三套参数名都发：5.x 认 stopped，4.3+/4.4+ 认 started / paused
        ("started", if paused { "false" } else { "true" }.to_string()),
        ("stopped", if paused { "true" } else { "false" }.to_string()),
        // 引擎加进来的种子统一打标签，便于在下载器里筛选「Boxsend 辅种/转种」
        ("tags", BOXSEND_TAG.to_string()),
    ];
    if let Some(layout) = content_layout {
        f.push(("contentLayout", layout.to_string()));
    }
    if paused {
        f.push(("paused", "true".to_string()));
    }
    f
}

impl QBittorrent {
    pub fn new(base_url: &str, username: &str, password: &str) -> Result<Self> {
        let base_url = base_url.trim_end_matches('/').to_string();
        let base = Url::parse(&base_url)
            .with_context(|| format!("下载器地址不合法：{base_url}（要带 http:// 或 https://）"))?;
        let jar = Arc::new(Jar::default());
        let client = Client::builder()
            .cookie_provider(Arc::clone(&jar))
            .timeout(Duration::from_secs(60))
            // 下载器是本机/局域网服务，走代理只会有害：实机上系统注册表残留
            // `ProxyServer=socks=127.0.0.1:9090`（ProxyEnable=0 但 reqwest 照样读），
            // 每次请求先去连那个不存在的 SOCKS，单次卡满 30 秒超时。
            .no_proxy()
            .build()
            .context("构建 HTTP 客户端失败")?;
        Ok(Self {
            client,
            base_url,
            base,
            jar,
            username: username.to_string(),
            password: password.to_string(),
            logged_in: AtomicBool::new(false),
            files_param: Mutex::new(None),
        })
    }

    fn login(&self) -> Result<()> {
        // SID 已在 cookie store 里就别再登。会话失效（qB 重启回 403）由响应侧
        // 清标记兜底，下一次调用自动重登
        if self.logged_in.load(Ordering::Relaxed) {
            return Ok(());
        }
        // 2026-12-15 现场：qB 进程在、9091 端口能连上，但 WebUI 线程卡了几分钟没回登录包，
        // 后台回访只跑一次就 exit=1。这里只对请求层失败（超时、连不上、连接被重置）重试；
        // 密码错、HTTP 错误不重试。
        const ATTEMPTS: usize = 3;
        let mut last_transport: Option<anyhow::Error> = None;
        for attempt in 1..=ATTEMPTS {
            match self.login_once() {
                Ok(()) => return Ok(()),
                Err(e) => {
                    // 登录 POST 是幂等的：只要请求层失败（超时、连不上、连接被重置）都值得再试；
                    // 站点回的错误状态走 anyhow 分支，不带 reqwest 错误，不会被这里重试。
                    let retryable = e.downcast_ref::<reqwest::Error>().is_some();
                    if !retryable {
                        return Err(e);
                    }
                    last_transport = Some(e);
                    if attempt < ATTEMPTS {
                        std::thread::sleep(Duration::from_secs(15));
                    }
                }
            }
        }
        Err(last_transport.expect("至少试过一次")).with_context(|| {
            // 实际最常见的现场是 qB 根本没开（或 WebUI 端口不对），底层只会回
            // “由于目标计算机积极拒绝”。这里直接说清连的是哪个 WebUI、该先查什么。
            format!(
                "连不上 qB WebUI（{}）：已试 {ATTEMPTS} 次，每次间隔 15 秒；确认 qBittorrent 已经启动、WebUI 地址和端口正确，qB 刚启动或正在校验大量种子时要等它加载完",
                self.base_url
            )
        })
    }

    /// 真正发一次登录请求；传输层错误原样返回，交给 `login` 判断要不要重试。
    fn login_once(&self) -> Result<()> {
        let resp = self
            .client
            .post(format!("{}/api/v2/auth/login", self.base_url))
            .form(&[
                ("username", self.username.as_str()),
                ("password", self.password.as_str()),
            ])
            .send()?;
        let status = resp.status().as_u16();
        let body = resp.text().unwrap_or_default();
        // qBittorrent 5.2+: 客户端已有活动会话时返回 204（无内容），同样视为登录成功
        if (status == 200 && body.trim() == "Ok.") || status == 204 {
            // SID 已由 cookie store 自动保存
            self.logged_in.store(true, Ordering::Relaxed);
            return Ok(());
        }
        let head: String = body.chars().take(80).collect();
        Err(anyhow!(
            "qBittorrent 登录失败 (HTTP {status} {head})，检查 url/账号/密码"
        ))
    }

    /// 响应 403 多半是 SID 失效（qB 重启）：清登录标记，下一次调用自动重登
    fn session_died(&self, status: u16) {
        if status == 403 {
            self.logged_in.store(false, Ordering::Relaxed);
        }
    }

    pub fn test_connection(&self) -> Result<String> {
        self.login()?;
        let resp = self
            .client
            .get(format!("{}/api/v2/app/version", self.base_url))
            .headers(self.referer_headers())
            .send()
            .context("GET /app/version 没通")?;
        let status = resp.status().as_u16();
        let text = resp.text().unwrap_or_default();
        if status != 200 {
            self.session_died(status);
            return Err(anyhow!("HTTP {status} GET /app/version"));
        }
        // qB 5.x 起该端点回纯文本（`v5.3.0`），4.x 回 JSON（`{"version":"v4.6.2"}`）——两版都认
        let trimmed = text.trim();
        let version = if trimmed.starts_with('{') {
            serde_json::from_str::<Value>(trimmed)
                .ok()
                .and_then(|v| v.get("version").and_then(|x| x.as_str()).map(String::from))
                .unwrap_or_default()
        } else {
            trimmed.to_string()
        };
        if version.is_empty() {
            return Err(anyhow!("GET /app/version 回包是空的"));
        }
        Ok(format!("qBittorrent {version}，登录成功"))
    }

    fn get_json(&self, path: &str) -> Result<Value> {
        let resp = self
            .client
            .get(format!("{}{}", self.base_url, path))
            .headers(self.referer_headers())
            .send()
            .with_context(|| format!("GET {path} 没通"))?;
        let status = resp.status().as_u16();
        let text = resp.text().unwrap_or_default();
        if status != 200 {
            self.session_died(status);
            let head: String = text.chars().take(200).collect();
            return Err(anyhow!("HTTP {status} GET {path}: {head}"));
        }
        serde_json::from_str(&text).with_context(|| format!("GET {path} 回包不是 JSON"))
    }

    fn referer_headers(&self) -> HeaderMap {
        let mut h = HeaderMap::new();
        if let Ok(v) = HeaderValue::from_str(&self.base_url) {
            h.insert(REFERER, v);
        }
        h
    }

    /// 下载器里报错的种子（`filter=errored`），只取排查用得到的字段。
    /// 文件被移走、存储不可访问时 qB 会把种子留在错误态（如 `missingFiles`），
    /// 这些内容已经不可能再做种，体检要能直接看见，而不是只在日志里刷告警。
    pub fn errored_torrents(&self) -> Result<Vec<TorrentError>> {
        let page = self
            .get_json("/api/v2/torrents/info?filter=errored")?
            .as_array()
            .cloned()
            .ok_or_else(|| anyhow!("torrents/info?filter=errored 回包不是数组"))?;
        Ok(page
            .iter()
            .filter_map(|t| {
                Some(TorrentError {
                    hash: t.get("hash")?.as_str()?.to_lowercase(),
                    name: t
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    state: t
                        .get("state")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    save_path: t
                        .get("save_path")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                })
            })
            .collect())
    }

    /// 全量种子列表。qB 的 `torrents/info` 单页最多 50,000 条；现役已接近
    /// 这个上限，只取一页会在超过后静默截断，覆盖判断可能把站上已有看成
    /// 没有。这里按 offset 翻页，直到某一页不足一页或没有新 hash 为止。
    fn all_torrents(&self) -> Result<Vec<Value>> {
        const PAGE: usize = 50_000;
        let mut out = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut offset = 0usize;
        loop {
            let path = format!("/api/v2/torrents/info?limit={PAGE}&offset={offset}");
            let page = self
                .get_json(&path)?
                .as_array()
                .cloned()
                .ok_or_else(|| anyhow!("torrents/info 回包不是数组"))?;
            let got = page.len();
            let before = out.len();
            for t in page {
                let key = t
                    .get("hash")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_lowercase())
                    .unwrap_or_default();
                if key.is_empty() || seen.insert(key) {
                    out.push(t);
                }
            }
            if got < PAGE {
                break;
            }
            if out.len() == before {
                eprintln!("警告：torrents/info 翻页没有取到新种子，停止在 offset={offset}");
                break;
            }
            offset = offset.saturating_add(got);
            if offset > 10_000_000 {
                eprintln!("警告：torrents/info 翻页超过 1000 万条，停止在 offset={offset}");
                break;
            }
        }
        if out.len() > PAGE {
            eprintln!("提示：torrents/info 已分页取回 {} 条", out.len());
        }
        Ok(out)
    }

    fn post_form_ignoring_errors(&self, path: &str, fields: &[(&str, String)]) {
        // Swift 版 setPaused/removeTorrent 用 try? 吞错（删一条已不存在的种子不算失败）；
        // 这里保持同样语义：尽力发出去，结果不抛
        let _ = self
            .client
            .post(format!("{}{}", self.base_url, path))
            .headers(self.referer_headers())
            .form(fields)
            .send();
    }

    // ---- 辅种要读的三样：种子清单、文件清单、暂停/删除 ----

    /// 种子清单。取全量再逐条解析（`parse_torrent`），字段兼容全在解析里。
    pub fn list_torrents(&self) -> Result<Vec<LocalTorrent>> {
        self.login()?;
        let arr = self.all_torrents()?;
        Ok(arr.iter().filter_map(parse_torrent).collect())
    }

    fn cookie_header(&self) -> Option<String> {
        self.jar
            .cookies(&self.base)
            .and_then(|v| v.to_str().ok().map(str::to_string))
    }

    fn restore_cookie(&self, cookie: &str) {
        // Cookie 头可能是 `a=1; b=2`，逐个塞回 jar；qB 实际只有一个 SID。
        for pair in cookie.split(';').map(str::trim).filter(|p| p.contains('=')) {
            self.jar.add_cookie_str(pair, &self.base);
        }
    }

    fn sync_maindata(&self, rid: i64) -> Result<Value> {
        self.get_json(&format!("/api/v2/sync/maindata?rid={rid}"))
    }

    fn full_sync(&self) -> Result<(HashMap<String, LocalTorrent>, i64, Option<String>)> {
        self.login()?;
        if let Ok(value) = self.sync_maindata(0) {
            if let Ok(torrents) = snapshot_from_sync(&value) {
                let rid = value.get("rid").and_then(Value::as_i64).unwrap_or(0);
                return Ok((torrents, rid, self.cookie_header()));
            }
        }
        // 老版本 qB / 被精简的 WebUI 没有 sync 接口，或回包形状不对：退回原来的
        // 全量列表，只是这轮省不下流量，不能因此让扫描整体失败。
        let arr = self.all_torrents()?;
        let mut torrents = HashMap::with_capacity(arr.len());
        for raw in &arr {
            if let Some(t) = parse_torrent(raw) {
                torrents.insert(t.hash.clone(), t);
            }
        }
        Ok((torrents, 0, None))
    }

    /// 带增量缓存的种子清单。第一次或缓存失效时走一次全量 `sync/maindata`；
    /// 之后只按 rid 取变更，空跑实测回包 9 字节、约 0.02 秒。
    ///
    /// 缓存分三个文件：基础快照（约 17 MB）、补丁日志（自快照以来的增量，KB 级）
    /// 和游标（SID + rid，几百字节）。日常扫描只写补丁，补丁累计超 4 MB 才压实。
    /// 快照/日志损坏、代次对不上、qB 重启导致 SID 失效、回包缺字段，都直接回退全量。
    pub fn list_torrents_cached(&self, cache_dir: &Path) -> Result<Vec<LocalTorrent>> {
        let (state_path, snapshot_path, patch_path) = sync_cache_paths(cache_dir, &self.base_url);
        if let (Some(state), Some(snapshot), Some(mut log)) = (
            load_sync_state(&state_path, &self.base_url),
            load_sync_snapshot(&snapshot_path, &self.base_url),
            load_sync_patch_log(&patch_path, &self.base_url),
        ) {
            // 代次对不上说明基础快照和补丁不是一批，宁可全量重拉，不能拼出残缺清单。
            if log.generation == snapshot.generation {
                if let Some(cookie) = state.cookie.as_deref() {
                    self.restore_cookie(cookie);
                }
                if let Ok(value) = self.sync_maindata(state.rid) {
                    let full_update = value
                        .get("full_update")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let base_generation = snapshot.generation;
                    // 旧快照条数先记下来：下面 else 分支会把 snapshot.torrents move 走。
                    let prev_count = snapshot.torrents.len();
                    let applied = if full_update {
                        // qB 认为 rid 太旧时会回 `full_update: true` 和一整份 torrents；
                        // 这时必须整体替换，不能拿全量对象去 patch 旧快照，否则已删种子会残留。
                        snapshot_from_sync(&value).map(|torrents| (torrents, None))
                    } else {
                        let mut torrents = snapshot.torrents;
                        apply_patch_log(&mut torrents, &log);
                        apply_sync(&mut torrents, &value).map(|delta| (torrents, Some(delta)))
                    };
                    if let Ok((torrents, delta)) = applied {
                        if full_update {
                            // qB 重启后 rid 太旧会回一整份；加载没完成时这份是残缺的。
                            // 缩水太多就中止，旧缓存保持不动，命令下轮再跑。
                            ensure_sync_not_shrunk(prev_count, torrents.len())?;
                        }
                        let rid = value
                            .get("rid")
                            .and_then(Value::as_i64)
                            .unwrap_or(state.rid);
                        let cookie = self.cookie_header().or(state.cookie);
                        let next_state = SyncState {
                            version: SYNC_CACHE_VERSION,
                            base_url: self.base_url.clone(),
                            cookie,
                            rid,
                        };
                        let saved = if full_update {
                            save_fresh_sync_cache(
                                &snapshot_path,
                                &patch_path,
                                &self.base_url,
                                base_generation.saturating_add(1),
                                &torrents,
                            )
                        } else if delta.as_ref().is_some_and(SyncDelta::is_empty) {
                            Ok(())
                        } else {
                            persist_sync_delta(
                                &snapshot_path,
                                &patch_path,
                                &self.base_url,
                                base_generation,
                                &mut log,
                                &torrents,
                                delta.unwrap_or_default().into(),
                            )
                        };
                        match saved {
                            Ok(()) => {
                                if let Err(err) = save_sync_state(&state_path, &next_state) {
                                    eprintln!(
                                        "警告：写 qB 同步游标失败（{}）：{err:#}",
                                        state_path.display()
                                    );
                                }
                            }
                            Err(err) => {
                                // 游标必须晚于缓存落盘。缓存写失败还推进 rid，
                                // 下一轮就会把这段变更当成已应用，直接丢种子。
                                eprintln!(
                                    "警告：写 qB 同步缓存失败（{}）：{err:#}",
                                    patch_path.display()
                                );
                            }
                        }
                        return Ok(sorted_torrents(torrents));
                    }
                }
            }
        }

        let (torrents, rid, cookie) = self.full_sync()?;
        // 全量重拉同样可能是 qB 半加载的残缺列表：和磁盘上的旧快照比，
        // 缩水太多就直接报错，不要拿它覆盖缓存。
        if let Some(prev) = load_sync_snapshot(&snapshot_path, &self.base_url) {
            ensure_sync_not_shrunk(prev.torrents.len(), torrents.len())?;
        }
        let saved = save_fresh_sync_cache(
            &snapshot_path,
            &patch_path,
            &self.base_url,
            fresh_sync_generation(),
            &torrents,
        );
        match saved {
            Ok(()) => {
                if let Err(err) = save_sync_state(
                    &state_path,
                    &SyncState {
                        version: SYNC_CACHE_VERSION,
                        base_url: self.base_url.clone(),
                        cookie,
                        rid,
                    },
                ) {
                    eprintln!(
                        "警告：写 qB 同步游标失败（{}）：{err:#}",
                        state_path.display()
                    );
                }
            }
            Err(err) => {
                eprintln!(
                    "警告：写 qB 同步缓存失败（{}）：{err:#}",
                    snapshot_path.display()
                );
            }
        }
        Ok(sorted_torrents(torrents))
    }

    /// 批量读文件清单：`concurrency` 个线程并发取。首扫描 4 万条种子 = 4 万次
    /// `/torrents/files` 请求，单线程串行要十几分钟；并发后压到分钟级。
    /// 取失败的 hash 不进结果——调用方按「拿不到清单」处理（不许拿残缺清单算身份）。
    /// `on_progress(已完成, 总数, 该条是否成功)` 在主线程按完成顺序回调。
    pub fn torrent_files_many(
        &self,
        hashes: &[String],
        concurrency: usize,
        mut on_progress: impl FnMut(usize, usize, bool),
    ) -> HashMap<String, Vec<(String, i64)>> {
        let total = hashes.len();
        if total == 0 {
            return HashMap::new();
        }
        // 先登一次：并发线程各自 login 会同时打 /auth/login
        let _ = self.login();
        let queue: Mutex<VecDeque<String>> = Mutex::new(hashes.iter().cloned().collect());
        let (tx, rx) = std::sync::mpsc::channel::<(String, Option<Vec<(String, i64)>>)>();
        let n = concurrency.clamp(1, 32).min(total);
        std::thread::scope(|scope| {
            for _ in 0..n {
                let tx = tx.clone();
                let queue = &queue;
                scope.spawn(move || loop {
                    let next = { lock_unpoisoned(queue).pop_front() };
                    let Some(h) = next else { break };
                    let files = self.torrent_files(&h).ok();
                    if tx.send((h, files)).is_err() {
                        break;
                    }
                });
            }
            drop(tx);
            let mut out = HashMap::with_capacity(total);
            let mut done = 0usize;
            for (h, files) in rx {
                done += 1;
                match files {
                    Some(f) => {
                        out.insert(h, f);
                        on_progress(done, total, true);
                    }
                    None => on_progress(done, total, false),
                }
            }
            out
        })
    }

    /// 文件清单。参数名两版都试（qB 5.3 实测只认 `hash`；4.x 认 `hashes`），
    /// 成功的那个参数名会被记住，后续调用不再先撞 400。
    /// 一过性失败（qB 忙时偶发 400/超时）重试一次——单次抖动不该让一格内容失败 7 天。
    pub fn torrent_files(&self, hash: &str) -> Result<Vec<(String, i64)>> {
        self.login()?;
        let mut last = String::new();
        for attempt in 0..2 {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(300));
            }
            let preferred = *lock_unpoisoned(&self.files_param);
            let order: [&'static str; 2] = match preferred {
                Some("hash") => ["hash", "hashes"],
                _ => ["hashes", "hash"],
            };
            for param in order {
                let Ok(resp) = self
                    .client
                    .get(format!(
                        "{}/api/v2/torrents/files?{}={}",
                        self.base_url, param, hash
                    ))
                    .headers(self.referer_headers())
                    .send()
                else {
                    last = "请求没通".to_string();
                    continue;
                };
                let st = resp.status().as_u16();
                if st != 200 {
                    self.session_died(st);
                    last = format!("HTTP {st}（{param}）");
                    continue;
                }
                let Ok(text) = resp.text() else { continue };
                let Ok(obj) = serde_json::from_str::<Value>(&text) else {
                    continue;
                };
                // 多 hash 查询时 qB 回 [[file,…],…]；单 hash 直接回 [file,…]
                let Some(files) = parse_files_value(&obj) else {
                    continue;
                };
                if !files.is_empty() {
                    *lock_unpoisoned(&self.files_param) = Some(param);
                    return Ok(files);
                }
            }
        }
        Err(anyhow!("读不到 {hash} 的文件清单（{last}）"))
    }

    /// 只查一条 hash 是否在下载器里。上传前冲突检查用它，不再为了一个 hash
    /// 拉 4 万条全量列表（实测约 92 MB / 7–18 秒）；单条查询约 2 KB / 0.02 秒。
    /// 请求失败必须返回 Err，让调用方 fail-closed，不能把“查不到”当成“没有”。
    pub fn torrent_exists(&self, hash: &str) -> Result<bool> {
        self.login()?;
        let path = format!("/api/v2/torrents/info?hashes={hash}");
        let value = self.get_json(&path)?;
        let arr = value
            .as_array()
            .ok_or_else(|| anyhow!("{path} 回包不是数组"))?;
        Ok(arr.iter().any(|t| {
            t.get("hash")
                .and_then(|v| v.as_str())
                .is_some_and(|h| h.eq_ignore_ascii_case(hash))
        }))
    }

    /// 单条种子的完整 info 对象（progress/state/up_limit/…）。
    /// 请求失败必须返回 Err：2026-12-21 现场证明 qB 忙碌时 info 查询超时，
    /// 旧版把 `.ok()?` 静默折成 None，回访层会把 21 条做种中的种子记成
    /// 「下载器里已找不到」。None 只留给「HTTP 200 且确实没有这条」。
    fn torrent_info(&self, hash: &str) -> Result<Option<Value>> {
        let path = format!("/api/v2/torrents/info?hashes={hash}");
        let value = self.get_json(&path)?;
        let arr = value
            .as_array()
            .ok_or_else(|| anyhow!("{path} 回包不是数组"))?;
        Ok(arr
            .iter()
            .find(|t| {
                t.get("hash")
                    .and_then(|v| v.as_str())
                    .is_some_and(|h| h.eq_ignore_ascii_case(hash))
            })
            .cloned())
    }

    /// 单条种子的记账（save_path/name/category…）：推种前按 hash 现场取，
    /// 保证「沿用已有种子的保存路径」用的是下载器当前值而不是索引里的旧值
    pub fn torrent_meta(&self, hash: &str) -> Result<Option<LocalTorrent>> {
        self.login()?;
        Ok(self.torrent_info(hash)?.and_then(|v| parse_torrent(&v)))
    }

    /// 全部种子的 v1 info hash 集合（小写）。上传前断言新种 hash 不在下载器里用。
    pub fn existing_hashes(&self) -> Result<HashSet<String>> {
        self.login()?;
        let arr = self.all_torrents()?;
        Ok(arr
            .iter()
            .filter_map(|t| t.get("hash")?.as_str())
            .map(|h| h.to_lowercase())
            .filter(|h| !h.is_empty())
            .collect())
    }

    /// 一条种子当前的 http(s) tracker 详情。qB 的 trackers 接口会带
    /// `** [DHT] **` / `** [PeX] **` / `** [LSD] **` 伪条目，按 scheme 过滤。
    /// `status` 是 qB 的原始值：2 表示 tracker 已回包，1 表示还没联系上，
    /// 4 表示 tracker 报错；只返回 URL 会让调用方把“挂回 qB”误当成“站点已看见”。
    pub fn tracker_info(&self, hash: &str) -> Result<Vec<TrackerInfo>> {
        self.login()?;
        for param in ["hash", "infohash"] {
            let Ok(resp) = self
                .client
                .get(format!(
                    "{}/api/v2/torrents/trackers?{}={}",
                    self.base_url, param, hash
                ))
                .headers(self.referer_headers())
                .send()
            else {
                continue;
            };
            let st = resp.status().as_u16();
            if st != 200 {
                self.session_died(st);
                continue;
            }
            let Ok(text) = resp.text() else { continue };
            if let Ok(arr) = parse_tracker_entries(&text) {
                return Ok(arr);
            }
        }
        Err(anyhow!("读不到 {hash} 的 tracker 列表"))
    }

    /// 一条种子当前的 http(s) tracker URL 列表（兼容只关心 URL 的旧调用方）。
    pub fn trackers(&self, hash: &str) -> Result<Vec<String>> {
        Ok(self
            .tracker_info(hash)?
            .into_iter()
            .map(|t| t.url)
            .collect())
    }

    /// 一条种子的 http(s) tracker 条数（单 tracker 策略挂种后必须 == 1）。
    pub fn tracker_count(&self, hash: &str) -> Result<usize> {
        Ok(self.trackers(hash)?.len())
    }

    /// 从下载器现有种子里，按站点 announce host 取一条完整 announce URL（带 passkey）。
    /// 用于把源种 announce 改写为目标站唯一一条；本地没有该站任何种子时返回 `None`。
    pub fn announce_for_hosts(&self, hosts: &[String]) -> Option<String> {
        self.login().ok()?;
        let arr = self.all_torrents().ok()?;
        for t in arr {
            let Some(u) = t.get("tracker").and_then(|v| v.as_str()) else {
                continue;
            };
            let u = u.trim();
            if !u.starts_with("http://") && !u.starts_with("https://") {
                continue;
            }
            let host = url::Url::parse(u).ok()?.host_str()?.to_lowercase();
            if announce_host_matches(&host, hosts) {
                return Some(u.to_string());
            }
        }
        None
    }

    /// 导出种子原始 .torrent（/api/v2/torrents/export；qB 4.6+）。
    /// 用途：P2 单 tracker 流程的源种取自 qB 导出；也算 pieces_hash 供站内查询。
    pub fn export_torrent(&self, hash: &str) -> Result<Vec<u8>> {
        self.login()?;
        let resp = self
            .client
            .get(format!(
                "{}/api/v2/torrents/export?hash={hash}",
                self.base_url
            ))
            .headers(self.referer_headers())
            .send()
            .context("GET torrents/export 没通")?;
        let status = resp.status().as_u16();
        if status != 200 {
            self.session_died(status);
            bail!("HTTP {status} 导出种子 {hash}");
        }
        let data = resp.bytes().context("读导出种子字节失败")?.to_vec();
        if bencode::info_hash_v1(&data).is_none() {
            bail!("导出内容不是有效 .torrent（{hash}）");
        }
        Ok(data)
    }

    /// 全部种子当前 tracker 的原始 URL（采集站点 passkey 用；只读一次，逐轮可缓存）
    pub fn all_tracker_urls(&self) -> Result<Vec<String>> {
        self.login()?;
        let arr = self.all_torrents()?;
        let mut out = Vec::new();
        for t in arr {
            if let Some(u) = t.get("tracker").and_then(|v| v.as_str()) {
                if !u.is_empty() {
                    out.push(u.to_string());
                }
            }
        }
        Ok(out)
    }

    /// 批量取成员种子的 (名字, 大小)：辅种名字兜底检索用（一次请求）。
    /// 读不到返回空表——调用方按「没有兜底候选」处理，不影响主流程。
    pub fn torrent_names(&self, hashes: &[String]) -> Vec<(String, i64)> {
        if hashes.is_empty() {
            return Vec::new();
        }
        let resp = self
            .client
            .get(format!(
                "{}/api/v2/torrents/info?hashes={}",
                self.base_url,
                hashes.join("|")
            ))
            .headers(self.referer_headers())
            .send()
            .ok();
        let Some(resp) = resp else { return Vec::new() };
        if resp.status().as_u16() != 200 {
            return Vec::new();
        }
        let Ok(text) = resp.text() else {
            return Vec::new();
        };
        let Ok(list) = serde_json::from_str::<Value>(&text) else {
            return Vec::new();
        };
        let Some(arr) = list.as_array() else {
            return Vec::new();
        };
        arr.iter()
            .filter_map(|t| {
                let name = t.get("name")?.as_str()?.to_string();
                let size = t.get("size").and_then(|v| v.as_i64()).unwrap_or(0);
                Some((name, size))
            })
            .collect()
    }

    /// 单条种子的落地路径（qB 的 content_path：多文件=内容根目录，单文件=文件全路径）。
    /// 查询失败返回 Err；调用方多在「能失败就整体失败」的链路上，不该静默当没有。
    pub fn torrent_content_path(&self, hash: &str) -> Result<Option<String>> {
        self.login()?;
        Ok(self.torrent_info(hash)?.and_then(|v| {
            v.get("content_path")
                .and_then(|c| c.as_str())
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty())
        }))
    }

    /// 单条种子的完成度与状态（辅种等校验用；比整表拉一遍省）
    pub fn torrent_progress(&self, hash: &str) -> Result<Option<(f64, String)>> {
        self.login()?;
        Ok(self.torrent_info(hash)?.map(|t| {
            (
                t.get("progress").and_then(|v| v.as_f64()).unwrap_or(0.0),
                t.get("state")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
            )
        }))
    }

    /// 启停种子。qB 5.x 把 pause/resume 改名 stop/start（5.0 起旧名 404，实机 qB 5.3 验证）——
    /// 只用旧名会静默失败：校验完的种子一直停着不作种、停止态的种子永远不会开始校验。
    /// 新名优先，回 404/405 再试旧名（qB 4.x）。
    pub fn set_paused(&self, hashes: &[&str], paused: bool) -> Result<()> {
        self.login()?;
        let body = [("hashes", hashes.join("|"))];
        let (primary, legacy) = if paused {
            ("stop", "pause")
        } else {
            ("start", "resume")
        };
        if let Some(st) = self.post_form_status(&format!("/api/v2/torrents/{primary}"), &body) {
            if st != 404 && st != 405 {
                return Ok(());
            }
        }
        self.post_form_ignoring_errors(&format!("/api/v2/torrents/{legacy}"), &body);
        Ok(())
    }

    /// 下载限速（B/s，0 = 不限）。辅种校验期间给 1 B/s 兜底：文件不全也不会开始狂下。
    pub fn set_download_limit(&self, hash: &str, limit: i64) -> Result<()> {
        self.login()?;
        self.post_form_ignoring_errors(
            "/api/v2/torrents/setDownloadLimit",
            &[("hashes", hash.to_string()), ("limit", limit.to_string())],
        );
        Ok(())
    }

    /// POST 表单并返回 HTTP 状态码（请求没通返回 None）
    fn post_form_status(&self, path: &str, fields: &[(&str, String)]) -> Option<u16> {
        let resp = self
            .client
            .post(format!("{}{}", self.base_url, path))
            .headers(self.referer_headers())
            .form(fields)
            .send()
            .ok()?;
        let st = resp.status().as_u16();
        self.session_died(st);
        Some(st)
    }

    pub fn remove_torrent(&self, hash: &str, keep_files: bool) -> Result<()> {
        self.login()?;
        self.post_form_ignoring_errors(
            "/api/v2/torrents/delete",
            &[
                ("hashes", hash.to_string()),
                (
                    "deleteFiles",
                    if keep_files { "false" } else { "true" }.to_string(),
                ),
            ],
        );
        Ok(())
    }

    /// 推种。`paused=true` 是辅种安全网：先暂停挂上，校验通过再恢复。
    ///
    /// 单 tracker 策略：同 hash 已存在时**绝不**补挂/改写 tracker，也不接管原种子；
    /// 只回执「已存在」，由上层记 SameHashSkip/外部工具覆盖备注。
    #[allow(clippy::too_many_arguments)]
    pub fn add_torrent(
        &self,
        data: &[u8],
        filename: &str,
        save_path: &str,
        category: Option<&str>,
        skip_checking: bool,
        up_limit: i64,
        paused: bool,
        content_layout: Option<&str>,
    ) -> Result<AddTorrentResult> {
        self.add_torrent_ex(
            data,
            filename,
            save_path,
            category,
            skip_checking,
            up_limit,
            paused,
            content_layout,
        )
    }

    /// 兼容别名：本仓库统一走「不接管已有种子」语义（见 `add_torrent` 注释）。
    #[allow(clippy::too_many_arguments)]
    pub fn add_torrent_new_only(
        &self,
        data: &[u8],
        filename: &str,
        save_path: &str,
        category: Option<&str>,
        skip_checking: bool,
        up_limit: i64,
        paused: bool,
        content_layout: Option<&str>,
    ) -> Result<AddTorrentResult> {
        self.add_torrent(
            data,
            filename,
            save_path,
            category,
            skip_checking,
            up_limit,
            paused,
            content_layout,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn add_torrent_ex(
        &self,
        data: &[u8],
        filename: &str,
        save_path: &str,
        category: Option<&str>,
        skip_checking: bool,
        up_limit: i64,
        paused: bool,
        content_layout: Option<&str>,
    ) -> Result<AddTorrentResult> {
        self.login()?;

        let fields = add_form_fields(
            save_path,
            category,
            skip_checking,
            up_limit,
            paused,
            content_layout,
        );
        let mut form = reqwest::blocking::multipart::Form::new();
        for (k, v) in fields {
            form = form.text(k, v);
        }
        let file_part = reqwest::blocking::multipart::Part::bytes(data.to_vec())
            .file_name(filename.to_string())
            .mime_str("application/x-bittorrent")
            .context("mime 类型构造失败（不可能）")?;
        form = form.part("torrents", file_part);

        let resp = self
            .client
            .post(format!("{}/api/v2/torrents/add", self.base_url))
            .headers(self.referer_headers())
            .multipart(form)
            .send()
            .context("POST torrents/add 没通")?;
        let status = resp.status().as_u16();
        let body = resp.text().unwrap_or_default();
        let hash = bencode::info_hash_v1(data).unwrap_or_default();

        if status == 409 {
            // 5.2+: 未新增任何种子时返回 409 Conflict（典型场景：种子已存在于下载器）。
            // 单 tracker 策略：不补挂 tracker、不接管原种子，只回执已存在。
            return Ok(self.verify(&hash, up_limit, true));
        }
        if status != 200 {
            self.session_died(status);
            let head: String = body.chars().take(200).collect();
            return Err(anyhow!("HTTP {status} POST torrents/add: {head}"));
        }
        // 5.2+ 成功时返回 JSON（success_count 等），旧版返回 "Ok."。
        // 200 但不是这两种之一（例如隧道返回 HTML 登录页）不能当成功。
        if body.trim() != "Ok." {
            let obj = serde_json::from_str::<Value>(&body).map_err(|e| {
                let head: String = body.chars().take(200).collect();
                anyhow!("HTTP 200 POST torrents/add: 回包既不是 Ok. 也不是 JSON（{e}）：{head}")
            })?;
            let sc = obj
                .get("success_count")
                .and_then(|v| v.as_i64())
                .ok_or_else(|| {
                    let head: String = body.chars().take(200).collect();
                    anyhow!("HTTP 200 POST torrents/add: JSON 里没有 success_count：{head}")
                })?;
            if sc == 0 {
                return Err(anyhow!("HTTP 200 POST torrents/add: {body}"));
            }
        }
        Ok(self.verify(&hash, up_limit, false))
    }

    /// 添加后回查：确认种子存在、限速是否生效（限速端点被隧道挡住时给用户可见提示）
    fn verify(&self, hash: &str, up_limit: i64, already: bool) -> AddTorrentResult {
        if already {
            if hash.is_empty() {
                return AddTorrentResult {
                    id: String::new(),
                    note: "已存在于下载器".into(),
                    already: true,
                };
            }
            // 单 tracker 策略：同 hash 原种子一律不改动（不补挂 tracker、不改标签），
            // 视为已由外部工具覆盖，跳过本站 tracker 写入。
            return AddTorrentResult {
                id: hash.to_string(),
                note:
                    "已存在于下载器（同 hash）；按单 tracker 策略不改动原种子，视为已由外部工具覆盖"
                        .into(),
                already: true,
            };
        }
        if hash.is_empty() {
            return AddTorrentResult {
                id: String::new(),
                note: String::new(),
                already: false,
            };
        }
        // 回查失败按「查不到」处理：verify 只补提示信息，不因为一次查询失败
        // 把刚加的种子判成失败（失败路径由调用方依据 add 响应判定）。
        let Some(t) = self.torrent_info(hash).ok().flatten() else {
            return AddTorrentResult {
                id: hash.to_string(),
                note: String::new(),
                already: false,
            };
        };
        let mut notes: Vec<String> = Vec::new();
        if let Some(ul) = t.get("up_limit").and_then(|v| v.as_i64()) {
            if up_limit > 0 && ul < up_limit {
                let cur = if ul == -1 {
                    "跟随全局".to_string()
                } else {
                    format!("{ul} B/s")
                };
                notes.push(format!("限速未生效（当前 {cur}，请求 {up_limit} B/s）"));
            }
        }
        if t.get("state").and_then(|v| v.as_str()) == Some("missingFiles") {
            notes.push(
                "文件不存在于下载器路径（missingFiles）：放置对应文件或 qB 里重新定位后才开始上传"
                    .to_string(),
            );
        }
        AddTorrentResult {
            id: hash.to_string(),
            note: notes.join("；"),
            already: false,
        }
    }
}

/// 站点 upLimit 的查询表（boxsend.json 的 siteUpLimits；Rust 版 v1 由 coverage 配置直接给每站限速）
pub type SiteUpLimits = HashMap<String, i64>;

// ---------- /torrents/info 记录解析 ----------

/// announce URL 的 host（小写）。qB 用 `** [DHT] **` / `** [PeX] **` / `** [LSD] **`
/// 占位符表示非 HTTP tracker，解析不出 host 直接丢。
fn host_of_announce(url: &str) -> Option<String> {
    url::Url::parse(url.trim())
        .ok()?
        .host_str()
        .map(|h| h.to_lowercase())
}

/// 一条记录的 tracker host 列表。字段有三个版本：
/// - `tracker_hosts`：数组，qB 4.6+（**qB 5.x 已不再返回**）；
/// - `trackers`：`|` 分隔的 announce URL 串，更老的版本；
/// - `tracker`：当前那条 announce URL，qB 5.x 实测只剩这个。
///
/// 实机（qB 5.3.0，41,885 条种子）里前两者都不存在。只认前两者会让
/// `tracker_hosts` 全空 →「已在做种」预筛失效 → 全部内容按未覆盖逐站检索。
/// 取当前 tracker 只是近似：一条种子挂多站时只报一个，但跨站辅种在下载器里
/// 本来就是多条种子（不同 hash 合并成同一段内容），并集照样能覆盖到各站。
fn tracker_hosts_of(t: &Value) -> Vec<String> {
    if let Some(arr) = t.get("tracker_hosts").and_then(|v| v.as_array()) {
        let hosts: Vec<String> = arr
            .iter()
            .filter_map(|h| h.as_str())
            .map(|h| h.to_lowercase())
            .collect();
        if !hosts.is_empty() {
            return hosts;
        }
    }
    if let Some(list) = t.get("trackers").and_then(|v| v.as_str()) {
        let hosts: Vec<String> = list.split('|').filter_map(host_of_announce).collect();
        if !hosts.is_empty() {
            return hosts;
        }
    }
    t.get("tracker")
        .and_then(|v| v.as_str())
        .and_then(host_of_announce)
        .into_iter()
        .collect()
}

/// 一条 `/torrents/info` 记录 → `LocalTorrent`。字段名两版兼容（`infohash_v2` 空串
/// 表示不是 v2 种子，必须落成 `None`，否则空 hash 会进身份表把所有内容串在一起）。
pub fn parse_torrent(t: &Value) -> Option<LocalTorrent> {
    let hash = t.get("hash")?.as_str()?.to_lowercase();
    if hash.is_empty() {
        return None;
    }
    let hash_v2 = t
        .get("infohash_v2")
        .and_then(|v| v.as_str())
        .filter(|h| !h.is_empty());
    Some(LocalTorrent::new(
        &hash,
        hash_v2,
        t.get("name").and_then(|v| v.as_str()).unwrap_or(""),
        t.get("save_path").and_then(|v| v.as_str()).unwrap_or(""),
        t.get("category").and_then(|v| v.as_str()),
        t.get("tags")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        t.get("size").and_then(|v| v.as_i64()).unwrap_or(0),
        t.get("progress").and_then(|v| v.as_f64()).unwrap_or(0.0),
        tracker_hosts_of(t),
        t.get("added_on").and_then(|v| v.as_i64()).unwrap_or(0),
    ))
}

/// `sync/maindata` 的 `torrents` 是 `hash -> 对象`，对象本身不带 `hash` 字段；
/// 补回去后复用 `parse_torrent`，避免两套字段解析。
fn sync_torrent(hash: &str, raw: &Value) -> Option<LocalTorrent> {
    let mut obj = raw.as_object()?.clone();
    obj.insert("hash".to_string(), Value::String(hash.to_string()));
    parse_torrent(&Value::Object(obj))
}

fn sorted_torrents(torrents: HashMap<String, LocalTorrent>) -> Vec<LocalTorrent> {
    let mut out: Vec<LocalTorrent> = torrents.into_values().collect();
    // qB 的列表顺序本来就没有承诺；按 hash 排，快照命中与全量扫描结果才稳定可比。
    out.sort_by(|a, b| a.hash.cmp(&b.hash));
    out
}

fn snapshot_from_sync(value: &Value) -> Result<HashMap<String, LocalTorrent>> {
    let obj = value
        .get("torrents")
        .and_then(Value::as_object)
        .ok_or_else(|| anyhow!("sync/maindata 首次回包没有 torrents 对象"))?;
    let mut out = HashMap::with_capacity(obj.len());
    for (hash, raw) in obj {
        let hash = hash.to_lowercase();
        if hash.is_empty() {
            continue;
        }
        // 全量快照必须完整：任何一条缺 name/size 都说明回包不完整，宁可退回
        // /torrents/info 重拉，也不能把残缺记录当全量交给判重逻辑。
        if raw.get("name").and_then(Value::as_str).is_none()
            || raw.get("size").and_then(Value::as_i64).is_none()
        {
            bail!("sync/maindata 全量记录 {hash} 缺 name/size，回退全量");
        }
        let t = sync_torrent(&hash, raw)
            .ok_or_else(|| anyhow!("sync/maindata 全量记录 {hash} 解析失败，回退全量"))?;
        out.insert(hash, t);
    }
    Ok(out)
}

/// 把一个增量对象合进已有快照。qB 的增量只带变化字段（常见 4–7 个键），
/// 不能拿它整体替换旧记录；缺的字段必须保留。
fn apply_local_patch(t: &mut LocalTorrent, raw: &Value) -> bool {
    let mut changed = false;
    if let Some(v) = raw.get("name").and_then(Value::as_str) {
        if t.name != v {
            t.name = v.to_string();
            changed = true;
        }
    }
    if let Some(v) = raw.get("save_path").and_then(Value::as_str) {
        if t.save_path != v {
            t.save_path = v.to_string();
            changed = true;
        }
    }
    if let Some(v) = raw.get("infohash_v2") {
        let next = v
            .as_str()
            .filter(|h| !h.is_empty())
            .map(|h| h.to_lowercase());
        if t.hash_v2 != next {
            t.hash_v2 = next;
            changed = true;
        }
    }
    if let Some(v) = raw.get("category") {
        let next = v.as_str().filter(|c| !c.is_empty()).map(str::to_string);
        if t.category != next {
            t.category = next;
            changed = true;
        }
    }
    if let Some(v) = raw.get("tags").and_then(Value::as_str) {
        let next: Vec<String> = v
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        if t.tags != next {
            t.tags = next;
            changed = true;
        }
    }
    if let Some(v) = raw.get("size").and_then(Value::as_i64) {
        if t.total_size != v {
            t.total_size = v;
            changed = true;
        }
    }
    if let Some(v) = raw.get("progress").and_then(Value::as_f64) {
        if t.progress != v {
            t.progress = v;
            changed = true;
        }
    }
    if let Some(v) = raw.get("added_on").and_then(Value::as_i64) {
        if t.added_on != v {
            t.added_on = v;
            changed = true;
        }
    }
    // tracker 相关三个字段只在回包真的带了才重算；增量里没有它们时保留旧 host，
    // 不然每轮都会把 tracker_hosts 清空，覆盖预筛全部失效。
    if raw.get("tracker_hosts").is_some()
        || raw.get("trackers").is_some()
        || raw.get("tracker").is_some()
    {
        let next = tracker_hosts_of(raw);
        if t.tracker_hosts != next {
            t.tracker_hosts = next;
            changed = true;
        }
    }
    changed
}

/// 一轮增量实际改了哪些种子；用于写补丁，不必把整张表对比一遍。
#[derive(Debug, Default)]
struct SyncDelta {
    changed: HashMap<String, LocalTorrent>,
    removed: Vec<String>,
}

impl SyncDelta {
    /// 回包只有不关心的字段变化时，delta 是空的；这时不用重写补丁，只推进游标。
    fn is_empty(&self) -> bool {
        self.changed.is_empty() && self.removed.is_empty()
    }
}

impl From<SyncDelta> for SyncPatch {
    fn from(delta: SyncDelta) -> Self {
        Self {
            torrents: delta.changed,
            removed: delta.removed,
        }
    }
}

fn apply_sync(torrents: &mut HashMap<String, LocalTorrent>, value: &Value) -> Result<SyncDelta> {
    let mut delta = SyncDelta::default();
    if let Some(obj) = value.get("torrents").and_then(Value::as_object) {
        for (hash, raw) in obj {
            let hash = hash.to_lowercase();
            if hash.is_empty() {
                continue;
            }
            if let Some(t) = torrents.get_mut(&hash) {
                if apply_local_patch(t, raw) {
                    delta.changed.insert(hash.clone(), t.clone());
                }
            } else {
                // 新种必须带 name/size 才能算完整；缺了就回退全量，不能把半条记录
                // 当成新种子插进索引。
                if raw.get("name").and_then(Value::as_str).is_none()
                    || raw.get("size").and_then(Value::as_i64).is_none()
                {
                    bail!("增量同步里的新种 {hash} 缺 name/size，回退全量");
                }
                if let Some(t) = sync_torrent(&hash, raw) {
                    delta.changed.insert(hash.clone(), t.clone());
                    torrents.insert(hash, t);
                }
            }
        }
    }
    if let Some(arr) = value.get("torrents_removed").and_then(Value::as_array) {
        for hash in arr.iter().filter_map(Value::as_str) {
            let hash = hash.to_lowercase();
            if torrents.remove(&hash).is_some() {
                delta.removed.push(hash);
            }
        }
    }
    Ok(delta)
}

/// 解析 `/torrents/files` 回包：单 hash 是 `[file,…]`，多 hash 是 `[[file,…],…]`。
/// 两种形态都要认，嵌套形态逐层摊平。
fn parse_files_value(obj: &Value) -> Option<Vec<(String, i64)>> {
    let arr = obj.as_array()?;
    let nested = arr.first().is_some_and(|v| v.is_array());
    let mut out = Vec::new();
    let mut push = |f: &Value| {
        if let Some(path) = f.get("name").and_then(|v| v.as_str()) {
            let size = f.get("size").and_then(|v| v.as_i64()).unwrap_or(0);
            out.push((path.to_string(), size));
        }
    };
    if nested {
        for inner in arr.iter().filter_map(|v| v.as_array()) {
            for f in inner {
                push(f);
            }
        }
    } else {
        for f in arr {
            push(f);
        }
    }
    Some(out)
}

/// tracker host 是否属于 `hosts` 里的站点。口径与“已在做种预筛”一致（`sites::host_matches`）：
/// `www.` 只是页面前缀，站点自己任意子域上的 tracker 都算本站。
///
/// 这里原来写成“相等或以 `.host` 结尾”，站点地址带 `www.` 时（`www.pthome.net`）
/// 永远匹配不上 `t.pthome.net` 这类 tracker，只能靠内置别名兜底；选 announce 和
/// 校验 `overrides.announceURL` 用的是同一套，改一处要同时改另一处。
pub fn announce_host_matches(tracker_host: &str, hosts: &[String]) -> bool {
    let tracker_host = tracker_host.to_lowercase();
    hosts
        .iter()
        .any(|w| crate::sites::host_matches(&tracker_host, &w.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Arc, Mutex};

    /// 极简 qB Web API 假服务器：一次只处理一条连接，够这些串行 API 用例用。
    /// 返回 `(HTTP 状态, 响应正文)`；请求记录放在 `seen` 里供断言。
    fn mock_qb<F>(seen: Arc<Mutex<Vec<String>>>, handler: F) -> String
    where
        F: Fn(&str, &str) -> (u16, String) + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock qb");
        let addr = listener.local_addr().expect("mock qb addr");
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let Ok(stream) = stream.try_clone() else {
                    continue;
                };
                let _ = handle_mock_connection(stream, &seen, &handler);
            }
        });
        format!("http://{addr}")
    }

    fn handle_mock_connection<F>(
        stream: TcpStream,
        seen: &Arc<Mutex<Vec<String>>>,
        handler: &F,
    ) -> std::io::Result<()>
    where
        F: Fn(&str, &str) -> (u16, String),
    {
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut request_line = String::new();
        reader.read_line(&mut request_line)?;
        let mut method = String::new();
        let mut path = String::new();
        let mut parts = request_line.split_whitespace();
        if let (Some(m), Some(p)) = (parts.next(), parts.next()) {
            method = m.to_string();
            path = p.to_string();
        }
        let mut content_length = 0usize;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line)?;
            if line == "\r\n" || line.is_empty() {
                break;
            }
            if let Some((name, value)) = line.split_once(':') {
                if name.eq_ignore_ascii_case("content-length") {
                    content_length = value.trim().parse().unwrap_or(0);
                }
            }
        }
        if content_length > 0 {
            let mut body = vec![0u8; content_length];
            reader.read_exact(&mut body)?;
        }
        seen.lock().unwrap().push(format!("{method} {path}"));
        let (status, body) = handler(&method, &path);
        let reason = match status {
            200 => "OK",
            204 => "No Content",
            400 => "Bad Request",
            404 => "Not Found",
            409 => "Conflict",
            _ => "Internal Server Error",
        };
        let mut response = format!(
            "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n",
            body.len()
        );
        response.push_str(&body);
        let mut writer = stream;
        writer.write_all(response.as_bytes())?;
        writer.flush()
    }

    fn test_client(base: &str) -> QBittorrent {
        QBittorrent::new(base, "admin", "pass").expect("client")
    }

    fn minimal_torrent() -> Vec<u8> {
        // 只为拿到非空 info hash；分片内容不参与 add 的 409 判定。
        b"d4:infod6:lengthi1e4:name4:test12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaaee"
            .to_vec()
    }

    #[test]
    fn login_accepts_204_and_rejects_wrong_password() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let base = mock_qb(seen.clone(), |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                // qB 5.2+：已有会话时回 204，不要求正文是 Ok.
                (204, String::new())
            } else {
                (200, "v5.3.0".into())
            }
        });
        let qb = test_client(&base);
        let version = qb.test_connection().expect("204 也算登录成功");
        assert!(version.contains("v5.3.0"), "{version}");
        assert_eq!(
            seen.lock()
                .unwrap()
                .iter()
                .filter(|p| p.contains("auth/login"))
                .count(),
            1,
            "登录成功后不应重复登录"
        );

        let seen = Arc::new(Mutex::new(Vec::new()));
        let base = mock_qb(seen, |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                (200, "Fails.".into())
            } else {
                (200, "v5.3.0".into())
            }
        });
        let err = test_client(&base)
            .test_connection()
            .unwrap_err()
            .to_string();
        assert!(err.contains("登录失败"), "{err}");
        assert!(err.contains("HTTP 200"), "{err}");
    }

    #[test]
    fn connect_error_names_webui_url_and_next_step() {
        // qB 没启动时最常见的现场：底层只有“由于目标计算机积极拒绝”，
        // 报错要直接说清连的是哪个 WebUI、下一步查什么。
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let base = format!("http://127.0.0.1:{port}");
        let err = format!(
            "{:#}",
            test_client(&base).test_connection().expect_err("qB 没启动")
        );
        assert!(err.contains(&base), "{err}");
        assert!(err.contains("连不上 qB WebUI"), "{err}");
        assert!(err.contains("确认 qBittorrent 已经启动"), "{err}");
    }

    #[test]
    fn errored_torrents_reads_filter_list_and_lowercases_hash() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let base = mock_qb(seen.clone(), |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                (200, "Ok.".into())
            } else if path.starts_with("/api/v2/torrents/info?filter=errored") {
                (
                    200,
                    r#"[{"hash":"ABC123","name":"Show.S01","state":"missingFiles","save_path":"Z:\\Download"}]"#
                        .into(),
                )
            } else {
                (404, String::new())
            }
        });
        let list = test_client(&base).errored_torrents().expect("列表");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].hash, "abc123");
        assert_eq!(list[0].name, "Show.S01");
        assert_eq!(list[0].state, "missingFiles");
        assert_eq!(list[0].save_path, "Z:\\Download");
        assert!(
            seen.lock()
                .unwrap()
                .iter()
                .any(|p| p.contains("filter=errored")),
            "要真的按 filter=errored 查，不能拉全量再自己筛"
        );
    }

    #[test]
    fn version_accepts_json_and_rejects_empty_body() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let base = mock_qb(seen, |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                (200, "Ok.".into())
            } else if path.starts_with("/api/v2/app/version") {
                (200, r#"{"version":"v4.6.2"}"#.into())
            } else {
                (404, String::new())
            }
        });
        let version = test_client(&base)
            .test_connection()
            .expect("JSON 版本可解析");
        assert!(version.contains("v4.6.2"), "{version}");

        let seen = Arc::new(Mutex::new(Vec::new()));
        let base = mock_qb(seen, |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                (200, "Ok.".into())
            } else {
                (200, String::new())
            }
        });
        let err = test_client(&base)
            .test_connection()
            .unwrap_err()
            .to_string();
        assert!(err.contains("回包是空的"), "{err}");
    }

    #[test]
    fn list_torrents_skips_records_without_hash_and_keeps_rich_fields() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let base = mock_qb(seen, |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                return (200, "Ok.".into());
            }
            if path.starts_with("/api/v2/torrents/info") {
                return (
                    200,
                    json!([
                        {
                            "hash": "ABCDEF",
                            "name": "Show.S01.1080p",
                            "save_path": "I:/Download",
                            "category": "tv",
                            "tags": "keep, boxsend",
                            "size": 123456,
                            "progress": 0.75,
                            "tracker": "https://tracker.hdsky.me/announce.php?passkey=x",
                            "added_on": 1700000000
                        },
                        {"name": "no-hash-must-be-skipped"},
                        {"hash": "", "name": "empty-hash-must-be-skipped"}
                    ])
                    .to_string(),
                );
            }
            (404, String::new())
        });
        let list = test_client(&base).list_torrents().expect("解析清单");
        assert_eq!(list.len(), 1);
        let t = &list[0];
        assert_eq!(t.hash, "abcdef");
        assert_eq!(t.name, "Show.S01.1080p");
        assert_eq!(t.total_size, 123456);
        assert_eq!(t.progress, 0.75);
        assert_eq!(t.tags, vec!["keep", "boxsend"]);
        assert_eq!(t.tracker_hosts, vec!["tracker.hdsky.me"]);
        assert_eq!(t.added_on, 1_700_000_000);
    }

    #[test]
    fn existing_hashes_pages_past_the_50000_item_limit() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let base = mock_qb(seen.clone(), |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                return (200, "Ok.".into());
            }
            if !path.starts_with("/api/v2/torrents/info") {
                return (404, String::new());
            }
            let offset = path
                .split("offset=")
                .nth(1)
                .and_then(|v| v.split('&').next())
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0);
            // 第一页整 50,000 条，第二页只剩 1 条；总计 50,001。
            let (start, end) = if offset == 0 {
                (0, 50_000)
            } else if offset == 50_000 {
                (50_000, 50_001)
            } else {
                (50_001, 50_001)
            };
            let page: Vec<Value> = (start..end)
                .map(|i| json!({"hash": format!("h{i:05}"), "tracker": "https://tracker.example/announce"}))
                .collect();
            (200, Value::Array(page).to_string())
        });
        let hashes = test_client(&base).existing_hashes().expect("分页取全量");
        assert_eq!(hashes.len(), 50_001);
        assert!(hashes.contains("h00000"));
        assert!(hashes.contains("h50000"));
        let paths = seen.lock().unwrap().clone();
        assert!(
            paths.iter().any(|p| p.contains("offset=0")),
            "缺少第一页请求：{paths:?}"
        );
        assert!(
            paths.iter().any(|p| p.contains("offset=50000")),
            "缺少第二页请求：{paths:?}"
        );
    }

    #[test]
    fn torrent_exists_checks_only_requested_hash() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let base = mock_qb(seen.clone(), |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                return (200, "Ok.".into());
            }
            if path.contains("hashes=abc") {
                return (200, json!([{"hash": "abc"}]).to_string());
            }
            if path.contains("hashes=missing") {
                return (200, "[]".into());
            }
            (404, String::new())
        });
        let qb = test_client(&base);
        assert!(qb.torrent_exists("abc").expect("存在查询"));
        assert!(!qb.torrent_exists("missing").expect("不存在查询"));
        let paths = seen.lock().unwrap().clone();
        assert!(
            paths.iter().all(|p| !p.contains("limit=50000")),
            "不应再拉全量列表：{paths:?}"
        );
        assert!(
            paths.iter().any(|p| p.contains("hashes=abc")),
            "缺少单 hash 查询：{paths:?}"
        );
    }

    #[test]
    fn torrent_exists_fails_closed_on_http_error() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let base = mock_qb(seen, |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                return (200, "Ok.".into());
            }
            (500, "boom".into())
        });
        let err = test_client(&base)
            .torrent_exists("abc")
            .unwrap_err()
            .to_string();
        assert!(err.contains("HTTP 500"), "{err}");
    }

    #[test]
    fn torrent_progress_fails_closed_on_qb_trouble() {
        // 2026-12-21 现场：qB 忙碌时 info 查询失败，旧版 `.ok()?` 把失败折成
        // None，回访层把 21 条做种中的种子误记「下载器里已找不到」。
        // 现在 HTTP 错误必须带 Err 上抛，由调用方记“查下载器进度失败”。
        let seen = Arc::new(Mutex::new(Vec::new()));
        let base = mock_qb(seen, |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                return (200, "Ok.".into());
            }
            if path.contains("hashes=busy") {
                return (500, "server busy".into());
            }
            if path.contains("hashes=ok") {
                return (
                    200,
                    json!([{"hash": "ok", "progress": 1.0, "state": "stalledUP"}]).to_string(),
                );
            }
            if path.contains("hashes=absent") {
                return (200, json!([{"hash": "someone-else"}]).to_string());
            }
            (404, String::new())
        });
        let qb = test_client(&base);
        let err = qb.torrent_progress("busy").unwrap_err().to_string();
        assert!(err.contains("HTTP 500"), "查询失败必须报错：{err}");
        let ok = qb
            .torrent_progress("ok")
            .expect("正常查询")
            .expect("应找到");
        assert_eq!(ok, (1.0, "stalledUP".to_string()));
        assert!(
            qb.torrent_progress("absent").expect("正常查询").is_none(),
            "200 且列表里确实没有这条才是 None"
        );
    }

    #[test]
    fn files_falls_back_to_hash_and_remembers_the_working_param() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let base = mock_qb(seen.clone(), |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                return (200, "Ok.".into());
            }
            if path.contains("hashes=") {
                return (400, String::new());
            }
            if path.contains("hash=") {
                return (
                    200,
                    json!([{"name": "Pack/a.mkv", "size": 100}]).to_string(),
                );
            }
            (404, String::new())
        });
        let qb = test_client(&base);
        let first = qb.torrent_files("abc").expect("hash 参数回退");
        assert_eq!(first, vec![("Pack/a.mkv".to_string(), 100)]);
        // 第一次先撞 hashes 再试 hash；第二次因为记住了参数，只发一次 hash。
        let before = seen.lock().unwrap().len();
        let second = qb.torrent_files("def").expect("复用记住的参数");
        assert_eq!(second, first);
        let after = seen.lock().unwrap().len();
        assert_eq!(after - before, 1, "第二次不应再撞 hashes");
        assert!(seen.lock().unwrap().last().unwrap().contains("hash=def"));
    }

    #[test]
    fn tracker_info_keeps_status_and_turns_it_into_an_honest_note() {
        let text = r#"[
            {"url":"https://tracker.example/announce.php?passkey=x","status":2,"msg":"","num_seeds":3,"num_leeches":14,"num_downloaded":20},
            {"url":"** [DHT] **","status":0}
        ]"#;
        let infos = parse_tracker_entries(text).expect("解析 tracker 快照");
        assert_eq!(infos.len(), 1);
        assert_eq!(infos[0].status, 2);
        assert_eq!(infos[0].num_seeds, 3);
        assert!(tracker_status_note(&infos).contains("tracker 已回包"));
        assert!(tracker_status_note(&infos).contains("做种 3 / 下载 14"));
        assert!(tracker_confirms_seeding(&infos));

        let pending = vec![TrackerInfo {
            url: "https://tracker.example/announce".into(),
            status: 1,
            message: String::new(),
            num_seeds: -1,
            num_leeches: -1,
            num_downloaded: -1,
        }];
        assert_eq!(tracker_status_note(&pending), "tracker 还没回包");
        assert!(!tracker_confirms_seeding(&pending));

        let broken = vec![TrackerInfo {
            url: "https://tracker.example/announce".into(),
            status: 4,
            message: "stream truncated".into(),
            num_seeds: -1,
            num_leeches: -1,
            num_downloaded: -1,
        }];
        assert_eq!(
            tracker_status_note(&broken),
            "tracker 报错：stream truncated"
        );

        let banned = vec![TrackerInfo {
            url: "https://tracker.example/announce".into(),
            status: 4,
            message: "Banned Client".into(),
            num_seeds: -1,
            num_leeches: -1,
            num_downloaded: -1,
        }];
        assert!(tracker_is_banned(&banned));
        assert!(!tracker_is_banned(&broken));
        let banned_note = tracker_status_note(&banned);
        assert!(banned_note.contains("拒绝当前客户端"), "{banned_note}");
        assert!(banned_note.contains("Banned Client"), "{banned_note}");
        assert!(banned_note.contains("换站点允许的客户端"), "{banned_note}");
        assert!(!tracker_confirms_seeding(&banned));
        // 别站 tracker 拒绝不能盖过目标站已经 status=2 的事实。
        let mixed = vec![banned[0].clone(), infos[0].clone()];
        assert!(tracker_status_note(&mixed).contains("tracker 已回包"));
    }

    #[test]
    fn tracker_endpoint_status_2_overrides_top_level_not_contacted() {
        // qB 5.3 实测：顶层 status=1，但 endpoints 里有一条 status=2 已经回包
        let text = r#"[
            {"url":"https://tracker.example/announce.php?passkey=x","status":1,
             "num_seeds":-1,"num_leeches":-1,"num_downloaded":-1,
             "endpoints":[
                {"status":4,"msg":"timed out","num_seeds":-1,"num_leeches":-1},
                {"status":2,"msg":"","num_seeds":1,"num_leeches":14,"num_downloaded":20}
             ]}
        ]"#;
        let infos = parse_tracker_entries(text).expect("解析 tracker endpoints");
        assert_eq!(infos[0].status, 2);
        assert_eq!(infos[0].num_seeds, 1);
        assert_eq!(infos[0].num_leeches, 14);
        assert!(tracker_confirms_seeding(&infos));
        assert!(tracker_status_note(&infos).contains("做种 1 / 下载 14"));
    }

    #[test]
    fn sync_patch_keeps_fields_missing_from_delta() {
        let mut t = LocalTorrent::new(
            "aaa",
            None,
            "Show.S01.1080p",
            "I:/Download",
            Some("tv"),
            vec!["keep".into()],
            100,
            0.5,
            vec!["old.example".into()],
            10,
        );
        let changed = apply_local_patch(
            &mut t,
            &json!({
                "progress": 1.0,
                "tracker": "https://new.example/announce.php?passkey=x"
            }),
        );
        assert!(changed);
        assert_eq!(t.name, "Show.S01.1080p");
        assert_eq!(t.save_path, "I:/Download");
        assert_eq!(t.category.as_deref(), Some("tv"));
        assert_eq!(t.tags, vec!["keep"]);
        assert_eq!(t.total_size, 100);
        assert_eq!(t.progress, 1.0);
        assert_eq!(t.tracker_hosts, vec!["new.example"]);
        assert_eq!(t.added_on, 10);
    }

    #[test]
    fn sync_merge_adds_updates_and_removes() {
        let mut map = HashMap::from([
            (
                "aaa".to_string(),
                LocalTorrent::new("aaa", None, "A", "/a", None, vec![], 10, 0.5, vec![], 1),
            ),
            (
                "bbb".to_string(),
                LocalTorrent::new("bbb", None, "B", "/b", None, vec![], 20, 0.5, vec![], 2),
            ),
        ]);
        let value = json!({
            "rid": 2,
            "torrents": {
                "aaa": {"progress": 1.0},
                "ccc": {
                    "name": "C",
                    "save_path": "/c",
                    "size": 30,
                    "progress": 1.0,
                    "added_on": 3,
                    "tracker": "https://c.example/announce"
                }
            },
            "torrents_removed": ["bbb"]
        });
        let delta = apply_sync(&mut map, &value).expect("合并增量");
        assert_eq!(delta.changed.len(), 2, "aaa 更新 + ccc 新增");
        assert!(delta.changed.contains_key("aaa"));
        assert!(delta.changed.contains_key("ccc"));
        assert_eq!(delta.removed, vec!["bbb".to_string()]);
        assert_eq!(map.len(), 2);
        assert_eq!(map["aaa"].name, "A");
        assert_eq!(map["aaa"].progress, 1.0);
        assert!(!map.contains_key("bbb"));
        assert_eq!(map["ccc"].name, "C");
        assert_eq!(map["ccc"].total_size, 30);
    }

    #[test]
    fn sync_patch_log_roundtrip_merges_updates_and_removals() {
        let dir = std::env::temp_dir().join(format!(
            "bsend-qb-patch-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("建临时缓存目录");
        let (_, snapshot_path, patch_path) = sync_cache_paths(&dir, "http://127.0.0.1:9091");
        let base = HashMap::from([
            (
                "aaa".to_string(),
                LocalTorrent::new("aaa", None, "A", "/a", None, vec![], 10, 0.5, vec![], 1),
            ),
            (
                "bbb".to_string(),
                LocalTorrent::new("bbb", None, "B", "/b", None, vec![], 20, 0.5, vec![], 2),
            ),
        ]);
        save_fresh_sync_cache(
            &snapshot_path,
            &patch_path,
            "http://127.0.0.1:9091",
            7,
            &base,
        )
        .expect("写基础快照");
        let mut log = load_sync_patch_log(&patch_path, "http://127.0.0.1:9091").expect("读日志");

        let updated = LocalTorrent::new("aaa", None, "A", "/a", None, vec![], 10, 1.0, vec![], 1);
        let added = LocalTorrent::new("ccc", None, "C", "/c", None, vec![], 30, 1.0, vec![], 3);
        let mut changed = HashMap::new();
        changed.insert("aaa".to_string(), updated.clone());
        changed.insert("ccc".to_string(), added.clone());
        let mut merged = base.clone();
        merged.insert("aaa".to_string(), updated);
        merged.insert("ccc".to_string(), added);
        merged.remove("bbb");
        persist_sync_delta(
            &snapshot_path,
            &patch_path,
            "http://127.0.0.1:9091",
            7,
            &mut log,
            &merged,
            SyncPatch {
                torrents: changed,
                removed: vec!["bbb".to_string()],
            },
        )
        .expect("写补丁");

        let base = load_sync_snapshot(&snapshot_path, "http://127.0.0.1:9091").expect("读快照");
        let log = load_sync_patch_log(&patch_path, "http://127.0.0.1:9091").expect("读补丁");
        assert_eq!(base.generation, 7);
        assert_eq!(log.generation, 7, "补丁必须和基础快照同代次");
        assert_eq!(log.patches.len(), 1);
        let mut torrents = base.torrents;
        apply_patch_log(&mut torrents, &log);
        assert_eq!(torrents.len(), 2);
        assert_eq!(torrents["aaa"].progress, 1.0);
        assert!(torrents.contains_key("ccc"));
        assert!(!torrents.contains_key("bbb"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sync_patch_log_compacts_only_above_threshold() {
        assert!(!should_compact_sync_log(SYNC_PATCH_MAX_BYTES));
        assert!(should_compact_sync_log(SYNC_PATCH_MAX_BYTES + 1));
    }

    #[test]
    fn sync_new_torrent_without_name_or_size_is_rejected() {
        let mut map = HashMap::new();
        let err = apply_sync(&mut map, &json!({"torrents": {"ccc": {"progress": 1.0}}}))
            .unwrap_err()
            .to_string();
        assert!(err.contains("缺 name/size"), "{err}");
        assert!(map.is_empty(), "残缺新种不能进快照");
    }

    #[test]
    fn sync_full_snapshot_rejects_partial_record() {
        let err = snapshot_from_sync(&json!({
            "torrents": {
                "aaa": {"name": "A"},
                "bbb": {"name": "B", "size": 2}
            }
        }))
        .unwrap_err()
        .to_string();
        assert!(err.contains("缺 name/size"), "{err}");
    }

    #[test]
    fn cached_list_skips_cursor_when_snapshot_write_fails() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let base = mock_qb(seen, |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                return (200, "Ok.".into());
            }
            if path.contains("/sync/maindata?rid=0") {
                return (
                    200,
                    json!({
                        "rid": 1,
                        "torrents": {
                            "aaa": {"name": "A", "save_path": "/a", "size": 10}
                        }
                    })
                    .to_string(),
                );
            }
            (404, String::new())
        });
        let cache = std::env::temp_dir().join(format!(
            "bsend-qb-sync-blocked-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let (state_path, snapshot_path, _) = sync_cache_paths(&cache, &base);
        std::fs::create_dir_all(&snapshot_path).expect("用目录占住快照文件名");
        let qb = test_client(&base);
        let list = qb
            .list_torrents_cached(&cache)
            .expect("缓存写失败不能拖垮扫描");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].hash, "aaa");
        assert!(
            !state_path.exists(),
            "快照没落盘就不能推进 rid，否则下一轮会丢这段变更"
        );
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn sync_shrink_guard_blocks_partial_qb_snapshot() {
        // qB 刚启动先回一小部分：40,000 → 30,000 必须拦住，旧缓存不许被覆盖。
        let err = sync_shrink_guard(40_000, 30_000, false).expect("缩水 25% 要拦");
        assert!(err.contains("40000"), "{err}");
        assert!(err.contains("30000"), "{err}");
        assert!(err.contains("BOX_SEND_ALLOW_QB_SHRINK=1"), "{err}");
        // 删掉不超过 10% 是正常波动，不拦。
        assert!(sync_shrink_guard(40_000, 36_000, false).is_none());
        assert!(sync_shrink_guard(40_000, 39_000, false).is_none());
        // 小库不套这个规则：几百条的站删几十条也可能是正常清理。
        assert!(sync_shrink_guard(400, 100, false).is_none());
        // 确认真删了这么多时，显式放行。
        assert!(sync_shrink_guard(40_000, 30_000, true).is_none());
    }

    #[test]
    fn list_torrents_cached_uses_delta_and_removals() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let rid = Arc::new(Mutex::new(0i64));
        let mock_rid = Arc::clone(&rid);
        let base = mock_qb(seen.clone(), move |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                return (200, "Ok.".into());
            }
            if !path.contains("/sync/maindata?rid=") {
                return (404, String::new());
            }
            let req_rid = path
                .split("rid=")
                .nth(1)
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(0);
            let mut current = mock_rid.lock().unwrap();
            if req_rid == 0 {
                *current = 1;
                return (
                    200,
                    json!({
                        "rid": 1,
                        "torrents": {
                            "aaa": {
                                "name": "A",
                                "save_path": "/a",
                                "size": 10,
                                "progress": 0.5,
                                "added_on": 1,
                                "tracker": "https://old.example/announce"
                            },
                            "bbb": {
                                "name": "B",
                                "save_path": "/b",
                                "size": 20,
                                "progress": 0.5,
                                "added_on": 2,
                                "tracker": "https://old.example/announce"
                            }
                        }
                    })
                    .to_string(),
                );
            }
            if req_rid == 1 {
                *current = 2;
                return (
                    200,
                    json!({
                        "rid": 2,
                        "torrents": {
                            "aaa": {"progress": 1.0, "tracker": "https://new.example/announce"},
                            "ccc": {
                                "name": "C",
                                "save_path": "/c",
                                "size": 30,
                                "progress": 1.0,
                                "added_on": 3,
                                "tracker": "https://c.example/announce"
                            }
                        },
                        "torrents_removed": ["bbb"]
                    })
                    .to_string(),
                );
            }
            if req_rid == 2 {
                *current = 3;
                return (200, json!({"rid": 3}).to_string());
            }
            if req_rid == 3 {
                *current = 4;
                return (
                    200,
                    json!({
                        "rid": 4,
                        "full_update": true,
                        "torrents": {
                            "aaa": {
                                "name": "A",
                                "save_path": "/a",
                                "size": 10,
                                "progress": 1.0,
                                "added_on": 1,
                                "tracker": "https://new.example/announce"
                            }
                        }
                    })
                    .to_string(),
                );
            }
            *current = 5;
            (200, json!({"rid": 5}).to_string())
        });

        let cache = std::env::temp_dir().join(format!(
            "bsend-qb-sync-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let qb = test_client(&base);
        let first = qb.list_torrents_cached(&cache).expect("首次全量");
        assert_eq!(first.len(), 2);
        assert!(first.iter().any(|t| t.hash == "aaa"));

        let second = qb.list_torrents_cached(&cache).expect("第二次增量");
        assert_eq!(second.len(), 2);
        let aaa = second.iter().find(|t| t.hash == "aaa").expect("aaa");
        assert_eq!(aaa.name, "A", "增量缺 name 时必须保留旧值");
        assert_eq!(aaa.progress, 1.0);
        assert_eq!(aaa.tracker_hosts, vec!["new.example"]);
        assert!(second.iter().all(|t| t.hash != "bbb"));
        assert!(second.iter().any(|t| t.hash == "ccc"));

        let third = qb.list_torrents_cached(&cache).expect("第三次空增量");
        assert_eq!(third.len(), 2);
        let fourth = qb
            .list_torrents_cached(&cache)
            .expect("full_update 整体替换");
        assert_eq!(fourth.len(), 1, "full_update 必须丢掉快照里多余的旧种");
        assert_eq!(fourth[0].hash, "aaa");
        let fifth = qb.list_torrents_cached(&cache).expect("替换后的空增量");
        assert_eq!(fifth.len(), 1);
        assert_eq!(*rid.lock().unwrap(), 5);
        let paths = seen.lock().unwrap().clone();
        assert!(
            paths.iter().all(|p| !p.contains("limit=50000")),
            "缓存命中时不应再拉全量列表：{paths:?}"
        );
        let _ = std::fs::remove_dir_all(&cache);
    }

    #[test]
    fn trackers_falls_back_to_infohash_and_filters_non_http_entries() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let base = mock_qb(seen.clone(), |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                return (200, "Ok.".into());
            }
            if path.contains("/torrents/trackers?hash=") {
                return (400, String::new());
            }
            if path.contains("/torrents/trackers?infohash=") {
                return (
                    200,
                    json!([
                        {"url": "https://tracker.hdsky.me/announce.php?passkey=x"},
                        {"url": "http://tracker2.example/announce"},
                        {"url": "** [DHT] **"},
                        {"url": "udp://tracker.example:80/announce"}
                    ])
                    .to_string(),
                );
            }
            (404, String::new())
        });
        let urls = test_client(&base).trackers("abc").expect("infohash 回退");
        assert_eq!(
            urls,
            vec![
                "https://tracker.hdsky.me/announce.php?passkey=x",
                "http://tracker2.example/announce"
            ]
        );
        assert!(seen
            .lock()
            .unwrap()
            .iter()
            .any(|p| p.contains("/torrents/trackers?hash=abc")));
        assert!(seen
            .lock()
            .unwrap()
            .iter()
            .any(|p| p.contains("/torrents/trackers?infohash=abc")));
    }

    #[test]
    fn add_conflict_marks_already_without_touching_existing_torrent() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let base = mock_qb(seen.clone(), |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                return (200, "Ok.".into());
            }
            if path.starts_with("/api/v2/torrents/add") {
                return (409, String::new());
            }
            (404, String::new())
        });
        let res = test_client(&base)
            .add_torrent_new_only(
                &minimal_torrent(),
                "x.torrent",
                "I:/Download",
                None,
                true,
                0,
                true,
                None,
            )
            .expect("409 是已存在，不是失败");
        assert!(res.already);
        assert!(!res.id.is_empty());
        assert!(res.note.contains("同 hash"), "{}", res.note);
        assert_non_mutating_calls(&seen.lock().unwrap(), "/api/v2/torrents/");
    }

    #[test]
    fn add_zero_success_count_is_an_error_not_a_silent_accept() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let base = mock_qb(seen, |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                return (200, "Ok.".into());
            }
            if path.starts_with("/api/v2/torrents/add") {
                return (200, r#"{"success_count":0,"failure_count":1}"#.into());
            }
            (404, String::new())
        });
        let err = test_client(&base)
            .add_torrent_new_only(
                b"not-a-torrent",
                "x.torrent",
                "I:/Download",
                None,
                true,
                0,
                true,
                None,
            )
            .unwrap_err()
            .to_string();
        assert!(err.contains("success_count"), "{err}");
    }

    #[test]
    fn add_missing_count_or_non_json_body_is_an_error() {
        for (body, expected) in [
            (r#"{"failure_count":0}"#, "success_count"),
            ("<html>login</html>", "JSON"),
        ] {
            let seen = Arc::new(Mutex::new(Vec::new()));
            let body = body.to_string();
            let base = mock_qb(seen, move |_, path| {
                if path.starts_with("/api/v2/auth/login") {
                    return (200, "Ok.".into());
                }
                if path.starts_with("/api/v2/torrents/add") {
                    return (200, body.clone());
                }
                (404, String::new())
            });
            let err = test_client(&base)
                .add_torrent_new_only(
                    b"not-a-torrent",
                    "x.torrent",
                    "I:/Download",
                    None,
                    true,
                    0,
                    true,
                    None,
                )
                .unwrap_err()
                .to_string();
            assert!(err.contains(expected), "{err}");
        }
    }

    #[test]
    fn export_rejects_non_bittorrent_body() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let base = mock_qb(seen, |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                return (200, "Ok.".into());
            }
            if path.starts_with("/api/v2/torrents/export") {
                return (200, "this is not a torrent".into());
            }
            (404, String::new())
        });
        let err = test_client(&base)
            .export_torrent("abc")
            .unwrap_err()
            .to_string();
        assert!(err.contains("不是有效 .torrent"), "{err}");
    }

    #[test]
    fn stop_falls_back_to_legacy_pause_on_404() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let base = mock_qb(seen.clone(), |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                return (200, "Ok.".into());
            }
            if path.ends_with("/torrents/stop") {
                return (404, String::new());
            }
            if path.ends_with("/torrents/pause") {
                return (200, String::new());
            }
            (404, String::new())
        });
        test_client(&base)
            .set_paused(&["abc"], true)
            .expect("旧版 pause 兜底");
        let log = seen.lock().unwrap();
        assert!(log.iter().any(|p| p.ends_with("/torrents/stop")));
        assert!(log.iter().any(|p| p.ends_with("/torrents/pause")));
    }

    #[test]
    fn all_tracker_urls_collects_non_empty_trackers() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let base = mock_qb(seen.clone(), |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                return (200, "Ok.".into());
            }
            if path.starts_with("/api/v2/torrents/info") {
                return (
                    200,
                    json!([
                        {"hash": "a", "tracker": "https://a.example/announce"},
                        {"hash": "b", "tracker": ""},
                        {"hash": "c"},
                        {"hash": "d", "tracker": "https://d.example/announce"}
                    ])
                    .to_string(),
                );
            }
            (404, String::new())
        });
        let urls = test_client(&base).all_tracker_urls().expect("读 tracker");
        assert_eq!(
            urls,
            vec![
                "https://a.example/announce".to_string(),
                "https://d.example/announce".to_string()
            ]
        );
        assert!(seen
            .lock()
            .unwrap()
            .iter()
            .any(|p| p.contains("/torrents/info?limit=50000")));
    }

    #[test]
    fn torrent_names_handles_empty_bad_json_and_missing_size() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let base = mock_qb(seen.clone(), |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                return (200, "Ok.".into());
            }
            if path.starts_with("/api/v2/torrents/info") {
                return (
                    200,
                    json!([
                        {"hash": "a", "name": "Pack", "size": 100},
                        {"hash": "b", "name": "NoSize"},
                        {"hash": "c", "size": 50}
                    ])
                    .to_string(),
                );
            }
            (404, String::new())
        });
        let qb = test_client(&base);
        assert!(qb.torrent_names(&[]).is_empty(), "空输入不该发请求");
        assert!(seen.lock().unwrap().is_empty(), "空输入却发了请求");
        let names = qb.torrent_names(&["a".into(), "b".into()]);
        assert_eq!(names.len(), 2);
        assert_eq!(names[0], ("Pack".into(), 100));
        assert_eq!(names[1], ("NoSize".into(), 0));

        let bad = mock_qb(Arc::new(Mutex::new(Vec::new())), |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                return (200, "Ok.".into());
            }
            (200, "not-json".into())
        });
        assert!(
            test_client(&bad).torrent_names(&["a".into()]).is_empty(),
            "坏 JSON 只返回空表，不 panic"
        );
    }

    #[test]
    fn torrent_content_path_filters_empty_values() {
        let good = mock_qb(Arc::new(Mutex::new(Vec::new())), |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                return (200, "Ok.".into());
            }
            (
                200,
                json!([{"hash":"a","content_path":"/downloads/Pack"}]).to_string(),
            )
        });
        assert_eq!(
            test_client(&good)
                .torrent_content_path("a")
                .expect("能查到")
                .as_deref(),
            Some("/downloads/Pack")
        );

        let empty = mock_qb(Arc::new(Mutex::new(Vec::new())), |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                return (200, "Ok.".into());
            }
            (200, json!([{"hash":"a","content_path":""}]).to_string())
        });
        assert_eq!(
            test_client(&empty)
                .torrent_content_path("a")
                .expect("能查到"),
            None
        );
    }

    #[test]
    fn set_download_limit_and_remove_torrent_use_expected_endpoints() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let base = mock_qb(seen.clone(), |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                return (200, "Ok.".into());
            }
            (200, "Ok.".into())
        });
        let qb = test_client(&base);
        qb.set_download_limit("abc", 1024).expect("限速接口");
        qb.remove_torrent("abc", true).expect("删除接口");
        let log = seen.lock().unwrap();
        assert!(log
            .iter()
            .any(|p| p.ends_with("/torrents/setDownloadLimit")));
        assert!(log.iter().any(|p| p.ends_with("/torrents/delete")));
        assert!(!log.iter().any(|p| p.contains("/torrents/add")));
    }

    #[test]
    fn torrent_files_many_skips_failures_and_reports_progress() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let base = mock_qb(seen, |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                return (200, "Ok.".into());
            }
            if path.starts_with("/api/v2/torrents/files") {
                if path.contains("h1") || path.contains("h3") {
                    return (200, r#"[{"name":"Pack/a.mkv","size":10}]"#.into());
                }
                return (400, String::new());
            }
            (404, String::new())
        });
        let hashes = vec!["h1".to_string(), "h2".to_string(), "h3".to_string()];
        let mut progress = Vec::new();
        let files = test_client(&base).torrent_files_many(&hashes, 2, |done, total, ok| {
            progress.push((done, total, ok))
        });
        assert_eq!(files.len(), 2, "失败的 h2 不能进结果");
        assert_eq!(files["h1"], vec![("Pack/a.mkv".into(), 10)]);
        assert_eq!(files["h3"], vec![("Pack/a.mkv".into(), 10)]);
        assert_eq!(progress.len(), 3, "每条都要回调一次");
        assert_eq!(progress.iter().filter(|p| !p.2).count(), 1);
        assert_eq!(progress.last().map(|p| (p.0, p.1)), Some((3, 3)));
    }

    fn assert_non_mutating_calls(log: &[String], prefix: &str) {
        // 同 hash 已存在时只允许一次 add 探测和读接口；任何删除/改 tracker/改限速都不能出现。
        let mut add_calls = 0;
        for call in log {
            if !call.contains(prefix) {
                continue;
            }
            if call.contains("/add") {
                add_calls += 1;
                continue;
            }
            assert!(
                call.contains("/info") || call.contains("/files") || call.contains("/trackers"),
                "不该出现写接口：{call}"
            );
        }
        assert_eq!(add_calls, 1, "409 只该探测一次 add");
    }

    #[test]
    fn announce_host_matching_ignores_www_and_accepts_site_subdomains() {
        let hosts = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // 站点地址带 www. 时，站点自己子域上的 tracker 也算本站
        assert!(announce_host_matches(
            "t.pthome.net",
            &hosts(&["www.pthome.net"])
        ));
        assert!(announce_host_matches(
            "pttracker6.tjupt.org",
            &hosts(&["www.tjupt.org"])
        ));
        assert!(announce_host_matches(
            "tracker.luckpt.de",
            &hosts(&["luckpt.de", "tracker.luckpt.de"])
        ));
        // 别的站的子域不算，反过来站点域也不算 tracker 子域
        assert!(!announce_host_matches(
            "tracker.pterclub.com",
            &hosts(&["www.pterclub.net"])
        ));
        assert!(!announce_host_matches(
            "pterclub.com",
            &hosts(&["tracker.pterclub.com"])
        ));
        assert!(!announce_host_matches("tracker.a.com", &hosts(&[])));
        // 配置里大小写不敏感
        assert!(announce_host_matches(
            "t.PTHOME.net",
            &hosts(&["WWW.Pthome.Net"])
        ));
    }

    #[test]
    fn announce_for_hosts_recognizes_already_seeded_tracker() {
        // qB 里已挂着该站独立主机 tracker（正在做种）：按合并后的 host 清单能取到 announce，
        // 不会把已做种内容重复算成缺口。
        let seen = Arc::new(Mutex::new(Vec::new()));
        let tracker = "https://a.x-anime.cc/announce?passkey=abc";
        let base = mock_qb(seen.clone(), move |_, path| {
            if path.starts_with("/api/v2/auth/login") {
                return (204, String::new());
            }
            if path.starts_with("/api/v2/torrents/info") {
                return (200, json!([{ "tracker": tracker }]).to_string());
            }
            (404, String::new())
        });
        let qb = test_client(&base);
        let hosts = vec!["mua.xloli.cc".to_string(), "a.x-anime.cc".to_string()];
        let got = qb.announce_for_hosts(&hosts);
        assert_eq!(got.as_deref(), Some(tracker));
    }

    #[test]
    fn add_form_uses_seed_mode_for_skip_checking() {
        let f = add_form_fields(r"I:\Download", None, true, 0, false, Some("Original"));
        let get = |k: &str| f.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str());
        assert_eq!(get("skip_checking"), Some("true"));
        assert_eq!(get("seedMode"), Some("true"));
        assert_eq!(get("started"), Some("true"));
        // 引擎加种统一带 Boxsend 标签（下载器里可筛）
        assert_eq!(get("tags"), Some(BOXSEND_TAG));
        assert_eq!(get("stopped"), Some("false"));
        assert_eq!(get("contentLayout"), Some("Original"));
    }

    #[test]
    fn single_tracker_field_is_used_as_host() {
        // 实机 qB 5.3 形态：只有 tracker（当前那条 announce），没有 tracker_hosts/trackers
        let t = json!({
            "hash": "D4502B049F04AFFC70F6D2C76483717F6F709E01",
            "infohash_v2": "",
            "name": "Some.Release.1080p-GROUP",
            "save_path": "I:/Download",
            "category": "",
            "tags": "",
            "size": 105,
            "progress": 1.0,
            "tracker": "https://tracker.hdsky.me/announce.php?passkey=abc"
        });
        let lt = parse_torrent(&t).expect("能解析");
        assert_eq!(lt.hash, "d4502b049f04affc70f6d2c76483717f6f709e01");
        assert_eq!(lt.hash_v2, None, "空串不是 v2 hash");
        assert_eq!(lt.tracker_hosts, vec!["tracker.hdsky.me"]);
    }

    #[test]
    fn richer_fields_win_over_single_tracker() {
        // 新版若回数组就用数组（多站并集才准）；老版 trackers 串次之
        let arr = json!({
            "hash": "aa", "size": 1, "progress": 1.0,
            "tracker_hosts": ["HDSky.ME", "pterclub.net"],
            "tracker": "https://unused.example/announce"
        });
        assert_eq!(
            parse_torrent(&arr).unwrap().tracker_hosts,
            vec!["hdsky.me", "pterclub.net"]
        );
        let pipe = json!({
            "hash": "bb", "size": 1, "progress": 1.0,
            "trackers": "https://tracker.pterclub.net/announce|udp://x.example:80/announce",
            "tracker": "https://unused.example/announce"
        });
        assert_eq!(
            parse_torrent(&pipe).unwrap().tracker_hosts,
            vec!["tracker.pterclub.net", "x.example"]
        );
    }

    #[test]
    fn pseudo_trackers_are_ignored() {
        // 无 HTTP tracker 的种子：qB 的占位符解析不出 host → 空列表（后续按无 tracker 处理）
        let t = json!({
            "hash": "cc", "size": 1, "progress": 1.0, "tracker": "** [DHT] **"
        });
        assert!(parse_torrent(&t).unwrap().tracker_hosts.is_empty());
    }

    #[test]
    fn record_without_hash_is_skipped() {
        assert!(parse_torrent(&json!({"name": "x"})).is_none());
    }
}
