//! 上传页标签判据：把每个 tag 复选框映射到一个内容判据，或明确列为“不自动勾”。
//!
//! 目标不是“能匹配多少算多少”，而是每个页面上的标签都有结论：
//! - `Auto(key)`：按发布要素判断该不该勾；
//! - `Never(reason)`：明确不自动勾（声明类、题材类、分类类、无法从种子元数据判断）；
//! - 没有映射：整条上传中止，提示补判据，不再静默留空。
//!
//! 站点可能把不同分类的标签放在不同字段组（`tags[4][]` 影视、`tags[6][]` 有声书等）；
//! 这里按站点固定当前发种使用的字段组，避免同一个「中字」把两个分类组都勾上。

use std::collections::BTreeSet;

use super::*;

/// 标签判据（一个标签只映射到一个判据）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TagKey {
    ChineseSubs,
    ChineseEnglishSubs,
    EnglishSubs,
    ChineseAudio,
    CantoneseAudio,
    EnglishAudio,
    Completed,
    Ongoing,
    Episodes,
    Remux,
    BluRay,
    BluRayDisk,
    BluRayDiy,
    UhdBluRay,
    WebDl,
    MUhd,
    ThreeD,
    Uhd4k,
    FullHd1080p,
    Uhd8k,
    Landscape,
    Portrait,
    HdrGeneric,
    Hdr10,
    Hdr10Plus,
    DolbyVision,
    Hlg,
    HdrVivid,
    Sdr,
    TenBit,
    SixtyFps,
    HighFrame,
    HighBitrate,
    HighBitrateAndFrame,
    HighScore,
    SpecialEffects,
    SpecialEffectsSubs,
    Atmos,
    DolbyAudio,
    Diy,
    HiResAudio,
    MultiAudio,
    ChineseEnglishAudio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TagRule {
    Auto(TagKey),
    Never(&'static str),
}

/// 给页面核对用的逐项结论。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagDecision {
    pub field: String,
    pub value: String,
    pub label: String,
    pub check: bool,
    pub reason: String,
}

#[derive(Debug, Clone, Default)]
pub(super) struct TagPlan {
    pub picked: Vec<String>,
    pub decisions: Vec<TagDecision>,
    pub unknown: Vec<String>,
}

/// 站点当前发种使用的标签字段组。影视/动漫/有声书共用 `tags` 前缀时，必须选对组。
fn preferred_tag_field(site_id: &str) -> Option<&'static str> {
    match site_id {
        "crabpt" | "panda" | "ptba" | "iloli" | "ptfans" => Some("tags[4][]"),
        "ptsbao" => Some("tags[1][]"),
        _ => None,
    }
}

/// 标签字段名判断：`tags`、`tags[]`、`tags[4][]` 都归标签策略管。
pub(super) fn is_tag_field(name: &str) -> bool {
    name == "tags" || name.starts_with("tags[") || name.starts_with("tags_")
}

/// 页面标签文案归一：去掉零宽字符/空白、全角加号，截掉站点附注，统一小写。
fn normalize_label(label: &str) -> String {
    let mut s: String = label
        .chars()
        .filter(|c| !matches!(c, '\u{200b}' | '\u{feff}'))
        .collect();
    s = s.replace('＋', "+");
    // 有的站点把第二个标签或规则说明换行塞进同一格；只取第一行主文案。
    let first_line = s.lines().next().unwrap_or("").to_string();
    s = first_line;
    // 站点会在标签后附「【音乐分类可选】」「(请使用...)」等说明；只取主文案。
    if let Some(i) = s.find(['（', '(', '【']) {
        s.truncate(i);
    }
    s.chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase()
}

/// 标签文案 → 判据。没列到的返回 None，由调用方阻断并提示补表。
fn rule_for(label: &str) -> Option<TagRule> {
    let s = normalize_label(label);
    let rule = match s.as_str() {
        // 字幕/音轨：能从标题、副标题、简介、MediaInfo 推出来
        "中字" | "中文字幕" => TagRule::Auto(TagKey::ChineseSubs),
        "中英双字" | "中英双语" | "中英双语字幕" => {
            TagRule::Auto(TagKey::ChineseEnglishSubs)
        }
        "英字" | "ensub" | "英文字幕" => TagRule::Auto(TagKey::EnglishSubs),
        "国语" | "国配" => TagRule::Auto(TagKey::ChineseAudio),
        "粤语" | "粤配" => TagRule::Auto(TagKey::CantoneseAudio),
        "英语" => TagRule::Auto(TagKey::EnglishAudio),
        "国英双语" => TagRule::Auto(TagKey::ChineseEnglishAudio),
        "多音轨" => TagRule::Auto(TagKey::MultiAudio),
        "hi-res" => TagRule::Auto(TagKey::HiResAudio),

        // 剧集形态
        "完结" => TagRule::Auto(TagKey::Completed),
        "连载" | "未完结" => TagRule::Auto(TagKey::Ongoing),
        "分集" => TagRule::Auto(TagKey::Episodes),

        // 片源/封装
        "remux" => TagRule::Auto(TagKey::Remux),
        "diy" => TagRule::Auto(TagKey::Diy),
        "blu-ray" | "bluray" => TagRule::Auto(TagKey::BluRay),
        "原生原盘" | "原生" | "原盘" => TagRule::Auto(TagKey::BluRayDisk),
        "原盘diy" => TagRule::Auto(TagKey::BluRayDiy),
        "原盘bdmv" | "原盘iso" => TagRule::Never(
            "原盘 BDMV/ISO 需要看种子内的目录结构才能区分，标题和简介不足以判定；默认不勾",
        ),
        "uhdblu-ray" | "uhdbluray" => TagRule::Auto(TagKey::UhdBluRay),
        "web-dl" | "webdl" => TagRule::Auto(TagKey::WebDl),
        "muhd" => TagRule::Auto(TagKey::MUhd),
        "3d" => TagRule::Auto(TagKey::ThreeD),

        // 分辨率/画质
        "4k" => TagRule::Auto(TagKey::Uhd4k),
        "1080p" => TagRule::Auto(TagKey::FullHd1080p),
        "8k" => TagRule::Auto(TagKey::Uhd8k),
        "横屏hor" => TagRule::Auto(TagKey::Landscape),
        "竖屏ver" => TagRule::Auto(TagKey::Portrait),
        "hdr" | "hdr真彩" => TagRule::Auto(TagKey::HdrGeneric),
        "hdr10" => TagRule::Auto(TagKey::Hdr10),
        "hdr10+" => TagRule::Auto(TagKey::Hdr10Plus),
        "dolbyvision" | "dovi" | "dv" | "杜比视界" | "杜比视频" => {
            TagRule::Auto(TagKey::DolbyVision)
        }
        "hlg" => TagRule::Auto(TagKey::Hlg),
        "菁彩hdr" | "hdrvivid" => TagRule::Auto(TagKey::HdrVivid),
        "sdr" => TagRule::Auto(TagKey::Sdr),
        "10bit" => TagRule::Auto(TagKey::TenBit),
        "60fps" => TagRule::Auto(TagKey::SixtyFps),
        "高帧" | "高帧率" => TagRule::Auto(TagKey::HighFrame),
        "高码" | "高码率" => TagRule::Auto(TagKey::HighBitrate),
        "高码高帧" => TagRule::Auto(TagKey::HighBitrateAndFrame),
        "高分" => TagRule::Auto(TagKey::HighScore),

        // 字幕/音轨的细分标签
        "特效" => TagRule::Auto(TagKey::SpecialEffects),
        "特效字幕" | "特效字慕" => TagRule::Auto(TagKey::SpecialEffectsSubs),
        "atmos" | "dolbyatmos" | "杜比全景声" => TagRule::Auto(TagKey::Atmos),
        "杜比" => TagRule::Auto(TagKey::DolbyAudio),

        // 声明类：不是种子内容属性，无法从元数据核实，默认不勾
        "禁转" | "限转" => TagRule::Never("转载权限声明，无法从种子元数据核实，默认不勾"),
        "首发" | "原创" | "自购" | "应求" | "独家" => {
            TagRule::Never("发布者声明，无法从种子元数据核实，默认不勾")
        }
        "驻站" | "官方" | "官种" | "官字组" | "甄选" => {
            TagRule::Never("站点身份/组别声明，自动转种不冒充，默认不勾")
        }
        "保种" | "刮削" | "金种" | "源码" | "源站转发" | "红叶转载" | "备胎" | "月月" => {
            TagRule::Never("站点运营/来源声明，无法从种子元数据判定，默认不勾")
        }
        "临时链接" | "ed2k" => TagRule::Never("链接形态说明，不是内容标签，默认不勾"),
        "纯净版" | "去广告纯享版" | "去头尾广告纯净版" | "纯享" => {
            TagRule::Never("是否去广告/纯净无法从标题和 MediaInfo 核实，默认不勾")
        }
        "菜单修改" | "补帧" | "超分" | "ai修复" | "压制" | "自制" => {
            TagRule::Never("制作工艺声明，无法从种子元数据核实，默认不勾")
        }
        "官方中字" => TagRule::Never("官方字幕是来源声明，无法从种子元数据核实，默认不勾"),
        "原声" | "多语" => TagRule::Never("音轨形态需要逐条核对，标题不足以判定，默认不勾"),
        "合集" | "系列合集" | "大包" | "合集大包" => {
            TagRule::Never("合集/大包是发布形态声明，单集和多季包无法只靠标题可靠区分，默认不勾")
        }
        "生肉" | "无对白" => {
            TagRule::Never("是否有对白/字幕需要逐条核对，标题和简介不足以证明，默认不勾")
        }
        "单集" => TagRule::Never("单集/合集属于发布形态，标题不足以稳定区分，默认不勾"),
        "合并" => TagRule::Never("站点「合并」指多季或多集合并发布，无法只靠标题确认，默认不勾"),
        "cc" | "cc收藏" => {
            TagRule::Never("CC 收藏版是发行版本声明，无法只靠标题和 MediaInfo 判定，默认不勾")
        }
        "⛵方舟" | "方舟" => TagRule::Never(
            "方舟计划入选条件未公开，不能给所有种子自动勾；站点明确要求时再用必勾配置，默认不勾",
        ),
        "三级" => TagRule::Never("三级是内容分级，自动转种不按标题猜，默认不勾"),
        "完结国漫" | "完结日漫" => {
            TagRule::Never("按国漫/日漫区分完结状态属于分类判断，标题不足以稳定判定，默认不勾")
        }
        "已刮削" => {
            TagRule::Never("是否已刮削属于发布者处理状态，无法从种子元数据核实，默认不勾")
        }
        "濒危" => TagRule::Never("濒危是站点保种/救援状态，无法从种子元数据判定，默认不勾"),
        "简英双语字幕" => {
            TagRule::Never("简繁中文无法从 MediaInfo 区分，不能确认是「简英」，默认不勾")
        }
        "臻彩max" => {
            TagRule::Never("臻彩 MAX 是站点画质增强声明，标题和 MediaInfo 不足以判定，默认不勾")
        }
        "零魔" => TagRule::Never("站点自定义标签，含义无法从种子元数据核实，默认不勾"),
        "最佳影片" | "高分国剧" => {
            TagRule::Never("奖项/口碑/地区综合标签，没有稳定可核实口径，默认不勾")
        }
        "微光星辰" | "vcb-studio" | "loli" | "agsv" | "audiences" | "novahd" | "珍宝楼"
        | "乐府" | "autodesk" | "windows" | "mac" | "linux" | "其他" => {
            TagRule::Never("制作组/平台/分类占位标签，自动转种不冒充，默认不勾")
        }
        "h.264" | "h.265" | "avc" | "hevc" => {
            TagRule::Never("编码已在编码下拉里选择，标签不重复勾")
        }

        // 题材/分类：不靠标题猜，统一不勾
        "剧情" | "喜剧" | "动作" | "爱情" | "科幻" | "悬疑" | "惊悚" | "恐怖" | "犯罪" | "战争"
        | "历史" | "奇幻" | "冒险" | "灾难" | "武侠" | "纪录片" | "动画" | "动漫" | "伦理"
        | "古装" | "儿童片" | "lgbtq+" | "情色" | "成人" | "r18" | "nsfw" | "asmr" | "写真"
        | "cosplay" | "秀人网" | "玄学" | "娱乐" | "短剧" | "微短剧" | "漫剧" | "ai仿真"
        | "番组" | "美剧" | "韩剧" | "国风音乐" | "音乐" | "音乐专辑" | "mv" | "musicvideo"
        | "live现场" | "现场live" | "演唱会" | "卡拉ok" | "书籍" | "有声图书" | "漫画"
        | "网络小说" | "条漫" | "电子版" | "画集" | "galgame" | "相声评书" | "文学出版"
        | "外语有声" | "言情小说" | "历史军事" | "历史架空" | "军事" | "财经" | "网文"
        | "轻小说" | "知识普及" | "电台节目" | "传统戏曲" | "武侠仙侠" | "都市异能"
        | "科幻末日" | "游戏竞技" | "无限流" | "穿越重生" | "传记名著" | "灵异悬疑"
        | "奇幻玄幻" | "游戏" | "软件" | "短视频" | "讲座" => {
            TagRule::Never("题材/分类标签，自动发种不靠标题猜，默认不勾")
        }
        _ => return None,
    };
    Some(rule)
}

fn title_hay(info: &ReleaseInfo) -> String {
    format!("{} {}", info.name, info.subtitle).to_ascii_lowercase()
}

/// 去掉 x265 编码设置里的 `no-hdr` / `no-hdr-opt` / `no-dhdr10-opt` 再找 HDR。
/// 这些是“没有 HDR”的否定声明，不能把 1080p SDR 的 x265 片误勾成 HDR。
fn hdr_hay(info: &ReleaseInfo) -> String {
    let mut h = format!(
        "{} {}",
        title_hay(info),
        info.mediainfo.to_ascii_lowercase()
    );
    for pat in [
        "no-dhdr10",
        "no-hdr10+",
        "no-hdr10",
        "no-hdr-opt",
        "no-hdr",
        "no hdr10",
        "no hdr",
    ] {
        h = h.replace(pat, "");
    }
    h
}

fn has_hdr10_plus(info: &ReleaseInfo) -> bool {
    let h = hdr_hay(info);
    h.contains("hdr10+") || h.contains("hdr10plus") || h.contains("hdr10 plus")
}

fn has_hdr10(info: &ReleaseInfo) -> bool {
    let h = hdr_hay(info);
    h.contains("hdr10") && !has_hdr10_plus(info)
}

fn has_dolby_vision(info: &ReleaseInfo) -> bool {
    let h = format!(
        "{} {}",
        title_hay(info),
        info.mediainfo.to_ascii_lowercase()
    );
    if h.contains("dolby vision")
        || h.contains("dolbyvision")
        || h.contains("dovi")
        || h.contains("杜比视界")
    {
        return true;
    }
    // MediaInfo 的 HDR format 常写 dvhe.05.06 / dvh1.08.06，不一定出现 Dolby Vision 字样。
    if ["dvhe.", "dvh1.", "dvav.", "dva1."]
        .iter()
        .any(|prefix| h.contains(prefix))
    {
        return true;
    }
    // 标题里的独立 DV 也是 Dolby Vision；按词元判断，避免把 DVD/DVDRip 当成 DV。
    h.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|token| token.eq_ignore_ascii_case("dv"))
}

fn has_hlg(info: &ReleaseInfo) -> bool {
    let h = format!(
        "{} {}",
        title_hay(info),
        info.mediainfo.to_ascii_lowercase()
    );
    h.contains("hlg")
}

fn has_hdr_vivid(info: &ReleaseInfo) -> bool {
    let h = format!(
        "{} {}",
        title_hay(info),
        info.mediainfo.to_ascii_lowercase()
    );
    h.contains("hdr vivid") || h.contains("hdrvivid") || h.contains("菁彩")
}

fn has_hdr_any(info: &ReleaseInfo) -> bool {
    if has_hdr10_plus(info) || has_hdr10(info) || has_dolby_vision(info) || has_hlg(info) {
        return true;
    }
    let h = hdr_hay(info);
    h.contains("hdr") && !h.contains("hdrip")
}

fn audio_section_has(info: &ReleaseInfo, needles: &[&str]) -> bool {
    let mut in_audio = false;
    for line in info.mediainfo.lines() {
        let l = line.trim();
        if let Some(header) = mediainfo_section_header(l) {
            in_audio = header == "audio";
        }
        if in_audio {
            let low = l.to_ascii_lowercase();
            if needles.iter().any(|n| low.contains(n)) {
                return true;
            }
        }
    }
    false
}

fn audio_track_count(info: &ReleaseInfo) -> usize {
    info.mediainfo
        .lines()
        .filter(|line| {
            let low = line.trim().to_ascii_lowercase();
            low == "audio" || (low.starts_with("audio") && low.contains('#'))
        })
        .count()
}

fn is_hi_res_audio(info: &ReleaseInfo) -> bool {
    let hay = format!("{} {}", info.name, info.subtitle).to_ascii_lowercase();
    if hay.contains("hi-res") || hay.contains("hires") {
        return true;
    }
    let mut in_audio = false;
    for line in info.mediainfo.lines() {
        let l = line.trim();
        let low = l.to_ascii_lowercase();
        if let Some(header) = mediainfo_section_header(l) {
            in_audio = header == "audio";
        }
        if !in_audio {
            continue;
        }
        if low.contains("bit depth") && (low.contains("24") || low.contains("32")) {
            return true;
        }
        if low.contains("sampling rate")
            && (low.contains("96")
                || low.contains("192")
                || low.contains("384")
                || low.contains("dsd"))
        {
            return true;
        }
        if low.contains("dsd") {
            return true;
        }
    }
    false
}

fn looks_like_series(info: &ReleaseInfo) -> bool {
    let h = title_hay(info);
    if h.contains("s0")
        || h.contains("s1")
        || h.contains("season")
        || h.contains("episode")
        || h.contains("tv series")
        || h.contains("剧集")
        || h.contains("连续剧")
        || h.contains("番剧")
    {
        return true;
    }
    // 第 1 集 / 第01集 / 全 12 集
    let chars: Vec<char> = h.chars().collect();
    for i in 0..chars.len() {
        if chars[i] == '第' || chars[i] == '全' {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            if j > i + 1 && j < chars.len() && chars[j] == '集' {
                return true;
            }
        }
    }
    false
}

fn is_high_frame(info: &ReleaseInfo) -> bool {
    let h = format!("{} {} {}", info.name, info.subtitle, info.mediainfo).to_lowercase();
    h.contains("60fps")
        || h.contains("59.94")
        || h.contains("frame rate : 60")
        || h.contains("帧率 : 60")
}

fn is_ten_bit(info: &ReleaseInfo) -> bool {
    let h = format!("{} {} {}", info.name, info.subtitle, info.mediainfo).to_lowercase();
    h.contains("10bit")
        || h.contains("10-bit")
        || h.contains("bit depth : 10")
        || h.contains("bit depth: 10")
}

fn is_uhd(info: &ReleaseInfo) -> bool {
    let h = title_hay(info);
    h.contains("2160p") || h.contains("4k") || h.contains("uhd")
}

fn is_1080p(info: &ReleaseInfo) -> bool {
    let h = title_hay(info);
    h.contains("1080p") || h.contains("1080i")
}

fn is_8k(info: &ReleaseInfo) -> bool {
    title_hay(info).contains("8k")
}

fn title_mentions(info: &ReleaseInfo, words: &[&str]) -> bool {
    let h = title_hay(info);
    words.iter().any(|word| h.contains(word))
}

fn is_3d(info: &ReleaseInfo) -> bool {
    title_hay(info).contains("3d")
}

fn first_number(s: &str) -> Option<u32> {
    let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

/// 从 MediaInfo 的 Width/Height 判横竖屏；没有尺寸时退回标题里的「横屏/竖屏」。
fn orientation(info: &ReleaseInfo) -> Option<bool> {
    let mut width = None;
    let mut height = None;
    for line in info.mediainfo.lines() {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        match k.trim().to_ascii_lowercase().as_str() {
            "width" => width = first_number(v),
            "height" => height = first_number(v),
            _ => {}
        }
    }
    match (width, height) {
        (Some(w), Some(h)) if w != h => Some(w > h),
        _ => {
            let h = title_hay(info);
            if h.contains("竖屏") || h.contains("竖版") {
                Some(false)
            } else if h.contains("横屏") || h.contains("横版") {
                Some(true)
            } else {
                None
            }
        }
    }
}

fn is_landscape(info: &ReleaseInfo) -> bool {
    orientation(info) == Some(true)
}

fn is_portrait(info: &ReleaseInfo) -> bool {
    orientation(info) == Some(false)
}

fn is_webdl(info: &ReleaseInfo) -> bool {
    let h = title_hay(info);
    h.contains("web-dl") || h.contains("webdl")
}

fn is_muhd(info: &ReleaseInfo) -> bool {
    title_hay(info).contains("muhd")
}

fn is_bluray_source(info: &ReleaseInfo) -> bool {
    let h = title_hay(info);
    is_bluray_release(&h) || h.contains("bluray") || h.contains("blu-ray")
}

/// 真蓝光原盘：标题/内容名要有 BD25/BD50/BDMV/ISO/原盘这类结构标记。
/// 不能只看 `Bluray`：`Bluray x265` 是重编码，`Bluray` 只说明片源。
fn is_bluray_disk(info: &ReleaseInfo) -> bool {
    is_bluray_structure(info) && !title_hay(info).contains("diy")
}

/// 原盘 DIY：结构上仍是完整蓝光目录，但标题/副标题明确写了 DIY。
fn is_bluray_diy(info: &ReleaseInfo) -> bool {
    is_bluray_structure(info) && title_hay(info).contains("diy")
}

fn is_bluray_structure(info: &ReleaseInfo) -> bool {
    let h = title_hay(info);
    if [
        "remux", "bdrip", "brrip", "web-dl", "webrip", "x264", "x265", "h264", "h265", "hevc",
    ]
    .iter()
    .any(|marker| h.contains(marker))
    {
        return false;
    }
    // AVC 是蓝光原盘常见的视频编码写法，不能像 x264/x265 那样当成“重编码”
    // 排除；否则 `... Blu-ray AVC DTS-HD MA` 的完整原盘会漏勾「原生原盘」。
    // 真正区分原盘/重编码交给下面的 BDInfo 和结构标记。
    let mi = info.mediainfo.to_ascii_lowercase();
    if is_bdinfo_block(&info.mediainfo) {
        return true;
    }
    if ["bdmv", "blu-ray video", "bd-j"]
        .iter()
        .any(|marker| mi.contains(marker))
    {
        return true;
    }
    ["bd25", "bd50", "bd66", "bd100", "bdmv", "iso", "原盘"]
        .iter()
        .any(|marker| h.contains(marker))
}

/// 判据是否命中。`labels` 是当前标签组里的全部归一化文案，用于避免
/// 「HDR」和「HDR10」这类同义/上下位标签重复勾选。
fn should_check(key: TagKey, info: &ReleaseInfo, labels: &BTreeSet<String>, site_id: &str) -> bool {
    match key {
        TagKey::ChineseSubs => info.has_chinese_subs(),
        TagKey::ChineseEnglishSubs => info.has_chinese_subs() && info.has_english_subs(),
        TagKey::EnglishSubs => info.has_english_subs(),
        TagKey::ChineseAudio => info.has_chinese_audio(),
        TagKey::CantoneseAudio => info.has_cantonese_audio(),
        TagKey::ChineseEnglishAudio => info.has_chinese_audio() && info.has_english_audio(),
        TagKey::MultiAudio => audio_track_count(info) >= 2,
        TagKey::HiResAudio => is_hi_res_audio(info),
        TagKey::EnglishAudio => {
            info.has_english_audio()
                && !info.has_chinese_audio()
                && !info.has_cantonese_audio()
                && !info.has_chinese_subs()
        }
        TagKey::Completed => info.is_completed_series(),
        // AGSVPT 的「分集」是剧集形态标签，完结整包也要勾；2026-12-12《伪装者》
        // 全 41 集只勾了「完结」被审核退回“未选择分集标签”。其他站仍按
        // “完结整包不勾分集”处理，避免把单季合集误标成连载。
        TagKey::Episodes => {
            looks_like_series(info) && (site_id == "agsvpt" || !info.is_completed_series())
        }
        TagKey::Ongoing => looks_like_series(info) && !info.is_completed_series(),
        TagKey::Remux => title_hay(info).contains("remux"),
        TagKey::Diy => title_hay(info).contains("diy"),
        TagKey::BluRay => is_bluray_source(info),
        TagKey::BluRayDisk => is_bluray_disk(info),
        TagKey::BluRayDiy => is_bluray_diy(info),
        TagKey::UhdBluRay => is_uhd(info) && is_bluray_source(info),
        TagKey::WebDl => is_webdl(info),
        TagKey::MUhd => is_muhd(info),
        TagKey::ThreeD => is_3d(info),
        TagKey::Uhd4k => is_uhd(info),
        TagKey::FullHd1080p => is_1080p(info),
        TagKey::Uhd8k => is_8k(info),
        TagKey::Landscape => {
            is_landscape(info) && (site_id != "panda" || title_mentions(info, &["横屏", "横版"]))
        }
        TagKey::Portrait => {
            is_portrait(info) && (site_id != "panda" || title_mentions(info, &["竖屏", "竖版"]))
        }
        TagKey::HdrGeneric => {
            has_hdr_any(info)
                && !(has_hdr10_plus(info) && labels.contains("hdr10+"))
                && !(has_hdr10(info) && labels.contains("hdr10"))
        }
        TagKey::Hdr10 => has_hdr10(info),
        TagKey::Hdr10Plus => has_hdr10_plus(info),
        TagKey::DolbyVision => has_dolby_vision(info),
        TagKey::Hlg => has_hlg(info),
        TagKey::HdrVivid => has_hdr_vivid(info),
        TagKey::Sdr => !has_hdr_any(info),
        TagKey::TenBit => is_ten_bit(info),
        TagKey::SixtyFps | TagKey::HighFrame => is_high_frame(info),
        TagKey::HighBitrate => {
            longpt_high_bitrate(&format!("{} {}", info.name, info.subtitle), &info.mediainfo)
        }
        TagKey::HighBitrateAndFrame => {
            is_high_frame(info)
                && longpt_high_bitrate(&format!("{} {}", info.name, info.subtitle), &info.mediainfo)
        }
        TagKey::HighScore => longpt_douban_score(&info.descr).is_some_and(|score| score >= 8.0),
        TagKey::SpecialEffects => {
            let h = title_hay(info);
            h.contains("特效") && !h.contains("特效字幕")
        }
        TagKey::SpecialEffectsSubs => title_hay(info).contains("特效字幕"),
        TagKey::Atmos => audio_section_has(info, &["atmos"]),
        TagKey::DolbyAudio => audio_section_has(info, &["dolby", "ddp", "truehd", "atmos"]),
    }
}

fn auto_reason(key: TagKey) -> &'static str {
    match key {
        TagKey::ChineseSubs => "标题/副标题/简介/MediaInfo 命中中文字幕",
        TagKey::ChineseEnglishSubs => "同时命中中文字幕和英文字幕",
        TagKey::EnglishSubs => "命中英文字幕",
        TagKey::ChineseAudio => "MediaInfo 音轨命中中文/国语/国配",
        TagKey::CantoneseAudio => "命中粤语音轨",
        TagKey::ChineseEnglishAudio => "同时命中中文音轨和英语音轨",
        TagKey::MultiAudio => "MediaInfo 音轨数量 ≥ 2",
        TagKey::HiResAudio => "Audio 段命中 24bit 或 ≥96kHz，或标题写 Hi-Res",
        TagKey::EnglishAudio => "命中英语音轨，且没有中文音轨/中字",
        TagKey::Completed => "标题/副标题命中完结/全集/Complete",
        TagKey::Ongoing => "剧集且标题未显示完结",
        TagKey::Episodes => "剧集且不是完结整包",
        TagKey::Remux => "标题含 Remux",
        TagKey::Diy => "标题/副标题含 DIY",
        TagKey::BluRay => "标题命中 Blu-ray/BluRay 片源",
        TagKey::BluRayDisk => {
            "标题/内容名有 BD25/BD50/BDMV/ISO/原盘等原盘标记，且不是 Remux/重编码"
        }
        TagKey::BluRayDiy => "原盘标记且标题含 DIY",
        TagKey::UhdBluRay => "4K/UHD 且是蓝光片源",
        TagKey::WebDl => "标题含 WEB-DL",
        TagKey::MUhd => "标题含 mUHD",
        TagKey::ThreeD => "标题含 3D",
        TagKey::Uhd4k => "标题命中 2160p/4K/UHD",
        TagKey::FullHd1080p => "标题命中 1080p/1080i",
        TagKey::Uhd8k => "标题命中 8K",
        TagKey::Landscape => "MediaInfo 宽大于高，或标题写横屏",
        TagKey::Portrait => "MediaInfo 高大于宽，或标题写竖屏",
        TagKey::HdrGeneric => "命中 HDR 画质，且页面没有更具体的同档标签",
        TagKey::Hdr10 => "标题/MediaInfo 命中 HDR10（不含 HDR10+）",
        TagKey::Hdr10Plus => "标题/MediaInfo 命中 HDR10+",
        TagKey::DolbyVision => "标题/MediaInfo 命中 Dolby Vision",
        TagKey::Hlg => "标题/MediaInfo 命中 HLG",
        TagKey::HdrVivid => "标题/MediaInfo 命中菁彩 HDR/HDR Vivid",
        TagKey::Sdr => "没有命中任何 HDR/DV/HLG",
        TagKey::TenBit => "标题/MediaInfo 命中 10bit",
        TagKey::SixtyFps | TagKey::HighFrame => "标题/MediaInfo 命中 60fps/59.94/帧率 60",
        TagKey::HighBitrate => "总码率或视频码率达到分辨率门槛",
        TagKey::HighBitrateAndFrame => "同时达到高码率和高帧率门槛",
        TagKey::HighScore => "豆瓣评分 ≥ 8.0",
        TagKey::SpecialEffects => "标题含「特效」，且不是「特效字幕」",
        TagKey::SpecialEffectsSubs => "标题/副标题含「特效字幕」",
        TagKey::Atmos => "MediaInfo 音轨命中 Atmos",
        TagKey::DolbyAudio => "MediaInfo 音轨命中 Dolby/DD+/TrueHD/Atmos",
    }
}

/// 生成逐项标签计划；不修改字段。
pub(super) fn plan_tags(page: &str, site_id: &str, info: &ReleaseInfo) -> TagPlan {
    let mut opts = tag_checkbox_options(page);
    // 同一字段/值/文案在页面重复出现（pthome 音乐标签）时只保留一条。
    let mut seen = BTreeSet::new();
    opts.retain(|(f, v, l)| seen.insert((f.clone(), v.clone(), l.clone())));

    let mut fields: Vec<&str> = Vec::new();
    for (field, _, _) in &opts {
        if !fields.contains(&field.as_str()) {
            fields.push(field);
        }
    }
    let active = preferred_tag_field(site_id)
        .filter(|want| fields.iter().any(|f| f == want))
        .map(str::to_string)
        .or_else(|| (fields.len() == 1).then(|| fields[0].to_string()));

    let labels: BTreeSet<String> = opts.iter().map(|(_, _, l)| normalize_label(l)).collect();
    let mut plan = TagPlan::default();
    for (field, value, raw_label) in opts {
        let label = raw_label.trim().lines().next().unwrap_or("").to_string();
        let is_active = active.as_deref().is_some_and(|a| a == field);
        let Some(rule) = rule_for(&label) else {
            plan.unknown.push(format!("{field}={value}「{label}」"));
            plan.decisions.push(TagDecision {
                field,
                value,
                label,
                check: false,
                reason: "未配置判据：补 tags.rs 映射后才能发布".into(),
            });
            continue;
        };
        let (check, reason) = match rule {
            TagRule::Auto(key) => {
                let hit = should_check(key, info, &labels, site_id);
                (
                    is_active && hit,
                    if !is_active {
                        format!(
                            "非当前分类标签组（{}），不勾",
                            active.as_deref().unwrap_or("未定")
                        )
                    } else if hit {
                        if site_id == "agsvpt" && key == TagKey::Episodes {
                            "AGSVPT 剧集必须勾分集，完结整包也要勾".to_string()
                        } else {
                            auto_reason(key).to_string()
                        }
                    } else {
                        format!("条件未命中：{}", auto_reason(key))
                    },
                )
            }
            TagRule::Never(why) => (
                false,
                if is_active {
                    why.to_string()
                } else {
                    format!(
                        "非当前分类标签组（{}），不勾",
                        active.as_deref().unwrap_or("未定")
                    )
                },
            ),
        };
        if check && !plan.picked.iter().any(|p| p == &label) {
            plan.picked.push(label.clone());
        }
        plan.decisions.push(TagDecision {
            field,
            value,
            label,
            check,
            reason,
        });
    }
    if active.is_none() && !plan.decisions.is_empty() {
        // 多组标签但没有站点字段映射：所有项都不能猜，直接落未知。
        for d in &mut plan.decisions {
            d.check = false;
            d.reason = "未配置判据：页面有多个标签组，未配置当前分类使用哪组".into();
        }
        plan.unknown
            .push("页面有多个标签组，未配置当前分类使用哪组".into());
    }
    plan
}

/// 按计划把要勾的标签写进提交字段。
///
/// 标签字段以 `plan_tags` 为唯一来源：先清掉页面标签组里已有的旧值
/// （例如旧的 `multiPicks.tags` 或上一次补图重建留下的字段），再写本次
/// 判定为 `check` 的项，避免“旧配置强制勾、判据说不勾”同时存在。
pub(super) fn apply_tag_plan(
    fields: &mut Vec<Field>,
    page: &str,
    site_id: &str,
    info: &ReleaseInfo,
) -> TagPlan {
    let plan = plan_tags(page, site_id, info);
    let managed: BTreeSet<&str> = plan.decisions.iter().map(|d| d.field.as_str()).collect();
    if !managed.is_empty() {
        fields.retain(|(name, _)| !managed.contains(name.as_str()));
    }
    for d in &plan.decisions {
        if d.check && !fields.iter().any(|(n, v)| n == &d.field && v == &d.value) {
            fields.push((d.field.clone(), d.value.clone()));
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_labels_map_to_every_tag_key_with_reason() {
        let cases = [
            ("中字", TagKey::ChineseSubs),
            ("中英双字", TagKey::ChineseEnglishSubs),
            ("英字", TagKey::EnglishSubs),
            ("国语", TagKey::ChineseAudio),
            ("粤语", TagKey::CantoneseAudio),
            ("英语", TagKey::EnglishAudio),
            ("国英双语", TagKey::ChineseEnglishAudio),
            ("多音轨", TagKey::MultiAudio),
            ("hi-res", TagKey::HiResAudio),
            ("完结", TagKey::Completed),
            ("连载", TagKey::Ongoing),
            ("分集", TagKey::Episodes),
            ("remux", TagKey::Remux),
            ("diy", TagKey::Diy),
            ("blu-ray", TagKey::BluRay),
            ("原盘", TagKey::BluRayDisk),
            ("原盘diy", TagKey::BluRayDiy),
            ("uhdblu-ray", TagKey::UhdBluRay),
            ("web-dl", TagKey::WebDl),
            ("muhd", TagKey::MUhd),
            ("3d", TagKey::ThreeD),
            ("4k", TagKey::Uhd4k),
            ("1080p", TagKey::FullHd1080p),
            ("8k", TagKey::Uhd8k),
            ("横屏hor", TagKey::Landscape),
            ("竖屏ver", TagKey::Portrait),
            ("hdr", TagKey::HdrGeneric),
            ("hdr10", TagKey::Hdr10),
            ("hdr10+", TagKey::Hdr10Plus),
            ("dolbyvision", TagKey::DolbyVision),
            ("hlg", TagKey::Hlg),
            ("hdrvivid", TagKey::HdrVivid),
            ("sdr", TagKey::Sdr),
            ("10bit", TagKey::TenBit),
            ("60fps", TagKey::SixtyFps),
            ("高帧", TagKey::HighFrame),
            ("高码", TagKey::HighBitrate),
            ("高码高帧", TagKey::HighBitrateAndFrame),
            ("高分", TagKey::HighScore),
            ("特效", TagKey::SpecialEffects),
            ("特效字幕", TagKey::SpecialEffectsSubs),
            ("atmos", TagKey::Atmos),
            ("杜比", TagKey::DolbyAudio),
        ];
        for (label, expected) in cases {
            match rule_for(label) {
                Some(TagRule::Auto(actual)) => assert_eq!(actual, expected, "{label}"),
                other => panic!("{label} 应自动判定，实际 {other:?}"),
            }
            assert!(!auto_reason(expected).is_empty(), "{label} 缺自动判定理由");
        }
        assert_eq!(
            rule_for("中文字幕（可选）"),
            Some(TagRule::Auto(TagKey::ChineseSubs)),
            "站点附注和全角括号不能影响判据"
        );
    }

    #[test]
    fn dolby_vision_recognizes_dv_token_and_profile() {
        let with_title = ReleaseInfo {
            name: "Dune.2021.2160p.UHD.BluRay.DV.HDR10.x265-GRP".into(),
            ..Default::default()
        };
        assert!(has_dolby_vision(&with_title));

        let with_profile = ReleaseInfo {
            mediainfo: "Video\nHDR format : Dolby Vision, Version 1.0, dvhe.05.06, BL+RPU".into(),
            ..Default::default()
        };
        assert!(has_dolby_vision(&with_profile));

        let dvd_only = ReleaseInfo {
            name: "Movie.2001.DVDRip.x264-GRP".into(),
            ..Default::default()
        };
        assert!(!has_dolby_vision(&dvd_only), "DVD 不能被当成 DV");
    }

    #[test]
    fn bluray_disk_keeps_avc_title_with_bdinfo() {
        let bdinfo = "Disc Label: Bitter Moon 1992 1080p ESP Blu-ray AVC DTS-HD MA 2.0\n\
Disc Size: 40,338,327,962 bytes\n\
Playlist: 00001.MPLS\n\
Video: MPEG-4 AVC Video / 33841 kbps / 1080p / 23.976 fps\n\
Audio: English / DTS-HD Master Audio / 2.0 / 48 kHz / 24-bit";
        let info = ReleaseInfo {
            name: "Bitter Moon 1992 1080p Blu-ray AVC DTS-HD MA 2.0".into(),
            mediainfo: bdinfo.into(),
            ..Default::default()
        };
        assert!(is_bluray_disk(&info), "完整原盘标题带 AVC 不能漏勾原生原盘");

        let encode = ReleaseInfo {
            name: "Bitter Moon 1992 1080p Blu-ray AVC DTS-HD MA 2.0".into(),
            mediainfo: "General\nVideo\nCodec ID: AVC".into(),
            ..Default::default()
        };
        assert!(!is_bluray_disk(&encode), "没有 BDInfo/结构标记不能猜原盘");

        let remux = ReleaseInfo {
            name: "Bitter Moon 1992 1080p Blu-ray REMUX AVC DTS-HD MA 2.0".into(),
            mediainfo: bdinfo.into(),
            ..Default::default()
        };
        assert!(!is_bluray_disk(&remux), "Remux 不是原生原盘");

        let diy = ReleaseInfo {
            name: "Bitter Moon 1992 1080p Blu-ray AVC DTS-HD MA 2.0-DIY".into(),
            subtitle: "[原盘DIY]".into(),
            mediainfo: bdinfo.into(),
            ..Default::default()
        };
        assert!(
            !is_bluray_disk(&diy),
            "DIY 不是原生原盘，不能拿原生原盘促销"
        );
        assert!(is_bluray_diy(&diy), "完整目录 + DIY 应勾原盘 DIY");
    }

    #[test]
    fn never_labels_are_explicit_and_explained() {
        for label in [
            "原盘bdmv",
            "禁转",
            "首发",
            "驻站",
            "保种",
            "临时链接",
            "纯净版",
            "菜单修改",
            "官方中字",
            "原声",
            "合集",
            "生肉",
            "单集",
            "合并",
            "cc",
            "方舟",
            "三级",
            "完结国漫",
            "已刮削",
            "濒危",
            "简英双语字幕",
            "臻彩max",
            "零魔",
            "最佳影片",
            "微光星辰",
            "h.264",
            "剧情",
        ] {
            match rule_for(label) {
                Some(TagRule::Never(reason)) => assert!(!reason.is_empty(), "{label} 缺不勾理由"),
                other => panic!("{label} 应明确不勾，实际 {other:?}"),
            }
        }
    }

    #[test]
    fn agsvpt_completed_series_checks_episodes_tag() {
        let page = r#"<form action="takeupload.php">
<label><input type="checkbox" name="tags[4][]" value="6" />中字</label>
<label><input type="checkbox" name="tags[4][]" value="48" />分集</label>
<label><input type="checkbox" name="tags[4][]" value="19" />完结</label>
</form>"#;
        let info = ReleaseInfo {
            name: "The Disguiser 2015 S01E01-E41 1080p HDTV x264 AAC-JING".into(),
            subtitle: "全41集".into(),
            ..Default::default()
        };
        let plan = plan_tags(page, "agsvpt", &info);
        assert!(plan.picked.iter().any(|p| p == "分集"), "{:?}", plan.picked);
        assert!(plan.picked.iter().any(|p| p == "完结"), "{:?}", plan.picked);

        // 其他站仍按“完结整包不勾分集”处理，不能把站点特例扩散成全局规则。
        let other = plan_tags(page, "panda", &info);
        assert!(
            !other.picked.iter().any(|p| p == "分集"),
            "{:?}",
            other.picked
        );
        assert!(
            other.picked.iter().any(|p| p == "完结"),
            "{:?}",
            other.picked
        );
    }

    #[test]
    fn normalize_label_strips_notes_spaces_and_zero_width() {
        assert_eq!(normalize_label("\u{200b}中 字（可选）\n第二行"), "中字");
        assert_eq!(normalize_label("HDR＋"), "hdr+");
        assert_eq!(normalize_label("特效字幕【说明】"), "特效字幕");
        assert_eq!(normalize_label("Atmos (Dolby)"), "atmos");
        assert_eq!(normalize_label(""), "");
    }

    #[test]
    fn tag_field_and_preferred_group_are_stable() {
        for name in ["tags", "tags[]", "tags[4][]", "tags_audio"] {
            assert!(is_tag_field(name), "{name} 应归标签策略管");
        }
        for name in ["tag", "tagsx", "multiPicks.tags", ""] {
            assert!(!is_tag_field(name), "{name} 不应归标签策略管");
        }
        for site in ["crabpt", "panda", "ptba", "iloli", "ptfans"] {
            assert_eq!(preferred_tag_field(site), Some("tags[4][]"), "{site}");
        }
        assert_eq!(preferred_tag_field("ptsbao"), Some("tags[1][]"));
        assert_eq!(preferred_tag_field("other"), None);
    }
}
