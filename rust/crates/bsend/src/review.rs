//! 站点审核的回访。
//!
//! 发出去的种子，站点要先审的，发种时记成「等站点审核」（[`CoverageStatus::PendingReview`]）；
//! 页面明写不通过的记成「站点审核没过」。这里负责把它们接着往下走：
//! 再看一眼详情页——审完了，就把站点种子下回来挂进 qB（下载器里本来就有就只改结论）；
//! 没过就记原因；站上已经没有这条就记下来。回访只读详情页、下载站点种子，不上传、不发帖。
//!
//! 判定（看到什么 → 做什么）是纯函数 [`decide`]，不碰网络和文件；打站点、写格子在
//! [`recheck_reviews`] 里，两边的单测分开写。

use anyhow::{Context as _, Result};
use std::collections::{BTreeMap, HashSet};

use crate::bencode;
use crate::config::Config;
use crate::coverage::{
    note_preserving_seed_origin, now_unix, posted_here_for_cell, qb_seeding_evidence,
    verify_hash_from_entry,
};
use crate::index::{ContentIndex, CoverageStatus};
use crate::qbittorrent::QBittorrent;
use crate::reseed::{adapter_for, pull_with_data, spa};
use crate::sites::nexusphp::{
    CandidateOfferPage, NexusPhp, NoSuchTorrent, ReviewMark, TorrentPage,
};
use crate::throttle::{BudgetKind, SiteThrottle};

/// 回访范围和方式
#[derive(Debug, Clone, Default)]
pub struct ReviewCheckOptions {
    /// 连我们自己发出去的条目也回访一遍（已转种 / 校验中，或带详情页链接的“已在做种”），
    /// 找出还没记下来的“未审 / 审核不通过”。不开时只看已经记了审核结论的条目。
    pub all_posted: bool,
    /// 只看和报告：不改覆盖记录，也不往下载器里加种子
    pub dry_run: bool,
    /// 只回访这些站点（站点 id）；空 = 全部
    pub sites: Option<HashSet<String>>,
    /// 最多回访多少条
    pub limit: Option<usize>,
}

/// 回访一条的结论，给终端逐条明细和 JSON 共用。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewCheckOutcome {
    StillPending,
    StillFixed,
    StillGone,
    Clean,
    MarkedPending,
    MarkedCandidate,
    MarkedRejected,
    MarkedGone,
    Settled,
    WouldSettle,
    Error,
    NoBudget,
    Skipped,
}

impl ReviewCheckOutcome {
    pub fn label(self) -> &'static str {
        match self {
            ReviewCheckOutcome::StillPending => "仍在等审核",
            ReviewCheckOutcome::StillFixed => "已修正、仍挂旧横幅",
            ReviewCheckOutcome::StillGone => "站上已找不到",
            ReviewCheckOutcome::Clean => "页面正常，没有审核标记",
            ReviewCheckOutcome::MarkedPending => "新记下等审核",
            ReviewCheckOutcome::MarkedCandidate => "新记下候选待审",
            ReviewCheckOutcome::MarkedRejected => "新记下审核没过",
            ReviewCheckOutcome::MarkedGone => "新记下站上已找不到",
            ReviewCheckOutcome::Settled => "审核结束，已收尾",
            ReviewCheckOutcome::WouldSettle => "审完了（演练，未收尾）",
            ReviewCheckOutcome::Error => "打不开或解析失败",
            ReviewCheckOutcome::NoBudget => "没领到请求额度",
            ReviewCheckOutcome::Skipped => "跳过",
        }
    }
}

/// 回访一条后留下的明细；名称、站点和详情页链接要能直接贴给人看。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ReviewCheckItem {
    pub site: String,
    pub name: String,
    pub url: String,
    pub outcome: ReviewCheckOutcome,
    pub detail: String,
}

/// 一次回访的清点
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ReviewCheckSummary {
    /// 选出来要看的条数
    pub selected: usize,
    /// 真的打开了详情页的条数
    pub checked: usize,
    /// 仍在等审核（结论没变）
    pub still_pending: usize,
    /// 仍在“审核没过 / 站上已找不到”（结论没变）
    pub still_bad: usize,
    /// 已按旧退审原因修正、站点还挂着旧横幅（结论不动，继续等审核）
    pub still_fixed: usize,
    /// 新记下的“等站点审核”
    pub marked_pending: usize,
    /// 新记下的“候选待审”
    pub marked_candidate: usize,
    /// 新记下的“站点审核没过”
    pub marked_rejected: usize,
    /// 新记下的“站上已找不到”
    pub marked_gone: usize,
    /// 审核结束并收尾：挂回 qB，或下载器里本来就在做种、改回已转种
    pub settled: usize,
    /// 演练时看到“审完了”：正式回访才会真的改格子 / 挂回 qB 的条数
    pub would_settle: usize,
    /// 正常条目（`all_posted` 带进来的）没有审核标记，不用动
    pub clean: usize,
    /// 页面打不开（网络故障、登录失效、限流、解析不出）：不算结论，格子不动
    pub errors: usize,
    /// 站点节流没领到号，这一轮没看
    pub no_budget: usize,
    /// 逐条明细，顺序与回访顺序一致；汇总数仍按上面的字段。
    pub items: Vec<ReviewCheckItem>,
}

fn record_review_item(
    summary: &mut ReviewCheckSummary,
    site: &str,
    name: &str,
    url: &str,
    outcome: ReviewCheckOutcome,
    detail: impl Into<String>,
) {
    summary.items.push(ReviewCheckItem {
        site: site.to_string(),
        name: name.to_string(),
        url: url.to_string(),
        outcome,
        detail: detail.into(),
    });
}

/// `Action::Mark` 的结论翻译成明细标签，同时把对应汇总计数 +1。
/// 候选待审也是“新记下”，不能落到“跳过”；否则候选格子在终端和 JSON 里看不出变化。
fn mark_outcome(summary: &mut ReviewCheckSummary, status: CoverageStatus) -> ReviewCheckOutcome {
    match status {
        CoverageStatus::PendingReview => {
            summary.marked_pending += 1;
            ReviewCheckOutcome::MarkedPending
        }
        CoverageStatus::CandidatePending => {
            summary.marked_candidate += 1;
            ReviewCheckOutcome::MarkedCandidate
        }
        CoverageStatus::ReviewRejected => {
            summary.marked_rejected += 1;
            ReviewCheckOutcome::MarkedRejected
        }
        CoverageStatus::GoneFromSite => {
            summary.marked_gone += 1;
            ReviewCheckOutcome::MarkedGone
        }
        _ => ReviewCheckOutcome::Skipped,
    }
}

/// 回访一条时看到的情况
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Seen {
    /// 页面还标着等审核（站点原话）
    Pending(String),
    /// 页面还标着候选种子，候选区还没放行（站点原话）
    Candidate(String),
    /// 页面明写审核不通过（站点给的原因）
    Rejected(String),
    /// 详情页说没有这条种子（页面原话）
    Gone(String),
    /// 页面正常，没有审核标记
    Clear,
    /// 审核图标标着“通过”（藏宝阁实测 `title="通过"`）
    Approved(String),
    /// 页面打不开：不算结论
    Unreachable(String),
}

/// 看到情况后要做什么
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// 什么都不改
    Keep,
    /// 改成这个状态（备注跟着换）
    Mark(CoverageStatus),
    /// 审核结束了：确认站点种子在 qB 里做种，不在就下回来挂进去
    Settle,
}

/// 老记录没有存旧退审文案时的宽限期：青蛙会把历史退审横幅一直留在详情页，
/// 这期间看到同一条旧文案不算新的审核结论。
const REVIEW_FIX_GRACE_SECS: i64 = 24 * 3600;

/// 详情页解析出的审核标记 → 回访看到的情况。
fn seen_from_mark(mark: Option<(ReviewMark, String)>) -> Seen {
    match mark {
        Some((ReviewMark::Pending, why)) => Seen::Pending(why),
        Some((ReviewMark::Candidate, why)) => Seen::Candidate(why),
        Some((ReviewMark::Rejected, why)) => Seen::Rejected(why),
        Some((ReviewMark::Approved, why)) => Seen::Approved(why),
        None => Seen::Clear,
    }
}

/// 抓详情页/接口失败 → 回访看到的情况；只有明确的“没有这条”才算 Gone。
fn seen_from_error(error: anyhow::Error) -> Seen {
    if let Some(ns) = error.downcast_ref::<NoSuchTorrent>() {
        return Seen::Gone(ns.what.clone());
    }
    if let Some(page) = error.downcast_ref::<CandidateOfferPage>() {
        // 候选被站点拒绝是终态：回访按审核不通过落格子（published_review_rejected），
        // 不再停在候选待审；其余候选状态（待定/待审核/候选）仍是候选待审。
        if page.status.contains("拒绝") || page.status.contains("拒絕") {
            return Seen::Rejected(format!("候选被拒：状态为「{}」", page.status));
        }
        return Seen::Candidate(format!("候选详情页：状态为「{}」", page.status));
    }
    Seen::Unreachable(format!("{error:#}"))
}

/// 看到的情况 → 要做的事。纯函数。
///
/// - 打不开：一律不动（登录失效、限流都不是站点对这条种子的结论）。
/// - 页面还标着等审核 / 不通过 / 没有这条：和现有结论一样就不动，不一样就改过去。
/// - 页面正常（没有审核标记，或图标标着“通过”）：只有之前记了审核结论的才要收尾；
///   `all_posted` 带进来的正常条目不用动。
pub fn decide(current: CoverageStatus, seen: &Seen) -> Action {
    decide_after_fix(current, seen, None, None, now_unix())
}

/// 重交时记下的退审文案，和回访时站点给的文案是不是同一条旧横幅。
///
/// 站点常用 `<br>` 或 `<b>` 把一句话拆成两段：`rejected_reason` 只取标记后
/// 到下一个标签为止，可能比人工存的第一句短；青蛙的 `S**E**` 还会被标签
/// 截断。只做完全相等会把旧横幅当成新拒绝，24 小时后把格子打回 `review_rejected`。
/// 这里允许一方是另一方的前缀，但要求至少 4 个字，避免“审核不通过”这种
/// 泛化短句把所有新原因都吞掉；中文原因常见 5–7 个字（“未选择分集标签”），
/// 门槛不能再按 8 个字卡。
fn same_rejection_reason(why: &str, old: &str) -> bool {
    let why = normalize_rejection_reason(why);
    let old = normalize_rejection_reason(old);
    if why.chars().count() < 4 || old.chars().count() < 4 {
        return false;
    }
    why == old || why.starts_with(old) || old.starts_with(why)
}

/// 做种核验看到“审核没过”时，判断它是不是改完重交之前留下的旧横幅。
///
/// 做种核验和审核回访是两条路：详情页在改完后还会挂旧横幅，做种核验若不
/// 看 `review_fixed_*` 就直接写 `review_rejected`，会把刚改完的格子打回去，
/// 还会清掉重交凭据。只有当前明确是“等审核”、确实记了重交时间，且横幅
/// 文案就是旧原因时，才按旧横幅放过；换了新原因仍交给审核结论处理。
fn stale_rejection_banner(
    current: CoverageStatus,
    why: &str,
    review_fixed_at: Option<i64>,
    review_fixed_reason: Option<&str>,
) -> bool {
    current == CoverageStatus::PendingReview
        && review_fixed_at.is_some()
        && review_fixed_reason.is_some_and(|old| same_rejection_reason(why, old))
}

/// 去掉站点在退审原因前加的固定前缀，只留原因正文。
///
/// 页面可能是 `审核不通过，原因：标题…`，`rejected_reason` 会把标记后的
/// `，原因：` 一起带出来；人工存的第一句通常只有 `标题…`。两边先按同一
/// 口径剥掉固定前缀，再比较前缀关系。
fn normalize_rejection_reason(reason: &str) -> &str {
    let mut s = reason.trim();
    // 站点会一层层套前缀：`审核不通过，原因：【LongPT种子自动审核】：
    // 审核不通过，原因：【错误】：标签错误：…`。每轮剥掉一层固定前缀或
    // `【站点/分类】：` 标签，直到不再变化，才能和人工存的原因正文对上。
    loop {
        let before = s;
        for mark in ["审核不通过", "未通过审核", "审核未通过", "审核没过"] {
            if let Some(rest) = s.strip_prefix(mark) {
                s = rest.trim();
            }
        }
        for mark in [
            "，原因：",
            ",原因:",
            "，原因:",
            "原因：",
            "原因:",
            "：",
            ":",
        ] {
            if let Some(rest) = s.strip_prefix(mark) {
                s = rest.trim();
            }
        }
        if let Some(rest) = s.strip_prefix('【') {
            if let Some(end) = rest.find('】') {
                let after = &rest[end + '】'.len_utf8()..];
                if let Some(after) = after.strip_prefix('：').or_else(|| after.strip_prefix(':')) {
                    s = after.trim();
                }
            }
        }
        s = s.trim_start_matches(['，', ',', '。', ' ', '\t']);
        if s == before {
            break;
        }
    }
    s
}

/// 带“人工改完重交”凭据的决策。只看状态时用 [`decide`]；
/// 真回访要把格子里的 `review_fixed_at` / `review_fixed_reason` 传进来。
fn decide_after_fix(
    current: CoverageStatus,
    seen: &Seen,
    review_fixed_at: Option<i64>,
    review_fixed_reason: Option<&str>,
    now: i64,
) -> Action {
    match seen {
        Seen::Unreachable(_) => Action::Keep,
        Seen::Gone(_) => {
            if current == CoverageStatus::GoneFromSite {
                Action::Keep
            } else {
                Action::Mark(CoverageStatus::GoneFromSite)
            }
        }
        Seen::Candidate(_) => {
            if current == CoverageStatus::CandidatePending {
                Action::Keep
            } else {
                Action::Mark(CoverageStatus::CandidatePending)
            }
        }
        Seen::Pending(_) => {
            if current == CoverageStatus::PendingReview {
                Action::Keep
            } else {
                Action::Mark(CoverageStatus::PendingReview)
            }
        }
        Seen::Rejected(_) => {
            // 刚改完重交的种子，详情页还挂着改之前那条退审横幅：
            // 文案和重交时记下的一样，就当成旧横幅，留在「等审核」。
            // 站点换了新退审原因（文案不同）仍然要打回。
            let same_old_reason = match (seen, review_fixed_reason) {
                (Seen::Rejected(why), Some(old)) => same_rejection_reason(why, old),
                _ => false,
            };
            // 老记录没有存旧文案时，退回按时间宽限判断。
            let within_fix_grace = review_fixed_reason.is_none()
                && review_fixed_at
                    .is_some_and(|fixed| now.saturating_sub(fixed) < REVIEW_FIX_GRACE_SECS);
            let fixed_pending = matches!(
                current,
                CoverageStatus::PendingReview | CoverageStatus::ReviewRejected
            ) && review_fixed_at.is_some()
                && (same_old_reason || within_fix_grace);
            if fixed_pending {
                if current == CoverageStatus::PendingReview {
                    Action::Keep
                } else {
                    // 上一轮回访可能先把格子打成了“审核没过”，之后人工才改完重交。
                    // 旧横幅还是同一条时要能把格子拉回“等审核”，否则会永远卡在没过。
                    Action::Mark(CoverageStatus::PendingReview)
                }
            } else if current == CoverageStatus::ReviewRejected {
                Action::Keep
            } else {
                Action::Mark(CoverageStatus::ReviewRejected)
            }
        }
        Seen::Clear | Seen::Approved(_) => {
            if current.is_review_related() {
                Action::Settle
            } else {
                Action::Keep
            }
        }
    }
}

/// 这条种子在下载器里已经在做种（已转种 / 已辅种 / 已在做种 / 校验中）
fn seeding_before(status: CoverageStatus) -> bool {
    matches!(
        status,
        CoverageStatus::Reseeded
            | CoverageStatus::Assisted
            | CoverageStatus::Seeding
            | CoverageStatus::Verifying
    )
}

/// 这是我们自己发出去、并且已经挂回下载器的条目（`all_posted` 只带这些）：
/// 已转种 / 校验中，或者带详情页链接的“已在做种”（手工挂回、补挂的旧条目会落成这样）。
/// 不带链接的“已在做种”是扫描按下载器 tracker 写的——那是站上别人的种子，成千上万条，
/// 而且别人种子的审核结论和我们没关系。
fn posted_by_us(status: CoverageStatus, has_url: bool) -> bool {
    match status {
        CoverageStatus::Reseeded | CoverageStatus::Verifying => true,
        CoverageStatus::Seeding => has_url,
        _ => false,
    }
}

/// 这条格子要不要回访。纯函数。
/// - 记了审核结论的（等审核 / 没过 / 站上没有）：一定看，它们靠回访收尾；没有详情页链接的看不了。
/// - `all_posted` 才带上我们自己发出去的。
pub fn should_visit(status: CoverageStatus, has_url: bool, opts: &ReviewCheckOptions) -> bool {
    has_url && (status.is_review_related() || (opts.all_posted && posted_by_us(status, has_url)))
}

/// 改结论时写进格子的备注。纯函数。
pub fn note_for(current: CoverageStatus, seen: &Seen) -> String {
    // 审核结论变了，但做种没停：备注里说清楚
    let seeding = if seeding_before(current) {
        "；种子此前已挂回 qB，仍在做种"
    } else {
        ""
    };
    match seen {
        Seen::Pending(why) => {
            format!("站上已发布，等站点审核（回访：站点页面还标着“{why}”）{seeding}")
        }
        Seen::Candidate(why) => {
            format!("候选已提交，等站点审核（回访：站点页面还标着“{why}”）{seeding}")
        }
        Seen::Rejected(why) => format!(
            "站点审核没过（回访：{why}）{seeding}；改简介或种子后在站上处理，程序不重发"
        ),
        Seen::Gone(what) => format!(
            "站上已找不到这条种子（回访：{what}）；下载器里那条种子还挂着该站 tracker，由人决定删不删"
        ),
        _ => String::new(),
    }
}

/// 改一条格子的结论（不落盘；调用方最后统一保存）
fn mark_cell(
    index: &mut ContentIndex,
    key: &str,
    site: &str,
    status: CoverageStatus,
    note: &str,
) -> bool {
    let Some(entry) = index.contents.get_mut(key) else {
        return false;
    };
    let Some(cell) = entry.coverage.get_mut(site) else {
        return false;
    };
    let note = note_preserving_seed_origin(cell, note);
    let now = now_unix();
    cell.status = status;
    cell.at = now;
    cell.last_review_check = Some(now);
    cell.note = Some(note);
    // 新的审核结论落地后，旧的“已改完重交”凭据就作废了。
    if status != CoverageStatus::PendingReview {
        cell.review_fixed_at = None;
        cell.review_fixed_reason = None;
    }
    // 审核结论变化不改目标种 hash：后面还要靠它在 qB 里找回这条做种副本。
    true
}

/// 回访完一条就记下时间；结论没变也要记，`--limit` 才能分批轮转。
fn touch_review_check(index: &mut ContentIndex, key: &str, site: &str, now: i64) -> bool {
    let Some(entry) = index.contents.get_mut(key) else {
        return false;
    };
    let Some(cell) = entry.coverage.get_mut(site) else {
        return false;
    };
    cell.last_review_check = Some(now);
    true
}

/// 审核结束后的收尾结果
#[derive(Debug, Clone, PartialEq, Eq)]
enum SettleKind {
    /// 站点种子下回来挂进了 qB（后面是写进格子的状态）
    Pulled(CoverageStatus),
    /// 下载器里本来就有这条站点种子（后面是写进格子的状态）
    Already(CoverageStatus),
    /// 演练：下载器里没有，正式回访才会挂回
    WouldPull,
}

/// 审核结束了：确认站点种子在 qB 里做种，不在就下回来挂进去。
#[allow(clippy::too_many_arguments)] // 内部管道：挂回需要的全部共享件
fn settle(
    cfg: &Config,
    qb: &QBittorrent,
    tgt: &NexusPhp,
    throttle: &SiteThrottle,
    key: &str,
    site: &str,
    url: &str,
    page: &TorrentPage,
    index: &mut ContentIndex,
    dry_run: bool,
    log: &mut dyn FnMut(&str),
) -> Result<SettleKind> {
    crate::lock::ensure_config_lock_owned(cfg)?;
    // 下载站点种子也是一次站点请求：照该站的间隔排队、占一份额度
    if !throttle.acquire(site, BudgetKind::Search) {
        anyhow::bail!("这一轮没领到请求额度，站点种子没下载，下次再看");
    }
    let tdata = tgt.download_torrent(page, url)?;
    let hash = bencode::info_hash_v1(&tdata)
        .context("站点种子缺少 v1 info hash，没法确认下载器里有没有它")?;
    let in_qb = qb
        .torrent_progress(&hash)
        .with_context(|| format!("查下载器里有没有站点种子 {hash} 失败"))?;
    let Some((progress, state)) = in_qb else {
        if dry_run {
            log(&format!(
                "审核结束·{site}：站点种子下载器里还没有，正式回访时会下回来挂进 qB"
            ));
            return Ok(SettleKind::WouldPull);
        }
        let (status, _) = pull_with_data(
            cfg,
            qb,
            site,
            url,
            Some(key),
            &tdata,
            None,
            false,
            index,
            log,
        )?;
        log(&format!(
            "审核结束·{site}：站点种子已下回来挂进 qB（{}）",
            status.label()
        ));
        return Ok(SettleKind::Pulled(status));
    };
    // 审核结束不等于做种确认。qB 层和站点同伴表两层证据缺一不可，
    // 避免旧种子仅凭 progress+tracker 在审核回访里被直接写成已转种。
    let (qb_confirmed, qb_note) = match qb.tracker_info(&hash) {
        Ok(infos) => qb_seeding_evidence(progress, &state, &infos, &tgt.announce_hosts),
        Err(error) => (false, format!("tracker 状态读不到：{error}")),
    };
    let (status, what) = if !qb_confirmed {
        (CoverageStatus::Verifying, qb_note)
    } else if page.current_uid.is_none() && page.current_name.is_none() {
        (
            CoverageStatus::Verifying,
            "页面上认不出当前账号，无法核对同伴表".into(),
        )
    } else if !throttle.acquire(site, BudgetKind::Search) {
        anyhow::bail!("这一轮没领到请求额度，站点同伴表没核对，下次再看");
    } else {
        match tgt.fetch_peerlist(url, page) {
            Ok(peers) if peers.self_seeding => (
                CoverageStatus::Reseeded,
                "qB 做种条件满足，站点同伴表也看到当前账号".into(),
            ),
            Ok(_) => (
                CoverageStatus::Verifying,
                "qB 做种条件满足，但站点同伴表没看到当前账号".into(),
            ),
            Err(error) => (
                CoverageStatus::Verifying,
                format!("qB 做种条件满足，但站点同伴表打不开（{error:#}）"),
            ),
        }
    };
    log(&format!(
        "审核结束·{site}：这条站点种子下载器里本来就有，{what}"
    ));
    if !dry_run {
        if let Some(entry) = index.contents.get_mut(key) {
            if let Some(cell) = entry.coverage.get_mut(site) {
                let note = note_preserving_seed_origin(
                    cell,
                    &format!(
                        "站点审核已结束（页面不再有审核标记）；这条站点种子下载器里本来就有，{what}"
                    ),
                );
                let now = now_unix();
                cell.status = status;
                cell.at = now;
                cell.last_review_check = Some(now);
                // 目标种 hash 后面每轮做种核验都要用，不能因为结论变成“已转种”就丢掉。
                cell.verify_hash = Some(hash.clone());
                cell.note = Some(note);
            }
        }
    }
    Ok(SettleKind::Already(status))
}

/// 回访一轮最多看多少条：不填默认 20，防止一次把所有待审格子跑完。
fn review_limit(opts: &ReviewCheckOptions) -> usize {
    opts.limit.unwrap_or(20)
}

/// 回访一遍：逐条打开详情页，按 [`decide`] 改结论或收尾。返回清点结果。
///
/// 每条最多两次站点请求（详情页、站点种子；节流按每站间隔排队），不上传、不发帖。
/// 演练（`dry_run`）照样打开详情页、下载站点种子来看结论，但不改覆盖记录、不往下载器里加东西。
pub fn recheck_reviews(
    cfg: &Config,
    qb: &QBittorrent,
    index: &mut ContentIndex,
    opts: &ReviewCheckOptions,
    log: &mut dyn FnMut(&str),
) -> Result<ReviewCheckSummary> {
    index.ensure_loaded()?;
    crate::lock::ensure_config_lock_owned(cfg)?;
    let mut summary = ReviewCheckSummary::default();

    // 选条目：已记审核结论的都看；all_posted 再带上正常做种/已转种的已发布条目。
    // 没有详情页链接的没法回访，跳过。
    let mut items: Vec<(String, String, String, CoverageStatus, Option<i64>, i64)> = Vec::new();
    for (key, entry) in &index.contents {
        for (site, cell) in &entry.coverage {
            let url = cell.url.as_deref().filter(|u| !u.is_empty());
            if !should_visit(cell.status, url.is_some(), opts) {
                continue;
            }
            let Some(url) = url else {
                continue;
            };
            if let Some(sites) = &opts.sites {
                if !sites.contains(site) {
                    continue;
                }
            }
            items.push((
                key.clone(),
                site.clone(),
                url.to_string(),
                cell.status,
                // 待审/退审/站上已无这类格子优先用审核回访时间；旧记录没有
                // `last_review_check` 时退回 `last_seed_check`（修复前写的是同一个字段）。
                // 和 doctor 的“下一批回访”共用 `review_check_time`，两边排序不会分叉。
                cell.review_check_time(),
                cell.at,
            ));
        }
    }
    // 最久没回访过的排前面：`--limit` 分批时才能轮到后面的条目，不会每轮都看同一批。
    // 同一时间下等审核的优先，其余按结论时间和内容键稳定排序。
    items.sort_by_key(|(key, site, _, status, checked, at)| {
        let rank = match status {
            CoverageStatus::PendingReview => 0,
            s if s.is_review_related() => 1,
            _ => 2,
        };
        (checked.unwrap_or(0), rank, *at, key.clone(), site.clone())
    });
    items.truncate(review_limit(opts));
    summary.selected = items.len();
    if items.is_empty() {
        return Ok(summary);
    }

    // 回访自己一份节流：每站间隔照配置走，预算按这次要看的条数给足（每条最多 2 次请求）
    let throttle = SiteThrottle::from_coverage(&cfg.coverage).with_state_path(
        cfg.coverage_state_path()
            .with_file_name("throttle-state.json"),
    );
    throttle.add_budget(BudgetKind::Search, items.len() as i32 * 2 + 8);
    let known: HashSet<&str> = cfg.sites.iter().map(|s| s.id.as_str()).collect();
    let mut dirty = false;

    for (key, site, url, current, _, _) in items {
        let name = index
            .contents
            .get(&key)
            .map(|e| e.name.clone())
            .unwrap_or_default();
        if !known.contains(site.as_str()) {
            log(&format!("跳过 {site}：配置里没有这个站点（{name}）"));
            summary.errors += 1;
            record_review_item(
                &mut summary,
                &site,
                &name,
                &url,
                ReviewCheckOutcome::Error,
                "配置里没有这个站点，无法回访",
            );
            if !opts.dry_run {
                dirty |= touch_review_check(index, &key, &site, now_unix());
            }
            continue;
        }
        let tgt = match adapter_for(cfg, &site) {
            Ok(t) => t,
            Err(e) => {
                log(&format!("跳过 {site}：站点用不了（{e:#}）"));
                summary.errors += 1;
                record_review_item(
                    &mut summary,
                    &site,
                    &name,
                    &url,
                    ReviewCheckOutcome::Error,
                    format!("站点用不了：{e:#}"),
                );
                if !opts.dry_run {
                    dirty |= touch_review_check(index, &key, &site, now_unix());
                }
                continue;
            }
        };
        tgt.log_proxy(log);
        crate::lock::ensure_config_lock_owned(cfg)?;
        if !throttle.acquire(&site, BudgetKind::Search) {
            log(&format!("{site}：这一轮没领到请求额度，下次再看（{name}）"));
            summary.no_budget += 1;
            record_review_item(
                &mut summary,
                &site,
                &name,
                &url,
                ReviewCheckOutcome::NoBudget,
                "这一轮没领到请求额度，下次再看",
            );
            continue;
        }
        // SPA 站点（肉丝）的详情页是前端壳，HTML 里没有审核标记；审核状态
        // 只能从接口 `state` 读，审核通过后的下载也走 `/api/v1/.../download`。
        let spa_target = cfg
            .site_conf(&site)
            .and_then(|site| site.api_key_style.as_deref())
            == Some("peergo");
        let mut page_for_settle: Option<TorrentPage> = None;
        summary.checked += 1;
        let seen = if spa_target {
            match spa::review_mark(cfg, &site, &url) {
                Ok(mark) => seen_from_mark(mark),
                Err(e) => seen_from_error(e),
            }
        } else {
            match tgt.fetch_torrent_page_marked(&url) {
                Ok((page, mark)) => {
                    page_for_settle = Some(page);
                    seen_from_mark(mark)
                }
                Err(e) => seen_from_error(e),
            }
        };
        let (review_fixed_at, review_fixed_reason) = index
            .contents
            .get(&key)
            .and_then(|entry| entry.coverage.get(&site))
            .map(|cell| (cell.review_fixed_at, cell.review_fixed_reason.clone()))
            .unwrap_or((None, None));
        match decide_after_fix(
            current,
            &seen,
            review_fixed_at,
            review_fixed_reason.as_deref(),
            now_unix(),
        ) {
            Action::Keep => match &seen {
                Seen::Pending(msg) => {
                    summary.still_pending += 1;
                    record_review_item(
                        &mut summary,
                        &site,
                        &name,
                        &url,
                        ReviewCheckOutcome::StillPending,
                        msg.clone(),
                    );
                }
                Seen::Candidate(msg) => {
                    summary.still_pending += 1;
                    record_review_item(
                        &mut summary,
                        &site,
                        &name,
                        &url,
                        ReviewCheckOutcome::StillPending,
                        msg.clone(),
                    );
                }
                Seen::Rejected(msg) => {
                    summary.still_fixed += 1;
                    record_review_item(
                        &mut summary,
                        &site,
                        &name,
                        &url,
                        ReviewCheckOutcome::StillFixed,
                        msg.clone(),
                    );
                }
                Seen::Gone(msg) => {
                    summary.still_bad += 1;
                    record_review_item(
                        &mut summary,
                        &site,
                        &name,
                        &url,
                        ReviewCheckOutcome::StillGone,
                        msg.clone(),
                    );
                }
                Seen::Clear => {
                    summary.clean += 1;
                    record_review_item(
                        &mut summary,
                        &site,
                        &name,
                        &url,
                        ReviewCheckOutcome::Clean,
                        "页面正常，没有审核标记",
                    );
                }
                Seen::Approved(msg) => {
                    summary.clean += 1;
                    record_review_item(
                        &mut summary,
                        &site,
                        &name,
                        &url,
                        ReviewCheckOutcome::Clean,
                        format!("审核标记：{msg}"),
                    );
                }
                Seen::Unreachable(e) => {
                    log(&format!(
                        "打不开详情页，不算结论，格子不动（{name} → {site}）：{e}"
                    ));
                    summary.errors += 1;
                    record_review_item(
                        &mut summary,
                        &site,
                        &name,
                        &url,
                        ReviewCheckOutcome::Error,
                        e.clone(),
                    );
                }
            },
            Action::Mark(status) => {
                let note = note_for(current, &seen);
                log(&format!("{}（{name} → {site}）：{}", status.label(), note));
                let outcome = mark_outcome(&mut summary, status);
                record_review_item(&mut summary, &site, &name, &url, outcome, note.clone());
                if !opts.dry_run && mark_cell(index, &key, &site, status, &note) {
                    dirty = true;
                }
            }
            Action::Settle => {
                if spa_target {
                    if opts.dry_run {
                        summary.would_settle += 1;
                        record_review_item(
                            &mut summary,
                            &site,
                            &name,
                            &url,
                            ReviewCheckOutcome::WouldSettle,
                            "演练：审完了，正式回访才挂回 qB",
                        );
                        continue;
                    }
                    if !throttle.acquire(&site, BudgetKind::Search) {
                        log(&format!(
                            "{site}：审核已通过，但这一轮没领到下载额度，下次再挂回（{name}）"
                        ));
                        summary.no_budget += 1;
                        record_review_item(
                            &mut summary,
                            &site,
                            &name,
                            &url,
                            ReviewCheckOutcome::NoBudget,
                            "审核已通过，但这一轮没领到下载额度，下次再挂回",
                        );
                        continue;
                    }
                    let tdata = match spa::download_for_detail(cfg, &site, &url) {
                        Ok(data) => data,
                        Err(e) => {
                            log(&format!(
                                "审核已通过，但站点种子下载失败，格子先不动（{name} → {site}）：{e:#}"
                            ));
                            summary.errors += 1;
                            record_review_item(
                                &mut summary,
                                &site,
                                &name,
                                &url,
                                ReviewCheckOutcome::Error,
                                format!("审核已通过，但站点种子下载失败：{e:#}"),
                            );
                            continue;
                        }
                    };
                    match pull_with_data(
                        cfg,
                        qb,
                        &site,
                        &url,
                        Some(&key),
                        &tdata,
                        None,
                        false,
                        index,
                        log,
                    ) {
                        Ok((status, note)) => {
                            log(&format!(
                                "审核已通过，站点种子已挂回 qB（{}：{note}）",
                                status.label()
                            ));
                            summary.settled += 1;
                            record_review_item(
                                &mut summary,
                                &site,
                                &name,
                                &url,
                                ReviewCheckOutcome::Settled,
                                format!(
                                    "审核已通过，站点种子已挂回 qB（{}：{note}）",
                                    status.label()
                                ),
                            );
                            dirty = true;
                        }
                        Err(e) => {
                            log(&format!(
                                "审核已通过，但挂回 qB 失败，格子先不动（{name} → {site}）：{e:#}"
                            ));
                            summary.errors += 1;
                            record_review_item(
                                &mut summary,
                                &site,
                                &name,
                                &url,
                                ReviewCheckOutcome::Error,
                                format!("审核已通过，但挂回 qB 失败：{e:#}"),
                            );
                        }
                    }
                    continue;
                }
                let Some(page) = page_for_settle.as_ref() else {
                    summary.errors += 1;
                    record_review_item(
                        &mut summary,
                        &site,
                        &name,
                        &url,
                        ReviewCheckOutcome::Error,
                        "审核已结束，但没留下详情页，无法确认站点种子",
                    );
                    if !opts.dry_run {
                        dirty |= touch_review_check(index, &key, &site, now_unix());
                    }
                    continue;
                };
                match settle(
                    cfg,
                    qb,
                    &tgt,
                    &throttle,
                    &key,
                    &site,
                    &url,
                    page,
                    index,
                    opts.dry_run,
                    log,
                ) {
                    Ok(SettleKind::WouldPull) => {
                        summary.would_settle += 1;
                        record_review_item(
                            &mut summary,
                            &site,
                            &name,
                            &url,
                            ReviewCheckOutcome::WouldSettle,
                            "演练：审完了，正式回访才挂回 qB",
                        );
                    }
                    Ok(SettleKind::Pulled(_)) => {
                        summary.settled += 1;
                        record_review_item(
                            &mut summary,
                            &site,
                            &name,
                            &url,
                            ReviewCheckOutcome::Settled,
                            "审核结束，站点种子已挂回 qB",
                        );
                        dirty = true;
                    }
                    Ok(SettleKind::Already(_)) => {
                        summary.settled += 1;
                        record_review_item(
                            &mut summary,
                            &site,
                            &name,
                            &url,
                            ReviewCheckOutcome::Settled,
                            "审核结束，下载器里本来就在做种",
                        );
                        dirty |= !opts.dry_run;
                    }
                    Err(e) => {
                        log(&format!(
                            "审核结束了，但没能确认下载器里的做种情况，格子先不动（{name} → {site}）：{e:#}"
                        ));
                        summary.errors += 1;
                        record_review_item(
                            &mut summary,
                            &site,
                            &name,
                            &url,
                            ReviewCheckOutcome::Error,
                            format!("审核结束，但没能确认下载器里的做种情况：{e:#}"),
                        );
                    }
                }
            }
        }
        if !opts.dry_run {
            dirty |= touch_review_check(index, &key, &site, now_unix());
        }
    }
    if dirty {
        index.save()?;
    }
    Ok(summary)
}

/// 发布后做种核验的范围和方式
#[derive(Debug, Clone, Default)]
pub struct SeedingCheckOptions {
    /// 只看和报告：不改覆盖记录
    pub dry_run: bool,
    /// 只核这些站点（站点 id）；空 = 全部
    pub sites: Option<HashSet<String>>,
    /// 最多核多少条；0 = 这轮不核
    pub limit: Option<usize>,
    /// 只核名称含这段文字的格子（空 = 不筛）
    pub content_filter: Option<String>,
}

/// 做种核验一条的结论。`--json` 写 snake_case，终端写中文标签。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SeedingCheckOutcome {
    /// 站点同伴表看到当前账号在做种
    Confirmed,
    /// 还在等：校验没完成、tracker 没回包、同伴表没看到自己或打不开
    Pending,
    /// 站点详情页已经没有这条种子
    Gone,
    /// 下载器里找不到挂回种子，或挂回种子已不在
    Missing,
    /// 页面 / tracker / 同伴表打不开，没法定论
    Error,
    /// 站点节流没领到号，这一轮没看
    NoBudget,
    /// 缺详情 URL 也没法按 hash 找回，只能人工补记录
    NeedsManual,
}

impl SeedingCheckOutcome {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Confirmed => "已确认做种",
            Self::Pending => "做种待确认",
            Self::Gone => "站上已找不到",
            Self::Missing => "下载器里找不到",
            Self::Error => "打不开没结论",
            Self::NoBudget => "没领到额度",
            Self::NeedsManual => "需人工补记录",
        }
    }
}

/// 做种核验的逐条明细，顺序与核验顺序一致；汇总数仍看上面的字段。
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SeedingCheckItem {
    pub site: String,
    pub name: String,
    pub url: String,
    pub outcome: SeedingCheckOutcome,
    pub detail: String,
}

/// 一次做种核验的清点
#[derive(Debug, Default, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SeedingCheckSummary {
    /// 选出来要核的条数
    pub selected: usize,
    /// 真的查过下载器 / 详情页的条数
    pub checked: usize,
    /// 站点同伴表看到当前账号在做种，已确认
    pub confirmed: usize,
    /// 还留在“校验中”（tracker 没回包、同伴表没看到自己、本地还在校验）
    pub pending: usize,
    /// 站点详情页已经没有这条种子
    pub gone: usize,
    /// 下载器里找不到挂回种子，或挂回种子已不在
    pub missing: usize,
    /// 页面 / tracker / 同伴表打不开，没法定论
    pub errors: usize,
    /// 站点节流没领到号，这一轮没看
    pub no_budget: usize,
    /// 校验中但既没详情 URL 也没 verify_hash，发不了请求，只能人工补记录
    pub needs_manual: usize,
    /// 逐条明细，顺序与核验顺序一致。
    pub items: Vec<SeedingCheckItem>,
}

fn record_seeding_item(
    summary: &mut SeedingCheckSummary,
    site: &str,
    name: &str,
    url: Option<&str>,
    outcome: SeedingCheckOutcome,
    detail: impl Into<String>,
) {
    summary.items.push(SeedingCheckItem {
        site: site.to_string(),
        name: name.to_string(),
        url: url.unwrap_or_default().to_string(),
        outcome,
        detail: detail.into(),
    });
}

/// 这条格子要不要做发布后做种核验：只看自己发出去并挂回过的种子。
/// `Seeding` 是扫描按下载器 tracker 写的（可能成千上万条），不在这条路上碰。
pub fn should_check_seeding(status: CoverageStatus) -> bool {
    matches!(
        status,
        CoverageStatus::Reseeded | CoverageStatus::Assisted | CoverageStatus::Verifying
    )
}

/// `Seeding` 通常是扫描按下载器 tracker 写的，量很大，不走逐条站点核验；
/// 但人工 `pull` 的同 hash 格子会留下 `verify_hash`，这种要补一次站点同伴表确认。
fn should_check_seeding_cell(status: CoverageStatus, verify_hash: Option<&str>) -> bool {
    should_check_seeding(status)
        || (status == CoverageStatus::Seeding && verify_hash.is_some_and(|hash| !hash.is_empty()))
}

/// 做种核验筛选的三种去向：有详情 URL 直接查；校验中或人工 pull 的 Seeding
/// 只有 hash 的走找回；其余该查却没有 URL 的（Reseeded/Assisted 缺 URL、
/// Verifying 缺 hash）都报“需人工补记录”，不能静默丢掉。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SeedingCandidateKind {
    CheckUrl,
    Recover,
    NeedsManual,
}

fn seeding_candidate_kind(
    status: CoverageStatus,
    url: Option<&str>,
    verify_hash: Option<&str>,
) -> Option<SeedingCandidateKind> {
    if !should_check_seeding_cell(status, verify_hash) {
        return None;
    }
    if url.is_some_and(|url| !url.is_empty()) {
        return Some(SeedingCandidateKind::CheckUrl);
    }
    if matches!(status, CoverageStatus::Verifying | CoverageStatus::Seeding)
        && verify_hash.is_some_and(|hash| !hash.is_empty())
    {
        return Some(SeedingCandidateKind::Recover);
    }
    Some(SeedingCandidateKind::NeedsManual)
}

/// 同伴表结论同时写作种和下载数：只写“0 个做种者”会把“1 个下载者、0 个做种者”
/// 误读成整个同伴表为空，排查 rousi 这类只列下载者的接口时看不出区别。
fn peer_swarm_note(seeders: Option<usize>, leechers: Option<usize>) -> String {
    format!(
        "做种 {} / 下载 {}",
        seeders.unwrap_or(0),
        leechers.unwrap_or(0)
    )
}

/// 这些状态记录的是站点审核/站上是否存在，不是本地做种阶段。
/// 做种核验可以补 note，但不能把「等审核」「候选待审」「审核没过」「站上已找不到」
/// 改成「已转种/做种待确认」，否则回访就看不到审核标记了。
fn keeps_site_review_status(status: CoverageStatus) -> bool {
    matches!(
        status,
        CoverageStatus::PendingReview
            | CoverageStatus::CandidatePending
            | CoverageStatus::ReviewRejected
            | CoverageStatus::GoneFromSite
    )
}

/// 已确认做种时回到哪个状态：跨站补挂回「已辅种」，其余（新发种、校验中）回「已转种」；
/// 站点审核状态原样保留。
fn confirmed_status(current: CoverageStatus, posted_here: bool) -> CoverageStatus {
    if keeps_site_review_status(current) {
        current
    } else if current == CoverageStatus::Assisted || !posted_here {
        CoverageStatus::Assisted
    } else {
        CoverageStatus::Reseeded
    }
}

/// 同伴表本轮没看到自己时，已经确认过的做种状态不能被打回“做种待确认”；
/// 站点审核状态也不能被打回；只有本来就在校验中的才继续留在 `Verifying`。
fn unconfirmed_status(current: CoverageStatus) -> CoverageStatus {
    if keeps_site_review_status(current) {
        return current;
    }
    match current {
        CoverageStatus::Reseeded | CoverageStatus::Assisted => current,
        _ => CoverageStatus::Verifying,
    }
}

/// 写一条做种核验结论。状态没变时不改 `at`（`at` 是结论时间），只更新
/// `last_seed_check`，让下一轮按最久没看过的顺序轮转。
fn write_seed_cell(
    index: &mut ContentIndex,
    key: &str,
    site: &str,
    status: CoverageStatus,
    note: &str,
    verify_hash: Option<&str>,
    now: i64,
) -> bool {
    let Some(entry) = index.contents.get_mut(key) else {
        return false;
    };
    let Some(cell) = entry.coverage.get_mut(site) else {
        return false;
    };
    let note = note_preserving_seed_origin(cell, note);
    if cell.status != status {
        cell.at = now;
    }
    cell.status = status;
    cell.note = Some(note);
    cell.verify_hash = verify_hash.map(|s| s.to_string());
    cell.last_seed_check = Some(now);
    true
}

/// 只推进做种核验的轮转时间，不改状态、备注和结论时间。
/// 详情页 500、找回失败这类“这次没验出结论”的情况也要记一次尝试，
/// 否则这些格子会一直停在最旧位置，每轮都先占请求额度。
fn touch_seed_check(index: &mut ContentIndex, key: &str, site: &str, now: i64) -> bool {
    let Some(cell) = index
        .contents
        .get_mut(key)
        .and_then(|entry| entry.coverage.get_mut(site))
    else {
        return false;
    };
    cell.last_seed_check = Some(now);
    true
}

type RecoveredSeedingPage = (String, TorrentPage, Option<(ReviewMark, String)>);
type SeedingCandidate = (
    String,
    String,
    Option<String>,
    CoverageStatus,
    Option<i64>,
    i64,
);

/// 对账只留下 tracker host 和 verify_hash 时，按名称+大小找回详情页，
/// 并下载站点种子精确核对 info hash。名称命中本身不够，不能把其他版本 URL 写进账本。
fn recover_seeding_url(
    tgt: &NexusPhp,
    name: &str,
    total_size: i64,
    expected_hash: &str,
    throttle: &SiteThrottle,
) -> Result<Option<RecoveredSeedingPage>> {
    let mut gate = || throttle.acquire(&tgt.site_id, BudgetKind::Search);
    let hit = match tgt.search_sized(name, "", false, "", Some(total_size), &mut gate)? {
        crate::sites::nexusphp::SearchOutcome::Hit(hit) => hit,
        crate::sites::nexusphp::SearchOutcome::Miss
        | crate::sites::nexusphp::SearchOutcome::BudgetExhausted => return Ok(None),
    };
    if !throttle.acquire(&tgt.site_id, BudgetKind::Search) {
        return Ok(None);
    }
    let (page, review) = tgt.fetch_torrent_page_marked(&hit.detail_url)?;
    if !throttle.acquire(&tgt.site_id, BudgetKind::Search) {
        return Ok(None);
    }
    let data = tgt.download_torrent(&page, &hit.detail_url)?;
    if bencode::info_hash_v1(&data).as_deref() != Some(expected_hash) {
        return Ok(None);
    }
    Ok(Some((hit.detail_url, page, review)))
}

fn gone_note_from_recovery(error: &anyhow::Error) -> Option<String> {
    error.downcast_ref::<NoSuchTorrent>().map(|_| {
        format!("站上已找不到这条种子（做种核验找回：{error}）；qB 里的残留由人决定删不删")
    })
}

fn write_seed_url(index: &mut ContentIndex, key: &str, site: &str, url: &str) -> bool {
    let Some(entry) = index.contents.get_mut(key) else {
        return false;
    };
    let Some(cell) = entry.coverage.get_mut(site) else {
        return false;
    };
    cell.url = Some(url.to_string());
    true
}

/// 回访一遍：逐条核对“已转种 / 已辅种 / 校验中”的种子，看看现在还在不在做种。
///
/// 证据顺序：先看 qB 里那条挂回种子的 progress、活动上传态、唯一目标站 tracker
/// 和 `status=2`；qB 证据不足时直接留在“校验中”，不再用异站回包或同伴表代替。
/// qB 条件满足后再打开站点详情页和 `viewpeerlist.php`，只有同伴表看到当前账号
/// 才能确认。同伴表打不开、认不出当前账号、或只看到别人，都不能写成已做种。
fn collect_seeding_candidates(
    index: &ContentIndex,
    sites: Option<&HashSet<String>>,
    known: &HashSet<&str>,
    content_filter: Option<&str>,
    log: &mut dyn FnMut(&str),
) -> (Vec<SeedingCandidate>, SeedingCheckSummary) {
    let mut items: Vec<SeedingCandidate> = Vec::new();
    let mut summary = SeedingCheckSummary::default();
    // 名称筛选只用于人工点名复核；按小写比较，英文片名不用记大小写。
    let needle = content_filter.map(str::to_lowercase);
    // 未知站点按站点聚合，避免旧站点残留格子多时逐格刷日志、逐格虚增 errors。
    let mut unknown_sites: BTreeMap<&str, usize> = BTreeMap::new();
    for (key, entry) in &index.contents {
        if let Some(needle) = &needle {
            if !entry.name.to_lowercase().contains(needle) {
                continue;
            }
        }
        for (site, cell) in &entry.coverage {
            if sites.is_some_and(|sites| !sites.contains(site)) {
                continue;
            }
            let url = cell
                .url
                .as_deref()
                .filter(|u| !u.is_empty())
                .map(str::to_string);
            let Some(kind) =
                seeding_candidate_kind(cell.status, url.as_deref(), cell.verify_hash.as_deref())
            else {
                continue;
            };
            // 配置里已经删掉的旧站点不算“需人工补记录”：这里连 adapter 都建不出来，
            // 应当记成一条错误并跳过，而不是把旧站点残留格子一直算进待办。
            if !known.contains(site.as_str()) {
                *unknown_sites.entry(site.as_str()).or_default() += 1;
                continue;
            }
            match kind {
                SeedingCandidateKind::NeedsManual => {
                    summary.needs_manual += 1;
                    log(&format!(
                        "缺详情 URL，{}，需人工补记录（{} → {site}）",
                        cell.status.label(),
                        entry.name
                    ));
                    record_seeding_item(
                        &mut summary,
                        site,
                        &entry.name,
                        None,
                        SeedingCheckOutcome::NeedsManual,
                        format!("缺详情 URL，{}，需人工补记录", cell.status.label()),
                    );
                    continue;
                }
                SeedingCandidateKind::CheckUrl | SeedingCandidateKind::Recover => {}
            }
            items.push((
                key.clone(),
                site.clone(),
                url,
                cell.status,
                cell.last_seed_check,
                cell.at,
            ));
        }
    }
    if !unknown_sites.is_empty() {
        let cell_count: usize = unknown_sites.values().sum();
        let detail = unknown_sites
            .iter()
            .map(|(site, cells)| format!("{site}×{cells}"))
            .collect::<Vec<_>>()
            .join("、");
        log(&format!(
            "跳过 {} 个未知站点（{detail}），共 {cell_count} 个格子；这些站点不在配置里",
            unknown_sites.len()
        ));
        // 一个站点只算一条错误，不随残留格子数增长。
        summary.errors += unknown_sites.len();
    }
    (items, summary)
}

pub fn check_seeding(
    cfg: &Config,
    qb: &QBittorrent,
    index: &mut ContentIndex,
    opts: &SeedingCheckOptions,
    log: &mut dyn FnMut(&str),
) -> Result<SeedingCheckSummary> {
    index.ensure_loaded()?;
    crate::lock::ensure_config_lock_owned(cfg)?;
    let limit = opts.limit.unwrap_or(20);
    if limit == 0 {
        return Ok(SeedingCheckSummary::default());
    }
    let known: HashSet<&str> = cfg.sites.iter().map(|s| s.id.as_str()).collect();
    let (mut items, mut summary) = collect_seeding_candidates(
        index,
        opts.sites.as_ref(),
        &known,
        opts.content_filter.as_deref(),
        log,
    );
    // 最久没核过的排前面；同一时间按结论时间、内容键稳定排序。
    items.sort_by_key(|(key, site, _, _, checked, at)| {
        (checked.unwrap_or(0), *at, key.clone(), site.clone())
    });
    items.truncate(limit);
    summary.selected += items.len();
    if items.is_empty() {
        return Ok(summary);
    }

    let throttle = SiteThrottle::from_coverage(&cfg.coverage).with_state_path(
        cfg.coverage_state_path()
            .with_file_name("throttle-state.json"),
    );
    // 常规每条详情页 + 同伴表两次请求；缺 URL 的对账格子还要检索、详情页和下载种子。
    throttle.add_budget(BudgetKind::Search, items.len() as i32 * 6 + 8);
    let mut dirty = false;

    for (key, site, url, current, _last, _at) in items {
        let name = index
            .contents
            .get(&key)
            .map(|e| e.name.clone())
            .unwrap_or_default();
        let spa_target = cfg
            .site_conf(&site)
            .and_then(|site| site.api_key_style.as_deref())
            == Some("peergo");
        let tgt = match adapter_for(cfg, &site) {
            Ok(t) => t,
            Err(e) => {
                log(&format!("跳过 {site}：站点用不了（{e:#}）"));
                record_seeding_item(
                    &mut summary,
                    &site,
                    &name,
                    url.as_deref(),
                    SeedingCheckOutcome::Error,
                    format!("站点用不了：{e:#}"),
                );
                summary.errors += 1;
                continue;
            }
        };
        tgt.log_proxy(log);
        crate::lock::ensure_config_lock_owned(cfg)?;
        let (url, fetched) = if let Some(url) = url {
            if !throttle.acquire(&site, BudgetKind::Search) {
                log(&format!(
                    "{site}：这一轮没领到请求额度，做种核验下次再看（{name}）"
                ));
                record_seeding_item(
                    &mut summary,
                    &site,
                    &name,
                    Some(&url),
                    SeedingCheckOutcome::NoBudget,
                    "这一轮没领到请求额度",
                );
                summary.no_budget += 1;
                continue;
            }
            let fetched = if spa_target {
                spa::seeding_page(cfg, &site, &url)
            } else {
                tgt.fetch_torrent_page_marked(&url)
            };
            (url.clone(), fetched)
        } else {
            let expected_hash = index
                .contents
                .get(&key)
                .and_then(|entry| entry.coverage.get(&site))
                .and_then(|cell| cell.verify_hash.clone())
                .filter(|hash| !hash.is_empty());
            let total_size = index
                .contents
                .get(&key)
                .map(|entry| entry.total_size)
                .unwrap_or_default();
            let Some(expected_hash) = expected_hash else {
                continue;
            };
            let recovered = if spa_target {
                // 接口找回分两段：检索一段，下载+详情一段；两段都先领站点额度。
                if !throttle.acquire(&site, BudgetKind::Search)
                    || !throttle.acquire(&site, BudgetKind::Search)
                {
                    log(&format!(
                        "{site}：这一轮没领到找回额度，保留{}下轮再试（{name}）",
                        current.label()
                    ));
                    record_seeding_item(
                        &mut summary,
                        &site,
                        &name,
                        None,
                        SeedingCheckOutcome::NoBudget,
                        "这一轮没领到找回额度",
                    );
                    summary.no_budget += 1;
                    continue;
                }
                spa::recover_seeding_url(cfg, &site, &name, total_size, &expected_hash, log)
            } else {
                recover_seeding_url(&tgt, &name, total_size, &expected_hash, &throttle)
            };
            match recovered {
                Ok(Some((recovered_url, page, review))) => {
                    if let Err(error) = cfg.validate_coverage_url(&site, &recovered_url) {
                        log(&format!(
                            "找回的详情 URL 不属于目标站，拒绝保存（{name} → {site}）：{error:#}"
                        ));
                        if !opts.dry_run {
                            dirty |= touch_seed_check(index, &key, &site, now_unix());
                        }
                        record_seeding_item(
                            &mut summary,
                            &site,
                            &name,
                            None,
                            SeedingCheckOutcome::Error,
                            format!("找回的详情 URL 不属于目标站：{error:#}"),
                        );
                        summary.errors += 1;
                        continue;
                    }
                    log(&format!(
                        "已按 verify_hash 找回详情页（{name} → {site}）：{recovered_url}"
                    ));
                    if !opts.dry_run {
                        dirty |= write_seed_url(index, &key, &site, &recovered_url);
                    }
                    (recovered_url, Ok((page, review)))
                }
                Ok(None) => {
                    log(&format!(
                        "还没能按名称+大小和 verify_hash 找回详情页，保留{}下轮再试（{name} → {site}）",
                        current.label()
                    ));
                    if !opts.dry_run {
                        dirty |= touch_seed_check(index, &key, &site, now_unix());
                    }
                    record_seeding_item(
                        &mut summary,
                        &site,
                        &name,
                        None,
                        SeedingCheckOutcome::Pending,
                        "还没能按名称和 verify_hash 找回详情页",
                    );
                    summary.pending += 1;
                    continue;
                }
                Err(error) => {
                    if let Some(note) = gone_note_from_recovery(&error) {
                        log(&format!("站上已找不到（{name} → {site}）"));
                        if !opts.dry_run {
                            dirty |= write_seed_cell(
                                index,
                                &key,
                                &site,
                                CoverageStatus::GoneFromSite,
                                &note,
                                None,
                                now_unix(),
                            );
                        }
                        record_seeding_item(
                            &mut summary,
                            &site,
                            &name,
                            None,
                            SeedingCheckOutcome::Gone,
                            note.clone(),
                        );
                        summary.gone += 1;
                        continue;
                    }
                    log(&format!(
                        "找回详情页失败，保留{}（{name} → {site}）：{error:#}",
                        current.label()
                    ));
                    if !opts.dry_run {
                        dirty |= touch_seed_check(index, &key, &site, now_unix());
                    }
                    record_seeding_item(
                        &mut summary,
                        &site,
                        &name,
                        None,
                        SeedingCheckOutcome::Error,
                        format!("找回详情页失败：{error:#}"),
                    );
                    summary.errors += 1;
                    continue;
                }
            }
        };
        summary.checked += 1;
        let (page, review) = match fetched {
            Ok(v) => v,
            Err(e) => {
                if e.downcast_ref::<NoSuchTorrent>().is_some() {
                    let note = format!(
                        "站上已找不到这条种子（做种核验：{}）；qB 里的残留由人决定删不删",
                        e
                    );
                    log(&format!("站上已找不到（{name} → {site}）"));
                    if !opts.dry_run {
                        dirty |= write_seed_cell(
                            index,
                            &key,
                            &site,
                            CoverageStatus::GoneFromSite,
                            &note,
                            None,
                            now_unix(),
                        );
                    }
                    summary.gone += 1;
                    record_seeding_item(
                        &mut summary,
                        &site,
                        &name,
                        Some(&url),
                        SeedingCheckOutcome::Gone,
                        note.clone(),
                    );
                } else {
                    log(&format!(
                        "打不开详情页，做种核验不算结论，格子不动（{name} → {site}）：{e:#}"
                    ));
                    if !opts.dry_run {
                        dirty |= touch_seed_check(index, &key, &site, now_unix());
                    }
                    summary.errors += 1;
                    record_seeding_item(
                        &mut summary,
                        &site,
                        &name,
                        Some(&url),
                        SeedingCheckOutcome::Error,
                        format!("打不开详情页：{e:#}"),
                    );
                }
                continue;
            }
        };
        // 审核标记变化时也要把目标种 hash 带上；否则下一轮做种核验会在下载器里找不到这条种子。
        let known_hash = index.contents.get(&key).and_then(|entry| {
            entry
                .coverage
                .get(&site)
                .and_then(|c| c.verify_hash.clone())
                .filter(|h| !h.is_empty())
                .or_else(|| verify_hash_from_entry(entry, &tgt))
        });
        let (review_fixed_at, review_fixed_reason) = index
            .contents
            .get(&key)
            .and_then(|entry| entry.coverage.get(&site))
            .map(|cell| (cell.review_fixed_at, cell.review_fixed_reason.clone()))
            .unwrap_or((None, None));
        if let Some((mark, why)) = review {
            let status_note = match mark {
                ReviewMark::Pending => Some((
                    CoverageStatus::PendingReview,
                    format!("站上已发布，等站点审核（做种核验：站点页面还标着“{why}”）"),
                )),
                ReviewMark::Candidate => Some((
                    CoverageStatus::CandidatePending,
                    format!("候选已提交，等站点审核（做种核验：站点页面还标着“{why}”）"),
                )),
                ReviewMark::Rejected
                    if stale_rejection_banner(
                        current,
                        &why,
                        review_fixed_at,
                        review_fixed_reason.as_deref(),
                    ) =>
                {
                    log(&format!(
                        "详情页还挂着改之前那条退审横幅，仍按{}处理（{name} → {site}）：{why}",
                        current.label()
                    ));
                    None
                }
                ReviewMark::Rejected => Some((
                    CoverageStatus::ReviewRejected,
                    format!(
                        "站点审核没过（做种核验：{why}）；改简介或种子后在站上处理，程序不重发"
                    ),
                )),
                ReviewMark::Approved => {
                    let note = format!("站点审核已通过（做种核验：{why}）");
                    Some((current, note))
                }
            };
            if let Some((status, note)) = status_note {
                if status != current {
                    log(&format!("{}（{name} → {site}）：{note}", status.label()));
                    if !opts.dry_run {
                        dirty |= write_seed_cell(
                            index,
                            &key,
                            &site,
                            status,
                            &note,
                            known_hash.as_deref(),
                            now_unix(),
                        );
                    }
                    record_seeding_item(
                        &mut summary,
                        &site,
                        &name,
                        Some(&url),
                        SeedingCheckOutcome::Pending,
                        format!("页面结论变成“{}”：{note}", status.label()),
                    );
                    summary.pending += 1;
                    continue;
                }
            }
        }

        crate::lock::ensure_config_lock_owned(cfg)?;
        let (hash, posted_here) = {
            let Some(entry) = index.contents.get(&key) else {
                summary.errors += 1;
                record_seeding_item(
                    &mut summary,
                    &site,
                    &name,
                    Some(&url),
                    SeedingCheckOutcome::Error,
                    "覆盖索引里找不到这条内容",
                );
                continue;
            };
            let cell = entry.coverage.get(&site);
            let posted_here = cell.map(posted_here_for_cell).unwrap_or(true);
            let hash = cell
                .and_then(|c| c.verify_hash.clone())
                .filter(|h| !h.is_empty())
                .or_else(|| verify_hash_from_entry(entry, &tgt));
            (hash, posted_here)
        };
        let Some(hash) = hash else {
            let note = "下载器里找不到挂着该站 tracker 的种子；站点端是否在做种要人工核对";
            log(&format!("{note}（{name} → {site}）"));
            if !opts.dry_run {
                dirty |= write_seed_cell(
                    index,
                    &key,
                    &site,
                    CoverageStatus::Verifying,
                    note,
                    None,
                    now_unix(),
                );
            }
            record_seeding_item(
                &mut summary,
                &site,
                &name,
                Some(&url),
                SeedingCheckOutcome::Missing,
                note,
            );
            summary.missing += 1;
            continue;
        };

        let progress = match qb.torrent_progress(&hash) {
            Ok(Some((progress, state))) => (progress, state),
            Ok(None) => {
                let note =
                    "下载器里已找不到这条挂回种子（可能被手动删除）；站点端是否还在做种要人工核对";
                log(&format!("{note}（{name} → {site}）"));
                if !opts.dry_run {
                    dirty |= write_seed_cell(
                        index,
                        &key,
                        &site,
                        CoverageStatus::Verifying,
                        note,
                        // 这轮没查到不等于 hash 作废；保留它，下一轮还按同一个 hash 找。
                        Some(&hash),
                        now_unix(),
                    );
                }
                record_seeding_item(
                    &mut summary,
                    &site,
                    &name,
                    Some(&url),
                    SeedingCheckOutcome::Missing,
                    note,
                );
                summary.missing += 1;
                continue;
            }
            Err(e) => {
                log(&format!(
                    "查下载器进度失败，做种核验格子不动（{name} → {site}）：{e:#}"
                ));
                record_seeding_item(
                    &mut summary,
                    &site,
                    &name,
                    Some(&url),
                    SeedingCheckOutcome::Error,
                    format!("查下载器进度失败：{e:#}"),
                );
                summary.errors += 1;
                continue;
            }
        };
        let (progress, state) = progress;
        if progress < 1.0 {
            let note = format!(
                "本地校验到 {:.0}%，还没确认站点看见做种；下一轮复核（下载器状态：{state}）",
                progress * 100.0
            );
            log(&format!("校验中（{name} → {site}）：{note}"));
            if !opts.dry_run {
                dirty |= write_seed_cell(
                    index,
                    &key,
                    &site,
                    CoverageStatus::Verifying,
                    &note,
                    Some(&hash),
                    now_unix(),
                );
            }
            record_seeding_item(
                &mut summary,
                &site,
                &name,
                Some(&url),
                SeedingCheckOutcome::Pending,
                note,
            );
            summary.pending += 1;
            continue;
        }
        let (qb_confirmed, tracker_note) = match qb.tracker_info(&hash) {
            Ok(infos) => qb_seeding_evidence(progress, &state, &infos, &tgt.announce_hosts),
            Err(error) => (false, format!("tracker 状态读不到：{error}")),
        };
        if !qb_confirmed {
            let note = format!("校验到 100%，{tracker_note}；不能算站点看见做种，下一轮复核");
            log(&format!("qB 证据不足（{name} → {site}）：{note}"));
            if !opts.dry_run {
                dirty |= write_seed_cell(
                    index,
                    &key,
                    &site,
                    CoverageStatus::Verifying,
                    &note,
                    Some(&hash),
                    now_unix(),
                );
            }
            record_seeding_item(
                &mut summary,
                &site,
                &name,
                Some(&url),
                SeedingCheckOutcome::Pending,
                note,
            );
            summary.pending += 1;
            continue;
        }

        if page.current_uid.is_none() && page.current_name.is_none() {
            let status = unconfirmed_status(current);
            let kept = matches!(status, CoverageStatus::Reseeded | CoverageStatus::Assisted);
            let note = if kept {
                "校验到 100%，tracker 已回包；但页面上认不出当前账号，没法核对站点同伴表；保留此前已确认的做种状态，下一轮复核".to_string()
            } else {
                "校验到 100%，tracker 已回包；但页面上认不出当前账号，没法核对站点同伴表，下一轮复核".to_string()
            };
            log(&format!("认不出当前账号（{name} → {site}）：{note}"));
            if !opts.dry_run {
                dirty |=
                    write_seed_cell(index, &key, &site, status, &note, Some(&hash), now_unix());
            }
            record_seeding_item(
                &mut summary,
                &site,
                &name,
                Some(&url),
                SeedingCheckOutcome::Pending,
                note,
            );
            summary.pending += 1;
            continue;
        }

        crate::lock::ensure_config_lock_owned(cfg)?;
        if !throttle.acquire(&site, BudgetKind::Search) {
            log(&format!(
                "{site}：同伴表没领到请求额度，做种核验下次再看（{name}）"
            ));
            record_seeding_item(
                &mut summary,
                &site,
                &name,
                Some(&url),
                SeedingCheckOutcome::NoBudget,
                "同伴表没领到请求额度",
            );
            summary.no_budget += 1;
            continue;
        }
        let peers = if spa_target {
            spa::seeding_peerlist(cfg, &site, &url)
        } else {
            tgt.fetch_peerlist(&url, &page)
        };
        let peers = match peers {
            Ok(p) => p,
            Err(e) => {
                let status = unconfirmed_status(current);
                let kept = matches!(status, CoverageStatus::Reseeded | CoverageStatus::Assisted);
                let note = if kept {
                    format!(
                        "校验到 100%，{tracker_note}；但站点同伴表打不开（{e:#}），保留此前已确认的做种状态，下一轮复核"
                    )
                } else {
                    format!("校验到 100%，{tracker_note}；但站点同伴表打不开（{e:#}），下一轮复核")
                };
                log(&format!("同伴表打不开（{name} → {site}）：{note}"));
                if !opts.dry_run {
                    dirty |=
                        write_seed_cell(index, &key, &site, status, &note, Some(&hash), now_unix());
                }
                record_seeding_item(
                    &mut summary,
                    &site,
                    &name,
                    Some(&url),
                    SeedingCheckOutcome::Pending,
                    format!("同伴表打不开：{e:#}；{note}"),
                );
                summary.pending += 1;
                summary.errors += 1;
                continue;
            }
        };
        if peers.self_seeding {
            let status = confirmed_status(current, posted_here);
            let swarm = peer_swarm_note(peers.seeders, peers.leechers);
            let note = if keeps_site_review_status(status) {
                format!(
                    "校验到 100%，{tracker_note}；站点同伴表看到当前账号在做种（{swarm}），已确认做种；站点审核/存在状态不变（{}）",
                    status.label()
                )
            } else {
                format!(
                    "校验到 100%，{tracker_note}；站点同伴表看到当前账号在做种（{swarm}），已确认"
                )
            };
            log(&format!("{}（{name} → {site}）：{note}", status.label()));
            if !opts.dry_run {
                dirty |=
                    write_seed_cell(index, &key, &site, status, &note, Some(&hash), now_unix());
            }
            record_seeding_item(
                &mut summary,
                &site,
                &name,
                Some(&url),
                SeedingCheckOutcome::Confirmed,
                note,
            );
            summary.confirmed += 1;
        } else {
            let kept = matches!(
                unconfirmed_status(current),
                CoverageStatus::Reseeded | CoverageStatus::Assisted
            );
            let swarm = peer_swarm_note(peers.seeders, peers.leechers);
            let note = if kept {
                format!(
                    "校验到 100%，{tracker_note}；站点同伴表本轮没看到当前账号（{swarm}），保留此前已确认的做种状态，下一轮复核"
                )
            } else {
                format!(
                    "校验到 100%，{tracker_note}；但站点同伴表没看到当前账号（{swarm}），不能确认做种，下一轮复核"
                )
            };
            log(&format!("同伴表未见自己（{name} → {site}）：{note}"));
            if !opts.dry_run {
                dirty |= write_seed_cell(
                    index,
                    &key,
                    &site,
                    unconfirmed_status(current),
                    &note,
                    Some(&hash),
                    now_unix(),
                );
            }
            record_seeding_item(
                &mut summary,
                &site,
                &name,
                Some(&url),
                SeedingCheckOutcome::Pending,
                note,
            );
            summary.pending += 1;
        }
    }
    if dirty {
        index.save()?;
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coverage::is_active_seeding_state;

    #[test]
    fn mark_outcome_counts_candidate_pending_as_new_state() {
        let mut summary = ReviewCheckSummary::default();
        let outcome = mark_outcome(&mut summary, CoverageStatus::CandidatePending);
        assert_eq!(outcome, ReviewCheckOutcome::MarkedCandidate);
        assert_eq!(outcome.label(), "新记下候选待审");
        assert_eq!(summary.marked_candidate, 1);
        assert_eq!(summary.marked_pending, 0);

        let outcome = mark_outcome(&mut summary, CoverageStatus::PendingReview);
        assert_eq!(outcome, ReviewCheckOutcome::MarkedPending);
        assert_eq!(summary.marked_pending, 1);
        let json = serde_json::to_value(&summary).unwrap();
        assert_eq!(json["marked_candidate"], 1);
    }

    #[test]
    fn review_limit_defaults_to_twenty() {
        let default = ReviewCheckOptions::default();
        assert_eq!(review_limit(&default), 20);
        let explicit = ReviewCheckOptions {
            limit: Some(5),
            ..Default::default()
        };
        assert_eq!(review_limit(&explicit), 5);
        let off = ReviewCheckOptions {
            limit: Some(0),
            ..Default::default()
        };
        assert_eq!(review_limit(&off), 0);
    }

    #[test]
    fn seeding_items_keep_site_name_url_and_outcome() {
        let mut summary = SeedingCheckSummary::default();
        record_seeding_item(
            &mut summary,
            "ptba",
            "Some.Title",
            Some("https://ptba/details.php?id=1"),
            SeedingCheckOutcome::Confirmed,
            "",
        );
        record_seeding_item(
            &mut summary,
            "qilinq",
            "Other.Title",
            None,
            SeedingCheckOutcome::Pending,
            "同伴表没看到当前账号",
        );
        assert_eq!(summary.items.len(), 2);
        assert_eq!(summary.items[0].outcome.label(), "已确认做种");
        assert_eq!(summary.items[1].url, "");
        assert_eq!(summary.items[1].detail, "同伴表没看到当前账号");
        let json = serde_json::to_value(&summary).unwrap();
        assert_eq!(json["items"][1]["outcome"], "pending");
        assert_eq!(json["items"][0]["url"], "https://ptba/details.php?id=1");
    }

    #[test]
    fn review_items_keep_name_site_url_and_outcome() {
        let mut summary = ReviewCheckSummary::default();
        record_review_item(
            &mut summary,
            "qingwa",
            "Liar.Game.S01.2007.2160p.WEB-DL.H264.AAC-ADWeb",
            "https://qingwapt.com/details.php?id=209982",
            ReviewCheckOutcome::StillPending,
            "站点页面还标着“未审”",
        );
        assert_eq!(summary.items.len(), 1);
        let item = &summary.items[0];
        assert_eq!(item.site, "qingwa");
        assert_eq!(item.url, "https://qingwapt.com/details.php?id=209982");
        assert_eq!(item.outcome.label(), "仍在等审核");
        record_review_item(
            &mut summary,
            "cspt",
            "The.Disguiser.Complete.HDTV.1080p.AAC.x264-JING",
            "https://cspt.top/details.php?id=260050",
            ReviewCheckOutcome::StillGone,
            "详情页写：没有该ID的种子",
        );
        assert_eq!(summary.items[1].outcome.label(), "站上已找不到");
        let json = serde_json::to_value(&summary).unwrap();
        assert_eq!(json["items"][0]["outcome"], "still_pending");
        assert_eq!(json["items"][0]["site"], "qingwa");
        assert_eq!(json["items"][1]["outcome"], "still_gone");
    }

    #[test]
    fn seeding_scope_is_only_our_posted_statuses() {
        for st in [
            CoverageStatus::Reseeded,
            CoverageStatus::Assisted,
            CoverageStatus::Verifying,
        ] {
            assert!(should_check_seeding(st), "{st:?}");
        }
        for st in [
            CoverageStatus::Seeding,
            CoverageStatus::PendingReview,
            CoverageStatus::Miss,
            CoverageStatus::Failed,
        ] {
            assert!(!should_check_seeding(st), "{st:?}");
        }
    }

    #[test]
    fn touch_seed_check_only_moves_rotation_time() {
        let mut index = ContentIndex::in_memory();
        let mut coverage = std::collections::BTreeMap::new();
        coverage.insert(
            "ptzone".to_string(),
            crate::index::SiteCoverage {
                status: CoverageStatus::Verifying,
                at: 10,
                url: Some("https://ptzone.xyz/details.php?id=1".to_string()),
                note: Some("旧备注".to_string()),
                verify_hash: Some("abc123".to_string()),
                last_seed_check: None,
                last_review_check: None,
                review_fixed_at: None,
                review_fixed_reason: None,
            },
        );
        index.contents.insert(
            "m:test".to_string(),
            crate::index::ContentEntry {
                name: "测试种子".to_string(),
                total_size: 1,
                file_count: 1,
                manifest_digest: String::new(),
                torrents: std::collections::BTreeMap::new(),
                tracker_hosts: Vec::new(),
                first_seen: 0,
                gone_since: None,
                coverage,
                source: None,
                forbid_reseed: false,
            },
        );

        assert!(touch_seed_check(&mut index, "m:test", "ptzone", 20));
        let cell = &index.contents["m:test"].coverage["ptzone"];
        assert_eq!(cell.status, CoverageStatus::Verifying);
        assert_eq!(cell.at, 10);
        assert_eq!(cell.note.as_deref(), Some("旧备注"));
        assert_eq!(cell.verify_hash.as_deref(), Some("abc123"));
        assert_eq!(cell.last_seed_check, Some(20));

        assert!(!touch_seed_check(&mut index, "m:test", "missing", 30));
    }

    #[test]
    fn peer_swarm_note_shows_both_counts() {
        assert_eq!(peer_swarm_note(Some(2), Some(1)), "做种 2 / 下载 1");
        assert_eq!(peer_swarm_note(None, None), "做种 0 / 下载 0");
    }

    #[test]
    fn unknown_site_does_not_count_as_needs_manual() {
        let mut index = ContentIndex::in_memory();
        let mut coverage = std::collections::BTreeMap::new();
        coverage.insert(
            "ghost".to_string(),
            crate::index::SiteCoverage {
                status: CoverageStatus::Verifying,
                at: 1,
                url: None,
                note: None,
                verify_hash: None,
                last_seed_check: None,
                last_review_check: None,
                review_fixed_at: None,
                review_fixed_reason: None,
            },
        );
        index.contents.insert(
            "m:test".to_string(),
            crate::index::ContentEntry {
                name: "坠入.The.Fall.2006.2160p.WEB-DL.H265.AAC-HHWEB".to_string(),
                total_size: 1,
                file_count: 1,
                manifest_digest: String::new(),
                torrents: std::collections::BTreeMap::new(),
                tracker_hosts: Vec::new(),
                first_seen: 0,
                gone_since: None,
                coverage,
                source: None,
                forbid_reseed: false,
            },
        );
        let sites = HashSet::from(["ghost".to_string()]);
        let known = HashSet::from(["tjupt"]);
        let mut logs = Vec::new();
        let (items, summary) =
            collect_seeding_candidates(&index, Some(&sites), &known, None, &mut |line| {
                logs.push(line.to_string())
            });

        assert!(items.is_empty());
        assert_eq!(summary.errors, 1);
        assert_eq!(summary.needs_manual, 0);
        assert!(logs.iter().any(|line| line.contains("未知站点")));
        assert!(logs.iter().any(|line| line.contains("ghost×1")));
    }

    #[test]
    fn unknown_sites_are_logged_once_per_site_and_keep_checkable_cells() {
        let mut index = ContentIndex::in_memory();
        let cell = |status: CoverageStatus, url: Option<&str>| crate::index::SiteCoverage {
            status,
            at: 1,
            url: url.map(str::to_string),
            note: None,
            verify_hash: None,
            last_seed_check: None,
            last_review_check: None,
            review_fixed_at: None,
            review_fixed_reason: None,
        };
        let entry = |name: &str, coverage| crate::index::ContentEntry {
            name: name.to_string(),
            total_size: 1,
            file_count: 1,
            manifest_digest: String::new(),
            torrents: std::collections::BTreeMap::new(),
            tracker_hosts: Vec::new(),
            first_seen: 0,
            gone_since: None,
            coverage,
            source: None,
            forbid_reseed: false,
        };
        let mut first = std::collections::BTreeMap::new();
        first.insert("ghost".to_string(), cell(CoverageStatus::Verifying, None));
        first.insert(
            "tjupt".to_string(),
            cell(
                CoverageStatus::Reseeded,
                Some("https://www.tjupt.org/details.php?id=1"),
            ),
        );
        let mut second = std::collections::BTreeMap::new();
        second.insert("ghost".to_string(), cell(CoverageStatus::Verifying, None));
        second.insert("ghost2".to_string(), cell(CoverageStatus::Verifying, None));
        index
            .contents
            .insert("m:one".to_string(), entry("第一部", first));
        index
            .contents
            .insert("m:two".to_string(), entry("第二部", second));
        let known = HashSet::from(["tjupt"]);
        let mut logs = Vec::new();
        let (items, summary) =
            collect_seeding_candidates(&index, None, &known, None, &mut |line| {
                logs.push(line.to_string())
            });

        assert_eq!(items.len(), 1);
        assert_eq!(items[0].1, "tjupt");
        assert_eq!(summary.errors, 2);
        assert_eq!(summary.needs_manual, 0);
        assert_eq!(logs.len(), 1, "两个未知站点只打一行汇总");
        assert!(logs[0].contains("ghost×2"), "{}", logs[0]);
        assert!(logs[0].contains("ghost2×1"), "{}", logs[0]);
    }

    #[test]
    fn seeding_content_filter_matches_name_case_insensitively() {
        let mut index = ContentIndex::in_memory();
        let entry = |name: &str, key: &str| crate::index::ContentEntry {
            name: name.to_string(),
            total_size: 1,
            file_count: 1,
            manifest_digest: String::new(),
            torrents: std::collections::BTreeMap::new(),
            tracker_hosts: Vec::new(),
            first_seen: 0,
            gone_since: None,
            coverage: std::collections::BTreeMap::from([(
                "tjupt".to_string(),
                crate::index::SiteCoverage {
                    status: CoverageStatus::Reseeded,
                    at: 1,
                    url: Some(format!("https://www.tjupt.org/details.php?id={key}")),
                    note: None,
                    verify_hash: None,
                    last_seed_check: None,
                    last_review_check: None,
                    review_fixed_at: None,
                    review_fixed_reason: None,
                },
            )]),
            source: None,
            forbid_reseed: false,
        };
        index
            .contents
            .insert("m:first".to_string(), entry("First.Show", "1"));
        index
            .contents
            .insert("m:second".to_string(), entry("Second.Show", "2"));
        let known = HashSet::from(["tjupt"]);

        let (items, _) =
            collect_seeding_candidates(&index, None, &known, Some("second"), &mut |_| {});
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].0, "m:second");

        let (items, _) =
            collect_seeding_candidates(&index, None, &known, Some("missing"), &mut |_| {});
        assert!(items.is_empty());
    }

    #[test]
    fn seeding_candidate_kind_separates_url_recover_and_manual() {
        use SeedingCandidateKind::{CheckUrl, NeedsManual, Recover};

        assert_eq!(
            seeding_candidate_kind(
                CoverageStatus::Reseeded,
                Some("https://rousi.pro/torrents/10571"),
                None
            ),
            Some(CheckUrl)
        );
        assert_eq!(
            seeding_candidate_kind(CoverageStatus::Verifying, Some(""), Some("hash")),
            Some(Recover)
        );
        assert_eq!(
            seeding_candidate_kind(CoverageStatus::Verifying, None, None),
            Some(NeedsManual)
        );
        assert_eq!(
            seeding_candidate_kind(CoverageStatus::Verifying, None, Some("")),
            Some(NeedsManual)
        );
        assert_eq!(
            seeding_candidate_kind(CoverageStatus::Seeding, None, Some("hash")),
            Some(Recover)
        );
        assert_eq!(
            seeding_candidate_kind(CoverageStatus::Reseeded, None, None),
            Some(NeedsManual)
        );
        assert_eq!(
            seeding_candidate_kind(CoverageStatus::Reseeded, None, Some("hash")),
            Some(NeedsManual)
        );
        assert_eq!(
            seeding_candidate_kind(CoverageStatus::Assisted, None, Some("hash")),
            Some(NeedsManual)
        );
        assert_eq!(
            seeding_candidate_kind(CoverageStatus::Seeding, None, None),
            None
        );
    }

    #[test]
    fn manual_pull_seeding_with_hash_is_recoverable_not_manual() {
        let mut index = ContentIndex::in_memory();
        let mut coverage = std::collections::BTreeMap::new();
        coverage.insert(
            "tjupt".to_string(),
            crate::index::SiteCoverage {
                status: CoverageStatus::Seeding,
                at: 1,
                url: None,
                note: None,
                verify_hash: Some("05b58ef93347da1d1671a5d49fa38b9f5571e893".into()),
                last_seed_check: None,
                last_review_check: None,
                review_fixed_at: None,
                review_fixed_reason: None,
            },
        );
        index.contents.insert(
            "m:test".to_string(),
            crate::index::ContentEntry {
                name: "坠入.The.Fall.2006.2160p.WEB-DL.H265.AAC-HHWEB".to_string(),
                total_size: 1,
                file_count: 1,
                manifest_digest: String::new(),
                torrents: std::collections::BTreeMap::new(),
                tracker_hosts: Vec::new(),
                first_seen: 0,
                gone_since: None,
                coverage,
                source: None,
                forbid_reseed: false,
            },
        );
        let sites = HashSet::from(["tjupt".to_string()]);
        let known = HashSet::from(["tjupt"]);
        let (items, summary) =
            collect_seeding_candidates(&index, Some(&sites), &known, None, &mut |_| {});

        assert_eq!(items.len(), 1);
        assert_eq!(summary.needs_manual, 0);
        assert!(items[0].2.is_none());
        assert_eq!(items[0].3, CoverageStatus::Seeding);
    }

    #[test]
    fn manual_pull_seeding_cell_gets_one_site_check() {
        assert!(should_check_seeding_cell(
            CoverageStatus::Seeding,
            Some("c70ce0e00c0b97102381ab3ce014d4269489543f")
        ));
        assert!(!should_check_seeding_cell(CoverageStatus::Seeding, None));
        assert!(!should_check_seeding_cell(
            CoverageStatus::Seeding,
            Some("")
        ));
        assert!(should_check_seeding_cell(CoverageStatus::Reseeded, None));
    }

    #[test]
    fn only_no_such_torrent_counts_as_gone_on_recovery() {
        let missing = anyhow::Error::new(NoSuchTorrent {
            detail_url: "https://rousi.pro/torrents/404".to_string(),
            what: "HTTP 404，页面不存在".to_string(),
        });
        let note = gone_note_from_recovery(&missing).expect("NoSuchTorrent should be gone");
        assert!(note.contains("qB 里的残留由人决定删不删"));
        assert!(gone_note_from_recovery(&anyhow::anyhow!("HTTP 500")).is_none());
    }

    #[test]
    fn only_active_seeding_states_count() {
        for state in ["uploading", "stalledUP", "forcedUP"] {
            assert!(is_active_seeding_state(state), "{state}");
        }
        for state in [
            "pausedUP",
            "stoppedUP",
            "queuedUP",
            "checkingUP",
            "downloading",
            "error",
            "missingFiles",
            "",
        ] {
            assert!(!is_active_seeding_state(state), "{state}");
        }
    }

    #[test]
    fn confirmed_status_keeps_assisted_and_marks_new_posts_reseeded() {
        assert_eq!(
            confirmed_status(CoverageStatus::Assisted, false),
            CoverageStatus::Assisted
        );
        assert_eq!(
            confirmed_status(CoverageStatus::Verifying, false),
            CoverageStatus::Assisted
        );
        assert_eq!(
            confirmed_status(CoverageStatus::Verifying, true),
            CoverageStatus::Reseeded
        );
        assert_eq!(
            confirmed_status(CoverageStatus::Reseeded, true),
            CoverageStatus::Reseeded
        );
        // 站点审核/存在状态不能被做种确认覆盖：等审核、候选待审、审核没过、
        // 站上找不到都保留原状态，做种证据只写 note。
        for status in [
            CoverageStatus::PendingReview,
            CoverageStatus::CandidatePending,
            CoverageStatus::ReviewRejected,
            CoverageStatus::GoneFromSite,
        ] {
            assert_eq!(confirmed_status(status, true), status);
            assert_eq!(confirmed_status(status, false), status);
        }
    }

    #[test]
    fn peerlist_miss_does_not_downgrade_confirmed_seeding_status() {
        // 同伴表某一轮没看到自己，不能把已确认的做种打回“做种待确认”。
        assert_eq!(
            unconfirmed_status(CoverageStatus::Reseeded),
            CoverageStatus::Reseeded
        );
        assert_eq!(
            unconfirmed_status(CoverageStatus::Assisted),
            CoverageStatus::Assisted
        );
        assert_eq!(
            unconfirmed_status(CoverageStatus::Verifying),
            CoverageStatus::Verifying
        );
        assert_eq!(
            unconfirmed_status(CoverageStatus::Seeding),
            CoverageStatus::Verifying
        );
        // 审核状态同样不能被“本轮没看到自己”打回做种待确认。
        for status in [
            CoverageStatus::PendingReview,
            CoverageStatus::CandidatePending,
            CoverageStatus::ReviewRejected,
            CoverageStatus::GoneFromSite,
        ] {
            assert_eq!(unconfirmed_status(status), status);
        }
    }

    #[test]
    fn strict_seeding_evidence_requires_every_qb_condition() {
        use crate::qbittorrent::TrackerInfo;

        let tracker = |url: &str, status| TrackerInfo {
            url: url.into(),
            status,
            message: String::new(),
            num_seeds: 1,
            num_leeches: 0,
            num_downloaded: 1,
        };
        let hosts = vec!["target.example".to_string()];
        let target = tracker("https://target.example/announce", 2);
        assert!(qb_seeding_evidence(1.0, "uploading", std::slice::from_ref(&target), &hosts).0);
        assert!(!qb_seeding_evidence(0.999, "uploading", std::slice::from_ref(&target), &hosts).0);
        assert!(!qb_seeding_evidence(1.0, "pausedUP", std::slice::from_ref(&target), &hosts).0);
        for status in [1, 4] {
            assert!(
                !qb_seeding_evidence(
                    1.0,
                    "stalledUP",
                    &[tracker("https://target.example/announce", status)],
                    &hosts,
                )
                .0
            );
        }
        let foreign = tracker("https://foreign.example/announce", 2);
        assert!(
            !qb_seeding_evidence(1.0, "forcedUP", &[target.clone(), foreign.clone()], &hosts,).0,
            "异站回包不能冒充目标站，且同种不能挂异站"
        );
        assert!(!qb_seeding_evidence(1.0, "uploading", std::slice::from_ref(&foreign), &hosts).0);

        let mut with_pseudo = vec![target.clone()];
        with_pseudo.extend([
            tracker("** [DHT] **", 2),
            tracker("** [PeX] **", 2),
            tracker("** [LSD] **", 2),
        ]);
        assert!(
            qb_seeding_evidence(1.0, "uploading", &with_pseudo, &hosts).0,
            "伪 tracker 无法解析成 URL，不能当成异站"
        );
        assert!(
            !qb_seeding_evidence(
                1.0,
                "uploading",
                &[
                    with_pseudo[1].clone(),
                    with_pseudo[2].clone(),
                    with_pseudo[3].clone()
                ],
                &hosts,
            )
            .0,
            "只有伪 tracker 时仍然没有目标站证据"
        );
        assert!(
            !qb_seeding_evidence(
                1.0,
                "uploading",
                &[target.clone(), foreign.clone(), with_pseudo[1].clone()],
                &hosts,
            )
            .0,
            "忽略伪 tracker 不能放过真正的异站"
        );
    }

    #[test]
    fn only_review_cells_by_default_and_our_posts_with_all() {
        let plain = ReviewCheckOptions::default();
        let all = ReviewCheckOptions {
            all_posted: true,
            ..Default::default()
        };
        // 记了审核结论的一定看（得有详情页链接）
        for st in [
            CoverageStatus::PendingReview,
            CoverageStatus::CandidatePending,
            CoverageStatus::ReviewRejected,
            CoverageStatus::GoneFromSite,
        ] {
            assert!(should_visit(st, true, &plain), "{st:?}");
            assert!(!should_visit(st, false, &plain), "{st:?} 没链接看不了");
        }
        // 自己发的：默认不看，--all 才看
        for st in [CoverageStatus::Reseeded, CoverageStatus::Verifying] {
            assert!(!should_visit(st, true, &plain), "{st:?}");
            assert!(should_visit(st, true, &all), "{st:?}");
        }
        // 带详情页链接的“已在做种”（手工挂回的旧条目）--all 时看；扫描写的（没链接）不看
        assert!(!should_visit(CoverageStatus::Seeding, true, &plain));
        assert!(should_visit(CoverageStatus::Seeding, true, &all));
        assert!(!should_visit(CoverageStatus::Seeding, false, &all));
        // 和我们发的无关的不看
        for st in [
            CoverageStatus::Failed,
            CoverageStatus::Miss,
            CoverageStatus::Assisted,
            CoverageStatus::PendingOffers,
        ] {
            assert!(!should_visit(st, true, &all), "{st:?}");
        }
    }

    #[test]
    fn unreachable_never_changes_a_cell() {
        for cur in [
            CoverageStatus::PendingReview,
            CoverageStatus::ReviewRejected,
            CoverageStatus::GoneFromSite,
            CoverageStatus::Reseeded,
        ] {
            assert_eq!(
                decide(cur, &Seen::Unreachable("cookie 失效".into())),
                Action::Keep,
                "{cur:?}"
            );
        }
    }

    #[test]
    fn same_conclusion_is_kept() {
        assert_eq!(
            decide(CoverageStatus::PendingReview, &Seen::Pending("未审".into())),
            Action::Keep
        );
        assert_eq!(
            decide(
                CoverageStatus::ReviewRejected,
                &Seen::Rejected("缺图".into())
            ),
            Action::Keep
        );
        assert_eq!(
            decide(
                CoverageStatus::GoneFromSite,
                &Seen::Gone("详情页写：没有该ID的种子".into())
            ),
            Action::Keep
        );
    }

    #[test]
    fn candidate_stays_pending_until_approved() {
        assert_eq!(
            decide(
                CoverageStatus::CandidatePending,
                &Seen::Candidate("候选种子".into())
            ),
            Action::Keep
        );
        // 候选页不再标候选，说明站点放行了；同一条收尾路径挂回 qB
        assert_eq!(
            decide(CoverageStatus::CandidatePending, &Seen::Clear),
            Action::Settle
        );
        // 其它状态在候选页上要落候选，而不是当成普通等审
        assert_eq!(
            decide(
                CoverageStatus::Reseeded,
                &Seen::Candidate("候选种子".into())
            ),
            Action::Mark(CoverageStatus::CandidatePending)
        );
    }

    #[test]
    fn candidate_offer_page_error_maps_to_candidate_pending() {
        let err = anyhow::Error::new(CandidateOfferPage {
            detail_url: "https://qingwapt.com/offers.php?id=1119&off_details=1".to_string(),
            status: "待定".to_string(),
        });
        let seen = seen_from_error(err);
        assert_eq!(seen, Seen::Candidate("候选详情页：状态为「待定」".into()));
        assert_eq!(
            decide(CoverageStatus::CandidatePending, &seen),
            Action::Keep
        );
        assert_eq!(
            decide(CoverageStatus::PendingReview, &seen),
            Action::Mark(CoverageStatus::CandidatePending)
        );
    }

    #[test]
    fn candidate_offer_rejected_maps_to_review_rejected() {
        // 青蛙 1119 现场：候选 72 小时过期被站点拒绝（红字“拒绝”），
        // 回访要落审核不通过，不能一直停在候选待审。
        let err = anyhow::Error::new(CandidateOfferPage {
            detail_url: "https://qingwapt.com/offers.php?id=1119&off_details=1".to_string(),
            status: "拒绝".to_string(),
        });
        let seen = seen_from_error(err);
        assert_eq!(seen, Seen::Rejected("候选被拒：状态为「拒绝」".into()));
        // 候选待审 → 审核不通过
        assert_eq!(
            decide(CoverageStatus::CandidatePending, &seen),
            Action::Mark(CoverageStatus::ReviewRejected)
        );
        // 已经是审核不通过就不再改
        assert_eq!(decide(CoverageStatus::ReviewRejected, &seen), Action::Keep);
    }

    #[test]
    fn new_marks_replace_old_ones() {
        // 发种时记了等审核，回访发现站上已经没有这条
        assert_eq!(
            decide(
                CoverageStatus::PendingReview,
                &Seen::Gone("详情页写：没有该ID的种子".into())
            ),
            Action::Mark(CoverageStatus::GoneFromSite)
        );
        // 等审核 → 不通过
        assert_eq!(
            decide(
                CoverageStatus::PendingReview,
                &Seen::Rejected("审核不通过，原因：缺少海报".into())
            ),
            Action::Mark(CoverageStatus::ReviewRejected)
        );
        // 本来在做种的（all_posted 带进来），页面上标着未审 / 不通过
        assert_eq!(
            decide(CoverageStatus::Reseeded, &Seen::Pending("未审".into())),
            Action::Mark(CoverageStatus::PendingReview)
        );
        assert_eq!(
            decide(
                CoverageStatus::Seeding,
                &Seen::Rejected("审核不通过".into())
            ),
            Action::Mark(CoverageStatus::ReviewRejected)
        );
    }

    #[test]
    fn short_chinese_rejection_reason_still_matches_old_banner() {
        // AGSVPT 的退审原因被 <br> 截成“未选择分集标签”，只有 7 个字；
        // 重交时存的是完整两句，回访只看前半句也要认成同一条旧横幅。
        assert!(same_rejection_reason(
            "未选择分集标签",
            "未选择分集标签 请删去简介中的MediaInfo"
        ));
        // 不同的短原因不能因为前缀碰巧相同就放过。
        assert!(!same_rejection_reason("缺少海报", "未选择分集标签"));
        // LongPT 的自动审核会套站点名和“错误”两层标签，也要剥到原因正文。
        assert!(same_rejection_reason(
            "审核不通过，原因：【LongPT种子自动审核】：审核不通过，原因：【错误】：标签错误：【中字】未选择",
            "标签错误：【中字】未选择"
        ));
    }

    #[test]
    fn seeding_check_ignores_stale_rejection_banner_after_fix() {
        // 做种核验也会读详情页；改完重交后页面还挂着旧横幅时，不能把
        // 等审核的格子打回“审核没过”，更不能清掉重交凭据。
        assert!(stale_rejection_banner(
            CoverageStatus::PendingReview,
            "审核不通过，原因：【LongPT种子自动审核】：标签错误：【中字】未选择",
            Some(1_797_040_000),
            Some("标签错误：【中字】未选择")
        ));
        // 新原因要照常打回。
        assert!(!stale_rejection_banner(
            CoverageStatus::PendingReview,
            "缺少海报",
            Some(1_797_040_000),
            Some("标签错误：【中字】未选择")
        ));
        // 没记重交凭据、或当前不是等审核，都不能按旧横幅放过。
        assert!(!stale_rejection_banner(
            CoverageStatus::PendingReview,
            "标签错误：【中字】未选择",
            None,
            Some("标签错误：【中字】未选择")
        ));
        assert!(!stale_rejection_banner(
            CoverageStatus::Seeding,
            "标签错误：【中字】未选择",
            Some(1_797_040_000),
            Some("标签错误：【中字】未选择")
        ));
    }

    #[test]
    fn freshly_fixed_pending_survives_stale_rejection_banner() {
        let now = 1_800_000_000;
        let old_reason = "审核不通过，原因：MediaInfo 残缺";
        let rejected = Seen::Rejected(old_reason.into());
        // 重交时记下了旧文案：之后多久看到同一句，都只当旧横幅
        assert_eq!(
            decide_after_fix(
                CoverageStatus::PendingReview,
                &rejected,
                Some(now - 3_600),
                Some(old_reason),
                now
            ),
            Action::Keep
        );
        assert_eq!(
            decide_after_fix(
                CoverageStatus::PendingReview,
                &rejected,
                Some(now - 30 * 24 * 3600),
                Some(old_reason),
                now
            ),
            Action::Keep
        );
        // 站点换了新退审原因，即使还在宽限期也要打回
        assert_eq!(
            decide_after_fix(
                CoverageStatus::PendingReview,
                &Seen::Rejected("审核不通过，原因：缺少截图".into()),
                Some(now - 3_600),
                Some(old_reason),
                now
            ),
            Action::Mark(CoverageStatus::ReviewRejected)
        );
        // 老记录没有存旧文案：只按 24 小时宽限
        assert_eq!(
            decide_after_fix(
                CoverageStatus::PendingReview,
                &rejected,
                Some(now - 3_600),
                None,
                now
            ),
            Action::Keep
        );
        assert_eq!(
            decide_after_fix(
                CoverageStatus::PendingReview,
                &rejected,
                Some(now - REVIEW_FIX_GRACE_SECS),
                None,
                now
            ),
            Action::Mark(CoverageStatus::ReviewRejected)
        );
        // 没有“改完重交”凭据的新种子，看到退审就立刻记下来
        assert_eq!(
            decide_after_fix(CoverageStatus::PendingReview, &rejected, None, None, now),
            Action::Mark(CoverageStatus::ReviewRejected)
        );
        // 上一轮已把格子打成“审核没过”，人工随后改完重交、旧横幅还没消失：
        // 同一条旧原因要能把格子拉回“等审核”，不能永远卡在没过。
        assert_eq!(
            decide_after_fix(
                CoverageStatus::ReviewRejected,
                &rejected,
                Some(now - 3_600),
                Some(old_reason),
                now
            ),
            Action::Mark(CoverageStatus::PendingReview)
        );
        // 旧凭据只能把“审核没过”拉回等审核，不能把已消失/已在做种的格子复活。
        assert_eq!(
            decide_after_fix(
                CoverageStatus::GoneFromSite,
                &rejected,
                Some(now - 3_600),
                Some(old_reason),
                now
            ),
            Action::Mark(CoverageStatus::ReviewRejected)
        );
        // 站点把同一句退审文案用标签拆开：回访只取到前半句，重交时存的是长句，
        // 两个方向的前缀都算同一条旧横幅（青蛙 S**E** / DTS-HD MA 现场）。
        assert_eq!(
            decide_after_fix(
                CoverageStatus::PendingReview,
                &Seen::Rejected("选择了剧集类别，但是经脚本检查标题未包含".into()),
                Some(now - 30 * 24 * 3600),
                Some("选择了剧集类别，但是经脚本检查标题未包含 S**E**，请再次确认"),
                now
            ),
            Action::Keep
        );
        assert_eq!(
            decide_after_fix(
                CoverageStatus::PendingReview,
                &Seen::Rejected(
                    "标题中检测到【DTS-HD MA】音频关键字，但页面勾选了【Other】，请检查两者是否匹配"
                        .into()
                ),
                Some(now - 30 * 24 * 3600),
                Some("标题中检测到【DTS-HD MA】音频关键字，但页面勾选了【Other】"),
                now
            ),
            Action::Keep
        );
        // 站点把固定前缀一起带出来：`，原因：标题…` 与人工存的 `标题…` 要按同一条算
        assert_eq!(
            decide_after_fix(
                CoverageStatus::PendingReview,
                &Seen::Rejected(
                    "，原因：选择了剧集类别，但是经脚本检查标题未包含 S**E**，请再次确认".into()
                ),
                Some(now - 30 * 24 * 3600),
                Some("选择了剧集类别，但是经脚本检查标题未包含"),
                now
            ),
            Action::Keep
        );
        // 太短的泛化文案不能当前缀吞掉新原因
        assert_eq!(
            decide_after_fix(
                CoverageStatus::PendingReview,
                &Seen::Rejected("审核不通过，原因：缺少截图".into()),
                Some(now - 3_600),
                Some("审核不通过"),
                now
            ),
            Action::Mark(CoverageStatus::ReviewRejected)
        );
    }

    #[test]
    fn clear_page_settles_only_review_cells() {
        for seen in [Seen::Clear, Seen::Approved("通过".into())] {
            for cur in [
                CoverageStatus::PendingReview,
                CoverageStatus::ReviewRejected,
                CoverageStatus::GoneFromSite,
            ] {
                assert_eq!(decide(cur, &seen), Action::Settle, "{cur:?} / {seen:?}");
            }
            for cur in [
                CoverageStatus::Reseeded,
                CoverageStatus::Seeding,
                CoverageStatus::Assisted,
            ] {
                assert_eq!(decide(cur, &seen), Action::Keep, "{cur:?} / {seen:?}");
            }
        }
    }

    #[test]
    fn notes_say_whether_it_keeps_seeding() {
        let n = note_for(CoverageStatus::PendingReview, &Seen::Pending("未审".into()));
        assert!(n.contains("等站点审核") && n.contains("未审"), "{n}");
        assert!(!n.contains("仍在做种"), "{n}");

        let n = note_for(
            CoverageStatus::Seeding,
            &Seen::Rejected("审核不通过，原因：缺少海报或截图".into()),
        );
        assert!(
            n.contains("缺少海报或截图") && n.contains("仍在做种"),
            "{n}"
        );

        let n = note_for(
            CoverageStatus::PendingReview,
            &Seen::Gone("详情页写：没有该ID的种子".into()),
        );
        assert!(n.starts_with("站上已找不到这条种子"), "{n}");
        assert!(!n.contains("），回访"), "别套两层括号：{n}");
    }
}
