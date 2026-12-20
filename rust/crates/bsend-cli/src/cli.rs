//! 命令行参数定义。处理逻辑仍在 `main.rs`，这里只放 clap 结构和解析测试。

use std::path::PathBuf;

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "bsend",
    version,
    about = "辅种引擎：内容索引 → 源种定位 → 辅种/转种（box-send Rust 版）"
)]
pub(crate) struct Cli {
    /// boxsend.json 路径（与 GUI 版共用同一份配置）
    #[arg(long, default_value = "boxsend.json")]
    pub(crate) config: PathBuf,
    /// 本轮从 CookieCloud 拉取 cookie（覆盖 cookies.json 里同 host 的条目，不写盘）
    #[arg(long, global = true)]
    pub(crate) cookiecloud: bool,
    #[command(subcommand)]
    pub(crate) cmd: Cmd,
}

#[derive(Debug, Subcommand)]
pub(crate) enum Cmd {
    /// 扫描下载器，建立/刷新内容索引（不动站点）
    Scan,
    /// 预演一轮：检索照跑，推送只出「可辅」结论，不落盘不真加
    Plan {
        /// 最多处理多少格
        #[arg(long)]
        limit: Option<usize>,
        /// 只跑这些站（逗号分隔的站点 id）
        #[arg(long, value_delimiter = ',')]
        sites: Option<Vec<String>>,
        /// 只处理这段内容（contentKey 前缀或名称包含；调试/单条重试用）
        #[arg(long)]
        only: Option<String>,
    },
    /// 跑一整轮辅种：辅种真推下载器，转种出草稿清单
    Run {
        /// 最多处理多少格
        #[arg(long)]
        limit: Option<usize>,
        /// 只跑这些站（逗号分隔的站点 id）
        #[arg(long, value_delimiter = ',')]
        sites: Option<Vec<String>>,
        /// 不真加下载器（与 plan 的区别：run --dry-run 会把结论落盘）
        #[arg(long)]
        dry_run: bool,
        /// 只处理这段内容（contentKey 前缀或名称包含；调试/单条重试用）
        #[arg(long)]
        only: Option<String>,
    },
    /// 只做基线：把「已在做种」的覆盖记录标好并落盘，零站点请求（先看清家底）
    Prime,
    /// 看 cookie 现状：逐站条目数、最早过期、有没有鉴权字段（不打印 cookie 值）
    Cookies {
        /// 数据来源：json（读 cookies.json）或 cookiecloud（现场拉取解密）
        #[arg(long, default_value = "json")]
        from: String,
        /// 把结果写回 cookies.json（GUI 读同一份；先备份成 cookies.json.bak）
        #[arg(long)]
        write: bool,
        /// cookies.json 损坏或缺失时，从 cookies.json.bak 恢复；损坏文件保留为 .corrupt-*
        #[arg(long, conflicts_with = "write")]
        restore: bool,
        /// 列出全部域名（默认只看参与辅种的站点）
        #[arg(long)]
        all: bool,
    },
    /// 看索引现状：内容数、覆盖分布、转种草稿、待找源
    Status {
        /// 输出 camelCase JSON（给脚本/GUI 吃）
        #[arg(long)]
        json: bool,
    },
    /// 按站点汇总已发种数量与最后发种时间（只读 auto-audit / reseed-log）
    Stats {
        /// 输出 camelCase JSON（给脚本/GUI 吃）
        #[arg(long)]
        json: bool,
    },
    /// 只读体检 qB：版本、种子数、最近日志告警、系统唤醒重播、待核验种子 tracker 状态
    Doctor {
        /// 输出 camelCase JSON
        #[arg(long)]
        json: bool,
    },
    /// 转种草稿的审阅与提交（默认只审阅不提交）
    Reseed {
        /// 转第 N 条草稿（1 起编号；不带此参数只列草稿）
        #[arg(long, conflicts_with = "only")]
        draft: Option<usize>,
        /// 只选名称或 content key 包含这段文字的草稿（单条调试用，与 --draft 互斥）
        #[arg(long)]
        only: Option<String>,
        /// 只选这个目标站（如 iloli）；同一内容在多个站有缺口时避免选错站
        #[arg(long)]
        site: Option<String>,
        /// 真提交（预检 → 上传 → 发后自检 → 推种校验）；不带则只审阅
        #[arg(long)]
        yes: bool,
        /// 真实候选提交：站点明写只能进候选区时，带 waitcheck=1 或走 isoffer=1 候选表单提交，
        /// 落“候选待审”；必须同时加 --yes，不能把候选当正式发布
        #[arg(long, requires = "yes")]
        candidate: bool,
        /// 审阅时先从本地视频抽帧、传图床并写截图清单（真发总是自动，这个开关只给审阅用）
        #[arg(long)]
        auto_images: bool,
    },
    /// 发种前只读检查：审阅字段 + 目标站判重 + 发布门禁，不上传、不写覆盖记录
    Preflight {
        /// 检查第 N 条草稿（1 起编号；不带此参数只列草稿）
        #[arg(long, conflicts_with = "only")]
        draft: Option<usize>,
        /// 只选名称或 content key 包含这段文字的草稿（与 --draft 互斥）
        #[arg(long)]
        only: Option<String>,
        /// 只选这个目标站（如 iloli）；同一内容在多个站有缺口时避免选错站
        #[arg(long)]
        site: Option<String>,
        /// 检查时先从本地视频抽帧、传图床并写截图清单
        #[arg(long)]
        auto_images: bool,
        /// 按候选入口预检（如青蛙 offers.php，可选中待走候选入口的条目）
        #[arg(long)]
        candidate: bool,
        /// 输出 camelCase JSON（含阻断/警告/门禁/判重/人工核对项；字段按名称脱敏）
        #[arg(long)]
        json: bool,
    },
    /// 覆盖报告：逐站覆盖率、未覆盖最多清单、草稿与待找源（可导出 JSON）
    Report {
        /// 未覆盖清单显示多少条
        #[arg(long, default_value_t = 20)]
        top: usize,
        /// 导出 JSON（camelCase，原子写；给 GUI / daemon 吃）
        #[arg(long)]
        json: Option<PathBuf>,
        /// 只看这些站（逗号分隔的站点 id）
        #[arg(long, value_delimiter = ',')]
        sites: Option<Vec<String>>,
    },
    /// 发种表格演练（只审不发）：逐站拉 upload.php 构造字段核对完备性，绝不 POST
    Formcheck {
        /// 只查这些站（逗号分隔的站点 id）
        #[arg(long, value_delimiter = ',')]
        sites: Option<Vec<String>>,
    },
    /// 全站发布检查演练（只读）：构造上传字段 + 官方预审 + 发布检查矩阵，绝不上传种子
    Gatecheck {
        /// 只演练这些站（逗号分隔站点 id）
        #[arg(long, value_delimiter = ',')]
        sites: Option<Vec<String>>,
        /// 输出 JSON
        #[arg(long)]
        json: bool,
    },
    /// 发种审计周报（只读）：按天 × 站点聚合 auto-audit.jsonl，不写覆盖记录不发请求
    Audit {
        /// 统计最近多少天（含今天，北京时间日界）
        #[arg(long, default_value_t = 7)]
        days: usize,
        /// 只看这个目标站 id
        #[arg(long)]
        site: Option<String>,
        /// 输出 camelCase JSON（到 stdout，不写文件）
        #[arg(long)]
        json: bool,
    },

    /// 自动发种：草稿 → 审阅 → 发布检查 → 发布（白名单 + 日限额 + 审计）；--dry-run 只跑发布检查
    Autopost {
        /// 只跑发布检查与审阅，不发布
        #[arg(long)]
        dry_run: bool,
        /// 每轮最多发布多少条（--loop 时按轮计，每轮各自受此限额约束）
        #[arg(long)]
        limit: Option<usize>,
        /// 只处理这些目标站的草稿（逗号分隔站点 id）
        #[arg(long, value_delimiter = ',')]
        sites: Option<Vec<String>>,
        /// 关闭草稿对账（下载器已挂目标站完成种子的草稿覆盖记录自动改写 Seeding）；只关对账
        #[arg(long)]
        no_reconcile: bool,
        /// 串行循环跑多轮：每轮都是一次完整自动发种（失败冷却/日限额/白名单/锁复用单轮逻辑）
        #[arg(long)]
        loop_mode: bool,
        /// 循环模式轮间间隔秒数（默认 1800）
        #[arg(long, default_value_t = 1800)]
        interval_secs: u64,
    },

    /// 把站点上已发布的种子下回来挂进 qB（不重新上传、不占发布额度）
    #[command(alias = "reattach")]
    Pull {
        /// 目标站 id（boxsend.json 的 sourceSites[].id）
        #[arg(long)]
        site: String,
        /// 站上详情页 URL（download.php 也可，会按 referer 解析）
        #[arg(long)]
        url: String,
        /// 内容 key（m:…）；省略则按目标种 pieces 在索引里自动找
        #[arg(long)]
        key: Option<String>,
        /// 已手工下载的站点 .torrent；给了就不再请求站点下载页（Cloudflare 分块响应卡住时用）
        #[arg(long)]
        file: Option<std::path::PathBuf>,
        /// 允许目标种和本地源种分片不同；只给“上传时按站点上限重建过 pieces”的种子补挂用
        #[arg(long)]
        force: bool,
    },

    /// 走站点 JSON 接口提交一个种子（目前支持肉丝 PeerGo）；默认只检查，加 --apply 才真发
    UploadApi {
        /// 目标站 id（当前只支持 apiKeyStyle=peergo 的站，如 rousi）
        #[arg(long)]
        site: String,
        /// 要上传的本地 .torrent（必须是私有纯 v1，≤16 MiB）
        #[arg(long)]
        torrent: PathBuf,
        /// 发布标题（title）
        #[arg(long)]
        title: String,
        /// 副标题（subtitle）
        #[arg(long)]
        subtitle: String,
        /// 简介正文文件（description）
        #[arg(long)]
        description_file: PathBuf,
        /// MediaInfo/BDInfo 原文文件（media_info）
        #[arg(long)]
        media_info_file: PathBuf,
        /// 本地截图，可重复；肉丝要 1–6 张
        #[arg(long = "screenshot")]
        screenshots: Vec<PathBuf>,
        /// 分类 id（默认 movies；先用只读检查确认分类）
        #[arg(long, default_value = "movies")]
        category: String,
        /// 分类字段 key=value，可重复；如 genre=科幻、region=usa、resolution=1080p
        #[arg(long = "facet")]
        facets: Vec<String>,
        /// 匿名发布
        #[arg(long)]
        anonymous: bool,
        /// 真提交；不带只做接口检查和本地校验
        #[arg(long)]
        apply: bool,
    },

    /// 只读巡检各站收件箱：列最近消息的标题、发件人、时间、已读/未读和粗分类；默认不点消息，`--bodies` 才读需要看原因的消息正文；不点“标记已读”、不回信
    Inbox {
        /// 只扫这些站（逗号分隔的站点 id）；省略则扫发种统计里有记录的站
        #[arg(long, value_delimiter = ',')]
        sites: Option<Vec<String>>,
        /// 每个站最多列多少条消息
        #[arg(long, default_value_t = 20)]
        limit: usize,
        /// 同时开几个站（1–12）
        #[arg(long, default_value_t = 6)]
        concurrency: usize,
        /// 每个站顺带打开多少条“审核不通过/删种/警告/下载受限”消息读正文（0 = 只列列表，不点消息）
        #[arg(long, default_value_t = 0)]
        bodies: usize,
        /// 只列未读消息；读正文也只读未读的
        #[arg(long)]
        unread: bool,
        /// 输出 camelCase JSON（给脚本/GUI 吃）
        #[arg(long)]
        json: bool,
    },

    /// 回访待跟进的种子：再看一眼“候选待审 / 等站点审核 / 审核没过 / 站上已找不到”的详情页，审完了就把站点种子挂回 qB（不上传、不发帖）
    #[command(alias = "reviewcheck")]
    Followup {
        /// 只看和报告：不改覆盖记录，不往下载器里加种子（照样会打开详情页、下载站点种子）
        #[arg(long)]
        dry_run: bool,
        /// 连我们自己发的、已经在做种 / 校验中的条目也回访一遍（找出还没记下来的“未审 / 审核不通过”）
        #[arg(long)]
        all: bool,
        /// 只回访这些站（逗号分隔的站点 id）
        #[arg(long, value_delimiter = ',')]
        sites: Option<Vec<String>>,
        /// 最多回访多少条（默认 20；0 = 这轮不看）
        #[arg(long)]
        limit: Option<usize>,
        /// 发布后做种核验最多看几条（默认 20；0 = 这轮不看）
        #[arg(long, default_value_t = 20)]
        seeding_limit: usize,
        /// 只核名称含这段文字的做种格子（不影响审核回访；用于人工点名复核）
        #[arg(long)]
        seeding_only: Option<String>,
        /// 输出 JSON（给脚本/GUI 吃）
        #[arg(long)]
        json: bool,
    },

    /// 站点档案汇总：配置开关 + 最近一次实测结论 + pieces 支持 + cookie 概况
    Sites {
        /// 输出 JSON（给脚本/GUI 吃）
        #[arg(long)]
        json: bool,
        /// 输出 Markdown 表格（写文档用）
        #[arg(long)]
        md: bool,
    },

    /// 落盘核对（只读）：抽若干内容，用下载器实时数据核对「推种时会用哪个 savepath」
    Layoutcheck {
        /// 最多看多少段内容
        #[arg(long, default_value_t = 20)]
        limit: usize,
        /// 只看这段内容（contentKey 前缀或名称包含）
        #[arg(long)]
        only: Option<String>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_uses_default_config_and_no_cookiecloud() {
        let cli = Cli::try_parse_from(["bsend", "status"]).unwrap();
        assert_eq!(cli.config, PathBuf::from("boxsend.json"));
        assert!(!cli.cookiecloud);
        assert!(matches!(cli.cmd, Cmd::Status { json: false }));
    }

    #[test]
    fn status_accepts_json() {
        let cli = Cli::try_parse_from(["bsend", "status", "--json"]).unwrap();
        assert!(matches!(cli.cmd, Cmd::Status { json: true }));
    }

    #[test]
    fn doctor_accepts_optional_json() {
        let cli = Cli::try_parse_from(["bsend", "doctor"]).unwrap();
        assert!(matches!(cli.cmd, Cmd::Doctor { json: false }));
        let cli = Cli::try_parse_from(["bsend", "doctor", "--json"]).unwrap();
        assert!(matches!(cli.cmd, Cmd::Doctor { json: true }));
    }

    #[test]
    fn cookies_accepts_restore_and_rejects_write_together() {
        let cli = Cli::try_parse_from(["bsend", "cookies", "--restore"]).unwrap();
        assert!(matches!(
            cli.cmd,
            Cmd::Cookies {
                restore: true,
                write: false,
                ..
            }
        ));
        let error = Cli::try_parse_from(["bsend", "cookies", "--restore", "--write"]).unwrap_err();
        assert!(error.to_string().contains("cannot be used with"), "{error}");
    }

    #[test]
    fn inbox_accepts_sites_limit_and_json() {
        let cli = Cli::try_parse_from([
            "bsend",
            "inbox",
            "--sites",
            "kufei,ptba",
            "--limit",
            "5",
            "--concurrency",
            "3",
            "--bodies",
            "4",
            "--unread",
            "--json",
        ])
        .unwrap();
        match cli.cmd {
            Cmd::Inbox {
                sites,
                limit,
                concurrency,
                bodies,
                unread,
                json,
            } => {
                assert_eq!(sites, Some(vec!["kufei".into(), "ptba".into()]));
                assert_eq!(limit, 5);
                assert_eq!(concurrency, 3);
                assert_eq!(bodies, 4);
                assert!(unread);
                assert!(json);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn reseed_accepts_site_draft_and_yes() {
        let cli = Cli::try_parse_from([
            "bsend", "reseed", "--draft", "7", "--site", "iloli", "--yes",
        ])
        .unwrap();
        match cli.cmd {
            Cmd::Reseed {
                draft,
                site,
                yes,
                candidate,
                only,
                auto_images,
            } => {
                assert_eq!(draft, Some(7));
                assert_eq!(site.as_deref(), Some("iloli"));
                assert!(yes);
                assert!(!candidate);
                assert!(only.is_none());
                assert!(!auto_images);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn reseed_accepts_auto_images_for_review() {
        let cli =
            Cli::try_parse_from(["bsend", "reseed", "--draft", "7", "--auto-images"]).unwrap();
        match cli.cmd {
            Cmd::Reseed { auto_images, .. } => assert!(auto_images),
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn reseed_candidate_requires_yes() {
        let err =
            Cli::try_parse_from(["bsend", "reseed", "--draft", "7", "--candidate"]).unwrap_err();
        assert!(err.to_string().contains("--yes"), "{err}");

        let cli = Cli::try_parse_from(["bsend", "reseed", "--draft", "7", "--yes", "--candidate"])
            .unwrap();
        match cli.cmd {
            Cmd::Reseed { candidate, yes, .. } => {
                assert!(candidate);
                assert!(yes);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn reseed_rejects_draft_with_only() {
        let err = Cli::try_parse_from(["bsend", "reseed", "--draft", "1", "--only", "Poirot"])
            .unwrap_err();
        assert!(err.to_string().contains("cannot be used with"), "{err}");
    }

    #[test]
    fn preflight_accepts_draft_site_and_json() {
        let cli = Cli::try_parse_from([
            "bsend",
            "preflight",
            "--draft",
            "3",
            "--site",
            "luckpt",
            "--auto-images",
            "--json",
        ])
        .unwrap();
        match cli.cmd {
            Cmd::Preflight {
                draft,
                only,
                site,
                auto_images,
                candidate,
                json,
            } => {
                assert_eq!(draft, Some(3));
                assert!(only.is_none());
                assert_eq!(site.as_deref(), Some("luckpt"));
                assert!(auto_images);
                assert!(!candidate);
                assert!(json);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn preflight_accepts_candidate_mode() {
        let cli = Cli::try_parse_from([
            "bsend",
            "preflight",
            "--site",
            "qingwa",
            "--only",
            "Poirot",
            "--candidate",
        ])
        .unwrap();
        match cli.cmd {
            Cmd::Preflight { candidate, .. } => assert!(candidate),
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn pull_keeps_site_and_url() {
        let cli = Cli::try_parse_from([
            "bsend",
            "pull",
            "--site",
            "pthome",
            "--url",
            "https://www.pthome.net/details.php?id=285040",
        ])
        .unwrap();
        match cli.cmd {
            Cmd::Pull {
                site,
                url,
                key,
                file,
                force,
            } => {
                assert_eq!(site, "pthome");
                assert!(url.contains("285040"));
                assert!(key.is_none());
                assert!(file.is_none());
                assert!(!force);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn pull_accepts_local_torrent_file() {
        let cli = Cli::try_parse_from([
            "bsend",
            "pull",
            "--site",
            "sbpt",
            "--url",
            "https://sbpt.link/details.php?id=21786",
            "--file",
            "artifacts/sbpt-21786.torrent",
        ])
        .unwrap();
        match cli.cmd {
            Cmd::Pull { file, .. } => {
                assert_eq!(
                    file.as_deref().and_then(|p| p.to_str()),
                    Some("artifacts/sbpt-21786.torrent")
                );
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn pull_accepts_force_for_rebuilt_torrents() {
        let cli = Cli::try_parse_from([
            "bsend",
            "pull",
            "--site",
            "itzmx",
            "--url",
            "https://pt.itzmx.com/details.php?id=13222",
            "--force",
        ])
        .unwrap();
        match cli.cmd {
            Cmd::Pull { force, .. } => assert!(force),
            other => panic!("unexpected command: {other:?}"),
        }
    }
}
