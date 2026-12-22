//! GUI 的视图状态与事件类型（纯数据，无逻辑）。
//! 拆出 main.rs 只为可读性：字段语义与内联时期完全一致。

use bsend::report::DraftRow;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Overview,
    PostStats,
    Drafts,
    Autopost,
    Config,
    Diag,
    Help,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Job {
    Scan,
    Prime,
    Round,
    Autopost,
    TestQb,
    PullCookies,
    Refresh,
}

#[derive(Clone)]
pub(crate) struct StatusChip {
    pub(crate) label: &'static str,
    /// 该结论的格子数（图例汇总展示）
    pub(crate) count: usize,
    pub(crate) color: u32,
}

#[derive(Clone)]
pub(crate) struct SiteRow {
    pub(crate) site: String,
    /// qB 真值口径：qB 里带该站 tracker 的内容数（`SiteStats::qb_covered`）
    pub(crate) have: usize,
    /// 缺口 = 全库内容数 − 已有（`SiteStats::qb_missing`）
    pub(crate) gap: usize,
    /// 覆盖率 = 已有 / 全库内容数（`SiteStats::qb_ratio`）
    pub(crate) ratio: f64,
    /// 该站待发草稿数（按目标站展开的草稿条数）
    pub(crate) drafts: usize,
    /// 终态跳过（内容黑名单等，`CoverageStatus::Skipped`）的格子数
    pub(crate) skipped: usize,
    /// 该站各结论的分布（图例与状态分布提示用）
    pub(crate) chips: Vec<StatusChip>,
}

#[derive(Clone)]
pub(crate) struct Snapshot {
    pub(crate) stats: String,
    pub(crate) sites: Vec<SiteRow>,
    pub(crate) drafts: Vec<DraftRow>,
    /// 按站点汇总的已发种数量与最后发种时间（只读两份运行日志）
    pub(crate) post_stats: Vec<bsend::poststats::SitePostStat>,
}

/// 草稿身份参与审阅凭据校验，字段任一变化都不能沿用旧审阅。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct DraftIdentity {
    pub(crate) content_key: String,
    pub(crate) name: String,
    pub(crate) target_site: String,
    pub(crate) source_site: String,
    pub(crate) source_url: String,
}

impl From<&DraftRow> for DraftIdentity {
    fn from(draft: &DraftRow) -> Self {
        Self {
            content_key: draft.content_key.clone(),
            name: draft.name.clone(),
            target_site: draft.target_site.clone(),
            source_site: draft.source_site.clone(),
            source_url: draft.source_url.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ReviewApproval {
    identity: DraftIdentity,
    config_fingerprint: String,
}

impl ReviewApproval {
    fn new(identity: DraftIdentity, config_fingerprint: String) -> Self {
        Self {
            identity,
            config_fingerprint,
        }
    }

    fn matches(&self, identity: &DraftIdentity, config_fingerprint: &str) -> bool {
        self.identity == *identity && self.config_fingerprint == config_fingerprint
    }
}

/// 纯审阅状态；通过的 `ReviewReport` 由视图层与本状态成对保存。
#[derive(Default)]
pub(crate) enum ReviewState {
    #[default]
    NotReviewed,
    Failed,
    Ready(ReviewApproval),
}

impl ReviewState {
    pub(crate) fn approved(identity: DraftIdentity, config_fingerprint: String) -> Self {
        Self::Ready(ReviewApproval::new(identity, config_fingerprint))
    }

    pub(crate) fn can_confirm(&self, identity: &DraftIdentity, config_fingerprint: &str) -> bool {
        matches!(self, Self::Ready(approval) if approval.matches(identity, config_fingerprint))
    }

    /// 校验和消费必须一次完成，确认入口取走报告后不能再次提交。
    pub(crate) fn consume(&mut self, identity: &DraftIdentity, config_fingerprint: &str) -> bool {
        let can_consume = match self {
            Self::Ready(approval) => approval.matches(identity, config_fingerprint),
            Self::NotReviewed | Self::Failed => false,
        };
        if can_consume {
            *self = Self::NotReviewed;
        }
        can_consume
    }
}

pub(crate) enum GuiEvent {
    Log(String),
    Snapshot(Snapshot),
    Busy(bool),
    /// 跑一轮时每格结论（含跳过）计一次，供进度显示
    CellDone,
    /// CookieCloud 拉取合并后通知视图热重载配置
    ReloadConfig,
    ReviewFinished {
        identity: DraftIdentity,
        config_fingerprint: String,
        candidate: bool,
        result: Box<Result<bsend::reseed::ReviewReport, String>>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft() -> DraftRow {
        DraftRow {
            content_key: "content-1".into(),
            name: "Example.2026".into(),
            target_site: "target".into(),
            source_site: "source".into(),
            source_url: "https://source.example/1".into(),
        }
    }

    fn ready_review() -> ReviewState {
        ReviewState::Ready(ReviewApproval::new(
            DraftIdentity::from(&draft()),
            "config-a".into(),
        ))
    }

    #[test]
    fn unreviewed_draft_cannot_be_confirmed() {
        let identity = DraftIdentity::from(&draft());
        let mut state = ReviewState::NotReviewed;
        assert!(!state.can_confirm(&identity, "config-a"));
        assert!(!state.consume(&identity, "config-a"));
    }

    #[test]
    fn failed_review_cannot_be_confirmed() {
        let identity = DraftIdentity::from(&draft());
        let mut state = ReviewState::Failed;
        assert!(!state.can_confirm(&identity, "config-a"));
        assert!(!state.consume(&identity, "config-a"));
    }

    #[test]
    fn config_change_invalidates_review_approval() {
        let identity = DraftIdentity::from(&draft());
        let mut state = ready_review();
        assert!(!state.can_confirm(&identity, "config-b"));
        assert!(!state.consume(&identity, "config-b"));
        assert!(
            state.can_confirm(&identity, "config-a"),
            "失效结果不应消费原凭据"
        );
    }

    #[test]
    fn draft_change_invalidates_review_approval() {
        let mut changed = draft();
        changed.source_url = "https://source.example/2".into();
        let changed_identity = DraftIdentity::from(&changed);
        let mut state = ready_review();
        assert!(!state.can_confirm(&changed_identity, "config-a"));
        assert!(!state.consume(&changed_identity, "config-a"));
    }

    #[test]
    fn current_review_can_only_be_confirmed_once() {
        let identity = DraftIdentity::from(&draft());
        let mut state = ready_review();
        assert!(state.can_confirm(&identity, "config-a"));
        assert!(state.consume(&identity, "config-a"));
        assert!(!state.can_confirm(&identity, "config-a"));
        assert!(!state.consume(&identity, "config-a"));
    }
}
