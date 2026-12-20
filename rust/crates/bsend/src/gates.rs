//! 发种门禁（G0–G3）：把站点规范变成可执行检查，供 `gatecheck` 与自动发种复用。
//!
//! 设计原则：**默认保守**。规则表没配的站点只自动发「分类/质量下拉全部唯一命中 +
//! 必填（简介/MediaInfo/链接）齐全 + 官方预审通过」的内容；任何一项不满足就 Block
//! （转人工），绝不放宽猜测。

use serde::{Deserialize, Serialize};

use chrono::{Datelike, FixedOffset, NaiveDateTime, Timelike, Utc};

/// 单条门禁的结论
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Block,
}

impl Verdict {
    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Pass => "pass",
            Verdict::Block => "block",
        }
    }
}

/// 一条门禁结果
#[derive(Debug, Clone)]
pub struct GateResult {
    pub gate: &'static str,
    pub verdict: Verdict,
    pub message: String,
}

/// 站点必须勾选的一个标签：字段名/前缀 + 复选框 value 或页面标签文案。
/// `value` 与 `label` 至少给一个；页面控件按任一命中即视为已勾上。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequiredTag {
    /// 复选框字段名/前缀（如 `tags[4][]`）
    pub field: String,
    /// 复选框 value（标签 id，如 agsvpt ⛵方舟 `52`）；与 label 任一命中即可
    pub value: Option<String>,
    /// 页面标签文案（日志/报错用）；与 value 任一命中即可
    pub label: Option<String>,
}

/// 分类下由页面 JS 异步注入的附加必填字段，取值口径。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CategoryFieldKind {
    /// 中文名：从副标题/简介抽中文片段；派生不出就记缺口，不发空值
    #[default]
    ChineseName,
    /// 英文名：取主标题；为空就记缺口，不发空值
    EnglishName,
    /// 剧集类型/地区：先按标题里的站点标签，再按简介产地/国家行归类，归不出用 `default`（兜底「其他」）
    SpecificCat,
    /// 电影制作国家/地区：只按简介里的产地/国家行归类，不拿标题地名或剧集标签顶替；归不出用 `default`
    District,
    /// 地区复选框：按片段里的真实控件勾选，不臆造字段名
    Checkbox,
}

/// 分类下一个 JS 异步注入的附加必填字段（静态上传页里没有这个控件）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryRequiredField {
    /// 表单字段名（以异步片段里的真实控件为准，不要凭空猜）
    pub field: String,
    pub kind: CategoryFieldKind,
    /// `SpecificCat` 归不出时的兜底值；`Checkbox` 的提交 value；其余类型不用
    pub default: Option<String>,
}

/// 某个分类（表单 `type` 值，如剧集 `402`）需要的附加必填字段。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryRule {
    /// 分类 value，与表单 `type` 字段值比对
    pub category: String,
    /// 分类控件定义片段的端点模板，`{catid}` 替换成分类值；
    /// 如 `showcategorydetail.php?catid={catid}`。拉到片段后以片段里的真实控件名为准。
    pub detail_endpoint: Option<String>,
    #[serde(default)]
    pub fields: Vec<CategoryRequiredField>,
}

/// 站点规范（`assist.reseedRules.<siteId>`；缺省全保守）
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteRules {
    /// 标题最大长度（字符）；超过即 Block
    pub title_max_len: Option<usize>,
    /// 主标题禁止出现汉字（站点只收英文发布名；中文名放副标题）
    pub title_no_cjk: Option<bool>,
    /// 简介至少包含几张图片（BBCode `[img]` 或 HTML `<img>`，按最终提交值计）。
    /// **不读配置**：由 [`image_floor`] 按站点硬编码，`rules_for` 每次覆盖这个值。
    pub require_images: Option<usize>,
    /// 简介必须按这些标题/标记的顺序出现（如 `["【转载出处】","【制作说明】","【海报】","【简介】","【info】","【截图】"]`）
    #[serde(default)]
    pub descr_order: Vec<String>,
    /// 是否要求简介里带 IMDb/豆瓣/TMDB 链接（缺省 true）
    pub require_links: Option<bool>,
    /// 是否要求 MediaInfo 非空（缺省 true）
    pub require_mediainfo: Option<bool>,
    /// 是否要求 MediaInfo 必须落在独立栏，不能内嵌简介（缺省 false；财神 true）
    pub separate_mediainfo: Option<bool>,
    /// 是否禁止简介里再出现 MediaInfo/BDInfo 块（缺省 false；财神 true）
    pub descr_no_mediainfo: Option<bool>,
    /// 简介里的 `[mediainfo]` 块必须存在，且放在第一张图之前（缺省 false；tjupt true）
    pub mediainfo_before_images: Option<bool>,
    /// 副标题名称区不能重复主标题的中英文名（缺省 false；tjupt true）
    pub subtitle_no_main_names: Option<bool>,
    /// 是否禁止图片外面再包一层 URL 链接（缺省 false；财神 true）
    pub descr_no_linked_images: Option<bool>,
    /// 禁发关键词（名称/副标题/简介命中即 Block）
    #[serde(default)]
    pub banned_keywords: Vec<String>,
    /// 只允许 Untouched 原盘合集：合集本身可以发，但 DIY/Remux/Encode/WEB-DL
    /// 合集一律 Block（观众站 2023.4.20 起按这条删种，原因写“禁转合集”）。
    pub collection_untouched_only: Option<bool>,
    /// 允许的分类（为空 = 不限制）；与站点「分类」下拉文案比对
    #[serde(default)]
    pub allowed_types: Vec<String>,
    /// 逐站显式选档覆盖：字段前缀 → 选项 value（实测取证后配置，消歧用）
    #[serde(default)]
    pub select_picks: std::collections::BTreeMap<String, String>,
    /// 复选框/多选组显式勾选：字段前缀（如 `style_sel`）→ 要勾选的标签文案列表
    /// （如 `["中字","国语"]`）。按页面真实标签归一匹配；匹配不到不臆造、保持未选。
    #[serde(default)]
    pub multi_picks: std::collections::BTreeMap<String, Vec<String>>,
    /// 站点必须勾选的标签（由配置 `reseedRules.<siteId>.requiredTags` 声明；
    /// 如 agsvpt ⛵方舟：字段 `tags[4][]`、value `52`。注意 `13` 是杜比、`51` 是合并，
    /// 不要混）。构造完成后仍未选中即记缺口并阻断发布；按页面真实控件自动勾，
    /// 勾不上不臆造。代码层不预设"某站所有种子一律勾某个标签"，是否需要由配置决定。
    #[serde(default)]
    pub required_tags: Vec<RequiredTag>,
    /// 分类下 JS 异步注入的附加必填字段（按分类 value 声明；静态上传页没有这些控件）。
    /// 配置 `reseedRules.<siteId>.categoryRules` 可覆盖/追加；缺省走 [`category_rules_default`]。
    #[serde(default)]
    pub category_rules: Vec<CategoryRule>,
    /// 必填字段名前缀（如 `["region_sel","style_sel"]`）：任一前缀下没有已选值
    /// 即判核心缺口并阻断发布；未配置的站点行为不变。
    #[serde(default)]
    pub required_fields: Vec<String>,
    /// 简介海报最低张数（硬规则，由 [`image_floor_detail`] 按站点覆盖；None = 不要求拆分）
    pub require_poster: Option<usize>,
    /// 简介截图最低张数（硬规则，由 [`image_floor_detail`] 按站点覆盖；None = 不要求拆分）
    pub require_screenshots: Option<usize>,
    /// 简介必须带 `[ptgen]` 豆瓣简介标签（UBits 实测：海报由 ptgen 渲染，
    /// 只放截图会被审核以“缺海报图”退回；None/false = 不要求）
    pub require_ptgen: Option<bool>,
    /// 简介格式：缺省 `bbcode` = 提交前把 HTML 转 BBCode（NexusPHP 的简介框是
    /// BBCode 编辑器，原样提交 HTML 会被转义成字面 `<fieldset>`）；显式 `html`
    /// 才保持 HTML 原样（仅用于确认支持 HTML 的站）。
    pub descr_format: Option<String>,
    /// 海报必须排在简介文字之前（青蛙、AGSVPT 实测：图在文末会被审核退回）。
    /// 开启后，提交前把简介里的第一张图移到最前面；已有多张图时只移动第一张，
    /// 其余截图顺序不变。
    pub poster_first: Option<bool>,
    /// 每日自动发种上限（缺省 2）
    pub daily_limit: Option<u32>,
    /// 上传请求超时秒数（缺省 120）：站点在服务端解 torrent、查重慢时可逐站放宽
    pub upload_timeout_sec: Option<u64>,
    /// 规则来源备注
    pub note: Option<String>,
}

impl SiteRules {
    pub fn require_links(&self) -> bool {
        self.require_links.unwrap_or(true)
    }
    pub fn require_mediainfo(&self) -> bool {
        self.require_mediainfo.unwrap_or(true)
    }
    pub fn separate_mediainfo(&self) -> bool {
        self.separate_mediainfo.unwrap_or(false)
    }
    pub fn descr_no_mediainfo(&self) -> bool {
        self.descr_no_mediainfo.unwrap_or(false)
    }
    pub fn mediainfo_before_images(&self) -> bool {
        self.mediainfo_before_images.unwrap_or(false)
    }
    pub fn subtitle_no_main_names(&self) -> bool {
        self.subtitle_no_main_names.unwrap_or(false)
    }
    pub fn descr_no_linked_images(&self) -> bool {
        self.descr_no_linked_images.unwrap_or(false)
    }
    pub fn daily_limit(&self) -> u32 {
        self.daily_limit.unwrap_or(2)
    }
    pub fn upload_timeout_sec(&self) -> u64 {
        self.upload_timeout_sec.unwrap_or(120).max(1)
    }
    /// 简介是否按 BBCode 提交：缺省是；只有显式 `html` 才保持 HTML。
    pub fn descr_is_bbcode(&self) -> bool {
        self.descr_format
            .as_deref()
            .is_none_or(|f| !f.eq_ignore_ascii_case("html"))
    }
}

/// 要图站点的图片底线：总图数 + 海报/截图拆分要求（硬规则，不读配置）。
/// `min_poster` / `min_screenshots` 为 0 表示该站不要求按独立字段拆分，只看总图数。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ImageFloor {
    pub min_total: usize,
    pub min_poster: usize,
    pub min_screenshots: usize,
}

/// 各站实测站规口径：
/// - 藏宝阁 / 优堡 / 太乙 / 麒麟：3 张（死图剪掉后不够就拦；只看总图数，不拆海报/截图）
/// - UBits：3 张截图 + `[ptgen]` 海报（站规要求海报；2026-12-06 383138 缺海报被退）
/// - 熊猫：4 张（站规更严，且要求分段顺序；只看总图数）
/// - 财神：4 张 = 1 张海报 + 3 张截图（站规明写）
/// - ptlgs：4 张 = 1 张海报 + 3 张截图（独立字段 `cover` / `screenshots`）
/// - agsvpt：1 张海报 + 1 张截图（缺海报或截图都会被审核退回）
/// - tjupt：至少 1 张图（管理要求补海报，按总图兜底，不拆海报/截图）
pub fn image_floor_detail(site_id: &str) -> Option<ImageFloor> {
    match site_id {
        "cangbao" | "tey" | "qilin" => Some(ImageFloor {
            min_total: 3,
            min_poster: 0,
            min_screenshots: 0,
        }),
        // UBits 的海报由简介里的 `[ptgen]` 豆瓣标签渲染，不算进 `[img]` 张数；
        // 仍然要求 3 张实拍截图。`image_split_counts` 会把 ptgen 记成 1 张海报。
        "ubits" => Some(ImageFloor {
            min_total: 3,
            min_poster: 1,
            min_screenshots: 3,
        }),
        "panda" => Some(ImageFloor {
            min_total: 4,
            min_poster: 0,
            min_screenshots: 0,
        }),
        // 财神站规：至少 1 张海报 + 3 张有效截图，且海报算第一张图。
        "cspt" => Some(ImageFloor {
            min_total: 4,
            min_poster: 1,
            min_screenshots: 3,
        }),
        "ptlgs" => Some(ImageFloor {
            min_total: 4,
            min_poster: 1,
            min_screenshots: 3,
        }),
        "agsvpt" => Some(ImageFloor {
            min_total: 2,
            min_poster: 1,
            min_screenshots: 1,
        }),
        "tjupt" => Some(ImageFloor {
            min_total: 1,
            min_poster: 0,
            min_screenshots: 0,
        }),
        // LongPT 站规：必须包含海报、横幅或 BD/HDDVD/DVD 封面（如果存在的话）。
        // 至少 1 张图，且首图按海报检查；首图是否竖版由审阅阶段探测宽高后补缺口。
        "longpt" => Some(ImageFloor {
            min_total: 1,
            min_poster: 1,
            min_screenshots: 0,
        }),
        _ => None,
    }
}

/// 实测站规兜底的分类附加必填字段（配置 `categoryRules` 非空时以配置为准）。
/// tjupt 的电影（`type=401`）和剧集（`type=402`）都有 `cname`/`ename`；电影另有
/// 必填 `district`，剧集另有 `specificcat`。这些控件由页面 JS 从
/// `showcategorydetail.php?catid=<分类>` 异步注入，静态上传页里没有；不补就被
/// 服务端以“有项目没有填写”退回。字段名以异步片段为准，这里只存实测口径。
pub fn category_rules_default(site_id: &str) -> Vec<CategoryRule> {
    match site_id {
        "tjupt" => vec![
            CategoryRule {
                category: "401".into(),
                detail_endpoint: Some("showcategorydetail.php?catid={catid}".into()),
                fields: vec![
                    CategoryRequiredField {
                        field: "cname".into(),
                        kind: CategoryFieldKind::ChineseName,
                        default: None,
                    },
                    CategoryRequiredField {
                        field: "ename".into(),
                        kind: CategoryFieldKind::EnglishName,
                        default: None,
                    },
                    CategoryRequiredField {
                        field: "district".into(),
                        kind: CategoryFieldKind::District,
                        default: Some("其他".into()),
                    },
                ],
            },
            CategoryRule {
                category: "402".into(),
                detail_endpoint: Some("showcategorydetail.php?catid={catid}".into()),
                fields: vec![
                    CategoryRequiredField {
                        field: "cname".into(),
                        kind: CategoryFieldKind::ChineseName,
                        default: None,
                    },
                    CategoryRequiredField {
                        field: "ename".into(),
                        kind: CategoryFieldKind::EnglishName,
                        default: None,
                    },
                    CategoryRequiredField {
                        field: "specificcat".into(),
                        kind: CategoryFieldKind::SpecificCat,
                        default: Some("其他".into()),
                    },
                ],
            },
        ],
        _ => Vec::new(),
    }
}

/// 站点允许发布的周期时间窗，按北京时间（UTC+8）计算。
/// 当前只有 `gtk`、`longpt`、`yinghua` 三个站实测站规要求 User 等级
/// 周六 12:00–周日 23:59 才能发布；窗口外直接阻断，不能只靠人工看。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublishWindow {
    /// 0 = 周一，6 = 周日
    start_weekday: u32,
    start_minute: u32,
    /// 结束日；`end_minute` 含这一分钟（1439 = 23:59）
    end_weekday: u32,
    end_minute: u32,
}

impl PublishWindow {
    pub const fn new(
        start_weekday: u32,
        start_minute: u32,
        end_weekday: u32,
        end_minute: u32,
    ) -> Self {
        Self {
            start_weekday,
            start_minute,
            end_weekday,
            end_minute,
        }
    }

    pub fn label(&self) -> String {
        format!(
            "{} {}–{} {}",
            weekday_label(self.start_weekday),
            minute_label(self.start_minute),
            weekday_label(self.end_weekday),
            minute_label(self.end_minute)
        )
    }

    /// 用“周内第几分钟”判断，跨周边界的窗口也能算对。
    pub fn is_open(&self, now: NaiveDateTime) -> bool {
        let day = now.weekday().num_days_from_monday();
        let minute = now.hour() * 60 + now.minute();
        let current = day * 24 * 60 + minute;
        let start = self.start_weekday * 24 * 60 + self.start_minute;
        let end = self.end_weekday * 24 * 60 + self.end_minute;
        if start <= end {
            current >= start && current <= end
        } else {
            current >= start || current <= end
        }
    }
}

fn weekday_label(day: u32) -> &'static str {
    ["周一", "周二", "周三", "周四", "周五", "周六", "周日"]
        .get(day as usize)
        .copied()
        .unwrap_or("未知")
}

fn minute_label(minute: u32) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

/// 实测站规的发布窗口；窗口统一按北京时间，不看本机系统时区。
pub fn publish_window_for(site_id: &str) -> Option<PublishWindow> {
    match site_id {
        "gtk" | "longpt" | "yinghua" => Some(PublishWindow::new(5, 12 * 60, 6, 23 * 60 + 59)),
        _ => None,
    }
}

/// 当前北京时间；只用于发布窗口判断。
pub fn beijing_now() -> NaiveDateTime {
    let offset = FixedOffset::east_opt(8 * 3600).expect("UTC+8 固定偏移");
    Utc::now().with_timezone(&offset).naive_local()
}

/// 窗口外返回阻断原因；无窗口或窗口内返回 `None`。
pub fn publish_window_block_reason(site_id: &str, now: NaiveDateTime) -> Option<String> {
    let window = publish_window_for(site_id)?;
    if window.is_open(now) {
        return None;
    }
    Some(format!(
        "站规只允许 {} 发布；当前北京时间 {}，等到窗口内再发",
        window.label(),
        now.format("%Y-%m-%d %H:%M")
    ))
}

/// 要图的站点最低图数：硬规则，不读配置。
/// 这些站的审核会逐张看图，少于门槛必被退回；`At least 3` 是 2026-11-24 定下的底线。
/// 熊猫高清站规另外明说“4 张图 + 段序”，比底线更严，保留 4，免得按 3 张发又被退。
/// ptlgs 上传页要求独立 `cover` 海报 + 至少 3 张 `screenshots`，所以按 4 张算总图数。
pub fn image_floor(site_id: &str) -> Option<usize> {
    image_floor_detail(site_id).map(|f| f.min_total)
}

/// 主标题里是否有汉字（CJK Unified Ideographs + 扩展 A + 兼容区）。
/// 只判汉字，不把中文标点/全角括号当“中文”，避免误伤英文标题里的装饰符号。
pub fn has_cjk(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(
            c as u32,
            0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF
        )
    })
}

/// 简介里图片数量：BBCode `[img]`/`[img=…]` 与 HTML `<img>` 都算。
/// 按最终提交值统计，所以剪死图后这里会同步减少。
pub fn image_count(descr: &str) -> usize {
    let lower = descr.to_ascii_lowercase();
    let mut count = 0usize;
    let mut from = 0usize;
    while let Some(p) = lower[from..].find("[img") {
        let at = from + p + 4;
        let next = lower.as_bytes().get(at).copied();
        if matches!(next, Some(b']') | Some(b'=')) {
            count += 1;
        }
        from = at;
    }
    from = 0;
    while let Some(p) = lower[from..].find("<img") {
        count += 1;
        from += p + 4;
    }
    count
}

/// 简介里第一张图的字节位置：BBCode `[img]`/`[img=…]` 与 HTML `<img>` 都算。
fn first_image_pos(descr: &str) -> Option<usize> {
    let lower = descr.to_ascii_lowercase();
    let mut pos: Option<usize> = None;
    let mut from = 0usize;
    while let Some(p) = lower[from..].find("[img") {
        let abs = from + p;
        let at = abs + 4;
        let next = lower.as_bytes().get(at).copied();
        if matches!(next, Some(b']') | Some(b'=')) {
            pos = Some(pos.map_or(abs, |old| old.min(abs)));
        }
        from = at;
    }
    if let Some(p) = lower.find("<img") {
        pos = Some(pos.map_or(p, |old| old.min(p)));
    }
    pos
}

/// 简介里 `[mediainfo]` 块的起始位置；没有就算缺块。
fn mediainfo_block_pos(descr: &str) -> Option<usize> {
    descr.to_ascii_lowercase().find("[mediainfo]")
}

/// 副标题名称区里重复主标题片名的部分。名称区只取第一个 `|` / `｜` 之前；
/// 名称之间按 `/` / `／` 切，尾部 `| 4K | 类型` 不参与比较。
fn repeated_subtitle_names(subtitle: &str, main_names: &[String]) -> Vec<String> {
    if main_names.is_empty() {
        return Vec::new();
    }
    let head = subtitle
        .split(['|', '｜'])
        .next()
        .unwrap_or(subtitle)
        .trim();
    let mut repeated = Vec::new();
    for part in head.split(['/', '／']).map(str::trim) {
        if part.is_empty() {
            continue;
        }
        if main_names
            .iter()
            .any(|name| !name.trim().is_empty() && part.eq_ignore_ascii_case(name.trim()))
            && !repeated.iter().any(|seen| seen == part)
        {
            repeated.push(part.to_string());
        }
    }
    repeated
}

/// 按规则要求的标题标记顺序检查简介；返回（缺失项，顺序错误项）。
/// 标记按字面匹配（可带中文方括号），这样正文里偶然出现的“简介”不会误判。
pub fn descr_order_gaps(descr: &str, order: &[String]) -> (Vec<String>, Vec<String>) {
    let mut missing = Vec::new();
    let mut out_of_order = Vec::new();
    let mut last = 0usize;
    for label in order {
        match descr.find(label) {
            None => missing.push(label.clone()),
            Some(pos) => {
                if pos < last {
                    out_of_order.push(label.clone());
                }
                last = pos;
            }
        }
    }
    (missing, out_of_order)
}

/// 门禁输入（来自审阅结果；不直接碰网络）
pub struct GateInput<'a> {
    pub rules: &'a SiteRules,
    pub name: &'a str,
    pub subtitle: &'a str,
    pub descr: &'a str,
    pub mediainfo: &'a str,
    /// MediaInfo 落到哪个独立字段；`None` 或「内嵌简介」都算没有独立栏
    pub mediainfo_field: Option<&'a str>,
    pub has_links: bool,
    /// 站内分类文案（选中下拉的 label；None = 未选中）
    pub type_label: Option<&'a str>,
    /// 核心缺口（来自 analyze_form：type/medium/codec/standard/audiocodec 未选）
    pub core_gaps: &'a [String],
    /// 规则判定的必填字段缺口（`apply_site_rules` 写入；每条文案含「必填缺失」）；非空即 Block
    pub required_gaps: &'a [String],
    /// 海报张数（独立字段有值按字段算；否则第一张简介图算海报）
    pub poster_count: usize,
    /// 截图张数（独立字段按行算；否则其余简介图算截图）
    pub screenshot_count: usize,
    /// 官方预审结论：None = 站点无预审；Some(false) = 未通过
    pub audit_passed: Option<bool>,
    /// 源页有豆瓣条目 id；UBits 这类站的 `[ptgen]` 海报只在有豆瓣条目时强制
    pub has_douban: bool,
    /// 源页种子级禁转声明（标题标签、详情行、发布者声明）
    pub forbid_repost: bool,
    /// 源页种子级限转声明（需先确认目标站在允许范围）
    pub limited_repost: bool,
    /// 主标题里可识别的中英文名；用于检查副标题是否重复片名
    pub main_title_names: &'a [String],
}

/// 跑全部门禁；返回逐条结果。全部 Pass 才算通过。
pub fn evaluate(input: &GateInput<'_>) -> Vec<GateResult> {
    let mut out = Vec::new();
    let mut add = |gate: &'static str, ok: bool, msg: String| {
        out.push(GateResult {
            gate,
            verdict: if ok { Verdict::Pass } else { Verdict::Block },
            message: msg,
        });
    };

    // G1 分类：必须唯一命中
    let type_gap = input
        .core_gaps
        .iter()
        .any(|g| g == "type" || g == "type 未选");
    add(
        "G1 分类",
        !type_gap,
        if type_gap {
            "分类未选中（站内分类与样本类型不匹配或存在歧义）".into()
        } else {
            format!("分类={}", input.type_label.unwrap_or("已选中"))
        },
    );

    // G1 分类白名单（规则配置时）
    if !input.rules.allowed_types.is_empty() {
        let label = input.type_label.unwrap_or("");
        let ok = input
            .rules
            .allowed_types
            .iter()
            .any(|t| label.contains(t.as_str()));
        add(
            "G1 分类白名单",
            ok,
            if ok {
                format!("分类「{label}」在白名单内")
            } else {
                format!(
                    "分类「{label}」不在白名单（{}）",
                    input.rules.allowed_types.join("/")
                )
            },
        );
    }

    // G2 质量档：核心缺口里除 type 之外的一项都不许有
    let quality_gaps: Vec<&String> = input
        .core_gaps
        .iter()
        .filter(|g| *g != "type" && g.as_str() != "type 未选")
        .collect();
    add(
        "G2 质量档",
        quality_gaps.is_empty(),
        if quality_gaps.is_empty() {
            "分类/媒介/编码/分辨率/音频 全部命中".into()
        } else {
            format!(
                "质量下拉有缺口：{}",
                quality_gaps
                    .iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join("；")
            )
        },
    );

    // G3 必填字段 / 必需标签（规则配置的单选/复选组；已有本地缺口时也参与判定，
    // 例如分类异步字段派生不出值，缺口不能被门禁吞掉）
    if !input.rules.required_fields.is_empty()
        || !input.rules.required_tags.is_empty()
        || !input.required_gaps.is_empty()
    {
        add(
            "G3 必填字段",
            input.required_gaps.is_empty(),
            if input.required_gaps.is_empty() {
                "必填字段与必需标签均已选中".into()
            } else {
                input.required_gaps.join("；")
            },
        );
    }

    // G3 必填：简介
    add(
        "G3 简介",
        !input.descr.trim().is_empty(),
        if input.descr.trim().is_empty() {
            "简介为空".into()
        } else {
            format!("简介 {} 字节", input.descr.len())
        },
    );

    // G3 必填：简介图片数量（按最终提交值，死图被剪掉后会在这里暴露）
    if let Some(min) = input.rules.require_images {
        let n = image_count(input.descr);
        add(
            "G3 简介图片",
            n >= min,
            if n >= min {
                format!("简介图片 {n} 张 ≥ {min}")
            } else {
                format!("简介图片仅 {n} 张 < 站点要求 {min}（跑图床重传或补截图）")
            },
        );
    }

    // G3 海报 / 截图拆分（站点按独立字段或首图拆分要求时才检查）
    if let Some(min_poster) = input.rules.require_poster {
        add(
            "G3 海报",
            input.poster_count >= min_poster,
            if input.poster_count >= min_poster {
                format!("海报 {} 张 ≥ {min_poster}", input.poster_count)
            } else {
                format!(
                    "海报仅 {} 张 < 站点要求 {min_poster}（补海报）",
                    input.poster_count
                )
            },
        );
    }
    if let Some(min_shots) = input.rules.require_screenshots {
        add(
            "G3 截图",
            input.screenshot_count >= min_shots,
            if input.screenshot_count >= min_shots {
                format!("截图 {} 张 ≥ {min_shots}", input.screenshot_count)
            } else {
                format!(
                    "截图仅 {} 张 < 站点要求 {min_shots}（补截图）",
                    input.screenshot_count
                )
            },
        );
    }
    // UBits 的海报不在 `[img]` 里，而是由 `[ptgen]` 豆瓣标签在详情页渲染。
    // 有豆瓣条目时必须带这个标签，否则 3 张截图会被判“缺海报图”（383138 现场）。
    // 没有豆瓣条目的内容仍按“海报 + 3 张截图”的图片下限走，不硬塞 ptgen。
    if input.rules.require_ptgen.unwrap_or(false) && input.has_douban {
        let has_ptgen = input.descr.to_ascii_lowercase().contains("[ptgen]");
        add(
            "G3 豆瓣海报",
            has_ptgen,
            if has_ptgen {
                "简介含 [ptgen] 豆瓣简介，详情页会渲染海报".into()
            } else {
                "简介缺少 [ptgen] 豆瓣简介标签，详情页没有海报（站点会按缺海报退回）".into()
            },
        );
    }

    // G3 简介顺序（配置了才检查；标记按字面匹配）
    if !input.rules.descr_order.is_empty() {
        let (missing, out_of_order) = descr_order_gaps(input.descr, &input.rules.descr_order);
        let ok = missing.is_empty() && out_of_order.is_empty();
        let mut msg = if ok {
            format!("简介顺序符合：{}", input.rules.descr_order.join(" → "))
        } else {
            let mut parts = Vec::new();
            if !missing.is_empty() {
                parts.push(format!("缺标记 {}", missing.join("/")));
            }
            if !out_of_order.is_empty() {
                parts.push(format!("顺序错误 {}", out_of_order.join("/")));
            }
            format!(
                "简介顺序不合规：{}；要求 {}",
                parts.join("；"),
                input.rules.descr_order.join(" → ")
            )
        };
        if !ok {
            msg.push_str("（源简介需重排后再发）");
        }
        add("G3 简介顺序", ok, msg);
    }

    if input.rules.require_mediainfo() {
        add(
            "G3 MediaInfo",
            !input.mediainfo.trim().is_empty(),
            if input.mediainfo.trim().is_empty() {
                "MediaInfo 为空（站点要求必填）".into()
            } else {
                format!("MediaInfo {} 字节", input.mediainfo.len())
            },
        );
    }

    // 财神：MediaInfo 必须落在独立栏，不能内嵌简介
    if input.rules.separate_mediainfo() {
        let field = input.mediainfo_field.unwrap_or("");
        let ok = !field.is_empty() && field != "内嵌简介";
        add(
            "G3 MediaInfo 独立栏",
            ok,
            if ok {
                format!("MediaInfo 落在独立栏 {field}")
            } else {
                "MediaInfo 没有落到独立栏（不能只塞在简介里）".into()
            },
        );
    }

    // 财神：简介正文里不能再出现 MediaInfo/BDInfo 块
    if input.rules.descr_no_mediainfo() {
        let bad = descr_has_mediainfo_block(input.descr);
        add(
            "G3 简介不含 MediaInfo",
            !bad,
            if bad {
                "简介里仍带 MediaInfo/BDInfo 块：技术信息只放独立栏，简介里删掉".into()
            } else {
                "简介正文没有 MediaInfo/BDInfo 块".into()
            },
        );
    }

    // 北洋园：MediaInfo 必须用 [mediainfo] 包住，并放在第一张截图之前
    if input.rules.mediainfo_before_images() {
        let block = mediainfo_block_pos(input.descr);
        let image = first_image_pos(input.descr);
        let ok = match (block, image) {
            (Some(block), Some(image)) => block < image,
            (Some(_), None) => true,
            (None, _) => false,
        };
        add(
            "G3 MediaInfo 在截图前",
            ok,
            if ok {
                "简介里有 [mediainfo] 块，且在第一张图之前".into()
            } else if block.is_none() {
                "简介里没有 [mediainfo] 块：用 [mediainfo]...[/mediainfo] 包住并放在截图前".into()
            } else {
                "简介里的 [mediainfo] 块位于第一张图之后：管理要求放在截图前面".into()
            },
        );
    }

    // 北洋园：副标题名称区不能重复主标题已有的中英文名
    if input.rules.subtitle_no_main_names() {
        let repeated = repeated_subtitle_names(input.subtitle, input.main_title_names);
        add(
            "G3 副标题不重复片名",
            repeated.is_empty(),
            if repeated.is_empty() {
                "副标题名称区没有重复主标题片名".into()
            } else {
                format!(
                    "副标题名称区重复主标题片名：{}；只留别名和 | 4K 等尾部信息",
                    repeated.join(" / ")
                )
            },
        );
    }

    // 财神：图片外面不要再包一层 URL 链接
    if input.rules.descr_no_linked_images() {
        let bad = has_url_wrapped_image(input.descr);
        add(
            "G3 图片不包 URL",
            !bad,
            if bad {
                "简介里有图片外层再包 [url]/<a>：站点要求图片裸放".into()
            } else {
                "简介图片外层没有 URL 链接".into()
            },
        );
    }

    // G3 必填：条目链接（规则可放宽）
    if input.rules.require_links() {
        add(
            "G3 条目链接",
            input.has_links,
            if input.has_links {
                "简介带 IMDb/豆瓣/TMDB 链接".into()
            } else {
                "简介缺 IMDb/豆瓣/TMDB 链接".into()
            },
        );
    }

    // G4 标题长度
    if let Some(max) = input.rules.title_max_len {
        let n = input.name.chars().count();
        add(
            "G4 标题长度",
            n <= max,
            if n <= max {
                format!("标题 {n} 字符 ≤ {max}")
            } else {
                format!("标题 {n} 字符 > 站点上限 {max}")
            },
        );
    }

    // G4 标题禁中文（站点明确要求主标题纯英文）
    if input.rules.title_no_cjk.unwrap_or(false) {
        let bad = has_cjk(input.name);
        add(
            "G4 标题禁中文",
            !bad,
            if bad {
                format!("主标题含汉字：{}（中文名请放副标题）", input.name)
            } else {
                "主标题不含汉字".into()
            },
        );
    }

    // G4 禁发关键词
    if !input.rules.banned_keywords.is_empty() {
        let hay = format!("{} {} {}", input.name, input.subtitle, input.descr).to_lowercase();
        let hit: Vec<&String> = input
            .rules
            .banned_keywords
            .iter()
            .filter(|k| hay.contains(&k.to_lowercase()))
            .collect();
        add(
            "G4 禁发词",
            hit.is_empty(),
            if hit.is_empty() {
                "未命中禁发词".into()
            } else {
                format!(
                    "命中禁发词：{}",
                    hit.iter().map(|s| s.as_str()).collect::<Vec<_>>().join("/")
                )
            },
        );
    }

    // G4 转载权限：源页种子级禁转/限转声明
    if input.forbid_repost {
        add(
            "G4 转载权限",
            false,
            "源页标注禁转：该种子禁止转载，不能发到本站；后续自动发种不再尝试".into(),
        );
    } else if input.limited_repost {
        add(
            "G4 转载权限",
            false,
            "源页标注限转：需先确认本站是否在允许转载的范围内，未确认前不自动发".into(),
        );
    } else {
        add("G4 转载权限", true, "源页没有种子级禁转/限转声明".into());
    }

    // G4 合集规则：只允许 Untouched 原盘合集（观众站）
    if input.rules.collection_untouched_only.unwrap_or(false) {
        let collection = is_collection_release(input.name, input.subtitle);
        let untouched = is_untouched_collection(input.name, input.subtitle);
        let ok = !collection || untouched;
        add(
            "G4 合集规则",
            ok,
            if ok {
                if collection {
                    "合集为 Untouched 原盘，符合站点合集规则".into()
                } else {
                    "不是合集，站点合集规则不适用".into()
                }
            } else {
                "观众站只允许 Untouched 原盘合集；本条是 Encode/Remux/DIY/WEB-DL 合集（管理员按“禁转合集”删除过），Block".into()
            },
        );
    }

    // G5 官方预审
    match input.audit_passed {
        Some(true) => add("G5 官方预审", true, "官方预审通过".into()),
        Some(false) => add("G5 官方预审", false, "官方预审未通过（❌ 未清零）".into()),
        None => add("G5 官方预审", true, "站点无官方预审接口（跳过）".into()),
    }

    out
}

/// 发布名/副标题是否在说“合集”（多季范围、Collection、套装、合集）。
fn is_collection_release(name: &str, subtitle: &str) -> bool {
    let hay = format!("{name} {subtitle}").to_lowercase();
    const MARKERS: [&str; 7] = [
        "collection",
        "complete series",
        "box set",
        "boxset",
        "合集",
        "套装",
        "season 1-",
    ];
    if MARKERS.iter().any(|m| hay.contains(m)) {
        return true;
    }
    has_season_range(&hay)
}

/// 标题里是否有 `S01-S13` / `S1-13` / `Season 1-13` / `1-13季` 这类多季范围。
fn has_season_range(hay: &str) -> bool {
    let bytes = hay.as_bytes();
    // 英文 S01-S13 / S1-13
    for i in 0..bytes.len() {
        if bytes[i] != b's' || i + 2 >= bytes.len() || !bytes[i + 1].is_ascii_digit() {
            continue;
        }
        let mut j = i + 1;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
        }
        if j >= bytes.len() || bytes[j] != b'-' {
            continue;
        }
        let mut k = j + 1;
        if k < bytes.len() && bytes[k] == b's' {
            k += 1;
        }
        let start = k;
        while k < bytes.len() && bytes[k].is_ascii_digit() {
            k += 1;
        }
        if k > start {
            return true;
        }
    }
    // 中文 1-13季 / 第1-13季
    for (pos, _) in hay.match_indices('季') {
        let before = &hay[..pos];
        let Some(dash) = before.rfind('-') else {
            continue;
        };
        let left_ok = before[..dash]
            .chars()
            .last()
            .is_some_and(|c| c.is_ascii_digit());
        let right_ok = before[dash + 1..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit());
        if left_ok && right_ok {
            return true;
        }
    }
    // 英文 Season 1-13
    if let Some(pos) = hay.find("season ") {
        let rest = &hay[pos + "season ".len()..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            let after = &rest[digits.len()..];
            if let Some(after_dash) = after.strip_prefix('-') {
                if after_dash
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_digit())
                {
                    return true;
                }
            }
        }
    }
    false
}

/// 合集是否 Untouched 原盘：标题必须明确写原盘/BDMV/ISO，且没有 Encode/Remux/DIY/WEB-DL 痕迹。
fn is_untouched_collection(name: &str, subtitle: &str) -> bool {
    let hay = format!("{name} {subtitle}").to_lowercase();
    const PROCESSED: [&str; 11] = [
        "remux", "diy", "encode", "x264", "x265", "web-dl", "webdl", "webrip", "hdtv", "bdrip",
        "brrip",
    ];
    if PROCESSED.iter().any(|m| hay.contains(m)) {
        return false;
    }
    const UNTOUCHED: [&str; 7] = ["untouched", "原盘", "bdmv", "iso", "bd25", "bd50", "bd66"];
    if UNTOUCHED.iter().any(|m| hay.contains(m)) {
        return true;
    }
    // 只写 Blu-ray/BluRay、没有重封装/重编码痕迹时，按原盘处理（AVC/HEVC
    // 也可能是原盘自带编码，不能只凭编码名判成 Encode）。
    hay.contains("blu-ray") || hay.contains("bluray")
}

/// 简介里是否还含 MediaInfo/BDInfo 块。
/// 先看 BBCode/HTML 的 code、quote、pre、fieldset 块，再看整段简介本身。
pub fn descr_has_mediainfo_block(descr: &str) -> bool {
    let lower = descr.to_ascii_lowercase();
    for (open, close) in [
        ("[code]", "[/code]"),
        ("[quote]", "[/quote]"),
        ("<pre", "</pre>"),
        ("<fieldset", "</fieldset>"),
        ("<code", "</code>"),
    ] {
        let mut start = 0;
        while let Some(p) = lower[start..].find(open) {
            let p = start + p;
            let body_start = p + open.len();
            let Some(q) = lower[body_start..].find(close) else {
                break;
            };
            let body = &descr[body_start..body_start + q];
            if looks_like_mediainfo_block(body) {
                return true;
            }
            start = body_start + q + close.len();
        }
    }
    looks_like_mediainfo_block(descr)
}

/// 把简介里的 MediaInfo/BDInfo 技术块剪掉，保留正文和图片。
///
/// 只在目标站有独立 MediaInfo 字段时调用：源站常把技术块放在 `[quote]` 或
/// `<fieldset>` 里，目标站会把整段简介原样收下，官方预审再判“简介包含 MediaInfo”。
/// 先处理外层 quote/fieldset，再处理内层 code/pre；整段简介本身就是技术块时返回空串。
pub fn strip_mediainfo_block(descr: &str) -> String {
    let mut out = descr.to_string();
    for (open, close) in [
        ("[quote]", "[/quote]"),
        ("<fieldset", "</fieldset>"),
        ("[code]", "[/code]"),
        ("<pre", "</pre>"),
        ("<code", "</code>"),
    ] {
        let mut search_from = 0;
        loop {
            let lower = out.to_ascii_lowercase();
            let Some(rel) = lower[search_from..].find(open) else {
                break;
            };
            let start = search_from + rel;
            let body_start = start + open.len();
            let Some(rel_close) = lower[body_start..].find(close) else {
                break;
            };
            let body_end = body_start + rel_close;
            let end = body_end + close.len();
            if looks_like_mediainfo_block(&out[body_start..body_end]) {
                out.replace_range(start..end, "");
                search_from = start;
            } else {
                search_from = end;
            }
        }
    }
    if looks_like_mediainfo_block(&out) {
        // 整段都被判成技术块时不能连图一起清空：源站常把 MediaInfo 和截图放在
        // 同一个未闭合的 `<fieldset>` 里，直接返回空串会让官方预审判“图片数量不足”。
        // 这里只保留图片，正文里的技术行全部丢掉。
        let images = crate::reseed::image_urls_from_descr(&out);
        if !images.is_empty() {
            return images
                .iter()
                .map(|u| format!("<br/><img src=\"{u}\" />"))
                .collect::<String>()
                .trim_start_matches("<br/>")
                .to_string();
        }
        return String::new();
    }
    out.trim().to_string()
}

fn looks_like_mediainfo_block(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    if lower.contains("disc label")
        && (lower.contains("playlist") || lower.contains("bdinfo"))
        && lower.contains("video:")
    {
        return true;
    }
    const KEYS: [&str; 13] = [
        "unique id",
        "disc info",
        "disc label",
        "playlist report",
        "bdinfo",
        "total bitrate",
        "format",
        "duration",
        "bit rate",
        "width",
        "height",
        "codec id",
        "video:",
    ];
    let hits = KEYS.iter().filter(|k| lower.contains(**k)).count();
    let lines = text.lines().filter(|l| !l.trim().is_empty()).count();
    // 两个泛词（Format、Width）在普通文案里也可能出现；至少 3 个 MediaInfo 特征
    // 加 5 行才按技术块处理，避免把带尺寸说明的普通简介误判。
    hits >= 3 && lines >= 5
}

/// 简介里是否有图片被 `[url]` / `<a>` 再包一层。
pub fn has_url_wrapped_image(descr: &str) -> bool {
    let lower = descr.to_ascii_lowercase();
    for (open, close, img) in [("[url", "[/url]", "[img"), ("<a ", "</a>", "<img")] {
        let mut start = 0;
        while let Some(p) = lower[start..].find(open) {
            let p = start + p;
            let Some(close_at) = lower[p..].find(close).map(|q| p + q) else {
                break;
            };
            let Some(img_at) = lower[p..].find(img).map(|q| p + q) else {
                break;
            };
            if img_at > p && img_at < close_at {
                return true;
            }
            start = close_at + close.len();
        }
    }
    false
}

/// 门禁汇总：全 Pass 才允许自动发
pub fn all_passed(results: &[GateResult]) -> bool {
    results.iter().all(|r| r.verdict == Verdict::Pass)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn window_time(day: u32, hour: u32, minute: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 12, day)
            .unwrap()
            .and_hms_opt(hour, minute, 0)
            .unwrap()
    }

    #[test]
    fn weekend_publish_window_opens_saturday_noon_and_closes_sunday_end() {
        let window = publish_window_for("gtk").unwrap();
        assert_eq!(window.label(), "周六 12:00–周日 23:59");
        assert!(!window.is_open(window_time(12, 11, 59)));
        assert!(window.is_open(window_time(12, 12, 0)));
        assert!(window.is_open(window_time(13, 23, 59)));
        assert!(!window.is_open(window_time(14, 0, 0)));
    }

    #[test]
    fn publish_window_block_reason_is_site_specific_and_includes_beijing_time() {
        let closed = window_time(12, 11, 0);
        let reason = publish_window_block_reason("longpt", closed).unwrap();
        assert!(reason.contains("周六 12:00–周日 23:59"), "{reason}");
        assert!(reason.contains("当前北京时间 2026-12-12 11:00"), "{reason}");
        assert!(publish_window_block_reason("gtk", window_time(12, 12, 0)).is_none());
        assert!(publish_window_block_reason("mock", closed).is_none());
    }

    #[test]
    fn publish_window_supports_cross_week_boundary() {
        let window = PublishWindow::new(6, 22 * 60, 0, 2 * 60);
        assert!(!window.is_open(window_time(13, 21, 59)));
        assert!(window.is_open(window_time(13, 22, 0)));
        assert!(window.is_open(window_time(14, 1, 0)));
        assert!(!window.is_open(window_time(14, 2, 1)));
    }

    fn base_input<'a>(rules: &'a SiteRules) -> GateInput<'a> {
        GateInput {
            rules,
            name: "Show.Complete.1080p.HDTV.x264-GRP",
            subtitle: "国产剧 全41集",
            descr: "简介 https://www.imdb.com/title/tt1/",
            mediainfo: "General\nFormat : MPEG-4",
            mediainfo_field: Some("technical_info"),
            has_links: true,
            type_label: Some("剧集"),
            core_gaps: &[],
            required_gaps: &[],
            poster_count: 0,
            screenshot_count: 0,
            audit_passed: Some(true),
            has_douban: false,
            forbid_repost: false,
            limited_repost: false,
            main_title_names: &[],
        }
    }

    #[test]
    fn upload_timeout_defaults_to_120_and_honors_site_override() {
        let mut rules = SiteRules::default();
        assert_eq!(rules.upload_timeout_sec(), 120);
        rules.upload_timeout_sec = Some(300);
        assert_eq!(rules.upload_timeout_sec(), 300);
        rules.upload_timeout_sec = Some(0);
        assert_eq!(rules.upload_timeout_sec(), 1);
    }

    #[test]
    fn first_image_pos_is_absolute_when_multiple_images_exist() {
        // 第二个 [img] 的查找起点在第一个之后，位置必须加回 from；
        // 否则第二张图的相对偏移 0 会冒充“第一张图在开头”，把前面的 [mediainfo] 判到图后。
        let descr =
            "[mediainfo]General[/mediainfo]\n\n[img]https://img3.pixhost.to/a.jpg[/img]\n[img]https://img3.pixhost.to/b.jpg[/img]";
        assert_eq!(first_image_pos(descr), Some(descr.find("[img]").unwrap()));
    }

    #[test]
    fn tjupt_mediainfo_before_images_and_subtitle_names_are_blocked() {
        let rules = SiteRules {
            mediainfo_before_images: Some(true),
            subtitle_no_main_names: Some(true),
            ..Default::default()
        };
        let names = vec!["坠落".to_string(), "The Fall".to_string()];
        let mut input = base_input(&rules);
        input.main_title_names = &names;
        input.subtitle = "坠落 / 魔幻旅程 / The Fall | 4K | 类型: 剧情";
        input.descr =
            "简介\n[img]https://img3.pixhost.to/a.jpg[/img]\n[mediainfo]General[/mediainfo]";
        let out = evaluate(&input);
        let media = out
            .iter()
            .find(|r| r.gate == "G3 MediaInfo 在截图前")
            .unwrap();
        assert_eq!(media.verdict, Verdict::Block, "{}", media.message);
        let subtitle = out
            .iter()
            .find(|r| r.gate == "G3 副标题不重复片名")
            .unwrap();
        assert_eq!(subtitle.verdict, Verdict::Block, "{}", subtitle.message);
        assert!(subtitle.message.contains("坠落"), "{}", subtitle.message);
        assert!(
            subtitle.message.contains("The Fall"),
            "{}",
            subtitle.message
        );

        input.subtitle = "魔幻旅程 / 墜落天使 | 4K | 类型: 剧情";
        input.descr = "[mediainfo]General[/mediainfo]\n[img]https://img3.pixhost.to/a.jpg[/img]";
        let out = evaluate(&input);
        assert!(
            out.iter()
                .find(|r| r.gate == "G3 MediaInfo 在截图前")
                .unwrap()
                .verdict
                == Verdict::Pass
        );
        assert!(
            out.iter()
                .find(|r| r.gate == "G3 副标题不重复片名")
                .unwrap()
                .verdict
                == Verdict::Pass
        );
    }

    #[test]
    fn repost_gate_blocks_forbidden_and_limited_sources() {
        let rules = SiteRules::default();
        let mut input = base_input(&rules);
        input.forbid_repost = true;
        let out = evaluate(&input);
        let gate = out.iter().find(|r| r.gate == "G4 转载权限").unwrap();
        assert_eq!(gate.verdict, Verdict::Block, "{gate:?}");
        assert!(gate.message.contains("禁转"), "{gate:?}");

        let mut input = base_input(&rules);
        input.limited_repost = true;
        let out = evaluate(&input);
        let gate = out.iter().find(|r| r.gate == "G4 转载权限").unwrap();
        assert_eq!(gate.verdict, Verdict::Block, "{gate:?}");
        assert!(gate.message.contains("限转"), "{gate:?}");

        let input = base_input(&rules);
        let out = evaluate(&input);
        let gate = out.iter().find(|r| r.gate == "G4 转载权限").unwrap();
        assert_eq!(gate.verdict, Verdict::Pass, "{gate:?}");
    }

    #[test]
    fn audiences_collection_rule_blocks_encode_boxset() {
        let rules = SiteRules {
            collection_untouched_only: Some(true),
            ..Default::default()
        };
        let mut input = base_input(&rules);
        input.name = "Agatha.Christies.Poirot.S01-S13.Collection.Bluray.1080p.x265.10bit.MNHD-FRDS";
        input.subtitle = "全13季";
        let out = evaluate(&input);
        let gate = out.iter().find(|r| r.gate == "G4 合集规则").unwrap();
        assert_eq!(gate.verdict, Verdict::Block, "{gate:?}");
        assert!(gate.message.contains("Untouched 原盘合集"));
    }

    #[test]
    fn audiences_collection_rule_allows_single_season_and_untouched_boxset() {
        let rules = SiteRules {
            collection_untouched_only: Some(true),
            ..Default::default()
        };
        // 单季不是合集，规则不适用；单季写“全41集”也不该被当成多季合集
        let mut input = base_input(&rules);
        input.name = "Agatha.Christies.Poirot.S01.1080p.Bluray.x265-GRP";
        input.subtitle = "第1季 全41集";
        let out = evaluate(&input);
        assert_eq!(
            out.iter()
                .find(|r| r.gate == "G4 合集规则")
                .unwrap()
                .verdict,
            Verdict::Pass
        );
        // Untouched 原盘合集允许
        let mut input = base_input(&rules);
        input.name = "The.Matrix.Ultimate.Collection.1970.2160p.UHD.BluRay.Untouched-GRP";
        input.subtitle = "套装合集";
        let out = evaluate(&input);
        assert_eq!(
            out.iter()
                .find(|r| r.gate == "G4 合集规则")
                .unwrap()
                .verdict,
            Verdict::Pass
        );
    }

    #[test]
    fn collection_rule_is_only_added_when_configured() {
        let rules = SiteRules::default();
        let mut input = base_input(&rules);
        input.name = "Agatha.Christies.Poirot.S01-S13.Collection.Bluray.1080p.x265.10bit.MNHD-FRDS";
        let out = evaluate(&input);
        assert!(out.iter().all(|r| r.gate != "G4 合集规则"));
    }

    #[test]
    fn clean_input_passes_all_gates() {
        let rules = SiteRules::default();
        let out = evaluate(&base_input(&rules));
        assert!(all_passed(&out), "{out:?}");
        assert!(out.iter().any(|r| r.gate == "G5 官方预审"));
    }

    #[test]
    fn quality_gap_blocks() {
        let rules = SiteRules::default();
        let gaps = vec!["medium_sel 未选".to_string()];
        let mut input = base_input(&rules);
        input.core_gaps = &gaps;
        let out = evaluate(&input);
        assert!(!all_passed(&out));
        let g2 = out.iter().find(|r| r.gate == "G2 质量档").unwrap();
        assert_eq!(g2.verdict, Verdict::Block);
    }

    #[test]
    fn type_gap_and_whitelist_block() {
        let rules = SiteRules {
            allowed_types: vec!["电视剧".into(), "电影".into()],
            ..Default::default()
        };
        let gaps = vec!["type 未选".to_string()];
        let mut input = base_input(&rules);
        input.core_gaps = &gaps;
        input.type_label = Some("综艺");
        let out = evaluate(&input);
        assert!(out
            .iter()
            .any(|r| r.gate == "G1 分类" && r.verdict == Verdict::Block));
        assert!(out
            .iter()
            .any(|r| r.gate == "G1 分类白名单" && r.verdict == Verdict::Block));
    }

    #[test]
    fn required_fields_and_audit_block() {
        let rules = SiteRules::default();
        let mut input = base_input(&rules);
        input.mediainfo = "";
        input.has_links = false;
        input.audit_passed = Some(false);
        let out = evaluate(&input);
        assert!(out
            .iter()
            .any(|r| r.gate == "G3 MediaInfo" && r.verdict == Verdict::Block));
        assert!(out
            .iter()
            .any(|r| r.gate == "G3 条目链接" && r.verdict == Verdict::Block));
        assert!(out
            .iter()
            .any(|r| r.gate == "G5 官方预审" && r.verdict == Verdict::Block));
    }

    #[test]
    fn title_len_and_banned_words_block() {
        let rules = SiteRules {
            title_max_len: Some(10),
            banned_keywords: vec!["枪版".into()],
            ..Default::default()
        };
        let mut input = base_input(&rules);
        input.descr = "这里是枪版资源";
        let out = evaluate(&input);
        assert!(out
            .iter()
            .any(|r| r.gate == "G4 标题长度" && r.verdict == Verdict::Block));
        assert!(out
            .iter()
            .any(|r| r.gate == "G4 禁发词" && r.verdict == Verdict::Block));
    }

    #[test]
    fn required_field_gap_blocks_with_message() {
        let rules = SiteRules {
            required_fields: vec!["region_sel".into(), "style_sel".into()],
            ..Default::default()
        };
        let gaps = vec![
            "必填缺失：region_sel[4]".into(),
            "必填缺失：style_sel[4][]（配置标签未命中：中字）".into(),
        ];
        let mut input = base_input(&rules);
        input.required_gaps = &gaps;
        let out = evaluate(&input);
        let gate = out
            .iter()
            .find(|r| r.gate == "G3 必填字段")
            .expect("应出现必填字段门禁");
        assert_eq!(gate.verdict, Verdict::Block);
        assert!(gate.message.contains("必填缺失"));
        assert!(gate.message.contains("style_sel[4][]"));
        assert!(!all_passed(&out));
    }

    #[test]
    fn required_field_gate_shows_local_gap_when_unconfigured() {
        // 站点没配 requiredFields/requiredTags，但已有本地缺口（如分类异步字段
        // 派生不出值）：门禁仍要把缺口展示出来并拦下，和真实提交前硬拦口径一致。
        let rules = SiteRules::default();
        let gaps = vec!["必填缺失：region_sel[4]".into()];
        let mut input = base_input(&rules);
        input.required_gaps = &gaps;
        let out = evaluate(&input);
        let gate = out
            .iter()
            .find(|r| r.gate == "G3 必填字段")
            .expect("有本地缺口就应出现必填字段门禁");
        assert_eq!(gate.verdict, Verdict::Block);
        assert!(gate.message.contains("region_sel[4]"), "{gate:?}");
        assert!(!all_passed(&out));
    }

    #[test]
    fn required_field_filled_passes() {
        let rules = SiteRules {
            required_fields: vec!["region_sel".into()],
            ..Default::default()
        };
        let input = base_input(&rules);
        let out = evaluate(&input);
        let gate = out
            .iter()
            .find(|r| r.gate == "G3 必填字段")
            .expect("应出现必填字段门禁");
        assert_eq!(gate.verdict, Verdict::Pass);
    }

    #[test]
    fn rules_can_relax_optional_fields() {
        let rules = SiteRules {
            require_links: Some(false),
            require_mediainfo: Some(false),
            ..Default::default()
        };
        let mut input = base_input(&rules);
        input.mediainfo = "";
        input.has_links = false;
        let out = evaluate(&input);
        assert!(all_passed(&out), "{out:?}");
    }

    #[test]
    fn banned_group_blocks_pthome_hdhome_release() {
        // pthome 站规禁发 HDHome 任一官组资源；2026-12-07《怪宴》
        // DiY@HDHome 上传被站点退回“禁止转载发布HDHome资源”。
        let rules = SiteRules {
            banned_keywords: vec!["hdhome".into()],
            ..Default::default()
        };
        let mut input = base_input(&rules);
        input.name = "Murder.by.Death.1976.1080p.BluRay.AVC.DTS-HD.MA.2.0-DiY@HDHome";
        let out = evaluate(&input);
        let gate = out
            .iter()
            .find(|r| r.gate == "G4 禁发词")
            .expect("应出现禁发词门禁");
        assert_eq!(gate.verdict, Verdict::Block);
        assert!(gate.message.contains("hdhome"), "{gate:?}");
    }

    #[test]
    fn title_no_cjk_blocks_chinese_main_title() {
        let rules = SiteRules {
            title_no_cjk: Some(true),
            ..Default::default()
        };
        let mut input = base_input(&rules);
        input.name = "星球大战9：天行者崛起 Star.Wars.Episode.IX.2019.1080p-GRP";
        let out = evaluate(&input);
        let gate = out
            .iter()
            .find(|r| r.gate == "G4 标题禁中文")
            .expect("应出现标题禁中文门禁");
        assert_eq!(gate.verdict, Verdict::Block);
        assert!(gate.message.contains("主标题含汉字"));
    }

    #[test]
    fn title_no_cjk_allows_english_only() {
        let rules = SiteRules {
            title_no_cjk: Some(true),
            ..Default::default()
        };
        let input = base_input(&rules);
        let out = evaluate(&input);
        assert!(all_passed(&out), "{out:?}");
    }

    #[test]
    fn image_count_handles_bbcode_and_html() {
        assert_eq!(image_count("无图"), 0);
        assert_eq!(image_count("[img]https://a/1.jpg[/img]"), 1);
        assert_eq!(
            image_count("[img=200x100]https://a/1.jpg[/img]<img src=\"x\">"),
            2
        );
        assert_eq!(image_count("[img]x[/img]\n[IMG]y[/IMG]"), 2);
        assert_eq!(image_count("[img=]x[/img]"), 1);
        assert_eq!(image_count("[imgs]x[/imgs]"), 0);
    }

    #[test]
    fn require_images_blocks_too_few() {
        let rules = SiteRules {
            require_images: Some(3),
            ..Default::default()
        };
        let mut input = base_input(&rules);
        input.descr = "[img]https://a/1.jpg[/img]\n[img]https://a/2.jpg[/img]";
        let out = evaluate(&input);
        let gate = out
            .iter()
            .find(|r| r.gate == "G3 简介图片")
            .expect("应出现简介图片门禁");
        assert_eq!(gate.verdict, Verdict::Block);
        assert!(gate.message.contains("仅 2 张"));
    }

    #[test]
    fn descr_order_blocks_missing_and_out_of_order() {
        let rules = SiteRules {
            descr_order: vec![
                "【转载出处】".into(),
                "【制作说明】".into(),
                "【海报】".into(),
                "【简介】".into(),
                "【info】".into(),
                "【截图】".into(),
            ],
            ..Default::default()
        };
        let mut input = base_input(&rules);
        input.descr = "【简介】正文\n【海报】[img]x[/img]\n【截图】[img]y[/img]";
        let out = evaluate(&input);
        let gate = out
            .iter()
            .find(|r| r.gate == "G3 简介顺序")
            .expect("应出现简介顺序门禁");
        assert_eq!(gate.verdict, Verdict::Block);
        assert!(gate.message.contains("缺标记"));
        assert!(gate.message.contains("顺序错误"));
    }

    #[test]
    fn descr_order_passes_when_sections_in_order() {
        let rules = SiteRules {
            descr_order: vec!["【转载出处】".into(), "【海报】".into(), "【截图】".into()],
            ..Default::default()
        };
        let mut input = base_input(&rules);
        input.descr = "【转载出处】TLF\n【海报】[img]x[/img]\n【截图】[img]y[/img]";
        let out = evaluate(&input);
        assert!(all_passed(&out), "{out:?}");
    }

    #[test]
    fn image_floor_detail_covers_new_sites() {
        let agsvpt = image_floor_detail("agsvpt").unwrap();
        assert_eq!(agsvpt.min_total, 2);
        assert_eq!(agsvpt.min_poster, 1);
        assert_eq!(agsvpt.min_screenshots, 1);
        let tjupt = image_floor_detail("tjupt").unwrap();
        assert_eq!(tjupt.min_total, 1);
        assert_eq!(tjupt.min_poster, 0);
        assert_eq!(tjupt.min_screenshots, 0);
        let ptlgs = image_floor_detail("ptlgs").unwrap();
        assert_eq!(ptlgs.min_total, 4);
        assert_eq!(ptlgs.min_poster, 1);
        assert_eq!(ptlgs.min_screenshots, 3);
        // 原有总图数站点不拆海报/截图（回归：不能把 3 张按 1 海报 + 2 截图误拦）
        let cangbao = image_floor_detail("cangbao").unwrap();
        assert_eq!(
            (
                cangbao.min_total,
                cangbao.min_poster,
                cangbao.min_screenshots
            ),
            (3, 0, 0)
        );
        // UBits：3 张截图 + ptgen 海报；只放 3 张截图会被退“缺海报图”
        let ubits = image_floor_detail("ubits").unwrap();
        assert_eq!(
            (ubits.min_total, ubits.min_poster, ubits.min_screenshots),
            (3, 1, 3)
        );
        let panda = image_floor_detail("panda").unwrap();
        assert_eq!(
            (panda.min_total, panda.min_poster, panda.min_screenshots),
            (4, 0, 0)
        );
        // 财神：1 张海报 + 3 张截图（211038/211036 就是因为少于 3 张截图被退）
        let cspt = image_floor_detail("cspt").unwrap();
        assert_eq!(
            (cspt.min_total, cspt.min_poster, cspt.min_screenshots),
            (4, 1, 3)
        );
        // LongPT：站规要求必须有海报/封面；首图是不是竖版海报由发种前单独探测
        let longpt = image_floor_detail("longpt").unwrap();
        assert_eq!(
            (longpt.min_total, longpt.min_poster, longpt.min_screenshots),
            (1, 1, 0)
        );
        assert!(image_floor_detail("unknown").is_none());
    }

    #[test]
    fn cspt_structure_gates_block_mediainfo_in_descr_and_linked_images() {
        let rules = SiteRules {
            separate_mediainfo: Some(true),
            descr_no_mediainfo: Some(true),
            descr_no_linked_images: Some(true),
            require_poster: Some(1),
            require_screenshots: Some(3),
            ..Default::default()
        };
        // 红：MediaInfo 内嵌简介、图片外层包 URL、没有独立 MediaInfo 栏
        let mut input = base_input(&rules);
        input.mediainfo_field = Some("内嵌简介");
        input.descr = "[quote][b]MediaInfo[/b]\n[code]General\nUnique ID : 1\nFormat : AVC\nDuration : 1h\nWidth : 1920\nHeight : 1080[/code][/quote]\n[url=https://a/1.jpg][img]https://a/1.jpg[/img][/url]";
        let out = evaluate(&input);
        for gate in [
            "G3 MediaInfo 独立栏",
            "G3 简介不含 MediaInfo",
            "G3 图片不包 URL",
            "G3 海报",
            "G3 截图",
        ] {
            assert!(
                out.iter()
                    .any(|r| r.gate == gate && r.verdict == Verdict::Block),
                "门禁 {gate} 应拦下：{out:?}"
            );
        }
        // 普通简介只出现 Format、Width 两个泛词，不能被当成 MediaInfo 块
        let mut prose = base_input(&rules);
        prose.descr = "Format: 1080p\nWidth: 1920\n第一段正文\n第二段正文\n第三段正文";
        let out = evaluate(&prose);
        assert!(
            out.iter()
                .any(|r| r.gate == "G3 简介不含 MediaInfo" && r.verdict == Verdict::Pass),
            "泛词不能误判成 MediaInfo：{out:?}"
        );
        // 绿：MediaInfo 在独立栏、简介只放正文和图
        let mut ok = base_input(&rules);
        ok.descr = "正文\n[img]https://a/poster.jpg[/img]\n[img]https://a/1.jpg[/img]\n[img]https://a/2.jpg[/img]\n[img]https://a/3.jpg[/img]";
        ok.poster_count = 1;
        ok.screenshot_count = 3;
        let out = evaluate(&ok);
        assert!(all_passed(&out), "{out:?}");
    }

    #[test]
    fn required_tag_52_gate_blocks_when_missing_then_passes() {
        // 配置声明上传必须勾 ⛵方舟（value 52；13 是杜比、51 是合并，不要混）
        let rules = SiteRules {
            required_tags: vec![RequiredTag {
                field: "tags[4][]".into(),
                value: Some("52".into()),
                label: Some("方舟".into()),
            }],
            ..Default::default()
        };
        // 红：配置要求的 52 标签没勾上 → 必填字段门禁拦下，并点名是哪个标签
        let gaps = vec!["必填缺失：tags[4][]（必需标签「方舟」未勾选）".into()];
        let mut input = base_input(&rules);
        input.required_gaps = &gaps;
        let out = evaluate(&input);
        let gate = out
            .iter()
            .find(|r| r.gate == "G3 必填字段")
            .expect("配了 requiredTags 就要出现必填字段门禁");
        assert_eq!(gate.verdict, Verdict::Block);
        assert!(gate.message.contains("方舟"));
        assert!(!all_passed(&out));
        // 绿：标签已勾上、无缺口 → 通过
        let input2 = base_input(&rules);
        let out2 = evaluate(&input2);
        assert!(all_passed(&out2), "{out2:?}");
    }

    #[test]
    fn poster_screenshot_split_gate_blocks_and_passes() {
        let rules = SiteRules {
            require_poster: Some(1),
            require_screenshots: Some(1),
            ..Default::default()
        };
        // 红：没海报也没截图
        let mut input = base_input(&rules);
        input.poster_count = 0;
        input.screenshot_count = 0;
        let out = evaluate(&input);
        assert!(out
            .iter()
            .any(|r| r.gate == "G3 海报" && r.verdict == Verdict::Block));
        assert!(out
            .iter()
            .any(|r| r.gate == "G3 截图" && r.verdict == Verdict::Block));
        // 红：有海报、没截图
        input.poster_count = 1;
        let out = evaluate(&input);
        assert!(out
            .iter()
            .any(|r| r.gate == "G3 截图" && r.verdict == Verdict::Block));
        // 绿：海报 1、截图 1
        input.screenshot_count = 1;
        let out = evaluate(&input);
        assert!(all_passed(&out), "{out:?}");
    }

    #[test]
    fn ubits_requires_ptgen_poster_tag() {
        let rules = SiteRules {
            require_poster: Some(1),
            require_screenshots: Some(3),
            require_ptgen: Some(true),
            ..Default::default()
        };
        // 红：有豆瓣条目、3 张截图、没有 ptgen（383138 就是这样被退“缺海报图”）
        let mut input = base_input(&rules);
        input.has_douban = true;
        input.poster_count = 1;
        input.screenshot_count = 3;
        input.descr =
            "[img]https://a/1.jpg[/img]\n[img]https://a/2.jpg[/img]\n[img]https://a/3.jpg[/img]";
        let out = evaluate(&input);
        let gate = out
            .iter()
            .find(|r| r.gate == "G3 豆瓣海报")
            .expect("UBits 必须出现 ptgen 海报门禁");
        assert_eq!(gate.verdict, Verdict::Block);
        assert!(gate.message.contains("ptgen"));
        // 绿：加上 ptgen 后通过
        input.descr = "[ptgen]https://movie.douban.com/subject/1295045/[/ptgen]\n[img]https://a/1.jpg[/img]\n[img]https://a/2.jpg[/img]\n[img]https://a/3.jpg[/img]";
        let out = evaluate(&input);
        assert!(all_passed(&out), "{out:?}");
        // 没有豆瓣条目的内容不硬塞 ptgen，仍按图片下限（海报 + 3 张截图）判断
        input.has_douban = false;
        input.descr = "[img]https://a/poster.jpg[/img]\n[img]https://a/1.jpg[/img]\n[img]https://a/2.jpg[/img]\n[img]https://a/3.jpg[/img]";
        let out = evaluate(&input);
        assert!(
            out.iter().all(|r| r.gate != "G3 豆瓣海报"),
            "无豆瓣条目不出现 ptgen 门禁：{out:?}"
        );
        assert!(all_passed(&out), "{out:?}");
    }

    #[test]
    fn site_rules_deserialize_allowed_types() {
        // 配置里的 camelCase 字段必须真的落到结构体，否则 iloli 只收动画的白名单是空转。
        let rules: SiteRules =
            serde_json::from_str(r#"{"allowedTypes":["动画"],"selectPicks":{"type":"405"}}"#)
                .unwrap();
        assert_eq!(rules.allowed_types, vec!["动画".to_string()]);
        assert_eq!(
            rules.select_picks.get("type").map(String::as_str),
            Some("405")
        );
    }

    #[test]
    fn strip_mediainfo_block_removes_technical_quote_but_keeps_images() {
        let descr = "[b]剧情简介[/b]\n这是一部电影。\n[quote][b]MediaInfo[/b]\n[code]General\nUnique ID : 1\nFormat : AVC\nDuration : 1h\nWidth : 1920\nHeight : 1080[/code][/quote]\n[img]https://img.example/1.jpg[/img]";
        let out = strip_mediainfo_block(descr);
        assert!(!descr_has_mediainfo_block(&out), "{out}");
        assert!(out.contains("剧情简介"));
        assert!(out.contains("https://img.example/1.jpg"));
        assert!(!out.contains("Unique ID"));
    }

    #[test]
    fn strip_mediainfo_block_keeps_normal_quote() {
        let descr = "[quote]普通引用：Format 是格式，Width 是宽度。[/quote]\n[img]https://img.example/1.jpg[/img]";
        assert_eq!(strip_mediainfo_block(descr), descr);
    }

    #[test]
    fn strip_mediainfo_block_handles_blank_lines_between_bdinfo_rows() {
        let descr = "[quote]\n\nDISC INFO:\n\nDisc Label: Movie\n\nPLAYLIST REPORT:\n\nName: 00800.MPLS\n\nLength: 1:46:33\n\nTotal Bitrate: 39.58 Mbps\n\nVIDEO:\n\nCodec Bitrate Description\n\nMPEG-4 AVC Video 32768 kbps 1080p\n\nAUDIO:\n\nDTS-HD Master Audio English 3548 kbps 5.1\n\n[/quote]\n[img]https://img.example/1.jpg[/img]";
        assert!(descr_has_mediainfo_block(descr));
        let out = strip_mediainfo_block(descr);
        assert!(!descr_has_mediainfo_block(&out), "{out}");
        assert!(!out.contains("DISC INFO"), "{out}");
        assert!(out.contains("https://img.example/1.jpg"), "{out}");
    }

    #[test]
    fn strip_mediainfo_block_keeps_images_when_whole_descr_is_technical() {
        let descr = concat!(
            "<fieldset><br />General<br />Unique ID : 1<br />Format : AVC<br />",
            "Duration : 1h<br />Width : 1920<br />Height : 1080<br />",
            "<img src=\"https://img.example/1.jpg\" />",
            "<img src=\"https://img.example/2.jpg\" />",
            "<img src=\"https://img.example/3.jpg\" />"
        );
        let out = strip_mediainfo_block(descr);
        assert!(!descr_has_mediainfo_block(&out), "{out}");
        assert_eq!(crate::reseed::image_urls_from_descr(&out).len(), 3, "{out}");
    }
}
