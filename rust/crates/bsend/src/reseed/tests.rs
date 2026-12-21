//! `reseed` 的单元测试；从 `reseed.rs` 拆出，便于主流程文件收敛。

use super::*;
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[test]
fn adapter_for_uses_site_user_agent_and_curl() {
    // 实际转种走的是 adapter_for，不是 build_adapters；这里漏掉站点级 UA/curl
    // 会让 hdwing 在运行时又退回全局 Mac UA，重新被 Turnstile 拦。
    let dir = std::env::temp_dir().join(format!("bsend-adapter-site-{}", now_unix()));
    std::fs::create_dir_all(&dir).unwrap();
    let cfg_path = dir.join("boxsend.json");
    std::fs::write(
        &cfg_path,
        r#"{
          "userAgent": "global-agent",
          "sourceSites": [
            {"id": "hdwing", "name": "HDWinG", "url": "https://hdwing.org/", "framework": "NexusPHP", "enabled": true,
             "overrides": {"userAgent": "hdwing-browser-agent", "useCurl": true}}
          ],
          "downloader": {"url": "http://x"}
        }"#,
    )
    .unwrap();
    let cfg = Config::load(&cfg_path).unwrap();
    let a = adapter_for(&cfg, "hdwing").unwrap();
    assert_eq!(a.user_agent, "hdwing-browser-agent");
    assert!(a.use_curl);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn auto_screenshots_only_when_final_images_below_floor() {
    // 源图已经够 4 张时不能再无条件抽三张；pthome 没有硬性图数底线，
    // 按通用 3 张目标即可，4 张应直接跳过自动截图。
    assert!(!needs_auto_screenshots("pthome", 4, false));
    assert!(needs_auto_screenshots("pthome", 2, false));
    assert!(needs_auto_screenshots("pthome", 4, true));
    // 熊猫有 4 张硬底线，3 张仍要补。
    assert!(needs_auto_screenshots("panda", 3, false));
}

#[test]
fn imdb_search_ignores_sidebar_title_without_name_match() {
    let base = Url::parse("https://13city.org/").unwrap();
    let html = r#"
<a title="Lao hu li AKA Old Fox 2023 1080p TWN Blu-ray AVC DTS-HD MA 7.1-CMCT" href="details.php?id=47197">Old Fox</a>
<a title="Agatha Christies Poirot S01-S13 Collection 1080p Bluray x265 10bit MNHD-FRDS" href="details.php?id=18000">Poirot</a>"#;
    let hit = first_imdb_hit(
        html,
        &base,
        "Agatha Christies Poirot S01-S13 Collection 1080p Bluray x265 10bit MNHD-FRDS",
    )
    .expect("应取到名称匹配的 Poirot");
    assert_eq!(hit.0, "https://13city.org/details.php?id=18000");
    assert!(first_imdb_hit(html, &base, "Some.Other.Movie.2024.1080p.BluRay.x265-GRP").is_none());
}

const PAGE: &str = r#"
<html><head><title>x</title></head><body>
<h1>The.Disguiser.Complete.HDTV.1080p.AAC.x264-JING</h1>
<table><tr><td>副标题</td><td>伪装者 全41集</td></tr></table>
<div id="kdescr">
<p>IMDb: https://www.imdb.com/title/tt4823720/</p>
<p>豆瓣: https://movie.douban.com/subject/26302614/</p>
<pre>Unique ID : 123
Format : AVC
Bit rate : 3500 Kbps
Width : 1920
Height : 1080
Frame rate : 25</pre>
</div>
</body></html>
"#;

#[test]
fn parses_release_page() {
    let info = parse_release_page(PAGE, "fallback");
    assert_eq!(info.name, "The.Disguiser.1080p.HDTV.x264.AAC-JING");
    assert_eq!(info.subtitle, "伪装者 全41集");
    assert!(info.mediainfo.contains("Unique ID"));
    assert_eq!(info.imdb.as_deref(), Some("tt4823720"));
    assert_eq!(info.douban.as_deref(), Some("26302614"));
}

#[test]
fn repost_policy_reads_seed_level_tag_link_and_row() {
    // pter：禁转是详情页的标签链接，不能只看标题
    let pter = r#"
<h1>Movie.2024.1080p.BluRay.x264-GRP</h1>
<table><tr><td>副标题</td><td>测试片</td></tr></table>
<div id="kdescr">剧情简介</div>
<a href="/torrents.php?tag_exclusive=yes" class="sb-tag chs_tag-jz">禁转</a>"#;
    assert_eq!(
        parse_release_page(pter, "fb").repost,
        RepostPolicy::Forbidden
    );
    // monika：详情表「禁止转载 = 是」；同页「= 否」不能误判
    let monika_yes = r#"
<h1>Movie.2024.1080p.BluRay.x264-GRP</h1>
<div id="kdescr">剧情简介</div>
<tr><td><strong>禁止转载</strong></td><td>是</td></tr>"#;
    assert_eq!(
        parse_release_page(monika_yes, "fb").repost,
        RepostPolicy::Forbidden
    );
    let monika_no = monika_yes.replace("<td>是</td>", "<td>否</td>");
    assert_eq!(
        parse_release_page(&monika_no, "fb").repost,
        RepostPolicy::Allowed
    );
    // NexusPHP 常见的“标签”行：标签里有整词「禁转」同样要拦住
    let tag_row = r#"
<h1>Movie.2024.1080p.BluRay.x264-GRP</h1>
<div id="kdescr">剧情简介</div>
<tr><td class="rowhead">标签</td><td>禁转 首发 中字</td></tr>"#;
    assert_eq!(
        table_row_value(tag_row, "标签").as_deref(),
        Some("禁转 首发 中字")
    );
    assert_eq!(
        parse_release_page(tag_row, "fb").repost,
        RepostPolicy::Forbidden
    );
    // 标题里的 [限转] 是种子级限制
    let limited = r#"
<h1>Movie.2024.1080p.BluRay.x264-GRP [限转]</h1>
<div id="kdescr">剧情简介</div>"#;
    assert_eq!(
        parse_release_page(limited, "fb").repost,
        RepostPolicy::Limited
    );
}

#[test]
fn repost_policy_handles_real_detail_fixtures() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../Tests/BoxSendTests/Fixtures");
    let pter = std::fs::read_to_string(dir.join("pter-detail.html")).unwrap();
    assert_eq!(
        parse_release_page(&pter, "fb").repost,
        RepostPolicy::Forbidden,
        "pter 的「禁转」标签链接要识别"
    );
    let monika = std::fs::read_to_string(dir.join("monika-detail.html")).unwrap();
    assert_eq!(
        parse_release_page(&monika, "fb").repost,
        RepostPolicy::Allowed,
        "monika 的「禁止转载 = 否」不能误判"
    );
}

#[test]
fn repost_policy_ignores_site_wide_notice_and_body_mentions() {
    // ptsbao 详情页有“带限转标签的种子…”通用提示；hdvideo 页脚有“转载本站禁转资源…”。
    // 这些不是种子自己的转载权限，不能因此把所有种子都拦掉。
    let html = r#"
<h1>Movie.2024.1080p.BluRay.x264-GRP</h1>
<div id="kdescr"><p>剧情简介提到禁转这个词但不是在声明权限</p></div>
<p>#带<span>限转</span>标签的种子在发布后七日之内未经同意禁止转载</p>
<p>转载本站禁转资源、发布国家版权局重点保护影视作品！直接封禁。</p>"#;
    assert_eq!(parse_release_page(html, "fb").repost, RepostPolicy::Allowed);
}

#[test]
fn exist_marker_accepts_existed_redirect() {
    let body = format!("<html>{}</html>", "x".repeat(30_000));
    let m = exist_marker("https://sbpt.link/details.php?id=21692&existed=1", &body);
    assert_eq!(m, Some("跳转 URL 带 existed=1"));
}

#[test]
fn exist_marker_ignores_rerendered_upload_form() {
    // 必填项校验失败会把 upload.php 原样返回，页面帮助文案里可能带「已存在」
    let body = r#"<form action="takeupload.php" method="post" enctype="multipart/form-data">
<p>请先搜索站内是否已有该资源；重复资源会提示种子已存在。</p></form>"#;
    assert_eq!(exist_marker("https://x/upload.php", body), None);
}

#[test]
fn exist_marker_ignores_long_page_boilerplate() {
    let mut body = String::from("<html><body>");
    body.push_str(&"y".repeat(12_000));
    body.push_str("<p>规则：重复上传会提示已存在</p></body></html>");
    assert_eq!(exist_marker("https://x/details.php?id=1", &body), None);
}

#[test]
fn exist_marker_reads_errorbox_even_when_form_is_rerendered() {
    // pthome 实测：重复上传会把错误框和上传表单一起返回
    let body = r#"<form action="takeupload.php" method="post" enctype="multipart/form-data">
<div id="errorbox">该种子已存在！</div></form>"#;
    assert_eq!(
        exist_marker("https://x/takeupload.php", body),
        Some("已存在")
    );
}

#[test]
fn exist_marker_reads_exact_notice_even_when_form_is_rerendered() {
    // 有的模板把「该种子已存在！」写在普通提示区，不是 errorbox；
    // 页面仍带 multipart 上传表单，不能因此丢掉重复结论。
    let body = r#"<form action="takeupload.php" method="post" enctype="multipart/form-data">
<div class="notice">该种子已存在！</div></form>"#;
    assert_eq!(
        exist_marker("https://x/takeupload.php", body),
        Some("该种子已存在！")
    );
    // 帮助文案里的泛化「提示种子已存在」不算重复。
    let boilerplate = r#"<form action="takeupload.php" method="post" enctype="multipart/form-data">
<p>请先搜索站内是否已有该资源；重复资源会提示种子已存在。</p></form>"#;
    assert_eq!(exist_marker("https://x/takeupload.php", boilerplate), None);
    // 普通长页面（>8KB，没有重填表单）只写这一句，也要认重复。
    let long_notice = format!(
        "<html><body>{}<div>该种子已存在！</div></body></html>",
        " ".repeat(9000)
    );
    assert_eq!(
        exist_marker("https://x/takeupload.php", &long_notice),
        Some("该种子已存在！")
    );
    // 只写“已存在！”的长页面同样要认，不依赖“该种子”前缀。
    let plain_long = format!(
        "<html><body>{}<div>已存在！</div></body></html>",
        " ".repeat(9000)
    );
    assert_eq!(
        exist_marker("https://x/takeupload.php", &plain_long),
        Some("已存在！")
    );
}

#[test]
fn exist_marker_reads_short_notice() {
    let body = "<html><body><p>该种子已存在，请勿重复上传</p></body></html>";
    assert_eq!(
        exist_marker("https://x/takeupload.php", body),
        Some("已存在")
    );
}

#[test]
fn preflight_blocks_empty_mediainfo() {
    let mut info = ReleaseInfo {
        name: "x".into(),
        descr: "IMDb: https://www.imdb.com/title/tt1/".into(),
        mediainfo: String::new(),
        ..Default::default()
    };
    let pf = preflight(&mut info, &crate::gates::SiteRules::default(), "luckpt");
    assert!(!pf.ok());
    assert!(pf.errors.iter().any(|e| e.contains("MediaInfo")));
}

#[test]
fn preflight_rejects_bdinfo_for_luckpt() {
    // LuckPT 的 technical_info 只认 MediaInfo；BDInfo 会被 LuckAudit 判
    // “缺少 General/Video 区块、无法解析”。本地视频生成失败时要在预检拦住。
    let mut info = ReleaseInfo {
        name: "Coraline 2009 1080p Blu-ray USA AVC DTS-HD MA 5.1-PIXELPOLICE".into(),
        descr: "IMDb: https://www.imdb.com/title/tt0327597/".into(),
        mediainfo: "Disc Label: Coraline\nDisc Size: 46,931,099,631 bytes\nPlaylist: 00002.MPLS\nVideo:\nCodec Bitrate Description\n".into(),
        ..Default::default()
    };
    let pf = preflight(&mut info, &crate::gates::SiteRules::default(), "luckpt");
    assert!(!pf.ok(), "{:?}", pf.errors);
    assert!(
        pf.errors
            .iter()
            .any(|e| e.contains("LuckPT") && e.contains("BDInfo")),
        "{:?}",
        pf.errors
    );
    // 同样的 BDInfo 在其它站仍然可以过预检（青蛙另有自己的 BDInfo 规则）。
    let mut other = info.clone();
    let pf = preflight(&mut other, &crate::gates::SiteRules::default(), "novahd");
    assert!(pf.ok(), "{:?}", pf.errors);
}

#[test]
fn preflight_autofixes_links() {
    let mut info = ReleaseInfo {
        name: "x 中字".into(),
        descr: "简介没有链接".into(),
        mediainfo: "General\nDuration : 1h\nVideo\nWidth : 1920\nHeight : 1080".into(),
        imdb: Some("tt4823720".into()),
        ..Default::default()
    };
    let pf = preflight(&mut info, &crate::gates::SiteRules::default(), "luckpt");
    assert!(pf.ok(), "{:?}", pf.errors);
    assert!(info.descr.contains("imdb.com"));
    assert!(!pf.fixes.is_empty());
}

#[test]
fn preflight_relaxes_mediainfo_when_rules_allow() {
    // requireMediaInfo=false：预检不再阻断，降为警告（否则门禁放行也发不出去）
    let mut info = ReleaseInfo {
        name: "x".into(),
        descr: "IMDb: https://www.imdb.com/title/tt1/".into(),
        mediainfo: String::new(),
        ..Default::default()
    };
    let rules = crate::gates::SiteRules {
        require_mediainfo: Some(false),
        ..Default::default()
    };
    let pf = preflight(&mut info, &rules, "luckpt");
    assert!(
        pf.ok(),
        "requireMediaInfo=false 时不应阻断：{:?}",
        pf.errors
    );
    assert!(pf.warnings.iter().any(|w| w.contains("放宽")));
}

#[test]
fn parses_form_fields() {
    let form = r#"<form action="takeupload.php" method="post">
<input type="hidden" name="passkey" value="abc">
<input type="text" name="name" value="">
<input type="text" name="small_descr" value="">
<select name="type"><option value="1">电影</option><option value="2" selected>剧集</option></select>
<input type="checkbox" name="tags[]" value="cnsub"> 中字
</form>"#;
    let fields = parse_form_fields(form);
    assert!(fields.contains(&("passkey".into(), "abc".into())));
    assert!(fields.contains(&("type".into(), "2".into())));
    let (fs, picked, _notes) = build_upload_fields(
        &ReleaseInfo {
            name: "T".into(),
            subtitle: "s".into(),
            descr: "d".into(),
            mediainfo: "m".into(),
            ..Default::default()
        },
        form,
        &["中字"],
    );
    assert!(fs.contains(&("name".into(), "T".into())));
    assert!(fs.contains(&("small_descr".into(), "s".into())));
    assert!(picked.iter().any(|p| p == "中字"));
}

fn tjupt_series_rule() -> crate::gates::CategoryRule {
    crate::gates::category_rules_default("tjupt")
        .into_iter()
        .find(|r| r.category == "402")
        .expect("tjupt 应有剧集分类规则")
}

fn tjupt_movie_rule() -> crate::gates::CategoryRule {
    crate::gates::category_rules_default("tjupt")
        .into_iter()
        .find(|r| r.category == "401")
        .expect("tjupt 应有电影分类规则")
}

#[test]
fn category_rule_missing_control_blocks_and_names_field() {
    // 片段里没有 cname 控件 → 记下缺口点名 cname，不臆造字段名
    let fragment = r#"<form>
<input type="text" name="ename">
<select name="specificcat"><option>其他</option></select>
</form>"#;
    let info = ReleaseInfo {
        name: "Poirot S01 1080p x265 MNHD".into(),
        subtitle: "【大侦探波洛】国英双配".into(),
        descr: "英剧 推理".into(),
        ..Default::default()
    };
    let mut fields = vec![("type".into(), "402".into())];
    let mut gaps = Vec::new();
    apply_category_rule_fields(
        &mut fields,
        &mut gaps,
        &info,
        fragment,
        &tjupt_series_rule(),
    );
    assert!(gaps.iter().any(|g| g.contains("cname")), "{gaps:?}");
    assert!(fields.iter().all(|(n, _)| n != "cname"), "{fields:?}");
    // 其余两个控件在片段里，照常填上
    assert!(fields.iter().any(|(n, _)| n == "ename"));
    assert!(fields.iter().any(|(n, _)| n == "specificcat"));
}

#[test]
fn category_rule_all_controls_present_fills_and_passes() {
    let fragment = r#"<form>
<input type="text" name="cname">
<input type="text" name="ename">
<select name="specificcat"><option>其他</option><option>英剧</option></select>
</form>"#;
    let info = ReleaseInfo {
        name: "Agatha Christies Poirot S01-S13 Collection Bluray 1080p x265 10bit MNHD-FRDS".into(),
        subtitle: "【大侦探波洛】国英双配 外挂中英ass字幕 10bit HEVC版本".into(),
        descr: "◎标　　签　英剧 | 推理".into(),
        ..Default::default()
    };
    let mut fields = vec![("type".into(), "402".into())];
    let mut gaps = Vec::new();
    apply_category_rule_fields(
        &mut fields,
        &mut gaps,
        &info,
        fragment,
        &tjupt_series_rule(),
    );
    assert!(gaps.is_empty(), "{gaps:?}");
    assert!(fields.contains(&("cname".into(), "大侦探波洛".into())));
    assert!(fields.contains(&("ename".into(), info.name.clone())));
    assert!(fields.contains(&("specificcat".into(), "英剧".into())));
}

#[test]
fn category_rule_cname_uses_plain_subtitle_before_descr_quote() {
    // tjupt 电影现场：副标题没有【】，第一段「坠落」就是中文名；简介开头是
    // 跨站引用块和 ARDTU 广告，旧逻辑会把这行 HTML 当 cname。
    let fragment = r#"<form>
<input type="text" name="cname">
<input type="text" name="ename">
<input type="text" name="district">
</form>"#;
    let info = ReleaseInfo {
        name: "The.Fall.2006.2160p.WEB-DL.H265.AAC-HHWEB".into(),
        subtitle: "坠落 / 魔幻旅程 / 墜落天使 / 落下的国王 / 坠入 | 4K | 类型: 剧情/喜剧/奇幻 | 导演: 塔西姆·辛 | ARDTU".into(),
        descr: "<div class=\"torrent-detail-poster\"></div><fieldset><legend> 引用 </legend><br /><b>ARDTU工具自动发布，有错误请评论或举报。</b></fieldset>".into(),
        ..Default::default()
    };
    let mut fields = vec![("type".into(), "401".into())];
    let mut gaps = Vec::new();
    apply_category_rule_fields(&mut fields, &mut gaps, &info, fragment, &tjupt_movie_rule());
    assert!(gaps.is_empty(), "{gaps:?}");
    assert!(
        fields.contains(&("cname".into(), "坠落".into())),
        "{fields:?}"
    );
}

#[test]
fn category_rule_cname_ignores_language_bracket_when_plain_subtitle_has_name() {
    // tjupt Coraline 现场：副标题名称区是「鬼妈妈 / …」，后面的 [英|评论音轨]
    // 是语言标签，旧逻辑先取方括号会把 cname 写成「英」。
    let fragment = r#"<form>
<input type="text" name="cname">
<input type="text" name="ename">
<input type="text" name="district">
</form>"#;
    let info = ReleaseInfo {
        name: "Coraline 2009 1080p Blu-ray USA AVC DTS-HD MA 5.1-PIXELPOLICE".into(),
        subtitle: "鬼妈妈 / 怪诞随意门(港) / 第十四道门(台) [英|评论音轨][含花絮][英字] | 类型：动画 恐怖 奇幻 | 美版原盘 Shout Factory".into(),
        descr: "◎译　　名　鬼妈妈".into(),
        ..Default::default()
    };
    let mut fields = vec![("type".into(), "401".into())];
    let mut gaps = Vec::new();
    apply_category_rule_fields(&mut fields, &mut gaps, &info, fragment, &tjupt_movie_rule());
    assert!(gaps.is_empty(), "{gaps:?}");
    assert!(
        fields.contains(&("cname".into(), "鬼妈妈".into())),
        "{fields:?}"
    );
}

#[test]
fn category_rule_cname_skips_release_tag_bracket_for_series() {
    // 北洋园剧集现场：副标题是 `国产剧--伪装者[无台标完整版 全41集1080P]`，
    // 方括号里是版本说明，不能当 cname；中文名应取 `伪装者`。
    let fragment = r#"<form>
<input type="text" name="cname">
<input type="text" name="ename">
<select name="specificcat"><option>大陆</option></select>
</form>"#;
    let info = ReleaseInfo {
        name: "The.Disguiser.2015.S01E01-E41.1080p.HDTV.x264.AAC-JING".into(),
        subtitle: "国产剧--伪装者[无台标完整版 全41集1080P]".into(),
        descr: "◎译　　名　伪装者".into(),
        ..Default::default()
    };
    let mut fields = vec![("type".into(), "402".into())];
    let mut gaps = Vec::new();
    apply_category_rule_fields(
        &mut fields,
        &mut gaps,
        &info,
        fragment,
        &tjupt_series_rule(),
    );
    assert!(gaps.is_empty(), "{gaps:?}");
    assert!(
        fields.contains(&("cname".into(), "伪装者".into())),
        "{fields:?}"
    );
}

#[test]
fn tjupt_finalize_matches_shared_python_fixture() {
    let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!(
        "../../tests/fixtures/tjupt_finalize_cases.json"
    ))
    .expect("fixture json");
    let form = r#"<form>
<input type="text" name="small_descr">
<textarea name="descr"></textarea>
</form>"#;
    for case in cases {
        let name = case["name"].as_str().expect("name");
        let info = ReleaseInfo {
            name: name.into(),
            subtitle: case["subtitle"].as_str().expect("subtitle").into(),
            descr: case["descr"].as_str().expect("descr").into(),
            mediainfo: case["mediainfo"].as_str().expect("mediainfo").into(),
            ..Default::default()
        };
        let want_names: Vec<String> = case["main_names"]
            .as_array()
            .expect("main_names")
            .iter()
            .map(|name| name.as_str().expect("name string").to_string())
            .collect();
        assert_eq!(super::form::main_title_names(&info), want_names);
        let (fields, _, _) = build_upload_fields_for_site(&info, form, &[], "tjupt");
        let got_subtitle = fields
            .iter()
            .find(|(field, _)| field == "small_descr")
            .map(|(_, value)| value.as_str())
            .expect("small_descr");
        let got_descr = fields
            .iter()
            .find(|(field, _)| field == "descr")
            .map(|(_, value)| value.as_str())
            .expect("descr");
        assert_eq!(
            got_subtitle,
            case["want_subtitle"].as_str().expect("want_subtitle")
        );
        assert_eq!(got_descr, case["want_descr"].as_str().expect("want_descr"));
    }
}

#[test]
fn tjupt_candidate_puts_mediainfo_before_images_and_dedupes_subtitle() {
    // 北洋园 654512 管理评论：MediaInfo 要放在截图前面，副标题不要重复主标题已有的中英文名。
    let form = r#"<form>
<input type="text" name="name">
<input type="text" name="small_descr">
<textarea name="descr"></textarea>
</form>"#;
    let info = ReleaseInfo {
        name: "The.Fall.2006.2160p.WEB-DL.H265.AAC-HHWEB".into(),
        subtitle: "坠落 / 魔幻旅程 / 墜落天使 / 落下的国王 / 坠入 / The Fall | 4K | 类型: 剧情/喜剧/奇幻 | 导演: 塔西姆·辛 | ARDTU".into(),
        descr: "◎译　　名　坠落 / The Fall\n\n[img]https://img3.pixhost.to/images/1/poster.jpg[/img]\n[img]https://img3.pixhost.to/images/1/shot1.jpg[/img]".into(),
        mediainfo: "General\nWidth : 3840 pixels\nHeight : 2160 pixels\nDuration : 1 h 57 min\nVideo\nCodec ID : hvc1".into(),
        ..Default::default()
    };
    let (fields, _picked, _notes) = build_upload_fields_for_site(&info, form, &[], "tjupt");
    let descr = fields
        .iter()
        .find(|(name, _)| name == "descr")
        .map(|(_, value)| value)
        .expect("descr");
    let media_at = descr.find("[mediainfo]").expect("mediainfo block");
    let image_at = descr.find("[img").expect("first image");
    assert!(media_at < image_at, "{descr}");
    assert!(!descr.contains("[quote][b]MediaInfo[/b]"), "{descr}");
    assert!(descr.contains("Width : 3840 pixels"), "{descr}");

    let subtitle = fields
        .iter()
        .find(|(name, _)| name == "small_descr")
        .map(|(_, value)| value)
        .expect("small_descr");
    assert!(!subtitle.contains("坠落 /"), "{subtitle}");
    assert!(!subtitle.contains("The Fall"), "{subtitle}");
    assert!(subtitle.contains("魔幻旅程"), "{subtitle}");
    assert!(subtitle.contains("4K"), "{subtitle}");
}

#[test]
fn tjupt_keeps_mediainfo_block_even_when_form_has_technical_info() {
    // 北洋园上传页同时有 technical_info 独立栏；通用“有独立栏就剪简介 MediaInfo”
    // 会把站规要求的 [mediainfo] 块剪掉，门禁再拦一次，形成死循环。
    let form = r#"<form>
<textarea name="descr"></textarea>
<textarea name="technical_info"></textarea>
</form>"#;
    let info = ReleaseInfo {
        name: "The.Disguiser.2015.1080p.HDTV.x264.AAC-JING".into(),
        descr: "<img src=\"https://img3.pixhost.to/images/1/shot.jpg\" />".into(),
        mediainfo: "General\nWidth : 1920 pixels\nHeight : 1080 pixels".into(),
        ..Default::default()
    };
    let (fields, _, _) = build_upload_fields_for_site(&info, form, &[], "tjupt");
    let mut prep = prep_with_descr("", None);
    prep.fields = fields;
    prep.form_html = form.into();
    let rules = crate::config::CoverageSettings::default().rules_for("tjupt");
    apply_site_rules(&mut prep, &rules, None);
    assert!(
        submitted_descr(&prep, "").contains("[mediainfo]"),
        "{}",
        submitted_descr(&prep, "")
    );
}

#[test]
fn tjupt_gate_sees_finalized_subtitle_and_mediainfo() {
    // 发种流程先跑 finalize_tjupt_fields；门禁必须看最终 small_descr 和 descr，
    // 不能拿源页副标题/简介再判一遍，否则修完仍会被旧值拦住。
    let form = r#"<form>
<input type="text" name="small_descr">
<textarea name="descr"></textarea>
</form>"#;
    let info = ReleaseInfo {
        name: "The.Fall.2006.2160p.WEB-DL.H265.AAC-HHWEB".into(),
        subtitle: "坠落 / 魔幻旅程 / The Fall | 4K | 类型: 剧情".into(),
        descr: "◎译　　名　坠落 / The Fall\n\n[img]https://img3.pixhost.to/images/1/poster.jpg[/img]\n[img]https://img3.pixhost.to/images/1/shot1.jpg[/img]".into(),
        mediainfo: "General\nWidth : 3840 pixels\nHeight : 2160 pixels".into(),
        ..Default::default()
    };
    let (fields, _, _) = build_upload_fields_for_site(&info, form, &[], "tjupt");
    let mut prep = prep_with_descr("", None);
    prep.fields = fields;
    let rules = crate::config::CoverageSettings::default().rules_for("tjupt");
    let gates = evaluate_publish_gates("tjupt", "北洋园", &rules, &prep, &info, Some(true), true);
    for gate in ["G3 MediaInfo 在截图前", "G3 副标题不重复片名"] {
        let result = gates.iter().find(|r| r.gate == gate).expect(gate);
        assert_eq!(
            result.verdict,
            crate::gates::Verdict::Pass,
            "{gate}: {}",
            result.message
        );
    }
}

#[test]
fn publish_window_gate_blocks_gtk_before_saturday_noon() {
    let info = ReleaseInfo {
        name: "Show.2026.1080p.WEB-DL.x264-GRP".into(),
        subtitle: "剧集".into(),
        descr: "简介 https://www.imdb.com/title/tt1/".into(),
        mediainfo: "General\nFormat : MPEG-4".into(),
        ..Default::default()
    };
    let mut prep = prep_with_descr("简介 https://www.imdb.com/title/tt1/", Some("General"));
    prep.fields.push(("name".into(), info.name.clone()));
    let rules = crate::config::CoverageSettings::default().rules_for("gtk");
    let at = |hour, minute| {
        chrono::NaiveDate::from_ymd_opt(2026, 12, 12)
            .unwrap()
            .and_hms_opt(hour, minute, 0)
            .unwrap()
    };
    let closed = evaluate_publish_gates_at(
        "gtk",
        "GTK",
        &rules,
        &prep,
        &info,
        Some(true),
        false,
        at(11, 59),
    );
    let gate = closed
        .iter()
        .find(|gate| gate.gate == "G1 发布窗口")
        .expect("周六 11:59 必须出现发布窗口门禁");
    assert_eq!(gate.verdict, crate::gates::Verdict::Block);

    let open = evaluate_publish_gates_at(
        "gtk",
        "GTK",
        &rules,
        &prep,
        &info,
        Some(true),
        false,
        at(12, 0),
    );
    let open_gate = open
        .iter()
        .find(|gate| gate.gate == "G1 发布窗口")
        .expect("周六 12:00 应显示发布窗口门禁结论");
    assert_eq!(
        open_gate.verdict,
        crate::gates::Verdict::Pass,
        "{}",
        open_gate.message
    );
}

#[test]
fn tjupt_subtitle_dedupes_without_tail_and_full_duplicate() {
    let form = r#"<form>
<input type="text" name="small_descr">
<textarea name="descr"></textarea>
</form>"#;
    let cases = [
        // 没有 `|` 尾部：整段都是名称区，重复的中文名和英文名都要去掉。
        (
            "The Fall 2006 2160p WEB-DL H265 AAC-HHWEB",
            "◎译　　名　坠落 / The Fall",
            "坠落 / 魔幻旅程 / The Fall",
            "魔幻旅程",
        ),
        // 名称区全是主标题同名：不能把原文放回去，尾部保留。
        (
            "The Fall 2006 2160p WEB-DL H265 AAC-HHWEB",
            "◎译　　名　坠落 / The Fall",
            "坠落 / The Fall | 4K | 类型: 剧情",
            "4K | 类型: 剧情",
        ),
        // 数字片名：1917 不能被当成空标题，副标题里的 1917 要删掉。
        (
            "1917.2019.2160p.BluRay.x264-GRP",
            "◎译　　名　1917",
            "1917 / 一九一七 | 4K",
            "一九一七 | 4K",
        ),
        // 全角斜杠也当名称分隔符。
        (
            "The Fall 2006 2160p WEB-DL H265 AAC-HHWEB",
            "◎译　　名　坠落 / The Fall",
            "坠落／魔幻旅程／The Fall",
            "魔幻旅程",
        ),
    ];
    for (name, descr, subtitle, want) in cases {
        let info = ReleaseInfo {
            name: name.into(),
            subtitle: subtitle.into(),
            descr: descr.into(),
            mediainfo: String::new(),
            ..Default::default()
        };
        let (fields, _, _) = build_upload_fields_for_site(&info, form, &[], "tjupt");
        let got = fields
            .iter()
            .find(|(field, _)| field == "small_descr")
            .map(|(_, value)| value.as_str())
            .expect("small_descr");
        assert_eq!(got, want, "输入：{subtitle}");
    }
}

#[test]
fn tjupt_mediainfo_replaces_old_blocks_and_handles_html_images() {
    let form = r#"<form>
<input type="text" name="small_descr">
<textarea name="descr"></textarea>
</form>"#;
    let cases = [
        (
            "[quote]\nARDTU 自动发布\n[/quote]\n[quote][b]MediaInfo[/b]\n[code]old quote[/code][/quote]\n[mediainfo]old tag[/mediainfo]\n[img]https://img3.pixhost.to/images/1/poster.jpg[/img]\n[img]https://img3.pixhost.to/images/1/shot1.jpg[/img]",
            "[img",
            &["old quote", "old tag"][..],
        ),
        (
            "剧情介绍\n<img src=\"https://img3.pixhost.to/images/1/shot.jpg\">",
            "<img",
            &[][..],
        ),
        ("只有剧情，没有图片", "", &[][..]),
    ];
    for (descr, image_marker, old_texts) in cases {
        let info = ReleaseInfo {
            name: "The.Fall.2006.2160p.WEB-DL.H265.AAC-HHWEB".into(),
            subtitle: "坠落 / The Fall | 4K".into(),
            descr: descr.into(),
            mediainfo: "General\nWidth : 3840 pixels".into(),
            ..Default::default()
        };
        let (fields, _, _) = build_upload_fields_for_site(&info, form, &[], "tjupt");
        let got = fields
            .iter()
            .find(|(field, _)| field == "descr")
            .map(|(_, value)| value.as_str())
            .expect("descr");
        assert_eq!(got.matches("[mediainfo]").count(), 1, "{got}");
        for old in old_texts {
            assert!(!got.contains(old), "旧内容没清掉：{old}\n{got}");
        }
        if image_marker.is_empty() {
            assert!(got.trim_end().ends_with("[/mediainfo]"), "{got}");
        } else {
            let media_at = got.find("[mediainfo]").expect("mediainfo");
            let image_at = got.find(image_marker).expect("image");
            assert!(media_at < image_at, "{got}");
        }
    }
}

#[test]
fn category_rule_cname_reads_only_labeled_descr_line() {
    // 副标题只有英文时，简介也只能从 `◎译名` 行取，不能从引用块取。
    let fragment = r#"<form>
<input type="text" name="cname">
<input type="text" name="ename">
<input type="text" name="district">
</form>"#;
    let info = ReleaseInfo {
        name: "The.Fall.2006.2160p.WEB-DL.H265.AAC-HHWEB".into(),
        subtitle: "The Fall 2006 2160p WEB-DL H265 AAC-HHWEB".into(),
        descr: "[quote]\nARDTU工具自动发布，有错误请评论或举报。\n[/quote]\n◎译　　名　坠落 / The Fall\n◎产　　地　美国".into(),
        ..Default::default()
    };
    let mut fields = vec![("type".into(), "401".into())];
    let mut gaps = Vec::new();
    apply_category_rule_fields(&mut fields, &mut gaps, &info, fragment, &tjupt_movie_rule());
    assert!(gaps.is_empty(), "{gaps:?}");
    assert!(
        fields.contains(&("cname".into(), "坠落".into())),
        "{fields:?}"
    );
}

#[test]
fn category_rule_specificcat_uses_production_country_from_descr() {
    // 北洋园 652794 现场：源页没有“美剧/英剧”这类站点标签，只有
    // `◎产　　地　德国`；旧逻辑落兜底“其他”，管理员把 [其他] 改成 [德国]。
    let fragment = r#"<form>
<input type="text" name="cname">
<input type="text" name="ename">
<input type="text" name="specificcat">
</form>"#;
    let info = ReleaseInfo {
        name: "Generation.War.E01-E03+SP.2013.1080p.Blu-ray.x265.AC3￡cXcY@FRDS".into(),
        subtitle: "【我们的父辈/Generation War/我们的母亲，我们的父亲/战争的记忆】迷你剧 全三集/附：花絮两集 | 德语/国语 | 中德字幕/国配字幕/简中字幕 HEVC版本".into(),
        descr: "◎产　　地　德国\n◎上映日期　2013-03-17(德国)\n地区: EU/欧洲".into(),
        ..Default::default()
    };
    let mut fields = vec![("type".into(), "402".into())];
    let mut gaps = Vec::new();
    apply_category_rule_fields(
        &mut fields,
        &mut gaps,
        &info,
        fragment,
        &tjupt_series_rule(),
    );
    assert!(gaps.is_empty(), "{gaps:?}");
    assert!(fields.contains(&("cname".into(), "我们的父辈".into())));
    assert!(fields.contains(&("specificcat".into(), "德国".into())));
    assert!(!fields.contains(&("specificcat".into(), "其他".into())));
}

#[test]
fn category_rule_movie_district_uses_production_country_from_descr() {
    // 北洋园电影分类（401）的 `district` 是必填文本控件，页面只有快捷复选框；
    // 旧规则只覆盖剧集 402，电影会漏填。这里按 401 片段和真实简介核对。
    let fragment = r#"<form>
<input type="text" name="cname" required="required">
<input type="text" name="ename" required="required">
<input type="text" id="district" name="district" required="required">
</form>"#;
    let info = ReleaseInfo {
        name: "Generation.War.2013.1080p.BluRay.x265.AC3-GRP".into(),
        subtitle: "【我们的父辈/Generation War】".into(),
        descr: "◎产　　地　德国\n◎上映日期　2013-03-17(德国)".into(),
        ..Default::default()
    };
    let mut fields = vec![("type".into(), "401".into())];
    let mut gaps = Vec::new();
    apply_category_rule_fields(&mut fields, &mut gaps, &info, fragment, &tjupt_movie_rule());
    assert!(gaps.is_empty(), "{gaps:?}");
    assert!(fields.contains(&("cname".into(), "我们的父辈".into())));
    assert!(fields.contains(&("district".into(), "德国".into())));
}

#[test]
fn category_rule_movie_district_ignores_title_place_names() {
    // 片名《美国往事》不是产地；没有产地行时走兜底“其他”，不拿标题地名硬填。
    let fragment = r#"<form>
<input type="text" name="cname">
<input type="text" name="ename">
<input type="text" name="district">
</form>"#;
    let info = ReleaseInfo {
        name: "Once.Upon.a.Time.in.America.1984.1080p.BluRay.x264-GRP".into(),
        subtitle: "【美国往事】".into(),
        descr: "◎标　　签　犯罪 | 剧情".into(),
        ..Default::default()
    };
    let mut fields = vec![("type".into(), "401".into())];
    let mut gaps = Vec::new();
    apply_category_rule_fields(&mut fields, &mut gaps, &info, fragment, &tjupt_movie_rule());
    assert!(gaps.is_empty(), "{gaps:?}");
    assert!(fields.contains(&("district".into(), "其他".into())));
    assert!(!fields.contains(&("district".into(), "美国".into())));
}

#[test]
fn region_from_metadata_prefers_first_country_and_ignores_longer_words() {
    // 一行写多个国家时取最先出现的；别名按整词匹配，不能被 Ukraine/Korean 带偏。
    assert_eq!(region_from_metadata("◎产　　地　美国 / 德国"), Some("美国"));
    assert_eq!(region_from_metadata("地区: Ukraine"), None);
    assert_eq!(region_from_metadata("国家: South Korea"), Some("韩国"));
    assert_eq!(region_from_metadata("国家: United Kingdom"), Some("英国"));
    assert_eq!(region_from_metadata("国家: United States"), Some("美国"));
    assert_eq!(region_from_metadata("国家: New Zealand"), Some("新西兰"));
    assert_eq!(region_from_metadata("地区: Mainland China"), Some("大陆"));
    assert_eq!(region_from_metadata("地区: 中国大陆"), Some("大陆"));
    assert_eq!(region_from_metadata("地区: 中国香港"), Some("香港"));
}

#[test]
fn category_rule_specificcat_ignores_title_place_names() {
    // 片名里的“美国”不是产地；没有产地行时仍走兜底“其他”，不能把片名当地名。
    let fragment = r#"<form>
<input type="text" name="cname">
<input type="text" name="ename">
<input type="text" name="specificcat">
</form>"#;
    let info = ReleaseInfo {
        name: "Once.Upon.a.Time.in.America.1984.1080p.BluRay.x264-GRP".into(),
        subtitle: "【美国往事】".into(),
        descr: "◎标　　签　犯罪 | 剧情".into(),
        ..Default::default()
    };
    let mut fields = vec![("type".into(), "402".into())];
    let mut gaps = Vec::new();
    apply_category_rule_fields(
        &mut fields,
        &mut gaps,
        &info,
        fragment,
        &tjupt_series_rule(),
    );
    assert!(gaps.is_empty(), "{gaps:?}");
    assert!(fields.contains(&("specificcat".into(), "其他".into())));
}

#[test]
fn category_rule_no_chinese_name_goes_manual() {
    // 副标题/简介都抽不出中文 → 落人工，不发空 cname
    let fragment = r#"<form>
<input type="text" name="cname">
<input type="text" name="ename">
<select name="specificcat"><option>其他</option></select>
</form>"#;
    let info = ReleaseInfo {
        name: "Some English Title 2024 1080p WEB-DL x264".into(),
        subtitle: "Some English Subtitle".into(),
        descr: "IMDb: https://www.imdb.com/title/tt1/\nEnglish description".into(),
        ..Default::default()
    };
    let mut fields = vec![("type".into(), "402".into())];
    let mut gaps = Vec::new();
    apply_category_rule_fields(
        &mut fields,
        &mut gaps,
        &info,
        fragment,
        &tjupt_series_rule(),
    );
    assert!(
        gaps.iter()
            .any(|g| g.contains("cname") && g.contains("派生不出中文名")),
        "{gaps:?}"
    );
    assert!(fields.iter().all(|(n, _)| n != "cname"), "{fields:?}");
}

#[test]
fn category_rule_empty_english_name_goes_manual() {
    let fragment = r#"<form>
<input type="text" name="cname">
<input type="text" name="ename">
<select name="specificcat"><option>其他</option></select>
</form>"#;
    let info = ReleaseInfo {
        name: "".into(),
        subtitle: "【伪装者】国产剧".into(),
        descr: "大陆 谍战".into(),
        ..Default::default()
    };
    let mut fields = vec![("type".into(), "402".into())];
    let mut gaps = Vec::new();
    apply_category_rule_fields(
        &mut fields,
        &mut gaps,
        &info,
        fragment,
        &tjupt_series_rule(),
    );
    assert!(
        gaps.iter()
            .any(|g| g.contains("ename") && g.contains("英文名")),
        "{gaps:?}"
    );
    assert!(fields.iter().all(|(n, _)| n != "ename"), "{fields:?}");
}

#[test]
fn ubits_quality_fields_get_region_and_team_defaults() {
    let form = r#"<form action="takeupload.php" method="post">
<select name="source_sel[4]"><option value="0" selected>请选择一项</option><option value="1">中国大陆</option></select>
<select name="team_sel[4]"><option value="0" selected>请选择一项</option><option value="5">Other</option></select>
<select name="medium_sel[4]"><option value="4" selected>WEB-DL</option></select>
<input type="text" name="name" value="">
<textarea name="descr"></textarea>
</form>"#;
    let info = ReleaseInfo {
        name: "The Story Of Ming Lan 2018 WEB-DL 4k H265 60fps 10bit AAC-HDSWEB".into(),
        subtitle: "知否知否应是绿肥红瘦".into(),
        descr: "中国大陆 古装".into(),
        ..Default::default()
    };
    let (fields, _, _) = build_upload_fields_for_site(&info, form, &[], "ubits");
    assert!(fields.contains(&("source_sel[4]".into(), "1".into())));
    assert!(fields.contains(&("team_sel[4]".into(), "5".into())));
}

#[test]
fn region_metadata_beats_title_alias_and_rating_mentions() {
    // Armageddon 实测：别名“绝世天劫(港)”、分级“IIA(香港)”都在简介里，
    // 但“◎产 地 美国”才是产地；地区档不能被香港字样抢先。
    let form = r#"<form action="takeupload.php" method="post">
<select name="source_sel[4]"><option value="0" selected>请选择一项</option>
<option value="1">中国大陆</option><option value="2">中国香港</option>
<option value="3">中国台湾</option><option value="4">欧美</option>
<option value="5">日本</option><option value="6">韩国</option></select>
<input type="text" name="name" value="">
<textarea name="descr"></textarea>
</form>"#;
    let info = ReleaseInfo {
        name: "Armageddon 1998 1080p BluRay AVC DTS-HD MA 5.1-CMCT".into(),
        subtitle: "绝世天劫/世界末日(台)/绝世天劫(港)".into(),
        descr: "◎译　　名　世界末日/绝世天劫(港)\n◎产　　地　美国\n◎MPAA评级　IIA(香港)".into(),
        ..Default::default()
    };
    let (fields, _, _) = build_upload_fields_for_site(&info, form, &[], "ubits");
    assert!(
        fields.contains(&("source_sel[4]".into(), "4".into())),
        "美国片必须选欧美，不能选中国香港：{fields:?}"
    );
}

#[test]
fn luckpt_defaults_team_to_other_and_flags_missing_tags() {
    let form = r#"<form action="takeupload.php" method="post">
<select name="team_sel[4]"><option value="0" selected>请选择一项</option><option value="5">Other</option></select>
<input type="checkbox" name="tags[4][]" value="6"> 中字
<input type="text" name="name" value="">
<textarea name="descr"></textarea>
</form>"#;
    let info = ReleaseInfo {
        name: "Da-eum So-hee 2022 1080p Blu-ray AVC DTS-HD MA 5.1-Psaro".into(),
        subtitle: "下一个素熙".into(),
        descr: "韩语，法语字幕".into(),
        ..Default::default()
    };
    let (fields, _, mut notes) = build_upload_fields_for_site(&info, form, &[], "luckpt");
    assert!(fields.contains(&("team_sel[4]".into(), "5".into())));
    let plan = tags::plan_tags(form, "luckpt", &info);
    assert!(
        plan.picked.is_empty(),
        "没有中文字幕不能自动勾中字：{:?}",
        plan.picked
    );
    form::fill_luckpt_tag_note(form, &plan.picked, &mut notes);
    assert!(
        notes.iter().any(|n| n.contains("至少一个内容标签")),
        "{notes:?}"
    );
}

#[test]
fn audiences_uses_mediainfo_bbcode_tag() {
    let form = r#"<form action="takeupload.php" method="post">
<input type="text" name="name" value="">
<textarea name="descr"></textarea>
</form>"#;
    let info = ReleaseInfo {
        name: "Agatha Christies Poirot S01-S13 Collection 1080p Bluray x265 10bit MNHD-FRDS".into(),
        descr: "剧情简介".into(),
        mediainfo: "General\nFormat : AVC\nDuration : 1h".into(),
        ..Default::default()
    };
    let (fields, _, _) = build_upload_fields_for_site(&info, form, &[], "audiences");
    let descr = fields
        .iter()
        .find(|(name, _)| name == "descr")
        .map(|(_, value)| value)
        .unwrap();
    assert!(descr.contains("[mediainfo]General"), "{descr}");
    assert!(!descr.contains("[code]"), "{descr}");

    let (luckpt, _, _) = build_upload_fields_for_site(&info, form, &[], "luckpt");
    let luckpt_descr = luckpt
        .iter()
        .find(|(name, _)| name == "descr")
        .map(|(_, value)| value)
        .unwrap();
    assert!(luckpt_descr.contains("[code]General"), "{luckpt_descr}");
}

#[test]
fn lajidui_quality_fields_fill_region_container_and_team() {
    let form = r#"<form action="takeupload.php" method="post">
<select name="source_sel[4]"><option value="0" selected>请选择一项</option><option value="7">大陆</option></select>
<select name="processing_sel[4]"><option value="0" selected>请选择一项</option><option value="10">MKV</option><option value="11">MP4</option></select>
<select name="team_sel[4]"><option value="0" selected>请选择一项</option><option value="13">QHstudIo</option><option value="5">Other</option></select>
<input type="text" name="name" value="">
<textarea name="descr"></textarea>
</form>"#;
    let info = ReleaseInfo {
        name: "In the Name of People 2017 S01 2160p 60fps WEB-DL HEVC 10bit AAC-QHstudIo".into(),
        subtitle: "人民的名义 全55集".into(),
        descr: "中国大陆 2017".into(),
        mediainfo: "Complete name : K:\\Download\\E01.mp4\nFormat : MPEG-4".into(),
        ..Default::default()
    };
    let (fields, _, _) = build_upload_fields_for_site(&info, form, &[], "lajidui");
    assert!(fields.contains(&("source_sel[4]".into(), "7".into())));
    assert!(fields.contains(&("processing_sel[4]".into(), "11".into())));
    assert!(fields.contains(&("team_sel[4]".into(), "13".into())));
}

#[test]
fn lajidui_unknown_team_uses_other_and_mkv() {
    let form = r#"<form action="takeupload.php" method="post">
<select name="source_sel[4]"><option value="0" selected>请选择一项</option><option value="7">大陆</option></select>
<select name="processing_sel[4]"><option value="0" selected>请选择一项</option><option value="10">MKV</option><option value="11">MP4</option></select>
<select name="team_sel[4]"><option value="0" selected>请选择一项</option><option value="5">Other</option></select>
<input type="text" name="name" value="">
<textarea name="descr"></textarea>
</form>"#;
    let info = ReleaseInfo {
        name: "The Disguiser 1080p HDTV x264 AAC-JING".into(),
        subtitle: "伪装者".into(),
        descr: "中国大陆".into(),
        mediainfo: "Complete name : J:\\Download\\EP01.mkv\nFormat : Matroska".into(),
        ..Default::default()
    };
    let (fields, _, _) = build_upload_fields_for_site(&info, form, &[], "lajidui");
    assert!(fields.contains(&("processing_sel[4]".into(), "10".into())));
    assert!(fields.contains(&("team_sel[4]".into(), "5".into())));
}

#[test]
fn ptzone_adds_year_to_title_and_unknown_team_uses_other() {
    let form = r#"<form action="takeupload.php" method="post">
<select name="team_sel[4]"><option value="0" selected>请选择一项</option><option value="5">Other</option></select>
<input type="text" name="name" value="">
<textarea name="descr"></textarea>
</form>"#;
    let info = ReleaseInfo {
        name: "The Disguiser 1080p HDTV x264 AAC-JING".into(),
        subtitle: "国产剧--伪装者[无台标完整版 全41集1080P]".into(),
        descr: "◎出品时间  2015年1月\n◎首播日期  2015年8月31日".into(),
        mediainfo: "Complete name : J:\\Download\\EP01.mp4\nFormat : MPEG-4".into(),
        ..Default::default()
    };
    let (fields, _, _) = build_upload_fields_for_site(&info, form, &[], "ptzone");
    assert_eq!(
        fields
            .iter()
            .find(|(n, _)| n == "name")
            .map(|(_, v)| v.as_str()),
        Some("The Disguiser 2015 1080p HDTV x264 AAC-JING")
    );
    assert!(fields.contains(&("team_sel[4]".into(), "5".into())));
}

#[test]
fn qilin_adds_year_to_title() {
    let form = r#"<form action="takeupload.php" method="post">
<select name="processing_sel[4]"><option value="0" selected>请选择一项</option><option value="12">2026</option><option value="8">2016</option><option value="9">Earlier/更早</option></select>
<select name="team_sel[4]"><option value="0" selected>请选择一项</option><option value="5">Other</option></select>
<input type="text" name="name" value="">
<textarea name="descr"></textarea>
</form>"#;
    let info = ReleaseInfo {
        name: "The Disguiser 1080p HDTV x264 AAC-JING".into(),
        subtitle: "国产剧--伪装者[无台标完整版 全41集1080P]".into(),
        descr: "◎出品时间  2015年1月\n◎首播日期  2015年8月31日".into(),
        mediainfo: "Complete name : J:\\Download\\EP01.mp4\nFormat : MPEG-4".into(),
        ..Default::default()
    };
    let (fields, _, _) = build_upload_fields_for_site(&info, form, &[], "qilin");
    assert_eq!(
        fields
            .iter()
            .find(|(n, _)| n == "name")
            .map(|(_, v)| v.as_str()),
        Some("The Disguiser 2015 S01 1080p HDTV x264 AAC-JING")
    );
    assert!(fields.contains(&("processing_sel[4]".into(), "9".into())));
    assert!(fields.contains(&("team_sel[4]".into(), "5".into())));
}

#[test]
fn ptzone_keeps_title_without_a_year() {
    let form = r#"<form action="takeupload.php" method="post">
<select name="team_sel[4]"><option value="0" selected>请选择一项</option><option value="5">Other</option></select>
<input type="text" name="name" value="">
<textarea name="descr"></textarea>
</form>"#;
    let info = ReleaseInfo {
        name: "Unknown.Title.1080p.BluRay.x264-GRP".into(),
        descr: "没有发行年份的简介".into(),
        ..Default::default()
    };
    let (fields, _, _) = build_upload_fields_for_site(&info, form, &[], "ptzone");
    assert_eq!(
        fields
            .iter()
            .find(|(n, _)| n == "name")
            .map(|(_, v)| v.as_str()),
        Some("Unknown.Title.1080p.BluRay.x264-GRP")
    );
    assert!(fields.contains(&("team_sel[4]".into(), "5".into())));
}

#[test]
fn bracket_name_handles_multibyte_brackets() {
    assert_eq!(
        first_bracket_name("【大侦探波洛】国英双配"),
        Some("大侦探波洛".to_string())
    );
    // 常见源副标题把中文名/英文名/别名放在同一对括号里，只取第一段。
    assert_eq!(
        first_bracket_name("【我们的父辈/Generation War/战争的记忆】迷你剧"),
        Some("我们的父辈".to_string())
    );
    // 英文名排在前面时仍优先取含汉字的那一段，不把英文名当 cname。
    assert_eq!(
        first_bracket_name("【Liar Game/诈欺游戏】"),
        Some("诈欺游戏".to_string())
    );
    assert_eq!(first_bracket_name("no brackets"), None);
}

#[test]
fn alternate_titles_takes_chinese_then_english_alias() {
    // 豆瓣标准写法：标签中间夹全角空格，别名用 `/` 分隔；地区备注要去掉
    let descr = "◎译　　名　下一个素熙 / 阴影下的她(台) / Next Sohee / About Kim Sohee\n\
                 ◎片　　名　다음 소희\n";
    assert_eq!(
        alternate_titles(descr),
        vec!["下一个素熙".to_string(), "Next Sohee".to_string()]
    );

    // 第一个就是英文名时不重复查第二个英文别名
    assert_eq!(
        alternate_titles("◎又名　Next Sohee / About Kim Sohee\n"),
        vec!["Next Sohee".to_string()]
    );
    // 方括号包起来的别名也要能认，去掉括号和地区备注
    assert_eq!(
        alternate_titles("◎别名　【阴影下的她】(港) / Shadow Girl\n"),
        vec!["阴影下的她".to_string(), "Shadow Girl".to_string()]
    );
    // 没有译名行、只带链接或太短的名字都不拿去查
    assert!(alternate_titles("◎片　　名　Movie\n").is_empty());
    assert!(alternate_titles("◎译　　名　[url=http://x]某片[/url]\n").is_empty());
    assert!(alternate_titles("◎译　　名　短片\n").is_empty());
}

struct MockServer {
    base: String,
    requests: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl MockServer {
    fn start<F>(handler: F) -> Self
    where
        F: Fn(&str, &str) -> Vec<u8> + Send + Sync + 'static,
    {
        use std::io::Write as _;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        listener.set_nonblocking(true).unwrap();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&requests);
        let stop = Arc::new(AtomicBool::new(false));
        let running = Arc::clone(&stop);
        let worker = std::thread::spawn(move || {
            while !running.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        // Windows 上 accept 出来的 socket 可能继承监听端的非阻塞标志；
                        // 不关掉会在请求还没到时读成 WouldBlock，服务器直接丢连接，
                        // 客户端把明确的 403/404 误看成“发到一半断连”。
                        stream.set_nonblocking(false).unwrap();
                        stream
                            .set_read_timeout(Some(Duration::from_secs(5)))
                            .unwrap();
                        let Some((method, path)) = read_mock_request(&mut stream) else {
                            continue;
                        };
                        seen.lock().unwrap().push(format!("{method} {path}"));
                        let response = handler(&method, &path);
                        let _ = stream.write_all(&response);
                        let _ = stream.flush();
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            base,
            requests,
            stop,
            worker: Some(worker),
        }
    }

    fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }

    fn post_count(&self) -> usize {
        self.requests()
            .iter()
            .filter(|request| request.starts_with("POST "))
            .count()
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn read_mock_request(stream: &mut TcpStream) -> Option<(String, String)> {
    use std::io::{BufRead, BufReader, Read, Write};

    macro_rules! read_line {
        ($reader:expr, $buf:expr, $what:expr) => {
            match $reader.read_line(&mut $buf) {
                Ok(0) => {
                    eprintln!("mock 读取失败：{} 提前 EOF", $what);
                    return None;
                }
                Ok(_) => {}
                Err(error) => {
                    eprintln!("mock 读取失败：{}：{error}", $what);
                    return None;
                }
            }
        };
    }
    macro_rules! read_exact {
        ($reader:expr, $buf:expr, $what:expr) => {
            match $reader.read_exact(&mut $buf) {
                Ok(()) => {}
                Err(error) => {
                    eprintln!("mock 读取失败：{}：{error}", $what);
                    return None;
                }
            }
        };
    }

    let mut reader = match stream.try_clone() {
        Ok(stream) => BufReader::new(stream),
        Err(error) => {
            eprintln!("mock 读取失败：clone socket：{error}");
            return None;
        }
    };
    let mut request_line = String::new();
    read_line!(reader, request_line, "请求行");
    let mut parts = request_line.split_whitespace();
    let Some(method) = parts.next().map(str::to_string) else {
        eprintln!("mock 读取失败：请求行没有方法：{request_line:?}");
        return None;
    };
    let Some(path) = parts.next().map(str::to_string) else {
        eprintln!("mock 读取失败：请求行没有路径：{request_line:?}");
        return None;
    };
    let mut content_length = 0usize;
    let mut chunked = false;
    let mut expect_continue = false;
    loop {
        let mut line = String::new();
        read_line!(reader, line, "请求头");
        if line == "\r\n" || line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("content-length") {
                match value.trim().parse() {
                    Ok(length) => content_length = length,
                    Err(error) => {
                        eprintln!("mock 读取失败：Content-Length 解析：{error}");
                        return None;
                    }
                }
            }
            if name.eq_ignore_ascii_case("transfer-encoding")
                && value.to_ascii_lowercase().contains("chunked")
            {
                chunked = true;
            }
            if name.eq_ignore_ascii_case("expect")
                && value.to_ascii_lowercase().contains("100-continue")
            {
                expect_continue = true;
            }
        }
    }
    if expect_continue {
        stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").ok()?;
    }
    if chunked {
        // multipart 表单在部分 reqwest 版本里走 chunked；不读完就回包会被客户端
        // 看成“发到一半连接断开”，偶发把明确状态码误报成未确认。
        loop {
            let mut size_line = String::new();
            read_line!(reader, size_line, "chunk 长度行");
            let Some(size_hex) = size_line.trim().split(';').next() else {
                eprintln!("mock 读取失败：chunk 长度为空：{size_line:?}");
                return None;
            };
            let size = match usize::from_str_radix(size_hex.trim(), 16) {
                Ok(size) => size,
                Err(error) => {
                    eprintln!("mock 读取失败：chunk 长度 {size_hex:?}：{error}");
                    return None;
                }
            };
            if size == 0 {
                // 读完 trailer 段（通常只有一个空行）
                loop {
                    let mut trailer = String::new();
                    read_line!(reader, trailer, "chunk trailer");
                    if trailer == "\r\n" || trailer.is_empty() {
                        break;
                    }
                }
                break;
            }
            let mut chunk = vec![0u8; size];
            read_exact!(reader, chunk, "chunk 正文");
            let mut crlf = [0u8; 2];
            read_exact!(reader, crlf, "chunk 结尾 CRLF");
        }
    } else if content_length > 0 {
        let mut body = vec![0u8; content_length];
        read_exact!(reader, body, "Content-Length 正文");
    }
    Some((method, path))
}

fn raw_http_response(status: u16, body: &[u8]) -> Vec<u8> {
    let reason = match status {
        200 => "OK",
        302 => "Found",
        303 => "See Other",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        403 => "Forbidden",
        404 => "Not Found",
        500 => "Internal Server Error",
        _ => "Error",
    };
    format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes()
    .into_iter()
    .chain(body.iter().copied())
    .collect()
}

fn truncated_http_response(body: &str, declared_len: usize) -> Vec<u8> {
    truncated_http_response_with_status(200, body, declared_len)
}

fn truncated_http_response_with_status(status: u16, body: &str, declared_len: usize) -> Vec<u8> {
    let reason = match status {
        403 => "Forbidden",
        404 => "Not Found",
        _ => "Error",
    };
    format!("HTTP/1.1 {status} {reason}\r\nContent-Length: {declared_len}\r\nConnection: close\r\n\r\n{body}")
        .into_bytes()
}

fn redirect_http_response(status: u16, location: &str) -> Vec<u8> {
    let reason = match status {
        302 => "Found",
        303 => "See Other",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        _ => "Error",
    };
    format!(
        "HTTP/1.1 {status} {reason}\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    )
    .into_bytes()
}

fn test_config() -> Config {
    Config {
        config_path: std::path::PathBuf::from("boxsend.json"),
        data_dir: None,
        downloader: crate::config::DownloaderSettings {
            url: "http://127.0.0.1".into(),
            username: String::new(),
            password: String::new(),
            save_path: None,
            category: None,
            default_up_limit: 0,
            site_up_limits: std::collections::HashMap::new(),
        },
        sites: Vec::new(),
        coverage: crate::config::CoverageSettings::default(),
        user_agent: "test".into(),
        cookies: std::collections::HashMap::new(),
        cookie_cloud: None,
        skipped_sites: Vec::new(),
    }
}

fn mock_prepared_upload(base: &str) -> PreparedUpload {
    PreparedUpload {
        action: format!("{base}/takeupload.php"),
        form_url: format!("{base}/upload.php"),
        fields: Vec::new(),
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

#[test]
fn official_preview_candidate_blocks_before_takeupload() {
    let server = MockServer::start(|method, path| {
        match (method, path) {
        ("POST", "/upload_preview.php") => raw_http_response(
            200,
            r#"{"ok":true,"checks":[{"level":"info","text":"按当前规则，这个种子会进入候选区等待审核"}]}"#
                .as_bytes(),
        ),
        ("POST", "/takeupload.php") => raw_http_response(200, b"posted"),
        _ => raw_http_response(404, b"not found"),
    }
    });
    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let mut prep = mock_prepared_upload(&server.base);
    prep.form_html = r#"<script src="js/upload-preview.js"></script>
<button class="upload-preview-trigger">预览效果</button>"#
        .into();

    let error = submit_upload(&target, &prep, b"torrent", "x.torrent", None)
        .expect_err("候选区预览必须在正式提交前拦住");
    let message = format!("{error:#}");
    assert!(message.contains("候选区"), "{message}");
    assert_eq!(
        server.post_count(),
        1,
        "只允许 POST 预览端点，不能提交正式种子"
    );
    assert!(
        server.requests()[0].contains("POST /upload_preview.php"),
        "{:?}",
        server.requests()
    );
}

#[test]
fn candidate_prepare_uses_tjupt_isoffer_page() {
    let server = MockServer::start(|method, path| {
        match (method, path) {
        ("GET", "/upload.php?isoffer=1") => raw_http_response(
            200,
            r#"<html><body><h1>添加候选</h1><form method="post" action="takeupload.php?isoffer=1" enctype="multipart/form-data"><input type="file" name="file"><textarea name="descr"></textarea></form></body></html>"#
                .as_bytes(),
        ),
        _ => raw_http_response(404, b"not found"),
    }
    });
    let target = crate::sites::nexusphp::NexusPhp::new(
        "tjupt",
        "北洋园",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let info = ReleaseInfo {
        name: "The Fall 2006".into(),
        descr: "简介".into(),
        ..Default::default()
    };

    let prep = prepare_upload_candidate_with_config(&test_config(), &target, &info)
        .expect("应抓到 isoffer=1 候选表单");

    assert!(
        prep.form_url.contains("upload.php?isoffer=1"),
        "{}",
        prep.form_url
    );
    assert!(
        prep.action.contains("takeupload.php?isoffer=1"),
        "{}",
        prep.action
    );
    assert!(prep.form_html.contains("<h1>添加候选</h1>"));
}

#[test]
fn candidate_submit_requires_waitcheck_checkbox() {
    let server = MockServer::start(|_, _| raw_http_response(200, b"posted"));
    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let prep = mock_prepared_upload(&server.base);

    let error = submit_upload_candidate_with_config(
        &test_config(),
        &target,
        &prep,
        b"torrent",
        "x.torrent",
        None,
    )
    .expect_err("没有 waitcheck 复选框不能走候选提交");
    assert!(format!("{error:#}").contains("waitcheck"), "{error:#}");
    assert_eq!(server.post_count(), 0, "缺候选复选框时不能发任何 POST");
}

#[test]
fn candidate_submit_accepts_tjupt_isoffer_form_without_waitcheck() {
    // tjupt 的候选入口是单独页面 `upload.php?isoffer=1`，提交地址本身带
    // `isoffer=1`，没有 waitcheck 复选框；不能按 audiences 的复选框规则拒绝。
    let server = MockServer::start(|method, path| match (method, path) {
        ("POST", "/takeupload.php?isoffer=1") => {
            redirect_http_response(303, "/details.php?id=654512&uploaded=1")
        }
        ("GET", "/details.php?id=654512&uploaded=1") => raw_http_response(
            200,
            "<html><body><h1 class=\"pagetitle\"><span>@待审核</span>-[美国][坠落]</h1>\
             <table><tr><td class=\"rowfollow\"><br />候选提示：<br />\
             发布者在当前分类下已发布的现存种子不足3个</td></tr></table></body></html>"
                .as_bytes(),
        ),
        _ => raw_http_response(404, b"not found"),
    });
    let target = crate::sites::nexusphp::NexusPhp::new(
        "tjupt",
        "北洋园",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let mut prep = mock_prepared_upload(&server.base);
    prep.form_url = format!("{}/upload.php?isoffer=1", server.base);
    prep.action = format!("{}/takeupload.php?isoffer=1", server.base);
    prep.form_html = r#"<html><body><h1>添加候选</h1><form method="post" action="takeupload.php?isoffer=1" enctype="multipart/form-data"><input type="file" name="file"><textarea name="descr"></textarea></form></body></html>"#.into();

    let up = submit_upload_candidate_with_config(
        &test_config(),
        &target,
        &prep,
        b"torrent",
        "x.torrent",
        None,
    )
    .expect("isoffer=1 候选表单必须能提交");

    assert!(up.candidate, "必须标记为候选提交：{up:?}");
    assert!(!up.duplicate && !up.uncertain, "{up:?}");
    assert_eq!(
        up.detail_url.as_deref(),
        Some(format!("{}/details.php?id=654512&uploaded=1", server.base).as_str())
    );
    assert!(
        server
            .requests()
            .iter()
            .any(|r| r.contains("POST /takeupload.php?isoffer=1")),
        "{:?}",
        server.requests()
    );
}

#[test]
fn candidate_submit_recognizes_offers_redirect() {
    let server = MockServer::start(|method, path| match (method, path) {
        ("POST", "/takeupload.php") => redirect_http_response(303, "/offers.php?id=77"),
        ("GET", "/offers.php?id=77") => raw_http_response(200, b"<html>candidate</html>"),
        _ => raw_http_response(404, b"not found"),
    });
    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let mut prep = mock_prepared_upload(&server.base);
    prep.form_html =
        r#"<form id="compose"><input type="checkbox" name="waitcheck" value="1"></form>"#.into();

    let up = submit_upload_candidate_with_config(
        &test_config(),
        &target,
        &prep,
        b"torrent",
        "x.torrent",
        None,
    )
    .expect("跳候选页必须算候选已提交");

    assert!(up.candidate, "必须标记为候选提交：{up:?}");
    assert!(!up.duplicate && !up.uncertain, "{up:?}");
    assert_eq!(
        up.detail_url.as_deref(),
        Some(format!("{}/offers.php?id=77", server.base).as_str())
    );
    assert!(up.message.contains("候选已提交"), "{}", up.message);
    assert!(up.message.contains("不是正式发布"), "{}", up.message);
}

#[test]
fn candidate_submit_qingwa_offers_form_posts_urlencoded_fields() {
    let server = MockServer::start(|method, path| match (method, path) {
        ("POST", "/offers.php?new_offer=1") => redirect_http_response(302, "/offers.php?id=88"),
        ("GET", "/offers.php?id=88") => raw_http_response(
            200,
            b"<html><body><a href=\"offers.php?id=88\">Poirot</a></body></html>",
        ),
        _ => raw_http_response(404, b"not found"),
    });
    let target = crate::sites::nexusphp::NexusPhp::new(
        "qingwa",
        "青蛙",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let mut prep = mock_prepared_upload(&server.base);
    prep.form_url = format!("{}/offers.php?add_offer=1", server.base);
    prep.action = format!("{}/offers.php?new_offer=1", server.base);
    prep.form_html = r#"<form id="compose" action="?new_offer=1" name="compose" method="post"><select name="type"><option value="401">电影</option></select><input name="name"><input name="picture"><textarea name="body"></textarea></form>"#.into();
    prep.fields = vec![
        ("type".into(), "401".into()),
        ("name".into(), "Poirot 1989 1080p BluRay x265".into()),
        (
            "descr".into(),
            "[img]https://img3.pixhost.to/images/1/poster.jpg[/img]\n简介正文".into(),
        ),
    ];

    let up = submit_upload_candidate_with_config(
        &test_config(),
        &target,
        &prep,
        b"torrent",
        "x.torrent",
        None,
    )
    .expect("青蛙 offers 表单必须能提交候选");
    assert!(up.candidate, "必须标记为候选提交：{up:?}");
    assert!(!up.duplicate && !up.uncertain, "{up:?}");
    assert_eq!(
        up.detail_url.as_deref(),
        Some(format!("{}/offers.php?id=88", server.base).as_str())
    );
    assert!(
        server
            .requests()
            .iter()
            .any(|r| r == "POST /offers.php?new_offer=1"),
        "{:?}",
        server.requests()
    );
}

#[test]
fn candidate_submit_qingwa_offers_form_still_on_form_is_unconfirmed() {
    // 提交后仍停在 add_offer 表单页：不能因为 URL 里带 offers.php 就误报候选成功。
    let server = MockServer::start(|_, _| {
        raw_http_response(
            200,
            b"<html><body><h2>\xe6\xb7\xbb\xe5\x8a\xa0\xe5\x80\x99\xe9\x80\x89</h2><form id=\"compose\" action=\"?new_offer=1\" name=\"compose\" method=\"post\"><textarea name=\"body\"></textarea></form></body></html>",
        )
    });
    let target = crate::sites::nexusphp::NexusPhp::new(
        "qingwa",
        "青蛙",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let mut prep = mock_prepared_upload(&server.base);
    prep.form_url = format!("{}/offers.php?add_offer=1", server.base);
    prep.action = format!("{}/offers.php?new_offer=1", server.base);
    prep.fields = vec![
        ("type".into(), "401".into()),
        ("name".into(), "Poirot".into()),
        ("descr".into(), "简介正文".into()),
    ];

    let up = submit_upload_candidate_with_config(
        &test_config(),
        &target,
        &prep,
        b"torrent",
        "x.torrent",
        None,
    )
    .expect("仍停在候选表单页应返回未确认");
    assert!(up.candidate, "{up:?}");
    assert!(up.uncertain, "不能把仍停在表单页当成候选已提交：{up:?}");
    assert!(up.detail_url.is_none(), "{up:?}");
}

#[test]
fn candidate_submit_qingwa_offers_form_finds_new_offer_in_list_after_form_response() {
    // 青蛙实际回包仍停在 new_offer=1 且不带候选页跳转；只读查候选列表，找到同标题条目才能算成功。
    let server = MockServer::start(|method, path| {
        if method == "GET" && path.starts_with("/offers.php") {
            raw_http_response(
                200,
                br#"<html><body><a href="?id=1119&amp;off_details=1" title="Poirot 1989 1080p BluRay x265">Poirot</a></body></html>"#,
            )
        } else {
            raw_http_response(
                200,
                b"<html><body><h2>\xe6\xb7\xbb\xe5\x8a\xa0\xe5\x80\x99\xe9\x80\x89</h2><form id=\"compose\" action=\"?new_offer=1\" name=\"compose\" method=\"post\"><textarea name=\"body\"></textarea></form></body></html>",
            )
        }
    });
    let target = crate::sites::nexusphp::NexusPhp::new(
        "qingwa",
        "青蛙",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let mut prep = mock_prepared_upload(&server.base);
    prep.form_url = format!("{}/offers.php?add_offer=1", server.base);
    prep.action = format!("{}/offers.php?new_offer=1", server.base);
    prep.fields = vec![
        ("type".into(), "401".into()),
        ("name".into(), "Poirot 1989 1080p BluRay x265".into()),
        ("descr".into(), "简介正文".into()),
    ];

    let up = submit_upload_candidate_with_config(
        &test_config(),
        &target,
        &prep,
        b"torrent",
        "x.torrent",
        None,
    )
    .expect("候选列表回查到同标题条目应算候选成功");
    assert!(up.candidate, "{up:?}");
    assert!(!up.uncertain, "{up:?}");
    assert_eq!(
        up.detail_url.as_deref(),
        Some(format!("{}/offers.php?id=1119&off_details=1", server.base).as_str())
    );
    assert!(
        server.requests().iter().any(|r| r == "GET /offers.php"),
        "{:?}",
        server.requests()
    );
}

#[test]
fn release_year_ignores_digits_inside_poster_url() {
    let info = ReleaseInfo {
        name: "Agatha Christies Poirot S01-S13 Collection Bluray 1080p x265 10bit MNHD-FRDS".into(),
        descr: "[img]https://img3.doubanio.com/view/photo/l_ratio_poster/public/p1957898530.jpg[/img]\n◎年　　代　1989".into(),
        ..Default::default()
    };
    assert_eq!(extract_year("p1957898530.jpg"), None);
    assert_eq!(release_year(&info), Some(1989));
}

#[test]
fn qingwa_offers_refresh_uses_final_descr_and_picture_after_rules() {
    let mut prep = mock_prepared_upload("https://qingwapt.com");
    prep.form_url = "https://qingwapt.com/offers.php?add_offer=1".into();
    prep.action = "https://qingwapt.com/offers.php?new_offer=1".into();
    prep.fields = vec![
        ("type".into(), "402".into()),
        ("name".into(), "Poirot 1989 1080p BluRay x265".into()),
        (
            "descr".into(),
            "[img]https://img3.pixhost.to/images/1/final-poster.jpg[/img]\n最终正文".into(),
        ),
        ("body".into(), "<p>旧的 HTML 简介</p>".into()),
        (
            "picture".into(),
            "https://img3.doubanio.com/old-poster.jpg".into(),
        ),
    ];
    upload::refresh_offers_form_fields(&mut prep);
    assert_eq!(
        field_lookup(&prep.fields, "body"),
        Some("[img]https://img3.pixhost.to/images/1/final-poster.jpg[/img]\n最终正文")
    );
    assert_eq!(
        field_lookup(&prep.fields, "picture"),
        Some("https://img3.pixhost.to/images/1/final-poster.jpg")
    );
}

#[test]
fn qingwa_offers_candidate_preflight_does_not_require_mediainfo_or_bdinfo() {
    let mut info = ReleaseInfo {
        name: "Poirot 1989 1080p BluRay x265 10bit".into(),
        descr: "IMDb: https://www.imdb.com/title/tt0094525/".into(),
        ..Default::default()
    };
    let pf = preflight_with_candidate(
        &mut info,
        &crate::gates::SiteRules::default(),
        "qingwa",
        true,
    );
    assert!(pf.errors.is_empty(), "{:?}", pf.errors);
    assert!(
        pf.warnings.iter().any(|w| w.contains("青蛙候选表")),
        "{:?}",
        pf.warnings
    );
    // 重编码 BluRay x265 不是原盘/Remux，不再按 BDInfo 硬拦。
    assert!(!is_bluray_release(&info.name));
    let pf_direct = preflight(&mut info, &crate::gates::SiteRules::default(), "qingwa");
    assert!(
        !pf_direct.errors.iter().any(|e| e.contains("必须填 BDInfo")),
        "{:?}",
        pf_direct.errors
    );
}

#[test]
fn qingwa_offers_candidate_gates_skip_mediainfo_field_requirement() {
    let mut prep = mock_prepared_upload("https://qingwapt.com");
    prep.form_url = "https://qingwapt.com/offers.php?add_offer=1".into();
    prep.action = "https://qingwapt.com/offers.php?new_offer=1".into();
    prep.form_html = r#"<form id="compose" action="?new_offer=1" name="compose" method="post"><select name="type"><option value="402">剧集</option></select><input name="name"><input name="picture"><textarea name="body"></textarea></form>"#.into();
    prep.fields = vec![
        ("type".into(), "402".into()),
        (
            "name".into(),
            "Agatha Christies Poirot S01-S13 Collection 1957 1080p BluRay x265 10bit MNHD-FRDS"
                .into(),
        ),
        (
            "descr".into(),
            "IMDb: https://www.imdb.com/title/tt0094525/".into(),
        ),
    ];
    let info = ReleaseInfo {
        name: "Agatha Christies Poirot S01-S13 Collection 1957 1080p BluRay x265 10bit MNHD-FRDS"
            .into(),
        descr: "IMDb: https://www.imdb.com/title/tt0094525/".into(),
        imdb: Some("tt0094525".into()),
        ..Default::default()
    };
    let gates = evaluate_publish_gates_at(
        "qingwa",
        "青蛙",
        &crate::gates::SiteRules::default(),
        &prep,
        &info,
        None,
        true,
        crate::gates::beijing_now(),
    );
    let blocked: Vec<_> = gates
        .iter()
        .filter(|g| g.verdict == crate::gates::Verdict::Block)
        .map(|g| format!("{}：{}", g.gate, g.message))
        .collect();
    assert!(blocked.is_empty(), "候选门禁不应被技术栏卡住：{blocked:?}");
}

#[test]
fn candidate_submit_recognizes_candidate_notice_page() {
    let body = "<html><body>种子已提交，正在候选区等待审核</body></html>";
    let server = MockServer::start(move |_, _| raw_http_response(200, body.as_bytes()));
    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let mut prep = mock_prepared_upload(&server.base);
    prep.form_html =
        r#"<form id="compose"><input type="checkbox" name="waitcheck" value="1"></form>"#.into();

    let up = submit_upload_candidate_with_config(
        &test_config(),
        &target,
        &prep,
        b"torrent",
        "x.torrent",
        None,
    )
    .expect("候选提示页必须算候选已提交");

    assert!(up.candidate, "必须标记为候选提交：{up:?}");
    assert!(up.message.contains("回包提示候选区"), "{}", up.message);
    assert!(up.detail_url.is_none(), "没有候选链接就不要编地址");
}

#[test]
fn candidate_submit_recognizes_candidate_detail_page() {
    // audiences 实测：候选提交最终跳 details.php?id=…&uploaded=1，
    // 页面上写“候选种子 / 种子状态为候选”，不能因为 URL 是详情页就当正式发布。
    let server = MockServer::start(|method, path| match (method, path) {
        ("POST", "/takeupload.php") => {
            redirect_http_response(303, "/details.php?id=753959&uploaded=1")
        }
        ("GET", "/details.php?id=753959&uploaded=1") => raw_http_response(
            200,
            "<html><body><td class=\"rowhead\">候选种子</td>\
             <font>种子状态为候选</font></body></html>"
                .as_bytes(),
        ),
        _ => raw_http_response(404, b"not found"),
    });
    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let mut prep = mock_prepared_upload(&server.base);
    prep.form_html =
        r#"<form id="compose"><input type="checkbox" name="waitcheck" value="1"></form>"#.into();

    let up = submit_upload_candidate_with_config(
        &test_config(),
        &target,
        &prep,
        b"torrent",
        "x.torrent",
        None,
    )
    .expect("候选详情页必须算候选已提交");

    assert!(up.candidate, "必须标记为候选提交：{up:?}");
    assert!(up.message.contains("详情页标候选种子"), "{}", up.message);
    assert!(
        up.detail_url
            .as_deref()
            .unwrap_or_default()
            .contains("details.php?id=753959"),
        "{up:?}"
    );
}

#[test]
fn normal_submit_auto_candidate_is_not_treated_as_published() {
    // ubits 这类站按候选积分自动把普通提交放进候选区，上传页不要求 waitcheck；
    // 没走 --candidate 也必须认候选详情页，不能下载挂 qB 当正式发布。
    let server = MockServer::start(|method, path| match (method, path) {
        ("POST", "/takeupload.php") => {
            redirect_http_response(303, "/details.php?id=888001&uploaded=1")
        }
        ("GET", "/details.php?id=888001&uploaded=1") => raw_http_response(
            200,
            "<html><body><td class=\"rowhead\">候选种子</td>\
             <font>种子状态为候选</font></body></html>"
                .as_bytes(),
        ),
        _ => raw_http_response(404, b"not found"),
    });
    let target = crate::sites::nexusphp::NexusPhp::new(
        "ubits",
        "UBits",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let prep = mock_prepared_upload(&server.base);

    let up = submit_upload_with_config(
        &test_config(),
        &target,
        &prep,
        b"torrent",
        "x.torrent",
        None,
    )
    .expect("普通提交遇到站点自动候选也必须返回结果");

    assert!(up.candidate, "自动候选必须标记 candidate：{up:?}");
    assert!(!up.duplicate && !up.uncertain, "{up:?}");
    assert_eq!(
        up.detail_url.as_deref(),
        Some(format!("{}/details.php?id=888001&uploaded=1", server.base).as_str())
    );
    assert!(up.message.contains("候选区"), "{}", up.message);
    assert!(up.message.contains("不是正式发布"), "{}", up.message);
}

#[test]
fn official_preview_error_blocks_before_takeupload() {
    let server = MockServer::start(|method, path| match (method, path) {
        ("POST", "/upload_preview.php") => raw_http_response(
            200,
            r#"{"ok":true,"checks":[{"level":"error","text":"简介缺少完整的 Mediainfo"}]}"#
                .as_bytes(),
        ),
        ("POST", "/takeupload.php") => raw_http_response(200, b"posted"),
        _ => raw_http_response(404, b"not found"),
    });
    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let mut prep = mock_prepared_upload(&server.base);
    prep.form_html = r#"<script src="js/upload-preview.js"></script>"#.into();

    let error = submit_upload(&target, &prep, b"torrent", "x.torrent", None)
        .expect_err("预览 error 必须在正式提交前拦住");
    assert!(format!("{error:#}").contains("官方预览报错"), "{error:#}");
    assert_eq!(server.post_count(), 1, "只允许 POST 预览端点");
}

#[test]
fn official_preview_service_failure_continues_to_takeupload() {
    let server = MockServer::start(|method, path| match (method, path) {
        ("POST", "/upload_preview.php") => raw_http_response(
            200,
            r#"{"ok":false,"message":"预览服务暂不可用"}"#.as_bytes(),
        ),
        ("POST", "/takeupload.php") => raw_http_response(200, b"posted"),
        _ => raw_http_response(404, b"not found"),
    });
    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let mut prep = mock_prepared_upload(&server.base);
    prep.form_html = r#"<script src="js/upload-preview.js"></script>"#.into();

    let result = submit_upload(&target, &prep, b"torrent", "x.torrent", None)
        .expect("预览服务自身失败不能挡住发布");
    assert!(result.uncertain, "未识别的 takeupload 回包应保持未确认");
    assert_eq!(server.post_count(), 2, "预览失败后仍应提交正式种子");
    assert!(
        server
            .requests()
            .iter()
            .any(|request| request.contains("POST /takeupload.php")),
        "{:?}",
        server.requests()
    );
}

#[test]
fn publish_gates_block_low_image_floor_on_final_fields() {
    let info = drill_release();
    let rules = crate::config::CoverageSettings::default().rules_for("qilin");
    let mut prep = mock_prepared_upload("https://target.example");
    prep.fields = vec![
        ("name".into(), info.name.clone()),
        (
            "descr".into(),
            "[img]https://img.example/only.jpg[/img]".into(),
        ),
        ("technical_info".into(), info.mediainfo.clone()),
    ];

    let blocked = evaluate_publish_gates("qilin", "麒麟", &rules, &prep, &info, None, false);
    let image_gate = blocked
        .iter()
        .find(|gate| gate.gate == "G3 简介图片")
        .expect("麒麟必须执行最低图数门禁");
    assert_eq!(image_gate.verdict, crate::gates::Verdict::Block);

    prep.fields[1].1 = format!("{}[img]https://img.example/only.jpg[/img]", info.descr);
    let allowed = evaluate_publish_gates("qilin", "麒麟", &rules, &prep, &info, None, false);
    let image_gate = allowed
        .iter()
        .find(|gate| gate.gate == "G3 简介图片")
        .expect("最低图数门禁必须存在");
    assert_eq!(image_gate.verdict, crate::gates::Verdict::Pass);
}

#[test]
fn chinese_subs_detection() {
    let mut info = ReleaseInfo {
        name: "Show.S01.1080p".into(),
        ..Default::default()
    };
    assert!(!info.has_chinese_subs());
    info.subtitle = "内封简体中文".into();
    assert!(info.has_chinese_subs());
}

#[test]
fn mediainfo_block_detection() {
    let good = "Unique ID : 1\nFormat : AVC\nBit rate : 3500\nWidth : 1920\nHeight : 1080";
    assert!(is_mediainfo_block(good));
    assert!(!is_mediainfo_block(
        "随便一段话\n第二行\n第三行\n第四行\n第五行"
    ));
}

#[test]
fn doubaninfo_summary_reads_only_success_payloads() {
    assert_eq!(
        doubaninfo_summary_from_json(r#"{"success":true,"summary":"  一段剧情。  "}"#),
        Some("一段剧情。".to_string())
    );
    assert_eq!(
        doubaninfo_summary_from_json(r#"{"success":false,"summary":"不该用"}"#),
        None
    );
    assert_eq!(doubaninfo_summary_from_json(r#"{"success":true}"#), None);
    assert_eq!(
        doubaninfo_summary_from_json(r#"{"success":true,"plot":"  IMDb plot.  "}"#),
        Some("IMDb plot.".to_string())
    );
    assert_eq!(doubaninfo_summary_from_json("not json"), None);
}

#[test]
fn doubaninfo_summary_reads_bbcode_plot_until_next_section() {
    let text = "◎片　　名　Movie\n\n◎简　　介\n\n　　第一段剧情。\n　　第二段剧情。\n\n◎获奖情况\n\n不该带进来。\n";
    assert_eq!(
        doubaninfo_summary_from_bbcode(text),
        Some("第一段剧情。\n第二段剧情。".to_string())
    );
    assert_eq!(doubaninfo_summary_from_bbcode("◎片　　名　Movie"), None);
    let imdb = "◎ Original Title:　Movie\n\n◎ Description　\n\n　　An English plot.\n\n◎ Actors:　Someone\n";
    assert_eq!(
        doubaninfo_summary_from_bbcode(imdb),
        Some("An English plot.".to_string())
    );
}

#[test]
fn plot_summary_is_inserted_before_screenshot_section() {
    let mut descr =
        "◎片　　名　Movie\n\n【截图】\n[img]https://img.example/a.jpg[/img]".to_string();
    insert_plot_summary(&mut descr, "一段剧情。");
    assert!(
        descr.starts_with("◎片　　名　Movie\n\n一段剧情。\n\n【截图】"),
        "{descr}"
    );
    let order = vec!["【简介】".to_string(), "【截图】".to_string()];
    assert!(descr_plain_text(&descr, &order).contains("一段剧情。"));
    assert!(!descr_plain_text(&descr, &order).contains("【截图】"));
}

#[test]
fn descr_has_plot_ignores_technical_fields_and_short_text() {
    let technical =
        "◎片　　名　Movie\n◎年　　代　2025\n\nGeneral\nFormat : Matroska\nFile size : 8 GiB\n";
    assert!(!descr_has_plot(technical));
    assert!(!descr_has_plot("◎简　　介\n\n很短的一句话。"));
    let plot = "一名侦探在雨夜接到委托，沿着旧城区的线索追查失踪的胶片。\
                他发现每个证人都隐瞒了同一段往事，最后在废弃影院里找到真相。";
    assert!(descr_has_plot(plot));
}

#[test]
fn ensure_plot_uses_free_web_endpoint_without_key() {
    let server = MockServer::start(|_, _| {
        raw_http_response(
            200,
            "◎片　　名　Movie\n\n◎简　　介\n\n　　一名侦探在雨夜追查失踪胶片，最后在废弃影院找到真相。\n\n◎获奖情况\n\n不该带进来。\n"
                .as_bytes(),
        )
    });
    let dir = std::env::temp_dir().join(format!("bsend-doubaninfo-web-{}", now_unix()));
    std::fs::create_dir_all(&dir).unwrap();
    let cfg_path = dir.join("boxsend.json");
    std::fs::write(
        &cfg_path,
        format!(
            r#"{{
              "dataDir": "{}",
              "sourceSites": [
                {{"id": "mock", "name": "Mock", "url": "http://x/", "framework": "NexusPHP", "enabled": true}}
              ],
              "downloader": {{"url": "http://x"}},
              "assist": {{"doubaninfoApi": "{}/api.php"}}
            }}"#,
            dir.display().to_string().replace('\\', "/"),
            server.base
        ),
    )
    .unwrap();
    let cfg = Config::load(&cfg_path).unwrap();
    assert!(cfg.coverage.doubaninfo_key.is_none());
    let mut info = ReleaseInfo {
        descr: "◎片　　名　Movie\n\nGeneral\nFormat : Matroska\n".into(),
        douban: Some("30433456".into()),
        ..ReleaseInfo::default()
    };
    ensure_plot(&cfg, &mut info, &mut |_| {});
    assert!(
        info.descr.contains("一名侦探在雨夜追查失踪胶片"),
        "{}",
        info.descr
    );
    assert!(!info.descr.contains("不该带进来"), "{}", info.descr);
    let requests = server.requests();
    assert!(
        requests
            .iter()
            .any(|request| request.starts_with("POST /api.php")),
        "{requests:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ensure_plot_appends_doubaninfo_summary_only_when_missing() {
    let server = MockServer::start(|_, _| {
        raw_http_response(
            200,
            r#"{"success":true,"summary":"一名侦探在雨夜追查失踪胶片，最后在废弃影院找到真相。"}"#
                .as_bytes(),
        )
    });
    let dir = std::env::temp_dir().join(format!("bsend-doubaninfo-{}", now_unix()));
    std::fs::create_dir_all(&dir).unwrap();
    let cfg_path = dir.join("boxsend.json");
    std::fs::write(
        &cfg_path,
        format!(
            r#"{{
              "dataDir": "{}",
              "sourceSites": [
                {{"id": "mock", "name": "Mock", "url": "http://x/", "framework": "NexusPHP", "enabled": true}}
              ],
              "downloader": {{"url": "http://x"}},
              "assist": {{"doubaninfoKey": "test-key", "doubaninfoApi": "{1}/web", "doubaninfoJsonApi": "{1}/api"}}
            }}"#,
            dir.display().to_string().replace('\\', "/"),
            server.base
        ),
    )
    .unwrap();
    let cfg = Config::load(&cfg_path).unwrap();
    let mut info = ReleaseInfo {
        descr: "◎片　　名　Movie\n\nGeneral\nFormat : Matroska\n".into(),
        douban: Some("30433456".into()),
        ..ReleaseInfo::default()
    };
    let mut logs = Vec::new();
    ensure_plot(&cfg, &mut info, &mut |line| logs.push(line.to_string()));
    assert!(info.descr.contains("废弃影院"), "{}", info.descr);
    assert!(
        logs.iter().any(|line| line.contains("已补一段")),
        "{logs:?}"
    );
    let requests = server.requests();
    assert_eq!(requests.len(), 1, "{requests:?}");
    assert_eq!(requests[0], "GET /api?url=30433456", "{requests:?}");
    assert!(
        !requests[0].contains("key="),
        "Key 不能拼进 URL：{requests:?}"
    );
    assert!(requests[0].contains("url=30433456"), "{requests:?}");
    // 源简介已经有剧情时不再请求。
    let mut existing = ReleaseInfo {
        descr: "一名侦探在雨夜接到委托，沿着旧城区的线索追查失踪的胶片。\
                他发现每个证人都隐瞒了同一段往事，最后在废弃影院里找到真相。"
            .into(),
        douban: Some("30433456".into()),
        ..ReleaseInfo::default()
    };
    ensure_plot(&cfg, &mut existing, &mut |_| {});
    assert_eq!(server.requests().len(), 1, "有剧情时不应再请求豆影");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ensure_plot_falls_back_to_free_web_endpoint_when_key_api_fails() {
    let server = MockServer::start(|_, path| {
        if path.starts_with("/api") {
            return raw_http_response(500, b"upstream failed");
        }
        raw_http_response(
            200,
            "◎片　　名　Movie\n\n◎简　　介\n\n　　一名侦探在雨夜追查失踪胶片，最后在废弃影院找到真相。\n\n◎获奖情况\n\n不该带进来。\n"
                .as_bytes(),
        )
    });
    let dir = std::env::temp_dir().join(format!("bsend-doubaninfo-fallback-{}", now_unix()));
    std::fs::create_dir_all(&dir).unwrap();
    let cfg_path = dir.join("boxsend.json");
    std::fs::write(
        &cfg_path,
        format!(
            r#"{{
              "dataDir": "{}",
              "sourceSites": [
                {{"id": "mock", "name": "Mock", "url": "http://x/", "framework": "NexusPHP", "enabled": true}}
              ],
              "downloader": {{"url": "http://x"}},
              "assist": {{"doubaninfoKey": "bad-key", "doubaninfoApi": "{1}/web", "doubaninfoJsonApi": "{1}/api"}}
            }}"#,
            dir.display().to_string().replace('\\', "/"),
            server.base
        ),
    )
    .unwrap();
    let cfg = Config::load(&cfg_path).unwrap();
    let mut info = ReleaseInfo {
        descr: "◎片　　名　Movie\n\nGeneral\nFormat : Matroska\n".into(),
        douban: Some("30433456".into()),
        ..ReleaseInfo::default()
    };
    let mut logs = Vec::new();
    ensure_plot(&cfg, &mut info, &mut |line| logs.push(line.to_string()));
    assert!(info.descr.contains("废弃影院"), "{}", info.descr);
    assert!(
        logs.iter().any(|line| line.contains("改用免 Key 网页接口")),
        "{logs:?}"
    );
    let requests = server.requests();
    assert_eq!(
        requests,
        vec!["GET /api?url=30433456", "POST /web"],
        "{requests:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn empty_upload_response_is_reported_as_timeout_not_unknown() {
    let msg = extract_upload_error("", 200);
    assert!(
        msg.contains("空回包") && msg.contains("未确认发布"),
        "{msg}"
    );
    assert!(!msg.contains("未识别的返回"), "{msg}");
}

#[test]
fn upload_network_error_is_uncertain_and_posted_only_once() {
    use std::io::Read as _;
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    // 第一次 POST 收到请求后直接断开（模拟站点已建种、回包在链路上断掉）。
    // 旧版会原样重投，第二次命中 existed=1，把新发误判成旧种；现在只交回“未确认”。
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let count = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&count);
    let server = std::thread::spawn(move || {
        let (mut sock, _) = listener.accept().unwrap();
        counted.fetch_add(1, Ordering::SeqCst);
        let mut buf = [0u8; 1024];
        let _ = sock.read(&mut buf);
        drop(sock);
        listener.set_nonblocking(true).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        if listener.accept().is_ok() {
            counted.fetch_add(1, Ordering::SeqCst);
        }
    });

    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("http://{addr}/"),
        None,
        None,
    )
    .unwrap();
    let prep = PreparedUpload {
        action: format!("http://{addr}/takeupload.php"),
        form_url: format!("http://{addr}/upload.php"),
        fields: Vec::new(),
        picked_tags: Vec::new(),
        tag_warn: None,
        select_notes: Vec::new(),
        required_gaps: Vec::new(),
        form_html: String::new(),
        poster_field: None,
        screenshot_field: None,

        spa: None,
    };
    let up = submit_upload(&target, &prep, b"d4:infod4:name1:xee", "x.torrent", None).unwrap();
    assert!(up.uncertain, "网络中断必须交回未确认");
    assert!(!up.duplicate, "不能当成站点已有");
    assert!(up.detail_url.is_none());
    assert!(up.message.contains("不重投"), "{}", up.message);

    server.join().unwrap();
    assert_eq!(count.load(Ordering::SeqCst), 1, "POST 只能发一次");
}

#[test]
fn truncated_upload_response_is_uncertain_and_never_reposted() {
    let server = MockServer::start(|_, _| truncated_http_response("<html><body>发布成功", 4096));
    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let prep = mock_prepared_upload(&server.base);
    let result = submit_upload(&target, &prep, b"torrent", "x.torrent", None).unwrap();

    assert!(result.uncertain, "正文读取中断必须交回未确认");
    assert!(!result.duplicate, "读取中断不能当成站点已有");
    assert!(result.detail_url.is_none());
    assert!(
        result.message.contains("读取上传回包失败"),
        "{}",
        result.message
    );
    assert!(!result.message.contains("空回包"), "{}", result.message);
    assert_eq!(server.post_count(), 1, "截断回包也绝不能重投");
}

#[test]
fn truncated_search_page_is_error_not_miss() {
    let server = MockServer::start(|_, _| truncated_http_response("<html><body>结果", 4096));
    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();

    let error = target
        .search("Test.2026", "", false, "", &mut || true)
        .unwrap_err();

    assert!(
        format!("{error:#}").contains("读取检索页正文失败"),
        "{error:#}"
    );
    assert!(!format!("{error:#}").contains("Miss"), "{error:#}");
}

#[test]
fn other_versions_queries_alias_when_release_name_misses() {
    // 发布名与站内英文名不一致时（Da-eum So-hee vs Next Sohee），
    // 第二个名字的结果页仍要参与“同片其他版本”收集。
    let html = r#"<table>
    <tr><td><a href="details.php?id=7001">Next Sohee 2022 1080p BluRay x265 10bit DTS-WiKi</a></td><td>1.50 GB</td></tr>
    <tr><td><a href="details.php?id=7002">Next Sohee 2022 1080p FRA Blu-ray AVC DTS-HD MA 5.1</a></td><td>2.00 GB</td></tr>
    </table>"#;
    let server = MockServer::start(move |_, path| {
        if path.contains("Next") {
            raw_http_response(200, html.as_bytes())
        } else {
            raw_http_response(200, b"<html><body>no result</body></html>")
        }
    });
    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let names = vec![
        "Da-eum.So-hee.2022.1080p.BluRay.AVC".to_string(),
        "Next Sohee".to_string(),
    ];
    let out = target.search_other_versions(&names, "", Some(2 * 1024 * 1024 * 1024), &mut || true);
    assert!(out.checked, "两个查询都成功时应为已核对：{:?}", out.note);
    assert_eq!(out.versions.len(), 1, "{:?}", out.versions);
    assert!(out.versions[0].detail_url.contains("id=7001"));
    assert_eq!(out.same_size.len(), 1, "{:?}", out.same_size);
    assert!(out.same_size[0].detail_url.contains("id=7002"));
    assert_eq!(server.requests().len(), 2, "{:?}", server.requests());
}

#[test]
fn response_relative_links_use_final_url_directory() {
    let body = r#"<a href="details.php?id=9002">新种</a>"#;
    assert_eq!(
        sole_detail_url(
            body,
            "https://target.example/subdir/result.php",
            "https://target.example/takeupload.php"
        )
        .as_deref(),
        Some("https://target.example/subdir/details.php?id=9002")
    );
}

#[test]
fn non_2xx_success_text_is_not_accepted_as_posted() {
    let server = MockServer::start(|_, _| {
        raw_http_response(
            500,
            "<html><body>发布成功<a href=\"details.php?id=9002\">详情</a></body></html>".as_bytes(),
        )
    });
    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let prep = mock_prepared_upload(&server.base);

    let error = submit_upload(&target, &prep, b"torrent", "x.torrent", None)
        .expect_err("500 回包必须明确失败");

    assert!(format!("{error:#}").contains("HTTP 500"), "{error:#}");
    assert_eq!(server.post_count(), 1);
}

#[test]
fn upload_302_and_303_redirect_to_get_without_reposting_multipart() {
    for status in [302, 303] {
        let server = MockServer::start(move |method, path| {
            if method == "POST" && path == "/takeupload.php" {
                return redirect_http_response(status, "/details.php?id=9002");
            }
            raw_http_response(200, b"<html><body>new torrent</body></html>")
        });
        let target = crate::sites::nexusphp::NexusPhp::new(
            "mock",
            "Mock",
            &format!("{}/", server.base),
            None,
            None,
        )
        .unwrap();
        let prep = mock_prepared_upload(&server.base);
        let result = submit_upload(&target, &prep, b"torrent", "x.torrent", None).unwrap();

        assert_eq!(
            result.detail_url.as_deref(),
            Some(format!("{}/details.php?id=9002", server.base).as_str()),
            "HTTP {status} 应转为 GET 并识别详情页"
        );
        assert_eq!(server.post_count(), 1, "HTTP {status} 不得重发 multipart");
        assert_eq!(
            server
                .requests()
                .iter()
                .filter(|request| request.as_str() == "GET /details.php?id=9002")
                .count(),
            1,
            "HTTP {status} 只能安全跟进一个 GET：{:?}",
            server.requests()
        );
    }
}

#[test]
fn upload_307_and_308_are_not_followed_or_reposted() {
    for status in [307, 308] {
        let server =
            MockServer::start(move |_, _| redirect_http_response(status, "/details.php?id=9002"));
        let target = crate::sites::nexusphp::NexusPhp::new(
            "mock",
            "Mock",
            &format!("{}/", server.base),
            None,
            None,
        )
        .unwrap();
        let prep = mock_prepared_upload(&server.base);
        let error = submit_upload(&target, &prep, b"torrent", "x.torrent", None)
            .expect_err("上传必须明确失败");

        assert!(
            format!("{error:#}").contains(&format!("HTTP {status}")),
            "{error:#}"
        );
        assert_eq!(server.post_count(), 1, "HTTP {status} 不得重发 multipart");
        assert!(
            server
                .requests()
                .iter()
                .all(|request| request.starts_with("POST ")),
            "HTTP {status} 不得跟进重定向：{:?}",
            server.requests()
        );
    }
}

#[test]
fn truncated_403_and_404_upload_responses_are_explicit_failures() {
    for status in [403, 404] {
        let server = MockServer::start(move |_, _| {
            truncated_http_response_with_status(status, "<html><body>拒绝", 4096)
        });
        let target = crate::sites::nexusphp::NexusPhp::new(
            "mock",
            "Mock",
            &format!("{}/", server.base),
            None,
            None,
        )
        .unwrap();
        let prep = mock_prepared_upload(&server.base);
        let error = match submit_upload(&target, &prep, b"torrent", "x.torrent", None) {
            Ok(ok) => panic!("上传本应明确失败，却返回 Ok：{ok:?}"),
            Err(error) => error,
        };
        let message = format!("{error:#}");

        assert!(message.contains(&format!("HTTP {status}")), "{message}");
        assert!(
            message.contains(&format!("{}/takeupload.php", server.base)),
            "{message}"
        );
        assert!(message.contains("读取上传回包失败"), "{message}");
        assert!(
            !message.contains("不重投"),
            "明确失败不能伪装成未确认：{message}"
        );
        assert_eq!(server.post_count(), 1);
    }
}

#[test]
fn zero_byte_upload_response_remains_an_explicit_empty_response_error() {
    let server = MockServer::start(|_, _| raw_http_response(200, b""));
    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let prep = mock_prepared_upload(&server.base);
    let error =
        submit_upload(&target, &prep, b"torrent", "x.torrent", None).expect_err("上传必须明确失败");

    assert!(format!("{error:#}").contains("空回包"), "{error:#}");
    assert_eq!(server.post_count(), 1);
}

#[test]
fn missing_required_field_response_posts_only_once() {
    let body = r#"<html><body><div id="errorbox">请填写必填项目</div></body></html>"#;
    let server = MockServer::start(move |_, _| raw_http_response(200, body.as_bytes()));
    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let prep = mock_prepared_upload(&server.base);
    let error =
        submit_upload(&target, &prep, b"torrent", "x.torrent", None).expect_err("上传必须明确失败");

    assert!(format!("{error:#}").contains("请填写必填项目"), "{error:#}");
    assert!(!format!("{error:#}").contains("已存在"), "{error:#}");
    assert_eq!(server.post_count(), 1, "缺必填项必须明确失败且只 POST 一次");
}

#[test]
fn http_200_unrecognized_response_is_unconfirmed_not_a_failure() {
    // city13/hdvideo 这类站会回 HTTP 200，但页面既不是详情页也不是错误框。
    // 这种回包不能直接判失败，先交给站内检索核对；403/空回包仍有明确含义。
    let body = "<html><body><h2>页面没有可识别的成功或失败结构</h2></body></html>";
    let msg = extract_upload_error(body, 200);
    assert_eq!(msg, "HTTP 200 未识别的返回");
    assert!(is_unconfirmed_http_200(&msg));
    assert!(is_unconfirmed_http_200(&format!(
        "{msg}；回包已存 /tmp/bsend-upload-city13-1.html"
    )));
    assert!(!is_unconfirmed_http_200("HTTP 403 未识别的返回"));
    assert!(!is_unconfirmed_http_200(
        "HTTP 200 空回包（站点后端没有返回内容，通常是处理超时或崩溃；本次未确认发布）"
    ));
}

#[test]
fn hdfans_form_return_after_success_is_unconfirmed() {
    // 红豆饭 2026-12-02 实测：上传成功后回包仍是带上传表单的页面，没有跳详情页。
    // 站点实际已建种（288554），不能把这种 200 表单回包硬判成“必填字段缺失”。
    let body = r#"<html><body>
        <h2>发布种子</h2>
        <form action="upload.php" method="post" enctype="multipart/form-data">
            <input type="file" name="file" />
        </form>
    </body></html>"#;
    let msg = extract_upload_error(body, 200);
    assert_eq!(msg, "服务器未跳转到详情页（必填字段缺失或校验失败）");
    assert!(is_unconfirmed_http_200(&msg), "{msg}");

    let server = MockServer::start(move |_, _| raw_http_response(200, body.as_bytes()));
    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let prep = mock_prepared_upload(&server.base);
    let result = submit_upload(&target, &prep, b"torrent", "x.torrent", None)
        .expect("200 表单回包不能判失败");
    assert!(result.uncertain, "200 表单回包必须保持未确认：{result:?}");
    assert_eq!(server.post_count(), 1, "未确认也不能重投");
}

#[test]
fn server_500_upload_form_return_is_unconfirmed_not_failed() {
    // ptzone 2026-12-05《绝世天劫》实测：POST 后站点没跳详情页，回包仍是上传表单，
    // 实际已建种 200341。5xx 不能直接判失败，要按未确认交给发后检索。
    let body = r#"<html><body>
        <h2>发布种子</h2>
        <form action="upload.php" method="post" enctype="multipart/form-data">
            <input type="file" name="file" />
        </form>
    </body></html>"#;
    let server = MockServer::start(move |_, _| raw_http_response(500, body.as_bytes()));
    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let prep = mock_prepared_upload(&server.base);
    let result = submit_upload(&target, &prep, b"torrent", "x.torrent", None)
        .expect("5xx 表单回包是未确认，不是明确拒绝");
    assert!(result.uncertain, "5xx 表单回包必须保持未确认：{result:?}");
    assert_eq!(server.post_count(), 1, "未确认也不能重投");
}

#[test]
fn error_extraction() {
    let body = r#"<div id="errorbox">请填写必填项目</div>"#;
    assert_eq!(extract_upload_error(body, 200), "请填写必填项目");
}

#[test]
fn h2_error_page_is_site_rejection_not_unknown() {
    // 北洋园真实回包：错误页没有 errorbox，也不是上传表单；旧逻辑只认
    // h1 上传失败，会把它当“HTTP 200 未识别”，再落 posted_unresolved。
    let body = r#"<html><body><h2>错误！</h2>
<table width="100%" border="1"><tr><td class="text">系统检测到以下禁止发布的内容：<br /><br />
文件：九品芝麻官.Hail.the.Judge.1994.BluRay.1080p.x265.10bit.2Audio.MNHD-FRDS/Hail.the.Judge.1994.BluRay.1080p.x265.10bit.2Audio.MNHD-FRDS.mkv<br />
原因：MNHD码率过低禁止发布<br />规则编号：47<br /><br />请勿尝试修改文件或文件名再次发布，如果您坚持认为该文件可以发布，请联系管理员。</td></tr></table></body></html>"#;
    let msg = extract_upload_error(body, 200);
    assert!(msg.contains("MNHD码率过低禁止发布"), "{msg}");
    assert!(msg.contains("规则编号：47"), "{msg}");
    assert!(!msg.contains("未识别的返回"), "{msg}");
    assert!(!is_unconfirmed_http_200(&msg), "{msg}");
}

#[test]
fn error_extraction_does_not_split_utf8() {
    let body = format!("xx上传失败{}", "子".repeat(200));
    let msg = extract_upload_error(&body, 200);
    assert!(msg.contains("上传失败"), "{msg}");
    assert!(!site_rejects_size(&msg), "{msg}");
}

#[test]
fn missing_field_rejection_is_labeled_separately_from_timeout() {
    // tjupt 编辑页实测回“有项目没有填写”：是站点明确的缺字段拒绝，
    // 不能和后端超时/空回包混成一类，也不能只丢一句笼统“上传失败”。
    let body =
        r#"<html><body><div class="error">有项目没有填写，请检查后重新提交</div></body></html>"#;
    let msg = extract_upload_error(body, 200);
    assert!(msg.contains("缺少必填项"), "{msg}");
    assert!(msg.contains("有项目没有填写"), "{msg}");
    assert!(!msg.contains("空回包"), "{msg}");
    assert!(!msg.contains("未识别的返回"), "{msg}");
}

#[test]
fn tag_only_empty_shell_counts_as_empty_response_timeout() {
    // 正文只剩 HTML 标签、没有可见文本：按后端超时/空回包记，不算站点拒绝
    let body = r#"<html><head><title></title></head><body><form></form></body></html>"#;
    let msg = extract_upload_error(body, 200);
    assert!(msg.contains("空回包"), "{msg}");
    assert!(!msg.contains("未识别的返回"), "{msg}");
}

#[test]
fn too_large_torrent_is_a_site_limit_not_an_unknown_response() {
    // qingwa/CarPT 的真实回包：不是错误框，而是一个自动跳 offers.php 的表单
    let body = r#"<form id='torrent_too_large' action='/offers.php?add_offer=1&torrent_too_large=1' method='POST'>
            <input type='hidden' name='name' value='X' />
        </form>"#;
    let msg = extract_upload_error(body, 200);
    assert!(
        msg.contains("种子过大") && msg.contains("offers.php"),
        "{msg}"
    );
    assert!(!msg.contains("未识别的返回"), "{msg}");
    assert!(site_rejects_size(&msg), "{msg}");

    // 这类结果不是“已跳过”，要留成待跟进：审计词单独一个，周报能数出来
    let outcome = ReseedOutcome::Duplicate(DuplicateOutcome {
        mounted: false,
        status: CoverageStatus::PendingOffers,
        url: None,
        note: msg,
    });
    assert_eq!(outcome.audit_result(), "pending_offers");
}

#[test]
fn known_torrent_limit_blocks_before_upload_and_stays_pending_offers() {
    assert_eq!(known_torrent_limit("itzmx"), Some(266_240));
    assert_eq!(known_torrent_limit("unknown-site"), None);
    let msg = format!(
        "[too_large] 站点判定种子过大：{} 字节超过已知上限 {} 字节（offers.php 候选入口）；未提交上传，程序不自动重试",
        300_000,
        266_240
    );
    assert!(site_rejects_size(&msg), "{msg}");
    assert_eq!(
        site_block_kind(&msg),
        None,
        "体积上限不是账号/验证类站侧阻塞，交给 pending_offers"
    );
}

#[test]
fn upload_failure_reason_after_h1_is_preserved() {
    // UBits 实测：标题也写“上传失败”，真正原因在 h1 后面的 p 里。
    let body = r#"<html><head><title>UBits :: 上传失败！ - Powered by NexusPHP</title></head>
<body><div class="main"></div><h1>上传失败！</h1>
<p>检测到种子简介中包含黑名单图床,请将图片重新上传至其他图床(例如 https://pixhost.to/)</p>
</td></tr></table></body></html>"#;
    let msg = extract_upload_error(body, 200);
    assert!(
        msg.contains("黑名单图床"),
        "应保留 h1 后面的真实原因，实际：{msg}"
    );
    assert!(msg.starts_with("站点拒绝："), "{msg}");
}

#[test]
fn generic_upload_error_dumps_body_to_temp_and_appends_path() {
    // iloli 实测那类通用错误框：没有可识别的错误框 class，只剩一句笼统「上传失败」。
    let body = r#"<html><head><title>上传失败！ - Powered by NexusPHP</title></head>
<body><p>上传失败！</p></body></html>"#;
    let msg = extract_upload_error(body, 200);
    assert!(is_generic_upload_error(&msg), "{msg}");

    let augmented = augment_upload_error_with_dump("iloli", body, &msg);
    assert!(augmented.contains("回包已存"), "{augmented}");

    let after = augmented.split("回包已存 ").nth(1).unwrap();
    let path: String = after.split('；').next().unwrap().trim().to_string();
    let file = PathBuf::from(&path);
    assert!(file.exists(), "落盘文件不存在：{path}");
    let saved = std::fs::read_to_string(&file).expect("落盘文件应可读");
    assert_eq!(saved, body);
    assert!(augmented.contains("上传失败"), "{augmented}");

    let _ = std::fs::remove_file(&file);
}

#[test]
fn concrete_upload_error_is_not_dumped_and_message_unchanged() {
    // 站点已给出明确拒因（缺必填项）：不走落盘分支，文案与改动前一致。
    let body =
        r#"<html><body><div class="error">有项目没有填写，请检查后重新提交</div></body></html>"#;
    let msg = extract_upload_error(body, 200);
    assert!(!is_generic_upload_error(&msg), "{msg}");
    let augmented = augment_upload_error_with_dump("iloli", body, &msg);
    assert_eq!(augmented, msg);
    assert!(!augmented.contains("回包已存"));
}

#[test]
fn errorbox_by_class_is_recognized_like_id() {
    let body = r#"<div class="errorbox">请填写必填项目</div>"#;
    assert_eq!(extract_upload_error(body, 200), "请填写必填项目");
}

#[test]
fn find_links() {
    assert_eq!(find_tt("xx tt4823720 yy"), Some("tt4823720".into()));
    assert_eq!(
        find_douban("https://movie.douban.com/subject/26302614/"),
        Some("26302614".into())
    );
    assert_eq!(
        find_tmdb("https://www.themoviedb.org/tv/61888"),
        Some("https://www.themoviedb.org/tv/61888".into())
    );
}

#[test]
fn strips_promo_suffix_not_content_tags() {
    assert_eq!(
        strip_promo_suffix("Show.S01 1080p-JING    [50%]"),
        "Show.S01 1080p-JING"
    );
    assert_eq!(strip_promo_suffix("Movie.2024 [FREE]"), "Movie.2024");
    assert_eq!(strip_promo_suffix("Movie.2024 [2x]"), "Movie.2024");
    assert_eq!(strip_promo_suffix("Movie.2024 [免费]"), "Movie.2024");
    assert_eq!(
        strip_promo_suffix("Movie.2024 [2X免費] 剩餘時間：2天23時"),
        "Movie.2024"
    );
    assert_eq!(strip_promo_suffix("Movie.2024 [未审]"), "Movie.2024");
    assert_eq!(strip_promo_suffix("Movie.2024 [未审核]"), "Movie.2024");
    // 内容标签保留
    assert_eq!(strip_promo_suffix("Movie.2024 [中字]"), "Movie.2024 [中字]");
    assert_eq!(
        strip_promo_suffix("Movie.2024 [中字] [50%]"),
        "Movie.2024 [中字]"
    );
    // 角标后面还跟着审核状态，不能只认“以 ] 结尾”：Liar Game 源页实测
    assert_eq!(
        strip_promo_suffix("Liar Game S01 2007 2160p WEB-DL H.264 AAC-ADWeb [50%] (通过)"),
        "Liar Game S01 2007 2160p WEB-DL H.264 AAC-ADWeb"
    );
}

#[test]
fn strips_free_promo_countdown_tail() {
    // luckpt 实测 h1：[免费] 后面还挂着倒计时，角标不在尾部
    assert_eq!(
        strip_promo_suffix(
            "Die Welle 2008 FRA BluRay 1080p x264 DTS-CMCT    [免费] 剩余时间：6天18时"
        ),
        "Die Welle 2008 FRA BluRay 1080p x264 DTS-CMCT"
    );
    assert_eq!(
        strip_promo_suffix("Show.S01 1080p-LuckAni [免费] 剩余时间：23时37分钟"),
        "Show.S01 1080p-LuckAni"
    );
    assert_eq!(
        strip_promo_suffix("Movie.2024 [50%] 剩餘時間：2天3小時"),
        "Movie.2024"
    );
    // hdvideo 实测：倒计时按年/月计，前面挂着百分比角标
    assert_eq!(
        strip_promo_suffix(
            "Star.Wars.Episode.IV.1977.1080p.BluRay.x264.MNHDR-FRDS    [50%] 剩余时间：26年4月"
        ),
        "Star.Wars.Episode.IV.1977.1080p.BluRay.x264.MNHDR-FRDS"
    );
    assert_eq!(strip_promo_suffix("Movie.2024 [免費]"), "Movie.2024");
    // 正文里提到「剩余时间」但后面不是倒计时：不动
    assert_eq!(
        strip_promo_suffix("Movie.2024 剩余时间剧情解析"),
        "Movie.2024 剩余时间剧情解析"
    );
}

#[test]
fn escaped_descr_is_decoded_once() {
    // luckpt 实测：kdescr 存的是转义一层的 HTML，站点只补 nl2br 的裸 <br />
    let escaped = "&lt;fieldset&gt;&lt;legend&gt; 引用 &lt;/legend&gt;&lt;b&gt;官组作品&lt;/b&gt;&lt;/fieldset&gt;&lt;br /&gt;<br />\n&lt;img src=&quot;https://x/a.jpg&quot;&gt;<br />\n&lt;span style=&quot;color:blue&quot;&gt;谢谢&lt;/span&gt;<br />";
    let out = unescape_descr(escaped);
    assert!(
        out.starts_with("<fieldset><legend> 引用 </legend>"),
        "{out}"
    );
    assert!(out.contains("<img src=\"https://x/a.jpg\">"), "{out}");
    // 双重转义的引号只解一层：&amp;quot; → &quot;（渲染成引号），不是裸引号
    assert_eq!(
        unescape_descr(
            "&lt;b&gt;&amp;quot;名&amp;quot;&lt;/b&gt;&lt;i&gt;x&lt;/i&gt;&lt;u&gt;y&lt;/u&gt;"
        ),
        "<b>&quot;名&quot;</b><i>x</i><u>y</u>"
    );
    // 正常裸 HTML 简介：原样保留
    let raw = "<fieldset><legend> 引用 </legend>正文</fieldset><img src=\"https://x/a.jpg\"><br />";
    assert_eq!(unescape_descr(raw), raw);
    // 纯文本里引用少量 HTML 示例（裸标签只有 nl2br）：不解码
    let text = "用 &lt;b&gt; 加粗，&lt;i&gt; 斜体，&lt;u&gt; 下划线<br /><br />就这样";
    assert_eq!(unescape_descr(text), text);
}

#[test]
fn escaped_descr_decodes_mixed_and_double_escaped_blocks() {
    // hdvideo 实测：裸 <div> 壳 + 转义 <fieldset> 混排，旧逻辑因裸标签多而整段不解码
    let mixed = r#"<div><fieldset><legend>引用</legend>正文</fieldset></div>
&lt;fieldset&gt;&lt;legend&gt; 引用 &lt;/legend&gt;&lt;br /&gt;转自&lt;b&gt;TLF&lt;/b&gt;&lt;/fieldset&gt;<br />"#;
    let out = unescape_descr(mixed);
    assert!(out.starts_with("<div><fieldset>"), "{out}");
    assert!(out.contains("<fieldset><legend> 引用 </legend>"), "{out}");
    assert!(!out.contains("&lt;fieldset"), "{out}");
    // 两层转义：&amp;lt;fieldset → &lt;fieldset → <fieldset
    let double = "&amp;lt;fieldset&amp;gt;&amp;lt;legend&amp;gt;引用&amp;lt;/legend&amp;gt;正文&amp;lt;/fieldset&amp;gt;";
    let out = unescape_descr(double);
    assert_eq!(out, "<fieldset><legend>引用</legend>正文</fieldset>");
}

#[test]
fn html_descr_is_converted_to_bbcode() {
    // 藏宝阁只吃 BBCode：HTML 原样提交会被转义成字面 <fieldset>，
    // 审核端看不到图/排版（Quick Change 43994 实测）。
    let html = r#"<fieldset><legend> 引用 </legend><br />转自<b>TLF</b>，感谢原发布者！</fieldset><br /><br />
<b><font size="5">本种来自TLFBits<br /><br /></font></b><br />
<img style="max-width: 100%" id="" alt="image" src="https://img9.doubanio.com/view/photo/l_ratio_poster/public/p2300931299.jpg" /><br />
◎IMDb链接　<a class="faqlink" href="https://www.imdb.com/title/tt0100449/" target="_blank">https://www.imdb.com/title/tt0100449/</a><br />"#;
    let bb = html_to_bbcode(html);
    assert!(bb.starts_with("[quote]\n转自[b]TLF[/b]"), "{bb}");
    assert!(bb.contains("[quote]"), "{bb}");
    assert!(bb.contains("[/quote]"), "{bb}");
    assert!(bb.contains("[b][size=5]本种来自TLFBits"), "{bb}");
    assert!(
        bb.contains(
            "[img]https://img9.doubanio.com/view/photo/l_ratio_poster/public/p2300931299.jpg[/img]"
        ),
        "{bb}"
    );
    assert!(
        bb.contains("[url=https://www.imdb.com/title/tt0100449/]"),
        "{bb}"
    );
    assert!(!bb.contains("<fieldset"), "{bb}");
    assert!(!bb.contains("<img"), "{bb}");
    assert!(!bb.contains("&lt;"), "{bb}");
}

#[test]
fn html_to_bbcode_keeps_plain_text_and_repaired_img_url() {
    let text = "用 2 < 3 说明，不动";
    assert_eq!(html_to_bbcode(text), text);
    let html = r#"<img src=" https://x/a.jpg%22" />"#;
    assert_eq!(html_to_bbcode(html), "[img]https://x/a.jpg[/img]");
}

#[test]
fn bbcode_rule_rewrites_descr_field() {
    let mut prep = PreparedUpload {
        action: "https://x/takeupload.php".into(),
        form_url: "https://x/upload.php".into(),
        fields: vec![(
            "descr".into(),
            "<fieldset><legend>引用</legend>正文</fieldset><img src=\"https://x/a.jpg\">".into(),
        )],
        picked_tags: vec![],
        tag_warn: None,
        select_notes: vec![],
        required_gaps: vec![],
        form_html: String::new(),
        poster_field: None,
        screenshot_field: None,

        spa: None,
    };
    let rules = crate::gates::SiteRules {
        descr_format: Some("bbcode".into()),
        ..Default::default()
    };
    apply_site_rules_tail(&mut prep, &rules);
    let d = field_lookup(&prep.fields, "descr").unwrap_or("");
    assert!(d.starts_with("[quote]\n正文"), "{d}");
    assert!(d.contains("[img]https://x/a.jpg[/img]"), "{d}");
    assert!(!d.contains("<fieldset"), "{d}");
    assert!(
        prep.select_notes
            .iter()
            .any(|n| n.contains("HTML 已转 BBCode")),
        "{:?}",
        prep.select_notes
    );
}

#[test]
fn explicit_type_pick_overrides_ambiguous_anime_category() {
    // iloli 只收动画：自动推断落到「动漫/CG杂图/动漫杂志」(411) 时，
    // 站点规则要能改成 405；这只纠正含糊的动漫分支。
    let mut prep = PreparedUpload {
            action: "https://x/takeupload.php".into(),
            form_url: "https://x/upload.php".into(),
            fields: vec![("type".into(), "411".into())],
            picked_tags: vec![],
            tag_warn: None,
            select_notes: vec![],
            required_gaps: vec![],
            form_html: r#"<form action="takeupload.php"><select name="type"><option value="411">动漫/CG杂图/动漫杂志</option><option value="405">动画 (Animation)</option></select></form>"#.into(),
            poster_field: None,
            screenshot_field: None,

            spa: None,
            };
    let mut rules = crate::gates::SiteRules::default();
    rules.select_picks.insert("type".into(), "405".into());
    apply_site_rules_tail(&mut prep, &rules);
    assert_eq!(field_lookup(&prep.fields, "type"), Some("405"));
}

#[test]
fn explicit_type_pick_does_not_turn_movie_into_anime() {
    // 电影/剧集不能被站点的 type=405 覆盖硬改成动画，否则等于绕过站点只收二次元的规则。
    let mut prep = PreparedUpload {
            action: "https://x/takeupload.php".into(),
            form_url: "https://x/upload.php".into(),
            fields: vec![("type".into(), "401".into())],
            picked_tags: vec![],
            tag_warn: None,
            select_notes: vec![],
            required_gaps: vec![],
            form_html: r#"<form action="takeupload.php"><select name="type"><option value="401">电影 (Movie)</option><option value="405">动画 (Animation)</option></select></form>"#.into(),
            poster_field: None,
            screenshot_field: None,

            spa: None,
            };
    let mut rules = crate::gates::SiteRules::default();
    rules.select_picks.insert("type".into(), "405".into());
    rules.allowed_types = vec!["动画".into()];
    apply_site_rules_tail(&mut prep, &rules);
    assert_eq!(field_lookup(&prep.fields, "type"), Some("401"));
    assert!(
        prep.required_gaps
            .iter()
            .any(|n| n.contains("不在站点白名单")),
        "{:?}",
        prep.required_gaps
    );
    assert!(
        prep.select_notes
            .iter()
            .any(|n| n.contains("拒绝套用站点 type 覆盖")),
        "{:?}",
        prep.select_notes
    );
}

#[test]
fn default_rules_convert_html_descr_to_bbcode() {
    let html = "<fieldset><legend>引用</legend>正文</fieldset><img src=\"https://x/a.jpg\">";
    let mut prep = PreparedUpload {
        action: "https://x/takeupload.php".into(),
        form_url: "https://x/upload.php".into(),
        fields: vec![("descr".into(), html.into())],
        picked_tags: vec![],
        tag_warn: None,
        select_notes: vec![],
        required_gaps: vec![],
        form_html: String::new(),
        poster_field: None,
        screenshot_field: None,

        spa: None,
    };
    apply_site_rules_tail(&mut prep, &crate::gates::SiteRules::default());
    let d = field_lookup(&prep.fields, "descr").unwrap_or("");
    assert!(d.starts_with("[quote]\n正文"), "{d}");
    assert!(d.contains("[img]https://x/a.jpg[/img]"), "{d}");
    assert!(!d.contains("<fieldset"), "{d}");
}

#[test]
fn html_rule_keeps_descr_html() {
    let html = "<fieldset><legend>引用</legend>正文</fieldset>";
    let mut prep = PreparedUpload {
        action: "https://x/takeupload.php".into(),
        form_url: "https://x/upload.php".into(),
        fields: vec![("descr".into(), html.into())],
        picked_tags: vec![],
        tag_warn: None,
        select_notes: vec![],
        required_gaps: vec![],
        form_html: String::new(),
        poster_field: None,
        screenshot_field: None,

        spa: None,
    };
    let rules = crate::gates::SiteRules {
        descr_format: Some("html".into()),
        ..Default::default()
    };
    apply_site_rules(&mut prep, &rules, None);
    assert_eq!(field_lookup(&prep.fields, "descr"), Some(html));
    assert!(prep.select_notes.is_empty(), "{:?}", prep.select_notes);
}

#[test]
fn single_quoted_ids_are_parsed() {
    let page = r#"<html><body>
<h1>T</h1>
<div id='kdescr'>简介内容 <a href="x">链接</a></div>
<input type='text' name='small_descr' value='副标题'>
</body></html>"#;
    let info = parse_release_page(page, "fallback");
    assert_eq!(info.name, "T");
    assert_eq!(info.subtitle, "副标题");
    assert!(info.descr.contains("简介内容"), "{:?}", info.descr);
    assert!(!info.descr.contains("<html"), "简介兜底不能带标签源码");
}

#[test]
fn descr_fallback_is_body_text_not_raw_html() {
    // 无已知简介容器、也没有「简介」表行：兜底给正文纯文本，不给整页 HTML
    let page = r#"<html><head><style>a{}</style></head><body>
<div class="nav">菜单</div>
<div class="post">真正的简介文字</div>
</body></html>"#;
    let info = parse_release_page(page, "fb");
    assert!(info.descr.contains("真正的简介文字"), "{:?}", info.descr);
    assert!(!info.descr.contains("<div"), "{:?}", info.descr);
}

#[test]
fn truncate_chars_keeps_char_boundary() {
    assert_eq!(truncate_chars("短", 10), "短");
    let t = truncate_chars("中文测试字符串", 3);
    assert!(t.starts_with("中文测"), "{t}");
    assert!(t.contains("…（共 "));
}

#[test]
fn review_render_lists_fields() {
    let rep = ReviewReport {
        info: ReleaseInfo::default(),
        preflight: Preflight::default(),
        prepared: PreparedUpload {
            action: "https://x.example/takeupload.php".into(),
            form_url: "https://x.example/upload.php".into(),
            fields: vec![
                ("name".into(), "T".into()),
                ("descr".into(), "很长的简介".repeat(40)),
            ],
            picked_tags: vec!["cnsub".into()],
            tag_warn: None,
            select_notes: vec!["分类：留空等人工选".into()],
            required_gaps: vec![],
            form_html: String::new(),
            poster_field: None,
            screenshot_field: None,

            spa: None,
        },
        audit: Some(AuditVerdict {
            passed: false,
            status: "预审核未通过".into(),
            total_score: 81,
            error_count: 2,
            warning_count: 1,
            suspicious_count: 0,
            details: vec![AuditDetail {
                level: "error".into(),
                message: "MediaInfo 为空".into(),
                score: 30,
                suggestion: Some("补上技术信息".into()),
            }],
            suggestions: vec!["发布前自查".into()],
        }),
        audit_note: None,
        carry: None,
    };
    let t = rep.render(10);
    assert!(t.contains("只审不发"));
    assert!(t.contains("takeupload.php"));
    assert!(t.contains("官方预审（LuckAudit）：❌"));
    assert!(t.contains("总分 81/100"));
    assert!(t.contains("MediaInfo 为空（-30 分）"));
    assert!(t.contains("name = T"));
    assert!(t.contains("descr = "));
    assert!(t.contains("…（共 "), "{t}");
    assert!(t.contains("标签勾选：cnsub"));
    assert!(t.contains("简介图片：") && t.contains("张"), "{t}");
}

#[test]
fn verify_posted_full_match_no_warn() {
    let info = ReleaseInfo {
        name: "Show.S01".into(),
        mediainfo: "Unique ID : 1\nFormat : AVC\nBit rate : 3500 Kbps\nWidth : 1920\nHeight : 1080"
            .into(),
        imdb: Some("tt4823720".into()),
        douban: Some("26302614".into()),
        ..Default::default()
    };
    let good = r#"<h1>Show.S01</h1><div id="kdescr">tt4823720 26302614
<pre>Unique ID : 1
Format : AVC
Bit rate : 3500 Kbps
Width : 1920
Height : 1080</pre></div>"#;
    assert!(verify_posted_html(good, &info, "").is_empty());
}

#[test]
fn verify_posted_html_accepts_ptzone_year_added_to_title() {
    let info = ReleaseInfo {
        name: "The Disguiser 1080p HDTV x264 AAC-JING".into(),
        descr: "◎出品时间  2015年1月".into(),
        ..Default::default()
    };
    let html = r#"<h1>The Disguiser 2015 1080p HDTV x264 AAC-JING</h1><div id="kdescr">简介</div>"#;
    let w = verify_posted_html(html, &info, "ptzone");
    assert!(!w.iter().any(|x| x.contains("标题与预期不一致")), "{w:?}");
}

#[test]
fn verify_posted_detects_missing_parts() {
    let info = ReleaseInfo {
        name: "Show.S01".into(),
        mediainfo: "Unique ID : 1\nFormat : AVC\nBit rate : 3500 Kbps\nWidth : 1920\nHeight : 1080"
            .into(),
        imdb: Some("tt4823720".into()),
        douban: Some("26302614".into()),
        ..Default::default()
    };
    let bad = r#"<h1>别的名字</h1><div id="kdescr">什么都没有</div>"#;
    let w = verify_posted_html(bad, &info, "");
    assert!(w.iter().any(|x| x.contains("标题与预期不一致")), "{w:?}");
    assert!(w.iter().any(|x| x.contains("MediaInfo")), "{w:?}");
    assert!(w.iter().any(|x| x.contains("tt4823720")), "{w:?}");
    assert!(w.iter().any(|x| x.contains("26302614")), "{w:?}");
}

#[test]
fn parses_official_audit_response() {
    // 真实接口的 level 是大写（ERROR/WARNING/SUSPICIOUS），detail 带 ruleType/errorCode
    let body = r#"{"success":true,"data":{"passed":false,"status":"未通过","totalScore":81,
            "errorCount":2,"warningCount":1,"suspiciousCount":0,
            "details":[{"ruleType":"TECHNICAL","errorCode":"MEDIAINFO_EMPTY","level":"ERROR","message":"MediaInfo 为空","score":30,"suggestion":"补技术信息"},
                       {"ruleType":"TAG","errorCode":"CN_SUB_NOT_TAGGED","level":"WARNING","message":"中字标签未选","score":5}],
            "suggestions":["发布前自查"]}}"#;
    let v = parse_audit_response(200, body).unwrap();
    assert!(!v.passed);
    assert_eq!(v.total_score, 81);
    assert_eq!(v.error_count, 2);
    assert_eq!(v.details.len(), 2);
    assert_eq!(v.details[0].score, 30);
    assert!(v.details[0].line().contains("❌"), "{:?}", v.details[0]);
    assert!(v.details[0].line().contains("MediaInfo 为空（-30 分）"));
    assert!(v.details[1].line().contains("⚠️"));
    assert!(v.summary().contains("总分 81/100"));
    // success=false 走错误路径
    let err = parse_audit_response(200, r#"{"success":false,"message":"登录状态已失效"}"#);
    assert!(err.is_err());
    // 非 JSON（登录墙 HTML）
    assert!(parse_audit_response(200, "<html>login</html>").is_err());
}

#[test]
fn json_payload_flattens_to_php_form() {
    let payload = serde_json::json!({
        "name": "T",
        "type": {"id": "404", "name": "剧集"},
        "quality": {"medium": {"id": "7", "name": "HDTV"}},
        "tags": [{"id": "23", "name": "中字"}],
        "external_links": {"imdb": "https://www.imdb.com/title/tt1/"},
        "note": serde_json::Value::Null,
        "empty_obj": {},
        "empty_arr": [],
    });
    let form = json_to_form(&payload);
    assert!(form.contains(&("name".into(), "T".into())));
    assert!(form.contains(&("type[id]".into(), "404".into())));
    assert!(form.contains(&("type[name]".into(), "剧集".into())));
    assert!(form.contains(&("quality[medium][id]".into(), "7".into())));
    assert!(form.contains(&("tags[0][id]".into(), "23".into())));
    assert!(form.contains(&("tags[0][name]".into(), "中字".into())));
    assert!(form.contains(&(
        "external_links[imdb]".into(),
        "https://www.imdb.com/title/tt1/".into()
    )));
    // null / 空容器不出字段
    assert!(!form.iter().any(|(k, _)| k.starts_with("note")));
    assert!(!form.iter().any(|(k, _)| k.starts_with("empty")));
}

#[test]
fn audit_payload_bits_parse_from_form() {
    // 字段查找：精确 + 下标形式
    let fields: Vec<Field> = vec![
        ("medium_sel[4]".into(), "7".into()),
        ("type".into(), "404".into()),
    ];
    assert_eq!(field_lookup(&fields, "medium_sel"), Some("7"));
    assert_eq!(field_lookup(&fields, "type"), Some("404"));
    assert_eq!(field_lookup(&fields, "codec_sel"), None);

    // select 选项文案 / data-mode
    let page = r#"<select name='type' data-mode='4'>
<option value="0">请选择</option>
<option value="404" data-class-name="cat404">剧集</option></select>
<input type="checkbox" name="tags[4][]" value="23"> 中字
<select name="medium_sel[4]" data-mode="medium_4">
<option value="0">请选择</option><option value="7">HDTV</option></select>"#;
    assert!(pre_audit_supported(&format!(
        "{page}<script src='js/luckaudit.js'></script>"
    )));
    assert!(!pre_audit_supported(page));
    assert_eq!(
        select_option_meta(page, "type", "404"),
        Some(("剧集".into(), "cat404".into()))
    );
    assert_eq!(
        select_option_meta(page, "medium_sel[4]", "7"),
        Some(("HDTV".into(), String::new()))
    );
    assert_eq!(select_mode(page, "type").as_deref(), Some("4"));
    assert_eq!(checkbox_label(page, "23"), "中字");

    // LUCK_AUDIT_USER 抽取
    let with_user = format!(
        "{page}<script>window.LUCK_AUDIT_USER = {{\"id\":42,\"username\":\"u\"}};</script>"
    );
    let u = extract_luck_audit_user(&with_user).expect("user json");
    assert_eq!(u["id"], 42);
    assert!(extract_luck_audit_user(page).is_none());
}

#[test]
fn iso_utc_formats_known_instants() {
    assert_eq!(iso_utc(0), "1970-01-01T00:00:00.000Z");
    // 951782400 = 2000-02-29（闰年）T00:00:00Z
    assert_eq!(iso_utc(951_782_400), "2000-02-29T00:00:00.000Z");
    assert_eq!(iso_utc(1), "1970-01-01T00:00:01.000Z");
}

#[test]
fn strips_inline_event_handlers_only_inside_tags() {
    // 双引号、单引号、裸值；src/alt 与中文正文原样
    let s = r#"<img alt="图" src="http://x/1.jpg" onload="Scale(this,700,0);" onclick='Preview(this);' />
正文 on=1 online=x 原样 <b>加粗</b>"#;
    assert_eq!(
        strip_event_handlers(s),
        r#"<img alt="图" src="http://x/1.jpg" />
正文 on=1 online=x 原样 <b>加粗</b>"#
    );
    // 没有事件属性时原样返回
    assert_eq!(strip_event_handlers("纯文本<br />结束"), "纯文本<br />结束");
}

#[test]
fn select_keywords_are_longest_first_and_deduped() {
    // WEB-DL 内部的 WEB 被重叠规则吃掉；独立出现的 WEB 仍是词元
    assert_eq!(
        find_keywords("Show.WEB-DL.1080p", MEDIUM_KEYWORDS),
        vec!["WEB-DL"]
    );
    assert_eq!(
        find_keywords("Show.WEB-DL.WEB.WEB-DL.1080p", MEDIUM_KEYWORDS),
        vec!["WEB-DL", "WEB"]
    );
    // 同一关键词重复出现只算一个
    assert_eq!(
        find_keywords("Show.HDTV.HDTV.1080p.HDTV", MEDIUM_KEYWORDS),
        vec!["HDTV"]
    );
    // 词边界：HDD 里的 DD 不算
    assert!(find_keywords("My.HDD.x264", AUDIO_KEYWORDS).is_empty());
    assert_eq!(
        find_keywords("Show.1080p.HDTV.x264.AAC-GRP", STANDARD_KEYWORDS),
        vec!["1080p"]
    );
}

#[test]
fn match_option_prefers_exact_norm_and_rejects_ambiguity() {
    let opts = vec![
        ("7".into(), "HDTV".into()),
        ("8".into(), "WEB-DL 高清".into()),
        ("9".into(), "1080p/1080i".into()),
        ("10".into(), "720p".into()),
        ("11".into(), "1080p".into()),
    ];
    // 中文尾缀不影响全等
    assert_eq!(match_option(&opts, "WEB-DL").as_deref(), Some("8"));
    // 分隔子串（唯一）
    assert_eq!(match_option(&opts, "1080i").as_deref(), Some("9"));
    // 1080p 全等命中两个（1080p/1080i 规范化不同，只有 9？不——norm(9)=1080p1080i）
    assert_eq!(match_option(&opts, "1080p").as_deref(), Some("11"));
    // 词元不存在
    assert_eq!(match_option(&opts, "x264"), None);
}

#[test]
fn remux_medium_prefers_exact_remux_then_bluray() {
    // hdfans/kufei：BD Remux；hdvideo/ptzone/city13：Remux；ptsbao 没有 Remux 档
    let hdfans = vec![
        ("21".into(), "BD原盘".into()),
        ("22".into(), "BD DIY".into()),
        ("23".into(), "BD Remux".into()),
        ("19".into(), "UHD Remux".into()),
        ("1".into(), "H.264/AVC".into()),
    ];
    let hdvideo = vec![
        ("10".into(), "UHD Blu-ray".into()),
        ("12".into(), "Remux".into()),
        ("13".into(), "Encode".into()),
    ];
    let kufei = vec![
        ("4".into(), "BD 原盘".into()),
        ("5".into(), "BD DIY".into()),
        ("6".into(), "BD Remux".into()),
        ("3".into(), "UHD Remux".into()),
    ];
    let ptzone = vec![
        ("1".into(), "Blu-ray".into()),
        ("3".into(), "Remux".into()),
        ("10".into(), "UHD".into()),
    ];
    let ptsbao = vec![
        ("1".into(), "BluRay".into()),
        ("2".into(), "WEB-DL".into()),
        ("5".into(), "HDTV".into()),
    ];
    let city13 = vec![
        ("3".into(), "Remux".into()),
        ("1".into(), "Blu-ray".into()),
        ("11".into(), "BluRay".into()),
    ];
    let hd = "A.Touch.of.Zen.1971.Blu-ray.REMUX.1080p.AVC.LPCM.1.0-WScode";
    let uhd = "Movie.2024.UHD.BluRay.2160p.REMUX.HEVC.DTS-HD.MA.5.1-GRP";
    assert_eq!(pick_remux_option(&hdfans, hd).as_deref(), Some("23"));
    assert_eq!(pick_remux_option(&hdfans, uhd).as_deref(), Some("19"));
    assert_eq!(pick_remux_option(&kufei, hd).as_deref(), Some("6"));
    assert_eq!(pick_remux_option(&kufei, uhd).as_deref(), Some("3"));
    assert_eq!(pick_remux_option(&hdvideo, hd).as_deref(), Some("12"));
    assert_eq!(pick_remux_option(&ptzone, hd).as_deref(), Some("3"));
    assert_eq!(pick_remux_option(&city13, hd).as_deref(), Some("3"));
    assert_eq!(pick_remux_option(&ptsbao, hd).as_deref(), Some("1"));
}

#[test]
fn remux_select_is_filled_for_hdfans_style_form() {
    let form = r#"<form action="takeupload.php">
<select name="medium_sel[4]"><option value="0">请选择一项</option>
<option value="21">BD原盘</option><option value="22">BD DIY</option>
<option value="23">BD Remux</option><option value="19">UHD Remux</option></select>
<select name="codec_sel[4]"><option value="0">请选择一项</option><option value="1">H.264/AVC</option></select>
<select name="audiocodec_sel[4]"><option value="0">请选择一项</option><option value="7">LPCM</option></select>
<select name="standard_sel[4]"><option value="0">请选择一项</option><option value="3">1080P</option></select>
</form>"#;
    let info = ReleaseInfo {
        name: "A.Touch.of.Zen.1971.Blu-ray.REMUX.1080p.AVC.LPCM.1.0-WScode".into(),
        ..Default::default()
    };
    let (fs, _picked, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "medium_sel"), Some("23"), "{notes:?}");
    assert_eq!(field_lookup(&fs, "audiocodec_sel"), Some("7"));
}

#[test]
fn fill_selects_maps_quality_and_type() {
    let form = r#"<form action="takeupload.php">
<input type="hidden" name="passkey" value="k">
<select name="type"><option value="0">请选择</option><option value="401">电影</option><option value="404">剧集</option><option value="405">综艺</option></select>
<select name="medium_sel[4]"><option value="0">请选择</option><option value="7">HDTV</option><option value="8">WEB-DL</option><option value="9">BluRay</option></select>
<select name="codec_sel[4]"><option value="0">请选择</option><option value="1">x264</option><option value="2">x265</option></select>
<select name="audiocodec_sel[4]"><option value="0">请选择</option><option value="1">AAC</option><option value="2">FLAC</option></select>
<select name="standard_sel[4]"><option value="0">请选择</option><option value="1">720p</option><option value="2">1080p</option></select>
<select name="team_sel[4]"><option value="0">请选择</option><option value="5">JING</option><option value="6">WiKi</option></select>
</form>"#;
    let (fs, _picked, notes) = build_upload_fields(&drill_release(), form, &["中字"]);
    let f = |k: &str| field_lookup(&fs, k).unwrap_or("").to_string();
    assert_eq!(f("type"), "404", "国产剧/全41集 → 剧集");
    assert_eq!(f("medium_sel"), "7", "HDTV");
    assert_eq!(f("codec_sel"), "1", "x264");
    assert_eq!(f("audiocodec_sel"), "1", "AAC");
    assert_eq!(f("standard_sel"), "2", "1080p");
    assert_eq!(f("team_sel"), "5", "名尾 -JING");
    assert!(notes.is_empty(), "全部配对成功不该有提示：{notes:?}");
}

#[test]
fn candidate_only_notice_is_reported_without_guessing_waitcheck() {
    assert!(
        candidate_only_notice("您的等级还不支持直接发布，本次发种会进入候选区等待审核").is_some()
    );
    assert!(
        candidate_only_notice("您的等級還不支援直接發布，本次發種會進入候選區等待審核").is_some()
    );
    assert!(candidate_only_notice("当前账号不支持直接發布，提交后進入候選區").is_some());
    // tjupt 的候选页标题是“添加候选”，提交地址带 isoffer=1；没有这句“进入候选区”提示。
    assert!(candidate_only_notice("<h1>添加候选</h1>").is_some());
    assert!(candidate_only_notice(
        r#"<form action="takeupload.php?isoffer=1"><input type="file" name="file"></form>"#
    )
    .is_some());
    assert!(candidate_only_notice("普通上传页").is_none());
    // 青蛙候选页表单：action="?new_offer=1"、id/name="compose"。
    assert!(candidate_only_notice(
        r#"<form id="compose" action="?new_offer=1" name="compose" method="post"><textarea name="body"></textarea></form>"#
    )
    .is_some());
    // 普通上传页导航里带候选链接不能被误判成候选表单页。
    assert!(candidate_only_notice(
        r#"<a href="offers.php?add_offer=1">添加候选</a><form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file"></form>"#
    )
    .is_none());
}

#[test]
fn candidate_fields_override_existing_waitcheck_zero() {
    let mut prep = mock_prepared_upload("https://target.example");
    prep.form_html = r#"<input type="checkbox" name="waitcheck" value="1">"#.into();
    prep.fields = vec![("waitcheck".into(), "0".into())];
    let fields = super::upload::candidate_fields(&prep).expect("有 waitcheck 复选框");
    assert_eq!(
        fields
            .iter()
            .find(|(name, _)| name == "waitcheck")
            .map(|(_, value)| value.as_str()),
        Some("1"),
        "页面已有 waitcheck=0 时必须改成 1，不能只补缺失字段"
    );
}

#[test]
fn candidate_submit_does_not_treat_formal_page_as_published() {
    let server = MockServer::start(|method, path| match (method, path) {
        ("POST", "/takeupload.php") => redirect_http_response(303, "/details.php?id=9&uploaded=1"),
        ("GET", "/details.php?id=9&uploaded=1") => raw_http_response(
            200,
            "<html><body><a href=\"download.php?id=9\">download</a>\
              <div>发布成功</div></body></html>"
                .as_bytes(),
        ),
        _ => raw_http_response(404, b"not found"),
    });
    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let mut prep = mock_prepared_upload(&server.base);
    prep.form_html =
        r#"<form id="compose"><input type="checkbox" name="waitcheck" value="1"></form>"#.into();

    let up = submit_upload_candidate_with_config(
        &test_config(),
        &target,
        &prep,
        b"torrent",
        "x.torrent",
        None,
    )
    .expect("候选模式必须返回结果，不能退回正式发布");

    assert!(up.candidate, "候选模式必须标记 candidate：{up:?}");
    assert!(up.uncertain, "没有候选证据时必须标未确认：{up:?}");
    assert!(up.message.contains("不能当正式发布"), "{}", up.message);
}

#[test]
fn candidate_submit_finds_detail_link_in_body() {
    let body = "<html><body><a href=\"/details.php?id=55\">候选详情</a>\
                <td class=\"rowhead\">候选种子</td></body></html>";
    let server = MockServer::start(move |method, path| match (method, path) {
        ("POST", "/takeupload.php") => raw_http_response(200, body.as_bytes()),
        _ => raw_http_response(404, b"not found"),
    });
    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let mut prep = mock_prepared_upload(&server.base);
    prep.form_html =
        r#"<form id="compose"><input type="checkbox" name="waitcheck" value="1"></form>"#.into();

    let up = submit_upload_candidate_with_config(
        &test_config(),
        &target,
        &prep,
        b"torrent",
        "x.torrent",
        None,
    )
    .expect("候选正文里的详情链接也要能定位");

    assert!(up.candidate, "{up:?}");
    assert_eq!(
        up.detail_url.as_deref(),
        Some(format!("{}/details.php?id=55", server.base).as_str())
    );
}

#[test]
fn candidate_only_page_blocks_publish_gate() {
    let info = drill_release();
    let rules = crate::gates::SiteRules::default();
    let mut prep = mock_prepared_upload("https://target.example");
    prep.fields = vec![
        ("name".into(), info.name.clone()),
        ("descr".into(), info.descr.clone()),
        ("technical_info".into(), info.mediainfo.clone()),
    ];
    // 提示通常在上传表单外；只扫 form 块会漏，必须能回退到整页。
    prep.form_html = r#"<html><body><p>您的等级还不支持直接发布，本次发种会进入候选区等待审核</p><form id="compose" action="takeupload.php"><input type="file" name="file"><textarea name="descr"></textarea></form></body></html>"#.into();
    let gates = evaluate_publish_gates("audiences", "观众", &rules, &prep, &info, None, false);
    let gate = gates
        .iter()
        .find(|gate| gate.gate == "G1 发布入口")
        .expect("候选区页面必须出现发布入口门禁");
    assert_eq!(gate.verdict, crate::gates::Verdict::Block, "{gate:?}");
    assert!(gate.message.contains("候选区"), "{gate:?}");

    let allowed = evaluate_publish_gates("audiences", "观众", &rules, &prep, &info, None, true);
    let gate = allowed
        .iter()
        .find(|gate| gate.gate == "G1 发布入口")
        .expect("候选提交也要保留发布入口门禁");
    assert_eq!(gate.verdict, crate::gates::Verdict::Pass, "{gate:?}");
    assert!(gate.message.contains("候选待审"), "{gate:?}");
}

#[test]
fn candidate_mode_requires_site_to_say_candidate_only() {
    let info = drill_release();
    let rules = crate::gates::SiteRules::default();
    let mut prep = mock_prepared_upload("https://target.example");
    prep.fields = vec![
        ("name".into(), info.name.clone()),
        ("descr".into(), info.descr.clone()),
        ("technical_info".into(), info.mediainfo.clone()),
    ];
    prep.form_html =
        r#"<form id="compose" action="takeupload.php"><input type="file" name="file"><textarea name="descr"></textarea></form>"#
            .into();
    let gates = evaluate_publish_gates("mock", "Mock", &rules, &prep, &info, None, true);
    assert!(
        gates.iter().any(|gate| {
            gate.gate == "G1 发布入口"
                && gate.verdict == crate::gates::Verdict::Block
                && gate.message.contains("明写")
        }),
        "普通上传页不能被 --candidate 强制降级成候选：{gates:?}"
    );
}

#[test]
fn custom_dropdown_scans_only_upload_form_block() {
    // 导航栏也可能用 ui-dropdown 做筛选；只认上传表单块，别把 nav_filter
    // 算成提交字段，也别让同名导航下拉的选项混进分类取值。
    let page = r#"<html><body>
<div class="ui-dropdown nav-dd"><input type="hidden" name="nav_filter" class="ui-dropdown-value" value="0">
<ul><li><a data-value="9">导航筛选项</a></li></ul></div>
<form id="compose" action="takeupload.php" method="post" enctype="multipart/form-data">
<input type="file" name="file"><textarea name="descr"></textarea>
<div class="ui-dropdown upload-dd"><input type="hidden" name="type" class="ui-dropdown-value" value="0">
<ul><li><a data-value="0">请选择</a></li><li><a data-value="402">剧集</a></li></ul></div>
</form></body></html>"#;
    assert_eq!(custom_dropdown_names(page), vec!["type".to_string()]);
    assert_eq!(
        select_options(page, "type"),
        vec![("402".to_string(), "剧集".to_string())]
    );
}

#[test]
fn custom_ui_dropdowns_are_parsed_and_filled() {
    // audiences 2026-12-04 现场：没有 <select>，选项在同名 hidden input
    // 后面的 <ul><li><a data-value> 里。旧解析只读 <select>，17 个字段里的
    // 分类/媒介/编码/音频/分辨率全是 0，门禁却误判成已命中。
    let form = r#"<form id="compose" action="takeupload.php" method="post" enctype="multipart/form-data">
<input type="file" name="file">
<input type="hidden" name="name" value="">
<textarea name="descr"></textarea>
<div class="ui-dropdown ui-dropdown--plain upload-dd upload-dd--type" data-mode="form">
<button type="button" class="ui-dropdown-trigger"><span class="ui-dropdown-trigger__text">请选择</span></button>
<input type="hidden" name="type" class="ui-dropdown-value" value="0">
<ul class="ddsubmenustyle ui-dropdown-list"><li class="is-selected"><a href="javascript:void(0)" data-value="0">请选择</a></li><li><a href="javascript:void(0)" data-value="401">电影</a></li><li><a href="javascript:void(0)" data-value="402">剧集</a></li></ul>
</div>
<div class="ui-dropdown upload-dd"><input type="hidden" name="medium_sel" class="ui-dropdown-value" value="0">
<ul class="ddsubmenustyle ui-dropdown-list"><li><a href="javascript:void(0)" data-value="0">请选择</a></li><li><a href="javascript:void(0)" data-value="1">Blu-ray 原盘</a></li><li><a href="javascript:void(0)" data-value="5">HDTV</a></li><li><a href="javascript:void(0)" data-value="10">WEB-DL</a></li></ul></div>
<div class="ui-dropdown upload-dd"><input type="hidden" name="codec_sel" class="ui-dropdown-value" value="0">
<ul class="ddsubmenustyle ui-dropdown-list"><li><a href="javascript:void(0)" data-value="0">请选择</a></li><li><a href="javascript:void(0)" data-value="1">H.264(AVC)</a></li><li><a href="javascript:void(0)" data-value="6">H.265(HEVC)</a></li></ul></div>
<div class="ui-dropdown upload-dd"><input type="hidden" name="audiocodec_sel" class="ui-dropdown-value" value="0">
<ul class="ddsubmenustyle ui-dropdown-list"><li><a href="javascript:void(0)" data-value="0">请选择</a></li><li><a href="javascript:void(0)" data-value="6">AAC</a></li><li><a href="javascript:void(0)" data-value="19">DTS-HD MA</a></li></ul></div>
<div class="ui-dropdown upload-dd"><input type="hidden" name="standard_sel" class="ui-dropdown-value" value="0">
<ul class="ddsubmenustyle ui-dropdown-list"><li><a href="javascript:void(0)" data-value="0">请选择</a></li><li><a href="javascript:void(0)" data-value="1">1080p</a></li><li><a href="javascript:void(0)" data-value="5">4K</a></li></ul></div>
</form>"#;
    assert_eq!(
        select_options(form, "medium_sel"),
        vec![
            ("1".to_string(), "Blu-ray 原盘".to_string()),
            ("5".to_string(), "HDTV".to_string()),
            ("10".to_string(), "WEB-DL".to_string()),
        ]
    );
    assert!(select_names(form).iter().any(|n| n == "type"));
    let (fs, _picked, notes) = build_upload_fields(&drill_release(), form, &[]);
    let f = |k: &str| field_lookup(&fs, k).unwrap_or("").to_string();
    assert_eq!(f("type"), "402", "国产剧 → 剧集：{notes:?}");
    assert_eq!(f("medium_sel"), "5", "HDTV：{notes:?}");
    assert_eq!(f("codec_sel"), "1", "x264：{notes:?}");
    assert_eq!(f("audiocodec_sel"), "6", "AAC：{notes:?}");
    assert_eq!(f("standard_sel"), "1", "1080p：{notes:?}");
    assert_eq!(
        select_option_meta(form, "type", "402"),
        Some(("剧集".to_string(), String::new()))
    );
}

#[test]
fn fill_secondary_category_for_ptsbao_style() {
    // ptsbao 实测：source_sel 不是片源，是 type 的二级分类（剧集-大陆/美剧/电影-4K）。
    let form = r#"<form action="takeupload.php">
<select name="type"><option value="0">请选择</option><option value="401">电影</option><option value="402">剧集</option></select>
<select name="source_sel[1]"><option value="0">请选择</option><option value="23">剧集-大陆</option><option value="25">剧集-美剧</option><option value="4">电影-WEB-DL</option><option value="92">电影-4K</option><option value="3">电影-1080</option></select>
</form>"#;
    let tv = ReleaseInfo {
        name: "The.Story.Of.Ming.Lan.2018.WEB-DL.4k.H265.60fps.10bit.AAC-HDSWEB".into(),
        subtitle: "知否知否应是绿肥红瘦 全73集|主演：赵丽颖 冯绍峰".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&tv, form, &[]);
    assert_eq!(field_lookup(&fs, "type"), Some("402"), "{notes:?}");
    assert_eq!(
        field_lookup(&fs, "source_sel"),
        Some("23"),
        "国产剧全N集 → 剧集-大陆：{notes:?}"
    );

    // 电影按分辨率归子类，不是按片源
    let movie = ReleaseInfo {
        name: "Movie.2024.2160p.BluRay.x265-GRP".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&movie, form, &[]);
    assert_eq!(field_lookup(&fs, "type"), Some("401"), "{notes:?}");
    assert_eq!(
        field_lookup(&fs, "source_sel"),
        Some("92"),
        "2160p → 电影-4K：{notes:?}"
    );
}

#[test]
fn secondary_category_detection_ignores_medium_hyphens() {
    let medium = vec![
        ("7".into(), "Blu-ray".into()),
        ("8".into(), "UHD Blu-ray".into()),
        ("9".into(), "WEB-DL".into()),
    ];
    assert!(!looks_like_secondary_category(&medium));
    let category = vec![
        ("23".into(), "剧集-大陆".into()),
        ("25".into(), "剧集-美剧".into()),
        ("92".into(), "电影-4K".into()),
    ];
    assert!(looks_like_secondary_category(&category));
}

#[test]
fn secondary_category_skips_region_source_sel() {
    // 别的站 source_sel 是地区（内地/香港），不能按「剧集-」前缀硬套。
    let form = r#"<select name="type"><option value="0">请选择</option><option value="402">剧集</option></select>
<select name="source_sel[4]"><option value="0">请选择</option><option value="1">内地</option><option value="2">香港</option></select>"#;
    let info = ReleaseInfo {
        name: "国产剧.2024.1080p.WEB-DL.x264-GRP".into(),
        subtitle: "全40集".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "source_sel"), Some("1"), "{notes:?}");
    assert!(
        !notes.iter().any(|n| n.contains("二级分类")),
        "地区下拉不该报二级分类：{notes:?}"
    );
}

#[test]
fn fill_selects_notes_when_token_unmatched() {
    let form = r#"<select name="medium_sel[4]"><option value="0">请选择</option><option value="9">BluRay</option></select>"#;
    let info = ReleaseInfo {
        name: "Show.S01.HDTV.1080p".into(),
        ..Default::default()
    };
    let (_fs, _p, notes) = build_upload_fields(&info, form, &[]);
    assert!(
        notes
            .iter()
            .any(|n| n.contains("medium_sel") && n.contains("HDTV")),
        "HDTV 配不上 BluRay 选项要点名：{notes:?}"
    );
    // 没有质量词元的名字不该有提示
    let (_fs, _p, notes2) = build_upload_fields(
        &ReleaseInfo {
            name: "Plain".into(),
            ..Default::default()
        },
        form,
        &[],
    );
    assert!(notes2.is_empty(), "{notes2:?}");
}

#[test]
fn medium_plain_bluray_without_uhd_picks_plain_label() {
    let form = r#"<select name="medium_sel[4]"><option value="0">请选择</option><option value="1">Blu-ray</option><option value="10">UHD Blu-ray</option></select>"#;
    let info = ReleaseInfo {
        name: "The.Machinist.2004.BluRay.1080p.TrueHD.5.1.x265-BeiTai".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "medium_sel"), Some("1"), "{notes:?}");
}

#[test]
fn bdrip_x264_uses_mediainfo_for_encode_and_resolution() {
    // 藏宝阁实测拒绝：标题只有 BDRip X264，媒介/分辨率都没填。
    let form = r#"<form action="takeupload.php">
<select name="medium_sel[4]"><option value="0">请选择</option><option value="9">UHD</option><option value="8">Remux</option><option value="7">Blu-ray</option><option value="6">WEB-DL</option><option value="5">UHDTV</option><option value="4">HDTV</option><option value="3">Encode</option><option value="2">DVD</option></select>
<select name="codec_sel[4]"><option value="0">请选择</option><option value="9">AV1</option><option value="8">HEVC</option><option value="6">AVC</option></select>
<select name="audiocodec_sel[4]"><option value="0">请选择</option><option value="5">DDP</option><option value="4">AAC</option><option value="3">DTS</option><option value="2">AC3</option></select>
<select name="standard_sel[4]"><option value="0">请选择</option><option value="7">4320p</option><option value="6">2160p</option><option value="5">1440p</option><option value="4">1080p</option><option value="3">720p</option><option value="2">540p</option><option value="1">480P</option></select>
</form>"#;
    let info = ReleaseInfo {
            name: "Quick Change 1990 BDRip X264 iNT-TLF".into(),
            mediainfo: "Video\nWidth                                    : 1 290 pixels\nHeight                                   : 696 pixels\nAudio\nFormat                                   : AC-3\n".into(),
            ..Default::default()
        };
    let (fs, _picked, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "medium_sel"), Some("3"), "{notes:?}");
    assert_eq!(field_lookup(&fs, "standard_sel"), Some("3"), "{notes:?}");
    assert_eq!(field_lookup(&fs, "codec_sel"), Some("6"), "{notes:?}");
    assert_eq!(field_lookup(&fs, "audiocodec_sel"), Some("2"), "{notes:?}");
}

#[test]
fn resolution_from_mediainfo_handles_cropped_frames() {
    assert_eq!(
        resolution_from_mediainfo("Width : 1 920 pixels\nHeight : 800 pixels"),
        Some("1080p")
    );
    assert_eq!(
        resolution_from_mediainfo("Width : 3 840 pixels\nHeight : 1 600 pixels"),
        Some("2160p")
    );
    assert_eq!(
        resolution_from_mediainfo("Width : 1 280 pixels\nHeight : 720 pixels"),
        Some("720p")
    );
}

#[test]
fn medium_compound_token_fills_uhd_bluray_option() {
    let form = r#"<select name="medium_sel[4]"><option value="0">请选择</option><option value="1">Blu-ray</option><option value="10">UHD Blu-ray</option><option value="3">Remux</option></select>"#;
    let info = ReleaseInfo {
            name: "Star.Wars.Episode.IX.The.Rise.of.Skywalker.2019.UHD.BluRay.1080p.x265.10bit.DDP.7.1.MNHDR-FRDS.mkv".into(),
            ..Default::default()
        };
    let (fs, _p, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "medium_sel"), Some("10"), "{notes:?}");
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn audio_aliases_match_real_site_labels() {
    // luckpt 实测选项文案
    let opts: Vec<(String, String)> = vec![
        ("11".into(), "TrueHD Atmos".into()),
        ("16".into(), "DTS-HD MA".into()),
        ("14".into(), "TrueHD".into()),
        ("12".into(), "DDP/E-AC3".into()),
        ("8".into(), "DD/AC3".into()),
        ("6".into(), "AAC".into()),
        ("3".into(), "DTS".into()),
    ];
    // DDP → DD+/E-AC3 一类（EC3/EAC3 别名走 fill 路径，见 audio_alias_fill_from_title）
    assert_eq!(match_option(&opts, "DDP").as_deref(), Some("12"));
    // DTS-HD MA → DTS-HD MA
    assert_eq!(match_option(&opts, "DTS-HD MA").as_deref(), Some("16"));
    // TrueHD → TrueHD（不带 Atmos 不抢 Atmos 标签）
    assert_eq!(match_option(&opts, "TrueHD").as_deref(), Some("14"));
}

#[test]
fn audio_alias_fill_from_title() {
    let form = r#"<select name="audiocodec_sel[4]"><option value="0">请选择</option><option value="16">DTS-HD MA</option><option value="12">DDP/E-AC3</option><option value="14">TrueHD</option></select>"#;
    let info = ReleaseInfo {
        name: "Dark.City.1998.DC.BluRay.1080p.2Audio.DTS-HD.MA.7.1.x265.10bit-BeiTai".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "audiocodec_sel"), Some("16"), "{notes:?}");
    let info2 = ReleaseInfo {
        name: "Show.2020.1080p.BluRay.EC3.5.1-x265-GRP".into(),
        ..Default::default()
    };
    let (fs2, _p2, notes2) = build_upload_fields(&info2, form, &[]);
    assert_eq!(
        field_lookup(&fs2, "audiocodec_sel"),
        Some("12"),
        "{notes2:?}"
    );
}

#[test]
fn truehd_atmos_in_mediainfo_upgrades_plain_truehd_option() {
    // LongPT 自动审核现场：标题只写 TrueHD.7.1，MediaInfo 的 Commercial name 写
    // Dolby TrueHD with Dolby Atmos；站点要求选 TrueHD Atmos（value=9），不能选 TrueHD(19)。
    let form = r#"<select name="audiocodec_sel[4]"><option value="0">请选择一项</option><option value="19">TrueHD</option><option value="9">TrueHD Atmos</option><option value="3">DTS-HD MA</option></select>"#;
    let info = ReleaseInfo {
        name: "Groundhog.Day.1993.UHD.BluRay.2160p.x265.10bit.HDR.TrueHD.7.1.mUHD-FRDS".into(),
        mediainfo: "Audio #1\nFormat : MLP FBA 16-ch\nCommercial name : Dolby TrueHD with Dolby Atmos\nLanguage : English".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "audiocodec_sel"), Some("9"), "{notes:?}");

    // 没有 Atmos 证据时继续选普通 TrueHD；站点没有 Atmos 档时也退回 TrueHD。
    let plain = ReleaseInfo {
        mediainfo: "Audio #1\nFormat : MLP FBA 16-ch\nCommercial name : Dolby TrueHD".into(),
        ..Default::default()
    };
    let (fs_plain, _p, notes_plain) = build_upload_fields(&plain, form, &[]);
    assert_eq!(
        field_lookup(&fs_plain, "audiocodec_sel"),
        Some("19"),
        "{notes_plain:?}"
    );
    let no_atmos_option = r#"<select name="audiocodec_sel[4]"><option value="0">请选择一项</option><option value="19">TrueHD</option></select>"#;
    let (fs_fallback, _p, notes_fallback) = build_upload_fields(&info, no_atmos_option, &[]);
    assert_eq!(
        field_lookup(&fs_fallback, "audiocodec_sel"),
        Some("19"),
        "{notes_fallback:?}"
    );
}

#[test]
fn resolution_case_and_i_variants_normalize() {
    let opts: Vec<(String, String)> = vec![
        ("8".into(), "1080p".into()),
        ("9".into(), "1080i".into()),
        ("10".into(), "720p".into()),
    ];
    // 大小写归一：1080P / 1080p 同选项
    assert_eq!(match_option(&opts, "1080P").as_deref(), Some("8"));
    assert_eq!(match_option(&opts, "1080p").as_deref(), Some("8"));
    assert_eq!(match_option(&opts, "1080I").as_deref(), Some("9"));
    assert_eq!(match_option(&opts, "1080i").as_deref(), Some("9"));
}

#[test]
fn episode_marker_picks_tv_not_movie() {
    let form = r#"<select name="type"><option value="0">请选择</option><option value="401">电影</option><option value="402">电视剧</option><option value="405">动漫</option></select>"#;
    // 带 E01-E21 集数特征 → 唯一定位电视剧，不判歧义
    let info = ReleaseInfo {
        name: "白色巨塔.E01-E21.2003.1080p.HDTV.x265.AC3-FRDS".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "type"), Some("402"), "{notes:?}");
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn movie_with_year_no_episode_stays_movie() {
    let form = r#"<select name="type"><option value="0">请选择</option><option value="401">电影</option><option value="402">电视剧</option></select>"#;
    // 无集数特征的年份电影 → 电影，不误伤成剧集
    let info = ReleaseInfo {
        name: "Dark.City.1998.DC.BluRay.1080p.DTS-HD.MA.7.1.x265-BeiTai".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "type"), Some("401"), "{notes:?}");
}

#[test]
fn upload_descr_strips_inline_event_handlers() {
    // WAF 实测：真实上传也会被 on* 属性拦（luckpt 403）；提交前统一剥掉
    let form = r#"<form action="takeupload.php"><input type="file" name="file"><textarea name="descr"></textarea></form>"#;
    let info = ReleaseInfo {
        name: "T".into(),
        descr: r#"<img src="http://x/y.jpg" onload="Scale(this)" onclick="Preview(this)">正文"#
            .into(),
        ..Default::default()
    };
    let (fs, _p, _n) = build_upload_fields(&info, form, &[]);
    let d = field_lookup(&fs, "descr").unwrap_or("");
    assert!(!d.contains("onload") && !d.contains("onclick"), "{d}");
    assert!(d.contains("正文") && d.contains("y.jpg"), "{d}");
}

#[test]
fn post_title_normalization() {
    assert_eq!(
        norm_post_title("Dark City 1998 DC BluRay 1080p-BeiTai"),
        norm_post_title("dark.city.1998.dc.bluray.1080p.beitai")
    );
    assert_ne!(
        norm_post_title("Dark City 1998"),
        norm_post_title("Dark City 1999")
    );
}

#[test]
fn site_title_badges_are_stripped_before_matching() {
    let want = "The Disguiser Complete HDTV 1080p AAC x264-JING";
    let got = "The Disguiser Complete HDTV 1080p AAC x264-JING [免费] 剩余时间：23时59分钟";
    assert_eq!(strip_site_title_badges(got), want);
    assert_eq!(
        norm_post_title(strip_site_title_badges(got)),
        norm_post_title(want)
    );
    // 正常不带促销后缀的标题不能误裁
    assert_eq!(strip_site_title_badges(want), want);
    // 多个角标的顺序和内置列表不同时，要裁在标题里最早出现的那个角标上
    assert_eq!(
        strip_site_title_badges("Some Pack 2020 1080p [2X] [Free]"),
        "Some Pack 2020 1080p"
    );
    assert_eq!(
        strip_site_title_badges("Some Pack 2020 1080p [50%] [Promotion] 剩余时间：1时"),
        "Some Pack 2020 1080p"
    );
    // SBPT 的合并促销角标是繁体「[2X 50%] 剩餘時間」；旧列表只认 [50%]，
    // 会把标题裁成半截，导致 existed 真重复被误判。
    assert_eq!(
        strip_site_title_badges(
            "Ghajini 2008 1080p BluRay x264 DTS-CMCT [2X 50%] 剩餘時間：26天23時"
        ),
        "Ghajini 2008 1080p BluRay x264 DTS-CMCT"
    );
    // 13city 的合并角标：[2X免费] 不能因为包含 [免费] 被裁成半截
    assert_eq!(
            strip_site_title_badges(
                "Agatha Christies Poirot S01-S13 Collection 1080p Bluray x265 10bit MNHD-FRDS [2X免费] 剩余时间：23时59分钟"
            ),
            "Agatha Christies Poirot S01-S13 Collection 1080p Bluray x265 10bit MNHD-FRDS"
        );
    // 角标在最前面时没有可返回的标题前缀，保持原样
    assert_eq!(
        strip_site_title_badges("[Free] Some Pack 2020 1080p"),
        "[Free] Some Pack 2020 1080p"
    );
}

#[test]
fn mediainfo_nbsp_is_normalized() {
    let s = normalize_mediainfo("Duration\u{a0}\u{a0}: 2 h\r\nWidth\u{a0}: 1920");
    assert!(s.contains("Duration  : 2 h") && !s.contains('\u{a0}') && !s.contains('\r'));
}

#[test]
fn mediainfo_completeness_requires_duration_and_dimensions() {
    assert!(mediainfo_is_complete(
        "General
Duration : 47 min
Video
Width : 1920 pixels
Height : 1080 pixels"
    ));
    assert!(!mediainfo_is_complete(
        "General
Format : MPEG-4
Video
Format : AVC"
    ));
}

#[test]
fn mediainfo_completeness_ignores_menu_id_inside_video() {
    // m2ts 的 MediaInfo 紧凑报告会在 Video 段里带一行 `Menu ID : ...`；
    // 这行不是新的 Menu 段，不能让后面的 Width/Height 被漏读。
    assert!(mediainfo_is_complete(
        "General
Duration : 2 h 30 min
Video
ID : 4113
Menu ID : 1 (0x1)
Format : AVC
Width : 1920 pixels
Height : 1080 pixels"
    ));
}

#[test]
fn mediainfo_menu_id_does_not_hide_chinese_tracks() {
    let info = ReleaseInfo {
        mediainfo: "Audio #1
Menu ID : 1 (0x1)
Language : English
Audio #2
Menu ID : 1 (0x1)
Language : Chinese
Text #1
Menu ID : 1 (0x1)
Language : Chinese"
            .into(),
        ..Default::default()
    };
    assert!(info.has_chinese_audio());
    assert!(info.has_english_audio());
    assert!(info.has_chinese_subs());
}

#[test]
fn chinese_text_track_counts_as_subs() {
    let info = ReleaseInfo {
        mediainfo: "Text #1
Language : Chinese
Title : 简体中文"
            .into(),
        ..Default::default()
    };
    assert!(info.has_chinese_subs());
    let only_english = ReleaseInfo {
        mediainfo: "Text #1
Language : English"
            .into(),
        ..Default::default()
    };
    assert!(!only_english.has_chinese_subs());
}

#[test]
fn bluray_remux_maps_to_remux_option() {
    let form = r#"<select name="medium_sel[4]"><option value="0">请选择</option><option value="1">Blu-ray</option><option value="2">Remux</option><option value="3">Encode</option></select>"#;
    let info = ReleaseInfo {
        name: "A Touch of Zen 1971 Blu-ray REMUX 1080p AVC LPCM".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "medium_sel"), Some("2"), "{notes:?}");
}

#[test]
fn qingwa_remux_title_and_tag_are_fixed() {
    let form = r#"<input type="text" name="name" value="">
<select name="source_sel[4]"><option value="0">请选择</option><option value="1">UHD Blu-ray</option><option value="8">Blu-ray</option><option value="9">Remux</option><option value="10">Encode</option></select>
<label><input type="checkbox" name="tags[4][]" value="15" />Remux</label>"#;
    let info = ReleaseInfo {
        name: "A Touch of Zen 1971 1080p Blu-ray REMUX AVC LPCM 1.0-WScode".into(),
        ..Default::default()
    };
    let tags = wanted_tags(&info);
    assert!(tags.contains(&"Remux"), "Remux 没进想勾的标签：{tags:?}");
    let (fs, picked, notes) = build_upload_fields_for_site(&info, form, &tags, "qingwa");
    assert_eq!(
        field_lookup(&fs, "name"),
        Some("A Touch of Zen 1971 1080p BluRay REMUX AVC LPCM 1.0-WScode"),
        "{notes:?}"
    );
    assert_eq!(field_lookup(&fs, "source_sel[4]"), Some("9"), "{notes:?}");
    assert!(
        picked.contains(&"Remux".to_string()),
        "Remux 标签没勾上：{picked:?}"
    );
}

#[test]
fn qingwa_quotes_thanks_and_strips_encoded_params() {
    let form = r#"<form action="takeupload.php">
<input type="text" name="name" value="">
<textarea name="descr"></textarea>
</form>"#;
    let info = ReleaseInfo {
        name: "The Disguiser S01 2015 1080p HDTV x264 AAC-JING".into(),
        descr: "转载资源，感谢原发布者，感谢分享！！！\n\n\
[img]https://img3.pixhost.to/images/7457/815477628_descr-1.jpg[/img]\n\n\
※※※※※※※　影片信息　※※※※※※※\n\n\
◎中文片名  伪装者\n\n\
※※※※※※※　编码参数　※※※※※※※\n\n\
Quote:\n\n\
General\n\n\
Format : AVC\n\n\
※※※※※※※　视频截图　※※※※※※※\n\n\
[img]https://img3.pixhost.to/images/7457/815477723_descr-2.jpg[/img]\n\n\
[quote][b]条目链接[/b]\nIMDb：https://www.imdb.com/title/tt5154296/[/quote]"
            .into(),
        ..Default::default()
    };
    let (fs, _picked, _notes) = build_upload_fields_for_site(&info, form, &[], "qingwa");
    let descr = field_lookup(&fs, "descr").expect("descr");
    assert!(
        descr.starts_with("[quote]转载资源，感谢原发布者，感谢分享！！！[/quote]"),
        "{descr}"
    );
    assert!(!descr.contains("编码参数"), "{descr}");
    assert!(!descr.contains("Quote:"), "{descr}");
    assert!(!descr.contains("General"), "{descr}");
    assert!(descr.contains("视频截图"), "{descr}");
    assert!(descr.contains("tt5154296"), "{descr}");
    assert_eq!(descr.matches("[img]").count(), 2, "{descr}");
}

#[test]
fn qingwa_does_not_double_quote_already_quoted_thanks() {
    let form = r#"<form action="takeupload.php">
<input type="text" name="name" value="">
<textarea name="descr"></textarea>
</form>"#;
    let info = ReleaseInfo {
        name: "The Disguiser S01 2015 1080p HDTV x264 AAC-JING".into(),
        descr: "[quote]转载资源，感谢原发布者，感谢分享！！！[/quote]\n\n[img]https://img3.pixhost.to/images/1/poster.jpg[/img]".into(),
        ..Default::default()
    };
    let (fs, _picked, _notes) = build_upload_fields_for_site(&info, form, &[], "qingwa");
    let descr = field_lookup(&fs, "descr").expect("descr");
    assert_eq!(descr.matches("[quote]").count(), 1, "{descr}");
    assert!(descr.contains("[img]https://img3.pixhost.to/images/1/poster.jpg[/img]"));
}

#[test]
fn qingwa_quotes_crlf_thanks_and_explanation_paragraphs() {
    let form = r#"<form action="takeupload.php">
<input type="text" name="name" value="">
<textarea name="descr"></textarea>
</form>"#;
    for first in [
        "感谢原发布者，感谢分享！！！",
        "说明：转载资源，请勿用于商业用途",
    ] {
        let info = ReleaseInfo {
            name: "The Disguiser S01 2015 1080p HDTV x264 AAC-JING".into(),
            descr: format!("{first}\r\n\r\n[img]https://img3.pixhost.to/images/1/poster.jpg[/img]\r\n\r\n◎译名 伪装者"),
            ..Default::default()
        };
        let (fs, _picked, _notes) = build_upload_fields_for_site(&info, form, &[], "qingwa");
        let descr = field_lookup(&fs, "descr").expect("descr");
        assert!(
            descr.starts_with(&format!("[quote]{first}[/quote]")),
            "{descr}"
        );
        assert!(descr.contains("◎译名 伪装者"), "{descr}");
    }
}

#[test]
fn qingwa_poster_first_keeps_leading_thanks_quote() {
    let rules = crate::gates::SiteRules {
        poster_first: Some(true),
        ..Default::default()
    };
    let descr = "[quote]转载资源，感谢原发布者，感谢分享！！！[/quote]\n\n\
影片信息。\n\n\
[img]https://img3.pixhost.to/images/1/poster.jpg[/img]\n\n\
[img]https://img3.pixhost.to/images/1/shot.jpg[/img]";
    let mut prep = prep_with_descr(descr, None);
    prep.form_url = "https://qingwapt.com/takeupload.php".into();
    apply_site_rules_tail(&mut prep, &rules);
    assert_eq!(
        submitted_descr(&prep, ""),
        "[quote]转载资源，感谢原发布者，感谢分享！！！[/quote]\n\n\
[img]https://img3.pixhost.to/images/1/poster.jpg[/img]\n\n\
影片信息。\n\n\
[img]https://img3.pixhost.to/images/1/shot.jpg[/img]"
    );
}

#[test]
fn agsvpt_strips_encoded_params_but_keeps_thanks_unquoted() {
    let form = r#"<form action="takeupload.php">
<input type="text" name="name" value="">
<textarea name="descr"></textarea>
</form>"#;
    let info = ReleaseInfo {
        name: "The Disguiser S01 2015 1080p HDTV x264 AAC-JING".into(),
        descr: "转载资源，感谢原发布者，感谢分享！！！\n\n\
※※※※※※※　编码参数　※※※※※※※\n\n\
Quote:\n\n\
General\n\n\
Format : AVC\n\n\
※※※※※※※　视频截图　※※※※※※※\n\n\
[img]https://img3.pixhost.to/images/1/shot.jpg[/img]"
            .into(),
        ..Default::default()
    };
    let (fs, _picked, _notes) = build_upload_fields_for_site(&info, form, &[], "agsvpt");
    let descr = field_lookup(&fs, "descr").expect("descr");
    assert!(!descr.contains("编码参数"), "{descr}");
    assert!(!descr.contains("Quote:"), "{descr}");
    assert!(descr.starts_with("转载资源"), "{descr}");
    assert!(descr.contains("视频截图"), "{descr}");
}

#[test]
fn checkbox_exact_label_beats_prefix_match() {
    let form = r#"<input type="checkbox" name="tags[4][]" value="1" />HDR10<input type="checkbox" name="tags[4][]" value="2" />HDR10+"#;
    let got = match_checkboxes(form, "HDR10");
    assert_eq!(got, vec![("tags[4][]".to_string(), "1".to_string())]);
}

#[test]
fn chinese_prefix_title_is_trimmed_only_when_english_exists() {
    assert_eq!(
        normalize_release_title("[雄狮少年].I.Am.What.I.Am.2021.CHN.BluRay.1080p-GRP"),
        "I.Am.What.I.Am.2021.CHN.BluRay.1080p-GRP"
    );
    assert_eq!(
        normalize_release_title("武状元苏乞儿.King.of.Beggars.1992.BluRay.1080p-GRP"),
        "King.of.Beggars.1992.BluRay.1080p-GRP"
    );
    assert_eq!(
        normalize_release_title("纯中文标题.2018.1080p"),
        "纯中文标题.2018.1080p"
    );
    // 中文名后面直接跟技术词时，不能把中文名裁掉；白色巨塔实测曾生成「p HDTV…」
    assert_eq!(
        normalize_release_title("白色巨塔.E01-E21.2003.1080p.HDTV.x265.AC3￡cXcY@FRDS"),
        "白色巨塔.E01-E21.2003.1080p.HDTV.x265.AC3￡cXcY@FRDS"
    );
}

#[test]
fn release_tech_tokens_are_reordered_in_place() {
    assert_eq!(
        normalize_release_title_for("The.Disguiser.Complete.HDTV.1080p.AAC.x264-JING", true),
        "The.Disguiser.1080p.HDTV.x264.AAC-JING"
    );
    assert_eq!(
        normalize_release_title_for(
            "The Story Of Ming Lan 2018 WEB-DL 4k H265 60fps 10bit AAC-HDSWEB",
            true
        ),
        "The Story Of Ming Lan 2018 4k 60fps WEB-DL H265 10bit AAC-HDSWEB"
    );
    assert_eq!(
        normalize_release_title_for(
            "Agatha Christies Poirot S01-S13 Collection Bluray 1080p x265 10bit MNHD-FRDS",
            true
        ),
        "Agatha Christies Poirot S01-S13 Collection 1080p Bluray x265 10bit MNHD-FRDS"
    );
    // 中文前缀里的合集季范围不能丢：Mad Men 合集曾从 S01-S07 掉成 S07
    assert_eq!(
        normalize_release_title_for(
            "广告狂人S01-S07.Mad.Men.2007-2014.1080p.Blu-ray.x265.AC3￡cXcY@FRDS",
            true
        ),
        "Mad.Men.S01-S07.2007-2014.1080p.Blu-ray.x265.AC3￡cXcY@FRDS"
    );
    assert_eq!(
        season_range("广告狂人S01-S07.Mad.Men"),
        Some("S01-S07".to_string())
    );
    assert_eq!(season_range("Mad.Men.S07"), None);
    // 技术词之后的末段整体保留在最后，不要被挪到标题主体前面
    assert_eq!(
        normalize_release_title_for(
            "S07 Mad Men 2007-2014 1080p Blu-ray x265 AC3￡cXcY@FRDS",
            true
        ),
        "S07 Mad Men 2007-2014 1080p Blu-ray x265 AC3￡cXcY@FRDS"
    );
    // 地区、声道/音频细节跟着技术顺序走，压制组仍在最后
    assert_eq!(
        normalize_release_title_for(
            "Coraline.2009.1080p.USA.Blu-ray.AVC.DTS-HD.MA.5.1-PIXELPOLICE",
            true
        ),
        "Coraline.2009.1080p.Blu-ray.USA.AVC.DTS-HD.MA.5.1-PIXELPOLICE"
    );
    // 技术词之后不认识的字样（2Audio、MNHD-FRDS）整体留在最后
    assert_eq!(
        normalize_release_title_for(
            "Stephen.Chow.1988-2017.BluRay.1080p.x265.10bit.2Audio.MNHD-FRDS",
            true
        ),
        "Stephen.Chow.1988-2017.1080p.BluRay.x265.10bit.2Audio.MNHD-FRDS"
    );
    // 方括号中文前缀先按既有规则去掉，再重排技术参数
    assert_eq!(
            normalize_release_title_for(
                "[人民的名义].In.the.Name.of.People.2017.S01.Complete.2160p.60fps.WEB-DL.HEVC.10bit.AAC-QHstudIo",
                true
            ),
            "In.the.Name.of.People.2017.S01.2160p.60fps.WEB-DL.HEVC.10bit.AAC-QHstudIo"
        );
}

#[test]
fn reorder_release_title_preserves_trailing_bracket_tag() {
    assert_eq!(
        reorder_release_title("The.Show.BluRay.1080p.x264.[中字]", false),
        "The.Show.1080p.BluRay.x264.[中字]"
    );
}

#[test]
fn reorder_release_title_preserves_prefix_bracket_tag() {
    assert_eq!(
        reorder_release_title("[标签.A].The.Show.BluRay.1080p.x264", false),
        "[标签.A].The.Show.1080p.BluRay.x264"
    );
}

#[test]
fn reorder_release_title_reorders_inverted_parameters_and_removes_complete() {
    assert_eq!(
        reorder_release_title("[中字].The.Show.Complete.x264.BluRay.1080p", true),
        "[中字].The.Show.1080p.BluRay.x264"
    );
}

#[test]
fn normalize_release_title_for_spaces_ma_audio_tail() {
    assert_eq!(
        normalize_release_title_for(
            "The.Talented.Mr..Ripley.1999.BluRay.1080p.DTS-HD.MA5.1.x265.10bit-BeiTai",
            false
        ),
        "The.Talented.Mr.Ripley.1999.1080p.BluRay.x265.10bit.DTS-HD.MA 5.1-BeiTai"
    );
}

#[test]
fn reorder_release_title_keeps_group_after_split_audio_tail() {
    // 源名 `DTS-HD.MA5.1.x265.10bit-BeiTai` 会把 MA5.1 留成 tail；
    // 组名必须在 tail 之后，不能写成 `DTS-HD-BeiTai MA5.1`。
    assert_eq!(
        reorder_release_title(
            "The.Talented.Mr..Ripley.1999.BluRay.1080p.DTS-HD.MA5.1.x265.10bit-BeiTai",
            false
        ),
        "The.Talented.Mr.Ripley.1999.1080p.BluRay.x265.10bit.DTS-HD.MA5.1-BeiTai"
    );
}

#[test]
fn longpt_and_city13_move_region_before_source() {
    // 实站标题：Coraline 2009 1080p USA Blu-ray AVC DTS-HD MA 5.1-PIXELPOLICE。
    // 通用重排会先排片源再排地区；LongPT、13City 要把地区挪回片源前。
    for site in ["longpt", "city13"] {
        assert_eq!(
            normalize_title_for_site(
                "Coraline 2009 1080p Blu-ray USA AVC DTS-HD MA 5.1-PIXELPOLICE",
                site
            ),
            "Coraline 2009 1080p USA Blu-ray AVC DTS-HD MA 5.1-PIXELPOLICE"
        );
    }
    // 地区本来就在片源前时不动；其他站也不跟着改。
    assert_eq!(
        normalize_title_for_site(
            "Coraline 2009 1080p USA Blu-ray AVC DTS-HD MA 5.1-PIXELPOLICE",
            "longpt"
        ),
        "Coraline 2009 1080p USA Blu-ray AVC DTS-HD MA 5.1-PIXELPOLICE"
    );
    assert_eq!(
        normalize_title_for_site(
            "Coraline 2009 1080p Blu-ray USA AVC DTS-HD MA 5.1-PIXELPOLICE",
            "other"
        ),
        "Coraline 2009 1080p Blu-ray USA AVC DTS-HD MA 5.1-PIXELPOLICE"
    );
}

#[test]
fn tjupt_strips_unambiguous_region_from_english_name() {
    // 北洋园把国家填在 district，英文名里不再重复 USA。
    assert_eq!(
        normalize_title_for_site(
            "Coraline 2009 1080p Blu-ray USA AVC DTS-HD MA 5.1-PIXELPOLICE",
            "tjupt"
        ),
        "Coraline 2009 1080p Blu-ray AVC DTS-HD MA 5.1-PIXELPOLICE"
    );
    // `Us` 可能本身就是片名，不能当地区删掉。
    assert_eq!(
        normalize_title_for_site("Us 2019 1080p Blu-ray AVC DTS-HD MA 5.1-GRP", "tjupt"),
        "Us 2019 1080p Blu-ray AVC DTS-HD MA 5.1-GRP"
    );
}

#[test]
fn longpt_region_reorder_preserves_spaces_inside_bracket_token() {
    assert_eq!(
        normalize_title_for_site("Movie [TAG  A] 1080p Blu-ray USA AVC", "longpt"),
        "Movie [TAG  A] 1080p USA Blu-ray AVC"
    );
    assert_eq!(
        normalize_title_for_site("[TAG  A].Movie.1080p.BluRay.USA.x264", "longpt"),
        "[TAG  A].Movie.1080p.USA.BluRay.x264"
    );
}

#[test]
fn hdr10_tag_detected_from_uhd_title() {
    let info = ReleaseInfo {
        name: "Movie.2024.2160p.UHD.BluRay.HDR10.x265-GRP".into(),
        ..Default::default()
    };
    assert!(wanted_tags(&info).contains(&"HDR10"));

    let sdr = ReleaseInfo {
        name: "Movie.2018.1080p.BluRay.x265-GRP".into(),
        mediainfo: "Video\nHDR format : HDR10".into(),
        ..Default::default()
    };
    assert!(!wanted_tags(&sdr).contains(&"HDR10"));
}

#[test]
fn longpt_site_tags_add_high_frame_and_hdr() {
    // LongPT 自动审核明确点名：60fps 要勾「高帧」，1080p HDR 也要勾「HDR」。
    // 1080p 不在通用 HDR10 分支，所以由站点包装补，其他站不跟着变。
    let info = ReleaseInfo {
        name: "The.Story.Of.Ming.Lan.2018.4k.60fps.WEB-DL.H265-GRP".into(),
        mediainfo: "Video\nFrame rate : 60.000 fps\nHDR format : HDR10".into(),
        ..Default::default()
    };
    let longpt = wanted_tags_for_site("longpt", &info);
    assert!(longpt.contains(&"高帧"), "{longpt:?}");
    assert!(longpt.contains(&"HDR"), "{longpt:?}");

    let hd = ReleaseInfo {
        name: "Cinderella.Man.2005.1080p.BluRay.HDR.x265-GRP".into(),
        ..Default::default()
    };
    let tags = wanted_tags_for_site("longpt", &hd);
    assert!(tags.contains(&"HDR"), "{tags:?}");
    assert!(!wanted_tags_for_site("other", &hd).contains(&"HDR"));
}

#[test]
fn panda_diy_release_adds_diy_tag() {
    // 熊猫站要求 DIY 发布勾「DIY」标签；标题/副标题明写 DIY 时补，
    // 其他站不跟着变，普通发布也不补。
    let info = ReleaseInfo {
        name: "Murder.by.Death.1976.1080p.BluRay.AVC.DTS-HD.MA.2.0-DiY@HDHome".into(),
        ..Default::default()
    };
    let tags = wanted_tags_for_site("panda", &info);
    assert!(tags.contains(&"DIY"), "{tags:?}");
    assert!(!wanted_tags_for_site("other", &info).contains(&"DIY"));

    let plain = ReleaseInfo {
        name: "Murder.by.Death.1976.1080p.BluRay.AVC.DTS-HD.MA.2.0-GRP".into(),
        ..Default::default()
    };
    assert!(!wanted_tags_for_site("panda", &plain).contains(&"DIY"));
}

#[test]
fn longpt_high_douban_score_adds_high_score_tag() {
    // LongPT 51416 的真实退审：豆瓣 8.5/10，未勾「高分」。
    let info = ReleaseInfo {
        descr: "◎豆瓣评分\u{a0}8.5/10 (232790 人评价)\n◎豆瓣链接 https://movie.douban.com/subject/1919245/".into(),
        ..Default::default()
    };
    let tags = wanted_tags_for_site("longpt", &info);
    assert!(tags.contains(&"高分"), "{tags:?}");
    assert!(!wanted_tags_for_site("other", &info).contains(&"高分"));

    let low = ReleaseInfo {
        descr: "<b>豆瓣评分</b> 7.9/10".into(),
        ..Default::default()
    };
    assert!(!wanted_tags_for_site("longpt", &low).contains(&"高分"));
    assert_eq!(longpt_douban_score("没有评分"), None);
}

#[test]
fn longpt_auto_audit_tags_english_subs_effect_and_high_bitrate() {
    // LongPT 51424 的真实退审：英字、特效、高码三项未勾。
    let info = ReleaseInfo {
        name: "Armageddon 1998 1080p BluRay AVC DTS-HD MA 5.1-CMCT".into(),
        subtitle: "绝世天劫 [原盘DIY] [全码DTS国语] [6条特效字幕/简/繁/双语/纯特效]".into(),
        mediainfo: "General\nOverall bit rate : 36.0 Mb/s\n\nVideo\nWidth : 1920 pixels\nHeight : 1080 pixels\n\nText #1\nFormat : PGS\nLanguage : English\n\nText #2\nFormat : PGS\nLanguage : Chinese".into(),
        ..Default::default()
    };
    let tags = wanted_tags_for_site("longpt", &info);
    assert!(tags.contains(&"英字"), "{tags:?}");
    assert!(tags.contains(&"特效"), "{tags:?}");
    assert!(tags.contains(&"高码"), "{tags:?}");
    assert!(!wanted_tags_for_site("other", &info).contains(&"英字"));
}

#[test]
fn longpt_low_bitrate_1080p_does_not_get_high_bitrate() {
    let info = ReleaseInfo {
        name: "Movie.2020.1080p.WEB-DL.H264-GRP".into(),
        mediainfo: "General\nOverall bit rate : 8.0 Mb/s\n\nVideo\nWidth : 1920 pixels\nHeight : 1080 pixels".into(),
        ..Default::default()
    };
    let tags = wanted_tags_for_site("longpt", &info);
    assert!(!tags.contains(&"高码"), "{tags:?}");
    assert!(!tags.contains(&"英字"), "{tags:?}");
    assert!(!tags.contains(&"特效"), "{tags:?}");
    assert_eq!(parse_bitrate_mbps("9000 kb/s"), Some(9.0));
    assert_eq!(parse_bitrate_mbps("15.0 Mb/s"), Some(15.0));
    assert_eq!(parse_bitrate_mbps("没有数字"), None);
}

#[test]
fn longpt_high_bitrate_thresholds_follow_resolution() {
    let uhd = ReleaseInfo {
        name: "Movie.2024.2160p.WEB-DL.H265-GRP".into(),
        mediainfo: "General\nOverall bit rate : 15.5 Mb/s".into(),
        ..Default::default()
    };
    assert!(wanted_tags_for_site("longpt", &uhd).contains(&"高码"));

    let hd = ReleaseInfo {
        name: "Movie.2024.1080p.WEB-DL.H264-GRP".into(),
        mediainfo: "General\nOverall bit rate : 8.9 Mb/s".into(),
        ..Default::default()
    };
    assert!(!wanted_tags_for_site("longpt", &hd).contains(&"高码"));
}

#[test]
fn audio_codec_falls_back_to_mediainfo() {
    let form = r#"<select name="audiocodec_sel[4]"><option value="0">请选择</option><option value="8">DD/AC3</option><option value="12">DDP/E-AC3</option><option value="3">DTS</option></select>"#;
    let info = ReleaseInfo {
        name: "Movie.2014.1080p.BluRay.x265-GRP".into(),
        mediainfo: "Audio #1
Format : AC-3
Language : English"
            .into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "audiocodec_sel"), Some("8"), "{notes:?}");
}

#[test]
fn ddplus_maps_to_ddp_eac3() {
    let form = r#"<select name="audiocodec_sel[4]"><option value="0">请选择</option><option value="8">DD/AC3</option><option value="12">DDP/E-AC3</option></select>"#;
    let info = ReleaseInfo {
        name: "Movie.2014.1080p.BluRay.x265.DD+5.1-GRP".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "audiocodec_sel"), Some("12"), "{notes:?}");
}

#[test]
fn ddp_falls_back_to_other_when_site_has_no_eac3_option() {
    // ptcafe/ptlgs 实测：音频下拉只有 AAC/AC3/Other，没有 DDP/E-AC-3。
    // DDP 不能冒充 AC3，也不能留空卡住 G2；有 Other 就按 Other 提交。
    let form = r#"<select name="audiocodec_sel[4]"><option value="0">请选择</option><option value="9">AAC</option><option value="7">AC3</option><option value="18">Other</option></select>"#;
    let info = ReleaseInfo {
        name: "Alice.in.Borderland.S01.2160p.NF.WEB-DL.DDP5.1.H.265".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "audiocodec_sel"), Some("18"), "{notes:?}");
    assert!(
        notes
            .iter()
            .any(|n| n.contains("Other") && n.contains("不冒充 AC3")),
        "{notes:?}"
    );
}

#[test]
fn ddp_without_other_option_stays_empty() {
    let form = r#"<select name="audiocodec_sel[4]"><option value="0">请选择</option><option value="9">AAC</option><option value="7">AC3</option></select>"#;
    let info = ReleaseInfo {
        name: "Alice.in.Borderland.S01.2160p.NF.WEB-DL.DDP5.1.H.265".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "audiocodec_sel"), Some("0"), "{notes:?}");
    assert!(
        notes
            .iter()
            .any(|n| n.contains("audiocodec_sel") && n.contains("没配对")),
        "{notes:?}"
    );
}

#[test]
fn ac3_slash_dd_label_maps_to_ac3_option() {
    // iloli 的真实标签顺序是 AC3/DD（不是 DD/AC3）
    let form = r#"<select name="audiocodec_sel[4]"><option value="0">请选择一项</option><option value="6">AAC</option><option value="13">AC3/DD</option><option value="20">DDP/E-AC3</option><option value="3">DTS</option></select>"#;
    let info = ReleaseInfo {
        name: "Ghiblies.Episode.2.2002.1080p.BluRay.10bit.DD5.1.x265-MNHD-FRDS".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "audiocodec_sel"), Some("13"), "{notes:?}");
}

#[test]
fn h265_without_dot_maps_to_hevc_option() {
    let form = r#"<select name="codec_sel[4]"><option value="0">请选择</option><option value="1">H.264/AVC</option><option value="6">H.265/HEVC</option></select>"#;
    let info = ReleaseInfo {
        name: "Show.2018.WEB-DL.4k.H265.60fps.10bit.AAC-GRP".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "codec_sel"), Some("6"), "{notes:?}");
}

#[test]
fn dpp_typo_maps_to_ddp_eac3_option() {
    // 原项目 1.6 兼容的 DPP 拼写：不能因为少一个 D 就留空。
    let form = r#"<select name="audiocodec_sel[4]"><option value="0">请选择一项</option><option value="8">DD/AC3</option><option value="12">DDP/E-AC3</option></select>"#;
    let info = ReleaseInfo {
        name: "Movie.2024.1080p.WEB-DL.DPP5.1.x264-GRP".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "audiocodec_sel"), Some("12"), "{notes:?}");
}

#[test]
fn bare_dd_does_not_map_to_ddp_only_option() {
    // 裸 DD 是 AC3；站点只有 DDP/E-AC3 时不能冒充 E-AC3。
    let form = r#"<select name="audiocodec_sel[4]"><option value="0">请选择一项</option><option value="12">DDP/E-AC3</option><option value="9">AAC</option><option value="18">Other</option></select>"#;
    let info = ReleaseInfo {
        name: "Movie.2024.1080p.BluRay.DD5.1.x264-GRP".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "audiocodec_sel"), Some("0"), "{notes:?}");
}

#[test]
fn ac3_prefers_dd_ac3_not_eac3() {
    let form = r#"<select name="audiocodec_sel[4]"><option value="0">请选择</option><option value="8">DD/AC3</option><option value="12">DDP/E-AC3</option><option value="3">DTS</option></select>"#;
    let info = ReleaseInfo {
        name: "Movie.2023.1080p.BluRay.x264.AC3-GRP".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "audiocodec_sel"), Some("8"), "{notes:?}");
}

#[test]
fn cantonese_audio_tag() {
    let info = ReleaseInfo {
        mediainfo: "Audio #1
Title : 粤语
Language : Chinese"
            .into(),
        ..Default::default()
    };
    assert!(info.has_cantonese_audio());
}

#[test]
fn prune_dead_images_keeps_reachable_only() {
    let html = r#"正文<img src="http://ok/1.jpg"><img src="http://dead/2.jpg">尾"#;
    let (out, n) = prune_dead_images_with(html, &mut |u| u.contains("ok"));
    assert_eq!(n, 1);
    assert!(
        out.contains("ok/1.jpg") && !out.contains("dead/2.jpg"),
        "{out}"
    );
}

#[test]
fn prune_dead_images_collapses_blank_lines_left_behind() {
    // UBits Armageddon 现场：源简介 21 张图，17 张被判死图，剪完只剩一长串空行
    let html = "[img]https://ok/1.jpg[/img]\n\n[img]https://dead/2.jpg[/img]\n\n\n\n[img]https://dead/3.jpg[/img]\n\n\n\n[img]https://ok/4.jpg[/img]";
    let (out, n) = prune_dead_images_with(html, &mut |u| u.contains("ok"));
    assert_eq!(n, 2);
    assert!(!out.contains("\n\n\n"), "空行没有压缩：{out:?}");
    assert!(out.contains("ok/1.jpg") && out.contains("ok/4.jpg"));
}

#[test]
fn prune_known_hotlink_and_imgur_even_when_probe_says_ok() {
    let html = r#"正文<img src="https://hdsky.me/a.jpg"><img src="https://i.imgur.com/b.jpg"><img src="https://img3.pixhost.to/images/1/c.jpg">"#;
    let (out, n) =
        prune_dead_images_with_site(html, "https://cangbao.ge/upload.php", &mut |_| true);
    assert_eq!(n, 2, "{out}");
    assert!(out.contains("img3.pixhost.to"), "{out}");
    assert!(
        !out.contains("hdsky.me") && !out.contains("imgur.com"),
        "{out}"
    );
}

#[test]
fn prune_keeps_injected_pixhost_without_probe() {
    let html = r#"<img src="https://img3.pixhost.to/images/1/a.jpg"><img src="https://unknown.example/b.jpg">"#;
    let (out, n) = prune_dead_images_with(html, &mut |_| false);
    assert_eq!(n, 1);
    assert!(
        out.contains("pixhost") && !out.contains("unknown.example"),
        "{out}"
    );
}

#[test]
fn prune_keeps_manual_gifyu_image_without_probe() {
    let html = r#"<img src="https://s15.gifyu.com/images/abc.jpg"><img src="https://unknown.example/b.jpg">"#;
    let (out, n) = prune_dead_images_with(html, &mut |_| false);
    assert_eq!(n, 1);
    assert!(
        out.contains("gifyu.com") && !out.contains("unknown.example"),
        "{out}"
    );
}

#[test]
fn prune_imgbox_on_ubits_but_not_other_sites() {
    let html = r#"<img src="https://images4.imgbox.com/a.jpg">"#;
    let (out, n) =
        prune_dead_images_with_site(html, "https://ubits.club/upload.php", &mut |_| true);
    assert_eq!(n, 1, "{out}");
    let (out2, n2) =
        prune_dead_images_with_site(html, "https://qingwapt.com/upload.php", &mut |_| true);
    assert_eq!(n2, 0);
    assert!(out2.contains("imgbox.com"));
}

#[test]
fn prune_bluray_hotlink_on_ubits_but_keep_pixhost_poster() {
    let html = concat!(
        r#"<img src="http://www.blu-ray.com/images/movies/covers/3_front.jpg">"#,
        r#"<img src="https://img3.pixhost.to/images/1/poster.jpg">"#,
    );
    let (out, n) =
        prune_dead_images_with_site(html, "https://ubits.club/upload.php", &mut |_| true);
    assert_eq!(n, 1, "{out}");
    assert!(!out.contains("blu-ray.com"), "{out}");
    assert!(out.contains("pixhost.to"), "{out}");

    let (out2, n2) =
        prune_dead_images_with_site(html, "https://qingwapt.com/upload.php", &mut |_| true);
    assert_eq!(n2, 0);
    assert!(out2.contains("blu-ray.com"));
}

#[test]
fn prune_bbcode_hotlink_keeps_pixhost() {
    let text = "正文[img]https://hdsky.me/a.jpg[/img][img=200x100]https://img3.pixhost.to/images/1/a.jpg[/img]";
    let (out, n) =
        prune_dead_images_with_site(text, "https://cangbao.ge/upload.php", &mut |_| true);
    assert_eq!(n, 1, "{out}");
    assert!(
        out.contains("pixhost") && !out.contains("hdsky.me"),
        "{out}"
    );
}

#[test]
fn image_content_type_rejects_hotlink_pages() {
    assert!(content_type_is_image(Some("image/jpeg")));
    assert!(content_type_is_image(Some("IMAGE/PNG")));
    assert!(content_type_is_image(Some("application/octet-stream")));
    // 防盗链/验证页：HTML、JSON 不算图片
    assert!(!content_type_is_image(Some("text/html; charset=UTF-8")));
    assert!(!content_type_is_image(Some("application/json")));
    // CT 缺失放行（图床不回 CT 时不误剪）
    assert!(content_type_is_image(None));
}

fn png_header(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = vec![0u8; 24];
    bytes[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
    bytes[8..12].copy_from_slice(&13u32.to_be_bytes());
    bytes[12..16].copy_from_slice(b"IHDR");
    bytes[16..20].copy_from_slice(&width.to_be_bytes());
    bytes[20..24].copy_from_slice(&height.to_be_bytes());
    bytes
}

#[test]
fn poster_detection_rejects_landscape_screenshots() {
    // 竖版海报、方图都该保留；16:9 横版截图不能占着第一张的位置冒充海报。
    assert_eq!(image_looks_like_poster(&png_header(600, 900)), Some(true));
    assert_eq!(image_looks_like_poster(&png_header(800, 800)), Some(true));
    assert_eq!(
        image_looks_like_poster(&png_header(1920, 1080)),
        Some(false)
    );
    // JPEG 也走同一套宽高比判断，不能只认 PNG。
    let jpeg = [
        0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00, 0xFF, 0xC0, 0x00, 0x11, 0x08, 0x03, 0x20,
        0x02, 0x58,
    ];
    assert_eq!(image_looks_like_poster(&jpeg), Some(true));
    // 读不出尺寸时不硬判横图，保持原来的保留行为。
    assert_eq!(image_looks_like_poster(b"not an image"), None);
}

fn webp_with(width: u32, height: u32, lossless: bool) -> Vec<u8> {
    let mut out = b"RIFF\0\0\0\0WEBP".to_vec();
    if lossless {
        out.extend(b"VP8L\x05\x00\x00\x00\x2f");
        let bits = (width - 1) | ((height - 1) << 14);
        out.extend(bits.to_le_bytes());
    } else {
        out.extend(b"VP8X\x0a\x00\x00\x00");
        out.extend([0, 0, 0, 0]);
        for value in [width - 1, height - 1] {
            out.extend([
                (value & 0xFF) as u8,
                ((value >> 8) & 0xFF) as u8,
                ((value >> 16) & 0xFF) as u8,
            ]);
        }
    }
    out
}

#[test]
fn poster_detection_reads_webp_dimensions() {
    // WebP 海报也要能判断竖版，不能因为读不出宽高就把横版截图当海报。
    assert_eq!(
        image_looks_like_poster(&webp_with(800, 1200, false)),
        Some(true)
    );
    assert_eq!(
        image_looks_like_poster(&webp_with(1600, 900, false)),
        Some(false)
    );
    assert_eq!(
        image_looks_like_poster(&webp_with(600, 900, true)),
        Some(true)
    );
}

fn iso_box(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + payload.len());
    out.extend(((8 + payload.len()) as u32).to_be_bytes());
    out.extend(kind);
    out.extend(payload);
    out
}

fn heif_with(width: u32, height: u32, brand: &[u8; 4]) -> Vec<u8> {
    let mut ftyp = brand.to_vec();
    ftyp.extend(0u32.to_be_bytes());
    ftyp.extend(b"mif1");
    let ftyp = iso_box(b"ftyp", &ftyp);

    let mut ispe = vec![0u8; 4];
    ispe.extend(width.to_be_bytes());
    ispe.extend(height.to_be_bytes());
    let ispe = iso_box(b"ispe", &ispe);
    let ipco = iso_box(b"ipco", &ispe);
    let iprp = iso_box(b"iprp", &ipco);
    let mut meta = vec![0u8; 4];
    meta.extend(iprp);
    let meta = iso_box(b"meta", &meta);

    let mut out = ftyp;
    out.extend(meta);
    out
}

#[test]
fn poster_detection_reads_avif_and_heic_dimensions() {
    // AVIF/HEIC 也走 ISO BMFF 的 ispe，不因读不出宽高把横版截图当海报。
    assert_eq!(
        image_looks_like_poster(&heif_with(800, 1200, b"avif")),
        Some(true)
    );
    assert_eq!(
        image_looks_like_poster(&heif_with(1600, 900, b"heic")),
        Some(false)
    );
    assert_eq!(
        image_looks_like_poster(&heif_with(600, 900, b"mif1")),
        Some(true)
    );

    let mut truncated = heif_with(800, 1200, b"avif");
    truncated.truncate(truncated.len() - 4);
    assert_eq!(image_looks_like_poster(&truncated), None);

    // 没有 ftyp 的裸 ispe 不能靠关键词猜尺寸。
    assert_eq!(
        image_looks_like_poster(b"xxxxispe\x00\x00\x00\x00\x03\x20\x04\xb0"),
        None
    );
}

#[test]
fn upload_dump_gate_is_off_by_default_and_env_gated() {
    // 默认关闭：未设置 / 空串 / 0 / 无关值都不落盘
    assert!(!dump_upload_enabled(None));
    assert!(!dump_upload_enabled(Some("")));
    assert!(!dump_upload_enabled(Some("0")));
    assert!(!dump_upload_enabled(Some("no")));
    assert!(!dump_upload_enabled(Some("yes")));
    // 显式开启：大小写/空白不敏感
    assert!(dump_upload_enabled(Some("1")));
    assert!(dump_upload_enabled(Some("true")));
    assert!(dump_upload_enabled(Some(" on ")));
    assert!(dump_upload_enabled(Some("TRUE")));
}

#[test]
fn bluray_avc_is_not_reencode() {
    let form = r#"<select name="medium_sel[4]"><option value="0">请选择</option><option value="1">Blu-ray</option><option value="2">Encode</option></select>"#;
    let info = ReleaseInfo {
        name: "Bitter Moon 1992 1080p Blu-ray AVC DTS-HD MA 2.0".into(),
        ..Default::default()
    };
    let (fs, _p, _n) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "medium_sel"), Some("1"));
}

#[test]
fn qingwa_bluray_prefers_title_audio_over_other() {
    const BDINFO: &str = "Disc Label: Bitter Moon 1992 1080p ESP Blu-ray AVC DTS-HD MA 2.0\n\
Disc Size: 40,338,327,962 bytes\n\
Playlist: 00001.MPLS\n\
Video: MPEG-4 AVC Video / 33841 kbps / 1080p / 23.976 fps\n\
Audio: Spanish / Dolby Digital Audio / 2.0 / 48 kHz / 192 kbps\n\
Subtitle: Spanish / Portuguese / Italian / English";
    let html = format!("<pre>{BDINFO}</pre>");
    assert!(is_bdinfo_block(BDINFO));
    assert_eq!(extract_bdinfo(&html, ""), BDINFO);
    assert!(mediainfo_is_complete(BDINFO));
    let disc_title = BDINFO.replacen("Disc Label:", "Disc Title:", 1);
    assert!(is_bdinfo_block(&disc_title));
    assert_eq!(bdinfo_for_site(BDINFO, "qingwa"), disc_title);
    assert_eq!(bdinfo_for_site(BDINFO, "other"), BDINFO);

    let mi = "General\nDuration : 2h 19m\nVideo\nWidth : 1920\nHeight : 1080";
    let mut bad = ReleaseInfo {
        name: "Bitter Moon 1992 1080p Blu-ray AVC DTS-HD MA 2.0".into(),
        descr: "IMDb: https://www.imdb.com/title/tt0104777/".into(),
        mediainfo: mi.into(),
        ..Default::default()
    };
    let pf = preflight(&mut bad, &crate::gates::SiteRules::default(), "qingwa");
    assert!(
        pf.errors.iter().any(|e| e.contains("BDInfo")),
        "{:?}",
        pf.errors
    );

    let form = r#"<form action="takeupload.php">
<input type="text" name="name" value="">
<input type="text" name="small_descr" value="">
<textarea name="descr"></textarea>
<textarea name="technical_info"></textarea>
<select name="audiocodec_sel[4]"><option value="0">请选择</option><option value="10">DTS-HD MA</option><option value="7">Other</option></select>
<select name="source_sel[4]"><option value="0">请选择</option><option value="8">Blu-ray</option></select>
<input type="checkbox" name="tags[4][]" value="10"> 原生原盘
<input type="checkbox" name="tags[4][]" value="6"> 特效字幕
<input type="checkbox" name="tags[4][]" value="8"> 完结
<input type="checkbox" name="tags[4][]" value="14"> 系列合集
</form>"#;
    let info = ReleaseInfo {
        name: "Bitter Moon 1992 1080p Blu-ray AVC DTS-HD MA 2.0".into(),
        mediainfo: BDINFO.into(),
        ..Default::default()
    };
    let tags = wanted_tags(&info);
    assert!(tags.contains(&"原生原盘"), "{tags:?}");
    let (fs, picked, notes) = build_upload_fields_for_site(&info, form, &tags, "qingwa");
    // 站点会自动比对标题音频关键字；标题写了 DTS-HD MA 就不能再选 Other。
    assert_eq!(field_lookup(&fs, "audiocodec_sel[4]"), Some("10"));
    assert!(notes.iter().any(|n| n.contains("按标题音频")), "{notes:?}");
    assert!(
        field_lookup(&fs, "technical_info").is_some_and(|text| text.starts_with("Disc Title:")),
        "青蛙表单应把 Disc Label 改成 Disc Title：{:?}",
        field_lookup(&fs, "technical_info")
    );
    assert!(picked.contains(&"原生原盘".to_string()), "{picked:?}");
}

#[test]
fn qingwa_bluray_falls_back_to_other_without_title_audio() {
    const BDINFO: &str = "Disc Label: Some Disc 1999 1080p Blu-ray AVC\n\
Disc Size: 40,338,327,962 bytes\n\
Playlist: 00001.MPLS\n\
Video: MPEG-4 AVC Video / 33841 kbps / 1080p / 23.976 fps\n\
Audio: Spanish / Dolby Digital Audio / 2.0 / 48 kHz / 192 kbps";
    let form = r#"<form action="takeupload.php">
<input type="text" name="name" value="">
<textarea name="descr"></textarea>
<select name="audiocodec_sel[4]"><option value="0">请选择</option><option value="10">DTS-HD MA</option><option value="7">Other</option></select>
</form>"#;
    let info = ReleaseInfo {
        name: "Some Disc 1999 1080p Blu-ray AVC".into(),
        mediainfo: BDINFO.into(),
        ..Default::default()
    };
    let (fs, _, notes) = build_upload_fields_for_site(&info, form, &[], "qingwa");
    assert_eq!(field_lookup(&fs, "audiocodec_sel[4]"), Some("7"));
    assert!(
        notes.iter().any(|n| n.contains("青蛙蓝光规则")),
        "{notes:?}"
    );
}

#[test]
fn chinese_audio_detection() {
    let mk = |mi: &str| ReleaseInfo {
        mediainfo: mi.into(),
        ..Default::default()
    };
    assert!(mk("Audio #1
Language : English
Audio #2
Language : Chinese")
    .has_chinese_audio());
    assert!(mk("Audio #1
Title : Mandarin 2.0 国配")
    .has_chinese_audio());
    assert!(!mk("Audio #1
Language : English
Text #1
Language : Chinese")
    .has_chinese_audio());
    let t = wanted_tags(&mk("Audio #1
Language : Chinese"));
    assert!(t.contains(&"国语"), "{t:?}");
    // 源页 MediaInfo 把中文音轨标成 English，但简介语言行写着汉语普通话。
    let from_descr = ReleaseInfo {
        descr: "◎语　　言  汉语普通话\n◎字　　幕  无".into(),
        mediainfo: "Audio #1\nLanguage : English".into(),
        ..Default::default()
    };
    assert!(from_descr.has_chinese_audio());
    assert!(wanted_tags(&from_descr).contains(&"国语"));
}

#[test]
fn completed_series_detection() {
    let mk = |n: &str, s: &str| ReleaseInfo {
        name: n.into(),
        subtitle: s.into(),
        ..Default::default()
    };
    assert!(mk("The.Disguiser.Complete.HDTV.1080p", "").is_completed_series());
    assert!(mk("Show.S01.1080p", "全41集").is_completed_series());
    assert!(mk("Show.S01.1080p", "已完结").is_completed_series());
    assert!(!mk("Show.S01.1080p", "更新至第10集").is_completed_series());
    // wanted_tags：中字 + 完结都要在
    let t = wanted_tags(&mk("Show.Complete", "中字"));
    assert!(t.contains(&"中字") && t.contains(&"完结"), "{t:?}");
}

#[test]
fn candidate_keys_by_shape_narrows_by_size_and_file_count() {
    let mut idx = ContentIndex::in_memory();
    idx.contents.insert("m:a".into(), fake_entry(100, 2));
    idx.contents.insert("m:b".into(), fake_entry(100, 3));
    idx.contents.insert("m:c".into(), fake_entry(200, 2));
    assert_eq!(
        candidate_keys_by_shape(&idx, 100, 2),
        vec!["m:a".to_string()]
    );
    assert!(candidate_keys_by_shape(&idx, 300, 2).is_empty());
}

fn fake_entry(total_size: i64, file_count: usize) -> crate::index::ContentEntry {
    crate::index::ContentEntry {
        name: "Test".into(),
        total_size,
        file_count,
        manifest_digest: String::new(),
        torrents: std::collections::BTreeMap::new(),
        tracker_hosts: Vec::new(),
        first_seen: 0,
        gone_since: None,
        coverage: std::collections::BTreeMap::new(),
        source: None,
        forbid_reseed: false,
    }
}

#[test]
fn same_hash_pull_keeps_verify_hash_for_next_seed_check() {
    let mut idx = ContentIndex::in_memory();
    idx.contents.insert("m:a".into(), fake_entry(100, 2));
    write_cell(
        &mut idx,
        "m:a",
        "longpt",
        CoverageStatus::Seeding,
        Some("https://longpt.org/details.php?id=51416".into()),
        "下载器里已有同 info hash 种子，且只挂目标站 tracker；已在该站做种，不重复添加",
    );
    set_verify_hash(
        &mut idx,
        "m:a",
        "longpt",
        "c70ce0e00c0b97102381ab3ce014d4269489543f",
    );
    assert_eq!(
        idx.contents["m:a"].coverage["longpt"]
            .verify_hash
            .as_deref(),
        Some("c70ce0e00c0b97102381ab3ce014d4269489543f")
    );
}

#[test]
fn prior_confirmed_cell_is_not_downgraded_to_same_hash_skip() {
    let mut idx = ContentIndex::in_memory();
    idx.contents.insert("m:a".into(), fake_entry(100, 2));
    write_cell(
        &mut idx,
        "m:a",
        "longpt",
        CoverageStatus::Reseeded,
        Some("https://longpt.org/details.php?id=51425".into()),
        "已确认做种",
    );
    assert_eq!(
        prior_confirmed_status(&idx, "m:a", "longpt"),
        Some(CoverageStatus::Reseeded)
    );
    write_cell(
        &mut idx,
        "m:a",
        "longpt",
        CoverageStatus::Verifying,
        Some("https://longpt.org/details.php?id=51425".into()),
        "还没确认",
    );
    assert_eq!(prior_confirmed_status(&idx, "m:a", "longpt"), None);
}

#[test]
fn type_inference_variants() {
    let g = infer_type_candidates("The Disguiser Complete", "国产剧--伪装者 全41集").unwrap();
    assert!(g.0.contains(&"国产剧"));
    assert!(infer_type_candidates("Show.S01.1080p", "").is_some());
    assert!(infer_type_candidates("Show.第3季", "").is_some());
    // 年份 + 无集数标记 = 电影惯用命名（强信号；仍由官方预审做最终闸门）
    let m = infer_type_candidates("Dune.2021.1080p.BluRay.x264-GRP", "").unwrap();
    assert!(m.0.contains(&"电影"));
    // 欧美动画电影：副标题的「动画」只是题材，不能盖过年份推出的电影分类
    let m = infer_type_candidates(
        "Coraline 2009 1080p Blu-ray USA AVC DTS-HD MA 5.1-PIXELPOLICE",
        "类型：动画 恐怖 奇幻",
    )
    .unwrap();
    assert!(m.0.contains(&"电影"));
    assert!(infer_type_candidates("Plain.Title.1080p", "").is_none());
}

#[test]
fn type_inference_prefers_genre_line_from_descr() {
    let descr =
        "导演: 百瀬義行<br>类型: 喜剧 / 动画 / 短片 / 奇幻<br>制片国家/地区: 日本<br>语言: 日语";
    let hint = infer_type_from_descr(descr, "Movie.2020.1080p", "").unwrap();
    assert_eq!(hint.0[0], "动画");
    // 简介正文里没有明确「类型」行时不猜
    assert!(infer_type_from_descr("这是一部关于动画制作人的纪录片", "Movie.2020", "").is_none());
    // 欧美动画电影仍归电影，不能因为「类型: 动画」就塞进动漫分类（tjupt Coraline 现场）
    let western = "类型: 动画 / 恐怖 / 奇幻<br>制片国家/地区: 美国<br>语言: 英语";
    assert!(infer_type_from_descr(western, "Coraline 2009 1080p Blu-ray", "").is_none());
    // 豆瓣常见的「◎产　　地　日本」用全角空格，仍要认出日本动画
    let japanese_fullwidth = "类型: 动画 / 奇幻<br>◎产　　地　日本<br>◎语　　言　日语";
    assert!(infer_type_from_descr(japanese_fullwidth, "Movie.2020", "").is_some());
    // 片名自带 Anime/OVA 标记时仍按动漫
    assert!(infer_type_from_descr(western, "Some Anime Movie 2020", "").is_some());
}

#[test]
fn release_group_takes_tail_suffix() {
    assert_eq!(
        release_group("The.Disguiser.Complete.HDTV.1080p.AAC.x264-JING").as_deref(),
        Some("JING")
    );
    assert_eq!(release_group("Movie.2020.1080p.BluRay.x264-10bit"), None);
    assert_eq!(release_group("Show.S01"), None);
}

#[test]
fn form_parsing_scoped_to_upload_form() {
    // 导航条搜索表单（search_area）不能掺进上传字段
    let page = r#"<form action="search.php"><input name="search"><select name="search_area"><option value="1">全站</option></select></form>
<form action="takeupload.php" method="post"><input type="hidden" name="passkey" value="k">
<select name="type"><option value="0">请选择</option><option value="404">剧集</option></select></form>"#;
    let fields = parse_form_fields(page);
    assert!(fields.contains(&("passkey".into(), "k".into())));
    assert!(fields.contains(&("type".into(), "0".into())));
    assert!(
        !fields.iter().any(|(n, _)| n == "search_area"),
        "{fields:?}"
    );
    assert_eq!(select_names(page), vec!["type".to_string()]);
    assert!(upload_form_block("<p>无表单</p>").is_none());
}

#[test]
fn form_action_does_not_fall_back_to_donation_form() {
    // 只有 bonusrain.php 捐款表单、没有上传表单时，不能退回整页取第一个 form，
    // 否则会把种子 POST 到捐款接口。LongPT 登录后另有 takeupload.php 真表单，不靠这条覆盖。
    let page = r#"<form action="bonusrain.php" method="post">
<input type="hidden" name="action" value="donate"><input type="number" name="amount"></form>"#;
    assert!(upload_form_block(page).is_none());
    assert_eq!(
        form_action(page, &Url::parse("https://example.org/upload.php").unwrap())
            .unwrap()
            .as_deref(),
        None
    );
}

#[test]
fn checkbox_grid_does_not_bleed_into_neighbor() {
    // 密集标签网格：第一个复选框的 80 字节窗口会盖住邻格「中字」，不能误配
    let page = r#"<input type="checkbox" name="tags[]" value="10"> 原创首发高清首发字幕首发
<input type="checkbox" name="tags[]" value="6"> 中字"#;
    assert_eq!(
        match_checkboxes(page, "中字"),
        vec![("tags[]".to_string(), "6".to_string())]
    );
}

#[test]
fn tag_checkbox_options_lists_only_tag_fields_with_labels() {
    let page = r#"<form action="takeupload.php"><input type="checkbox" name="tags[4][]" value="4"> DIY
<input type="checkbox" name="tags[4][]" value="6"> 中字
<input type=checkbox name="tags[4][]" value="7"> HDR
<input type="checkbox" name="style_sel[]" value="1"> 剧情</form>"#;
    assert_eq!(
        tag_checkbox_options(page),
        vec![
            ("tags[4][]".to_string(), "4".to_string(), "DIY".to_string()),
            ("tags[4][]".to_string(), "6".to_string(), "中字".to_string()),
            ("tags[4][]".to_string(), "7".to_string(), "HDR".to_string()),
        ]
    );
}

#[test]
fn tag_checkbox_options_reads_label_after_image_icon() {
    // 麒麟式标签：控件后先是一张图片，再是文字；不能把半截 <img ... 当文案
    let page = r#"<form action="takeupload.php"><label><input type="checkbox" name="tags[4][]" value="2" /><img src="https://img.example/a.png" style="height: 12px; width: auto;padding: 0 3px 0 1px;">首发</label></form>"#;
    assert_eq!(
        tag_checkbox_options(page),
        vec![("tags[4][]".to_string(), "2".to_string(), "首发".to_string())]
    );
}

#[test]
fn tag_checkbox_options_reads_label_before_checkbox() {
    let page = r#"<form action="takeupload.php"><label>中字 <input type="checkbox" name="tags[4][]" value="6" /></label></form>"#;
    assert_eq!(
        tag_checkbox_options(page),
        vec![("tags[4][]".to_string(), "6".to_string(), "中字".to_string())]
    );
}

#[test]
fn agsvpt_strips_encoded_params_from_descr_but_keeps_screenshots() {
    let page = r#"<form action="takeupload.php">
<input type="text" name="name">
<textarea name="small_descr"></textarea>
<textarea name="descr"></textarea>
<textarea name="technical_info"></textarea>
</form>"#;
    let info = ReleaseInfo {
        name: "The.Disguiser.2015.S01E01-E41.1080p.HDTV.x264.AAC-JING".into(),
        subtitle: "国产剧--伪装者[无台标完整版 全41集1080P]".into(),
        descr: "搬运说明\n\n※※※※※※※　编码参数　※※※※※※※\n\nQuote:\n\n\
ViDEO BiTRATE...: x264 @ 6000 Kbps\nFRAME RATE......: 25 fps\n\
RESOLUTiON......: 1920 X 1080\n\n※※※※※※※　视频截图　※※※※※※※\n\n\
[img]https://img.example/1.jpg[/img]\n"
            .into(),
        mediainfo: "General\nFormat : MPEG-4\n".into(),
        ..Default::default()
    };
    let (fields, _picked, _notes) = build_upload_fields_for_site(&info, page, &[], "agsvpt");
    let descr = fields
        .iter()
        .find(|(name, _)| name == "descr")
        .map(|(_, value)| value.clone())
        .unwrap();
    assert!(!descr.contains("编码参数"), "{descr}");
    assert!(!descr.contains("ViDEO BiTRATE"), "{descr}");
    assert!(descr.contains("视频截图"), "{descr}");
    assert!(
        descr.contains("[img]https://img.example/1.jpg[/img]"),
        "{descr}"
    );
    let tech = fields
        .iter()
        .find(|(name, _)| name == "technical_info")
        .map(|(_, value)| value.clone())
        .unwrap();
    assert!(tech.contains("General"), "{tech}");
}

#[test]
fn tag_policy_panda_diy_is_checked_from_title() {
    let page = r#"<form action="takeupload.php">
<label><input type="checkbox" name="tags[4][]" value="4" />DIY</label>
<label><input type="checkbox" name="tags[4][]" value="6" />中字</label>
<label><input type="checkbox" name="tags[4][]" value="10" />完结</label>
</form>"#;
    let info = ReleaseInfo {
        name: "Murder.by.Death.1976.1080p.BluRay.AVC.DTS-HD.MA.2.0-DiY@HDHome".into(),
        subtitle: "怪宴".into(),
        ..Default::default()
    };
    let plan = tags::plan_tags(page, "panda", &info);
    assert!(plan.unknown.is_empty(), "{:?}", plan.unknown);
    assert!(plan.picked.iter().any(|p| p == "DIY"), "{:?}", plan.picked);
}

#[test]
fn tag_plan_replaces_stale_tag_fields() {
    // 旧配置或上一次构造留下的标签字段不能继续生效；apply_tag_plan 先清后写。
    let page = r#"<form action="takeupload.php">
<label><input type="checkbox" name="tags[4][]" value="4" />DIY</label>
<label><input type="checkbox" name="tags[4][]" value="6" />中字</label>
</form>"#;
    let info = ReleaseInfo {
        name: "Plain.Release.2024.1080p.BluRay.x264-GRP".into(),
        subtitle: "中字".into(),
        ..Default::default()
    };
    let mut fields = vec![("tags[4][]".to_string(), "4".to_string())];
    let plan = tags::apply_tag_plan(&mut fields, page, "panda", &info);
    assert!(plan.picked.iter().any(|p| p == "中字"), "{:?}", plan.picked);
    assert!(!plan.picked.iter().any(|p| p == "DIY"), "{:?}", plan.picked);
    assert!(
        !fields
            .iter()
            .any(|(name, value)| name == "tags[4][]" && value == "4"),
        "旧的 DIY 勾选应被清掉：{fields:?}"
    );
    assert!(
        fields
            .iter()
            .any(|(name, value)| name == "tags[4][]" && value == "6"),
        "中字应写入：{fields:?}"
    );
}

#[test]
fn multi_picks_do_not_override_tag_policy() {
    let mut prep = mock_prepared_upload("https://target.example");
    prep.form_html = r#"<form action="takeupload.php">
<label><input type="checkbox" name="tags[4][]" value="4" />DIY</label>
<label><input type="checkbox" name="tags[4][]" value="6" />中字</label>
</form>"#
        .into();
    let mut rules = crate::gates::SiteRules::default();
    rules.multi_picks.insert("tags".into(), vec!["中字".into()]);
    apply_site_rules_tail(&mut prep, &rules);
    assert!(
        !prep.fields.iter().any(|(name, _)| name.starts_with("tags")),
        "multiPicks 里的 tags 不能绕过逐项判据：{:?}",
        prep.fields
    );
    assert!(
        prep.select_notes
            .iter()
            .any(|n| n.contains("忽略 multiPicks")),
        "{:?}",
        prep.select_notes
    );
}

#[test]
fn tag_policy_ignores_x265_no_hdr_and_encode_for_disc_tags() {
    let page = r#"<form action="takeupload.php">
<label><input type="checkbox" name="tags[4][]" value="1" />HDR 真彩</label>
<label><input type="checkbox" name="tags[4][]" value="2" />原盘</label>
<label><input type="checkbox" name="tags[4][]" value="3" />1080p</label>
</form>"#;
    let encode = ReleaseInfo {
        name: "Agatha.Christies.Poirot.S01-S13.Collection.Bluray.1080p.x265.10bit.MNHD-FRDS".into(),
        mediainfo: "Encoding settings : cpuid=1 / no-hdr / no-hdr-opt / no-dhdr10-opt".into(),
        ..Default::default()
    };
    let plan = tags::plan_tags(page, "muxuege", &encode);
    assert!(
        !plan.picked.iter().any(|tag| tag == "HDR 真彩"),
        "x265 的 no-hdr 不能当成 HDR：{:?}",
        plan.picked
    );
    assert!(
        !plan.picked.iter().any(|tag| tag == "原盘"),
        "Bluray x265 是重编码，不能勾原盘：{:?}",
        plan.picked
    );
    assert!(
        plan.picked.iter().any(|tag| tag == "1080p"),
        "{:?}",
        plan.picked
    );

    let disc = ReleaseInfo {
        name: "Coraline (2009) - BD50 (Shout! Factory)".into(),
        ..Default::default()
    };
    let disc_plan = tags::plan_tags(page, "muxuege", &disc);
    assert!(
        disc_plan.picked.iter().any(|tag| tag == "原盘"),
        "BD50 原盘仍应自动勾：{:?}",
        disc_plan.picked
    );
}

#[test]
fn tag_policy_unknown_label_blocks() {
    let page = r#"<form action="takeupload.php">
<label><input type="checkbox" name="tags[4][]" value="99" />没见过的标签</label>
</form>"#;
    let plan = tags::plan_tags(page, "panda", &ReleaseInfo::default());
    assert_eq!(plan.unknown.len(), 1, "{:?}", plan.unknown);
    assert!(plan.unknown[0].contains("没见过的标签"));
}

#[test]
fn tag_policy_uses_only_current_category_group() {
    let page = r#"<form action="takeupload.php">
<label><input type="checkbox" name="tags[4][]" value="6" />中字</label>
<label><input type="checkbox" name="tags[6][]" value="6" />中字</label>
</form>"#;
    let info = ReleaseInfo {
        subtitle: "中字".into(),
        ..Default::default()
    };
    let plan = tags::plan_tags(page, "panda", &info);
    let checks: Vec<&str> = plan
        .decisions
        .iter()
        .filter(|d| d.check)
        .map(|d| d.field.as_str())
        .collect();
    assert_eq!(checks, vec!["tags[4][]"]);
}

#[test]
fn tag_policy_skips_panda_orientation_without_title_marker() {
    let page = r#"<form action="takeupload.php">
<label><input type="checkbox" name="tags[4][]" value="2" />横屏HOR</label>
<label><input type="checkbox" name="tags[4][]" value="23" />竖屏VER</label>
</form>"#;
    let info = ReleaseInfo {
        mediainfo: "Width : 1 920 pixels\nHeight : 1 080 pixels".into(),
        ..Default::default()
    };
    let plan = tags::plan_tags(page, "panda", &info);
    assert!(
        !plan.picked.iter().any(|p| p == "横屏HOR"),
        "{:?}",
        plan.picked
    );
    assert!(
        !plan.picked.iter().any(|p| p == "竖屏VER"),
        "{:?}",
        plan.picked
    );
}

#[test]
fn tag_policy_reads_landscape_from_mediainfo_on_other_sites() {
    let page = r#"<form action="takeupload.php">
<label><input type="checkbox" name="tags[4][]" value="2" />横屏HOR</label>
<label><input type="checkbox" name="tags[4][]" value="23" />竖屏VER</label>
</form>"#;
    let info = ReleaseInfo {
        mediainfo: "Width : 1 920 pixels\nHeight : 1 080 pixels".into(),
        ..Default::default()
    };
    let plan = tags::plan_tags(page, "ptba", &info);
    assert!(
        plan.picked.iter().any(|p| p == "横屏HOR"),
        "{:?}",
        plan.picked
    );
    assert!(
        !plan.picked.iter().any(|p| p == "竖屏VER"),
        "{:?}",
        plan.picked
    );
}

#[test]
fn tag_policy_covers_remaining_site_labels() {
    let page = r#"<form action="takeupload.php">
<label><input type="checkbox" name="tags[4][]" value="1" />CC</label>
<label><input type="checkbox" name="tags[4][]" value="2" />CC收藏</label>
<label><input type="checkbox" name="tags[4][]" value="3" />Hi-Res</label>
<label><input type="checkbox" name="tags[4][]" value="4" />⛵方舟</label>
<label><input type="checkbox" name="tags[4][]" value="5" />三级</label>
<label><input type="checkbox" name="tags[4][]" value="6" />单集</label>
<label><input type="checkbox" name="tags[4][]" value="7" />合并</label>
<label><input type="checkbox" name="tags[4][]" value="8" />国英双语</label>
<label><input type="checkbox" name="tags[4][]" value="9" />多音轨</label>
<label><input type="checkbox" name="tags[4][]" value="10" />完结国漫</label>
<label><input type="checkbox" name="tags[4][]" value="11" />完结日漫</label>
<label><input type="checkbox" name="tags[4][]" value="12" />已刮削</label>
<label><input type="checkbox" name="tags[4][]" value="13" />演唱会
音乐标签</label>
<label><input type="checkbox" name="tags[4][]" value="14" />濒危</label>
<label><input type="checkbox" name="tags[4][]" value="15" />简英双语字幕</label>
<label><input type="checkbox" name="tags[4][]" value="16" />臻彩MAX</label>
<label><input type="checkbox" name="tags[4][]" value="17" />零魔</label>
</form>"#;
    let info = ReleaseInfo {
        mediainfo: "Audio #1\nLanguage : Chinese\nBit depth : 24 bits\nSampling rate : 96.0 kHz\nAudio #2\nLanguage : English".into(),
        ..Default::default()
    };
    let plan = tags::plan_tags(page, "panda", &info);
    assert!(plan.unknown.is_empty(), "{:?}", plan.unknown);
    for label in ["Hi-Res", "国英双语", "多音轨"] {
        assert!(
            plan.picked.iter().any(|p| p == label),
            "{label} 没勾：{:?}",
            plan.picked
        );
    }
    for label in [
        "CC",
        "⛵方舟",
        "三级",
        "单集",
        "合并",
        "演唱会",
        "濒危",
        "简英双语字幕",
    ] {
        assert!(
            !plan.picked.iter().any(|p| p == label),
            "{label} 不应勾：{:?}",
            plan.picked
        );
    }
}

#[test]
fn type_syns_match_sequentially_not_pooled() {
    // hdfans 式双语选项：短词 TV 同时命中「TV Series/电视剧」与「TV Shows/综艺」，
    // 逐同义词唯一命中才能落到电视剧
    let form = r#"<select name="type"><option value="0">请选择</option>
<option value="401">Movies/电影</option>
<option value="402">TV Series/电视剧</option>
<option value="416">TV Shows/综艺</option></select>"#;
    let info = ReleaseInfo {
        name: "The.Disguiser.Complete.1080p.HDTV.x264.AAC-JING".into(),
        subtitle: "国产剧--伪装者 全41集".into(),
        ..Default::default()
    };
    let (fs, _p, _n) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "type"), Some("402"));
}

#[test]
fn gate_messages_name_the_blocker_not_missing_form() {
    use crate::sites::upload::UploadPageKind;
    let challenge = gate_error_message(
        UploadPageKind::ChallengeGate,
        "mypt",
        "https://pt.mypt.cc/upload.php",
        "",
    )
    .unwrap();
    assert!(challenge.contains("前台") && challenge.contains("人工"));
    // 人机验证页不能被报成「没有可解析的静态上传表单」
    assert!(!challenge.contains("没有可解析的静态上传表单"));

    let spa = gate_error_message(
        UploadPageKind::SpaApi,
        "rousi",
        "https://rousi.pro/upload.php",
        "",
    )
    .unwrap();
    assert!(
        spa.contains("[spa_api]")
            && spa.contains("upload-api")
            && spa.contains("当前演练没有配置 apiKeyStyle=peergo")
    );

    let perm = gate_error_message(
        UploadPageKind::NoPermission,
        "ttg",
        "https://totheglory.im/upload.php",
        "您没有上传种子的权限",
    )
    .unwrap();
    assert!(perm.contains("[no_permission]") && perm.contains("上传种子的权限"));

    let twofa = gate_error_message(
        UploadPageKind::TwoFa,
        "hddolby",
        "https://www.uhddolby.com/upload.php",
        "",
    )
    .unwrap();
    assert!(twofa.contains("[two_fa]") && twofa.contains("二次验证"));
    assert!(!twofa.contains("没有可解析的静态上传表单"));

    // 静态表单不中止，返回 None 走原字段构造路径
    assert!(gate_error_message(UploadPageKind::StaticForm, "x", "u", "").is_none());
}

#[test]
fn site_block_kind_maps_four_blockers_only() {
    // 四类站侧阻塞映射到独立审计分类；登录失效 / 认不出表单 / 网络错误仍走旧失败路径。
    assert_eq!(
        site_block_kind("[no_permission] 该账号在 ttg 无发布权限"),
        Some("no_permission")
    );
    assert_eq!(
        site_block_kind("[two_fa] 站点要求先过二次验证"),
        Some("two_fa")
    );
    assert_eq!(
        site_block_kind("[challenge_gate] 站点被人机验证拦截"),
        Some("challenge_gate")
    );
    assert_eq!(
        site_block_kind("[spa_api] 站点上传界面是纯前端 SPA/JSON API"),
        Some("spa_api")
    );
    assert!(site_block_kind("[login] 登录态失效").is_none());
    assert!(site_block_kind("[no-form] 没有可解析的静态上传表单").is_none());
    assert!(site_block_kind("请求没通：operation timed out").is_none());
    assert!(site_block_kind("").is_none());
}

#[test]
fn rousi_spa_message_distinguishes_static_drill_from_supported_pipeline() {
    use crate::sites::upload::UploadPageKind;

    let rousi = gate_error_message(
        UploadPageKind::SpaApi,
        "rousi",
        "https://rousi.pro/upload.php",
        "",
    )
    .unwrap();
    assert!(rousi.starts_with("[spa_api]"));
    assert!(rousi.contains("当前演练没有配置 apiKeyStyle=peergo"));
    assert!(rousi.contains("apiKeyStyle=peergo"));
    assert!(rousi.contains("JSON 接口"));
    assert!(rousi.contains("upload-api"));
    assert!(!rousi.contains("还没有接"));
    assert!(!rousi.contains("自动发种已完成"));

    let other = gate_error_message(
        UploadPageKind::SpaApi,
        "other",
        "https://example.com/upload.php",
        "",
    )
    .unwrap();
    assert!(other.contains("自动发种暂不支持"));
    assert!(!other.contains("upload-api"));
}

#[test]
fn denial_reason_covers_traditional_chinese() {
    use crate::sites::upload::UploadPageKind;
    let t = "對不起... 你沒有發布種子的許可權。如果你是普通會員，請到 候選區 提交你的發布請求";
    assert_eq!(classify_upload_page(t), UploadPageKind::NoPermission);
    assert_eq!(
        classify_upload_page("对不起... 你没有发布种子的权限"),
        UploadPageKind::NoPermission
    );
    assert_ne!(
        classify_upload_page("<p>随便看看</p>"),
        UploadPageKind::NoPermission
    );
}

#[test]
fn fixed_windows_do_not_split_utf8() {
    // 任意窗口端点都回退到字符边界，切片不 panic
    let s = "中文标签中字测试";
    for i in 0..=s.len() + 4 {
        let f = floor_char_boundary(s, i);
        assert!(s.is_char_boundary(f));
        let _ = &s[..f];
    }
    // 定长 80 字节窗口切在汉字中间的真实页面（实机 panic 过）
    let page = format!(
        r#"<input type="checkbox" name="tags[4][]" value="23"> 中字{}"#,
        "字".repeat(40)
    );
    assert_eq!(match_checkboxes(&page, "中字").len(), 1);
    assert!(checkbox_label(&page, "23").contains("中字"));
}

#[test]
fn analyze_form_reports_core_and_soft_gaps() {
    let prep = PreparedUpload {
            action: "https://x/takeupload.php".into(),
            form_url: "https://x/upload.php".into(),
            fields: vec![
                ("name".into(), "T".into()),
                ("small_descr".into(), "s".into()),
                ("descr".into(), "d".into()),
                ("technical_info".into(), "m".into()),
                ("imdb_url".into(), "u".into()),
                ("type".into(), "0".into()),
                ("medium_sel[4]".into(), "7".into()),
            ],
            picked_tags: vec![],
            tag_warn: None,
            select_notes: vec!["分类：留空等人工选".into()],
            required_gaps: vec![],
            form_html: r#"<select name="type"><option value="0">请选择</option><option value="404">剧集</option></select>
<select name="medium_sel[4]"><option value="0">请选择</option><option value="7">HDTV</option></select>
<select name="codec_sel[4]"><option value="0">请选择</option><option value="1">x264</option></select>"#
                .into(),
            poster_field: None,
            screenshot_field: None,

            spa: None,
            };
    let info = ReleaseInfo {
        name: "T".into(),
        subtitle: "s".into(),
        ..Default::default()
    };
    let d = analyze_form("sx", "站X", &prep, &info);
    assert!(d.title_set && d.subtitle_set);
    assert_eq!(d.mediainfo_field.as_deref(), Some("technical_info"));
    assert_eq!(d.link_fields, vec!["imdb_url".to_string()]);
    assert_eq!(
        d.select_picks,
        vec![("medium_sel[4]".into(), "HDTV".into())]
    );
    let core = d.core_gaps();
    assert!(core.iter().any(|g| g.contains("type")), "{core:?}");
    assert!(core.iter().any(|g| g.contains("codec_sel")), "{core:?}");
    let soft = d.soft_gaps();
    assert!(soft.iter().any(|g| g.contains("分类")), "{soft:?}");
}

#[test]
fn hdtv_x264_maps_to_encode_when_no_hdtv_option() {
    let form = r#"<select name="medium_sel[4]"><option value="0">请选择</option><option value="1">Blu-ray</option><option value="2">Encode</option><option value="3">Web-DL</option></select>"#;
    let info = ReleaseInfo {
        name: "Show.Complete.HDTV.1080p.x264-GRP".into(),
        ..Default::default()
    };
    let (fs, _p, _notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "medium_sel"), Some("2"));
    // 音乐站没有 Encode：不硬塞，保持留空（站点不收该内容）
    let music = r#"<select name="medium_sel[4]"><option value="0">请选择</option><option value="1">CD</option><option value="2">SACD</option></select>"#;
    let (fs, _p, _n) = build_upload_fields(&info, music, &[]);
    assert_eq!(field_lookup(&fs, "medium_sel"), Some("0"));
}

#[test]
fn reencoded_disc_maps_to_encode() {
    let form = r#"<select name="medium_sel[4]"><option value="0">请选择</option><option value="1">Blu-ray</option><option value="2">Encode</option><option value="3">Remux</option></select>"#;
    let info = ReleaseInfo {
        name: "Dark.City.1998.BluRay.1080p.x265.10bit-GRP".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "medium_sel"), Some("2"), "{notes:?}");
    // REMUX 仍按原盘归类，不改判 Encode
    let remux = ReleaseInfo {
        name: "Dark.City.1998.BluRay.REMUX.1080p-GRP".into(),
        ..Default::default()
    };
    let (fs, _p, _n) = build_upload_fields(&remux, form, &[]);
    assert_eq!(field_lookup(&fs, "medium_sel"), Some("3"));
}

#[test]
fn reencoded_disc_picks_chinese_encode_option_by_resolution() {
    // hdfans 实测：medium_sel 没有 Encode/BluRay，只有「1080P/i压制」「720P压制」；
    // Ghajini 是 1080p BluRay x264，必须落 1080P 档，不能留空也不能误选 720P。
    let form = r#"<select name="medium_sel[4]"><option value="0">请选择一项</option><option value="24">1080P/i压制</option><option value="25">720P压制</option><option value="23">BD Remux</option></select>"#;
    let info = ReleaseInfo {
        name: "Ghajini 2008 1080p BluRay x264 DTS-CMCT".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "medium_sel"), Some("24"), "{notes:?}");

    let hd = ReleaseInfo {
        name: "Ghajini 2008 720p BluRay x264 DTS-CMCT".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&hd, form, &[]);
    assert_eq!(field_lookup(&fs, "medium_sel"), Some("25"), "{notes:?}");
}

#[test]
fn picks_2160p_60fps_option_when_option_text_has_both() {
    let options = vec![
        ("5".to_string(), "2160p/4K".to_string()),
        ("7".to_string(), "2160p/4K 60Fps".to_string()),
    ];
    assert_eq!(
        pick_resolution_option(&options, "In the Name of People 2017 2160p 60fps WEB-DL"),
        Some("7".to_string())
    );
    assert_eq!(
        pick_resolution_option(&options, "In the Name of People 2017 2160p WEB-DL"),
        Some("5".to_string())
    );
}

#[test]
fn webdl_maps_to_encode_when_no_web_option() {
    // oshen 实测：没有 WEB-DL，只有 HDTV/Encode/Blu-ray；留空会被发布检查拦。
    let form = r#"<select name="medium_sel[4]"><option value="0">请选择</option><option value="5">HDTV</option><option value="7">Encode</option><option value="3">Remux</option><option value="1">Blu-ray</option></select>"#;
    let info = ReleaseInfo {
        name: "Show.WEB-DL.4k.H265.60fps.10bit.AAC-GRP".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&info, form, &[]);
    assert_eq!(field_lookup(&fs, "medium_sel"), Some("7"), "{notes:?}");
    // REMUX 仍按原盘归类，不改判 Encode
    let remux = ReleaseInfo {
        name: "Show.WEB-DL.REMUX.4k.H265-GRP".into(),
        ..Default::default()
    };
    let (fs, _p, _n) = build_upload_fields(&remux, form, &[]);
    assert_eq!(field_lookup(&fs, "medium_sel"), Some("3"));
}

#[test]
fn hdtv_alias_matches_tv_label() {
    // aling/ptcafe 实测：媒介选项写「TV」而不是「HDTV」
    let form = r#"<select name="medium_sel[4]"><option value="0">请选择</option><option value="4">TV</option><option value="5">WEB-DL</option></select>"#;
    let (fs, _p, notes) = build_upload_fields(&drill_release(), form, &[]);
    assert_eq!(field_lookup(&fs, "medium_sel"), Some("4"), "{notes:?}");
}

#[test]
fn bare_resolution_labels_match() {
    // ptsbao 实测：分辨率选项是 480/576/720/1080/2K/4K 裸数字
    let form = r#"<select name="standard_sel[1]"><option value="0">请选择一项</option><option value="1">1080</option><option value="2">720</option></select>"#;
    let (fs, _p, notes) = build_upload_fields(&drill_release(), form, &[]);
    assert_eq!(field_lookup(&fs, "standard_sel"), Some("1"), "{notes:?}");
}

#[test]
fn multi_group_selects_all_filled() {
    // ptba 实测：medium_sel[4] 与 medium_sel[9] 是两套分类分支，都要独立配对填上
    let form = r#"<select name="medium_sel[4]"><option value="0">请选择</option><option value="7">HDTV</option></select>
<select name="medium_sel[9]"><option value="0">请选择</option><option value="3">HDTV</option><option value="8">Remux</option></select>"#;
    let (fs, _p, notes) = build_upload_fields(&drill_release(), form, &[]);
    assert_eq!(field_lookup(&fs, "medium_sel[4]"), Some("7"));
    assert_eq!(field_lookup(&fs, "medium_sel[9]"), Some("3"), "{notes:?}");
}

#[test]
fn duplicate_exact_options_pick_first() {
    // muxuege 实测：两个同名 AAC（6 普通编码组 / 14 全景声同组），按文档顺序取首个普通组
    let form = r#"<select name="audiocodec_sel[4]"><option value="0">请选择一项</option><option value="6">AAC</option><option value="14">AAC</option></select>"#;
    let (fs, _p, notes) = build_upload_fields(&drill_release(), form, &[]);
    assert_eq!(field_lookup(&fs, "audiocodec_sel").unwrap_or("0"), "6");
    assert!(
        !notes.iter().any(|n| n.contains("多个")),
        "同名首个已选中，不该再报歧义：{notes:?}"
    );
}

#[test]
fn region_selects_match_without_quality_note() {
    // aling/ubits 实测：source_sel 是地区下拉，按地区词配对；HDTV 不往里配，也不点名「没配对」
    let form = r#"<select name="source_sel[4]"><option value="0">请选择一项</option><option value="1">内地</option><option value="2">香港</option></select>"#;
    let (fs, _p, notes) = build_upload_fields(&drill_release(), form, &[]);
    assert_eq!(field_lookup(&fs, "source_sel").unwrap_or("0"), "1");
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn off_domain_selects_not_core_gaps() {
    // soulvoice 实测：audiocodec_sel 选项是电子书格式（PDF/MOBI），不算音频质量缺口
    let prep = PreparedUpload {
            action: "https://x/takeupload.php".into(),
            form_url: "https://x/upload.php".into(),
            fields: vec![
                ("name".into(), "T".into()),
                ("descr".into(), "d".into()),
                ("technical_info".into(), "m".into()),
                ("type".into(), "402".into()),
                ("audiocodec_sel[8]".into(), "0".into()),
            ],
            picked_tags: vec![],
            tag_warn: None,
            select_notes: vec![],
            required_gaps: vec![],
            form_html: r#"<select name="type"><option value="0">请选择</option><option value="402">剧集</option></select>
<select name="audiocodec_sel[8]"><option value="0">请选择</option><option value="1">PDF</option><option value="2">MOBI</option></select>"#
                .into(),
            poster_field: None,
            screenshot_field: None,

            spa: None,
            };
    let info = ReleaseInfo {
        name: "T".into(),
        ..Default::default()
    };
    let d = analyze_form("sv", "声之形", &prep, &info);
    assert!(
        d.core_gaps().iter().all(|g| !g.contains("audiocodec")),
        "{:?}",
        d.core_gaps()
    );
    assert!(d.soft_gaps().iter().any(|g| g.contains("audiocodec_sel")));
}

#[test]
fn vertical_site_type_is_soft_not_core() {
    // haitang/kelu 实测：曲艺/垂直站分类里没有影视类，样本不适配不算表单缺口
    let form = r#"<select name="type"><option value="0">请选择</option><option value="4097">戏曲</option><option value="1">相声</option></select>"#;
    let (fs, _p, notes) = build_upload_fields(&drill_release(), form, &[]);
    assert_eq!(field_lookup(&fs, "type").unwrap_or("0"), "0");
    assert!(notes.iter().any(|n| n.contains("分类")), "{notes:?}");
    let prep = PreparedUpload {
        action: "https://x/takeupload.php".into(),
        form_url: "https://x/upload.php".into(),
        fields: fs,
        picked_tags: vec![],
        tag_warn: None,
        select_notes: notes,
        required_gaps: vec![],
        form_html: form.into(),
        poster_field: None,
        screenshot_field: None,

        spa: None,
    };
    let d = analyze_form("ht", "海棠", &prep, &drill_release());
    assert!(
        d.core_gaps().iter().all(|g| !g.contains("type")),
        "{:?}",
        d.core_gaps()
    );
    assert!(d.soft_gaps().iter().any(|g| g.contains("分类")));
}

#[test]
fn meta_tags_are_not_form_fields() {
    // hdcity 实测：<meta name="description"> 不能当成简介字段
    let page = r#"<meta name="description" content="HDCiTY is a platform">
<form action="takeupload.php"><input type="file" name="file"><input type="hidden" name="uid" value="1"></form>"#;
    assert!(!form_has(page, "description"));
    assert!(form_has(page, "file"));
    assert!(form_has(page, "uid"));
}

#[test]
fn gazelle_field_names_fallback() {
    // dicmusic 实测：Gazelle 架构用 title/subtitle/release_desc
    let form = r#"<form action="upload.php"><input type="file" name="file_input">
<input type="text" name="title"><input type="text" name="subtitle">
<textarea name="release_desc"></textarea></form>"#;
    let (fs, _p, _n) = build_upload_fields(&drill_release(), form, &[]);
    let f = |k: &str| field_lookup(&fs, k).unwrap_or("").to_string();
    assert_eq!(
        f("title"),
        "The.Disguiser.Complete.1080p.HDTV.x264.AAC-JING"
    );
    assert_eq!(
        f("subtitle"),
        "国产剧--伪装者[无台标完整版 全41集1080P][中字]"
    );
    assert!(
        f("release_desc").contains("MediaInfo"),
        "MediaInfo 内嵌简介"
    );
}

#[test]
fn separate_mediainfo_field_strips_source_mediainfo_from_descr() {
    // LuckPT 官方预审现场：源简介带 MediaInfo 技术块，目标站有 technical_info
    // 独立栏，简介里必须剪掉技术块，否则判“简介包含 MediaInfo 文本”。
    let form = r#"<form action="takeupload.php"><input type="file" name="file">
<textarea name="descr"></textarea><textarea name="technical_info"></textarea></form>"#;
    let mut info = drill_release();
    info.descr = format!(
        "{}\n[quote][b]MediaInfo[/b]\n[code]{}[/code][/quote]",
        info.descr, info.mediainfo
    );
    let (fs, _p, _n) = build_upload_fields(&info, form, &[]);
    let descr = field_lookup(&fs, "descr").unwrap_or("");
    let technical = field_lookup(&fs, "technical_info").unwrap_or("");
    assert!(!descr.contains("Unique ID"), "简介仍带 MediaInfo：{descr}");
    assert!(descr.contains("演练样本简介"));
    assert!(technical.contains("Unique ID"), "独立栏没填 MediaInfo");
}

#[test]
fn missing_title_field_is_note_not_gap() {
    // tjupt 实测：表单没有标题输入框，标题由种子文件名自动生成
    let form = r#"<form action="takeupload.php"><input type="file" name="file">
<select name="type"><option value="0">请选择</option><option value="402">剧集</option></select>
<textarea name="descr"></textarea></form>"#;
    let (fs, _p, _n) = build_upload_fields(&drill_release(), form, &[]);
    assert!(field_lookup(&fs, "name").is_none());
    let prep = PreparedUpload {
        action: "https://x/takeupload.php".into(),
        form_url: "https://x/upload.php".into(),
        fields: fs,
        picked_tags: vec![],
        tag_warn: None,
        select_notes: _n,
        required_gaps: vec![],
        form_html: form.into(),
        poster_field: None,
        screenshot_field: None,

        spa: None,
    };
    let d = analyze_form("tjupt", "北洋", &prep, &drill_release());
    assert!(d.title_auto);
    assert!(
        d.core_gaps().iter().all(|g| !g.contains("标题")),
        "{:?}",
        d.core_gaps()
    );
}

#[test]
fn run_reseed_refuses_when_publish_gate_closed() {
    // 总闸关闭时必须在任何网络动作之前 bail（CLI/GUI/autopost 共用这道闸）
    let dir = std::env::temp_dir().join(format!("bsend-reseed-gate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cfg_path = dir.join("boxsend.json");
    std::fs::write(
            &cfg_path,
            r#"{
              "sourceSites": [{"id": "luckpt", "name": "LuckPT", "url": "https://pt.luckpt.de/", "framework": "NexusPHP", "enabled": true}],
              "targetSites": ["luckpt"],
              "downloader": {"url": "http://127.0.0.1:1", "username": "u", "password": "p"},
              "assist": {"publishEnabled": false}
            }"#,
        )
        .unwrap();
    let cfg = crate::config::Config::load(&cfg_path).unwrap();
    let qb = crate::qbittorrent::QBittorrent::new(&cfg.downloader.url, "u", "p").unwrap();
    let mut index = crate::index::ContentIndex::load(&cfg.coverage_state_path());
    let req = request_from_draft(
        "m:gate",
        "Gate Test",
        "luckpt",
        "https://pt.luckpt.de/details.php?id=1",
        "luckpt",
    );
    let err = run_reseed(&cfg, &qb, &req, &mut index, &mut |_| {}, None).unwrap_err();
    assert!(
        format!("{err:#}").contains("publishEnabled"),
        "错误必须点明总闸：{err:#}"
    );
}

#[test]
fn review_render_masks_secret_field_values() {
    let prepared = PreparedUpload {
        action: "https://x/takeupload.php".into(),
        form_url: "https://x/upload.php".into(),
        fields: vec![
            ("name".into(), "Show.Name.2026".into()),
            ("passkey".into(), "abc123".into()),
            ("c_secure_pass".into(), "deadbeef".into()),
            ("descr".into(), "简介".into()),
        ],
        picked_tags: vec![],
        tag_warn: None,
        select_notes: vec![],
        required_gaps: vec![],
        form_html: String::new(),
        poster_field: None,
        screenshot_field: None,

        spa: None,
    };
    let rep = ReviewReport {
        info: ReleaseInfo::default(),
        preflight: Preflight::default(),
        prepared,
        audit: None,
        audit_note: None,
        carry: None,
    };
    let text = rep.render(200);
    assert!(text.contains("name = Show.Name.2026"), "{text}");
    assert!(text.contains("passkey = <已隐藏 len=6>"), "{text}");
    assert!(text.contains("descr = 简介"), "{text}");
    assert!(!text.contains("abc123"), "passkey 值泄漏：{text}");
    assert!(!text.contains("deadbeef"), "secure 值泄漏：{text}");
    // dump_fields 同样走脱敏
    let dump = dump_fields(&[
        ("passkey".into(), "abc123".into()),
        ("name".into(), "Show".into()),
    ]);
    assert!(!dump.contains("abc123"), "{dump}");
    assert!(dump.contains("name=Show"), "{dump}");

    // 结构化输出同样不能泄漏凭据；字段列表保留名称和脱敏后的长度。
    let value = rep.to_json(200);
    let fields = value["fields"].as_array().unwrap();
    let passkey = fields
        .iter()
        .find(|f| f["name"] == "passkey")
        .expect("JSON 应保留 passkey 字段名");
    assert_eq!(passkey["redacted"], true);
    assert!(passkey["value"]
        .as_str()
        .unwrap()
        .contains("<已隐藏 len=6>"));
    assert!(!value.to_string().contains("abc123"), "JSON 泄漏 passkey");
    assert_eq!(value["images"], 0);
    let pf = PreflightReport {
        review: rep,
        gates: vec![],
        duplicate: TargetDuplicateScan {
            checked: true,
            hit: Some(TargetDuplicateHit {
                detail_url: "https://x/details.php?id=1".into(),
                title: "Show.Name.2026".into(),
                via: "name",
                note: None,
            }),
            ..TargetDuplicateScan::default()
        },
    };
    let out = pf.to_json(0);
    assert_eq!(out["ready"], false, "判重命中不能算 ready");
    assert!(out["manualChecks"].as_array().unwrap().len() >= 5);
    assert_eq!(out["targetDuplicate"]["hit"]["via"], "name");
    assert!(out["blockers"]
        .as_array()
        .unwrap()
        .iter()
        .any(|b| b.as_str().unwrap().contains("目标站已有条目")));
}

#[test]
fn preflight_lists_same_name_other_versions_without_blocking() {
    let make = |duplicate: TargetDuplicateScan| PreflightReport {
        review: ReviewReport {
            info: ReleaseInfo::default(),
            preflight: Preflight::default(),
            prepared: PreparedUpload {
                action: String::new(),
                form_url: String::new(),
                fields: vec![],
                picked_tags: vec![],
                tag_warn: None,
                select_notes: vec![],
                required_gaps: vec![],
                form_html: String::new(),
                poster_field: None,
                screenshot_field: None,

                spa: None,
            },
            audit: None,
            audit_note: None,
            carry: None,
        },
        gates: vec![],
        duplicate,
    };

    let pf = make(TargetDuplicateScan {
        checked: true,
        other_versions: vec![TargetDuplicateHit {
            detail_url: "https://x/details.php?id=9".into(),
            title: "Show.Name.2026.2160p".into(),
            via: "name",
            note: None,
        }],
        other_versions_checked: true,
        ..TargetDuplicateScan::default()
    });
    // 同片其他版本不算重复，不能把 ready 打成 false
    assert!(pf.ready(), "同片其他版本不能阻断提交");
    let text = pf.render(200);
    assert!(
        text.contains("目标站另有同片其他版本 1 条（按片名/译名查，不算重复，发布前确认）"),
        "{text}"
    );
    assert!(text.contains("Show.Name.2026.2160p"), "{text}");
    let out = pf.to_json(0);
    assert_eq!(
        out["targetDuplicate"]["otherVersions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(out["targetDuplicate"]["otherVersionsChecked"], true);

    // 没核对完只能写“未核对”，并作为警告露出，不能冒充“站内没有其他版本”
    let unchecked = make(TargetDuplicateScan {
        checked: true,
        other_versions_checked: false,
        other_versions_note: Some("检索预算用完，本轮没核对".into()),
        ..TargetDuplicateScan::default()
    });
    let text = unchecked.render(200);
    assert!(
        text.contains("同片其他版本：未核对（检索预算用完，本轮没核对）"),
        "{text}"
    );
    let out = unchecked.to_json(0);
    assert!(out["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .any(|w| w.as_str().unwrap().contains("同片其他版本未核对")));

    // 译名命中且大小在 0.01 GB 内、制作组/视频/音频一致，才按判重命中阻断
    let alias_hit = make(TargetDuplicateScan {
        checked: true,
        hit: Some(TargetDuplicateHit {
            detail_url: "https://x/details.php?id=7002".into(),
            title: "Next Sohee 2022 1080p FRA Blu-ray AVC".into(),
            via: "译名",
            note: Some("制作组 Psaro、视频 h264、音频 dts-hd ma 一致".into()),
        }),
        ..TargetDuplicateScan::default()
    });
    assert!(!alias_hit.ready(), "译名同名同大小必须阻断");
    assert!(alias_hit
        .blockers()
        .iter()
        .any(|b| b.contains("判重方式：译名")));
    let text = alias_hit.render(200);
    assert!(text.contains("目标站判重：命中"), "{text}");
}

#[test]
fn preflight_blocks_when_local_old_record_already_on_target() {
    // 站内搜索没命中，但同一内容换过内容键、旧格子已经在目标站发布：
    // 真发会在上传前被“本地同名内容已有旧记录”拦下，预检必须提前报出来。
    let pf = PreflightReport {
        review: ReviewReport {
            info: ReleaseInfo::default(),
            preflight: Preflight::default(),
            prepared: PreparedUpload {
                action: String::new(),
                form_url: String::new(),
                fields: vec![],
                picked_tags: vec![],
                tag_warn: None,
                select_notes: vec![],
                required_gaps: vec![],
                form_html: String::new(),
                poster_field: None,
                screenshot_field: None,
                spa: None,
            },
            audit: None,
            audit_note: None,
            carry: None,
        },
        gates: vec![],
        duplicate: TargetDuplicateScan {
            checked: true,
            local_existing: Some(LocalDuplicateClaim {
                content_key: "m:6670376785b4a878".into(),
                status: "已转种",
                detail_url: Some("https://www.hdkyl.in/details.php?id=483983".into()),
            }),
            ..TargetDuplicateScan::default()
        },
    };
    assert!(!pf.ready(), "本地旧记录已在目标站，不能报 ready");
    assert!(pf
        .blockers()
        .iter()
        .any(|b| b.contains("本地已有同站旧记录")));
    let text = pf.render(200);
    assert!(text.contains("m:6670376785b4a878"), "{text}");
    assert!(text.contains("details.php?id=483983"), "{text}");
    let out = pf.to_json(0);
    assert_eq!(out["ready"], false);
    assert_eq!(
        out["targetDuplicate"]["localExisting"]["contentKey"],
        "m:6670376785b4a878"
    );
}

#[test]
fn form_action_prefers_upload_form_over_nav_search() {
    // 导航搜索表单排在前面，上传表单在后：action 必须取上传块里的 takeupload.php，
    // 不能整页取第一个 <form> 误配成 search.php（tangpt/longpt 实机故障）
    let base = Url::parse("https://x.example/")
        .unwrap()
        .join("upload.php")
        .unwrap();
    let page = r#"<form action="search.php"><input name="search"><select name="search_area"><option value="1">全站</option></select></form>
<form action="takeupload.php" method="post" enctype="multipart/form-data"><input type="file" name="torrent"></form>"#;
    assert_eq!(
        form_action(page, &base).unwrap().as_deref(),
        Some("https://x.example/takeupload.php")
    );
}

#[test]
fn form_action_rejects_offsite_absolute_endpoint() {
    let base = Url::parse("https://city.example/upload.php").unwrap();
    for action in [
        "https://up.other-domain.cc/takeupload.php",
        "//up.other-domain.cc/takeupload.php",
    ] {
        let page = format!(
            r#"<form action="{action}" enctype="multipart/form-data"><input type="file" name="torrent"></form>"#
        );
        let error = form_action(&page, &base).unwrap_err();
        assert!(format!("{error:#}").contains("站外"), "{error:#}");
    }
}

#[test]
fn form_action_resolves_relative_to_current_upload_page() {
    let page = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="torrent"></form>"#;
    let root = Url::parse("https://x.example/upload.php").unwrap();
    assert_eq!(
        form_action(page, &root).unwrap().as_deref(),
        Some("https://x.example/takeupload.php")
    );

    let subdir = Url::parse("https://x.example/pt/upload.php").unwrap();
    assert_eq!(
        form_action(page, &subdir).unwrap().as_deref(),
        Some("https://x.example/pt/takeupload.php")
    );

    let parent = r#"<form action="../takeupload.php" enctype="multipart/form-data"><input type="file" name="torrent"></form>"#;
    assert_eq!(
        form_action(parent, &subdir).unwrap().as_deref(),
        Some("https://x.example/takeupload.php")
    );
}

#[test]
fn attr_reads_unquoted_name_without_matching_other_attributes() {
    assert_eq!(
        form::attr("<select name=type id=browsecat>", "name").as_deref(),
        Some("type")
    );
    assert_eq!(
        form::attr("<input data-name=wrong name=name />", "name").as_deref(),
        Some("name")
    );
    assert_eq!(form::attr("<input filename=wrong />", "name"), None);
}

#[test]
fn qingwa_offers_form_without_file_input_resolves_new_offer_action() {
    let page = r#"<html><body><nav><form action="search.php"><input name="search"></form></nav>
<form id="compose" action="?new_offer=1" name="compose" method="post">
<select name="type"></select><input name="name"><input name="picture"><textarea name="body"></textarea>
</form></body></html>"#;
    let base = Url::parse("https://qingwapt.com/offers.php?add_offer=1").unwrap();
    assert_eq!(
        form_action(page, &base).unwrap().as_deref(),
        Some("https://qingwapt.com/offers.php?new_offer=1")
    );
}

#[test]
fn prepare_upload_uses_final_redirected_upload_url_as_form_base() {
    let page = r#"<html><body><form action="takeupload.php" method="post" enctype="multipart/form-data">
<input type="hidden" name="passkey" value="secret">
<input type="text" name="name"><input type="file" name="file"><textarea name="descr"></textarea>
</form></body></html>"#;
    let server = MockServer::start(move |method, path| match (method, path) {
        ("GET", "/upload.php") => redirect_http_response(302, "/pt/upload.php"),
        ("GET", "/pt/upload.php") => raw_http_response(200, page.as_bytes()),
        _ => raw_http_response(404, b"not found"),
    });
    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let prep = prepare_upload(&target, &ReleaseInfo::default()).unwrap();

    assert_eq!(prep.form_url, format!("{}/pt/upload.php", server.base));
    assert_eq!(prep.action, format!("{}/pt/takeupload.php", server.base));
    assert!(prep.fields.contains(&("passkey".into(), "secret".into())));
    assert_eq!(
        server.requests(),
        vec![
            "GET /upload.php".to_string(),
            "GET /pt/upload.php".to_string()
        ]
    );
}

#[test]
fn prepare_upload_applies_tag_policy_and_blocks_unknown_tag() {
    // 真实上传路径必须用标签判据：DIY 按标题勾上，没见过的文案进必填缺口。
    let page = r#"<html><body><form action="takeupload.php" method="post" enctype="multipart/form-data">
<input type="hidden" name="passkey" value="secret">
<input type="text" name="name"><input type="file" name="file"><textarea name="descr"></textarea>
<label><input type="checkbox" name="tags[4][]" value="4">DIY</label>
<label><input type="checkbox" name="tags[4][]" value="99">没见过的标签</label>
</form></body></html>"#;
    let server = MockServer::start(move |method, path| match (method, path) {
        ("GET", "/upload.php") => raw_http_response(200, page.as_bytes()),
        _ => raw_http_response(404, b"not found"),
    });
    let target = crate::sites::nexusphp::NexusPhp::new(
        "panda",
        "Panda",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let info = ReleaseInfo {
        name: "Murder.by.Death.1976.1080p.BluRay.AVC.DTS-HD.MA.2.0-DiY@HDHome".into(),
        ..Default::default()
    };
    let prep = prepare_upload(&target, &info).unwrap();

    assert!(
        prep.picked_tags.iter().any(|t| t == "DIY"),
        "{:?}",
        prep.picked_tags
    );
    assert!(
        prep.required_gaps
            .iter()
            .any(|g| g.contains("没见过的标签")),
        "{:?}",
        prep.required_gaps
    );
}

#[test]
fn form_action_empty_query_and_fragment_keep_current_upload_page() {
    let base = Url::parse("https://x.example/pt/upload.php?mode=edit").unwrap();
    for action in ["", "?", "#"] {
        let page = format!(
            r#"<form action="{action}" enctype="multipart/form-data"><input type="file" name="torrent"></form>"#
        );
        assert_eq!(
            form_action(&page, &base).unwrap().as_deref(),
            Some(base.as_str()),
            "action={action:?} 必须保留当前上传页"
        );
    }
    let missing = r#"<form method="post" enctype="multipart/form-data"><input type="file" name="torrent"></form>"#;
    assert_eq!(
        form_action(missing, &base).unwrap().as_deref(),
        Some(base.as_str())
    );
}

#[test]
fn non_upload_endpoint_blocks_navigation_pages() {
    let base = Url::parse("https://x.example/upload.php").unwrap();
    for bad in [
        "search.php",
        "bonusrain.php",
        "login.php",
        "index.php",
        "torrents.php",
        "browse.php",
        "details.php",
    ] {
        let action = resolve_url(bad, &base);
        assert!(
            non_upload_endpoint(&action, &base).is_some(),
            "{bad} 必须被拦截"
        );
    }
    // 上传端点不拦；站外地址由 form_action 单独拒绝
    assert!(non_upload_endpoint("https://x.example/takeupload.php", &base).is_none());
    assert!(non_upload_endpoint("https://up.other.cc/takeupload.php", &base).is_none());
}

#[test]
fn drill_select_options_excludes_nav_search() {
    let page = r#"<form action="search.php"><select name="search_area"><option value="1">全站</option></select></form>
<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="torrent">
<select name="type"><option value="0">请选择</option><option value="404">剧集</option></select>
<select name="medium_sel[4]"><option value="0">请选择</option><option value="7">HDTV</option></select></form>"#;
    let opts = drill_select_options(page);
    assert_eq!(opts.len(), 2, "{opts:?}");
    assert_eq!(opts[0].0, "type");
    assert!(opts[0].1.contains(&("404".to_string(), "剧集".to_string())));
    assert_eq!(opts[1].0, "medium_sel[4]");
    assert!(opts[1].1.contains(&("7".to_string(), "HDTV".to_string())));
}

fn prep_from_form(form: &str) -> PreparedUpload {
    let (fields, picked, notes) = build_upload_fields(&drill_release(), form, &[]);
    PreparedUpload {
        action: "https://x/takeupload.php".into(),
        form_url: "https://x/upload.php".into(),
        fields,
        picked_tags: picked,
        tag_warn: None,
        select_notes: notes,
        required_gaps: vec![],
        form_html: form.into(),
        poster_field: None,
        screenshot_field: None,
        spa: None,
    }
}

#[test]
fn ptlgs_selects_other_team_instead_of_zero() {
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file"><select name="team_sel[4]"><option value="0">请选择</option><option value="5">Other</option></select></form>"#;
    let (fields, _, _) = build_upload_fields_for_site(&drill_release(), form, &[], "ptlgs");
    assert_eq!(
        fields
            .iter()
            .find(|(n, _)| n == "team_sel[4]")
            .map(|(_, v)| v.as_str()),
        Some("5")
    );
}

#[test]
fn panda_selects_other_team_instead_of_zero() {
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file"><select name="team_sel[4]"><option value="0">请选择一项</option><option value="5">Other</option></select></form>"#;
    let (fields, _, _) = build_upload_fields_for_site(&drill_release(), form, &[], "panda");
    assert_eq!(
        fields
            .iter()
            .find(|(n, _)| n == "team_sel[4]")
            .map(|(_, v)| v.as_str()),
        Some("5")
    );
}

#[test]
fn xingyunge_selects_other_team_instead_of_zero() {
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file"><select name="team_sel[4]"><option value="0">请选择一项</option><option value="5">Other</option></select></form>"#;
    let (fields, _, _) = build_upload_fields_for_site(&drill_release(), form, &[], "xingyunge");
    assert_eq!(
        fields
            .iter()
            .find(|(n, _)| n == "team_sel[4]")
            .map(|(_, v)| v.as_str()),
        Some("5")
    );
}

#[test]
fn hdfans_fills_bd_diy_region_and_group() {
    let info = ReleaseInfo {
        name: "Suffragette.2015.1080p.Blu-ray.AVC.DTS-HD.MA.5.1-DIY@Audies".into(),
        subtitle: "女权之声".into(),
        descr: "◎产　　地　英国".into(),
        ..Default::default()
    };
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file">
<select name="medium_sel[4]"><option value="0">请选择一项</option><option value="21">BD原盘</option><option value="22">BD DIY</option><option value="23">BD Remux</option><option value="5">WEB-DL</option></select>
<select name="processing_sel[4]"><option value="0">请选择一项</option><option value="1">CN/中国大陆</option><option value="3">UK/英国</option><option value="9">Other/其他</option></select>
<select name="team_sel[4]"><option value="0">请选择一项</option><option value="29">Audies</option><option value="27">Others</option></select>
</form>"#;
    let (fields, _, _) = build_upload_fields_for_site(&info, form, &[], "hdfans");
    let get = |n: &str| fields.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str());
    assert_eq!(get("medium_sel[4]"), Some("22"));
    assert_eq!(get("processing_sel[4]"), Some("3"));
    assert_eq!(get("team_sel[4]"), Some("29"));
}

#[test]
fn hdfans_region_uses_production_country_not_mpaa_line() {
    let info = ReleaseInfo {
        name: "The.Best.Offer.2013.1080p.NF.WEB-DL.x264.DDP.5.1-CMCTV".into(),
        subtitle: "最佳出价".into(),
        descr: "◎产　　地　意大利\n◎MPAA评级　R(美国) / T(Italy) / III(香港)".into(),
        ..Default::default()
    };
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file">
<select name="processing_sel[4]"><option value="0">请选择一项</option><option value="1">CN/中国大陆</option><option value="4">HK/香港</option><option value="5">TW/台湾</option><option value="2">US/美国</option><option value="8">EU/欧洲</option><option value="9">Other/其他</option></select>
</form>"#;
    let (fields, _, _) = build_upload_fields_for_site(&info, form, &[], "hdfans");
    assert_eq!(region_from_metadata(&info.descr), Some("意大利"));
    assert_eq!(
        match_region_option(
            &[
                ("2".to_string(), "US/美国".to_string()),
                ("8".to_string(), "EU/欧洲".to_string()),
            ],
            "意大利"
        )
        .map(|(v, _)| v),
        Some("8".to_string())
    );
    assert_eq!(
        fields
            .iter()
            .find(|(n, _)| n == "processing_sel[4]")
            .map(|(_, v)| v.as_str()),
        Some("8")
    );
}

#[test]
fn ptba_maps_diy_bluray_and_raw_processing() {
    let info = ReleaseInfo {
        name: "Suffragette.2015.1080p.Blu-ray.AVC.DTS-HD.MA.5.1-DIY@Audies".into(),
        subtitle: "女权之声".into(),
        ..Default::default()
    };
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file">
<select name="source_sel[4]"><option value="0">请选择一项</option><option value="1">Blu-ray(原盘)</option><option value="19">Blu-ray/DIY</option></select>
<select name="medium_sel[4]"><option value="0">请选择一项</option><option value="1">Blu-ray(原盘)</option><option value="19">Blu-ray/DIY</option></select>
<select name="processing_sel[4]"><option value="0">请选择一项</option><option value="1">Raw</option><option value="2">Encode</option></select>
<select name="team_sel[4]"><option value="0">请选择一项</option><option value="5">Other</option></select>
</form>"#;
    let (fields, _, _) = build_upload_fields_for_site(&info, form, &[], "ptba");
    let get = |n: &str| fields.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str());
    assert_eq!(get("source_sel[4]"), Some("19"));
    assert_eq!(get("medium_sel[4]"), Some("19"));
    assert_eq!(get("processing_sel[4]"), Some("1"));
    assert_eq!(get("team_sel[4]"), Some("5"));
}

#[test]
fn kufei_maps_bd_labels_by_structure() {
    // 苦啡上传页的媒介档是「BD 原盘 / BD DIY / BD Remux / UHD…」，没有
    // 「Blu-ray」字样；2026-12-12《女权之声》预检时 medium_sel 曾留 0。
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file">
<select name="medium_sel[4]"><option value="0">请选择一项</option><option value="16">Others</option><option value="12">HDTV</option><option value="11">WEB-DL</option><option value="6">BD Remux</option><option value="5">BD DIY</option><option value="4">BD 原盘</option><option value="3">UHD Remux</option><option value="2">UHD DIY</option><option value="1">UHD原盘</option></select>
</form>"#;
    let case = |name: &str| {
        let info = ReleaseInfo {
            name: name.into(),
            ..Default::default()
        };
        let (fields, _, _) = build_upload_fields_for_site(&info, form, &[], "kufei");
        fields
            .iter()
            .find(|(n, _)| n == "medium_sel[4]")
            .map(|(_, v)| v.clone())
    };
    assert_eq!(
        case("Suffragette 2015 1080p Blu-ray AVC DTS-HD MA 5.1-DIY@Audies"),
        Some("5".into()),
        "1080p 蓝光 DIY 要选「BD DIY」"
    );
    assert_eq!(
        case("Suffragette 2015 1080p Blu-ray AVC DTS-HD MA 5.1"),
        Some("4".into()),
        "普通 1080p 蓝光要选「BD 原盘」"
    );
    assert_eq!(
        case("Suffragette 2015 2160p UHD Blu-ray HEVC DTS-HD MA 5.1-DIY@Audies"),
        Some("2".into()),
        "4K 蓝光 DIY 要选「UHD DIY」"
    );
    let info = ReleaseInfo {
        name: "Suffragette 2015 1080p Blu-ray AVC DTS-HD MA 5.1-DIY@Audies".into(),
        ..Default::default()
    };
    let (_, _, notes) = build_upload_fields_for_site(&info, form, &[], "kufei");
    assert!(
        !notes.iter().any(|n| n.contains("选项没配对")),
        "苦啡已按结构选好媒介档，不应再留「Blu-ray 选项没配对」的提示：{notes:?}"
    );
}

#[test]
fn qingwa_selects_other_team_instead_of_zero() {
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file"><select name="team_sel[4]"><option value="0">请选择一项</option><option value="5">Other</option><option value="6">FROG</option></select></form>"#;
    let (fields, _, _) = build_upload_fields_for_site(&drill_release(), form, &[], "qingwa");
    assert_eq!(
        fields
            .iter()
            .find(|(n, _)| n == "team_sel[4]")
            .map(|(_, v)| v.as_str()),
        Some("5")
    );
}

#[test]
fn qingwa_complete_series_gets_s01_and_year() {
    let info = ReleaseInfo {
        name: "The.Disguiser.Complete.HDTV.1080p.AAC.x264-JING".into(),
        subtitle: "国产剧--伪装者[无台标完整版 全41集1080P]".into(),
        descr: "◎出品时间 2015年1月".into(),
        ..Default::default()
    };
    assert_eq!(
        title_for_site(&info, "qingwa"),
        "The.Disguiser.Complete.S01.2015.HDTV.1080p.AAC.x264-JING",
        "青蛙剧集标题必须带 S01，年份排在 S01 后面，满足站点 S**E** 检查"
    );
}

#[test]
fn cyanbug_complete_series_gets_year_and_episode_range() {
    let info = ReleaseInfo {
        name: "The Disguiser 1080p HDTV x264 AAC-JING".into(),
        subtitle: "国产剧--伪装者[无台标完整版 全41集1080P]".into(),
        descr: "◎出品时间 2015年1月".into(),
        ..Default::default()
    };
    assert_eq!(
        title_for_site(&info, "cyanbug"),
        "The Disguiser 2015 S01E01-E41 1080p HDTV x264 AAC-JING",
        "大青虫电视剧标题要带年份和季集；整季手写 S01E01-E41"
    );
}

#[test]
fn cyanbug_keeps_existing_episode_marker() {
    let info = ReleaseInfo {
        name: "The.Disguiser.2015.S01E01.1080p.HDTV.x264-JING".into(),
        subtitle: "全41集".into(),
        ..Default::default()
    };
    assert_eq!(
        title_for_site(&info, "cyanbug"),
        "The.Disguiser.2015.S01E01.1080p.HDTV.x264-JING",
        "标题已有 SxxExx 时不能重复补范围"
    );
}

#[test]
fn cyanbug_selects_other_team_instead_of_zero() {
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file"><select name="team_sel[4]"><option value="0">请选择一项</option><option value="5">Other</option><option value="4">WiKi</option></select></form>"#;
    let (fields, _, _) = build_upload_fields_for_site(&drill_release(), form, &[], "cyanbug");
    assert_eq!(
        fields
            .iter()
            .find(|(n, _)| n == "team_sel[4]")
            .map(|(_, v)| v.as_str()),
        Some("5")
    );
}

#[test]
fn dragonhd_adds_year_series_and_other_team() {
    let info = ReleaseInfo {
        name: "The.Disguiser.Complete.HDTV.1080p.AAC.x264-JING".into(),
        subtitle: "国产剧--伪装者[无台标完整版 全41集1080P]".into(),
        descr: "◎出品时间 2015年1月".into(),
        ..Default::default()
    };
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file"><input type="text" name="name" value="">
<select name="team_sel"><option value="0">请选择</option><option value="8">Other</option></select>
</form>"#;
    let (fields, _, _) = build_upload_fields_for_site(&info, form, &[], "dragonhd");
    let get = |n: &str| fields.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str());
    assert_eq!(
        get("name"),
        Some("The.Disguiser.Complete.2015.S01.HDTV.1080p.AAC.x264-JING")
    );
    assert_eq!(get("team_sel"), Some("8"));
}

#[test]
fn qingwa_moves_series_marker_before_year() {
    let info = ReleaseInfo {
        name: "Alice.in.Borderland.2020.S01.2160p.NF.WEB-DL.DDP5.1.H.265".into(),
        ..Default::default()
    };
    assert_eq!(
        title_for_site(&info, "qingwa"),
        "Alice.in.Borderland.S01.2020.2160p.NF.WEB-DL.DDP5.1.H.265"
    );
    assert_eq!(
        title_for_site(&info, "novahd"),
        "Alice.in.Borderland.S01.2020.2160p.NF.WEB-DL.DDP5.1.H.265"
    );
}

#[test]
fn city13_fills_region_in_processing_field() {
    let info = ReleaseInfo {
        name: "Mad.Men.S01-S07.2007-2014.1080p.Blu-ray.x265.AC3￡cXcY@FRDS".into(),
        descr: "◎国　　家　美国".into(),
        ..Default::default()
    };
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file"><input type="text" name="name" value="">
<select name="processing_sel[4]"><option value="0">请选择一项</option><option value="1">中国（含港澳台）</option><option value="2">日本</option><option value="3">泰国</option><option value="4">印度</option><option value="5">韩国</option><option value="6">欧美</option><option value="7">Other（其他）&#8203;</option></select>
</form>"#;
    let (fields, _, _) = build_upload_fields_for_site(&info, form, &[], "city13");
    assert_eq!(
        fields
            .iter()
            .find(|(n, _)| n == "processing_sel[4]")
            .map(|(_, v)| v.as_str()),
        Some("6")
    );
}

#[test]
fn city13_fills_other_team_when_group_not_listed() {
    let info = ReleaseInfo {
        name: "Coraline.2009.1080p.USA.Blu-ray.AVC.DTS-HD.MA.5.1-PIXELPOLICE".into(),
        ..Default::default()
    };
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file"><input type="text" name="name" value="">
<select name="team_sel[4]"><option value="0">请选择一项</option><option value="6">FRDS</option><option value="11">Other</option></select>
</form>"#;
    let (fields, _, _) = build_upload_fields_for_site(&info, form, &[], "city13");
    assert_eq!(
        fields
            .iter()
            .find(|(n, _)| n == "team_sel[4]")
            .map(|(_, v)| v.as_str()),
        Some("11")
    );
}

#[test]
fn picked_tags_use_wanted_label_not_form_value() {
    // luckpt form values are numeric; picked_tags must keep the requested label
    // ("中字"), otherwise enforce_chinese_sub_tag reports a checked tag as missing.
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file"><input type="checkbox" name="tags[4][]" value="6">中字</form>"#;
    let (_, picked, _) = build_upload_fields(&drill_release(), form, &["中字"]);
    assert_eq!(picked, vec!["中字"]);
}

#[test]
fn luck_audit_payload_maps_tag_label_back_to_form_value() {
    // 官方预审要表单 value；picked_tags 存文案，送审时不能把「中字」当 id。
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file"><input type="checkbox" name="tags[4][]" value="6">中字</form>"#;
    let mut prep = prep_from_form(form);
    prep.picked_tags = vec!["中字".into()];
    let payload = build_audit_payload(&ReleaseInfo::default(), &prep);
    assert_eq!(payload["tags"][0]["id"], "6");
    assert_eq!(payload["tags"][0]["name"], "中字");
}

#[test]
fn english_audio_tag_survives_chinese_subtitles_and_title() {
    // 400击实测：有英语音轨、同时有中字/中文副标题，LuckAudit 仍点名英语标签。
    let info = ReleaseInfo {
        name: "The.400.Blows.1959.1080p.BluRay.x264-WiKi".into(),
        subtitle: "四百击".into(),
        mediainfo: "Audio #1\nLanguage : English".into(),
        descr: "法语原声".into(),
        ..Default::default()
    };
    assert!(
        wanted_tags(&info).contains(&"英语"),
        "{:?}",
        wanted_tags(&info)
    );
}

#[test]
fn luckpt_chinese_subs_requires_picked_chinese_tag() {
    // 有中文字幕但表单没勾上「中字」→ 预审硬拦；勾上了就放行。
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file"></form>"#;
    let mut prep = prep_from_form(form);
    let info = ReleaseInfo {
        name: "Show.1080p.WEB-DL".into(),
        mediainfo: "Text #1\nLanguage : Chinese\nTitle : 简体中文".into(),
        ..Default::default()
    };
    enforce_chinese_sub_tag(&mut prep, &info, "luckpt");
    assert!(
        prep.required_gaps.iter().any(|g| g.contains("中字")),
        "{:?}",
        prep.required_gaps
    );

    let mut ok = prep_from_form(form);
    ok.picked_tags.push("中字".into());
    enforce_chinese_sub_tag(&mut ok, &info, "luckpt");
    assert!(ok.required_gaps.is_empty(), "{:?}", ok.required_gaps);
}

#[test]
fn cangbao_posted_page_reports_dead_images_after_post() {
    // 藏宝阁发后复探：新种页简介两张图都打不开 → 一条警告点名 2 张；两张都能开 → 不警告。
    let html = r#"<html><body><div id="kdescr">
<img src="https://images.example.org/a.jpg"><img src="https://images.example.org/b.jpg">
</div></body></html>"#;
    let mut probed = 0usize;
    let warns = cangbao_image_warnings_with(html, &mut |_| {
        probed += 1;
        false
    });
    assert_eq!(probed, 2);
    assert_eq!(warns.len(), 1, "{warns:?}");
    assert!(warns[0].contains("2 张"), "{warns:?}");

    let mut probed_ok = 0usize;
    let warns = cangbao_image_warnings_with(html, &mut |_| {
        probed_ok += 1;
        true
    });
    assert_eq!(probed_ok, 2);
    assert!(warns.is_empty(), "{warns:?}");
}

#[test]
fn cspt_structure_gaps_cover_mediainfo_and_linked_images() {
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file">
<textarea name="descr"></textarea><textarea name="technical_info"></textarea></form>"#;
    let rules = crate::gates::SiteRules {
        separate_mediainfo: Some(true),
        descr_no_mediainfo: Some(true),
        descr_no_linked_images: Some(true),
        ..Default::default()
    };
    let mut prep = prep_from_form(form);
    // technical_info 空、简介里塞 MediaInfo、图片外层包 URL → 三条都记缺口
    for (name, value) in prep.fields.iter_mut() {
        match name.as_str() {
            "technical_info" => value.clear(),
            "descr" => {
                *value = "[quote][b]MediaInfo[/b]\n[code]General\nUnique ID : 1\nFormat : AVC\nDuration : 1h\nWidth : 1920\nHeight : 1080[/code][/quote]\n[url=https://a/1.jpg][img]https://a/1.jpg[/img][/url]".into()
            }
            _ => {}
        }
    }
    apply_site_rules_tail(&mut prep, &rules);
    enforce_structural_rules(&mut prep, &rules);
    // 转 BBCode 后已经自动剪掉简介里的 MediaInfo 技术块，只剩独立栏为空和图片包外链。
    for needle in ["MediaInfo 必须填在独立栏", "图片外层再包"] {
        assert!(
            prep.required_gaps.iter().any(|g| g.contains(needle)),
            "缺 {needle}：{:?}",
            prep.required_gaps
        );
    }
    assert!(
        !prep
            .required_gaps
            .iter()
            .any(|g| g.contains("简介里仍带 MediaInfo")),
        "技术块已自动剪掉，不该再报：{:?}",
        prep.required_gaps
    );
}

#[test]
fn multi_picks_checkboxes_match_and_fill() {
    // 标签归一命中（含别名/子串）→ 按站点真实 value 勾上；必填缺口清空
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file">
<select name="type"><option value="0">请选择</option><option value="402">剧集</option></select>
<input type="checkbox" name="style_sel[4][]" value="23"> 中字
<input type="checkbox" name="style_sel[4][]" value="24"> 国语配音
</form>"#;
    let mut prep = prep_from_form(form);
    let mut multi = std::collections::BTreeMap::new();
    multi.insert(
        "style_sel".to_string(),
        vec!["中字".to_string(), "国语".to_string()],
    );
    let rules = crate::gates::SiteRules {
        multi_picks: multi,
        required_fields: vec!["style_sel".into()],
        ..Default::default()
    };
    apply_site_rules(&mut prep, &rules, None);
    assert!(
        prep.fields
            .iter()
            .any(|(n, v)| n == "style_sel[4][]" && v == "23"),
        "{:?}",
        prep.fields
    );
    assert!(
        prep.fields
            .iter()
            .any(|(n, v)| n == "style_sel[4][]" && v == "24"),
        "{:?}",
        prep.fields
    );
    assert!(prep.required_gaps.is_empty(), "{:?}", prep.required_gaps);
}

#[test]
fn multi_picks_miss_keeps_empty_and_reports_required_gap() {
    // 标签配不上 → 不臆造勾选，保持未选；必填门禁点名未命中标签
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file">
<select name="type"><option value="0">请选择</option><option value="402">剧集</option></select>
<input type="checkbox" name="style_sel[4][]" value="23"> 内嵌字幕
<input type="checkbox" name="style_sel[4][]" value="24"> 粤语
</form>"#;
    let mut prep = prep_from_form(form);
    let mut multi = std::collections::BTreeMap::new();
    multi.insert(
        "style_sel".to_string(),
        vec!["中字".to_string(), "国语".to_string()],
    );
    let rules = crate::gates::SiteRules {
        multi_picks: multi,
        required_fields: vec!["style_sel".into()],
        ..Default::default()
    };
    apply_site_rules(&mut prep, &rules, None);
    assert!(
        !prep.fields.iter().any(|(n, _)| n.starts_with("style_sel")),
        "{:?}",
        prep.fields
    );
    assert_eq!(
        prep.required_gaps,
        vec!["必填缺失：style_sel[4][]（配置标签未命中：中字/国语）".to_string()]
    );
}

#[test]
fn required_tags_52_checkbox_auto_selected_or_blocked() {
    // 配置要求勾 ⛵方舟（value 52；13 是杜比、51 是合并，不能混勾）
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file">
<input type="checkbox" name="tags[4][]" value="52"> 方舟
<input type="checkbox" name="tags[4][]" value="13"> 杜比
</form>"#;
    let mut prep = prep_from_form(form);
    let rules = crate::gates::SiteRules {
        required_tags: vec![crate::gates::RequiredTag {
            field: "tags[4][]".into(),
            value: Some("52".into()),
            label: Some("方舟".into()),
        }],
        ..Default::default()
    };
    apply_site_rules(&mut prep, &rules, None);
    assert!(
        prep.fields
            .iter()
            .any(|(n, v)| n == "tags[4][]" && v == "52"),
        "{:?}",
        prep.fields
    );
    // 杜比（13）不是方舟，不能被当成必需标签勾上
    assert!(
        !prep
            .fields
            .iter()
            .any(|(n, v)| n == "tags[4][]" && v == "13"),
        "{:?}",
        prep.fields
    );
    assert!(prep.required_gaps.is_empty(), "{:?}", prep.required_gaps);

    // 红：页面上没有配置要求的 52 → 记缺口，门禁点名是哪个必需标签没勾
    let empty_form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file"></form>"#;
    let mut prep2 = prep_from_form(empty_form);
    apply_site_rules(&mut prep2, &rules, None);
    assert!(
        prep2
            .required_gaps
            .iter()
            .any(|g| g.contains("必需标签「方舟」未勾选")),
        "{:?}",
        prep2.required_gaps
    );
}

#[test]
fn image_split_counts_poster_first_rest_screenshots() {
    // 没有独立字段：第一张简介图算海报，其余算截图
    let prep = PreparedUpload {
        action: "https://x/takeupload.php".into(),
        form_url: "https://x/upload.php".into(),
        fields: vec![(
            "descr".into(),
            "[img]https://a/1.jpg[/img]\n[img]https://a/2.jpg[/img]\n[img]https://a/3.jpg[/img]"
                .into(),
        )],
        picked_tags: vec![],
        tag_warn: None,
        select_notes: vec![],
        required_gaps: vec![],
        form_html: "<html><body><form></form></body></html>".into(),
        poster_field: None,
        screenshot_field: None,

        spa: None,
    };
    assert_eq!(image_split_counts(&prep), (1, 2));

    // 有独立字段：海报字段 1 张，截图字段按行算
    let prep2 = PreparedUpload {
        action: "https://x/takeupload.php".into(),
        form_url: "https://x/upload.php".into(),
        fields: vec![
            ("cover".into(), "https://a/1.jpg".into()),
            (
                "screenshots".into(),
                "https://a/2.jpg\nhttps://a/3.jpg".into(),
            ),
        ],
        picked_tags: vec![],
        tag_warn: None,
        select_notes: vec![],
        required_gaps: vec![],
        form_html: "<html><body><form></form></body></html>".into(),
        poster_field: Some("cover".into()),
        screenshot_field: Some("screenshots".into()),

        spa: None,
    };
    assert_eq!(image_split_counts(&prep2), (1, 2));
}

#[test]
fn image_split_counts_treats_ptgen_as_poster() {
    // UBits：ptgen 渲染海报，3 张 [img] 全是截图；不能把第一张截图误算海报
    let prep = PreparedUpload {
        action: "https://x/takeupload.php".into(),
        form_url: "https://x/upload.php".into(),
        fields: vec![(
            "descr".into(),
            "[ptgen]https://movie.douban.com/subject/1295045/[/ptgen]\n[img]https://a/1.jpg[/img]\n[img]https://a/2.jpg[/img]\n[img]https://a/3.jpg[/img]"
                .into(),
        )],
        picked_tags: vec![],
        tag_warn: None,
        select_notes: vec![],
        required_gaps: vec![],
        form_html: "<html><body><form></form></body></html>".into(),
        poster_field: None,
        screenshot_field: None,
        spa: None,
    };
    assert_eq!(image_split_counts(&prep), (1, 3));
}

#[test]
fn ubits_descr_rewritten_to_ptgen_keeps_quote_and_screenshots() {
    let info = ReleaseInfo {
        name: "The Talented Mr Ripley 1999 1080p BluRay x265 10bit DTS-HD MA 5.1-BeiTai".into(),
        subtitle: String::new(),
        descr: "[quote]\n[b]转自BeiTai，感谢原制作者发布。[/b]\n[/quote]\n\n◎译　　名　天才瑞普利\n◎片　　名　The Talented Mr. Ripley\n\n◎简　　介\n\n剧情正文。\n\n[img]https://a/1.jpg[/img]\n[img]https://a/2.jpg[/img]\n[img]https://a/3.jpg[/img]".into(),
        mediainfo: String::new(),
        imdb: Some("tt0134119".into()),
        douban: Some("1295045".into()),
        tmdb: None,
        completed_hint: false,
        repost: RepostPolicy::Allowed,
    };
    let mut fields = vec![("descr".to_string(), info.descr.clone())];
    rewrite_ubits_ptgen_descr(&mut fields, &info);
    let got = &fields[0].1;
    assert!(got.contains("[quote]")); // 转载引用保留
    assert!(got.contains("[ptgen]https://movie.douban.com/subject/1295045/[/ptgen]"));
    assert!(!got.contains("◎译　　名")); // 豆瓣字段交给 ptgen，不能重复
    assert!(!got.contains("剧情正文")); // 剧情也交给 ptgen
    assert_eq!(got.matches("[img]").count(), 3); // 3 张截图都保留
    assert!(got.find("[ptgen]").unwrap() < got.find("[img]").unwrap());
    assert!(
        got.find("[quote]").unwrap() < got.find("[ptgen]").unwrap(),
        "转种声明应排在 ptgen 前：{got}"
    );
    // 已有 ptgen 的简介（管理员改过的）不再重复插入
    let mut fields2 = vec![("descr".to_string(), got.clone())];
    rewrite_ubits_ptgen_descr(&mut fields2, &info);
    assert_eq!(fields2[0].1, *got);
}

#[test]
fn ubits_descr_rewrite_keeps_html_fieldset_quote() {
    // luckpt 这类源站用 HTML `<fieldset><legend>引用</legend>` 写声明，不是 BBCode；
    // 必须先转 BBCode 再抽 quote，否则会把制作组声明整段丢掉。
    let info = ReleaseInfo {
        name: "Armageddon 1998 1080p BluRay AVC DTS-HD MA 5.1-CMCT".into(),
        subtitle: String::new(),
        descr: r#"<fieldset><legend> 引用 </legend><b>CMCT官组作品，感谢原制作者发布。</b></fieldset><br /><br /><fieldset><legend> 引用 </legend><b>制作说明：全码DTS国语</b></fieldset><br /><br /><img src="https://a/poster.jpg" /><br /><img src="https://a/1.jpg" /><br /><img src="https://a/2.jpg" /><br /><img src="https://a/3.jpg" />"#.into(),
        mediainfo: String::new(),
        imdb: Some("tt0120591".into()),
        douban: Some("1292769".into()),
        tmdb: None,
        completed_hint: false,
        repost: RepostPolicy::Allowed,
    };
    let mut fields = vec![("descr".to_string(), info.descr.clone())];
    rewrite_ubits_ptgen_descr(&mut fields, &info);
    let got = &fields[0].1;
    assert!(
        got.contains("[quote]") && got.contains("CMCT官组作品"),
        "{got}"
    );
    assert!(got.contains("制作说明"), "{got}");
    assert!(got.contains("[ptgen]https://movie.douban.com/subject/1292769/[/ptgen]"));
    assert!(!got.contains("◎译　　名"));
    assert_eq!(got.matches("[img]").count(), 4);
    assert!(
        got.find("[quote]").unwrap() < got.find("[ptgen]").unwrap(),
        "quote 应在 ptgen 前：{got}"
    );
}

#[test]
fn ubits_descr_rewrite_keeps_quote_when_metadata_comes_first() {
    // 源站把 ◎ 字段放在转载 quote 前：删正文时不能把 quote 一起删掉
    let info = ReleaseInfo {
        name: "Armageddon 1998 1080p BluRay AVC DTS-HD MA 5.1-CMCT".into(),
        subtitle: String::new(),
        descr: "◎译　　名　绝世天劫\n◎片　　名　Armageddon\n\n[quote]\n[b]CMCT官组作品，感谢原制作者发布。[/b]\n[/quote]\n\n剧情正文。\n\n[img]https://a/1.jpg[/img]\n[img]https://a/2.jpg[/img]\n[img]https://a/3.jpg[/img]".into(),
        mediainfo: String::new(),
        imdb: Some("tt0120591".into()),
        douban: Some("1292769".into()),
        tmdb: None,
        completed_hint: false,
        repost: RepostPolicy::Allowed,
    };
    let mut fields = vec![("descr".to_string(), info.descr.clone())];
    rewrite_ubits_ptgen_descr(&mut fields, &info);
    let got = &fields[0].1;
    assert!(got.contains("[quote]")); // 源站声明必须保留
    assert!(got.contains("CMCT官组作品"));
    assert!(!got.contains("◎译　　名"));
    assert!(
        got.find("[quote]").unwrap() < got.find("[ptgen]").unwrap(),
        "quote 应在 ptgen 前：{got}"
    );
    assert_eq!(got.matches("[img]").count(), 3);
}

#[test]
fn qingwa_bluray_variants_normalized_to_bluray() {
    for variant in [
        "Blu-ray", "Blu-Ray", "BLU-RAY", "Blu-RAY", "blu-Ray", "Blu ray", "BLURAY", "bluray",
    ] {
        let name = format!("Show 2024 1080p {variant} REMUX AVC-GRP");
        let got = normalize_title_for_site(&name, "qingwa");
        assert!(got.contains("BluRay"), "{variant} → {got}");
        assert!(
            !got.contains("Blu-ray") && !got.contains("Blu ray"),
            "{variant} → {got}"
        );
    }
    // 非青蛙站保持原样
    assert_eq!(
        normalize_title_for_site("Show 2024 Blu-ray 1080p", "sbpt"),
        "Show 2024 Blu-ray 1080p"
    );
}

#[test]
fn wanted_tags_detects_remux_in_any_case() {
    for name in [
        "Show 2024 Blu-ray REMUX 1080p AVC",
        "Show 2024 blu-ray remux 1080p AVC",
        "Show 2024 Remux 1080p AVC",
    ] {
        let info = ReleaseInfo {
            name: name.into(),
            ..Default::default()
        };
        assert!(wanted_tags(&info).contains(&"Remux"), "{name}");
    }
}

#[test]
fn all_images_pruned_sets_required_gap() {
    // 剪前有图、剪后 0 张：即使站点没配图数门槛，也必须留下阻断缺口。
    let mut prep = PreparedUpload {
            action: "https://x/takeupload.php".into(),
            form_url: "https://cangbao.ge/upload.php".into(),
            fields: vec![(
                "descr".into(),
                r#"<img src="https://i.imgur.com/a.jpg"><img src="https://i.imgur.com/b.jpg"><img src="https://hdsky.me/c.jpg">"#
                    .into(),
            )],
            picked_tags: vec![],
            tag_warn: None,
            select_notes: vec![],
            required_gaps: vec![],
            form_html: "<html><body><form></form></body></html>".into(),
            poster_field: None,
            screenshot_field: None,

            spa: None,
            };
    apply_site_rules(&mut prep, &crate::gates::SiteRules::default(), None);
    assert_eq!(
        prep.required_gaps,
        vec!["简介图片全被剪掉（0 张可用）：先补可达的海报/截图再发布".to_string()]
    );
}

#[test]
fn required_single_select_empty_blocks() {
    // 必填单选（select / radio）未选 → 阻断；已选（checked/非 0 value）→ 不报缺口
    let select_form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file">
<select name="region_sel[4]"><option value="0">请选择</option><option value="1">中国大陆</option></select>
</form>"#;
    let mut prep = prep_from_form(select_form);
    let rules = crate::gates::SiteRules {
        required_fields: vec!["region_sel".into()],
        ..Default::default()
    };
    apply_site_rules(&mut prep, &rules, None);
    assert_eq!(
        prep.required_gaps,
        vec!["必填缺失：region_sel[4]".to_string()]
    );

    let radio_empty = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file">
<input type="radio" name="region_sel[4]" value="1"> 中国大陆
</form>"#;
    let mut prep2 = prep_from_form(radio_empty);
    apply_site_rules(&mut prep2, &rules, None);
    assert_eq!(
        prep2.required_gaps,
        vec!["必填缺失：region_sel[4]".to_string()]
    );

    let radio_checked = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file">
<input type="radio" name="region_sel[4]" value="1" checked> 中国大陆
</form>"#;
    let mut prep3 = prep_from_form(radio_checked);
    apply_site_rules(&mut prep3, &rules, None);
    assert!(prep3.required_gaps.is_empty(), "{:?}", prep3.required_gaps);
}

#[test]
fn default_rules_leave_behavior_unchanged() {
    // 旧配置（无 multiPicks / requiredFields）：不写字段、不记缺口、不加提示
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file">
<select name="type"><option value="0">请选择</option><option value="402">剧集</option></select>
<input type="checkbox" name="style_sel[4][]" value="23"> 中字
</form>"#;
    let mut prep = prep_from_form(form);
    let before = prep.fields.len();
    let notes_before = prep.select_notes.len();
    apply_site_rules(&mut prep, &crate::gates::SiteRules::default(), None);
    assert_eq!(prep.fields.len(), before);
    assert_eq!(prep.select_notes.len(), notes_before);
    assert!(prep.required_gaps.is_empty());
}

fn panda_descr_order() -> Vec<String> {
    vec![
        "【转载出处】".into(),
        "【制作说明】".into(),
        "【海报】".into(),
        "【简介】".into(),
        "【info】".into(),
        "【截图】".into(),
    ]
}

fn prep_with_descr(descr: &str, media: Option<&str>) -> PreparedUpload {
    let mut fields = vec![("descr".to_string(), descr.to_string())];
    if let Some(mi) = media {
        fields.push(("media_info".to_string(), mi.to_string()));
    }
    PreparedUpload {
        action: "https://x/takeupload.php".into(),
        form_url: "https://x/upload.php".into(),
        fields,
        picked_tags: vec![],
        tag_warn: None,
        select_notes: vec![],
        required_gaps: vec![],
        form_html: "<form></form>".into(),
        poster_field: None,
        screenshot_field: None,
        spa: None,
    }
}

fn order_ctx(info: ReleaseInfo) -> DescrOrderCtx {
    DescrOrderCtx {
        source_label: "luckpt".into(),
        source_url: "https://luckpt.example/details.php?id=123".into(),
        target_label: "熊猫".into(),
        info,
    }
}

#[test]
fn descr_order_assembles_sections_when_source_has_no_markers() {
    let rules = crate::gates::SiteRules {
        descr_order: panda_descr_order(),
        require_images: Some(4),
        ..Default::default()
    };
    let info = ReleaseInfo {
        name: "The.Show.S01.1080p.WEB-DL.x264-GROUP".into(),
        subtitle: String::new(),
        descr: "源简介正文：本剧讲的是一个故事。IMDb：https://www.imdb.com/title/tt5154296/".into(),
        mediainfo: "General\nFormat : Matroska\nWidth : 1920 pixels".into(),
        imdb: Some("tt5154296".into()),
        douban: None,
        tmdb: None,
        completed_hint: false,
        repost: RepostPolicy::Allowed,
    };
    let shots = ["p1", "p2", "p3", "p4"];
    let imgs = shots
        .iter()
        .map(|p| format!("[img]https://img3.pixhost.to/images/1/{p}.jpg[/img]"))
        .collect::<Vec<_>>()
        .join("");
    let descr = format!("源简介正文：本剧讲的是一个故事。{imgs}");
    let mut prep = prep_with_descr(&descr, Some(info.mediainfo.as_str()));
    let ctx = order_ctx(info);
    apply_site_rules(&mut prep, &rules, Some(&ctx));

    assert!(prep.required_gaps.is_empty(), "{:?}", prep.required_gaps);
    let out = submitted_descr(&prep, "");
    // 六段齐全且顺序正确
    let (missing, ooo) = crate::gates::descr_order_gaps(out, &rules.descr_order);
    assert!(missing.is_empty() && ooo.is_empty(), "{out}");
    assert_eq!(crate::gates::image_count(out), 4);
    // 各段内容落位
    assert!(out.contains("luckpt https://luckpt.example/details.php?id=123"));
    assert!(out.contains("GROUP"));
    assert!(out.contains("本剧讲的是一个故事"));
    // 【info】是简述，不能把完整 MediaInfo 整段塞进简介；完整内容在 media_info 独立栏。
    assert!(out.contains("Format : Matroska"));
    assert!(out.contains("Width : 1920 pixels"));
    assert!(!out.contains("General\nFormat : Matroska"), "{out}");
    // 海报是第一张，截图是其余三张；段标题只出现一次（幂等）
    let poster_pos = out.find("【海报】").unwrap();
    let shot_pos = out.find("【截图】").unwrap();
    assert!(poster_pos < shot_pos);
    assert!(out[poster_pos..].contains("p1.jpg"));
    assert!(out[shot_pos..].contains("p2.jpg"));
    assert_eq!(out.matches("【海报】").count(), 1);
}

#[test]
fn descr_section_body_stops_at_next_section() {
    let descr = concat!(
        "【转载出处】\nsrc https://src.example/1\n\n",
        "【info】\nH.264 1920x1080 23.976 FPS / AAC 2.0 / 1.2 GiB\n\n",
        "【截图】\n[img]https://img3.pixhost.to/images/1/p1.jpg[/img]"
    );
    let body = descr_section_body(descr, "【info】", &panda_descr_order()).unwrap();
    assert_eq!(body, "H.264 1920x1080 23.976 FPS / AAC 2.0 / 1.2 GiB");
    assert!(!body.contains("【截图】"));
}

#[test]
fn compact_mediainfo_keeps_key_fields_not_whole_block() {
    let mi = concat!(
        "General\n",
        "Format : Matroska\n",
        "File size : 12.0 GiB\n",
        "Duration : 1 h 30 min\n\n",
        "Video\n",
        "Format : AVC\n",
        "Width : 1920 pixels\n",
        "Height : 1080 pixels\n",
        "Frame rate : 23.976 FPS\n\n",
        "Audio\n",
        "Format : AAC\n",
        "Channel(s) : 2 channels\n",
        "Bit rate : 192 kb/s"
    );
    let out = compact_mediainfo(mi);
    assert!(out.contains("Format : AVC"), "{out}");
    assert!(out.contains("Width : 1920 pixels"), "{out}");
    assert!(out.contains("Format : AAC"), "{out}");
    assert!(!out.contains("General\n"), "{out}");
}

#[test]
fn descr_plain_text_drops_non_intro_section_bodies() {
    let descr = concat!(
        "【转载出处】\nsrc https://src.example/1\n\n",
        "【制作说明】\nGROUP\n\n",
        "【海报】\n[img]https://img3.pixhost.to/images/1/p1.jpg[/img]\n\n",
        "【简介】\n真正简介第一段。\n第二段。\n\n",
        "【info】\nH.264 1920x1080 / AAC 2.0\n\n",
        "【截图】\n[img]https://img3.pixhost.to/images/1/p2.jpg[/img]"
    );
    let plain = descr_plain_text(descr, &panda_descr_order());
    assert_eq!(plain, "真正简介第一段。\n第二段。");
    assert!(!plain.contains("src https://src.example/1"), "{plain}");
    assert!(!plain.contains("H.264 1920x1080"), "{plain}");
}

#[test]
fn descr_plain_text_handles_partial_sections_without_duplicating_info() {
    // 源简介只有部分段标题：段外自由文本保留，【info】正文不能混进简介。
    let descr = concat!(
        "真正的简介正文。\n\n",
        "【info】\nH.264 1920x1080 / AAC 2.0\n\n",
        "【截图】\n[img]https://img3.pixhost.to/images/1/p1.jpg[/img]"
    );
    let plain = descr_plain_text(descr, &panda_descr_order());
    assert_eq!(plain, "真正的简介正文。");
}

#[test]
fn descr_plain_text_without_sections_keeps_all_text() {
    let descr = "第一段\n[img]https://img3.pixhost.to/images/1/p1.jpg[/img]\n第二段";
    let plain = descr_plain_text(descr, &panda_descr_order());
    assert_eq!(plain, "第一段\n第二段");
}

#[test]
fn descr_plain_text_finds_labels_wrapped_in_html() {
    let descr = "<p>【info】</p><p>H.264 1920x1080</p><p>【简介】</p><p>正文</p>";
    let plain = descr_plain_text(descr, &panda_descr_order());
    assert_eq!(plain, "正文");
}

#[test]
fn strip_html_tags_keeps_block_tag_line_breaks() {
    let html = "<p>第一段<br>第二段</p><div>第三段</div><span>同一行</span>";
    assert_eq!(strip_html_tags(html), "\n第一段\n第二段\n\n第三段\n同一行");
}

#[test]
fn descr_plain_text_keeps_multiline_html_intro() {
    let descr = concat!(
        "<p>【info】</p><p>H.264 1920x1080</p>",
        "<p>【简介】</p><p>第一段<br>第二段</p>"
    );
    let plain = descr_plain_text(descr, &panda_descr_order());
    assert_eq!(plain, "第一段\n第二段");
}

#[test]
fn descr_plain_text_ignores_inline_section_mention() {
    let descr = "简介正文提到【info】只是举例。\n\n【简介】\n真正的正文";
    let plain = descr_plain_text(descr, &panda_descr_order());
    assert_eq!(plain, "简介正文提到【info】只是举例。\n真正的正文");
}

#[test]
fn section_header_accepts_bbcode_formatting_prefix() {
    let text = "[b][color=#fff]【info】[/color][/b]\nH.264";
    let idx = text.find("【info】").unwrap();
    assert!(is_section_header_at(text, idx), "{text}");
    let inline = "正文里提到【info】不算段标题";
    let idx = inline.find("【info】").unwrap();
    assert!(!is_section_header_at(inline, idx), "{inline}");
}

#[test]
fn descr_order_partial_source_sections_do_not_duplicate_info() {
    let rules = crate::gates::SiteRules {
        descr_order: panda_descr_order(),
        require_images: Some(4),
        ..Default::default()
    };
    let mut info = drill_release();
    info.mediainfo = "General\nFormat : Matroska\nFile size : 12.0 GiB\n\nVideo\nFormat : AVC\nWidth : 1920 pixels\nHeight : 1080 pixels\n\nAudio\nFormat : AAC\nChannel(s) : 2 channels".into();
    let imgs = ["p1", "p2", "p3", "p4"]
        .iter()
        .map(|p| format!("[img]https://img3.pixhost.to/images/1/{p}.jpg[/img]"))
        .collect::<Vec<_>>()
        .join("");
    let descr =
        format!("真正的简介正文。\n\n【info】\nH.264 1920x1080 / AAC 2.0\n\n【截图】\n{imgs}");
    let mut prep = prep_with_descr(&descr, Some(info.mediainfo.as_str()));
    let ctx = order_ctx(info);
    apply_site_rules(&mut prep, &rules, Some(&ctx));
    assert!(prep.required_gaps.is_empty(), "{:?}", prep.required_gaps);

    let out = submitted_descr(&prep, "");
    let intro = descr_section_body(out, "【简介】", &rules.descr_order).unwrap();
    let info_body = descr_section_body(out, "【info】", &rules.descr_order).unwrap();
    assert_eq!(intro, "真正的简介正文。");
    assert!(info_body.contains("H.264 1920x1080"), "{out}");
    assert!(!intro.contains("H.264 1920x1080"), "{out}");
}

#[test]
fn descr_order_keeps_compliant_descr_byte_identical() {
    let rules = crate::gates::SiteRules {
        descr_order: panda_descr_order(),
        require_images: Some(4),
        ..Default::default()
    };
    let compliant = concat!(
        "【转载出处】\nluckpt https://luckpt.example/details.php?id=123\n\n",
        "【制作说明】\nGROUP\n\n",
        "【海报】\n[img]https://img3.pixhost.to/images/1/p1.jpg[/img]\n\n",
        "【简介】\n本剧讲的是一个故事。\n\n",
        "【info】\nGeneral\nFormat : Matroska\n\n",
        "【截图】\n[img]https://img3.pixhost.to/images/1/p2.jpg[/img]",
        "[img]https://img3.pixhost.to/images/1/p3.jpg[/img]",
        "[img]https://img3.pixhost.to/images/1/p4.jpg[/img]"
    );
    let mut prep = prep_with_descr(compliant, Some("General\nFormat : Matroska"));
    let ctx = order_ctx(drill_release());
    apply_site_rules(&mut prep, &rules, Some(&ctx));
    // 已合规：原样保留，不重复包段、不重排
    assert_eq!(submitted_descr(&prep, ""), compliant);
}

#[test]
fn descr_order_skipped_when_rule_unconfigured() {
    // 没配 descrOrder 的站：装配函数直接返回，简介与字段逐字节不变。
    // 直接调装配函数，隔离掉既有的 HTML→BBCode 转换等其它规则步骤。
    let rules = crate::gates::SiteRules::default();
    let descr =
        "随便写的一段简介，[img]https://img3.pixhost.to/images/1/x.jpg[/img]没有任何段标题。";
    let mut prep = prep_with_descr(descr, None);
    let before = submitted_descr(&prep, "").to_string();
    let fields_before = prep.fields.clone();
    let ctx = order_ctx(drill_release());
    assemble_descr_by_order(&mut prep, &rules, Some(&ctx));
    assert_eq!(submitted_descr(&prep, ""), before);
    assert_eq!(prep.fields, fields_before);
}

#[test]
fn carpt_boilerplate_is_stripped_for_longpt() {
    // Coraline 源页 CarPT 的两段声明：第一段没有裸域名，第二段只有中文站名 CarPT。
    let src = "[quote]\n本站所有资源均为网友上传，仅供试看，请于下载后24小时内删除。\n[/quote]\n\n[quote]\n您的保种是PT站长久发展的重要保证！感谢您对CarPT的支持~\n[/quote]\n\n正文";
    let (out, removed) = strip_cross_site_boilerplate(src, "https://longpt.org/takeupload.php");
    assert_eq!(removed, 2, "{out}");
    assert!(!out.to_lowercase().contains("carpt"), "{out}");
    assert!(!out.contains("本站所有资源均为网友上传"), "{out}");
    assert!(out.contains("正文"), "{out}");
}

#[test]
fn cross_site_boilerplate_is_stripped_but_target_site_quote_is_kept() {
    // 凤凰 39168 的现场：源站 1PTBA 的免责声明/保种提示跟着简介一起复制到了凤凰。
    let src =
        "[quote]\n本站(1PTBA)提醒：……\n[/quote]\n\n[quote]\nASS 中英字幕说明\n[/quote]\n\n正文";
    let (out, removed) = strip_cross_site_boilerplate(src, "https://pt.521.best/upload.php");
    assert_eq!(removed, 1);
    assert!(!out.contains("1PTBA"));
    assert!(out.contains("ASS 中英字幕说明"));
    assert!(out.contains("正文"));

    let own = "[quote]\n本站(1PTBA)提醒：……\n[/quote]\n\n正文";
    let (out, removed) = strip_cross_site_boilerplate(own, "https://1ptba.com/upload.php");
    assert_eq!(removed, 0);
    assert_eq!(out, own);
}

#[test]
fn csauto_tool_quote_is_stripped_for_pthome() {
    // 黑夜告白源页简介开头是 CSAUTO 工具签名和 Pterclub 官组致谢，
    // 两段都带 By CSAUTO；跨站发到 pthome 前必须整段清掉。
    let src = "[quote]\n[b]CSAUTO工具自动发布，有错误请评论或举报反馈。[/b]\n[/quote]\n\n[quote]\n[b]Pterclub官组作品，感谢原制作者发布。By CSAUTO[/b]\n[/quote]\n\n[img]https://img.pterclub.net/x.jpg[/img]\n\n正文";
    let (out, removed) = strip_cross_site_boilerplate(src, "https://www.pthome.net/takeupload.php");
    assert_eq!(removed, 2, "{out}");
    assert!(!out.to_lowercase().contains("csauto"), "{out}");
    assert!(out.contains("正文"), "{out}");
}

#[test]
fn unmatched_quote_closer_is_removed_without_touching_balanced_quotes() {
    let src = "[quote]来源说明[/quote]\n\n[/quote]\n\n正文\n\n[quote]字幕说明[/quote]";
    let (out, removed) = drop_unmatched_quote_closers(src);
    assert_eq!(removed, 1);
    assert_eq!(
        out,
        "[quote]来源说明[/quote]\n\n正文\n\n[quote]字幕说明[/quote]"
    );
}

#[test]
fn cross_site_boilerplate_is_stripped_after_html_to_bbcode() {
    // 1PTBA 详情页是 HTML；如果先洗 BBCode 再转，源站 [`本站(1PTBA)`] 会漏到目标站。
    let src = "<fieldset><legend>引用</legend><p>本站(1PTBA)提醒：仅供学习交流。</p></fieldset><p>正文</p>";
    let mut prep = prep_with_descr(src, None);
    prep.form_url = "http://hdfans.org/takeupload.php".into();
    apply_site_rules_tail(&mut prep, &crate::gates::SiteRules::default());
    let out = submitted_descr(&prep, "");
    assert!(!out.contains("1PTBA"), "{out}");
    assert!(out.contains("正文"), "{out}");
    assert!(
        prep.select_notes
            .iter()
            .any(|n| n.contains("源站免责声明") || n.contains("源站免责声明/保种提示")),
        "{:?}",
        prep.select_notes
    );
}

#[test]
fn poster_first_moves_first_image_to_top_without_reordering_rest() {
    // 青蛙/AGSVPT 实测：海报放在简介文字后面会被审核退回。只移动第一张，
    // 后面的截图顺序保持不变；已经合规的简介不动。
    let rules = crate::gates::SiteRules {
        poster_first: Some(true),
        ..Default::default()
    };
    let descr = "简介文字在前。\n[img]https://img3.pixhost.to/images/1/poster.jpg[/img]\n[img]https://img3.pixhost.to/images/1/shot.jpg[/img]";
    let mut prep = prep_with_descr(descr, None);
    apply_site_rules_tail(&mut prep, &rules);
    assert_eq!(
        submitted_descr(&prep, ""),
        "[img]https://img3.pixhost.to/images/1/poster.jpg[/img]\n\n简介文字在前。\n\n[img]https://img3.pixhost.to/images/1/shot.jpg[/img]"
    );

    let compliant = "[img]https://img3.pixhost.to/images/1/poster.jpg[/img]\n\n简介文字。";
    let mut prep2 = prep_with_descr(compliant, None);
    apply_site_rules_tail(&mut prep2, &rules);
    assert_eq!(submitted_descr(&prep2, ""), compliant);
}

#[test]
fn descr_order_missing_images_or_mediainfo_blocks_instead_of_force_post() {
    let rules = crate::gates::SiteRules {
        descr_order: panda_descr_order(),
        require_images: Some(4),
        ..Default::default()
    };
    // 图不够：2 张 < 4 → 阻断；装配被退回，简介保持原样，不带缺段简介提交。
    let descr = "只有两张图。[img]https://img3.pixhost.to/images/1/a.jpg[/img][img]https://img3.pixhost.to/images/1/b.jpg[/img]";
    let mut prep = prep_with_descr(descr, Some("General\nFormat : Matroska"));
    let ctx = order_ctx(drill_release());
    apply_site_rules(&mut prep, &rules, Some(&ctx));
    assert!(!prep.required_gaps.is_empty(), "{:?}", prep.required_gaps);
    assert!(prep.required_gaps.iter().any(|g| g.contains("图片")));
    let out = submitted_descr(&prep, "");
    assert_eq!(out, descr);
    assert!(!out.contains("【转载出处】"));

    // MediaInfo 缺失 → 阻断，不硬发。
    let four = ["p1", "p2", "p3", "p4"]
        .iter()
        .map(|p| format!("[img]https://img3.pixhost.to/images/1/{p}.jpg[/img]"))
        .collect::<Vec<_>>()
        .join("");
    let mut info = drill_release();
    info.mediainfo = String::new();
    let mut prep2 = prep_with_descr(&four, None);
    let ctx2 = order_ctx(info);
    apply_site_rules(&mut prep2, &rules, Some(&ctx2));
    assert!(
        prep2.required_gaps.iter().any(|g| g.contains("MediaInfo")),
        "{:?}",
        prep2.required_gaps
    );
}

#[test]
fn redirect_detail_accepts_uploaded_success_query() {
    // sbpt 实测：成功后落到 details.php?id=21901&uploaded=1。
    // 旧逻辑只看到查询串里的 upload 就当成上传页，导致已发布的种子被判“未跳转”。
    let action = "https://sbpt.link/takeupload.php";
    let final_url = "https://sbpt.link/details.php?id=21901&uploaded=1";
    assert_eq!(
        redirect_detail_url(final_url, action).as_deref(),
        Some(final_url)
    );
}

#[test]
fn body_detail_success_url_kufei_style() {
    // kufei 类站点：提交后不发 Location 跳转，回包正文挂新种详情页唯一链接
    let action = "https://x.example/takeupload.php";
    let body = r#"<html><body><p>种子提交成功，请在个人主页查看</p>
<a href="details.php?id=12345">查看新种</a></body></html>"#;
    let u = body_detail_success_url(body, action, action);
    assert_eq!(u.as_deref(), Some("https://x.example/details.php?id=12345"));

    // 校验失败回显的上传表单（multipart）不参与成功识别
    let rerender = r#"<form action="takeupload.php" method="post" enctype="multipart/form-data">
<p>请填写必填项目</p><a href="details.php?id=999">旧种链接</a></form>"#;
    assert!(body_detail_success_url(rerender, action, action).is_none());

    // 回包里多个详情链接（侧边栏/推荐位）不能唯一定位，不算成功
    let two = r#"<html><body>
<a href="details.php?id=111">A</a><a href="details.php?id=222">B</a></body></html>"#;
    assert!(body_detail_success_url(two, action, action).is_none());

    // 用户主页锚不是种子详情页：只有 userdetails 时不算唯一详情
    let user = r#"<html><body><a href="userdetails.php?id=777">上传者</a></body></html>"#;
    assert!(body_detail_success_url(user, action, action).is_none());
    // 用户主页 + 唯一详情 → 仍能定位到详情
    let user_and_detail = r#"<html><body><a href="userdetails.php?id=777">上传者</a>
<a href="details.php?id=12345">新种</a></body></html>"#;
    assert_eq!(
        body_detail_success_url(user_and_detail, action, action).as_deref(),
        Some("https://x.example/details.php?id=12345")
    );
}

#[test]
fn extract_posted_links_uses_matching_id_not_first_link() {
    // hdvideo 实测：成功页先出现新种，后面跟着相关旧种；下载直链只有新种。
    // 即使旧种链接排在前面，也必须按 id 配对，不能取第一条详情。
    let base = Url::parse("https://hdvideo.top/").unwrap();
    let body = r#"<p>发布成功！</p>
<a href="details.php?id=14469">相关旧种</a>
<a href="download.php?id=78856">下载</a>
<a href="details.php?id=78856">新种</a>
<a href="userdetails.php?id=999">上传者</a>"#;
    let links = extract_posted_links(body, "https://hdvideo.top/takeupload.php", &base);
    assert_eq!(
        links.detail.as_deref(),
        Some("https://hdvideo.top/details.php?id=78856")
    );
    assert_eq!(
        links.download.as_deref(),
        Some("https://hdvideo.top/download.php?id=78856")
    );
}

#[test]
fn extract_posted_links_refuses_mismatched_ids() {
    // 详情指向 A、下载指向 B：分不清哪个是新种，宁可留空转人工，也不挂错种。
    let base = Url::parse("https://x.example/").unwrap();
    let body = r#"<a href="details.php?id=111">A</a><a href="download.php?id=222">B</a>"#;
    let links = extract_posted_links(body, "https://x.example/takeupload.php", &base);
    assert!(links.detail.is_none());
    assert!(links.download.is_none());
}

#[test]
fn tracker_check_allows_same_site_aliases_but_rejects_foreign() {
    let site = SiteConf {
        id: "hdvideo".into(),
        name: "HDVideo".into(),
        url: "https://hdvideo.top/".into(),
        announce_hosts: vec!["hdvideo.top".into()],
        announce_url: None,
        poster_field: None,
        screenshot_field: None,
        proxy: None,
        user_agent: None,
        use_curl: false,
        framework: crate::sites::Framework::NexusPHP,
        search_url: None,
        api_key: None,
        ..Default::default()
    };
    let same_site = vec![
        "https://tracker.hdvideo.top/announce.php?passkey=a".to_string(),
        "https://hdvideo.top/announce.php?passkey=a".to_string(),
        "** [DHT] **".to_string(),
        "** [PeX] **".to_string(),
        "** [LSD] **".to_string(),
    ];
    assert!(ensure_trackers_on_site(&site, &same_site).is_ok());
    let foreign = vec!["https://tracker.other.example/announce".to_string()];
    assert!(ensure_trackers_on_site(&site, &foreign).is_err());
    assert!(ensure_trackers_on_site(&site, &[]).is_err());
    assert!(ensure_trackers_on_site(&site, &["** [DHT] **".to_string()]).is_err());
}

#[test]
fn unresolved_after_site_persists_review_pending_not_failed() {
    let path = std::env::temp_dir().join(format!(
        "bsend-unresolved-{}-{}.json",
        std::process::id(),
        now_unix()
    ));
    let seed = serde_json::json!({
        "contents": {
            "m:test": {
                "name": "x",
                "totalSize": 1,
                "fileCount": 0,
                "manifestDigest": "",
                "torrents": {},
                "trackerHosts": [],
                "firstSeen": 0,
                "goneSince": null,
                "coverage": {},
                "source": null,
                "forbidReseed": false
            }
        }
    });
    std::fs::write(&path, seed.to_string()).unwrap();
    let mut index = ContentIndex::load(&path);
    let out = unresolved_after_site(
        &mut index,
        "m:test",
        "hdvideo",
        "posted_unresolved",
        Some("https://hdvideo.top/details.php?id=1".into()),
        "站上已发布，但挂回 qB 失败",
    )
    .unwrap();
    match out {
        ReseedOutcome::Duplicate(d) => {
            assert_eq!(d.status, CoverageStatus::ReviewPending);
            assert!(d.note.starts_with("posted_unresolved"));
            assert!(d.note.contains("勿重发"));
        }
        other => panic!("expected duplicate outcome, got {other:?}"),
    }
    let reloaded = ContentIndex::load(&path);
    let cell = &reloaded.contents["m:test"].coverage["hdvideo"];
    assert_eq!(cell.status, CoverageStatus::ReviewPending);
    assert!(cell
        .note
        .as_deref()
        .unwrap_or("")
        .starts_with("posted_unresolved"));
    let _ = std::fs::remove_file(path);
}

#[test]
fn same_hash_skip_after_push_is_not_reported_as_posted() {
    // 2026-11-22 panda 10265 的现场：上传成功、qB 同 hash 但不是只挂熊猫的种，
    // 旧代码把 same_hash_skip 包成 posted，日志看起来发布成功、实际没做种。
    let out = same_hash_skip_after_push("https://pandapt.net/details.php?id=10265".into());
    assert!(matches!(
        out,
        ReseedOutcome::Duplicate(ref d) if d.status == CoverageStatus::SameHashSkip
    ));
    assert_eq!(out.audit_result(), "same_hash_skipped");
    assert!(out.display().contains("同 hash 跳过"), "{}", out.display());
    let ReseedOutcome::Duplicate(d) = &out else {
        unreachable!()
    };
    assert!(d.note.contains("当前没做种"), "{}", d.note);
    assert!(d.note.contains("待人工处理"), "{}", d.note);
}

#[test]
fn verifying_outcome_is_not_displayed_as_complete() {
    let out = ReseedOutcome::PostedVerifying("https://example.test/details.php?id=1".into());
    assert_eq!(out.audit_result(), "posted_verifying");
    let text = out.display();
    assert!(!text.contains("转种完成"), "{text}");
    assert!(text.contains("校验还没跑完"), "{text}");
    assert!(text.contains("不能算已在做种"), "{text}");
}

#[test]
fn seeded_summary_uses_mounted_flag_not_note_text() {
    fn dup(status: CoverageStatus, note: &str, mounted: bool) -> Result<ReseedOutcome> {
        Ok(ReseedOutcome::Duplicate(DuplicateOutcome {
            mounted,
            status,
            url: None,
            note: note.to_string(),
        }))
    }

    assert!(outcome_seeded(&Ok(ReseedOutcome::Posted(
        "https://example.test/details.php?id=1".into()
    ))));
    assert!(!outcome_seeded(&Ok(ReseedOutcome::PostedVerifying(
        "https://example.test/details.php?id=1".into()
    ))));
    assert!(!outcome_seeded(&dup(
        CoverageStatus::PendingReview,
        "站上已发布，等站点审核；审完前拿不到站点种子，没挂回 qB",
        false
    )));
    assert!(outcome_seeded(&dup(
        CoverageStatus::PendingReview,
        "站上已发布，种子已挂回 qB 做种；站点页面还标着“待审核”，等审核结果",
        true
    )));
    assert!(outcome_seeded(&dup(
        CoverageStatus::ReviewRejected,
        "站点审核没过：缺少海报；种子已挂回 qB，仍在做种",
        true
    )));
    // note 里写“已挂回 qB”但结构化标记是 false：以标记为准。
    assert!(!outcome_seeded(&dup(
        CoverageStatus::PendingReview,
        "这句话里写了已挂回 qB，但实际没挂回",
        false
    )));
}

#[test]
fn review_hold_and_seeding_outcomes_persist_distinct_cells() {
    let path = std::env::temp_dir().join(format!(
        "bsend-review-hold-{}-{}.json",
        std::process::id(),
        now_unix()
    ));
    let entry = serde_json::json!({
        "name": "x",
        "totalSize": 1,
        "fileCount": 0,
        "manifestDigest": "",
        "torrents": {},
        "trackerHosts": [],
        "firstSeen": 0,
        "goneSince": null,
        "coverage": {},
        "source": null,
        "forbidReseed": false
    });
    let seed = serde_json::json!({ "contents": { "m:held": entry, "m:seed": entry.clone(), "m:ok": entry.clone(), "m:cand": entry } });
    std::fs::write(&path, seed.to_string()).unwrap();
    let mut index = ContentIndex::load(&path);
    let mut log = |_l: &str| {};
    let url = "https://www.hdkyl.in/details.php?id=479362";

    // 站点收下了但不给下载（等审核）：落“等站点审核”，不是 posted_unresolved、不算失败
    let out = review_hold_outcome(
        &mut index,
        "m:held",
        "qilin",
        Some(url.to_string()),
        ReviewMark::Pending,
        "尚未通过审核，请稍后再试",
        &mut log,
    )
    .unwrap();
    assert_eq!(out.audit_result(), "pending_review");
    let ReseedOutcome::Duplicate(d) = &out else {
        panic!("expected duplicate outcome, got {out:?}");
    };
    assert_eq!(d.status, CoverageStatus::PendingReview);
    assert!(!d.note.starts_with("posted_unresolved"), "{}", d.note);
    assert!(d.note.contains("尚未通过审核"), "{}", d.note);
    let cell = &index.contents["m:held"].coverage["qilin"];
    assert_eq!(cell.status, CoverageStatus::PendingReview);
    assert_eq!(cell.url.as_deref(), Some(url));

    // 能下载、也挂回 qB 了，但页面标着不通过：落“站点审核没过”，审计词 review_rejected
    let out = review_seeding_outcome(
        &mut index,
        "m:seed",
        "qilin",
        url,
        ReviewMark::Rejected,
        "审核不通过，原因：缺少海报或截图（图片少于 2 张）",
        true,
        &mut log,
    )
    .unwrap();
    assert_eq!(out.audit_result(), "review_rejected");
    let cell = &index.contents["m:seed"].coverage["qilin"];
    assert_eq!(cell.status, CoverageStatus::ReviewRejected);
    assert!(cell
        .note
        .as_deref()
        .is_some_and(|n| n.contains("缺少海报或截图")));

    // 候选种子已挂回 qB 但做种还没确认：格子仍是候选待审，不能落成做种待确认
    write_cell(
        &mut index,
        "m:cand",
        "tjupt",
        CoverageStatus::Verifying,
        Some(url.to_string()),
        "校验到 100%，tracker 还没回包",
    );
    set_verify_hash(&mut index, "m:cand", "tjupt", "cand-hash");
    let out = review_seeding_outcome(
        &mut index,
        "m:cand",
        "tjupt",
        url,
        ReviewMark::Candidate,
        "@待审核",
        false,
        &mut log,
    )
    .unwrap();
    assert_eq!(out.audit_result(), "candidate_pending");
    let cell = &index.contents["m:cand"].coverage["tjupt"];
    assert_eq!(cell.status, CoverageStatus::CandidatePending);
    assert_eq!(cell.verify_hash.as_deref(), Some("cand-hash"));
    assert!(
        cell.note
            .as_deref()
            .is_some_and(|n| n.contains("候选") && n.contains("做种待确认")),
        "{:?}",
        cell.note
    );
    // 外层候选分支还会再写一次 CandidatePending（更新 seed_note），
    // 这次写入也必须保留刚挂回的目标种 hash。
    write_cell_preserving_verify(
        &mut index,
        "m:cand",
        "tjupt",
        CoverageStatus::CandidatePending,
        Some(url.to_string()),
        "候选已提交，等站点审核；候选种子已下回并挂进 qB",
    );
    let cell = &index.contents["m:cand"].coverage["tjupt"];
    assert_eq!(cell.status, CoverageStatus::CandidatePending);
    assert_eq!(cell.verify_hash.as_deref(), Some("cand-hash"));
    assert!(cell
        .note
        .as_deref()
        .is_some_and(|n| n.contains("候选种子已下回")));

    // 页面标着“通过”＝正常发布完成：返回已发布，格子不动
    let out = review_seeding_outcome(
        &mut index,
        "m:ok",
        "qilin",
        url,
        ReviewMark::Approved,
        "通过",
        true,
        &mut log,
    )
    .unwrap();
    assert!(matches!(out, ReseedOutcome::Posted(ref u) if u == url));
    assert!(!index.contents["m:ok"].coverage.contains_key("qilin"));

    // “通过”不算审核卡住：站点标着通过却不给下载，走普通的下载失败路径
    let notice = |mark, why: &str| {
        anyhow::Error::new(SiteNotice {
            text: "提示".to_string(),
            review: Some((mark, why.to_string())),
        })
    };
    assert_eq!(
        site_review_hold(&notice(ReviewMark::Pending, "尚未通过审核")).map(|(m, _)| m),
        Some(ReviewMark::Pending)
    );
    assert_eq!(
        site_review_hold(&notice(ReviewMark::Approved, "通过")),
        None
    );
    assert!(site_review_hold(&anyhow::anyhow!("HTTP 500")).is_none());

    index.save().unwrap();
    let reloaded = ContentIndex::load(&path);
    assert_eq!(
        reloaded.contents["m:held"].coverage["qilin"].status,
        CoverageStatus::PendingReview
    );
    assert_eq!(
        reloaded.contents["m:seed"].coverage["qilin"].status,
        CoverageStatus::ReviewRejected
    );
    let _ = std::fs::remove_file(path);
}

#[test]
fn detail_from_download_preserves_subdirectory() {
    let base = Url::parse("https://x.example/").unwrap();
    assert_eq!(
        detail_from_download("https://x.example/pt/download.php?id=9002", &base).as_deref(),
        Some("https://x.example/pt/details.php?id=9002")
    );
    assert_eq!(
        detail_from_download("/pt/download.php?id=9002&passkey=x", &base).as_deref(),
        Some("https://x.example/pt/details.php?id=9002")
    );
    assert_eq!(
        detail_from_download("https://x.example/download.php?id=9002", &base).as_deref(),
        Some("https://x.example/details.php?id=9002")
    );
}

#[test]
fn extract_posted_links_prefers_final_redirect() {
    let base = Url::parse("https://x.example/").unwrap();
    let body = r#"<a href="details.php?id=111">旧种</a><a href="download.php?id=333">下载</a>"#;
    let links = extract_posted_links(body, "https://x.example/details.php?id=333", &base);
    assert_eq!(
        links.detail.as_deref(),
        Some("https://x.example/details.php?id=333")
    );
    assert_eq!(
        links.download.as_deref(),
        Some("https://x.example/download.php?id=333")
    );
}

#[test]
fn searched_posted_id_replaces_stale_links_in_outcome_audit_and_self_check() {
    let title = "Test.2026.1080p.BluRay.x264-GRP";
    let source_data = b"d8:announce30:http://source.example/announce4:infod6:lengthi1e4:name31:Test.2026.1080p.BluRay.x264-GRP12:piece lengthi16384e6:pieces20:aaaaaaaaaaaaaaaaaaaaee".to_vec();
    let source_hash = bencode::info_hash_v1(&source_data).unwrap();

    let uploaded = Arc::new(AtomicBool::new(false));
    let uploaded_for_site = Arc::clone(&uploaded);
    let title_for_site = title.to_string();
    let data_for_site = Arc::new(Mutex::new(None::<Vec<u8>>));
    let bytes_for_site = Arc::clone(&data_for_site);
    let target_server = MockServer::start(move |method, path| {
        if method == "POST" && path == "/takeupload.php" {
            uploaded_for_site.store(true, Ordering::SeqCst);
            return raw_http_response(
                200,
                "<html><body><p>发布成功</p><a href=\"details.php?id=9001\">旧详情</a><a href=\"download.php?id=9001\">下载旧种</a></body></html>".as_bytes(),
            );
        }
        if path.starts_with("/torrents.php") {
            if uploaded_for_site.load(Ordering::SeqCst) {
                let body = format!(
                    "<a href=\"details.php?id=9002\" title=\"{title_for_site}\">{title_for_site}</a>"
                );
                return raw_http_response(200, body.as_bytes());
            }
            return raw_http_response(200, b"<html><body>No torrents found</body></html>");
        }
        if path == "/details.php?id=9001" {
            let body = format!(
                "<html><body><h1 id=\"top\">{title_for_site}</h1><a href=\"download.php?id=9001\">下载种子</a><div>大小：1 B</div></body></html>"
            );
            return raw_http_response(200, body.as_bytes());
        }
        if path == "/download.php?id=9001" {
            return raw_http_response(500, b"old download failed");
        }
        if path == "/details.php?id=9002" {
            let body = format!(
                "<html><body><h1 id=\"top\">{title_for_site}</h1><a href=\"download.php?id=9002\">下载种子</a><div>大小：1 B</div></body></html>"
            );
            return raw_http_response(200, body.as_bytes());
        }
        if path.starts_with("/download.php?id=9002") {
            let bytes = bytes_for_site.lock().unwrap().clone().unwrap();
            return raw_http_response(200, &bytes);
        }
        raw_http_response(404, b"not found")
    });
    let target_announce = format!("{}/announce?passkey=x", target_server.base);
    let target_data = torrent_rewrite::rewrite_for_target(&source_data, &target_announce, "mock")
        .unwrap()
        .data;
    *data_for_site.lock().unwrap() = Some(target_data.clone());
    let target_hash = bencode::info_hash_v1(&target_data).unwrap();
    let added = Arc::new(AtomicBool::new(false));
    let added_for_qb = Arc::clone(&added);
    let source_hash_for_qb = source_hash.clone();
    let target_hash_for_qb = target_hash.clone();
    let source_data_for_qb = source_data.clone();
    let title_for_qb = title.to_string();
    let announce_for_qb = target_announce.clone();
    let qb_server = MockServer::start(move |method, path| {
        if method == "POST" && path == "/api/v2/auth/login" {
            return raw_http_response(200, b"Ok.");
        }
        if method == "GET" && path.starts_with("/api/v2/torrents/info?limit=") {
            let body = serde_json::json!([{
                "hash": source_hash_for_qb,
                "name": title_for_qb,
                "save_path": "C:/Downloads",
                "category": "tv",
                "size": 1,
                "progress": 1.0,
                "state": "uploading",
                "tracker": "http://source.example/announce"
            }])
            .to_string();
            return raw_http_response(200, body.as_bytes());
        }
        if method == "GET" && path.starts_with("/api/v2/torrents/info?hashes=") {
            let is_target = path.contains(&target_hash_for_qb);
            if is_target && !added_for_qb.load(Ordering::SeqCst) {
                return raw_http_response(200, b"[]");
            }
            let hash = if is_target {
                &target_hash_for_qb
            } else {
                &source_hash_for_qb
            };
            let tracker = if is_target {
                announce_for_qb.as_str()
            } else {
                "http://source.example/announce"
            };
            let body = serde_json::json!([{
                "hash": hash,
                "name": title_for_qb,
                "save_path": "C:/Downloads",
                "category": "tv",
                "size": 1,
                "progress": 1.0,
                "state": "uploading",
                "tracker": tracker
            }])
            .to_string();
            return raw_http_response(200, body.as_bytes());
        }
        if method == "GET" && path.starts_with("/api/v2/torrents/export?hash=") {
            return raw_http_response(200, &source_data_for_qb);
        }
        if method == "POST" && path == "/api/v2/torrents/add" {
            added_for_qb.store(true, Ordering::SeqCst);
            return raw_http_response(200, b"Ok.");
        }
        if method == "POST"
            && (path == "/api/v2/torrents/start" || path == "/api/v2/torrents/setDownloadLimit")
        {
            return raw_http_response(200, b"");
        }
        if method == "GET" && path.starts_with("/api/v2/torrents/trackers?hash=") {
            let body = serde_json::json!([{
                "url": announce_for_qb,
                "status": 2,
                "msg": "",
                "num_seeds": 1,
                "num_leeches": 0,
                "num_downloaded": 0
            }])
            .to_string();
            return raw_http_response(200, body.as_bytes());
        }
        raw_http_response(404, b"not found")
    });

    let dir = std::env::temp_dir().join(format!(
        "bsend-u4-new-id-{}-{}",
        std::process::id(),
        now_unix()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let target_adapter = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", target_server.base),
        None,
        None,
    )
    .unwrap()
    .with_announce_url(Some(target_announce.clone()));
    let source_adapter = crate::sites::nexusphp::NexusPhp::new(
        "source",
        "Source",
        "http://source.example/",
        None,
        None,
    )
    .unwrap();
    let info = ReleaseInfo {
        name: title.to_string(),
        descr: "简介 https://www.imdb.com/title/tt1234567/".to_string(),
        mediainfo: "General\nDuration : 1s\nVideo\nWidth : 1 pixels\nHeight : 1 pixels".to_string(),
        imdb: Some("tt1234567".into()),
        ..Default::default()
    };
    let mut prepared = mock_prepared_upload(&target_server.base);
    prepared.fields = vec![
        ("name".into(), info.name.clone()),
        ("descr".into(), info.descr.clone()),
        ("media_info".into(), info.mediainfo.clone()),
        ("imdb_url".into(), info.descr.clone()),
    ];
    let review = ReviewReport {
        info: info.clone(),
        preflight: Preflight::default(),
        prepared,
        audit: None,
        audit_note: None,
        carry: Some(ReviewCarry {
            src: source_adapter,
            tgt: target_adapter,
            page: TorrentPage {
                name: title.to_string(),
                download_url: "http://source.example/download.php?id=9000".to_string(),
                size_bytes: Some(1),
                size_slack_bytes: None,
                uploader_uid: None,
                uploader_name: None,
                current_uid: None,
                current_name: None,
            },
        }),
    };
    let cfg = Config {
        config_path: dir.join("boxsend.json"),
        data_dir: Some(dir.clone()),
        downloader: crate::config::DownloaderSettings {
            url: qb_server.base.clone(),
            username: "admin".to_string(),
            password: "pass".to_string(),
            save_path: None,
            category: None,
            default_up_limit: 0,
            site_up_limits: std::collections::HashMap::new(),
        },
        sites: vec![SiteConf {
            id: "mock".to_string(),
            name: "Mock".to_string(),
            url: format!("{}/", target_server.base),
            framework: crate::sites::Framework::NexusPHP,
            search_url: None,
            api_key: None,
            announce_hosts: vec!["127.0.0.1".to_string()],
            announce_url: Some(target_announce.clone()),
            poster_field: None,
            screenshot_field: None,
            ..Default::default()
        }],
        coverage: crate::config::CoverageSettings {
            per_site_interval_sec: 0.0,
            jitter_sec: 0.0,
            search_budget: 50,
            upload_budget: 1,
            relaxed_retry_search: false,
            reseed_publish_enabled: true,
            verify_wait_sec: 1,
            verify_poll_sec: 1,
            ..Default::default()
        },
        user_agent: "test".to_string(),
        cookies: std::collections::HashMap::new(),
        cookie_cloud: None,
        skipped_sites: Vec::new(),
    };
    let gate_results = review_gate_results(&cfg, "mock", &review);
    assert!(
        crate::gates::all_passed(&gate_results),
        "U4 测试必须先通过完整发布门禁：{gate_results:?}"
    );
    let qb = QBittorrent::new(&qb_server.base, "admin", "pass").unwrap();
    let throttle = SiteThrottle::new(Duration::ZERO, Duration::ZERO, 50, 50, 1);
    let mut index = ContentIndex::load(&dir.join("coverage.json"));
    let mut entry = fake_entry(1, 1);
    entry.name = title.to_string();
    entry.torrents.insert(
        source_hash,
        crate::index::TorrentMeta {
            save_path: "C:/Downloads".to_string(),
            category: Some("tv".to_string()),
            last_seen: 0,
            tracker_hosts: vec!["source.example".to_string()],
            hash_v2: None,
            added_on: 0,
        },
    );
    index.contents.insert("m:u4".to_string(), entry);
    let request = request_from_draft(
        "m:u4",
        title,
        "source",
        "http://source.example/details.php?id=9000",
        "mock",
    );
    let outcome = run_reseed_reviewed(
        &cfg,
        &qb,
        &request,
        &mut index,
        &mut |_| {},
        Some(&throttle),
        review,
    )
    .unwrap();
    let new_detail = format!("{}/details.php?id=9002", target_server.base);
    assert!(
        matches!(outcome, ReseedOutcome::Posted(ref url) if url == &new_detail),
        "{outcome:?}"
    );
    assert_eq!(
        index.contents["m:u4"].coverage["mock"].url.as_deref(),
        Some(new_detail.as_str())
    );
    let audit = std::fs::read_to_string(dir.join("reseed-log.jsonl")).unwrap();
    let audit = audit.lines().last().unwrap();
    let audit: serde_json::Value = serde_json::from_str(audit).unwrap();
    assert_eq!(audit["url"].as_str(), Some(new_detail.as_str()));
    assert_eq!(audit["result"].as_str(), Some("posted"));

    let requests = target_server.requests();
    let new_detail_reads = requests
        .iter()
        .filter(|request| request.as_str() == "GET /details.php?id=9002")
        .count();
    let old_detail_reads = requests
        .iter()
        .filter(|request| request.as_str() == "GET /details.php?id=9001")
        .count();
    assert!(
        new_detail_reads >= 2,
        "检索与发后自检都必须读新详情页：{requests:?}"
    );
    assert!(
        old_detail_reads <= 1,
        "旧详情页不能覆盖新种自检：{requests:?}"
    );
    assert_eq!(
        requests.last().map(String::as_str),
        Some("GET /details.php?id=9002")
    );
    assert_eq!(
        requests
            .iter()
            .filter(|request| request.as_str() == "GET /download.php?id=9001")
            .count(),
        1
    );
    assert_eq!(
        requests
            .iter()
            .filter(|request| request.as_str() == "GET /download.php?id=9002")
            .count(),
        1
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn image_urls_read_html_and_bbcode_in_order() {
    let descr = r#"海报<img src="https://img.example/poster.jpg">截图[img]https://img.example/1.jpg[/img]<img src="https://img.example/poster.jpg">[IMG]https://img.example/2.jpg[/IMG]"#;
    assert_eq!(
        image_urls_from_descr(descr),
        vec![
            "https://img.example/poster.jpg",
            "https://img.example/1.jpg",
            "https://img.example/2.jpg"
        ]
    );
}

#[test]
fn image_urls_accept_sized_bbcode() {
    let descr = "[img=1920x1080]https://img.example/poster.jpg[/img][IMG=1280x720]https://img.example/shot.jpg[/IMG]";
    assert_eq!(
        image_urls_from_descr(descr),
        vec![
            "https://img.example/poster.jpg",
            "https://img.example/shot.jpg"
        ]
    );
}

#[test]
fn image_urls_skip_unclosed_openers_and_keep_later_valid_images() {
    assert_eq!(
        image_urls_from_descr(r#"[img<img src="https://img.example/html.jpg">"#),
        vec!["https://img.example/html.jpg"]
    );
    let descr = r#"[img=1920x1080]未闭合
[img]https://img.example/bbcode.jpg[/img]<img src='https://img.example/last.jpg'>"#;
    assert_eq!(
        image_urls_from_descr(descr),
        vec![
            "https://img.example/bbcode.jpg",
            "https://img.example/last.jpg"
        ]
    );
}

#[test]
fn image_urls_preserve_mixed_syntax_order_and_deduplicate() {
    let descr = "[img=1920x1080]https://img.example/poster.jpg[/img]<img src=\"https://img.example/1.jpg\">[img]https://img.example/poster.jpg[/img][IMG=1280x720]https://img.example/2.jpg[/IMG]<img src='https://img.example/1.jpg'>";
    assert_eq!(
        image_urls_from_descr(descr),
        vec![
            "https://img.example/poster.jpg",
            "https://img.example/1.jpg",
            "https://img.example/2.jpg"
        ]
    );
}

#[test]
fn strip_descr_images_removes_html_and_bbcode_keeps_text() {
    let descr = "正文<img src=\"https://a/1.jpg\">中间[img]https://a/2.jpg[/img]<img src='https://a/3.jpg' />结尾";
    let out = strip_descr_images(descr);
    assert_eq!(out, "正文中间结尾");
    assert!(image_urls_from_descr(&out).is_empty());
    // 只认真正的图片标签，正文里的 [img 字样和 <img 文字不能误删
    let text = "说明 [img] 是标签，<img 也是标签";
    assert_eq!(strip_descr_images(text), text);
    // 图片外层常包 [url=原图][img]...[/img][/url]；图剪掉后空壳 [url=...][/url]
    // 也要一起删，否则 LuckAudit 仍会探活并报“图片无法访问”。
    let wrapped = "[url=https://a/1.jpg][img]https://a/1.jpg[/img][/url]\n正文\n[url=https://a/2.jpg]  [/url]";
    assert_eq!(strip_descr_images(wrapped), "\n正文\n");
    // 有文字的正常外链保留
    let normal = "[url=https://a/page]看这里[/url]";
    assert_eq!(strip_descr_images(normal), normal);
}

#[test]
fn seed_images_script_is_found_from_repo_layout() {
    let path = seed_images_script().expect("仓库里应能找到 scripts/seed-images.py");
    assert!(
        path.ends_with("scripts/seed-images.py"),
        "{}",
        path.display()
    );
    assert!(path.is_file(), "{}", path.display());
}

#[test]
fn first_media_in_paths_skips_missing_and_uses_next() {
    // 一个内容键可能有多个成员种子；第一条路径被移动/清掉时，必须继续找下一条，
    // 不能因为第一条失效就误判“qB 里没有完整视频”。
    let dir = std::env::temp_dir().join(format!(
        "bsend-media-paths-{}-{}",
        std::process::id(),
        now_unix()
    ));
    let missing = dir.join("missing");
    let ok = dir.join("ok");
    std::fs::create_dir_all(&ok).unwrap();
    let movie = ok.join("movie.m2ts");
    std::fs::write(&movie, b"fake video").unwrap();

    let picked = first_media_in_paths(vec![missing, ok.clone()]).expect("应找到第二条路径");
    assert_eq!(picked, movie);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn screenshot_override_reads_replace_and_keep_poster() {
    let dir = std::env::temp_dir().join(format!("bsend-shot-override-{}", now_unix()));
    std::fs::create_dir_all(&dir).unwrap();
    let cfg_path = dir.join("boxsend.json");
    std::fs::write(
        &cfg_path,
        format!(
            r#"{{"dataDir": {}, "sourceSites": [], "downloader": {{"url": "http://x"}}}}"#,
            serde_json::to_string(&dir).unwrap()
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("screenshot-overrides.json"),
        r#"{"k": {"images": ["https://img3.pixhost.to/a.jpg"], "replace": true, "keep_poster": true},
            "auto": {"images": ["https://img3.pixhost.to/b.jpg"], "replace": true, "auto": true}}"#,
    )
    .unwrap();
    let cfg = Config::load(&cfg_path).unwrap();
    assert_eq!(
        extra_images_for(&cfg, "k"),
        Some((
            vec!["https://img3.pixhost.to/a.jpg".to_string()],
            true,
            true,
            false
        ))
    );
    assert_eq!(
        extra_images_for(&cfg, "auto"),
        Some((
            vec!["https://img3.pixhost.to/b.jpg".to_string()],
            true,
            false,
            true
        ))
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn auto_image_override_keeps_poster_and_appends_generated_shots() {
    let dir = std::env::temp_dir().join(format!(
        "bsend-shot-apply-{}-{}",
        std::process::id(),
        now_unix()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let cfg_path = dir.join("boxsend.json");
    std::fs::write(
        &cfg_path,
        format!(
            r#"{{"dataDir": {}, "sourceSites": [], "downloader": {{"url": "http://x"}}}}"#,
            serde_json::to_string(&dir).unwrap()
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("screenshot-overrides.json"),
        r#"{"k": {"images": ["https://img3.pixhost.to/1.jpg", "https://img3.pixhost.to/2.jpg"], "replace": true, "keep_poster": true, "auto": true}}"#,
    )
    .unwrap();
    let cfg = Config::load(&cfg_path).unwrap();
    let req = ReseedRequest {
        content_key: "k".into(),
        source_site: "src".into(),
        source_url: "https://src.example/details.php?id=1".into(),
        target_site: "tgt".into(),
        name: "test".into(),
    };
    let mut info = ReleaseInfo {
        descr: "海报[img]https://img.example/poster.jpg[/img]\n截图[img]https://img.example/dead.jpg[/img]".into(),
        ..ReleaseInfo::default()
    };
    let mut logs = Vec::new();
    let mut log = |msg: &str| logs.push(msg.to_string());
    assert!(apply_image_override(&cfg, &req, &mut info, &mut log));
    assert_eq!(
        image_urls_from_descr(&info.descr),
        vec![
            "https://img.example/poster.jpg",
            "https://img3.pixhost.to/1.jpg",
            "https://img3.pixhost.to/2.jpg"
        ]
    );
    assert!(logs
        .iter()
        .any(|line| line.contains("注入本机视频截图 2 张")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn strip_descr_images_after_first_keeps_poster_only() {
    let descr = "海报[img]https://a/poster.jpg[/img]\n截图<img src=\"https://a/1.jpg\">\n[img=1280x720]https://a/2.jpg[/img]\n结尾";
    let out = strip_descr_images_after_first(descr);
    assert_eq!(image_urls_from_descr(&out), vec!["https://a/poster.jpg"]);
    assert!(out.contains("海报"));
    assert!(out.contains("结尾"));
    // 第一张是 HTML 图时同样只留它
    let html = "<img src=\"https://a/poster.jpg\">正文[img]https://a/1.jpg[/img]";
    let out = strip_descr_images_after_first(html);
    assert_eq!(image_urls_from_descr(&out), vec!["https://a/poster.jpg"]);
    assert!(out.contains("正文"));
    // 没有图时原样返回
    assert_eq!(strip_descr_images_after_first("只有正文"), "只有正文");
}

#[test]
fn image_fields_fill_cover_and_screenshots_when_page_has_them() {
    let page = r#"<input name="cover"><textarea name="screenshots"></textarea><input name="name">"#;
    let descr = r#"<img src="https://img.example/poster.jpg"><img src="https://img.example/1.jpg"><img src="https://img.example/2.jpg"><img src="https://img.example/3.jpg">"#;
    let mut fields: Vec<Field> = vec![("name".into(), "标题".into())];
    fill_image_fields(&mut fields, page, descr, Some("cover"), Some("screenshots"));
    let get = |n: &str| {
        fields
            .iter()
            .find(|(name, _)| name == n)
            .map(|(_, v)| v.as_str())
    };
    assert_eq!(get("cover"), Some("https://img.example/poster.jpg"));
    assert_eq!(
        get("screenshots"),
        Some("https://img.example/1.jpg\nhttps://img.example/2.jpg\nhttps://img.example/3.jpg")
    );
}

#[test]
fn image_fields_skip_missing_form_field() {
    let page = r#"<input name="name">"#;
    let descr = r#"<img src="https://img.example/poster.jpg">"#;
    let mut fields: Vec<Field> = vec![("name".into(), "标题".into())];
    fill_image_fields(&mut fields, page, descr, Some("cover"), Some("screenshots"));
    assert_eq!(fields.len(), 1);
}

#[test]
fn image_fields_clear_stale_values_when_final_descr_has_no_images() {
    let page = r#"<input name="cover"><textarea name="screenshots"></textarea><input name="name">"#;
    let mut fields: Vec<Field> = vec![
        ("name".into(), "标题".into()),
        ("cover".into(), "https://img.example/dead-poster.jpg".into()),
        (
            "screenshots".into(),
            "https://img.example/dead-1.jpg".into(),
        ),
    ];
    fill_image_fields(
        &mut fields,
        page,
        "简介剪完死图后没有图",
        Some("cover"),
        Some("screenshots"),
    );
    assert!(fields.iter().all(|(n, _)| n != "cover"));
    assert!(fields.iter().all(|(n, _)| n != "screenshots"));
}

#[test]
fn region_dropdown_matches_chinese_japanese_and_falls_back_to_other() {
    // iloli 实测地区下拉：大陆1/香港2/台湾3/欧美4/韩国5/日本6/印度7/俄国8/泰国11/其它13
    let form = r#"<select name="source_sel[4]">
<option value="0">请选择一项</option><option value="1">大陆 (CHN)</option><option value="2">香港 (HKG)</option>
<option value="3">台湾 (TWN)</option><option value="4">欧美 (West)</option><option value="5">韩国 (KOR)</option>
<option value="6">日本 (JPN)</option><option value="7">印度 (IND)</option><option value="8">俄国 (RUS)</option>
<option value="11">泰国 (THA)</option><option value="13">其它 (Other)</option></select>"#;
    let cn = ReleaseInfo {
        name: "Guo Chan Ju 2024 1080p WEB-DL x264-GRP".into(),
        subtitle: "国产剧 全40集".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&cn, form, &[]);
    assert_eq!(
        field_lookup(&fs, "source_sel"),
        Some("1"),
        "国产 → 大陆：{notes:?}"
    );

    // qilin 的选项写「CN/中国」，不是「大陆」；国产剧也要落到中国。
    let qilin_form = r#"<select name="source_sel[4]">
<option value="0">请选择一项</option><option value="15">CN/中国</option><option value="14">Other/其他</option></select>"#;
    let (fs, _p, notes) = build_upload_fields(&cn, qilin_form, &[]);
    assert_eq!(
        field_lookup(&fs, "source_sel"),
        Some("15"),
        "国产 → CN/中国：{notes:?}"
    );

    let jp = ReleaseInfo {
        name: "Japanese Drama 2024 1080p WEB-DL-GRP".into(),
        subtitle: "日剧 全10集".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&jp, form, &[]);
    assert_eq!(
        field_lookup(&fs, "source_sel"),
        Some("6"),
        "日剧 → 日本：{notes:?}"
    );

    let unknown = ReleaseInfo {
        name: "Movie.2024.1080p.BluRay.x264-GRP".into(),
        subtitle: String::new(),
        descr: String::new(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&unknown, form, &[]);
    assert_eq!(
        field_lookup(&fs, "source_sel"),
        Some("13"),
        "归不出 → 其它：{notes:?}"
    );
}

#[test]
fn processing_year_select_matches_release_year_or_leaves_empty() {
    // muxuege 实测：processing_sel 是发行年代（2010=14 … 2015=19 … 2027=31）
    let form = r#"<select name="processing_sel[4]">
<option value="0">请选择一项</option><option value="14">2010</option><option value="19">2015</option>
<option value="20">2016</option><option value="31">2027</option></select>"#;
    let with_year = ReleaseInfo {
        name: "Some Movie 2015 1080p BluRay AAC-GRP".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&with_year, form, &[]);
    assert_eq!(
        field_lookup(&fs, "processing_sel"),
        Some("19"),
        "2015 → 年代档 19：{notes:?}"
    );

    let no_year = ReleaseInfo {
        name: "Some Movie 1080p BluRay AAC-GRP".into(),
        mediainfo: "General\nFormat : Matroska".into(),
        ..Default::default()
    };
    let (fs, _p, notes) = build_upload_fields(&no_year, form, &[]);
    assert_eq!(
        field_lookup(&fs, "processing_sel").unwrap_or("0"),
        "0",
        "抽不到年份留空，不硬填：{notes:?}"
    );
}

#[test]
fn formcheck_and_gatecheck_share_rules_and_conclusions() {
    // formcheck 与 gatecheck 必须加载同一套站点规则：同一份构造结果两边缺口结论一致。
    let form = r#"<form action="takeupload.php">
<select name="type"><option value="0">请选择</option><option value="401">电影</option></select>
<select name="region_sel[4]"><option value="0">请选择</option><option value="7">Other</option></select>
</form>"#;
    let mut picks = std::collections::BTreeMap::new();
    picks.insert("region_sel".to_string(), "7".to_string());
    let rules = crate::gates::SiteRules {
        select_picks: picks,
        required_fields: vec!["region_sel".into()],
        ..Default::default()
    };

    let mut prep1 = prep_from_form(form);
    apply_site_rules(&mut prep1, &rules, None);
    let drill = analyze_form("x", "测试站", &prep1, &drill_release());

    let mut prep2 = prep_from_form(form);
    apply_site_rules(&mut prep2, &rules, None);
    let gate = analyze_prepared("x", "测试站", &prep2, &drill_release());

    assert_eq!(drill.core_gaps(), gate.core_gaps());
    assert_eq!(drill.soft_gaps(), gate.soft_gaps());
    assert!(
        gate.core_gaps().iter().all(|g| !g.contains("region_sel")),
        "规则回填后必填下拉不该再报缺口：{:?}",
        gate.core_gaps()
    );
}

#[test]
fn all_site_title_badges_are_stripped_idempotently() {
    let core = "Some.Release.2024.1080p.BluRay.x265-GRP";
    let badges = [
        "[免费]",
        "[免費]",
        "[Free]",
        "[FREE]",
        "[2X免费]",
        "[2x免费]",
        "[2X免費]",
        "[2x免費]",
        "[2x]",
        "[2X]",
        "[50%]",
        "[促销]",
        "[Promotion]",
        "[HR]",
        "[官方]",
        "剩余时间：23时59分钟",
    ];
    for badge in badges {
        let with_badge = format!("{core} {badge}");
        let stripped = strip_site_title_badges(&with_badge);
        assert_eq!(stripped, core, "角标 {badge} 应从标题尾部裁掉");
        assert_eq!(
            strip_site_title_badges(stripped),
            core,
            "裁剪必须幂等：{badge}"
        );
    }
}

#[test]
fn first_imdb_hit_ignores_anchor_without_title_attribute() {
    let base = Url::parse("https://13city.org/").unwrap();
    let html = r#"<a href="details.php?id=99">Agatha Christies Poirot S01-S13 Collection</a>"#;
    assert!(
        first_imdb_hit(
            html,
            &base,
            "Agatha Christies Poirot S01-S13 Collection 1080p Bluray x265 10bit MNHD-FRDS"
        )
        .is_none(),
        "只有链接文字、没有发布名 title 时不能判重"
    );
}

#[test]
fn target_has_imdb_takes_search_budget_before_request() {
    // hdtime 实测：IMDb 判重和片名判重背靠背发，第二次必被「访问过于频繁」打回。
    // IMDb 这一步必须先领检索预算，否则它绕过节流，永远不会等。
    let server = MockServer::start(|_, _| raw_http_response(200, b"<html></html>"));
    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let throttle = SiteThrottle::new(Duration::ZERO, Duration::ZERO, 0, 10, 1);
    let mut log = |_: &str| {};

    let error = target_has_imdb(
        &target,
        Some("tt5154296"),
        "The Disguiser 2015",
        Some(&throttle),
        &mut log,
    )
    .expect_err("检索预算为 0 时不能绕过门禁直接发请求");
    assert!(format!("{error:#}").contains("预算"), "{error:#}");
    assert!(server.requests().is_empty(), "{:?}", server.requests());
}

#[test]
fn target_has_imdb_still_hits_when_budget_allows() {
    let server = MockServer::start(|_, _| {
        raw_http_response(
            200,
            br#"<a title="The Disguiser 2015 S01E01-E41 1080p HDTV x264 AAC-JING" href="details.php?id=287791">x</a>"#,
        )
    });
    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let throttle = SiteThrottle::new(Duration::ZERO, Duration::ZERO, 2, 10, 1);
    let mut log = |_: &str| {};

    let hit = target_has_imdb(
        &target,
        Some("tt5154296"),
        "The Disguiser 2015 S01E01-E41 1080p HDTV x264 AAC-JING",
        Some(&throttle),
        &mut log,
    )
    .unwrap()
    .expect("应命中详情页");
    assert_eq!(hit.0, format!("{}/details.php?id=287791", server.base));
    assert_eq!(server.requests().len(), 1, "{:?}", server.requests());
}

#[test]
fn target_has_imdb_reports_rate_limit_page_instead_of_miss() {
    let server = MockServer::start(|_, _| {
        raw_http_response(
            200,
            r#"<html><head><title>提示</title></head><body>请求过于频繁，限制访问间隔 60 秒/次</body></html>"#
                .as_bytes(),
        )
    });
    let target = crate::sites::nexusphp::NexusPhp::new(
        "mock",
        "Mock",
        &format!("{}/", server.base),
        None,
        None,
    )
    .unwrap();
    let throttle = SiteThrottle::new(Duration::ZERO, Duration::ZERO, 2, 10, 1);
    let mut log = |_: &str| {};

    let error = target_has_imdb(
        &target,
        Some("tt5154296"),
        "The Disguiser 2015",
        Some(&throttle),
        &mut log,
    )
    .expect_err("限流页不能被当成 IMDb 区没有");
    let message = format!("{error:#}");
    assert!(message.contains("被拦"), "{message}");
    assert!(message.contains("频繁"), "{message}");
}

#[test]
fn hidden_mode_rows_are_not_counted_as_gaps() {
    // xingtan 实测：328 个 mode_<分类id> 隐藏行，只有当前分类那行可见；
    // 静态演练只看可见行，隐藏行的空下拉不计缺口。
    let form = r#"<form action="takeupload.php">
<tr relation="mode_16" class="mode_16"><td><select name="source_sel[16]"><option value="0">请选择</option><option value="1">视频</option></select>
<select name="processing_sel[16]"><option value="0">请选择</option><option value="14">2010</option></select></td></tr>
<tr relation="mode_31" class="mode_31"><td><select name="source_sel[31]"><option value="0">请选择</option><option value="2">音频</option></select></td></tr>
</form>"#;
    let prep = PreparedUpload {
        action: "https://xingtan.one/takeupload.php".into(),
        form_url: "https://xingtan.one/upload.php".into(),
        fields: vec![
            ("type".into(), "0".into()),
            ("source_sel[16]".into(), "0".into()),
            ("processing_sel[16]".into(), "0".into()),
            ("source_sel[31]".into(), "0".into()),
        ],
        picked_tags: vec![],
        tag_warn: None,
        select_notes: vec![],
        required_gaps: vec![],
        form_html: form.into(),
        poster_field: None,
        screenshot_field: None,

        spa: None,
    };
    let d = analyze_form("xingtan", "星潭", &prep, &drill_release());
    assert!(
        !d.open_selects
            .iter()
            .any(|n| n.starts_with("source_sel[16]")
                || n.starts_with("processing_sel[16]")
                || n.starts_with("source_sel[31]")),
        "隐藏分类行的下拉不该进缺口：{:?}",
        d.open_selects
    );
    assert!(
        d.notes
            .iter()
            .any(|n| n.contains("mode_") && n.contains("分类联动")),
        "应提示隐藏行按分类生效：{:?}",
        d.notes
    );
}

#[test]
fn upload_wait_note_distinguishes_confirmed_and_unconfirmed_uploads() {
    assert_eq!(upload_wait_note(true), "上传已返回详情页");
    assert_eq!(upload_wait_note(false), "上传回包还没确认");
}

#[test]
fn longpt_hdtv_reencode_uses_encode_medium() {
    let info = ReleaseInfo {
        name: "The.Disguiser.Complete.HDTV.1080p.AAC.x264-JING".into(),
        ..Default::default()
    };
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file"><input type="text" name="name" value="">
<select name="medium_sel[4]"><option value="0">请选择一项</option><option value="5">HDTV</option><option value="7">Encode</option></select>
</form>"#;
    let (fields, _, notes) = build_upload_fields_for_site(&info, form, &[], "longpt");
    assert_eq!(
        field_lookup(&fields, "medium_sel"),
        Some("7"),
        "LongPT 的 HDTV 重编码必须选 Encode：{notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|n| n.contains("LongPT") && n.contains("Encode")),
        "应说明媒介改选原因：{notes:?}"
    );
}

#[test]
fn longpt_bluray_avc_without_diy_uses_encode_medium() {
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file"><input type="text" name="name" value="">
<select name="medium_sel[4]"><option value="0">请选择一项</option><option value="1">Blu-ray</option><option value="3">Blu-ray Remux</option><option value="7">Encode</option></select>
</form>"#;
    let info = ReleaseInfo {
        name: "Da-eum So-hee 2022 1080p Blu-ray AVC DTS-HD MA 5.1-Psaro".into(),
        ..Default::default()
    };
    let (fields, _, notes) = build_upload_fields_for_site(&info, form, &[], "longpt");
    assert_eq!(
        field_lookup(&fields, "medium_sel"),
        Some("7"),
        "LongPT 把没有 DIY/Remux 的蓝光重编码归 Encode：{notes:?}"
    );

    let diy = ReleaseInfo {
        name: "Suffragette 2015 1080p Blu-ray AVC DTS-HD MA 5.1-DIY@Audies".into(),
        ..Default::default()
    };
    let (fields, _, _) = build_upload_fields_for_site(&diy, form, &[], "longpt");
    assert_eq!(
        field_lookup(&fields, "medium_sel"),
        Some("1"),
        "带 DIY 的蓝光原盘仍选 Blu-ray"
    );
}

#[test]
fn shuioudao_subtitle_gets_chinese_name_when_missing() {
    let info = ReleaseInfo {
        name: "Mad.Men.S01-S07.2007-2014.1080p.Blu-ray.x265.AC3".into(),
        subtitle: "Mad Men S01-S07 2007-2014 1080p Blu-ray x265 AC3".into(),
        descr: "◎译名 广告狂人".into(),
        ..Default::default()
    };
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file"><input type="text" name="name" value=""><input type="text" name="small_descr" value=""></form>"#;
    let (fields, _, notes) = build_upload_fields_for_site(&info, form, &[], "shuioudao");
    assert_eq!(
        field_lookup(&fields, "small_descr"),
        Some("广告狂人 / Mad Men S01-S07 2007-2014 1080p Blu-ray x265 AC3"),
        "副标题缺中文名时应从简介译名补：{notes:?}"
    );
}

#[test]
fn shuioudao_subtitle_keeps_existing_chinese_name() {
    let info = ReleaseInfo {
        name: "Mad.Men.S01-S07.2007-2014.1080p.Blu-ray.x265.AC3".into(),
        subtitle: "广告狂人 / Mad Men S01-S07".into(),
        descr: "◎译名 广告狂人".into(),
        ..Default::default()
    };
    let form = r#"<form action="takeupload.php" enctype="multipart/form-data"><input type="file" name="file"><input type="text" name="name" value=""><input type="text" name="small_descr" value=""></form>"#;
    let (fields, _, _) = build_upload_fields_for_site(&info, form, &[], "shuioudao");
    assert_eq!(
        field_lookup(&fields, "small_descr"),
        Some("广告狂人 / Mad Men S01-S07")
    );
}
