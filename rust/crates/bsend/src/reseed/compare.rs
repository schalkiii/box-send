//! 发种前判重的严格比对：制作组、分辨率、片源、视频/音频编码、声道。
//!
//! 译名命中只能说明“可能是同一部片”，不能直接当重复。这里只从标题和
//! MediaInfo 里取能稳定解析的字段：两边都已知且不一致就判“不同版本”；
//! 制作组或视频/音频有一边缺失就判“信息不足”，交给人工，不阻断提交。

use super::ReleaseInfo;

/// 一条发布的可比对特征。字段为 None 表示标题/MediaInfo 里没解析出来。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReleaseTraits {
    /// 制作组：标题最后一个 `-GROUP`；`Blu-ray`、`DTS-HD` 这类连接符不算。
    pub group: Option<String>,
    /// `2160p` / `1080p` / `720p`
    pub resolution: Option<String>,
    /// `bluray` / `remux` / `webdl` / `webrip` / `hdtv` / `dvd` / `encode`
    pub source: Option<String>,
    /// `h264` / `h265` / `vc1` / `mpeg2` / `av1`
    pub video: Option<String>,
    /// `dts-hd ma` / `dts:x` / `truehd` / `eac3` / `ac3` / `flac` / `aac` / `pcm`
    pub audio: Option<String>,
    /// `7.1` / `5.1` / `2.0` / `1.0`
    pub channels: Option<String>,
    /// 字幕语言：`zh` / `en` / `fr` 等；只从标题的“中字/简繁/英字”和
    /// MediaInfo 的 Text Language 取，取不到就是 None。
    pub subs: Option<String>,
}

/// 判重结论。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SameRelease {
    /// 制作组、视频、音频都一致，且调用方已确认大小在 0.01 GB 内。
    Same,
    /// 两边都已知且不一致：是另一个版本。
    Different(String),
    /// 关键字段缺失，不能凭现有信息判重复。
    Unknown(String),
}

impl ReleaseTraits {
    /// 从源页发布要素取特征：标题优先，MediaInfo 补视频/音频/分辨率。
    pub fn from_release(info: &ReleaseInfo) -> Self {
        let mut out = Self::from_title(&info.name);
        let mi = Self::from_mediainfo(&info.mediainfo);
        if out.resolution.is_none() {
            out.resolution = mi.resolution;
        }
        if out.video.is_none() {
            out.video = mi.video;
        }
        if out.audio.is_none() {
            out.audio = mi.audio;
        }
        if out.channels.is_none() {
            out.channels = mi.channels;
        }
        if out.subs.is_none() {
            out.subs = mi.subs;
        }
        out
    }

    /// 只从标题取特征；站内搜索结果只有标题，够用来分制作组和编码。
    pub fn from_title(title: &str) -> Self {
        let lower = title.to_ascii_lowercase();
        let compact: String = lower
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        Self {
            group: title_group(title),
            resolution: title_resolution(&compact),
            source: title_source(&compact),
            video: title_video(&compact),
            audio: title_audio(&lower, &compact),
            channels: title_channels(&lower),
            subs: title_subs(&lower, &compact),
        }
    }

    /// 从 MediaInfo/BDInfo 取视频、音频、声道和字幕语言。
    pub fn from_mediainfo(mediainfo: &str) -> Self {
        let video = section_lines(mediainfo, "video");
        let audio = section_lines(mediainfo, "audio");
        let text = section_lines(mediainfo, "text");
        Self {
            resolution: video_resolution(&video),
            video: video_codec(&video),
            audio: audio_codec(&audio),
            channels: audio_channels(&audio),
            subs: text_subs(&text),
            ..Self::default()
        }
    }
}

/// 严格比对。只有“制作组相同 + 视频相同 + 音频相同”才返回 Same；
/// 任一边缺制作组/视频/音频就返回 Unknown，调用方不得据此阻断。
pub fn compare_release(local: &ReleaseTraits, other: &ReleaseTraits) -> SameRelease {
    if let (Some(a), Some(b)) = (&local.group, &other.group) {
        if !eq_norm(a, b) {
            return SameRelease::Different(format!("制作组不同：{a} / {b}"));
        }
    } else {
        return SameRelease::Unknown("制作组信息不全".into());
    }

    for (label, a, b) in [
        ("分辨率", &local.resolution, &other.resolution),
        ("片源", &local.source, &other.source),
        ("视频编码", &local.video, &other.video),
        ("音频编码", &local.audio, &other.audio),
        ("声道", &local.channels, &other.channels),
        ("字幕", &local.subs, &other.subs),
    ] {
        if let (Some(a), Some(b)) = (a, b) {
            if !eq_norm(a, b) {
                return SameRelease::Different(format!("{label}不同：{a} / {b}"));
            }
        }
    }

    if local.video.is_none() || other.video.is_none() {
        return SameRelease::Unknown("视频编码信息不全".into());
    }
    if local.audio.is_none() || other.audio.is_none() {
        return SameRelease::Unknown("音频编码信息不全".into());
    }
    SameRelease::Same
}

fn eq_norm(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// 标题最后一个 `-GROUP`。排除 `Blu-ray`、`DTS-HD`、`x264` 这类技术词尾。
fn title_group(title: &str) -> Option<String> {
    let title = title.trim();
    let idx = title.rfind('-')?;
    let after = title[idx + 1..].trim();
    if after.is_empty() || after.contains(' ') || after.contains('/') {
        return None;
    }
    let lower = after.to_ascii_lowercase();
    const BAD: &[&str] = &[
        "ray", "hd", "ma", "x264", "x265", "h264", "h265", "avc", "hevc", "vc1", "mpeg2", "av1",
        "dts", "truehd", "atmos", "webdl", "webrip", "hdtv", "dvd", "remux", "bluray", "uhd", "4k",
        "1080p", "2160p", "720p", "10bit", "8bit", "x", "es", "ex", "hdma", "hires",
    ];
    if BAD.contains(&lower.as_str()) {
        return None;
    }
    let before = title[..idx].trim_end().to_ascii_lowercase();
    if ["blu", "web", "h.", "mpeg", "vc"]
        .iter()
        .any(|x| before.ends_with(x))
    {
        return None;
    }
    Some(after.to_string())
}

fn title_resolution(compact: &str) -> Option<String> {
    if compact.contains("2160p") || compact.contains("4k") || compact.contains("uhd") {
        return Some("2160p".into());
    }
    if compact.contains("1080p") || compact.contains("1080i") {
        return Some("1080p".into());
    }
    if compact.contains("720p") || compact.contains("720i") {
        return Some("720p".into());
    }
    None
}

fn title_source(compact: &str) -> Option<String> {
    // 先看更具体的组合，避免 Blu-ray 把 UHD Blu-ray 吞掉。
    if compact.contains("uhdbluray") || compact.contains("uhdbd") {
        return Some("uhdbluray".into());
    }
    if compact.contains("bdremux") || compact.contains("remux") {
        return Some("remux".into());
    }
    if compact.contains("bluray") {
        return Some("bluray".into());
    }
    if compact.contains("webdl") {
        return Some("webdl".into());
    }
    if compact.contains("webrip") {
        return Some("webrip".into());
    }
    if compact.contains("hdtv") {
        return Some("hdtv".into());
    }
    if compact.contains("dvd") {
        return Some("dvd".into());
    }
    if compact.contains("encode") {
        return Some("encode".into());
    }
    None
}

fn title_video(compact: &str) -> Option<String> {
    if compact.contains("x265") || compact.contains("h265") || compact.contains("hevc") {
        return Some("h265".into());
    }
    if compact.contains("x264") || compact.contains("h264") || compact.contains("avc") {
        return Some("h264".into());
    }
    if compact.contains("vc1") {
        return Some("vc1".into());
    }
    if compact.contains("mpeg2") {
        return Some("mpeg2".into());
    }
    if compact.contains("av1") {
        return Some("av1".into());
    }
    None
}

fn title_audio(lower: &str, compact: &str) -> Option<String> {
    if lower.contains("dts-hd ma")
        || lower.contains("dts-hd.ma")
        || lower.contains("dts hd ma")
        || compact.contains("dtshdma")
    {
        return Some("dts-hd ma".into());
    }
    if lower.contains("dts:x") || lower.contains("dts-x") || lower.contains("dts x") {
        return Some("dts:x".into());
    }
    if compact.contains("truehd") {
        return Some("truehd".into());
    }
    if compact.contains("atmos") {
        return Some("atmos".into());
    }
    if compact.contains("ddp")
        || compact.contains("dpp")
        || compact.contains("eac3")
        || lower.contains("dd+")
        || lower.contains("dd +")
    {
        return Some("eac3".into());
    }
    if compact.contains("ac3") || has_bare_dd_token(compact) {
        return Some("ac3".into());
    }
    if compact.contains("flac") {
        return Some("flac".into());
    }
    if compact.contains("aac") {
        return Some("aac".into());
    }
    if compact.contains("lpcm") {
        return Some("lpcm".into());
    }
    if compact.contains("pcm") {
        return Some("pcm".into());
    }
    if compact.contains("dts") {
        return Some("dts".into());
    }
    None
}

fn has_bare_dd_token(compact: &str) -> bool {
    // 标题常写成 DD5.1/DD2.0，没有分隔符；DD 后面不能跟字母，避免把 DDP、
    // HDDVD 之类的其它词误判成 Dolby Digital。
    let bytes = compact.as_bytes();
    bytes.windows(2).enumerate().any(|(i, pair)| {
        pair == b"dd"
            && bytes
                .get(i + 2)
                .map(|next| !next.is_ascii_alphabetic())
                .unwrap_or(true)
    })
}

fn title_channels(lower: &str) -> Option<String> {
    for ch in ["7.1", "5.1", "2.0", "1.0"] {
        if lower.contains(ch) {
            return Some(ch.into());
        }
    }
    None
}

fn title_subs(lower: &str, compact: &str) -> Option<String> {
    if lower.contains("中字")
        || lower.contains("简繁")
        || lower.contains("简体")
        || lower.contains("繁体")
        || compact.contains("chs")
        || compact.contains("cht")
    {
        return Some("zh".into());
    }
    if lower.contains("英字") || compact.contains("engsub") {
        return Some("en".into());
    }
    if lower.contains("法字") {
        return Some("fr".into());
    }
    None
}

/// MediaInfo 某一段的所有行；段标题只认 `General` / `Video #1` 这种整行。
fn section_lines<'a>(mediainfo: &'a str, target: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in mediainfo.lines() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        let lower = l.to_ascii_lowercase();
        let head = lower.split(':').next().unwrap_or("").trim();
        let is_header = ["general", "video", "audio", "text", "menu", "chapters"]
            .iter()
            .any(|h| head == *h || head.starts_with(&format!("{h} #")));
        if is_header {
            inside = head == target || head.starts_with(&format!("{target} #"));
            continue;
        }
        if inside {
            out.push(l);
        }
    }
    out
}

fn field_value<'a>(lines: &'a [&str], keys: &[&str]) -> Option<&'a str> {
    for line in lines {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase();
        if keys.iter().any(|k| key == *k) {
            return Some(value.trim());
        }
    }
    None
}

fn video_resolution(video: &[&str]) -> Option<String> {
    let width = field_value(video, &["width"]).and_then(parse_pixels);
    let height = field_value(video, &["height"]).and_then(parse_pixels);
    match (width, height) {
        (Some(w), Some(h)) if w >= 3000 || h >= 2000 => Some("2160p".into()),
        (Some(w), Some(h)) if w >= 1800 || h >= 1000 => Some("1080p".into()),
        (Some(w), Some(h)) if w >= 1200 || h >= 700 => Some("720p".into()),
        _ => None,
    }
}

fn parse_pixels(text: &str) -> Option<i64> {
    // MediaInfo 会把千位写成「1 920 pixels」，也可能用逗号，只取数字。
    let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn video_codec(video: &[&str]) -> Option<String> {
    let format = field_value(video, &["format"])?.to_ascii_lowercase();
    if format.contains("hevc") || format.contains("h.265") {
        return Some("h265".into());
    }
    if format.contains("avc") || format.contains("h.264") {
        return Some("h264".into());
    }
    if format.contains("vc-1") || format.contains("vc1") {
        return Some("vc1".into());
    }
    if format.contains("mpeg") {
        return Some("mpeg2".into());
    }
    if format.contains("av1") {
        return Some("av1".into());
    }
    None
}

fn audio_codec(audio: &[&str]) -> Option<String> {
    let commercial = field_value(audio, &["commercial name"])
        .unwrap_or("")
        .to_ascii_lowercase();
    let format = field_value(audio, &["format"])
        .unwrap_or("")
        .to_ascii_lowercase();
    let profile = field_value(audio, &["format profile"])
        .unwrap_or("")
        .to_ascii_lowercase();
    let hay = format!("{format} {commercial} {profile}");
    if hay.contains("master audio")
        || hay.contains("dts-hd ma")
        || (format.contains("dts") && profile.contains("ma"))
    {
        return Some("dts-hd ma".into());
    }
    if format.contains("dts") && (format.contains("x") || commercial.contains("dts:x")) {
        return Some("dts:x".into());
    }
    if format.contains("truehd") {
        return Some("truehd".into());
    }
    if hay.contains("atmos") {
        return Some("atmos".into());
    }
    if format.contains("e-ac-3")
        || format.contains("eac3")
        || hay.contains("ddp")
        || hay.contains("dolby digital plus")
    {
        return Some("eac3".into());
    }
    if format.contains("ac-3") || format.contains("ac3") {
        return Some("ac3".into());
    }
    if format.contains("flac") {
        return Some("flac".into());
    }
    if format.contains("aac") {
        return Some("aac".into());
    }
    if format.contains("lpcm") {
        return Some("lpcm".into());
    }
    if format.contains("pcm") {
        return Some("pcm".into());
    }
    if format.contains("ape") {
        return Some("ape".into());
    }
    if format.contains("opus") {
        return Some("opus".into());
    }
    if format.contains("alac") || format.contains("m4a") || commercial.contains("apple lossless") {
        return Some("alac".into());
    }
    if format.contains("mp3") || format.contains("mpeg audio") || commercial.contains("mpeg audio")
    {
        return Some("mp3".into());
    }
    if format.contains("vorbis") || format.contains("ogg") {
        return Some("ogg".into());
    }
    if format.contains("wav") || commercial.contains("wave") {
        return Some("wav".into());
    }
    if format.contains("dts") {
        return Some("dts".into());
    }
    None
}

fn audio_channels(audio: &[&str]) -> Option<String> {
    let text = field_value(audio, &["channel(s)", "channels"])?;
    let count: i64 = text.split_whitespace().next()?.parse().ok()?;
    match count {
        8 => Some("7.1".into()),
        6 => Some("5.1".into()),
        2 => Some("2.0".into()),
        1 => Some("1.0".into()),
        _ => None,
    }
}

fn text_subs(text: &[&str]) -> Option<String> {
    let mut langs: Vec<String> = Vec::new();
    for line in text {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key.trim().eq_ignore_ascii_case("language") {
            let v = norm_lang(value.trim());
            if !v.is_empty() && !langs.iter().any(|x| x == &v) {
                langs.push(v);
            }
        }
    }
    if langs.is_empty() {
        return None;
    }
    langs.sort();
    Some(langs.join("/"))
}

fn norm_lang(value: &str) -> String {
    match value.trim().to_ascii_lowercase().as_str() {
        "chinese" | "chi" | "zho" | "zh" => "zh".into(),
        "english" | "eng" | "en" => "en".into(),
        "french" | "fre" | "fra" | "fr" => "fr".into(),
        "korean" | "kor" | "ko" => "ko".into(),
        "japanese" | "jpn" | "ja" => "ja".into(),
        "cantonese" | "yue" => "yue".into(),
        other => other.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_traits_read_group_codecs_and_size_words() {
        let t = ReleaseTraits::from_title(
            "Next Sohee 2022 1080p FRA Blu-ray AVC DTS-HD MA 5.1-Fury@HDSky",
        );
        assert_eq!(t.group.as_deref(), Some("Fury@HDSky"));
        assert_eq!(t.resolution.as_deref(), Some("1080p"));
        assert_eq!(t.source.as_deref(), Some("bluray"));
        assert_eq!(t.video.as_deref(), Some("h264"));
        assert_eq!(t.audio.as_deref(), Some("dts-hd ma"));
        assert_eq!(t.channels.as_deref(), Some("5.1"));
    }

    #[test]
    fn title_audio_handles_dpp_and_bare_dd() {
        assert_eq!(
            ReleaseTraits::from_title("Movie 2024 1080p WEB-DL DPP5.1 x264-GRP")
                .audio
                .as_deref(),
            Some("eac3")
        );
        assert_eq!(
            ReleaseTraits::from_title("Movie 2024 1080p BluRay DD5.1 x264-GRP")
                .audio
                .as_deref(),
            Some("ac3")
        );
        assert_eq!(
            ReleaseTraits::from_title("Movie 2024 1080p BluRay DDP5.1 x264-GRP")
                .audio
                .as_deref(),
            Some("eac3")
        );
        assert_eq!(
            ReleaseTraits::from_title("Movie 2024 1080p BluRay DD+5.1 x264-GRP")
                .audio
                .as_deref(),
            Some("eac3")
        );
    }

    #[test]
    fn mediainfo_audio_codecs_cover_lossless_and_lossy_formats() {
        let cases = [
            ("APE", "ape"),
            ("Opus", "opus"),
            ("ALAC", "alac"),
            ("MPEG Audio", "mp3"),
            ("Vorbis", "ogg"),
            ("Wave", "wav"),
        ];
        for (format, expected) in cases {
            let traits = ReleaseTraits::from_mediainfo(&format!("Audio\nFormat : {format}\n"));
            assert_eq!(traits.audio.as_deref(), Some(expected), "{format}");
        }
    }

    #[test]
    fn blu_ray_and_dts_hd_are_not_groups() {
        assert_eq!(
            ReleaseTraits::from_title("Movie 2022 1080p Blu-ray").group,
            None
        );
        assert_eq!(
            ReleaseTraits::from_title("Movie 2022 1080p Blu-ray DTS-HD MA 5.1").group,
            None
        );
        // `DTS-WiKi` 是“DTS 音轨 + WiKi 组”，不能因为前面是 DTS 就把组名丢掉。
        assert_eq!(
            ReleaseTraits::from_title("Next Sohee 2022 1080p BluRay x265 10bit DTS-WiKi")
                .group
                .as_deref(),
            Some("WiKi")
        );
    }

    #[test]
    fn different_group_is_other_version_not_duplicate() {
        let local =
            ReleaseTraits::from_title("Da-eum So-hee 2022 1080p Blu-ray AVC DTS-HD MA 5.1-Psaro");
        let other = ReleaseTraits::from_title(
            "Next Sohee 2022 1080p FRA Blu-ray AVC DTS-HD MA 5.1-Fury@HDSky",
        );
        match compare_release(&local, &other) {
            SameRelease::Different(reason) => assert!(reason.contains("制作组不同"), "{reason}"),
            other => panic!("expected different, got {other:?}"),
        }
    }

    #[test]
    fn same_group_and_codecs_is_same() {
        let local =
            ReleaseTraits::from_title("Next Sohee 2022 1080p Blu-ray AVC DTS-HD MA 5.1-Psaro");
        let other =
            ReleaseTraits::from_title("Next Sohee 2022 1080p FRA Blu-ray AVC DTS-HD MA 5.1-Psaro");
        assert_eq!(compare_release(&local, &other), SameRelease::Same);
    }

    #[test]
    fn missing_group_is_unknown_not_duplicate() {
        let local = ReleaseTraits::from_title("Movie 2022 1080p Blu-ray AVC DTS-HD MA 5.1");
        let other = ReleaseTraits::from_title("Movie 2022 1080p Blu-ray AVC DTS-HD MA 5.1");
        assert!(matches!(
            compare_release(&local, &other),
            SameRelease::Unknown(_)
        ));
    }

    #[test]
    fn mediainfo_supplies_video_audio_when_title_lacks_them() {
        let mi = r#"
Video
Format                                   : AVC
Width                                    : 1 920 pixels
Height                                   : 1 080 pixels

Audio
Format                                   : DTS XLL
Commercial name                          : DTS-HD Master Audio
Channel(s)                               : 6 channels
Language                                 : Korean

Text
Format                                   : PGS
Language                                 : French
"#;
        let t = ReleaseTraits::from_mediainfo(mi);
        assert_eq!(t.resolution.as_deref(), Some("1080p"));
        assert_eq!(t.video.as_deref(), Some("h264"));
        assert_eq!(t.audio.as_deref(), Some("dts-hd ma"));
        assert_eq!(t.channels.as_deref(), Some("5.1"));
        assert_eq!(t.subs.as_deref(), Some("fr"));
    }

    #[test]
    fn different_audio_channels_is_other_version() {
        let local = ReleaseTraits::from_title("Movie 2022 1080p Blu-ray AVC DTS-HD MA 5.1-GRP");
        let other = ReleaseTraits::from_title("Movie 2022 1080p Blu-ray AVC DTS-HD MA 2.0-GRP");
        match compare_release(&local, &other) {
            SameRelease::Different(reason) => assert!(reason.contains("声道不同"), "{reason}"),
            other => panic!("expected different, got {other:?}"),
        }
    }
}
