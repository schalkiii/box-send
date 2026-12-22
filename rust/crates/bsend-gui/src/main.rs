//! bsend 的 GPUI 图形界面（全功能 Rust 原生，不再交接 GUI 版）。
//!
//! 四块内容：
//! - 覆盖概览：内容/成员种子/各站格子与覆盖率，带状态图例与「跑一轮」旋钮；
//! - 转种草稿：源站 + 详情页链接 + 目标站，「审阅」只审不发（字段清单进日志），
//!   「确认转种」原生走 预检 → 上传 → 发后自检 → 推种 → 校验一条龙
//!   （LuckAudit 三查在预检里拦）；站点只能投候选区时走「候选审阅 → 确认候选」，
//!   只提交候选并落候选待审，不挂 qB、不冒充正式发布；
//! - 自动发种：把草稿批量真发布（门禁 + 日限额 + 失败冷却 + 审计），可试运行；
//! - 配置：开关/站点启用/白名单/预算直接写回 boxsend.json（备份 + 热重载）；
//! - 诊断：下载器连通、CookieCloud 拉取、各站 cookie 在位、发种台账与失败冷却；
//! - 后台任务：扫描 / 基线 / 跑一轮 / 转种 / 自动发种，事件走 mpsc，GPUI 定时器轮询后更新视图。

mod config_io;
mod jobs;
// 设计令牌是完整的一套刻度，未用到的档位保留备用
#[allow(dead_code)]
mod theme;
mod types;
mod views;
mod widgets;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context as _, Result};
use bsend::autopost::AutopostOptions;
use bsend::config::Config;
use bsend::coverage::RoundOptions;
use bsend::index::{ContentIndex, CoverageStatus};
use bsend::lock::coverage_lock;
use bsend::poststats::SitePostStat;
use bsend::qbittorrent::QBittorrent;
use bsend::report::DraftRow;
use bsend::reseed::{
    request_from_draft, review_gate_results_candidate, review_reseed_with_options_candidate,
    run_reseed_reviewed, run_reseed_reviewed_candidate, ReviewReport,
};
use gpui::{
    div, prelude::*, px, rgb, size, App, Application, AsyncApp, Bounds, FontWeight, SharedString,
    Timer, WeakEntity, Window, WindowBounds, WindowOptions,
};

use crate::jobs::{
    pull_cookies_job, run_autopost_job, run_round_job, run_scan, send_snapshot_or_log, snapshot,
    test_qb_job,
};
use crate::types::{DraftIdentity, GuiEvent, Job, ReviewState, SiteRow, Snapshot, StatusChip, Tab};

struct DraftReview {
    state: ReviewState,
    report: Option<ReviewReport>,
    /// 这份凭据来自候选审阅；确认时走候选提交，不能当正式发布。
    candidate: bool,
}

struct BsendGui {
    config: Arc<Config>,
    config_path: PathBuf,
    tab: Tab,
    busy: bool,
    stats: SharedString,
    sites: Vec<SiteRow>,
    drafts: Vec<DraftRow>,
    /// 每条草稿各自保存审阅状态和实际字段；确认时一次性消费对应凭据。
    reviews: HashMap<DraftIdentity, DraftReview>,
    post_stats: Vec<SitePostStat>,
    log: Vec<SharedString>,
    tx: Sender<GuiEvent>,
    rx: Arc<Mutex<Receiver<GuiEvent>>>,
    /// 跑一轮控制：空站点集 = 全部启用站
    round_sites: Vec<String>,
    round_dry: bool,
    round_limit: Option<usize>,
    cells_done: usize,
    /// 自动发种控制：空站点集 = 全部有草稿的目标站
    autopost_sites: Vec<String>,
    autopost_dry: bool,
    autopost_limit: Option<usize>,
    /// 配置页直接改原始 JSON（保留未知键），改完热重载 Config
    raw_config: serde_json::Value,
    /// 右侧日志面板是否展开（收起后主视图占满宽度）
    log_open: bool,
    /// 概览筛选：0 全部 / 1 只看有缺口 / 2 只看已满
    overview_filter: usize,
    /// 概览排序：0 未判定降序 / 1 站点名 / 2 覆盖率升序
    overview_sort: usize,
    /// 草稿筛选：0 全部 / 1 只看待处理
    drafts_filter: usize,
    /// 配置筛选：0 全部 / 1 只看已启用
    config_filter: usize,
}

impl BsendGui {
    fn new(config: Arc<Config>, config_path: PathBuf) -> Self {
        let (tx, rx) = channel();
        let mut this = Self {
            config,
            config_path,
            tab: Tab::Overview,
            busy: false,
            stats: "载入中…".into(),
            sites: Vec::new(),
            drafts: Vec::new(),
            reviews: HashMap::new(),
            post_stats: Vec::new(),
            log: Vec::new(),
            tx,
            rx: Arc::new(Mutex::new(rx)),
            round_sites: Vec::new(),
            round_dry: false,
            round_limit: None,
            cells_done: 0,
            autopost_sites: Vec::new(),
            autopost_dry: false,
            autopost_limit: Some(10),
            raw_config: serde_json::Value::Null,
            log_open: true,
            overview_filter: 0,
            overview_sort: 0,
            drafts_filter: 0,
            config_filter: 0,
        };
        this.raw_config = load_raw(&this.config_path);
        this.refresh();
        this
    }

    /// 从 coverage.json 生成快照（本地读，不联网）
    fn refresh(&mut self) {
        match snapshot(&self.config) {
            Ok(s) => {
                self.log.push("快照已刷新".into());
                self.apply_snapshot(s);
            }
            Err(e) => self.push_log(format!("快照失败：{e:#}")),
        }
    }

    fn apply_snapshot(&mut self, s: Snapshot) {
        self.stats = s.stats.into();
        self.sites = s.sites;
        self.drafts = s.drafts;
        self.post_stats = s.post_stats;
        let current: HashSet<_> = self.drafts.iter().map(DraftIdentity::from).collect();
        let fingerprint = self.config_fingerprint();
        let before = self.reviews.len();
        self.reviews.retain(|identity, review| {
            current.contains(identity)
                && match &review.state {
                    ReviewState::Ready(_) => review.state.can_confirm(identity, &fingerprint),
                    ReviewState::Failed => true,
                    ReviewState::NotReviewed => false,
                }
        });
        if self.reviews.len() != before {
            self.push_log("草稿或配置已变化，原审阅凭据已失效".into());
        }
    }

    /// 保留规范化 JSON 原文做精确比较，不依赖可能碰撞的短哈希。
    fn config_fingerprint(&self) -> String {
        let cookies: std::collections::BTreeMap<_, _> = self.config.cookies.iter().collect();
        serde_json::json!({
            "configPath": self.config_path.to_string_lossy(),
            "config": &self.raw_config,
            "cookies": cookies,
        })
        .to_string()
    }

    fn clear_review(&mut self) {
        self.reviews.clear();
    }

    fn apply_review_finished(
        &mut self,
        identity: DraftIdentity,
        config_fingerprint: String,
        candidate: bool,
        result: Result<ReviewReport, String>,
    ) {
        let still_current = self.config_fingerprint() == config_fingerprint
            && self
                .drafts
                .iter()
                .any(|draft| DraftIdentity::from(draft) == identity);
        if !still_current {
            self.clear_review();
            self.push_log("审阅结果已过期：草稿或配置已变化，请重新审阅".into());
            return;
        }
        let (state, report) = match result {
            Ok(report)
                if review_passed(&self.config, &identity.target_site, &report, candidate) =>
            {
                (
                    ReviewState::approved(identity.clone(), config_fingerprint),
                    Some(report),
                )
            }
            Ok(_) | Err(_) => (ReviewState::Failed, None),
        };
        self.reviews.insert(
            identity,
            DraftReview {
                state,
                report,
                candidate,
            },
        );
    }

    fn push_log(&mut self, line: String) {
        self.log.push(line.into());
        if self.log.len() > 2000 {
            self.log.remove(0);
        }
    }

    /// 改配置：读最新文件 → 只动目标键（保留未知键）→ 备份 .bak-gui → 临时文件替换 → 热重载
    fn mutate_config(
        &mut self,
        cx: &mut Context<Self>,
        mutate: impl FnOnce(&mut serde_json::Value),
    ) {
        if self.busy {
            self.push_log("任务运行中，配置改动等任务结束再试".into());
            cx.notify();
            return;
        }
        let result: Result<()> = config_io::save_config_with_backup(&self.config_path, mutate);
        match result {
            Ok(()) => {
                self.reload_config();
                self.push_log("配置已保存（旧版备份为同名 .bak-gui）".into());
            }
            Err(e) => self.push_log(format!("配置保存失败：{e:#}")),
        }
        cx.notify();
    }

    /// 重新加载 Config 与原始 JSON（运行中的任务仍用旧 Arc，不受影响）
    fn reload_config(&mut self) {
        self.clear_review();
        match Config::load(&self.config_path) {
            Ok(cfg) => {
                self.config = Arc::new(cfg);
                self.refresh();
            }
            Err(e) => self.push_log(format!("重载配置失败：{e:#}")),
        }
        self.raw_config = load_raw(&self.config_path);
    }

    fn start_job(&mut self, job: Job, cx: &mut Context<Self>) {
        if self.busy {
            self.push_log("已有任务在跑，请等它结束".into());
            cx.notify();
            return;
        }
        self.busy = true;
        self.push_log(format!(
            "启动任务：{}",
            match job {
                Job::Scan => "扫描",
                Job::Prime => "基线",
                Job::Round => "跑一轮",
                Job::Autopost => "自动发种",
                Job::TestQb => "测试下载器",
                Job::PullCookies => "拉取 CookieCloud",
                Job::Refresh => "刷新",
            }
        ));
        cx.notify();

        let cfg = self.config.clone();
        let tx = self.tx.clone();
        // persist 必须显式 true：RoundOptions 派生 Default 的 persist=false，
        // 此前 GUI 跑一轮/基线的结论不落盘（与 CLI run 行为不一致）
        let opts = match job {
            Job::Prime => RoundOptions {
                limit: Some(0),
                persist: true,
                ..Default::default()
            },
            Job::Round => {
                self.cells_done = 0;
                RoundOptions {
                    limit: self.round_limit,
                    site_filter: if self.round_sites.is_empty() {
                        None
                    } else {
                        Some(self.round_sites.iter().cloned().collect())
                    },
                    dry_run: self.round_dry,
                    // 预演不落盘；run_round 里还有一道兜底，防止调用方再写错
                    persist: !self.round_dry,
                    content_filter: None,
                }
            }
            _ => RoundOptions::default(),
        };
        let autopost_opts = AutopostOptions {
            dry_run: self.autopost_dry,
            limit: self.autopost_limit,
            sites: if self.autopost_sites.is_empty() {
                None
            } else {
                Some(self.autopost_sites.clone())
            },
            ..Default::default()
        };
        let config_path = self.config_path.clone();
        std::thread::spawn(move || {
            let result = match job {
                Job::Scan => run_scan(&cfg, &tx),
                Job::Prime | Job::Round => run_round_job(&cfg, opts, &tx),
                Job::Autopost => run_autopost_job(&cfg, autopost_opts, &tx),
                Job::TestQb => test_qb_job(&cfg, &tx),
                Job::PullCookies => pull_cookies_job(&config_path, &tx),
                Job::Refresh => snapshot(&cfg).map(|s| {
                    let _ = tx.send(GuiEvent::Snapshot(s));
                }),
            };
            match result {
                Ok(()) => {
                    let _ = tx.send(GuiEvent::Log(format!("{job:?} 完成")));
                }
                Err(e) => {
                    let _ = tx.send(GuiEvent::Log(format!("失败：{e:#}")));
                }
            }
            let _ = tx.send(GuiEvent::Busy(false));
        });
    }

    /// 确认当前审阅凭据后，复用同一份字段完成候选上传或正式转种。
    fn start_reseed(&mut self, draft: &DraftRow, cx: &mut Context<Self>) {
        if self.busy {
            self.push_log("已有任务在跑，请等它结束".into());
            cx.notify();
            return;
        }
        let identity = DraftIdentity::from(draft);
        let fingerprint = self.config_fingerprint();
        let mut candidate = false;
        let report = self.reviews.get_mut(&identity).and_then(|review| {
            if !review.state.consume(&identity, &fingerprint) {
                return None;
            }
            candidate = review.candidate;
            review.report.take()
        });
        let Some(report) = report else {
            // 凭据已在槽位里但复核未过（失效/已消费/被覆盖）时，仍按槽位记录的模式给提示；
            // 没有凭据就按正式转种提示。
            let candidate_mode = candidate
                || self
                    .reviews
                    .get(&identity)
                    .is_some_and(|review| review.candidate);
            self.reviews.remove(&identity);
            self.push_log(format!(
                "无法{}：当前草稿没有有效审阅，或审阅已失败/过期/消费；请先重新审阅",
                confirm_action_label(candidate_mode)
            ));
            cx.notify();
            return;
        };
        self.reviews.remove(&identity);
        self.busy = true;
        if candidate {
            self.push_log(format!(
                "确认候选提交：{}（{} → {}）。复用候选审阅字段提交；只算候选待审，不是正式发布",
                draft.name, draft.source_site, draft.target_site
            ));
        } else {
            self.push_log(format!(
                "确认转种：{}（{} → {}）。复用已审阅字段 → 上传 → 推种 → 校验，进度见日志",
                draft.name, draft.source_site, draft.target_site
            ));
        }
        cx.notify();

        let cfg = self.config.clone();
        let tx = self.tx.clone();
        let req = request_from_draft(
            &draft.content_key,
            &draft.name,
            &draft.source_site,
            &draft.source_url,
            &draft.target_site,
        );
        std::thread::spawn(move || {
            let result: Result<()> = (|| {
                let _coverage_lock = coverage_lock(&cfg)?;
                let qb = QBittorrent::new(
                    &cfg.downloader.url,
                    &cfg.downloader.username,
                    &cfg.downloader.password,
                )
                .context("连不上下载器")?;
                let _ = tx.send(GuiEvent::Log(qb.test_connection().context("连不上下载器")?));
                let mut index = ContentIndex::load(&cfg.coverage_state_path());
                let log_tx = tx.clone();
                let mut log = move |line: &str| {
                    let _ = log_tx.send(GuiEvent::Log(line.to_string()));
                };
                let outcome = if candidate {
                    run_reseed_reviewed_candidate(
                        &cfg, &qb, &req, &mut index, &mut log, None, report,
                    )
                } else {
                    run_reseed_reviewed(&cfg, &qb, &req, &mut index, &mut log, None, report)
                };
                match outcome {
                    Ok(outcome) => log(&outcome.display()),
                    Err(e) => {
                        log(&format!(
                            "{}失败：{e:#}",
                            if candidate { "候选提交" } else { "转种" }
                        ));
                        return Err(e);
                    }
                }
                Ok(())
            })();
            if let Err(e) = result {
                let _ = tx.send(GuiEvent::Log(format!(
                    "{}：{e:#}",
                    flow_interrupt_label(candidate)
                )));
            }
            send_snapshot_or_log(&cfg, &tx);
            let _ = tx.send(GuiEvent::Busy(false));
        });
    }

    /// 审阅草稿：跑「源页解析 → 预检 → 构造上传字段」但不提交，字段清单打进日志。
    /// 候选模式按站点候选表单构造字段，门禁只允许站点明写“只能进候选区”的页面。
    fn start_review(&mut self, draft: &DraftRow, candidate: bool, cx: &mut Context<Self>) {
        if self.busy {
            self.push_log("已有任务在跑，请等它结束".into());
            cx.notify();
            return;
        }
        let identity = DraftIdentity::from(draft);
        self.reviews.remove(&identity);
        self.busy = true;
        self.push_log(format!(
            "审阅草稿（{}）：{}（{} → {}）。只审不发，字段清单随后打进日志",
            if candidate { "候选" } else { "正式" },
            draft.name,
            draft.source_site,
            draft.target_site
        ));
        cx.notify();

        let cfg = self.config.clone();
        let tx = self.tx.clone();
        let config_fingerprint = self.config_fingerprint();
        let req = request_from_draft(
            &draft.content_key,
            &draft.name,
            &draft.source_site,
            &draft.source_url,
            &draft.target_site,
        );
        std::thread::spawn(move || {
            let result: Result<ReviewReport> = (|| {
                let log_tx = tx.clone();
                let mut log = move |line: &str| {
                    let _ = log_tx.send(GuiEvent::Log(line.to_string()));
                };
                let report = review_reseed_with_options_candidate(
                    &cfg, &req, &mut log, None, false, candidate,
                )?;
                for line in report.render(200).lines() {
                    log(line);
                }
                if review_passed(&cfg, &req.target_site, &report, candidate) {
                    if candidate {
                        log("候选审阅通过：点「确认候选」才会真正提交；只算候选待审，不是正式发布");
                    } else {
                        log("审阅通过：点「确认转种」才会真正提交");
                    }
                } else if candidate {
                    log("候选审阅未通过：站点页面没有明写只能进候选区，或仍有阻断项");
                } else {
                    log("审阅未通过：预检或官方预审有阻断项，补齐后再发");
                }
                Ok(report)
            })();
            if let Err(error) = &result {
                let _ = tx.send(GuiEvent::Log(format!("审阅中断：{error:#}")));
            }
            let _ = tx.send(GuiEvent::ReviewFinished {
                identity,
                config_fingerprint,
                candidate,
                result: Box::new(result.map_err(|error| format!("{error:#}"))),
            });
            let _ = tx.send(GuiEvent::Busy(false));
        });
    }

    /// 轮询后台事件并刷新视图
    fn start_polling(&mut self, cx: &mut Context<Self>) {
        let rx = self.rx.clone();
        cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| loop {
                Timer::after(Duration::from_millis(200)).await;
                let batch: Vec<GuiEvent> = {
                    let lock = match rx.lock() {
                        Ok(lock) => lock,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                    let mut out = Vec::new();
                    while let Ok(ev) = lock.try_recv() {
                        out.push(ev);
                    }
                    out
                };
                if batch.is_empty() {
                    continue;
                }
                let _ = this.update(cx, |this, cx| {
                    for ev in batch {
                        match ev {
                            GuiEvent::Log(line) => this.push_log(line),
                            GuiEvent::Snapshot(s) => this.apply_snapshot(s),
                            GuiEvent::Busy(b) => this.busy = b,
                            GuiEvent::CellDone => this.cells_done += 1,
                            GuiEvent::ReviewFinished {
                                identity,
                                config_fingerprint,
                                candidate,
                                result,
                            } => this.apply_review_finished(
                                identity,
                                config_fingerprint,
                                candidate,
                                *result,
                            ),
                            GuiEvent::ReloadConfig => this.reload_config(),
                        }
                    }
                    cx.notify();
                });
            },
        )
        .detach();
    }
}

fn confirm_action_label(candidate: bool) -> &'static str {
    if candidate {
        "确认候选"
    } else {
        "确认转种"
    }
}

fn confirm_button_label(can_confirm: bool, candidate: bool) -> &'static str {
    if can_confirm {
        confirm_action_label(candidate)
    } else {
        "请先审阅"
    }
}

fn flow_interrupt_label(candidate: bool) -> &'static str {
    if candidate {
        "候选提交流程中断"
    } else {
        "转种流程中断"
    }
}

/// 各视图顶部只展示真正的失败行，不把审阅/提交过程中的普通日志当成错误。
fn error_hint_from_log(last_line: Option<&str>) -> Option<&str> {
    last_line.filter(|line| line.contains("失败") || line.contains("中断"))
}

fn review_passed(cfg: &Config, site_id: &str, report: &ReviewReport, candidate: bool) -> bool {
    report.preflight.ok()
        && report
            .audit
            .as_ref()
            .map(|audit| audit.passed)
            .unwrap_or(true)
        && bsend::gates::all_passed(&review_gate_results_candidate(
            cfg, site_id, report, candidate,
        ))
}

/// 读原始配置 JSON（失败返回 Null，配置页显示错误而不是崩溃）
fn load_raw(path: &std::path::Path) -> serde_json::Value {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(serde_json::Value::Null)
}

impl Render for BsendGui {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let header = self.render_header();
        let toolbar = self.render_toolbar(cx);
        let body = match self.tab {
            Tab::Overview => self.render_overview(cx),
            Tab::PostStats => self.render_poststats(),
            Tab::Drafts => self.render_drafts(cx),
            Tab::Autopost => self.render_autopost(cx),
            Tab::Config => self.render_config(cx),
            Tab::Diag => self.render_diag(cx),
            Tab::Help => views::help::render_help(),
        };
        let log_panel = self.render_log(cx);

        // 三段式外壳：固定头部 / 固定工具栏 / 可伸缩主体 / 固定状态栏。
        // 只有主体允许收缩（min_h(0)），所以窗口再小也不会把头部和工具栏压成重叠。
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(rgb(theme::BG))
            .text_color(rgb(theme::TEXT))
            .text_sm()
            .child(header)
            .child(toolbar)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h(px(0.))
                    .gap_2()
                    .px_3()
                    .pb_2()
                    .child(body)
                    .child(log_panel),
            )
            .child(self.render_status_bar())
    }
}

impl BsendGui {
    /// 头部：产品名 + 一句话定位 + 索引摘要（截断）+ 运行中徽标
    fn render_header(&self) -> impl IntoElement {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .px_4()
            .h(theme::HEADER_H)
            .bg(rgb(theme::BG))
            .child(
                div()
                    .flex_none()
                    .text_xl()
                    .font_weight(FontWeight(600.0))
                    .text_color(rgb(theme::ACCENT))
                    .child("BoxSend"),
            )
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(rgb(theme::TEXT_FAINT))
                    .child("PT 辅种引擎"),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .text_xs()
                    .text_color(rgb(theme::TEXT_FAINT))
                    .truncate()
                    .child(self.stats.clone()),
            )
            .when(self.busy, |d| {
                d.child(div().flex_none().child(widgets::badge(
                    format!("运行中 · 已处理 {} 格", self.cells_done),
                    theme::WARN,
                )))
            })
    }

    /// 工具栏：左侧 tab（不能被压缩），右侧常驻任务按钮
    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tabs: [(&str, &str, Tab); 7] = [
            ("tab-overview", "概览", Tab::Overview),
            ("tab-poststats", "发种统计", Tab::PostStats),
            ("tab-drafts", "转种草稿", Tab::Drafts),
            ("tab-autopost", "自动发种", Tab::Autopost),
            ("tab-config", "配置", Tab::Config),
            ("tab-diag", "诊断", Tab::Diag),
            ("tab-help", "说明", Tab::Help),
        ];
        let mut strip = div().flex().flex_none().items_center().gap_1();
        for (id, label, target) in tabs {
            strip = strip.child(widgets::tab(
                id,
                label,
                self.tab == target,
                cx.listener(move |this: &mut Self, _, _, cx| {
                    this.tab = target;
                    cx.notify();
                }),
            ));
        }

        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px_3()
            .h(theme::TOOLBAR_H)
            .bg(rgb(theme::SURFACE))
            .border_b_1()
            .border_color(rgb(theme::BORDER_SUBTLE))
            .child(strip)
            .child(div().flex_1().min_w(px(0.)))
            .child(widgets::button(
                "job-refresh",
                "刷新",
                cx.listener(|this, _, _, cx| this.start_job(Job::Refresh, cx)),
            ))
            .child(widgets::button(
                "job-scan",
                "扫描",
                cx.listener(|this, _, _, cx| this.start_job(Job::Scan, cx)),
            ))
            .child(widgets::button(
                "job-prime",
                "基线",
                cx.listener(|this, _, _, cx| this.start_job(Job::Prime, cx)),
            ))
            .child(widgets::button_accent(
                "job-round",
                "跑一轮",
                cx.listener(|this, _, _, cx| this.start_job(Job::Round, cx)),
            ))
    }

    /// 底部状态栏：运行状态 / 统计 / 最近一条日志 / 配置路径（固定高度，永远可见）
    fn render_status_bar(&self) -> impl IntoElement {
        let last = self
            .log
            .last()
            .cloned()
            .unwrap_or_else(|| "尚无日志".into());
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .px_3()
            .h(theme::STATUS_H)
            .bg(rgb(theme::SURFACE))
            .border_t_1()
            .border_color(rgb(theme::BORDER_SUBTLE))
            .text_xs()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(div().size(px(7.)).rounded_full().bg(rgb(if self.busy {
                        theme::WARN
                    } else {
                        theme::SUCCESS
                    })))
                    .child(div().text_color(rgb(theme::TEXT_DIM)).child(if self.busy {
                        format!("运行中 · 已处理 {} 格", self.cells_done)
                    } else {
                        "空闲".to_string()
                    })),
            )
            .child(
                div()
                    .flex_none()
                    .text_color(rgb(theme::TEXT_FAINT))
                    .child(format!(
                        "站点 {} · 发种 {} · 草稿 {} · 日志 {}",
                        self.sites.len(),
                        self.post_stats.iter().map(|r| r.posted).sum::<usize>(),
                        self.drafts.len(),
                        self.log.len()
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .text_color(rgb(theme::TEXT_FAINT))
                    .truncate()
                    .child(last),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(360.))
                    .text_right()
                    .text_color(rgb(theme::TEXT_FAINT))
                    .truncate()
                    // 只显示尾部两段，避免长路径被截成 "C:\Users\<name>\AppData\Local\BoxSe"
                    .child(short_path(&self.config_path)),
            )
    }
}

/// 路径尾部两段（"…\BoxSend\boxsend.json"），状态栏用，避免长路径被截成半截
fn short_path(path: &Path) -> String {
    let parts: Vec<String> = path
        .components()
        .rev()
        .take(2)
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect();
    let tail = parts.into_iter().rev().collect::<Vec<_>>().join("\\");
    format!("…\\{tail}")
}

fn status_chip(status: CoverageStatus, count: usize) -> StatusChip {
    let (label, color) = match status {
        CoverageStatus::Seeding => ("已在做种", 0x3fb950),
        CoverageStatus::Assisted => ("已辅种", 0x58a6ff),
        CoverageStatus::Reseeded => ("已转种", 0xbc8cff),
        CoverageStatus::Verifying => ("做种待确认", 0xd29922),
        CoverageStatus::ReviewPending => ("待人工核对", 0xf0883e),
        CoverageStatus::OtherVersion => ("其他版本", 0xd29922),
        CoverageStatus::SameHashSkip => ("同 hash 跳过", 0x8b949e),
        CoverageStatus::Rejected => ("人工否决", 0x8b949e),
        CoverageStatus::Miss => ("站内没有", 0x484f58),
        CoverageStatus::WaitSource => ("待找源", 0x39c5cf),
        CoverageStatus::Failed => ("失败", 0xf85149),
        CoverageStatus::ReseedDraft => ("转种草稿", 0xdb61a2),
        // 等站点侧动作的几类：都是“已发布或站上有动作、等人或等回访”，不是已跳过。
        // 图例按名字汇总、按颜色认，所以每类各给一种颜色，不跟“失败 / 做种待确认 / 已跳过”撞色
        CoverageStatus::PendingOffers => ("等走候选", 0xffa657),
        CoverageStatus::CandidatePending => ("候选待审", 0xeac54f),
        CoverageStatus::PendingReview => ("等站点审核", 0xe3b341),
        CoverageStatus::ReviewRejected => ("审核没过", 0xda3633),
        CoverageStatus::GoneFromSite => ("站上已没有", 0x8b949e),
        CoverageStatus::Skipped => ("已跳过", 0x6e7681),
        // 这里穷举了全部状态、不设兜底：引擎侧再新增状态时编译会报错，图例不会悄悄显示错
    };
    StatusChip {
        label,
        count,
        color,
    }
}

fn main() {
    let config_path = resolve_config_path(std::env::args().nth(1).map(PathBuf::from));
    let cfg = Config::load(&config_path).unwrap_or_else(|e| {
        show_error(&format!(
            "加载配置失败：\n{}\n\n{e:#}\n\n可用命令行参数指定配置文件路径。",
            config_path.display()
        ));
        std::process::exit(1);
    });

    let path_for_window = config_path.clone();
    Application::new().run(move |cx: &mut App| {
        // 默认 1280×820（147 个站点的表格需要高度），最小 1060×720：
        // 低于这个尺寸连表头都放不下，直接由窗口管理器挡住，避免出现字体重叠。
        let bounds = Bounds::centered(None, size(px(1280.), px(820.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(theme::MIN_WIN_W, theme::MIN_WIN_H)),
                ..Default::default()
            },
            |_, cx| {
                let view = cx.new(|_| BsendGui::new(Arc::new(cfg), path_for_window.clone()));
                view.update(cx, |this, cx| this.start_polling(cx));
                view
            },
        )
        .expect("打开窗口失败");
        cx.activate(true);
    });
}

/// 配置文件定位：命令行参数优先；无参数时先找当前目录，再找系统默认
/// `%LOCALAPPDATA%\BoxSend\boxsend.json`。双击 exe 时当前目录是 target\debug，
/// 只有回退到系统默认位置才能正常启动（否则会静默退出，看起来像「双击没反应」）。
fn resolve_config_path(arg: Option<PathBuf>) -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_default();
    let local = std::env::var_os("LOCALAPPDATA")
        .map(|v| PathBuf::from(v).join("BoxSend").join("boxsend.json"));
    pick_config_path(arg, &cwd, local.as_deref())
}

fn pick_config_path(arg: Option<PathBuf>, cwd: &Path, local: Option<&Path>) -> PathBuf {
    if let Some(a) = arg {
        return a;
    }
    let cwd_cfg = cwd.join("boxsend.json");
    if cwd_cfg.exists() {
        return cwd_cfg;
    }
    if let Some(l) = local {
        return l.to_path_buf();
    }
    cwd_cfg
}

/// 加载失败时给用户一个可见的错误框（GUI 子系统没有控制台，eprintln 看不到）
#[cfg(windows)]
fn show_error(message: &str) {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(
            hwnd: *mut core::ffi::c_void,
            text: *const u16,
            caption: *const u16,
            u_type: u32,
        ) -> i32;
    }
    let wide = |s: &str| {
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(Some(0))
            .collect::<Vec<u16>>()
    };
    let text = wide(message);
    let caption = wide("BoxSend");
    // MB_OK | MB_ICONERROR = 0x00000010
    unsafe {
        MessageBoxW(std::ptr::null_mut(), text.as_ptr(), caption.as_ptr(), 0x10);
    }
}

#[cfg(not(windows))]
fn show_error(message: &str) {
    eprintln!("{message}");
}

#[cfg(test)]
mod tests {
    use super::{
        confirm_action_label, confirm_button_label, error_hint_from_log, flow_interrupt_label,
        pick_config_path, short_path, status_chip,
    };
    use bsend::index::CoverageStatus;
    use std::path::{Path, PathBuf};

    #[test]
    fn config_path_prefers_arg_then_cwd_then_local_appdata() {
        let dir = std::env::temp_dir().join(format!("bsend-gui-path-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cwd_cfg = dir.join("boxsend.json");
        let local = dir.join("local").join("boxsend.json");
        std::fs::create_dir_all(local.parent().unwrap()).unwrap();

        // 命令行参数优先
        let arg = PathBuf::from("custom.json");
        assert_eq!(pick_config_path(Some(arg.clone()), &dir, Some(&local)), arg);
        // 当前目录有配置就用当前目录
        std::fs::write(&cwd_cfg, "{}").unwrap();
        assert_eq!(pick_config_path(None, &dir, Some(&local)), cwd_cfg);
        // 当前目录没有则回退到 %LOCALAPPDATA%
        std::fs::remove_file(&cwd_cfg).unwrap();
        assert_eq!(pick_config_path(None, &dir, Some(&local)), local);
    }

    #[test]
    fn confirm_button_label_distinguishes_candidate_from_formal() {
        assert_eq!(confirm_button_label(false, false), "请先审阅");
        assert_eq!(confirm_button_label(false, true), "请先审阅");
        assert_eq!(confirm_button_label(true, false), "确认转种");
        assert_eq!(confirm_button_label(true, true), "确认候选");
    }

    #[test]
    fn confirm_action_label_distinguishes_candidate_from_formal() {
        assert_eq!(confirm_action_label(false), "确认转种");
        assert_eq!(confirm_action_label(true), "确认候选");
    }

    #[test]
    fn flow_interrupt_label_distinguishes_candidate_from_formal() {
        assert_eq!(flow_interrupt_label(false), "转种流程中断");
        assert_eq!(flow_interrupt_label(true), "候选提交流程中断");
        assert!(
            error_hint_from_log(Some("候选提交流程中断：超时")).is_some(),
            "候选中断也要在草稿页显示错误提示"
        );
    }

    #[test]
    fn error_hint_from_log_recognizes_candidate_and_formal_failures() {
        assert_eq!(
            error_hint_from_log(Some("候选提交失败：只能进候选区")),
            Some("候选提交失败：只能进候选区")
        );
        assert_eq!(
            error_hint_from_log(Some("转种失败：站点拒绝")),
            Some("转种失败：站点拒绝")
        );
        assert_eq!(
            error_hint_from_log(Some("转种流程中断：连不上下载器")),
            Some("转种流程中断：连不上下载器")
        );
        assert_eq!(
            error_hint_from_log(Some("快照失败：覆盖记录损坏")),
            Some("快照失败：覆盖记录损坏")
        );
        assert_eq!(error_hint_from_log(None), None);
        assert_eq!(
            error_hint_from_log(Some("候选审阅通过：字段已构造")),
            None,
            "普通日志不能当成错误提示"
        );
    }

    #[test]
    fn status_chip_labels_the_review_and_gone_states() {
        let chip = status_chip(CoverageStatus::PendingReview, 7);
        assert_eq!(chip.label, "等站点审核");
        assert_eq!(chip.count, 7);
        let chip = status_chip(CoverageStatus::ReviewPending, 4);
        assert_eq!(chip.label, "待人工核对");
        let chip = status_chip(CoverageStatus::ReviewRejected, 3);
        assert_eq!(chip.label, "审核没过");
        let chip = status_chip(CoverageStatus::GoneFromSite, 2);
        assert_eq!(chip.label, "站上已没有");
    }

    #[test]
    fn short_path_keeps_only_the_last_two_components() {
        let path = Path::new("/Users/Schal/AppData/Local/BoxSend/boxsend.json");
        assert_eq!(short_path(path), "…\\BoxSend\\boxsend.json");
    }

    #[test]
    fn status_chip_labels_active_states() {
        assert_eq!(status_chip(CoverageStatus::Seeding, 0).label, "已在做种");
        assert_eq!(status_chip(CoverageStatus::Assisted, 0).label, "已辅种");
        assert_eq!(status_chip(CoverageStatus::Reseeded, 0).label, "已转种");
    }

    #[test]
    fn status_chip_labels_in_progress_and_other_version() {
        assert_eq!(
            status_chip(CoverageStatus::Verifying, 0).label,
            "做种待确认"
        );
        assert_eq!(
            status_chip(CoverageStatus::OtherVersion, 0).label,
            "其他版本"
        );
    }

    #[test]
    fn status_chip_labels_skip_states() {
        assert_eq!(
            status_chip(CoverageStatus::SameHashSkip, 0).label,
            "同 hash 跳过"
        );
        assert_eq!(status_chip(CoverageStatus::Rejected, 0).label, "人工否决");
        assert_eq!(status_chip(CoverageStatus::Miss, 0).label, "站内没有");
    }

    #[test]
    fn status_chip_labels_source_and_failure() {
        assert_eq!(status_chip(CoverageStatus::WaitSource, 0).label, "待找源");
        assert_eq!(status_chip(CoverageStatus::Failed, 0).label, "失败");
    }

    #[test]
    fn status_chip_labels_draft_and_offer() {
        assert_eq!(
            status_chip(CoverageStatus::ReseedDraft, 0).label,
            "转种草稿"
        );
        assert_eq!(
            status_chip(CoverageStatus::PendingOffers, 0).label,
            "等走候选"
        );
        assert_eq!(
            status_chip(CoverageStatus::CandidatePending, 0).label,
            "候选待审"
        );
    }

    #[test]
    fn status_chip_labels_skipped() {
        assert_eq!(status_chip(CoverageStatus::Skipped, 0).label, "已跳过");
    }

    #[test]
    fn status_chip_keeps_review_colors_distinct() {
        let pending = status_chip(CoverageStatus::PendingReview, 0).color;
        let rejected = status_chip(CoverageStatus::ReviewRejected, 0).color;
        let gone = status_chip(CoverageStatus::GoneFromSite, 0).color;
        assert_ne!(pending, rejected);
        assert_ne!(pending, gone);
        assert_ne!(rejected, gone);
    }

    #[test]
    fn status_chip_labels_are_unique() {
        let labels: Vec<&str> = [
            CoverageStatus::Seeding,
            CoverageStatus::Assisted,
            CoverageStatus::Reseeded,
            CoverageStatus::Verifying,
            CoverageStatus::ReviewPending,
            CoverageStatus::OtherVersion,
            CoverageStatus::SameHashSkip,
            CoverageStatus::Rejected,
            CoverageStatus::Miss,
            CoverageStatus::WaitSource,
            CoverageStatus::Failed,
            CoverageStatus::ReseedDraft,
            CoverageStatus::PendingOffers,
            CoverageStatus::CandidatePending,
            CoverageStatus::PendingReview,
            CoverageStatus::ReviewRejected,
            CoverageStatus::GoneFromSite,
            CoverageStatus::Skipped,
        ]
        .iter()
        .map(|s| status_chip(*s, 0).label)
        .collect();
        let mut set = std::collections::HashSet::new();
        for label in &labels {
            assert!(!label.is_empty());
            assert!(set.insert(*label), "重复状态文案：{label}");
        }
    }
}
