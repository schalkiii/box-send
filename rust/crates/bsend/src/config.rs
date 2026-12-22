//! 配置加载：直接吃 GUI 版的 `boxsend.json` + `cookies.json`，不引入第二份配置格式
//! （同一台机器上 Swift 版和 Rust 版可以共用一套配置）。
//! 字段名与 Swift `Models/Config.swift` 一致；只认辅种需要的那些，其余字段忽略。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cookiecloud::CookieCloudSettings;
use crate::sites::{extra_announce_hosts, nexusphp::DEFAULT_UA, url_host, Framework};

/// 转种臂模式：v1 只出草稿报告（列「这段内容可以在哪些站发、预计参数」），不真上传。
/// 上传涉及目标站表单适配（148 站每家一套），是 Rust 版 R4 阶段的事。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReseedMode {
    Off,
    #[default]
    Draft,
}

/// 参与辅种的站点（已按 enabled/白名单/框架过滤）
#[derive(Debug, Clone)]
pub struct SiteConf {
    pub id: String,
    pub name: String,
    pub url: String,
    pub framework: Framework,
    /// overrides.searchURL（带 {name}/{imdb} 占位）
    pub search_url: Option<String>,
    pub api_key: Option<String>,
    /// 站点 announce 的 host 列表（小写，首个是页面 host）＝判断「这份文件已经在哪个站做种」
    pub announce_hosts: Vec<String>,
    /// 该站完整 tracker 地址（含个人 passkey）。第一次在该站发种前必须配置：
    /// 此时 qB 里还没有任何该站种子，无法从现有 tracker 里采集 passkey。
    pub announce_url: Option<String>,
    /// 上传页把海报放在独立字段时，字段名（如 ptlgs 的 `cover`）。
    /// 不是所有站都把图片放进简介，独立字段要从简介图片里抽一张填过去。
    pub poster_field: Option<String>,
    /// 上传页把截图放在独立字段时，字段名（如 ptlgs 的 `screenshots`）。
    /// 提交值一行一个 URL，不能只靠简介里的图。
    pub screenshot_field: Option<String>,
    /// overrides.usesAPIKey：站点声明用 API Key 鉴权（不一定等于上传走 JSON 接口）。
    pub uses_api_key: bool,
    /// overrides.apiKeyStyle：接口风格。目前只认 `peergo`（肉丝）。
    pub api_key_style: Option<String>,
    /// overrides.apiBase：JSON 接口根地址（如 `https://rousi.pro`）；空则用站点 url。
    pub api_base: Option<String>,
    /// overrides.uploadPath：上传页相对路径（默认 `upload.php`）。
    pub upload_path: Option<String>,
    /// overrides.uploadActionPath：传统表单提交路径（默认 `takeupload.php`）。
    pub upload_action_path: Option<String>,
    /// 该站专用代理地址（形如 `http://127.0.0.1:7890`）；不填或留空 = 直连，行为不变。
    /// 只影响这一个站的 HTTP 客户端，不影响 qB、CookieCloud 和其他站。
    pub proxy: Option<String>,
    /// 该站专用 User-Agent（`overrides.userAgent`）。Cloudflare 的 `cf_clearance`
    /// 与创建它时的浏览器 UA 绑定；不填时沿用全局 `userAgent`。
    pub user_agent: Option<String>,
    /// 该站页面请求改走系统 curl（`overrides.useCurl`）。个别站的 Cloudflare
    /// 只放行 curl/浏览器指纹，reqwest 的 rustls 指纹会被 Turnstile 拦。
    pub use_curl: bool,
    /// 只当目标站、不当源站（`overrides.sourceDisabled`）。站规禁止把本站种子
    /// 转到其他 tracker 时打开；仍可发布、审阅和挂回，但不参与源站扫描/反查。
    pub source_disabled: bool,
}

impl Default for SiteConf {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            url: String::new(),
            framework: Framework::NexusPHP,
            search_url: None,
            api_key: None,
            announce_hosts: Vec::new(),
            announce_url: None,
            poster_field: None,
            screenshot_field: None,
            uses_api_key: false,
            api_key_style: None,
            api_base: None,
            upload_path: None,
            upload_action_path: None,
            proxy: None,
            user_agent: None,
            use_curl: false,
            source_disabled: false,
        }
    }
}

impl SiteConf {
    /// tracker host 是否属于这个站（任一别名命中即可；子域算命中）
    pub fn matches_tracker(&self, tracker_host: &str) -> bool {
        self.announce_hosts
            .iter()
            .any(|h| crate::sites::host_matches(tracker_host, h))
    }

    /// 主 host（没配别名时就是它）
    pub fn primary_host(&self) -> &str {
        self.announce_hosts
            .first()
            .map(|s| s.as_str())
            .unwrap_or("")
    }
}

#[derive(Debug, Clone)]
pub struct DownloaderSettings {
    pub url: String,
    pub username: String,
    pub password: String,
    pub save_path: Option<String>,
    pub category: Option<String>,
    pub default_up_limit: i64,
    /// 按源站点 id 的上传限速（bytes/s）
    pub site_up_limits: HashMap<String, i64>,
}

/// 辅种节流与安全网参数。字段名跟 boxsend.json 的 assist 段一致，缺省值也一致。
#[derive(Debug, Clone)]
pub struct CoverageSettings {
    /// 参与辅种的站点白名单（空 = 全部启用的源站）
    pub site_ids: Vec<String>,
    pub per_site_interval_sec: f64,
    pub jitter_sec: f64,
    /// 目标站检索预算（对应 Swift roundBudget）
    pub search_budget: i32,
    /// 源站检索预算（源种定位）
    pub source_budget: i32,
    /// 转种上传预算（v1 草稿模式不消耗）
    pub upload_budget: i32,
    /// 「站内没检索到」记几天，期内不再重搜
    pub miss_ttl_days: i64,
    /// 源种定位 miss 的记录天数（比辅种 miss 长：源站认错代价高、变化慢）
    pub source_miss_ttl_days: i64,
    pub auto_accept_same_files: bool,
    pub remove_on_verify_fail: bool,
    pub min_size_gb: f64,
    pub max_size_gb: f64,
    pub categories: Vec<String>,
    /// 站点已有同名「其他版本」时照样发（默认 true）：分集/全集、不同压制组都发；
    /// 画质高低交给站点自己的发布规则，工具不自行比较。
    pub allow_other_version: bool,
    /// 内容类型黑名单：标题命中即跳过（教育、成人等不参与自动发种）
    pub skip_keywords: Vec<String>,
    pub verify_wait_sec: u64,
    pub verify_poll_sec: u64,
    /// 站内严格查重没命中时换宽松查询词再问一次
    pub relaxed_retry_search: bool,
    /// 名字检索兜底：内容名没命中时，再试最大的成员种子名（合集/目录名与站点标题
    /// 不一致的实机漏检，如 Coraline）。只多一次检索，仍受检索预算与站间隔约束。
    pub member_name_fallback: bool,
    /// 暂停的站点：这轮不去敲它们的门
    pub paused_sites: Vec<String>,
    /// 暂不参与**转种/发种**的站点（仍参与辅种）：账号无发布权限、上传界面 v1 不支持的站。
    /// 配置写法：`assist.reseedPausedSites: ["hdsky", …]`
    pub reseed_paused_sites: Vec<String>,
    /// MediaInfo.dll 路径（源站没 MediaInfo 时从本地文件生成用）；空 = 自动发现
    pub media_info_dll: Option<String>,
    /// pieces-hash 批量通道（auto 默认；off 关闭，回退名字检索）
    pub pieces_hash: PiecesHashMode,
    /// 站点发种规范（`assist.reseedRules.<siteId>`）；缺省全保守
    pub reseed_rules: std::collections::BTreeMap<String, crate::gates::SiteRules>,
    /// 自动发种白名单（空 = 不自动发，仅演练）
    pub auto_reseed_sites: Vec<String>,
    /// 真实发种总开关（缺省 false；所有 run_reseed 路径都过这道闸，演练不受影响）
    pub reseed_publish_enabled: bool,
    /// 发布后不做自检（默认 false）：跳过标题/MediaInfo/链接回读核对
    pub skip_post_check: bool,
    /// 加入下载器时 skip_checking=true（默认 false）：跳过哈希校验
    pub skip_hash_check: bool,
    /// 发种前从本地视频自动抽帧并上传图床（默认 true）；找不到脚本/视频时退回源图。
    pub auto_screenshots: bool,
    /// 图床上传代理（`assist.imageProxy`）：pixhost 直连，失败后的 gifyu 备用走这个代理。
    pub image_proxy: Option<String>,
    /// 豆影 API Key（`assist.doubaninfoKey`）：只用于补剧情和海报，留空就不启用。
    pub doubaninfo_key: Option<String>,
    /// 豆影免 Key 网页接口（`assist.doubaninfoApi`）：POST 表单，返回带海报和剧情的 BBCode。
    pub doubaninfo_api: String,
    /// 豆影带 Key 的 JSON 接口（`assist.doubaninfoJsonApi`）；只有配了 Key 才用。
    pub doubaninfo_json_api: String,
    /// 同一内容 + 同一站点的失败重试冷却小时数（0 = 不冷却，默认 0）。
    /// 手动作业下重试由人决定，冷却只会挡住刚修好问题的验证；需要防连击时
    /// 在 `assist.backoffHours` 填一个小时间数。
    pub backoff_hours: u32,
    /// 索引归档：下载器里消失超过这么多天的内容从索引里清掉
    pub archive_days: i64,
    /// 并行站 worker 数（Swift 版全局串行；Rust 版按站并行，默认 4）
    pub max_concurrent_sites: usize,
    /// 站点报限流后的最低请求间隔（秒，默认 60：hdsky 明说「限制访问间隔 60 秒/次」）
    pub rate_limit_floor_sec: u64,
    /// 逐站间隔覆盖（秒）：有些站要求 60 秒/次（hdsky），全局 8 秒会一开始就撞墙。
    /// 配置写法：`assist.siteIntervals: {"hdsky": 65}`
    pub site_intervals: HashMap<String, f64>,
    /// 首扫描读文件清单的并发数（qB 一次一条请求，4 万条串行太慢）。
    /// Rust 侧扩展：config 里可选 `assist.scanConcurrency`。
    pub scan_concurrency: usize,
    pub reseed_mode: ReseedMode,
}

impl Default for CoverageSettings {
    fn default() -> Self {
        Self {
            site_ids: Vec::new(),
            per_site_interval_sec: 8.0,
            jitter_sec: 3.0,
            search_budget: 200,
            source_budget: 200,
            upload_budget: 10,
            miss_ttl_days: 7,
            source_miss_ttl_days: 30,
            auto_accept_same_files: true,
            remove_on_verify_fail: true,
            min_size_gb: 0.0,
            max_size_gb: 0.0,
            categories: Vec::new(),
            allow_other_version: true,
            skip_keywords: Vec::new(),
            verify_wait_sec: 600,
            verify_poll_sec: 10,
            relaxed_retry_search: true,
            member_name_fallback: true,
            paused_sites: Vec::new(),
            reseed_paused_sites: Vec::new(),
            media_info_dll: None,
            pieces_hash: PiecesHashMode::Auto,
            reseed_rules: std::collections::BTreeMap::new(),
            auto_reseed_sites: Vec::new(),
            reseed_publish_enabled: false,
            skip_post_check: false,
            skip_hash_check: false,
            auto_screenshots: true,
            image_proxy: None,
            doubaninfo_key: None,
            doubaninfo_api: "https://doubaninfo.com/api.php".into(),
            doubaninfo_json_api: "https://doubaninfo.com/api/v1_douban.php".into(),
            backoff_hours: 0,
            archive_days: 30,
            max_concurrent_sites: 4,
            rate_limit_floor_sec: 60,
            site_intervals: HashMap::new(),
            scan_concurrency: 6,
            reseed_mode: ReseedMode::Draft,
        }
    }
}

impl CoverageSettings {
    /// 取某站生效的发种规则。图数门槛不读配置：要图的站按 `gates::image_floor_detail`
    /// 硬编码（总图数 + 海报/截图拆分），别处配了 `requireImages` 也以这里为准。
    pub fn rules_for(&self, site: &str) -> crate::gates::SiteRules {
        let mut rules = self.reseed_rules.get(site).cloned().unwrap_or_default();
        let floor = crate::gates::image_floor_detail(site);
        rules.require_images = floor.map(|f| f.min_total);
        rules.require_poster = floor.filter(|f| f.min_poster > 0).map(|f| f.min_poster);
        rules.require_screenshots = floor
            .filter(|f| f.min_screenshots > 0)
            .map(|f| f.min_screenshots);
        if rules.poster_first.is_none() {
            // 青蛙、AGSVPT 审核明确要求海报在简介文字之前；LongPT 站规要求
            // 简介包含海报/封面，第一张图按海报口径检查，poster_first 保证它排最前。
            // 这是站规硬规则，不依赖配置里有没有写。
            rules.poster_first = Some(matches!(site, "qingwa" | "agsvpt" | "longpt"));
        }
        if site == "cspt" {
            // 财神站规：MediaInfo 必须放独立栏、简介里不能带 MediaInfo、
            // 图片外面不能再包 URL。审核按这三条逐项退回，不能等站内信；
            // 和图片底线一样按代码硬规则，配置里写 false 也不能关掉。
            rules.separate_mediainfo = Some(true);
            rules.descr_no_mediainfo = Some(true);
            rules.descr_no_linked_images = Some(true);
        }
        if site == "audiences" {
            // 观众站 2023.4.20 站规：合集只允许 Untouched 原盘，原盘 DIY/Remux/
            // Encode/WEB-DL 合集一律不收。2026-12-04《大侦探波洛》S01-S13
            // Encode 合集被管理员按“禁转合集”删除，这条必须由代码硬拦。
            rules.collection_untouched_only = Some(true);
        }
        if site == "ubits" {
            // UBits 的海报由简介 `[ptgen]` 豆瓣标签渲染；只放截图会被审核
            // 以“缺海报图”退回（383138 现场，管理员明确要求参考 ptgen 格式）。
            rules.require_ptgen = Some(true);
        }
        if site == "tjupt" {
            // 北洋园候选评论要求：MediaInfo 用 [mediainfo] 包住并放在截图前；
            // 副标题名称区不重复主标题已有的中英文名。按代码硬规则，配置写 false
            // 也不能关，避免候选又被管理退回。
            rules.mediainfo_before_images = Some(true);
            rules.subtitle_no_main_names = Some(true);
        }
        if site == "pthome" {
            // pthome 站规明写禁发 FGT、HDHome 任一官组、Mp4Ba、RARBG 的资源；
            // 2026-12-07《怪宴》DiY@HDHome 上传被站点直接退回
            // “禁止转载发布HDHome资源”。按标题/副标题/简介命中即拦，不再人工看后缀。
            rules
                .banned_keywords
                .extend(["fgt", "hdhome", "mp4ba", "rarbg"].map(str::to_string));
        }
        if rules.category_rules.is_empty() {
            rules.category_rules = crate::gates::category_rules_default(site);
        }
        rules
    }
}

/// 真实发种总闸（默认关）；CLI 与库入口都过这里
pub fn ensure_publish_enabled(cfg: &Config) -> Result<()> {
    if !cfg.coverage.reseed_publish_enabled {
        anyhow::bail!("真实发种总开关关闭（assist.publishEnabled=false）；演练用 `reseed --draft N` 或 `gatecheck`");
    }
    Ok(())
}

/// pieces-hash 批量通道开关（`assist.piecesHash`：auto/off）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PiecesHashMode {
    /// 站点支持就走（能力表学习，失败自动回退名字检索）
    Auto,
    /// 关闭（只用名字检索）
    Off,
}

impl PiecesHashMode {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "off" | "false" | "0" | "no" => PiecesHashMode::Off,
            _ => PiecesHashMode::Auto,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CookieEntry {
    pub name: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub domain: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expiration_date: Option<f64>,
}

/// 一次加载后的完整配置
pub struct Config {
    pub config_path: PathBuf,
    pub data_dir: Option<PathBuf>,
    pub downloader: DownloaderSettings,
    /// 参与辅种的站点（已过滤：enabled + 白名单 + v1 支持检索的框架）
    pub sites: Vec<SiteConf>,
    pub coverage: CoverageSettings,
    pub user_agent: String,
    /// cookies.json：host → cookie 列表（pub 供测试与工具直接组装）
    pub cookies: HashMap<String, Vec<CookieEntry>>,
    /// boxsend.json 的 cookieCloud 段（没配就是 None）
    pub cookie_cloud: Option<CookieCloudSettings>,
    /// 启用但被引擎排除的站点（id + 原因）：框架不支持/缺 url/白名单外/暂停。
    /// CLI/GUI 用它点名，避免用户以为所有启用站都参与了。
    pub skipped_sites: Vec<(String, String)>,
}

impl Config {
    /// 一行「被排除站点」提示；没有则 None。
    pub fn skipped_notice(&self) -> Option<String> {
        if self.skipped_sites.is_empty() {
            return None;
        }
        let list: Vec<String> = self
            .skipped_sites
            .iter()
            .map(|(id, why)| format!("{id}（{why}）"))
            .collect();
        Some(format!("这些启用站被排除，未参与本轮：{}", list.join("、")))
    }

    /// 按站点 id 取站点配置（参与本轮的站点列表里查）。
    pub fn site_conf(&self, id: &str) -> Option<&SiteConf> {
        self.sites.iter().find(|s| s.id == id)
    }

    /// 覆盖记录里的详情链接域名必须属于目标站。站点不在配置里、或链接域名
    /// 不匹配该站任一别名 → Err；调用方不得把这条记录写进覆盖索引。
    /// 空链接由调用方判断（None 不校验）。
    pub fn validate_coverage_url(&self, site_id: &str, url: &str) -> Result<()> {
        let Some(conf) = self.site_conf(site_id) else {
            anyhow::bail!("站点 {site_id} 不在配置里，无法校验详情链接域名");
        };
        let Some(host) = url_host(url) else {
            anyhow::bail!("详情链接解析不出域名：{url}");
        };
        if conf.matches_tracker(&host) {
            Ok(())
        } else {
            anyhow::bail!(
                "详情链接域名 {host} 不属于站点 {site_id}（本站别名：{}）；拒绝写入覆盖记录",
                conf.announce_hosts.join("/")
            );
        }
    }
}

// boxsend.json 的键是驼峰（GUI 版 Swift Codable 默认）。这里用 serde_json::Value 动态取：
// 配置里大量字段辅种不关心，逐字段声明结构体反而要跟着上游演进改代码。

fn v_str(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(|x| x.as_str()).map(|s| s.to_string())
}

fn v_f64(v: &Value, key: &str, default: f64) -> f64 {
    v.get(key).and_then(|x| x.as_f64()).unwrap_or(default)
}

fn v_i64(v: &Value, key: &str, default: i64) -> i64 {
    v.get(key).and_then(|x| x.as_i64()).unwrap_or(default)
}

fn v_bool(v: &Value, key: &str, default: bool) -> bool {
    v.get(key).and_then(|x| x.as_bool()).unwrap_or(default)
}

fn v_str_list(v: &Value, key: &str) -> Vec<String> {
    v.get(key)
        .and_then(|x| x.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(|x| x.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

impl Config {
    /// 从 boxsend.json 加载（GUI 版 Swift Codable 写出的驼峰键，直接兼容）。
    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("读不到配置 {}", path.display()))?;
        let root: Value = serde_json::from_str(&text)
            .with_context(|| format!("{} 不是合法 JSON", path.display()))?;

        let data_dir = v_str(&root, "dataDir")
            .or_else(|| v_str(&root, "data_dir"))
            .map(PathBuf::from);
        let user_agent = v_str(&root, "userAgent")
            .or_else(|| v_str(&root, "user_agent"))
            .unwrap_or_else(|| DEFAULT_UA.to_string());

        // ---- 下载器：辅种那台（assistDownloaderID → downloaders 里找；找不到退回主下载器）----
        let main = root.get("downloader").cloned().unwrap_or(Value::Null);
        let assist_id =
            v_str(&root, "assistDownloaderID").or_else(|| v_str(&root, "assist_downloader_id"));
        let mut chosen = main.clone();
        if let Some(id) = &assist_id {
            if id != "main" {
                if let Some(list) = root.get("downloaders").and_then(|v| v.as_array()) {
                    if let Some(hit) = list
                        .iter()
                        .find(|d| v_str(d, "id").as_deref() == Some(id.as_str()))
                    {
                        chosen = hit.clone();
                    }
                }
            }
        }
        let downloader = DownloaderSettings {
            url: v_str(&chosen, "url")
                .ok_or_else(|| anyhow!("配置里没有下载器 url（downloader.url）"))?,
            username: v_str(&chosen, "username").unwrap_or_default(),
            password: v_str(&chosen, "password").unwrap_or_default(),
            save_path: v_str(&chosen, "savePath"),
            category: v_str(&chosen, "category"),
            default_up_limit: v_i64(&chosen, "defaultUpLimit", 0),
            site_up_limits: chosen
                .get("siteUpLimits")
                .and_then(|v| v.as_object())
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, v)| v.as_i64().map(|i| (k.clone(), i)))
                        .collect()
                })
                .unwrap_or_default(),
        };

        // ---- assist 段（全部字段都有缺省，老配置没有这段也能跑）----
        let assist = root.get("assist").cloned().unwrap_or(Value::Null);
        let d = CoverageSettings::default();
        let coverage = CoverageSettings {
            site_ids: v_str_list(&assist, "siteIDs"),
            per_site_interval_sec: v_f64(&assist, "perSiteIntervalSec", d.per_site_interval_sec),
            jitter_sec: v_f64(&assist, "jitterSec", d.jitter_sec),
            // 负值钳成 0：负预算会让 acquire 永远失败、整轮静默空转
            search_budget: (v_i64(&assist, "roundBudget", d.search_budget as i64) as i32).max(0),
            source_budget: (v_i64(&assist, "roundBudget", d.source_budget as i64) as i32).max(0),
            upload_budget: (v_i64(&assist, "uploadBudget", d.upload_budget as i64).max(0) as i32),
            miss_ttl_days: v_i64(&assist, "missTTLDays", d.miss_ttl_days),
            source_miss_ttl_days: v_i64(&assist, "sourceMissTTLDays", d.source_miss_ttl_days)
                .max(0),
            auto_accept_same_files: v_bool(
                &assist,
                "autoAcceptSameFiles",
                d.auto_accept_same_files,
            ),
            remove_on_verify_fail: v_bool(&assist, "removeOnVerifyFail", d.remove_on_verify_fail),
            min_size_gb: v_f64(&assist, "minSizeGB", d.min_size_gb),
            max_size_gb: v_f64(&assist, "maxSizeGB", d.max_size_gb),
            categories: v_str_list(&assist, "categories"),
            allow_other_version: v_bool(&assist, "allowOtherVersion", d.allow_other_version),
            skip_keywords: v_str_list(&assist, "skipKeywords"),
            // 缺省 0：不冷却。负数钳成 0，避免无意义的大值把重试推到很久以后
            backoff_hours: v_i64(&assist, "backoffHours", d.backoff_hours as i64).max(0) as u32,
            // 负值钳成 0：as u64 回绕成巨值会让 push_tail 的轮询 sleep 数年，整轮无声挂死
            verify_wait_sec: v_i64(&assist, "verifyWaitSec", d.verify_wait_sec as i64).max(0)
                as u64,
            verify_poll_sec: v_i64(&assist, "verifyPollSec", d.verify_poll_sec as i64).max(0)
                as u64,
            relaxed_retry_search: v_bool(&assist, "relaxedRetrySearch", d.relaxed_retry_search),
            member_name_fallback: v_bool(&assist, "memberNameFallback", d.member_name_fallback),
            paused_sites: v_str_list(&assist, "pausedSites"),
            reseed_paused_sites: v_str_list(&assist, "reseedPausedSites"),
            media_info_dll: assist
                .get("mediaInfoDll")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            pieces_hash: assist
                .get("piecesHash")
                .and_then(|v| v.as_str())
                .map(PiecesHashMode::parse)
                .unwrap_or(PiecesHashMode::Auto),
            reseed_rules: assist
                .get("reseedRules")
                .and_then(|v| v.as_object())
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, v)| {
                            serde_json::from_value(v.clone())
                                .ok()
                                .map(|r| (k.clone(), r))
                        })
                        .collect()
                })
                .unwrap_or_default(),
            auto_reseed_sites: v_str_list(&assist, "autoReseedSites"),
            reseed_publish_enabled: v_bool(&assist, "publishEnabled", d.reseed_publish_enabled),
            skip_post_check: v_bool(&assist, "skipPostCheck", d.skip_post_check),
            skip_hash_check: v_bool(&assist, "skipHashCheck", d.skip_hash_check),
            auto_screenshots: v_bool(&assist, "autoScreenshots", d.auto_screenshots),
            image_proxy: assist
                .get("imageProxy")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            doubaninfo_key: assist
                .get("doubaninfoKey")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            doubaninfo_api: assist
                .get("doubaninfoApi")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| d.doubaninfo_api.clone()),
            doubaninfo_json_api: assist
                .get("doubaninfoJsonApi")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| d.doubaninfo_json_api.clone()),
            archive_days: v_i64(&assist, "archiveDays", d.archive_days).max(0),
            max_concurrent_sites: (v_i64(
                &assist,
                "maxConcurrentSites",
                d.max_concurrent_sites as i64,
            ) as usize)
                .clamp(1, 32),
            scan_concurrency: (v_i64(&assist, "scanConcurrency", d.scan_concurrency as i64)
                as usize)
                .clamp(1, 32),
            rate_limit_floor_sec: (v_i64(
                &assist,
                "rateLimitFloorSec",
                d.rate_limit_floor_sec as i64,
            )
            .max(0) as u64),
            site_intervals: assist
                .get("siteIntervals")
                .and_then(|v| v.as_object())
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, v)| v.as_f64().map(|sec| (k.clone(), sec.max(0.0))))
                        .collect()
                })
                .unwrap_or_default(),
            reseed_mode: d.reseed_mode,
        };

        // ---- 站点：enabled 的 sourceSites；辅种白名单再筛一道；v1 只留支持检索的框架 ----
        let raw_sites = root
            .get("sourceSites")
            .and_then(|v| v.as_array())
            .cloned()
            .ok_or_else(|| anyhow!("配置里没有 sourceSites 数组"))?;
        let whitelist: Option<std::collections::HashSet<String>> = if coverage.site_ids.is_empty() {
            None
        } else {
            Some(coverage.site_ids.iter().cloned().collect())
        };
        let mut sites = Vec::new();
        let mut skipped_sites: Vec<(String, String)> = Vec::new();
        for s in &raw_sites {
            if !v_bool(s, "enabled", false) {
                continue;
            }
            let Some(id) = v_str(s, "id") else { continue };
            if let Some(w) = &whitelist {
                if !w.contains(&id) {
                    skipped_sites.push((id, "不在 assist.siteIDs 白名单".into()));
                    continue;
                }
            }
            if coverage.paused_sites.iter().any(|p| p == &id) {
                skipped_sites.push((id, "assist.pausedSites 暂停".into()));
                continue;
            }
            let Some(url) = v_str(s, "url") else {
                skipped_sites.push((id, "缺 url".into()));
                continue;
            };
            let framework = Framework::parse(&v_str(s, "framework").unwrap_or_default());
            if !framework.search_capable() {
                skipped_sites.push((id, format!("框架 {framework:?} 不支持检索")));
                continue;
            }
            let search_url = s
                .get("overrides")
                .and_then(|o| v_str(o, "searchURL"))
                .filter(|u| !u.is_empty());
            let announce_url = s
                .get("overrides")
                .and_then(|o| v_str(o, "announceURL"))
                .filter(|u| !u.is_empty());
            // 页面 host + 内置别名 + 配置里追加的 overrides.announceHosts + announceURL 自带主机。
            // 配了 announceURL 时把它自己的 host 一并并入清单：独立主机的 tracker（如 iloli 的
            // a.x-anime.cc）不会再被守卫误拦，已在做种的种子也不会被算成缺口。
            let mut announce_hosts: Vec<String> = vec![url_host(&url).unwrap_or_default()];
            announce_hosts.extend(extra_announce_hosts(&id).iter().map(|h| h.to_string()));
            if let Some(list) = s
                .get("overrides")
                .and_then(|o| o.get("announceHosts"))
                .and_then(|v| v.as_array())
            {
                announce_hosts.extend(
                    list.iter()
                        .filter_map(|x| x.as_str())
                        .map(|x| x.to_lowercase()),
                );
            }
            if let Some(h) = announce_url.as_deref().and_then(url_host) {
                announce_hosts.push(h);
            }
            announce_hosts.retain(|h| !h.is_empty());
            announce_hosts.dedup();
            let poster_field = s
                .get("overrides")
                .and_then(|o| v_str(o, "posterField"))
                .filter(|v| !v.is_empty());
            let screenshot_field = s
                .get("overrides")
                .and_then(|o| v_str(o, "screenshotField"))
                .filter(|v| !v.is_empty());
            let overrides = s.get("overrides");
            let uses_api_key = overrides
                .and_then(|o| o.get("usesAPIKey"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let option_str = |key: &str| {
                overrides
                    .and_then(|o| v_str(o, key))
                    .map(|v| v.trim().to_string())
                    .filter(|v| !v.is_empty())
            };
            let api_key_style = option_str("apiKeyStyle");
            let api_base = option_str("apiBase");
            let upload_path = option_str("uploadPath");
            let upload_action_path = option_str("uploadActionPath");
            let proxy = overrides
                .and_then(|o| v_str(o, "proxy"))
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty());
            let user_agent = s
                .get("overrides")
                .and_then(|o| v_str(o, "userAgent"))
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty());
            let use_curl = s
                .get("overrides")
                .and_then(|o| o.get("useCurl"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let source_disabled = s
                .get("overrides")
                .and_then(|o| o.get("sourceDisabled"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            sites.push(SiteConf {
                announce_hosts,
                announce_url,
                poster_field,
                screenshot_field,
                uses_api_key,
                api_key_style,
                api_base,
                upload_path,
                upload_action_path,
                proxy,
                user_agent,
                use_curl,
                source_disabled,
                id,
                name: v_str(s, "name").unwrap_or_default(),
                url,
                framework,
                search_url,
                api_key: v_str(s, "apiKey").filter(|k| !k.is_empty()),
            });
        }

        // ---- cookies.json：配置同目录优先，其次 dataDir ----
        let cookies = Self::load_cookies(path, data_dir.as_deref())?;

        // ---- CookieCloud 段（GUI 的「CookieCloud」设置；没填就是 None）----
        let cc = root.get("cookieCloud").cloned().unwrap_or(Value::Null);
        let cookie_cloud = {
            let settings = CookieCloudSettings {
                host: v_str(&cc, "host").unwrap_or_default(),
                key: v_str(&cc, "key").unwrap_or_default(),
                password: v_str(&cc, "password").unwrap_or_default(),
            };
            settings.is_configured().then_some(settings)
        };

        Ok(Self {
            config_path: path.to_path_buf(),
            data_dir,
            downloader,
            sites,
            coverage,
            user_agent,
            cookies,
            cookie_cloud,
            skipped_sites,
        })
    }

    /// cookies.json 的候选路径：配置同目录优先，其次 dataDir；同一路径只留一份。
    fn cookie_candidates(config_path: &Path, data_dir: Option<&Path>) -> Vec<PathBuf> {
        let mut out = vec![config_path
            .parent()
            .unwrap_or(Path::new("."))
            .join("cookies.json")];
        if let Some(dir) = data_dir {
            let path = dir.join("cookies.json");
            if !out.contains(&path) {
                out.push(path);
            }
        }
        out
    }

    /// 从 `cookies.json.bak` 恢复一份可解析的 cookie 文件。
    ///
    /// 只在当前 `cookies.json` 缺失或已损坏时动手；当前文件还能解析时明确拒绝，
    /// 避免把用户刚更新过的 cookie 用旧备份盖回去。损坏文件不删除，改名为
    /// `cookies.json.corrupt-<时间戳>` 留证。
    pub fn restore_cookies_from_backup(config_path: &Path) -> Result<(PathBuf, Option<PathBuf>)> {
        let text = std::fs::read_to_string(config_path)
            .with_context(|| format!("读不到配置 {}", config_path.display()))?;
        let root: Value = serde_json::from_str(&text)
            .with_context(|| format!("{} 不是合法 JSON", config_path.display()))?;
        let data_dir = v_str(&root, "dataDir")
            .or_else(|| v_str(&root, "data_dir"))
            .map(PathBuf::from);

        let mut problems: Vec<String> = Vec::new();
        for main in Self::cookie_candidates(config_path, data_dir.as_deref()) {
            let backup = main.with_extension("json.bak");
            if !backup.is_file() {
                continue;
            }
            let backup_text = match std::fs::read_to_string(&backup) {
                Ok(text) => text,
                Err(error) => {
                    problems.push(format!("{} 读不出来：{error}", backup.display()));
                    continue;
                }
            };
            if let Err(error) = Self::parse_cookies_text(&backup_text, &backup) {
                problems.push(format!("{} 不能解析：{error:#}", backup.display()));
                continue;
            }
            if main.exists() && main.is_dir() {
                anyhow::bail!("{} 是目录，不能当作 cookie 文件恢复", main.display());
            }
            let current_ok = std::fs::read_to_string(&main)
                .ok()
                .and_then(|text| Self::parse_cookies_text(&text, &main).ok())
                .is_some();
            if current_ok {
                anyhow::bail!(
                    "{} 还能正常解析，不需要从备份恢复；如确要覆盖，请手动处理",
                    main.display()
                );
            }
            if let Some(parent) = main.parent() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("创建 cookie 目录 {} 失败", parent.display()))?;
            }
            // 先把备份复制成临时文件，再动当前文件；复制失败时主文件原样保留。
            let tmp = main.with_extension("json.restore-tmp");
            if let Err(error) = std::fs::copy(&backup, &tmp) {
                let _ = std::fs::remove_file(&tmp);
                anyhow::bail!(
                    "把备份 {} 复制到 {} 失败：{error}",
                    backup.display(),
                    tmp.display()
                );
            }
            let mut quarantined = None;
            if main.exists() {
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                let corrupt = main.with_extension(format!("json.corrupt-{stamp}"));
                if let Err(error) = std::fs::rename(&main, &corrupt) {
                    let _ = std::fs::remove_file(&tmp);
                    anyhow::bail!(
                        "把损坏的 {} 移到 {} 失败：{error}",
                        main.display(),
                        corrupt.display()
                    );
                }
                quarantined = Some(corrupt);
            }
            if let Err(error) = std::fs::rename(&tmp, &main) {
                let _ = std::fs::remove_file(&tmp);
                // 主文件已经被移走时尽量把它放回去，避免恢复失败后连原文件都不在原位。
                if let Some(corrupt) = quarantined.as_ref() {
                    let _ = std::fs::rename(corrupt, &main);
                }
                anyhow::bail!(
                    "把恢复文件 {} 改名为 {} 失败：{error}",
                    tmp.display(),
                    main.display()
                );
            }
            return Ok((main, quarantined));
        }
        let detail = if problems.is_empty() {
            "没有找到 cookies.json.bak".to_string()
        } else {
            problems.join("；")
        };
        anyhow::bail!(
            "没有可用的 cookie 备份可恢复（{detail}）。配置文件 {}",
            config_path.display()
        )
    }

    fn load_cookies(
        config_path: &Path,
        data_dir: Option<&Path>,
    ) -> Result<HashMap<String, Vec<CookieEntry>>> {
        for path in Self::cookie_candidates(config_path, data_dir) {
            let text = match std::fs::read_to_string(&path) {
                Ok(text) => text,
                // 只有“文件不存在”才能继续找 dataDir；存在但读不到必须中止。
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => {
                    return Err(error)
                        .with_context(|| format!("读取 cookie 文件 {} 失败", path.display()));
                }
            };
            return Self::parse_cookies_text(&text, &path);
        }
        Ok(HashMap::new())
    }

    /// 校验并解析一份 cookies.json 原文。读入和写回共用同一套规则，避免
    /// “读的时候拦住损坏文件、保存时却把损坏文件备份覆盖掉上一份好备份”。
    fn parse_cookies_text(text: &str, path: &Path) -> Result<HashMap<String, Vec<CookieEntry>>> {
        let value: Value = serde_json::from_str(text)
            .with_context(|| format!("解析 cookie 文件 {} 失败", path.display()))?;
        // 兼容 PT-depiler 备份的外层包裹 { "cookies": { host: [...] } }
        let body = value.get("cookies").unwrap_or(&value);
        let map = body.as_object().ok_or_else(|| {
            anyhow!(
                "cookie 文件 {} 顶层必须是 host → cookie 列表的对象",
                path.display()
            )
        })?;
        let mut parsed = HashMap::new();
        for (host, entries) in map {
            let list =
                serde_json::from_value::<Vec<CookieEntry>>(entries.clone()).with_context(|| {
                    format!(
                        "cookie 文件 {} 的 {host} 不是合法 cookie 列表",
                        path.display()
                    )
                })?;
            parsed.insert(host.clone(), list);
        }
        Ok(parsed)
    }

    /// 站点 host 的 Cookie 头（Swift CookieStore.cookieHeader 语义：host 等于 jar 键，
    /// 或 host 是 jar 键的子域；空值 cookie 只在无过期时间时携带；非空 cookie
    /// 即使过期时间已过也照发，站点可能仍接受这份登录凭证）
    pub fn cookie_header_for(&self, host: &str) -> Option<String> {
        let host = host.to_lowercase();
        let mut pairs: Vec<String> = Vec::new();
        for (key, list) in &self.cookies {
            let key = key.to_lowercase();
            if !(host == key || host.ends_with(&format!(".{key}"))) {
                continue;
            }
            for c in list {
                // 过期时间只是浏览器侧保存期限；实测 ptlgs 的 c_secure_* 已过期但
                // 服务器仍认可，按过期时间丢弃会把能读的详情页误判成登录墙。
                if !c.value.is_empty() || c.expiration_date.is_none() {
                    pairs.push(format!("{}={}", c.name, c.value));
                }
            }
        }
        if pairs.is_empty() {
            None
        } else {
            Some(pairs.join("; "))
        }
    }

    /// 合并一批 cookie（CookieCloud 拉下来的）：按 host 覆盖，未涉及的 host 保留
    pub fn merge_cookies(&mut self, incoming: HashMap<String, Vec<CookieEntry>>) -> usize {
        let n = incoming.len();
        for (host, list) in incoming {
            self.cookies.insert(host, list);
        }
        n
    }

    /// cookies.json 的路径（与 GUI 共用同一份：配置同目录优先，其次 dataDir）
    pub fn cookies_path(&self) -> PathBuf {
        let by_config = self
            .config_path
            .parent()
            .unwrap_or(Path::new("."))
            .join("cookies.json");
        if by_config.exists() || self.data_dir.is_none() {
            return by_config;
        }
        self.data_dir
            .as_deref()
            .unwrap_or(Path::new("."))
            .join("cookies.json")
    }

    /// 原子写 cookies.json（GUI 读这份；先备份旧的成 cookies.json.bak）
    pub fn save_cookies(&self) -> Result<PathBuf> {
        let path = self.cookies_path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).context("创建 cookie 目录失败")?;
        }
        if path.exists() {
            let current = std::fs::read_to_string(&path)
                .with_context(|| format!("读取 cookie 文件 {} 失败", path.display()))?;
            // 先确认当前文件还能解析，再拿它覆盖 `.bak`。否则文件在加载后被
            // 外部改坏时，会把上一份可用备份换成坏字节，等于两份都救不回来。
            Self::parse_cookies_text(&current, &path)
                .with_context(|| format!("{} 已损坏，拒绝备份和覆盖", path.display()))?;
            let backup = path.with_extension("json.bak");
            std::fs::copy(&path, &backup)
                .with_context(|| format!("备份 cookie 文件到 {} 失败", backup.display()))?;
        }
        let body = serde_json::to_string_pretty(&self.cookies).context("cookie 序列化失败")?;
        crate::atomic_write(&path, body.as_bytes())?;
        Ok(path)
    }

    /// 辅种索引的持久化路径（dataDir/coverage.json；没有 dataDir 就放配置旁边）
    pub fn coverage_state_path(&self) -> PathBuf {
        self.data_dir
            .as_deref()
            .unwrap_or_else(|| self.config_path.parent().unwrap_or(Path::new(".")))
            .join("coverage.json")
    }

    /// qB 增量同步缓存目录（dataDir/qb-sync）。跟覆盖索引同层；游标里有 SID，备份时按敏感文件处理。
    pub fn qb_sync_cache_dir(&self) -> PathBuf {
        self.coverage_state_path()
            .parent()
            .unwrap_or(Path::new("."))
            .join("qb-sync")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEST_DIR: AtomicU64 = AtomicU64::new(0);

    /// 每个测试线程一个稳定目录：同一测试内的多次写入共享，测试之间不共享。
    fn test_dir() -> PathBuf {
        thread_local! {
            static DIR: PathBuf = {
                let n = NEXT_TEST_DIR.fetch_add(1, Ordering::Relaxed);
                let name = std::thread::current()
                    .name()
                    .unwrap_or("unnamed")
                    .replace("::", "-")
                    .replace(['/', '\\'], "-");
                std::env::temp_dir().join(format!("bsend-cfg-{}-{name}-{n}", std::process::id()))
            };
        }
        DIR.with(Clone::clone)
    }

    fn write_temp(name: &str, content: &str) -> PathBuf {
        let dir = test_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        let mut f = std::fs::File::create(&p).unwrap();
        f.write_all(content.as_bytes()).unwrap();
        p
    }

    const BOXSEND: &str = r#"{
      "dataDir": "/tmp/bsend-data",
      "sourceSites": [
        {"id": "hdsky", "name": "天空", "url": "https://hdsky.me/", "framework": "NexusPHP", "enabled": true,
         "overrides": {"searchURL": "torrents.php?search={name}&search_area=0",
                       "posterField": "url_poster", "screenshotField": "url_vimages"}},
        {"id": "pter", "name": "猫", "url": "https://pterclub.net/", "framework": "NexusPHP", "enabled": true},
        {"id": "mteam", "name": "馒头", "url": "https://kp.m-team.cc/", "framework": "Unit3D", "enabled": true},
        {"id": "hdfans", "name": "红豆饭", "url": "http://hdfans.org/", "framework": "NexusPHP", "enabled": false}
      ],
      "downloader": {"id": "main", "type": "qbittorrent", "url": "http://127.0.0.1:8080",
                     "username": "admin", "password": "pass", "skipChecking": true, "defaultUpLimit": 0},
      "downloaders": [
        {"id": "vps", "type": "qbittorrent", "url": "http://vps:8080", "username": "u", "password": "p",
         "savePath": "/data", "category": "reseed"}
      ],
      "assistDownloaderID": "vps",
      "assist": {"siteIDs": ["hdsky", "pter"], "perSiteIntervalSec": 5, "roundBudget": 120,
                 "missTTLDays": 3, "pausedSites": ["pter"]}
    }"#;

    #[test]
    fn publish_is_off_by_default() {
        let cfg = Config {
            config_path: std::env::temp_dir().join("no-such-boxsend.json"),
            data_dir: None,
            downloader: crate::config::DownloaderSettings {
                url: String::new(),
                username: String::new(),
                password: String::new(),
                save_path: None,
                category: None,
                default_up_limit: 0,
                site_up_limits: std::collections::HashMap::new(),
            },
            sites: vec![],
            coverage: crate::config::CoverageSettings::default(),
            user_agent: "x".into(),
            cookies: std::collections::HashMap::new(),
            cookie_cloud: None,
            skipped_sites: Vec::new(),
        };
        assert!(!cfg.coverage.reseed_publish_enabled);
    }

    #[test]
    fn loads_boxsend_json_compat() {
        let p = write_temp("boxsend.json", BOXSEND);
        let cfg = Config::load(&p).unwrap();
        // 站点过滤：enabled + 白名单 + NexusPHP-only + 排除 pausedSites
        // （pter 在 pausedSites 里，这轮不参与）
        assert_eq!(cfg.sites.len(), 1);
        assert_eq!(cfg.sites[0].id, "hdsky");
        assert_eq!(cfg.sites[0].primary_host(), "hdsky.me");
        assert_eq!(
            cfg.sites[0].search_url.as_deref(),
            Some("torrents.php?search={name}&search_area=0")
        );
        assert_eq!(cfg.sites[0].poster_field.as_deref(), Some("url_poster"));
        assert_eq!(
            cfg.sites[0].screenshot_field.as_deref(),
            Some("url_vimages")
        );
        // 下载器解析到 assistDownloaderID 指的那台
        assert_eq!(cfg.downloader.url, "http://vps:8080");
        assert_eq!(cfg.downloader.save_path.as_deref(), Some("/data"));
        assert_eq!(cfg.downloader.category.as_deref(), Some("reseed"));
        // assist 段缺省值
        assert_eq!(cfg.coverage.per_site_interval_sec, 5.0);
        assert_eq!(cfg.coverage.search_budget, 120);
        assert_eq!(cfg.coverage.miss_ttl_days, 3);
        assert_eq!(cfg.coverage.jitter_sec, 3.0);
        assert!(cfg.coverage.auto_accept_same_files);
        assert!(cfg.coverage.auto_screenshots);
        assert_eq!(cfg.coverage.reseed_mode, ReseedMode::Draft);
        // 索引路径跟 dataDir
        assert_eq!(
            cfg.coverage_state_path(),
            PathBuf::from("/tmp/bsend-data/coverage.json")
        );
    }

    #[test]
    fn spa_api_overrides_parse() {
        let p = write_temp(
            "boxsend-spa.json",
            r#"{
              "dataDir": "/tmp/bsend-spa",
              "sourceSites": [
                {"id": "rousi", "name": "肉丝", "url": "https://rousi.pro/", "framework": "NexusPHP", "enabled": true,
                 "overrides": {"usesAPIKey": true, "apiKeyStyle": "peergo", "apiBase": "https://rousi.pro",
                               "uploadPath": "upload.php", "uploadActionPath": "takeupload.php"}}
              ],
              "downloader": {"url": "http://127.0.0.1:8080"}
            }"#,
        );
        let cfg = Config::load(&p).unwrap();
        let site = cfg.site_conf("rousi").unwrap();
        assert!(site.uses_api_key);
        assert_eq!(site.api_key_style.as_deref(), Some("peergo"));
        assert_eq!(site.api_base.as_deref(), Some("https://rousi.pro"));
        assert_eq!(site.upload_path.as_deref(), Some("upload.php"));
        assert_eq!(site.upload_action_path.as_deref(), Some("takeupload.php"));
    }

    #[test]
    fn doubaninfo_key_and_api_are_optional() {
        let p = write_temp(
            "boxsend-doubaninfo.json",
            r#"{
              "dataDir": "/tmp/bsend-doubaninfo",
              "sourceSites": [
                {"id": "hdsky", "name": "天空", "url": "https://hdsky.me/", "framework": "NexusPHP", "enabled": true}
              ],
              "downloader": {"url": "http://127.0.0.1:8080"},
              "assist": {"doubaninfoKey": "k-123", "doubaninfoApi": "http://127.0.0.1:9/api"}
            }"#,
        );
        let cfg = Config::load(&p).unwrap();
        assert_eq!(cfg.coverage.doubaninfo_key.as_deref(), Some("k-123"));
        assert_eq!(cfg.coverage.doubaninfo_api, "http://127.0.0.1:9/api");
        assert_eq!(
            cfg.coverage.doubaninfo_json_api,
            "https://doubaninfo.com/api/v1_douban.php"
        );
    }

    #[test]
    fn proxy_override_parses_or_stays_direct() {
        let json = r#"{
          "dataDir": "/tmp/bsend-proxy",
          "sourceSites": [
            {"id": "gtk", "name": "GTK", "url": "https://pt.gtkpw.xyz/", "framework": "NexusPHP", "enabled": true,
             "overrides": {"proxy": "http://127.0.0.1:7890"}},
            {"id": "empty", "name": "空", "url": "https://empty.example/", "framework": "NexusPHP", "enabled": true,
             "overrides": {"proxy": "  "}},
            {"id": "plain", "name": "直连", "url": "https://plain.example/", "framework": "NexusPHP", "enabled": true}
          ],
          "downloader": {"id": "main", "type": "qbittorrent", "url": "http://127.0.0.1:8080",
                         "username": "u", "password": "p", "skipChecking": true},
          "assist": {"siteIDs": ["gtk", "empty", "plain"]}
        }"#;
        let p = write_temp("boxsend-proxy.json", json);
        let cfg = Config::load(&p).unwrap();
        let by: std::collections::HashMap<_, _> = cfg
            .sites
            .iter()
            .map(|s| (s.id.as_str(), s.proxy.as_deref()))
            .collect();
        assert_eq!(by["gtk"], Some("http://127.0.0.1:7890"));
        assert_eq!(by["empty"], None, "空串/纯空白按直连处理");
        assert_eq!(by["plain"], None, "没配 proxy 保持直连");
    }

    #[test]
    fn image_proxy_is_trimmed_and_optional() {
        let json = r#"{
          "dataDir": "/tmp/bsend-image-proxy",
          "sourceSites": [
            {"id": "gtk", "name": "GTK", "url": "https://pt.gtkpw.xyz/", "framework": "NexusPHP", "enabled": true}
          ],
          "downloader": {"id": "main", "type": "qbittorrent", "url": "http://127.0.0.1:8080",
                         "username": "u", "password": "p", "skipChecking": true},
          "assist": {"siteIDs": ["gtk"], "imageProxy": " http://127.0.0.1:7890 "}
        }"#;
        let cfg = Config::load(&write_temp("boxsend-image-proxy.json", json)).unwrap();
        assert_eq!(
            cfg.coverage.image_proxy.as_deref(),
            Some("http://127.0.0.1:7890")
        );

        let no_proxy = json.replace(r#", "imageProxy": " http://127.0.0.1:7890 ""#, "");
        let cfg = Config::load(&write_temp("boxsend-no-image-proxy.json", &no_proxy)).unwrap();
        assert_eq!(cfg.coverage.image_proxy, None);
    }

    #[test]
    fn cookie_header_matching() {
        // cookies.json 与 boxsend.json 同目录（write_temp 已经写到同一个测试目录）
        let p = write_temp("boxsend2.json", BOXSEND);
        let cookies = r#"{
          "hdsky.me": [
            {"name": "c_secure_uid", "value": "123", "domain": ".hdsky.me"},
            {"name": "expired", "value": "", "domain": ".hdsky.me", "expirationDate": 100.0},
            {"name": "stale_auth", "value": "keep", "domain": ".hdsky.me", "expirationDate": 100.0}
          ],
          "other.site": [{"name": "x", "value": "y"}]
        }"#;
        write_temp("cookies.json", cookies);
        let cfg = Config::load(&p).unwrap();
        let header = cfg.cookie_header_for("hdsky.me").unwrap();
        assert!(header.contains("c_secure_uid=123"), "header = {header}");
        // 空值且带过期时间的 cookie 不带
        assert!(!header.contains("expired"), "header = {header}");
        // 非空 cookie 即使过期时间已过也照发：ptlgs 2026-12-22 实测服务器仍认可
        assert!(header.contains("stale_auth=keep"), "header = {header}");
        // 子域匹配（jar 键是父域）
        assert!(cfg.cookie_header_for("www.hdsky.me").is_some());
        assert!(cfg.cookie_header_for("other.site").is_some());
        assert!(cfg.cookie_header_for("nowhere.example").is_none());
    }

    // 同一测试内还要再按 tag 分目录时用这个；跨测试已经由 test_dir 隔离。
    fn write_temp_isolated(tag: &str, name: &str, content: &str) -> PathBuf {
        let dir = test_dir().join(tag);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join(name);
        let mut f = std::fs::File::create(&p).unwrap();
        f.write_all(content.as_bytes()).unwrap();
        p
    }

    #[test]
    fn temp_dirs_are_isolated_between_test_threads() {
        let here = test_dir();
        let other = std::thread::Builder::new()
            .name("config-isolation-probe".into())
            .spawn(test_dir)
            .unwrap()
            .join()
            .unwrap();
        assert_ne!(here, other, "不同测试线程不能共用配置临时目录");
    }

    fn isolated_config(tag: &str) -> PathBuf {
        let dir = test_dir().join(tag);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("boxsend.json");
        let raw = serde_json::json!({
            "dataDir": dir.join("data").to_string_lossy(),
            "sourceSites": [],
            "downloader": {"url": "http://127.0.0.1:8080"}
        });
        std::fs::write(&path, serde_json::to_vec(&raw).unwrap()).unwrap();
        path
    }

    #[test]
    fn missing_cookies_file_is_an_empty_jar() {
        let path = isolated_config("cookies-missing");
        let cfg = Config::load(&path).unwrap();
        assert!(cfg.cookies.is_empty());
    }

    #[test]
    fn invalid_cookies_json_is_an_error_and_preserves_original_bytes() {
        let path = isolated_config("cookies-invalid");
        let cookies_path = write_temp_isolated("cookies-invalid", "cookies.json", "{not json");
        let original = std::fs::read(&cookies_path).unwrap();

        let error = Config::load(&path)
            .err()
            .expect("损坏的 cookies.json 必须让配置加载失败");
        assert!(format!("{error:#}").contains("cookies.json"));
        assert_eq!(std::fs::read(&cookies_path).unwrap(), original);
    }

    #[test]
    fn unreadable_cookies_path_is_an_error() {
        let path = isolated_config("cookies-unreadable");
        let cookies_path = path.parent().unwrap().join("cookies.json");
        std::fs::create_dir_all(&cookies_path).unwrap();

        let error = Config::load(&path)
            .err()
            .expect("目录冒充 cookies.json 时必须报读取错误");
        assert!(format!("{error:#}").contains("cookies.json"));
        assert!(cookies_path.is_dir());
    }

    #[test]
    fn cookie_cloud_merge_preserves_hosts_not_in_pull() {
        let path = isolated_config("cookies-merge");
        write_temp_isolated(
            "cookies-merge",
            "cookies.json",
            r#"{
              "a.example": [{"name": "old", "value": "1"}],
              "b.example": [{"name": "keep", "value": "2"}]
            }"#,
        );
        let mut cfg = Config::load(&path).unwrap();
        let incoming = HashMap::from([
            (
                "a.example".to_string(),
                vec![CookieEntry {
                    name: "new".into(),
                    value: "3".into(),
                    domain: String::new(),
                    expiration_date: None,
                }],
            ),
            (
                "c.example".to_string(),
                vec![CookieEntry {
                    name: "added".into(),
                    value: "4".into(),
                    domain: String::new(),
                    expiration_date: None,
                }],
            ),
        ]);

        assert_eq!(cfg.merge_cookies(incoming), 2);
        assert_eq!(cfg.cookie_header_for("a.example").as_deref(), Some("new=3"));
        assert_eq!(
            cfg.cookie_header_for("b.example").as_deref(),
            Some("keep=2")
        );
        assert_eq!(
            cfg.cookie_header_for("c.example").as_deref(),
            Some("added=4")
        );

        cfg.save_cookies().unwrap();
        let reloaded = Config::load(&path).unwrap();
        assert_eq!(
            reloaded.cookie_header_for("b.example").as_deref(),
            Some("keep=2")
        );
    }

    #[test]
    fn cookies_backup_failure_does_not_overwrite_main_file() {
        let path = isolated_config("cookies-backup-failure");
        let cookies_path = write_temp_isolated(
            "cookies-backup-failure",
            "cookies.json",
            r#"{"a.example": [{"name": "old", "value": "1"}]}"#,
        );
        let original = std::fs::read(&cookies_path).unwrap();
        let mut cfg = Config::load(&path).unwrap();
        cfg.cookies.insert(
            "a.example".into(),
            vec![CookieEntry {
                name: "new".into(),
                value: "2".into(),
                domain: String::new(),
                expiration_date: None,
            }],
        );
        std::fs::create_dir_all(cookies_path.with_extension("json.bak")).unwrap();

        let error = cfg
            .save_cookies()
            .expect_err("备份目标不可写时必须中止保存");
        assert!(format!("{error:#}").contains("备份"));
        assert_eq!(std::fs::read(&cookies_path).unwrap(), original);
    }

    #[test]
    fn save_cookies_refuses_to_replace_backup_with_corrupt_current_file() {
        let path = isolated_config("cookies-corrupt-save");
        let cookies_path = write_temp_isolated(
            "cookies-corrupt-save",
            "cookies.json",
            r#"{"a.example": [{"name": "old", "value": "1"}]}"#,
        );
        let cfg = Config::load(&path).unwrap();
        let backup = cookies_path.with_extension("json.bak");
        std::fs::write(&backup, b"good-backup").unwrap();
        // 模拟加载后文件被外部改坏：保存不能把坏文件覆盖到上一份好备份上。
        std::fs::write(&cookies_path, b"{not json").unwrap();

        let error = cfg
            .save_cookies()
            .expect_err("当前 cookie 文件损坏时必须中止保存");
        assert!(format!("{error:#}").contains("拒绝备份和覆盖"), "{error:#}");
        assert_eq!(std::fs::read(&cookies_path).unwrap(), b"{not json");
        assert_eq!(std::fs::read(&backup).unwrap(), b"good-backup");
    }

    #[test]
    fn restore_cookies_recovers_from_backup_and_keeps_corrupt_file() {
        let path = isolated_config("cookies-restore");
        let cookies_path = write_temp_isolated("cookies-restore", "cookies.json", "{not json");
        let backup = cookies_path.with_extension("json.bak");
        std::fs::write(
            &backup,
            br#"{"a.example": [{"name": "c_secure_uid", "value": "1"}]}"#,
        )
        .unwrap();

        let (restored, quarantined) = Config::restore_cookies_from_backup(&path).unwrap();
        assert_eq!(restored, cookies_path);
        let corrupt = quarantined.expect("损坏文件必须保留");
        assert_eq!(std::fs::read(&corrupt).unwrap(), b"{not json");
        let cfg = Config::load(&path).unwrap();
        assert_eq!(
            cfg.cookie_header_for("a.example").as_deref(),
            Some("c_secure_uid=1")
        );
    }

    #[test]
    fn restore_cookies_refuses_to_overwrite_a_valid_file() {
        let path = isolated_config("cookies-restore-valid");
        let cookies_path = write_temp_isolated(
            "cookies-restore-valid",
            "cookies.json",
            r#"{"a.example": [{"name": "new", "value": "2"}]}"#,
        );
        let backup = cookies_path.with_extension("json.bak");
        std::fs::write(
            &backup,
            br#"{"a.example": [{"name": "old", "value": "1"}]}"#,
        )
        .unwrap();

        let error = Config::restore_cookies_from_backup(&path)
            .expect_err("当前文件还能解析时不能拿旧备份覆盖");
        assert!(format!("{error:#}").contains("还能正常解析"), "{error:#}");
        let current = std::fs::read_to_string(&cookies_path).unwrap();
        assert!(current.contains("\"new\""));
        assert!(!current.contains("\"old\""));
    }

    #[test]
    fn missing_source_sites_is_error() {
        let p = write_temp("bad.json", r#"{"downloader": {"url": "http://x"}}"#);
        assert!(Config::load(&p).is_err());
    }

    #[test]
    fn cookies_json_accepts_pt_depiler_wrapper() {
        let p = write_temp_isolated("wrap", "boxsend.json", BOXSEND);
        // PT-depiler 备份格式：外层多包一层 {"cookies": {...}}，要能解开
        let cookies = r#"{
          "cookies": {
            "hdsky.me": [{"name": "c_secure_uid", "value": "123", "domain": ".hdsky.me"}]
          }
        }"#;
        write_temp_isolated("wrap", "cookies.json", cookies);
        let cfg = Config::load(&p).unwrap();
        assert_eq!(
            cfg.cookie_header_for("hdsky.me").as_deref(),
            Some("c_secure_uid=123")
        );
    }

    #[test]
    fn non_search_frameworks_are_filtered() {
        // 缺 framework / "Other" / Unit3D 都不进 sites：v1 检索臂只认 NexusPHP
        let p = write_temp_isolated(
            "framework",
            "boxsend.json",
            r#"{
          "sourceSites": [
            {"id": "nofw", "name": "没写框架", "url": "https://nofw.example/", "enabled": true},
            {"id": "other", "name": "其他", "url": "https://other.example/", "framework": "Other", "enabled": true},
            {"id": "u3d", "name": "Unit3D", "url": "https://u3d.example/", "framework": "Unit3D", "enabled": true},
            {"id": "nx", "name": "正常", "url": "https://nx.example/", "framework": "NexusPHP", "enabled": true}
          ],
          "downloader": {"url": "http://x"}
        }"#,
        );
        let cfg = Config::load(&p).unwrap();
        let ids: Vec<&str> = cfg.sites.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, vec!["nx"]);
    }

    #[test]
    fn source_disabled_override_parsed() {
        // 只当目标站：站规禁止把本站种子转到其他 tracker 时，配置层要保留这个开关。
        let p = write_temp_isolated(
            "source-disabled",
            "boxsend.json",
            r#"{
          "sourceSites": [
            {"id": "yinghua", "name": "樱花", "url": "https://pt.yinghuapt.top/", "framework": "NexusPHP", "enabled": true,
             "overrides": {"sourceDisabled": true}}
          ],
          "downloader": {"url": "http://x"}
        }"#,
        );
        let cfg = Config::load(&p).unwrap();
        let site = cfg.sites.iter().find(|s| s.id == "yinghua").unwrap();
        assert!(site.source_disabled);
    }

    #[test]
    fn announce_aliases_are_loaded() {
        // 页面域名 ≠ announce 域名（实机 luckpt / chdbits），别名要进 announce_hosts；
        // 配置里 overrides.announceHosts 还能追加
        let p = write_temp_isolated(
            "alias",
            "boxsend.json",
            r#"{
          "sourceSites": [
            {"id": "luckpt", "name": "幸运", "url": "https://pt.luckpt.de/", "framework": "NexusPHP", "enabled": true},
            {"id": "chdbits", "name": "彩虹岛", "url": "https://ptchdbits.co/", "framework": "NexusPHP", "enabled": true,
             "overrides": {"announceHosts": ["ChdBits.ORG"]}},
            {"id": "hdsky", "name": "天空", "url": "https://hdsky.me/", "framework": "NexusPHP", "enabled": true}
          ],
          "downloader": {"url": "http://x"}
        }"#,
        );
        let cfg = Config::load(&p).unwrap();
        let by_id = |id: &str| cfg.sites.iter().find(|s| s.id == id).unwrap();
        let luck = by_id("luckpt");
        assert!(luck.matches_tracker("tracker.luckpt.de"), "别名要能命中");
        assert!(luck.matches_tracker("pt.luckpt.de"));
        assert!(!luck.matches_tracker("luckpt.de.evil.example"));
        let cd = by_id("chdbits");
        assert!(cd.matches_tracker("chdbits.xyz"));
        assert!(cd.matches_tracker("chdbits.org"), "配置追加的别名也要生效");
        // 没有别名的站：仍然只认页面 host 与子域
        let sky = by_id("hdsky");
        assert!(sky.matches_tracker("tracker.hdsky.me"));
        assert!(!sky.matches_tracker("chdbits.xyz"));
    }

    #[test]
    fn announce_url_is_loaded_for_first_upload() {
        // 第一次向新站发种时 qB 里没有该站 tracker，只能靠配置里的完整地址
        let p = write_temp_isolated(
            "announce-url",
            "boxsend.json",
            r#"{
          "sourceSites": [
            {"id": "hdsky", "name": "天空", "url": "https://hdsky.me/", "framework": "NexusPHP", "enabled": true,
             "overrides": {"announceURL": "https://tracker.hdsky.me/announce.php?passkey=abc"}},
            {"id": "pter", "name": "猫站", "url": "https://pterclub.com/", "framework": "NexusPHP", "enabled": true}
          ],
          "downloader": {"url": "http://x"}
        }"#,
        );
        let cfg = Config::load(&p).unwrap();
        let sky = cfg.sites.iter().find(|s| s.id == "hdsky").unwrap();
        assert_eq!(
            sky.announce_url.as_deref(),
            Some("https://tracker.hdsky.me/announce.php?passkey=abc")
        );
        // 没配的站保持空，运行时才会回退到从 qB 现有 tracker 里找
        let pter = cfg.sites.iter().find(|s| s.id == "pter").unwrap();
        assert!(pter.announce_url.is_none());
    }

    #[test]
    fn per_site_user_agent_overrides_global() {
        // hdwing 的 cf_clearance 与创建它时的浏览器 UA 绑定；站点级 UA 不能污染全局，
        // 也不能让没配的站跟着换 UA。
        let p = write_temp_isolated(
            "site-user-agent",
            "boxsend.json",
            r#"{
          "userAgent": "global-agent",
          "sourceSites": [
            {"id": "hdwing", "name": "HDWinG", "url": "https://hdwing.org/", "framework": "NexusPHP", "enabled": true,
             "overrides": {"userAgent": "hdwing-browser-agent", "useCurl": true}},
            {"id": "plain", "name": "普通", "url": "https://plain.example/", "framework": "NexusPHP", "enabled": true}
          ],
          "downloader": {"url": "http://x"}
        }"#,
        );
        let cfg = Config::load(&p).unwrap();
        let hdwing = cfg.sites.iter().find(|s| s.id == "hdwing").unwrap();
        assert_eq!(hdwing.user_agent.as_deref(), Some("hdwing-browser-agent"));
        assert!(hdwing.use_curl);
        let plain = cfg.sites.iter().find(|s| s.id == "plain").unwrap();
        assert!(plain.user_agent.is_none());
        assert!(!plain.use_curl);
        assert_eq!(cfg.user_agent, "global-agent");
    }

    #[test]
    fn announce_url_host_merged_into_allowed_hosts() {
        // 配了 announceURL 且主机与页面域名不同：页面 host 和 announce host 都进清单，
        // 上传守卫能放行，已在做种的种子也不会被算成缺口。
        let p = write_temp_isolated(
            "announce-host-merge",
            "boxsend.json",
            r#"{
          "sourceSites": [
            {"id": "iloli", "name": "萝莉", "url": "https://mua.xloli.cc/", "framework": "NexusPHP", "enabled": true,
             "overrides": {"announceURL": "https://a.x-anime.cc/announce?passkey=abc"}}
          ],
          "downloader": {"url": "http://x"}
        }"#,
        );
        let cfg = Config::load(&p).unwrap();
        let s = cfg.sites.iter().find(|x| x.id == "iloli").unwrap();
        assert_eq!(
            s.announce_hosts,
            vec!["mua.xloli.cc".to_string(), "a.x-anime.cc".to_string()]
        );
        assert!(s.matches_tracker("a.x-anime.cc"));
        assert!(s.matches_tracker("mua.xloli.cc"));
        assert!(!s.matches_tracker("evil.example"));
    }

    #[test]
    fn announce_hosts_unchanged_without_announce_url() {
        // 没配 announceURL：清单与改动前逐项一致（该 id 无内置别名，只有页面 host）。
        let p = write_temp_isolated(
            "announce-host-plain",
            "boxsend.json",
            r#"{
          "sourceSites": [
            {"id": "hdsky", "name": "天空", "url": "https://hdsky.me/", "framework": "NexusPHP", "enabled": true}
          ],
          "downloader": {"url": "http://x"}
        }"#,
        );
        let cfg = Config::load(&p).unwrap();
        let s = cfg.sites.iter().find(|x| x.id == "hdsky").unwrap();
        assert_eq!(s.announce_hosts, vec!["hdsky.me".to_string()]);
        assert!(s.announce_url.is_none());
    }

    #[test]
    fn announce_url_manual_hosts_and_aliases_merge_without_dup() {
        // announceURL + 手写 announceHosts + 内置别名：三份合并、重复项只留一条。
        let p = write_temp_isolated(
            "announce-host-three-way",
            "boxsend.json",
            r#"{
          "sourceSites": [
            {"id": "multi", "name": "合并", "url": "https://m.example/", "framework": "NexusPHP", "enabled": true,
             "overrides": {"announceURL": "https://a.example/announce?passkey=x", "announceHosts": ["b.example", "c.example", "a.example"]}}
          ],
          "downloader": {"url": "http://x"}
        }"#,
        );
        let cfg = Config::load(&p).unwrap();
        let s = cfg.sites.iter().find(|x| x.id == "multi").unwrap();
        assert_eq!(
            s.announce_hosts,
            vec!["m.example", "b.example", "c.example", "a.example"]
        );
    }

    #[test]
    fn cookie_cloud_settings_are_parsed() {
        // GUI 的「CookieCloud」设置：host / key / password 齐了才算配好
        let p = write_temp_isolated(
            "cc",
            "boxsend.json",
            r#"{
          "sourceSites": [
            {"id": "nx", "name": "站", "url": "https://nx.example/", "framework": "NexusPHP", "enabled": true}
          ],
          "downloader": {"url": "http://x"},
          "cookieCloud": {"host": "http://127.0.0.1:8082/cookie", "key": "k1", "password": "p1", "pollMinutes": 30}
        }"#,
        );
        let cfg = Config::load(&p).unwrap();
        let cc = cfg.cookie_cloud.as_ref().expect("cookieCloud 段要读进来");
        assert_eq!(cc.host, "http://127.0.0.1:8082/cookie");
        assert_eq!(cc.key, "k1");
        assert!(cc.is_configured());
        // 缺 key/host 的不算配好（别拿空配置去发请求）
        let p2 = write_temp_isolated(
            "cc2",
            "boxsend.json",
            r#"{
          "sourceSites": [
            {"id": "nx", "name": "站", "url": "https://nx.example/", "framework": "NexusPHP", "enabled": true}
          ],
          "downloader": {"url": "http://x"},
          "cookieCloud": {"host": "", "key": "", "password": "p1"}
        }"#,
        );
        assert!(Config::load(&p2).unwrap().cookie_cloud.is_none());
    }

    #[test]
    fn negative_round_budget_is_clamped() {
        // 配置笔误（负预算）不能变成「整轮静默空转」
        let p = write_temp_isolated(
            "negbudget",
            "boxsend.json",
            r#"{
          "sourceSites": [
            {"id": "nx", "name": "正常", "url": "https://nx.example/", "framework": "NexusPHP", "enabled": true}
          ],
          "downloader": {"url": "http://x"},
          "assist": {"roundBudget": -5}
        }"#,
        );
        let cfg = Config::load(&p).unwrap();
        assert_eq!(cfg.coverage.search_budget, 0);
        assert_eq!(cfg.coverage.source_budget, 0);
    }

    #[test]
    fn negative_verify_timings_are_clamped() {
        // verifyWaitSec/verifyPollSec 负值不能 as u64 回绕成巨值（轮询 sleep 数年）
        let p = write_temp_isolated(
            "negverify",
            "boxsend.json",
            r#"{
          "sourceSites": [
            {"id": "nx", "name": "正常", "url": "https://nx.example/", "framework": "NexusPHP", "enabled": true}
          ],
          "downloader": {"url": "http://x"},
          "assist": {"verifyWaitSec": -10, "verifyPollSec": -3}
        }"#,
        );
        let cfg = Config::load(&p).unwrap();
        assert_eq!(cfg.coverage.verify_wait_sec, 0);
        assert_eq!(cfg.coverage.verify_poll_sec, 0);
    }

    #[test]
    fn skipped_sites_are_reported_with_reason() {
        // 启用但被框架/字段排除的站必须点名，不能让用户以为它们参与了
        let p = write_temp_isolated(
            "skipped",
            "boxsend.json",
            r#"{
          "sourceSites": [
            {"id": "u3", "name": "U3", "url": "https://u3.example/", "framework": "Unit3D", "enabled": true},
            {"id": "nourl", "name": "NoUrl", "framework": "NexusPHP", "enabled": true},
            {"id": "nx", "name": "NX", "url": "https://nx.example/", "framework": "NexusPHP", "enabled": true}
          ],
          "downloader": {"url": "http://x"}
        }"#,
        );
        let cfg = Config::load(&p).unwrap();
        assert_eq!(cfg.sites.len(), 1, "只有 nx 可用");
        let notice = cfg.skipped_notice().expect("应有排除提示");
        assert!(
            notice.contains("u3") && notice.contains("Unit3D"),
            "{notice}"
        );
        assert!(
            notice.contains("nourl") && notice.contains("缺 url"),
            "{notice}"
        );
    }

    #[test]
    fn image_floor_is_hardcoded_and_config_cannot_override() {
        // 2026-11-24：要图的站至少 3 张，改成代码硬规则；配置里写多少都不算。2026-11-25 加 ptlgs 4 张。
        let mut settings = crate::config::CoverageSettings::default();
        assert_eq!(settings.rules_for("qilin").require_images, Some(3));
        assert_eq!(settings.rules_for("ubits").require_images, Some(3));
        assert_eq!(settings.rules_for("tey").require_images, Some(3));
        assert_eq!(settings.rules_for("cangbao").require_images, Some(3));
        // 熊猫站规明说 4 张，保留更严的门槛
        assert_eq!(settings.rules_for("panda").require_images, Some(4));
        // ptlgs 要求 1 张海报 + 至少 3 张截图，总图数按 4 张
        assert_eq!(settings.rules_for("ptlgs").require_images, Some(4));
        // 财神同样按 1 张海报 + 3 张截图，且结构门禁默认打开
        let cspt = settings.rules_for("cspt");
        assert_eq!(cspt.require_images, Some(4));
        assert_eq!(cspt.require_poster, Some(1));
        assert_eq!(cspt.require_screenshots, Some(3));
        assert!(cspt.separate_mediainfo());
        assert!(cspt.descr_no_mediainfo());
        assert!(cspt.descr_no_linked_images());
        // 北洋园候选评论要求：MediaInfo 在截图前、副标题不重复片名；按代码硬规则。
        let tjupt = settings.rules_for("tjupt");
        assert!(tjupt.mediainfo_before_images());
        assert!(tjupt.subtitle_no_main_names());
        // 不要求图的站没有这道门禁
        assert_eq!(settings.rules_for("sbpt").require_images, None);
        // 观众站：合集只允许 Untouched 原盘（2026-12-04 管理员按“禁转合集”删过 Poirot）
        assert_eq!(
            settings.rules_for("audiences").collection_untouched_only,
            Some(true)
        );
        assert_eq!(
            settings.rules_for("cangbao").collection_untouched_only,
            None
        );
        // pthome 禁发 FGT/HDHome/Mp4Ba/RARBG 四个制作组的资源。
        // 2026-12-07《怪宴》DiY@HDHome 被站点以“禁止转载发布HDHome资源”退回。
        let pthome = settings.rules_for("pthome");
        for keyword in ["fgt", "hdhome", "mp4ba", "rarbg"] {
            assert!(
                pthome.banned_keywords.contains(&keyword.to_string()),
                "pthome 缺少禁发词 {keyword}"
            );
        }
        assert!(settings.rules_for("sbpt").banned_keywords.is_empty());

        settings.reseed_rules.insert(
            "cspt".into(),
            crate::gates::SiteRules {
                separate_mediainfo: Some(false),
                descr_no_mediainfo: Some(false),
                descr_no_linked_images: Some(false),
                ..Default::default()
            },
        );
        let cspt_after = settings.rules_for("cspt");
        assert!(
            cspt_after.separate_mediainfo(),
            "配置写 false 也不能关财神结构门禁"
        );
        assert!(
            cspt_after.descr_no_mediainfo(),
            "配置写 false 也不能关财神结构门禁"
        );
        assert!(
            cspt_after.descr_no_linked_images(),
            "配置写 false 也不能关财神结构门禁"
        );

        settings.reseed_rules.insert(
            "qilin".into(),
            crate::gates::SiteRules {
                require_images: Some(2),
                ..Default::default()
            },
        );
        assert_eq!(
            settings.rules_for("qilin").require_images,
            Some(3),
            "配置写的 2 张必须被硬规则覆盖"
        );
    }
}
