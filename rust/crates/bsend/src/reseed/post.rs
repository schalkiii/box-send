//! 发后审阅、详情链接定位与发后自检。

use super::compare::*;
use super::*;
use serde_json::{json, Value};

/// 审阅结果：将要提交的全部内容摆出来，不 POST、不落账
pub struct ReviewReport {
    pub info: ReleaseInfo,
    pub preflight: Preflight,
    pub prepared: PreparedUpload,
    /// 站点官方预审（LuckAudit）结论——支持该接口的站才有
    pub audit: Option<AuditVerdict>,
    /// 官方预审没跑通时的原因（只提示，不阻断审阅）
    pub audit_note: Option<String>,
    /// 发布器复用（`run_reseed_reviewed`）；渲染与单测不需要
    pub(crate) carry: Option<ReviewCarry>,
}

impl ReviewReport {
    /// 人看的审阅文本：预检结论 + 官方预审 + 逐字段值（长值截断）
    pub fn render(&self, max: usize) -> String {
        let mut out = String::new();
        out.push_str("==== 转种审阅（只审不发）====\n");
        out.push_str(&format!("提交地址：{}\n", self.prepared.action));
        out.push_str(&format!("预检：{}\n", self.preflight.summary()));
        for e in &self.preflight.errors {
            out.push_str(&format!("  阻断：{e}\n"));
        }
        for w in &self.preflight.warnings {
            out.push_str(&format!("  警告：{w}\n"));
        }
        for f in &self.preflight.fixes {
            out.push_str(&format!("  已自动补：{f}\n"));
        }
        if let Some(w) = &self.prepared.tag_warn {
            out.push_str(&format!("  警告：{w}\n"));
        }
        for n in &self.prepared.select_notes {
            out.push_str(&format!("  选档提示：{n}\n"));
        }
        for g in &self.prepared.required_gaps {
            out.push_str(&format!("  阻断：{g}\n"));
        }
        match (&self.audit, &self.audit_note) {
            (Some(a), _) => {
                out.push_str(&format!(
                    "官方预审（LuckAudit）：{} {}\n",
                    if a.passed { "✅" } else { "❌" },
                    a.summary()
                ));
                for d in &a.details {
                    out.push_str(&format!("  {}\n", d.line()));
                }
                for s in &a.suggestions {
                    out.push_str(&format!("  建议：{s}\n"));
                }
            }
            (None, Some(n)) => out.push_str(&format!("官方预审（LuckAudit）：没跑通（{n}）\n")),
            (None, None) => {}
        }
        if !self.prepared.picked_tags.is_empty() {
            out.push_str(&format!(
                "标签勾选：{}\n",
                self.prepared.picked_tags.join("、")
            ));
        }
        out.push_str(&format!(
            "简介图片：{} 张（按最终提交的简介统计）\n",
            crate::gates::image_count(submitted_descr(&self.prepared, ""))
        ));
        let picks = select_summary(&self.prepared);
        if !picks.is_empty() {
            out.push_str(&format!("选档：{picks}\n"));
        }
        out.push_str("将提交的字段：\n");
        for (n, v) in &self.prepared.fields {
            let masked = mask_field_value(n, v);
            let shown = if std::env::var_os("BSEND_DEBUG_FIELDS").is_some() && n == "descr" {
                masked
            } else {
                truncate_chars(&masked, max)
            };
            out.push_str(&format!("  {n} = {shown}\n"));
        }
        out
    }

    /// 机器可读的审阅结果，给 `bsend preflight --json` 和 GUI 用。
    /// 字段值按字段名脱敏；`max == 0` 表示不截断，凭据字段仍只显示长度。
    pub fn to_json(&self, max: usize) -> Value {
        let fields: Vec<Value> = self
            .prepared
            .fields
            .iter()
            .map(|(name, value)| {
                let redacted = is_secret_field(name);
                let shown = if redacted {
                    mask_field_value(name, value)
                } else if max == 0 {
                    value.clone()
                } else {
                    truncate_chars(value, max)
                };
                json!({"name": name, "value": shown, "redacted": redacted})
            })
            .collect();
        let blockers = self.blockers();
        json!({
            "action": self.prepared.action,
            "formUrl": self.prepared.form_url,
            "ready": blockers.is_empty(),
            "preflight": {
                "ok": self.preflight.ok(),
                "summary": self.preflight.summary(),
            },
            "blockers": blockers,
            "warnings": self.warnings(),
            "fixes": self.preflight.fixes,
            "requiredGaps": self.prepared.required_gaps,
            "tags": self.prepared.picked_tags,
            "images": crate::gates::image_count(submitted_descr(&self.prepared, "")),
            "fields": fields,
            "audit": self.audit_json(),
            "auditNote": self.audit_note,
        })
    }

    /// 真正会阻止提交的项：本地预检错误、必填缺口、官方预审未过。
    /// 不包含“可提交但需留意”的警告。
    fn blockers(&self) -> Vec<String> {
        let mut out = self.preflight.errors.clone();
        for gap in &self.prepared.required_gaps {
            if !out.contains(gap) {
                out.push(gap.clone());
            }
        }
        if let Some(a) = &self.audit {
            if !a.passed {
                let first = a
                    .details
                    .first()
                    .map(|d| d.message.clone())
                    .unwrap_or_default();
                out.push(format!(
                    "官方预审未通过（{}，总分 {}/100）：{first}",
                    a.status, a.total_score
                ));
            }
        }
        out
    }

    fn warnings(&self) -> Vec<String> {
        let mut out = self.preflight.warnings.clone();
        if let Some(w) = &self.prepared.tag_warn {
            out.push(w.clone());
        }
        for n in &self.prepared.select_notes {
            out.push(format!("选档：{n}"));
        }
        if let Some(n) = &self.audit_note {
            out.push(format!("官方预审接口异常：{n}"));
        }
        out
    }

    fn audit_json(&self) -> Value {
        match &self.audit {
            None => Value::Null,
            Some(a) => json!({
                "passed": a.passed,
                "status": a.status,
                "score": a.total_score,
                "errors": a.error_count,
                "warnings": a.warning_count,
                "suspicious": a.suspicious_count,
                "details": a.details.iter().map(|d| json!({
                    "level": d.level,
                    "message": d.message,
                    "score": d.score,
                    "suggestion": d.suggestion,
                })).collect::<Vec<_>>(),
                "suggestions": a.suggestions,
            }),
        }
    }
}

/// 目标站判重结果。`checked=false` 表示这轮没查完，不能当成“站内没有”。
#[derive(Debug, Clone, Default)]
pub struct TargetDuplicateScan {
    pub checked: bool,
    pub hit: Option<TargetDuplicateHit>,
    /// 同片（同名或简介里的译名）但大小不同的其他版本：发布不看画质，
    /// 这些不算重复，只给人工核对用
    pub other_versions: Vec<TargetDuplicateHit>,
    /// 是否真的核对过同片其他版本；false 时只能写“未核对”
    pub other_versions_checked: bool,
    pub other_versions_note: Option<String>,
    /// 站内没搜到、但本地别的内容键已经在目标站有旧记录：真发会在上传前
    /// 被“本地同名内容已有旧记录”拦下。预检要提前露出来，不能报 ready。
    pub local_existing: Option<LocalDuplicateClaim>,
    pub error: Option<String>,
}

/// 本地旧记录认领：同一内容换过内容键，旧格子已经在目标站发布/待审。
#[derive(Debug, Clone)]
pub struct LocalDuplicateClaim {
    pub content_key: String,
    pub status: &'static str,
    pub detail_url: Option<String>,
}

/// 判重命中：先只报告，不自动改覆盖记录、不自动挂回。
#[derive(Debug, Clone)]
pub struct TargetDuplicateHit {
    pub detail_url: String,
    pub title: String,
    /// `imdb` / `name` / `译名`
    pub via: &'static str,
    /// 判重或列为其他版本的原因（制作组/视频/音频差异，或信息不足）
    pub note: Option<String>,
}

/// 发种前检查报告：审阅字段 + 发布门禁 + 目标站判重。
pub struct PreflightReport {
    pub review: ReviewReport,
    pub gates: Vec<crate::gates::GateResult>,
    pub duplicate: TargetDuplicateScan,
}

/// 程序替不了的人工核对项；写进文本和 JSON，避免“预检通过”被当成可以提交。
pub const MANUAL_PREFLIGHT_CHECKS: [&str; 5] = [
    "目标站当前账号权限和临时公告（发布窗口由门禁检查）",
    "站内同片/同剧版本和精确标题（含同名不同版本）",
    "标题技术参数顺序、分类、媒介、编码、分辨率、音频、制作组",
    "源站广告是否洗净、死图是否剪掉、是否达到站点最低图数",
    "实际提交字段（不能只看“预检通过”）",
];

impl PreflightReport {
    pub fn ready(&self) -> bool {
        self.blockers().is_empty()
            && self.duplicate.error.is_none()
            && self.duplicate.hit.is_none()
            && self.duplicate.local_existing.is_none()
    }

    pub fn blockers(&self) -> Vec<String> {
        let mut out = self.review.blockers();
        let audit_failed = self.review.audit.as_ref().is_some_and(|a| !a.passed);
        for gate in &self.gates {
            if gate.verdict == crate::gates::Verdict::Block {
                // 官方预审失败已经在审阅阻断里写过一条，不再重复同样内容。
                if audit_failed && gate.gate.contains("官方预审") {
                    continue;
                }
                let item = format!("门禁 {}：{}", gate.gate, gate.message);
                if !out.contains(&item) {
                    out.push(item);
                }
            }
        }
        if let Some(hit) = &self.duplicate.hit {
            let extra = hit
                .note
                .as_deref()
                .map(|n| format!("；{n}"))
                .unwrap_or_default();
            out.push(format!(
                "目标站已有条目「{}」{}（判重方式：{}{extra}）",
                hit.title, hit.detail_url, hit.via
            ));
        }
        if let Some(local) = &self.duplicate.local_existing {
            let link = local
                .detail_url
                .as_deref()
                .unwrap_or("旧记录没有详情页 URL");
            out.push(format!(
                "本地已有同站旧记录（{}，内容键 {}，{link}）；真发会跳过上传",
                local.status, local.content_key
            ));
        }
        if let Some(err) = &self.duplicate.error {
            out.push(format!("目标站判重未完成：{err}"));
        }
        out
    }

    /// 人看的发种前检查：审阅报告 + 判重 + 门禁 + 仍然必须人工核对的项。
    pub fn render(&self, max: usize) -> String {
        let mut out = self.review.render(max);
        out.push_str("\n==== 发种前检查（只读，不上传）====\n");
        match (&self.duplicate.hit, &self.duplicate.error) {
            (Some(hit), _) => {
                let extra = hit
                    .note
                    .as_deref()
                    .map(|n| format!("；{n}"))
                    .unwrap_or_default();
                out.push_str(&format!(
                    "目标站判重：命中「{}」{}（{}{extra}）\n",
                    hit.title, hit.detail_url, hit.via
                ))
            }
            (None, Some(err)) => out.push_str(&format!("目标站判重：未完成（{err}）\n")),
            (None, None) if self.duplicate.checked => {
                out.push_str("目标站判重：没有命中（按 IMDb/片名 + 大小核对）\n")
            }
            (None, None) => out.push_str("目标站判重：未执行\n"),
        }
        if self.duplicate.hit.is_none() && self.duplicate.checked {
            if !self.duplicate.other_versions.is_empty() {
                out.push_str(&format!(
                    "目标站另有同片其他版本 {} 条（按片名/译名查，不算重复，发布前确认）：\n",
                    self.duplicate.other_versions.len()
                ));
                for hit in &self.duplicate.other_versions {
                    let note = hit
                        .note
                        .as_deref()
                        .map(|n| format!("（{n}）"))
                        .unwrap_or_default();
                    out.push_str(&format!("  - {} {}{note}\n", hit.title, hit.detail_url));
                }
            }
            if !self.duplicate.other_versions_checked {
                if let Some(note) = &self.duplicate.other_versions_note {
                    let partial = !self.duplicate.other_versions.is_empty();
                    out.push_str(&format!(
                        "同片其他版本：未核对{}（{note}）\n",
                        if partial { "完" } else { "" }
                    ));
                }
            }
        }
        if let Some(local) = &self.duplicate.local_existing {
            let link = local
                .detail_url
                .as_deref()
                .unwrap_or("旧记录没有详情页 URL");
            out.push_str(&format!(
                "本地已有同站旧记录：{}（内容键 {}，{link}）；真发会跳过上传\n",
                local.status, local.content_key
            ));
        }
        if !self.gates.is_empty() {
            out.push_str("发布门禁：\n");
            for gate in &self.gates {
                out.push_str(&format!(
                    "  {} {}：{}\n",
                    gate.gate,
                    gate.verdict.as_str(),
                    gate.message
                ));
            }
        }
        out.push_str(&format!(
            "结论：{}\n",
            if self.ready() {
                "自动检查通过，进入人工核对"
            } else {
                "不能提交：先处理上面的阻断项"
            }
        ));
        out.push_str("人工仍需核对：\n");
        for item in MANUAL_PREFLIGHT_CHECKS {
            out.push_str(&format!("  - {item}\n"));
        }
        out
    }

    /// 结构化清单：在审阅 JSON 上补判重、门禁和人工核对项。
    pub fn to_json(&self, max: usize) -> Value {
        let mut value = self.review.to_json(max);
        let Some(obj) = value.as_object_mut() else {
            return value;
        };
        obj.insert("ready".into(), json!(self.ready()));
        obj.insert("blockers".into(), json!(self.blockers()));
        if self.duplicate.hit.is_none()
            && self.duplicate.checked
            && !self.duplicate.other_versions_checked
        {
            if let Some(note) = &self.duplicate.other_versions_note {
                if let Some(list) = obj.get_mut("warnings").and_then(Value::as_array_mut) {
                    list.push(json!(format!("同片其他版本未核对：{note}")));
                }
            }
        }
        obj.insert(
            "gates".into(),
            json!(self
                .gates
                .iter()
                .map(|g| json!({
                    "gate": g.gate,
                    "verdict": g.verdict.as_str(),
                    "message": g.message,
                }))
                .collect::<Vec<_>>()),
        );
        obj.insert(
            "targetDuplicate".into(),
            json!({
                "checked": self.duplicate.checked,
                "hit": self.duplicate.hit.as_ref().map(|hit| json!({
                    "detailUrl": hit.detail_url,
                    "title": hit.title,
                    "via": hit.via,
                    "note": hit.note,
                })),
                "otherVersions": self
                    .duplicate
                    .other_versions
                    .iter()
                    .map(|hit| json!({
                        "detailUrl": hit.detail_url,
                        "title": hit.title,
                        "via": hit.via,
                        "note": hit.note,
                    }))
                    .collect::<Vec<_>>(),
                "otherVersionsChecked": self.duplicate.other_versions_checked,
                "otherVersionsNote": self.duplicate.other_versions_note,
                "localExisting": self.duplicate.local_existing.as_ref().map(|local| json!({
                    "contentKey": local.content_key,
                    "status": local.status,
                    "detailUrl": local.detail_url,
                })),
                "error": self.duplicate.error,
            }),
        );
        obj.insert("manualChecks".into(), json!(MANUAL_PREFLIGHT_CHECKS));
        value
    }
}

/// 只读发种前检查：先走审阅，再查目标站是否已有条目，最后跑发布门禁。
/// 判重失败不冒充“站内没有”，会把 `checked=false` 和原因写进报告。
pub fn preflight_reseed(
    cfg: &Config,
    req: &ReseedRequest,
    log: &mut dyn FnMut(&str),
    throttle: Option<&SiteThrottle>,
    auto_images: bool,
) -> Result<PreflightReport> {
    preflight_reseed_candidate(cfg, req, log, throttle, auto_images, false)
}

/// 候选模式的只读预检：青蛙 `offers.php` 候选字段与普通上传页不同，
/// 预检必须看候选表单和候选最终字段，不能拿普通上传页冒充。
pub fn preflight_reseed_candidate(
    cfg: &Config,
    req: &ReseedRequest,
    log: &mut dyn FnMut(&str),
    throttle: Option<&SiteThrottle>,
    auto_images: bool,
    candidate: bool,
) -> Result<PreflightReport> {
    let review =
        review_reseed_with_options_candidate(cfg, req, log, throttle, auto_images, candidate)?;
    let gates =
        crate::reseed::review_gate_results_candidate(cfg, &req.target_site, &review, candidate);
    let mut duplicate = check_target_duplicate(req, &review, log, throttle);
    if duplicate.checked && duplicate.hit.is_none() {
        // 站内搜索没命中时，再看本地别的内容键有没有同站在册旧记录。
        // 真发在上传前会拦；预检不提前说，就会给一个假的 ready。
        let index = ContentIndex::load(&cfg.coverage_state_path());
        if let Some((key, cell)) = index.same_name_site_coverage(&req.content_key, &req.target_site)
        {
            duplicate.local_existing = Some(LocalDuplicateClaim {
                content_key: key.to_string(),
                status: cell.status.label(),
                detail_url: cell.url.clone(),
            });
        }
    }
    Ok(PreflightReport {
        review,
        gates,
        duplicate,
    })
}

/// IMDb 命中同片后，再用目标条目的总大小区分“同一份文件”和“同片其他版本”。
/// 返回 `None` 表示页面大小读不出，调用方必须按保守口径阻断。
fn imdb_hit_size_differs(
    expected_size: Option<i64>,
    page: &crate::sites::nexusphp::TorrentPage,
) -> Option<bool> {
    let expected = expected_size.filter(|size| *size > 0)?;
    page.size_bytes.map(|actual| {
        !crate::sites::nexusphp::sizes_close_with_slack(actual, expected, page.size_slack_bytes)
    })
}

fn check_target_duplicate(
    req: &ReseedRequest,
    review: &ReviewReport,
    log: &mut dyn FnMut(&str),
    throttle: Option<&SiteThrottle>,
) -> TargetDuplicateScan {
    let Some(carry) = review.carry.as_ref() else {
        return TargetDuplicateScan {
            checked: false,
            error: Some("审阅产物缺少站点载荷，无法判重".into()),
            ..TargetDuplicateScan::default()
        };
    };
    let tgt = &carry.tgt;
    let imdb = review.info.imdb.as_deref();
    log("目标站判重：先看 IMDb/片名…");
    let mut imdb_other_versions: Vec<TargetDuplicateHit> = Vec::new();
    match target_has_imdb(tgt, imdb, &review.info.name, throttle, log) {
        Ok(Some((detail_url, title))) => {
            // IMDb 区按条目/片名命中，只能说明是同片；是否同一份文件还要看总大小。
            // 同名不同总大小就是不同版本（例如 gtk 的 105.15 GB 与本地 95.10 GiB），
            // 不能被 IMDb 命中直接拦成“站内已有”，否则允许其他版本的规则形同虚设。
            if let Some(t) = throttle {
                if !t.acquire(&tgt.site_id, BudgetKind::Search) {
                    return TargetDuplicateScan {
                        checked: false,
                        error: Some("目标站检索预算用完".into()),
                        ..TargetDuplicateScan::default()
                    };
                }
            }
            match tgt.fetch_torrent_page(&detail_url) {
                Ok(page) => match imdb_hit_size_differs(carry.page.size_bytes, &page) {
                    Some(true) => {
                        let actual = page.size_bytes.unwrap_or_default();
                        let expected = carry.page.size_bytes.unwrap_or_default();
                        log(&format!(
                            "目标站 IMDb 命中同名条目，但总大小不同（目标站 {actual} 字节，本地 {expected} 字节），按其他版本继续：{title} {detail_url}"
                        ));
                        imdb_other_versions.push(TargetDuplicateHit {
                            detail_url,
                            title,
                            via: "imdb",
                            note: Some(format!(
                                "总大小不同（目标站 {actual} 字节，本地 {expected} 字节），不是同一份文件"
                            )),
                        });
                    }
                    Some(false) => {
                        log(&format!("目标站判重命中（IMDb）：{title} {detail_url}"));
                        return TargetDuplicateScan {
                            checked: true,
                            hit: Some(TargetDuplicateHit {
                                detail_url,
                                title,
                                via: "imdb",
                                note: None,
                            }),
                            ..TargetDuplicateScan::default()
                        };
                    }
                    None => {
                        // 详情页大小读不出来时不能猜成“不同版本”，保持原来的阻断口径。
                        log(&format!(
                            "目标站判重命中（IMDb，详情页大小读不出，按可能重复处理）：{title} {detail_url}"
                        ));
                        return TargetDuplicateScan {
                            checked: true,
                            hit: Some(TargetDuplicateHit {
                                detail_url,
                                title,
                                via: "imdb",
                                note: Some("详情页总大小读不出，未确认是否同一份文件".into()),
                            }),
                            ..TargetDuplicateScan::default()
                        };
                    }
                },
                Err(e) => {
                    let error = format!("IMDb 命中详情页读取失败：{e:#}");
                    log(&format!("目标站判重失败（IMDb）：{error}"));
                    return TargetDuplicateScan {
                        checked: false,
                        error: Some(error),
                        ..TargetDuplicateScan::default()
                    };
                }
            }
        }
        Ok(None) => {}
        Err(e) => {
            let error = format!("{e:#}");
            log(&format!("目标站判重失败（IMDb）：{error}"));
            return TargetDuplicateScan {
                checked: false,
                error: Some(error),
                ..TargetDuplicateScan::default()
            };
        }
    }
    let mut gate = || throttle.is_none_or(|t| t.acquire(&req.target_site, BudgetKind::Search));
    let scan = match tgt.search_sized(
        &review.info.name,
        &review.info.subtitle,
        // 判重按同大小做最后一道筛。站内标题常把技术参数换序
        // （`Collection Bluray 1080p` vs `Collection 1080p Bluray`），
        // 严格归一化互含会漏掉；这里允许词元容忍，但大小必须仍在
        // 0.01 个显示单位内，关键编码/分辨率字元对不上仍不命中。
        true,
        imdb.unwrap_or(""),
        carry.page.size_bytes,
        &mut gate,
    ) {
        Ok(SearchOutcome::Hit(hit)) => {
            log(&format!(
                "目标站判重命中（片名）：{} {}",
                hit.title, hit.detail_url
            ));
            TargetDuplicateScan {
                checked: true,
                hit: Some(TargetDuplicateHit {
                    detail_url: hit.detail_url,
                    title: hit.title,
                    via: "name",
                    note: None,
                }),
                ..TargetDuplicateScan::default()
            }
        }
        Ok(SearchOutcome::Miss) => {
            log("目标站判重：没有命中");
            TargetDuplicateScan {
                checked: true,
                ..TargetDuplicateScan::default()
            }
        }
        Ok(SearchOutcome::BudgetExhausted) => TargetDuplicateScan {
            checked: false,
            error: Some("目标站检索预算用完".into()),
            ..TargetDuplicateScan::default()
        },
        Err(e) => {
            let error = format!("{e:#}");
            log(&format!("目标站判重失败（片名）：{error}"));
            TargetDuplicateScan {
                checked: false,
                error: Some(error),
                ..TargetDuplicateScan::default()
            }
        }
    };
    // 判重命中就不必再列其他版本；没命中时再查一次，避免把同片不同版本漏给人工。
    // 先按发布名查；简介里有译名时再按译名补查（英文站常用英文名，发布名对不上）。
    if scan.hit.is_some() || !scan.checked {
        return scan;
    }
    let aliases = alternate_titles(&review.info.descr);
    let mut names = vec![review.info.name.clone()];
    names.extend(aliases.iter().cloned());
    if !aliases.is_empty() {
        log(&format!(
            "同片其他版本：除发布名外再按译名查 {} 个（{}）",
            aliases.len(),
            aliases.join(" / ")
        ));
    }
    let other = tgt.search_other_versions(
        &names,
        &review.info.subtitle,
        carry.page.size_bytes,
        &mut gate,
    );
    let local = ReleaseTraits::from_release(&review.info);
    let mut versions: Vec<TargetDuplicateHit> = imdb_other_versions;
    for hit in &other.versions {
        if versions.iter().any(|v| v.detail_url == hit.detail_url) {
            continue;
        }
        let candidate = ReleaseTraits::from_title(&hit.title);
        let note = match compare_release(&local, &candidate) {
            SameRelease::Same => Some("制作组/视频/音频与源一致".to_string()),
            SameRelease::Different(reason) => Some(reason),
            SameRelease::Unknown(reason) => Some(format!("信息不足：{reason}")),
        };
        versions.push(TargetDuplicateHit {
            detail_url: hit.detail_url.clone(),
            title: hit.title.clone(),
            via: "name",
            note,
        });
    }
    // 大小只认 0.01 个显示单位内的；即便大小相同，也要制作组、视频、音频
    // 都一致才判重复。制作组不同（如 Psaro vs Fury@HDSky）就是另一个版本。
    let mut duplicate: Option<TargetDuplicateHit> = None;
    for hit in &other.same_size {
        let candidate = ReleaseTraits::from_title(&hit.title);
        match compare_release(&local, &candidate) {
            SameRelease::Same => {
                log(&format!(
                    "目标站判重命中（译名，大小在 0.01 GB 内，制作组/视频/音频一致）：{} {}",
                    hit.title, hit.detail_url
                ));
                duplicate = Some(TargetDuplicateHit {
                    detail_url: hit.detail_url.clone(),
                    title: hit.title.clone(),
                    via: "译名",
                    note: Some(format!(
                        "制作组 {}、视频 {}、音频 {} 一致",
                        local.group.as_deref().unwrap_or("?"),
                        local.video.as_deref().unwrap_or("?"),
                        local.audio.as_deref().unwrap_or("?")
                    )),
                });
                break;
            }
            SameRelease::Different(reason) => {
                log(&format!(
                    "同片其他版本（大小相同但特征不同）：{} {}（{reason}）",
                    hit.title, hit.detail_url
                ));
                if let Some(v) = versions.iter_mut().find(|v| v.detail_url == hit.detail_url) {
                    v.note = Some(reason);
                } else {
                    versions.push(TargetDuplicateHit {
                        detail_url: hit.detail_url.clone(),
                        title: hit.title.clone(),
                        via: "译名",
                        note: Some(reason),
                    });
                }
            }
            SameRelease::Unknown(reason) => {
                log(&format!(
                    "同片其他版本（大小相同但信息不足，不判重复）：{} {}（{reason}）",
                    hit.title, hit.detail_url
                ));
                if let Some(v) = versions.iter_mut().find(|v| v.detail_url == hit.detail_url) {
                    v.note = Some(format!("信息不足：{reason}"));
                } else {
                    versions.push(TargetDuplicateHit {
                        detail_url: hit.detail_url.clone(),
                        title: hit.title.clone(),
                        via: "译名",
                        note: Some(format!("信息不足：{reason}")),
                    });
                }
            }
        }
    }
    versions.truncate(5);
    if let Some(hit) = duplicate {
        versions.retain(|v| v.detail_url != hit.detail_url);
        return TargetDuplicateScan {
            checked: true,
            hit: Some(hit),
            other_versions: versions,
            other_versions_checked: other.checked,
            other_versions_note: other.note,
            ..scan
        };
    }
    if let Some(note) = &other.note {
        log(&format!("同片其他版本未核对：{note}"));
    } else {
        log(&format!("同片其他版本：{} 条（不算重复）", versions.len()));
    }
    TargetDuplicateScan {
        checked: true,
        other_versions: versions,
        other_versions_checked: other.checked,
        other_versions_note: other.note,
        ..scan
    }
}

/// 审阅渲染的字段脱敏：按**字段名**判定（不按值猜），命中凭据类一律隐藏，
/// 只保留「有这个字段 + 长度」，审阅仍能确认 passkey 等是否透传成功。
/// 泄漏面：render/dump_fields/JSON 会进终端、GUI 日志与反馈截图，passkey 等同账号凭据。
pub(super) fn is_secret_field(name: &str) -> bool {
    const SECRET_HINTS: [&str; 8] = [
        "passkey", "token", "auth", "cookie", "secure", "uid", "secret", "password",
    ];
    let n = name.to_ascii_lowercase();
    SECRET_HINTS.iter().any(|h| n.contains(h))
}

pub(super) fn mask_field_value(name: &str, value: &str) -> String {
    if is_secret_field(name) {
        format!("<已隐藏 len={}>", value.len())
    } else {
        value.to_string()
    }
}

/// 长值截断（按字符切，中文不切半个）
pub(super) fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let head: String = s.chars().take(max).collect();
    format!("{head}…（共 {} 字节）", s.len())
}

/// 审阅一条龙：源页解析 → 预检 → 构造上传字段，但不 POST。
/// 预检不通过也照常返回报告（审阅就是要看清问题），调用方看 `preflight.ok()`。
/// `throttle` 给 autopost 用：源页/上传页/官方预审都是真实站点请求，必须领号；
/// 单条人工审阅传 `None`（没有共享节流器，不额外限速）。
pub fn review_reseed(
    cfg: &Config,
    req: &ReseedRequest,
    log: &mut dyn FnMut(&str),
    throttle: Option<&SiteThrottle>,
) -> Result<ReviewReport> {
    review_reseed_with_options(cfg, req, log, throttle, false)
}

/// 自动截图只在最终简介图片不足目标站底线时补；没有硬性底线的站也至少
/// 留 3 张。源图已经够用时不能再无条件抽三张、重复上传图床。
pub(crate) fn needs_auto_screenshots(
    target_site: &str,
    final_images: usize,
    all_pruned: bool,
) -> bool {
    let wanted = crate::gates::image_floor(target_site).unwrap_or(0).max(3);
    final_images < wanted || all_pruned
}

/// LongPT 海报硬检查：第一张图必须像竖版/方图海报；横版截图或打不开就补
/// `required_gaps`。只针对 LongPT，其他站不额外发图床请求。
pub(super) fn check_longpt_poster(site_id: &str, referer: &str, prepared: &mut PreparedUpload) {
    if site_id != "longpt" {
        return;
    }
    if prepared
        .required_gaps
        .iter()
        .any(|gap| gap.contains("LongPT 首图不是竖版"))
    {
        return;
    }
    let descr = submitted_descr(prepared, "").to_string();
    let images = form::image_urls_from_descr(&descr);
    let Some(first) = images.first() else {
        return;
    };
    let looks_like_poster = form::ImageProbe::new(referer)
        .map(|probe| probe.poster_like(first))
        .unwrap_or(true);
    if !looks_like_poster {
        prepared.required_gaps.push(
            "LongPT 首图不是竖版/方图海报（像横版截图或打不开）：请把海报/封面放第一张再发".into(),
        );
    }
}

/// 审阅时是否先准备本地截图。自动发种的真实轮次传 true；演练/人工审阅传 false，
/// 避免只看字段时也去上传图床。
pub fn review_reseed_with_options(
    cfg: &Config,
    req: &ReseedRequest,
    log: &mut dyn FnMut(&str),
    throttle: Option<&SiteThrottle>,
    auto_images: bool,
) -> Result<ReviewReport> {
    review_reseed_with_options_candidate(cfg, req, log, throttle, auto_images, false)
}

/// 同 `review_reseed_with_options`，但允许候选模式：青蛙 `offers.php?add_offer=1`
/// 这类单独候选表单必须用候选上传准备，普通上传页有种子文件框，字段对不上候选页。
pub fn review_reseed_with_options_candidate(
    cfg: &Config,
    req: &ReseedRequest,
    log: &mut dyn FnMut(&str),
    throttle: Option<&SiteThrottle>,
    auto_images: bool,
    candidate: bool,
) -> Result<ReviewReport> {
    if let Some(t) = throttle {
        if !t.acquire(&req.source_site, BudgetKind::Source) {
            bail!("审阅预算用完（源站定位），本轮跳过该草稿");
        }
    }
    let mut rel = prepare_released(cfg, req, log, auto_images, candidate)?;
    if let Some(t) = throttle {
        if !t.acquire(&req.target_site, BudgetKind::Search) {
            bail!("审阅预算用完（目标站上传页），本轮跳过该草稿");
        }
    }
    log("抓目标站上传表单，构造提交字段…");
    let rules = cfg.coverage.rules_for(&req.target_site);
    let mut prepared = if candidate {
        prepare_upload_candidate_with_config(cfg, &rel.tgt, &rel.info)?
    } else {
        prepare_upload_with_config(cfg, &rel.tgt, &rel.info)?
    };
    prepare_category_fields(&rel.tgt, &mut prepared, &rel.info, &rules);
    let ctx = DescrOrderCtx {
        source_label: rel.src.site_name.clone(),
        source_url: req.source_url.clone(),
        target_label: rel.tgt.site_name.clone(),
        info: rel.info.clone(),
    };
    apply_site_rules(&mut prepared, &rules, Some(&ctx));
    enforce_chinese_sub_tag(&mut prepared, &rel.info, &req.target_site);
    super::upload::refresh_offers_form_fields(&mut prepared);
    // 自动截图原先只在“完全没有清单”时触发；源图被剪死图后可能只剩 1–2 张，
    // 这时清单存在但图片仍低于站点底线。审阅阶段按最终提交字段再查一次，
    // 只重抽自动清单（auto: true），手工清单保留不动，避免覆盖人工挑图。
    if auto_images {
        let final_images = crate::gates::image_count(submitted_descr(&prepared, ""));
        let all_pruned = prepared
            .required_gaps
            .iter()
            .any(|gap| gap.contains("简介图片全被剪掉"));
        if needs_auto_screenshots(&req.target_site, final_images, all_pruned) {
            let wanted = crate::gates::image_floor(&req.target_site)
                .unwrap_or(0)
                .max(3);
            let override_info = extra_images_for(cfg, &req.content_key);
            let auto_owned = match &override_info {
                None => true,
                Some((_, _, _, auto)) => *auto,
            };
            if !auto_owned {
                log("自动补图跳过：已有手工截图清单，保留手工图，图片不足交给门禁拦截");
            } else {
                log(&format!(
                    "图片不足：最终 {final_images} 张（自动补图目标 {wanted} 张），尝试重新抽帧补图"
                ));
                match ensure_screenshots(cfg, req, &rel.info, log) {
                    Ok(true) => {
                        if apply_image_override(cfg, req, &mut rel.info, log) {
                            log("补图后重新构造提交字段…");
                            prepared = if candidate {
                                prepare_upload_candidate_with_config(cfg, &rel.tgt, &rel.info)?
                            } else {
                                prepare_upload_with_config(cfg, &rel.tgt, &rel.info)?
                            };
                            prepare_category_fields(&rel.tgt, &mut prepared, &rel.info, &rules);
                            // ctx 里存的是补图前的 info；段序/海报前置等规则必须看新简介，
                            // 否则会把刚注入的截图按旧简介重排掉。
                            let refreshed_ctx = DescrOrderCtx {
                                source_label: rel.src.site_name.clone(),
                                source_url: req.source_url.clone(),
                                target_label: rel.tgt.site_name.clone(),
                                info: rel.info.clone(),
                            };
                            apply_site_rules(&mut prepared, &rules, Some(&refreshed_ctx));
                            enforce_chinese_sub_tag(&mut prepared, &rel.info, &req.target_site);
                            super::upload::refresh_offers_form_fields(&mut prepared);
                        } else {
                            log("补图后截图清单仍为空，保留原提交字段");
                        }
                    }
                    Ok(false) => log("自动补图没有执行（自动截图开关关闭），保留原提交字段"),
                    Err(e) => log(&format!("自动补图失败：{e:#}")),
                }
            }
        }
    }
    // 必填缺口 / 图片全剪这类本地硬阻断要计入预检结论，不能只在字段列表下面提示。
    // LongPT 站规要求有海报/封面；第一张图不能是横版截图冒充，这里实际抓图读宽高
    // （与自动截图保留海报的判断一致），是横版或打不开就补硬缺口，门禁会拦。
    check_longpt_poster(&req.target_site, rel.tgt.base.as_str(), &mut prepared);
    for gap in &prepared.required_gaps {
        rel.preflight.errors.push(gap.clone());
    }
    log(&format!(
        "审阅完成：{} 个字段 → {}（未提交）",
        prepared.fields.len(),
        prepared.action
    ));
    // 站点官方预审（LuckAudit）：把将要提交的字段交给站方打分，结论进审阅报告
    let (audit, audit_note) = if pre_audit_supported(&prepared.form_html) {
        if let Some(t) = throttle {
            if !t.acquire(&req.target_site, BudgetKind::Search) {
                bail!("审阅预算用完（官方预审），本轮跳过该草稿");
            }
        }
        log("调用站点官方预审（LuckAudit）…");
        match run_pre_audit(&rel.tgt, &rel.info, &prepared) {
            Ok(v) => {
                log(&format!("官方预审：{}", v.summary()));
                for d in &v.details {
                    log(&format!("官方预审·{}", d.line()));
                }
                (Some(v), None)
            }
            Err(e) => {
                let note = format!("{e:#}");
                log(&format!("官方预审接口异常（{note}），审阅里只做提示"));
                (None, Some(note))
            }
        }
    } else {
        (None, None)
    };
    Ok(ReviewReport {
        info: rel.info,
        preflight: rel.preflight,
        prepared,
        audit,
        audit_note,
        carry: Some(ReviewCarry {
            src: rel.src,
            tgt: rel.tgt,
            page: rel.page,
        }),
    })
}

// ---------------- 发后自检 ----------------

/// 发后自检：重读新种详情页，核对标题 / MediaInfo / 条目链接真的落上了。
/// 只出警告不推翻上传结论（抓不到页面也算一条警告）。
/// 标题归一化：大小写 + 非字母数字统一成点（站点常把 `.`/空格互换写法）
/// 目标站 IMDb 区判重：很多站按条目判重（同片不同版本也算 existed）。
/// 返回 (详情页链接, 页面标题)；无 IMDb/无命中返回 None。
pub(super) fn target_has_imdb(
    target: &NexusPhp,
    imdb: Option<&str>,
    expected_name: &str,
    throttle: Option<&SiteThrottle>,
    log: &mut dyn FnMut(&str),
) -> Result<Option<(String, String)>> {
    let Some(tt) = imdb else {
        return Ok(None);
    };
    if !tt.starts_with("tt") {
        return Ok(None);
    }
    // IMDb 判重也是检索请求：必须和后面的片名检索共用同一份站点节奏。
    // 之前绕过节流直接抓，hdtime 这类「两次搜索必须隔 60 秒」的站会被
    // 第二次请求打成「访问过于频繁」，预检永远停在判重。
    if let Some(t) = throttle {
        if !t.acquire(&target.site_id, BudgetKind::Search) {
            return Err(anyhow!("目标站检索预算用完"));
        }
    }
    let url = format!(
        "{}/torrents.php?search={}&search_area=4&notnewword=1",
        target.base.as_str().trim_end_matches('/'),
        tt
    );
    let html = match target.fetch_search_html(&url) {
        Ok(h) => h,
        Err(e) => {
            log(&format!("IMDb 区判重失败：{e:#}"));
            return Err(e);
        }
    };
    // HTTP 200 也可能是限流/人机验证提示页。这里不认出来，会把「被拦」
    // 当成「IMDb 区没有」，紧接着的片名搜索再撞限流，报告只剩后半句。
    if let Some(notice) = crate::sites::nexusphp::block_notice(&html) {
        if let Some(t) = throttle {
            t.note_rate_limited(&target.site_id);
        }
        return Err(anyhow!("IMDb 区判重被拦（{notice}）：{url}"));
    }
    // 只认搜索结果锚点：<a title="..." href="details.php?id=N...">。
    // 侧栏/用户信息里也有 details.php?id=，不能当判重结果（曾误抓 id=10230）；
    // 侧栏推荐位还可能带 title（13city 的 “Old Fox”），所以还要复核标题。
    Ok(first_imdb_hit(&html, &target.base, expected_name))
}

/// 从 IMDb 搜索页里取第一条与发布名对得上的详情链接。
pub(super) fn first_imdb_hit(
    html: &str,
    base: &Url,
    expected_name: &str,
) -> Option<(String, String)> {
    let lower = html.to_ascii_lowercase();
    let mut from = 0usize;
    while let Some(p) = lower[from..].find("<a") {
        let start = from + p;
        let end = html[start..]
            .find('>')
            .map(|j| start + j + 1)
            .unwrap_or(html.len());
        let tag = &html[start..end];
        if let Some(href) = attr(tag, "href") {
            let path = href.split(['?', '#']).next().unwrap_or("");
            let last_seg = path.rsplit('/').next().unwrap_or("");
            if last_seg == "details.php" {
                let Some(pos) = href.find("details.php?id=") else {
                    from = end;
                    continue;
                };
                let after = &href[pos + "details.php?id=".len()..];
                let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
                if !digits.is_empty() {
                    let detail = format!(
                        "{}/details.php?id={digits}",
                        base.as_str().trim_end_matches('/')
                    );
                    let title = attr(tag, "title").unwrap_or_default().to_string();
                    // 侧栏/推荐位也会出现带 title 的 details.php 锚点（例如 13city
                    // 推荐“Old Fox”），只按路径过滤会把它们误当判重命中；这里必须
                    // 再用发布名复核，名称对不上就当没搜到。
                    if !title.is_empty() && search_names_match(&title, expected_name, false) {
                        return Some((detail, title));
                    }
                }
            }
        }
        from = end;
    }
    None
}

// ---------------- 发后定位（只认上传回包自带链接，不做站内检索） ----------------

/// 上传回包里解析出的链接：详情页与下载直链各取首条。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PostedLinks {
    pub detail: Option<String>,
    pub download: Option<String>,
}

pub(super) fn collect_id_links(
    haystack: &str,
    base: &Url,
    marker: &str,
    out: &mut Vec<(String, String)>,
) {
    let mut rest = haystack;
    while let Some(p) = rest.find(marker) {
        // `userdetails.php?id=` 里也包含 `details.php?id=`：marker 前面还是字母
        // 或下划线时说明它是更长的文件名，不能当种子详情链接。
        if rest[..p]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
        {
            rest = &rest[p + marker.len()..];
            continue;
        }
        let after = &rest[p + marker.len()..];
        let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            let href = format!("{marker}{digits}");
            // details 链接要躲过 userdetails.php?id= 这类用户主页锚（前缀守卫）
            if marker == "details.php?id=" && !is_detail_href(&href) {
                rest = after;
                continue;
            }
            let u = resolve_url(&href, base);
            if !out.iter().any(|(id, url)| id == &digits && url == &u) {
                out.push((digits, u));
            }
        }
        rest = after;
    }
}

/// 从上传回包正文与最终跳转 URL 提取 `details.php?id=` / `download.php?id=` 链接。
/// 纯解析：不发检索请求、不读「我发布的列表」（QB-TRUTH-MODE §6）。
///
/// 成功页常把侧边栏/相关推荐里的旧种一起带上，不能盲取第一条。取链接的顺序：
/// 1. 最终跳转 URL 是详情页 → 以它为准；下载链接只在 id 对得上时才用；
/// 2. 正文里详情和下载链接 id 相同 → 用这一对；
/// 3. 只有唯一详情或唯一下载 → 用唯一的一个；
/// 4. 多个链接但 id 对不上 → 两个都留空，交给 `posted_unresolved` 人工确认，
///    宁可不挂也不能把旧种挂进 qB。
pub fn extract_posted_links(body: &str, final_url: &str, base: &Url) -> PostedLinks {
    let mut body_details: Vec<(String, String)> = Vec::new();
    let mut body_downloads: Vec<(String, String)> = Vec::new();
    collect_id_links(body, base, "details.php?id=", &mut body_details);
    collect_id_links(body, base, "download.php?id=", &mut body_downloads);

    let mut final_details: Vec<(String, String)> = Vec::new();
    let mut final_downloads: Vec<(String, String)> = Vec::new();
    collect_id_links(final_url, base, "details.php?id=", &mut final_details);
    collect_id_links(final_url, base, "download.php?id=", &mut final_downloads);

    if let Some((fid, furl)) = final_details.first() {
        if let Some((_, durl)) = final_downloads
            .iter()
            .chain(body_downloads.iter())
            .find(|(id, _)| id == fid)
        {
            return PostedLinks {
                detail: Some(furl.clone()),
                download: Some(durl.clone()),
            };
        }
        return PostedLinks {
            detail: Some(furl.clone()),
            download: None,
        };
    }
    if let [(did, durl)] = final_downloads.as_slice() {
        if let Some((_, detail)) = body_details.iter().find(|(id, _)| id == did) {
            return PostedLinks {
                detail: Some(detail.clone()),
                download: Some(durl.clone()),
            };
        }
        return PostedLinks {
            detail: None,
            download: Some(durl.clone()),
        };
    }

    // 正文里 id 对得上的详情/下载对。唯一一对才可信。
    let pairs: Vec<_> = body_downloads
        .iter()
        .filter_map(|d| {
            body_details
                .iter()
                .find(|(id, _)| id == &d.0)
                .map(|detail| (detail, d))
        })
        .collect();
    if let [(detail, download)] = pairs.as_slice() {
        return PostedLinks {
            detail: Some(detail.1.clone()),
            download: Some(download.1.clone()),
        };
    }
    if !pairs.is_empty() {
        return PostedLinks::default();
    }

    // 只有一类链接时，唯一的那条还能用；多条就分不清新旧。
    if body_downloads.is_empty() && body_details.len() == 1 {
        return PostedLinks {
            detail: Some(body_details[0].1.clone()),
            download: None,
        };
    }
    if body_details.is_empty() && body_downloads.len() == 1 {
        return PostedLinks {
            detail: None,
            download: Some(body_downloads[0].1.clone()),
        };
    }
    PostedLinks::default()
}

/// 发后定位的站内检索兜底：按发布名 + 本地总大小找刚发布的新种。
///
/// 只在 takeupload.php 回包/跳转没有给出详情或下载链接时使用。命中后先核对详情页标题，
/// 再核对详情页大小（结果行大小解析不出来时也要过这一关），最后只下载站点生成的
/// `.torrent`；不会拿本地上传构造的种子顶替站种，避免把审核没过的废种挂进 qB。
/// `held` 是出参：候选页面找到了、但站点因为审核没放行不给下载时，记下（详情页，审核结论），
/// 调用方据此落“等站点审核”，而不是“定位不到新种”。
pub(super) fn locate_posted_by_search(
    tgt: &NexusPhp,
    info: &ReleaseInfo,
    expected_size: Option<i64>,
    relaxed_retry: bool,
    throttle: &SiteThrottle,
    log: &mut dyn FnMut(&str),
    held: &mut Option<(String, ReviewMark, String)>,
) -> Option<(String, Vec<u8>)> {
    let expected_title = form::title_for_site(info, &tgt.site_id);
    for relaxed in [false, true] {
        if relaxed && !relaxed_retry {
            break;
        }
        let mut gate = || throttle.acquire(&tgt.site_id, BudgetKind::Search);
        let outcome = match tgt.search_sized(
            &expected_title,
            "",
            relaxed,
            info.imdb.as_deref().unwrap_or(""),
            expected_size,
            &mut gate,
        ) {
            Ok(SearchOutcome::Hit(h)) => h,
            Ok(SearchOutcome::Miss) => continue,
            Ok(SearchOutcome::BudgetExhausted) => {
                log("发后定位·检索预算用完，转 posted_unresolved");
                return None;
            }
            Err(e) => {
                log(&format!("发后定位·站内检索失败（{e:#}）"));
                return None;
            }
        };

        if !throttle.acquire(&tgt.site_id, BudgetKind::Search) {
            log("发后定位·详情页预算用完，转 posted_unresolved");
            return None;
        }
        let page = match tgt.fetch_torrent_page(&outcome.detail_url) {
            Ok(p) => p,
            Err(e) => {
                log(&format!("发后定位·候选详情页读不下来（{e:#}）"));
                continue;
            }
        };
        let page_title = strip_site_title_badges(&page.name);
        if !search_names_match(page_title, &expected_title, true)
            && norm_post_title(page_title) != norm_post_title(&expected_title)
        {
            log(&format!(
                "发后定位·候选标题不符：页面「{}」，期望「{}」",
                page.name, expected_title
            ));
            continue;
        }
        if let Some(expected) = expected_size {
            match page.size_bytes {
                Some(actual)
                    if !sizes_close_with_slack(actual, expected, page.size_slack_bytes) =>
                {
                    log(&format!(
                        "发后定位·候选大小不符：页面 {} 字节，期望 {} 字节",
                        actual, expected
                    ));
                    continue;
                }
                None => log("发后定位·详情页大小解析不到，继续用 pieces 核对"),
                _ => {}
            }
        }

        if !throttle.acquire(&tgt.site_id, BudgetKind::Search) {
            log("发后定位·下载预算用完，转 posted_unresolved");
            return None;
        }
        match tgt.download_torrent(&page, &outcome.detail_url) {
            Ok(data) => {
                log(&format!(
                    "发后定位·站内检索命中：{}（{}）",
                    outcome.detail_url, page.name
                ));
                return Some((outcome.detail_url, data));
            }
            Err(e) => match site_review_hold(&e) {
                // 新种找到了，只是站点要先审才给下载：这就是刚发的那条，记下交给调用方落格
                Some((mark, why)) => {
                    *held = Some((outcome.detail_url.clone(), mark, why));
                    return None;
                }
                None => log(&format!("发后定位·候选站点种下载失败（{e:#}）")),
            },
        }
    }
    None
}

/// 下载失败是不是因为站点审核没放行（`SiteNotice`，且提示里认出了审核结论）。
/// “通过”不算：站点标着通过却不给下载，那是别的问题，走普通的下载失败路径。
pub(super) fn site_review_hold(err: &anyhow::Error) -> Option<(ReviewMark, String)> {
    err.downcast_ref::<SiteNotice>()?
        .review
        .clone()
        .filter(|(m, _)| *m != ReviewMark::Approved)
}

/// 站点收下了种子，但审核没放行（要先审，或已经判了不通过）：拿不到站点种子，挂不了 qB。
/// 这不是发种失败：不记 failed、不进失败冷却、不重发（重发只会得到重复种）；
/// 落专门的格子，等回访（`bsend followup` / 自动发种每轮开头）收尾。
pub(super) fn review_hold_outcome(
    index: &mut ContentIndex,
    key: &str,
    site: &str,
    url: Option<String>,
    mark: ReviewMark,
    why: &str,
    log: &mut dyn FnMut(&str),
) -> Result<ReseedOutcome> {
    let (status, note) = match mark {
        ReviewMark::Pending => (
            CoverageStatus::PendingReview,
            format!("站上已发布，等站点审核（站点原话：{why}）；审完前拿不到站点种子，没挂回 qB"),
        ),
        ReviewMark::Candidate => (
            CoverageStatus::CandidatePending,
            format!(
                "候选已提交，等站点审核（站点原话：{why}）；候选通过前拿不到站点种子，没挂回 qB"
            ),
        ),
        ReviewMark::Rejected => (
            CoverageStatus::ReviewRejected,
            format!("站点审核没过（{why}）；没挂回 qB。改简介或种子后在站上处理，程序不重发"),
        ),
        // site_review_hold 已经把“通过”滤掉了；真走到这里，说明不是审核在等，按原文记下来让人看
        ReviewMark::Approved => (
            CoverageStatus::ReviewPending,
            format!("posted_unresolved：站点页面标着“通过”却不给下载（{why}），待人工确认；勿重发"),
        ),
    };
    log(&format!("站点审核·{}：{}", status.label(), note));
    write_cell(index, key, site, status, url.clone(), &note);
    index.save()?;
    Ok(ReseedOutcome::Duplicate(DuplicateOutcome {
        mounted: false,
        status,
        url,
        note,
    }))
}

/// 站点让下载、种子也挂回 qB 在做种了，但页面上还标着审核结论（tey：`title="未审"`；
/// 麒麟：“审核不通过，原因：…”）。做种不受影响，可这条种子留不留得下来要看审核，
/// 所以格子按审核结论落，等回访收尾。
#[allow(clippy::too_many_arguments)] // 内部管道：格子写入需要的键、站点、地址、审核结论、做种状态和日志都要显式传入
pub(super) fn review_seeding_outcome(
    index: &mut ContentIndex,
    key: &str,
    site: &str,
    detail_url: &str,
    mark: ReviewMark,
    why: &str,
    seeded: bool,
    log: &mut dyn FnMut(&str),
) -> Result<ReseedOutcome> {
    let seed_state = if seeded {
        "种子已挂回 qB 做种"
    } else {
        "种子已挂回 qB，做种待确认"
    };
    // write_cell 会把格子整个换掉；做种待确认时先把上一步留下的目标种 hash
    // 取出来，写回后补上，下一轮才有凭据继续核对 tracker。
    let previous_verify = index
        .contents
        .get(key)
        .and_then(|e| e.coverage.get(site))
        .and_then(|c| c.verify_hash.clone());
    let (status, note) = match mark {
        ReviewMark::Pending => (
            CoverageStatus::PendingReview,
            format!("站上已发布，{seed_state}；站点页面还标着“{why}”，等审核结果"),
        ),
        ReviewMark::Candidate => (
            CoverageStatus::CandidatePending,
            format!("候选已提交，{seed_state}；站点页面还标着“{why}”，等候选审核结果"),
        ),
        ReviewMark::Rejected => (
            CoverageStatus::ReviewRejected,
            format!("站点审核没过：{why}；{seed_state}"),
        ),
        // 调用前已经把“通过”滤掉了；标着通过就是正常发布完成，格子不动
        ReviewMark::Approved => return Ok(ReseedOutcome::Posted(detail_url.to_string())),
    };
    log(&format!("站点审核·{}：{}", status.label(), note));
    write_cell(
        index,
        key,
        site,
        status,
        Some(detail_url.to_string()),
        &note,
    );
    if !seeded {
        if let Some(hash) = previous_verify {
            set_verify_hash(index, key, site, &hash);
        }
    }
    index.save()?;
    Ok(ReseedOutcome::Duplicate(DuplicateOutcome {
        mounted: true,
        status,
        url: Some(detail_url.to_string()),
        note,
    }))
}

/// existed 回包详情页标题核对：只采信回包给的 hint 页面，标题一致才返回。
/// 这里不做站内检索校正；新发后的无链接兜底检索由 `locate_posted_by_search` 负责。
/// 不用 IMDb 区兜底：IMDb 命中只说明同一部片子，不能说明同一条种子。
pub(super) fn locate_existing_target(
    tgt: &NexusPhp,
    info: &ReleaseInfo,
    hint: &str,
    log: &mut dyn FnMut(&str),
) -> Option<String> {
    if hint.is_empty() {
        return None;
    }
    match tgt.fetch_torrent_page(hint) {
        Ok(p) => {
            let page_title = strip_site_title_badges(&p.name);
            let expected_title = form::title_for_site(info, &tgt.site_id);
            if norm_post_title(page_title) == norm_post_title(&expected_title) {
                Some(hint.to_string())
            } else {
                log(&format!(
                    "existed 回包详情页标题不符（页面「{}」，用于比对「{}」），弃用该线索",
                    p.name, expected_title
                ));
                None
            }
        }
        Err(e) => {
            log(&format!("existed 回包详情页打不开（{e:#}），弃用该线索"));
            None
        }
    }
}

/// 藏宝阁发后图片复探：只看新种页简介里的图，有打不开的就给一条警告。
/// 抽成可注入探测函数，单测不用真联网；正式路径用 `ImageProbe` 带详情页 Referer。
pub(super) fn cangbao_image_warnings_with(
    html: &str,
    probe: &mut dyn FnMut(&str) -> bool,
) -> Vec<String> {
    let posted = parse_release_page(html, "");
    if posted.descr.trim().is_empty() {
        return Vec::new();
    }
    let (_, dead) = form::prune_dead_images_with(&posted.descr, probe);
    if dead == 0 {
        Vec::new()
    } else {
        vec![format!(
            "新种页简介有 {dead} 张图片复探打不开（藏宝阁审核会再查图）：先换可访问图床，别等审核退回"
        )]
    }
}

/// 发后自检：回读新种页核对标题/MediaInfo/链接。同一次请求顺带带回页面上明写的审核结论
/// （未审 / 审核不通过），不额外打站点。抓不到页面时只返回一条警告，审核结论为 `None`。
pub fn verify_posted(
    target: &NexusPhp,
    detail_url: &str,
    info: &ReleaseInfo,
) -> (Vec<String>, Option<(ReviewMark, String)>) {
    match target.fetch_html(detail_url, target.base.as_str()) {
        Ok(html) => {
            let mut warns = verify_posted_html(&html, info, &target.site_id);
            // 藏宝阁审核会再查一次图：发后立刻按站点页面上的简介复探一遍，
            // 图床在这一刻已经打不开的，先留警告，不等审核退回才知道。
            if target.site_id == "cangbao" {
                if let Some(probe) = form::ImageProbe::new(detail_url) {
                    warns.extend(cangbao_image_warnings_with(&html, &mut |url| {
                        probe.reachable(url)
                    }));
                }
            }
            (
                warns,
                review_mark(&html, &form::title_for_site(info, &target.site_id)),
            )
        }
        Err(e) => (
            vec![format!("抓新种详情页失败（{e:#}），请手动核对发布结果")],
            None,
        ),
    }
}

/// 发后自检的纯文本比对（单测友好）
pub(super) fn verify_posted_html(html: &str, info: &ReleaseInfo, site_id: &str) -> Vec<String> {
    let mut warns = Vec::new();
    let posted = parse_release_page(html, "");
    // 标题
    let want = form::title_for_site(info, site_id);
    let want = want.trim();
    let got = posted.name.trim();
    if got.is_empty() {
        warns.push("新种页没解析出标题，无法核对".into());
    } else if !want.is_empty() && got != want {
        warns.push(format!("标题与预期不一致：预期「{want}」页面是「{got}」"));
    }
    // MediaInfo：独立块没有就退化成「页面里出现了原文行」
    if !info.mediainfo.trim().is_empty() {
        let landed = !posted.mediainfo.trim().is_empty()
            || info
                .mediainfo
                .lines()
                .map(str::trim)
                .filter(|l| l.len() >= 8)
                .take(5)
                .any(|l| html.contains(l));
        if !landed {
            warns.push("MediaInfo 没落到新种页：确认技术信息/简介里带上了".into());
        }
    }
    // 条目链接（按 id 本体找，页面展示形式可能带完整 URL）
    if let Some(tt) = &info.imdb {
        if !html.contains(tt) {
            warns.push(format!("IMDb id {tt} 没在新种页出现"));
        }
    }
    if let Some(db) = &info.douban {
        if !html.contains(db) {
            warns.push(format!("豆瓣 id {db} 没在新种页出现"));
        }
    }
    if let Some(tm) = &info.tmdb {
        let tail = tm.rsplit('/').next().unwrap_or("");
        if !tail.is_empty() && !html.contains(tail) {
            warns.push("TMDB 链接没在新种页出现".into());
        }
    }
    warns
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gates::{GateResult, Verdict};

    fn prepared() -> PreparedUpload {
        PreparedUpload {
            action: "https://x.example/takeupload.php".into(),
            form_url: "https://x.example/upload.php".into(),
            fields: vec![("name".into(), "T".into())],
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

    fn base_review() -> ReviewReport {
        ReviewReport {
            info: ReleaseInfo::default(),
            preflight: Preflight::default(),
            prepared: prepared(),
            audit: None,
            audit_note: None,
            carry: None,
        }
    }

    fn failed_audit(details: Vec<AuditDetail>) -> AuditVerdict {
        AuditVerdict {
            passed: false,
            status: "预审核未通过".into(),
            total_score: 70,
            error_count: details.len() as i64,
            warning_count: 0,
            suspicious_count: 0,
            details,
            suggestions: vec!["补技术信息".into()],
        }
    }

    #[test]
    fn review_json_redacts_secrets_and_reports_gaps() {
        let mut r = base_review();
        r.preflight.errors = vec!["本地阻断".into()];
        r.preflight.warnings = vec!["本地警告".into()];
        r.preflight.fixes = vec!["自动补标题".into()];
        r.prepared.fields = vec![
            ("name".into(), "T".into()),
            ("descr".into(), "很长的简介内容".repeat(4)),
            ("passkey".into(), "SECRET".into()),
        ];
        r.prepared.tag_warn = Some("标签提醒".into());
        r.prepared.select_notes = vec!["分类留空等人工选".into()];
        r.prepared.required_gaps = vec!["必填缺失：简介".into()];
        r.audit_note = Some("接口超时".into());

        let v = r.to_json(4);
        assert_eq!(v["ready"], false);
        let blockers: Vec<&str> = v["blockers"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert!(blockers.contains(&"本地阻断"), "{blockers:?}");
        assert!(blockers.contains(&"必填缺失：简介"), "{blockers:?}");
        let warnings: Vec<&str> = v["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert!(warnings.contains(&"本地警告"), "{warnings:?}");
        assert!(warnings.contains(&"标签提醒"), "{warnings:?}");
        assert!(warnings.contains(&"选档：分类留空等人工选"), "{warnings:?}");
        assert!(
            warnings.contains(&"官方预审接口异常：接口超时"),
            "{warnings:?}"
        );
        let fields = v["fields"].as_array().unwrap();
        let passkey = fields
            .iter()
            .find(|f| f["name"] == "passkey")
            .expect("passkey 字段");
        assert_eq!(passkey["redacted"], true);
        assert_eq!(passkey["value"], "<已隐藏 len=6>");
        let descr = fields.iter().find(|f| f["name"] == "descr").unwrap();
        assert!(descr["value"].as_str().unwrap().contains("…（共 "));

        let text = r.render(4);
        assert!(text.contains("阻断：本地阻断"), "{text}");
        assert!(text.contains("警告：标签提醒"), "{text}");
        assert!(text.contains("选档提示：分类留空等人工选"), "{text}");
        assert!(text.contains("阻断：必填缺失：简介"), "{text}");
        assert!(
            text.contains("官方预审（LuckAudit）：没跑通（接口超时）"),
            "{text}"
        );
    }

    #[test]
    fn review_json_includes_failed_audit_and_clears_when_passed() {
        let mut r = base_review();
        r.audit = Some(failed_audit(Vec::new()));
        let blockers = r.blockers();
        assert_eq!(blockers.len(), 1);
        assert!(
            blockers[0].starts_with("官方预审未通过（预审核未通过，总分 70/100）："),
            "{blockers:?}"
        );
        let v = r.to_json(0);
        assert_eq!(v["audit"]["passed"], false);
        assert_eq!(v["audit"]["score"], 70);
        assert_eq!(v["audit"]["details"].as_array().unwrap().len(), 0);

        r.audit = Some(AuditVerdict {
            passed: true,
            status: "通过".into(),
            total_score: 100,
            error_count: 0,
            warning_count: 0,
            suspicious_count: 0,
            details: Vec::new(),
            suggestions: Vec::new(),
        });
        assert!(r.blockers().is_empty());
        assert_eq!(r.to_json(0)["ready"], true);
    }

    #[test]
    fn preflight_renders_duplicate_gates_and_other_versions() {
        let mut review = base_review();
        review.prepared.required_gaps.clear();
        let report = PreflightReport {
            review,
            gates: vec![
                GateResult {
                    gate: "G1 发布入口",
                    verdict: Verdict::Block,
                    message: "只能进入候选区".into(),
                },
                GateResult {
                    gate: "G2 分类",
                    verdict: Verdict::Pass,
                    message: "唯一命中".into(),
                },
            ],
            duplicate: TargetDuplicateScan {
                checked: true,
                hit: Some(TargetDuplicateHit {
                    detail_url: "https://x.example/details.php?id=1".into(),
                    title: "Same.Title".into(),
                    via: "imdb",
                    note: Some("制作组不同".into()),
                }),
                other_versions: vec![TargetDuplicateHit {
                    detail_url: "https://x.example/details.php?id=2".into(),
                    title: "Same.Title.Other".into(),
                    via: "name",
                    note: None,
                }],
                other_versions_checked: false,
                other_versions_note: Some("只翻了第一页".into()),
                local_existing: None,
                error: None,
            },
        };
        assert!(!report.ready());
        let blockers = report.blockers();
        assert!(
            blockers
                .iter()
                .any(|b| b.contains("目标站已有条目「Same.Title」") && b.contains("制作组不同")),
            "{blockers:?}"
        );
        assert!(
            blockers
                .iter()
                .any(|b| b.contains("G1 发布入口") && b.contains("只能进入候选区")),
            "{blockers:?}"
        );
        let text = report.render(10);
        assert!(text.contains("目标站判重：命中「Same.Title」"), "{text}");
        assert!(
            !text.contains("目标站另有同片其他版本"),
            "已有命中时不再列其他版本：{text}"
        );
        assert!(text.contains("发布门禁："), "{text}");
        assert!(text.contains("G1 发布入口 block：只能进入候选区"), "{text}");
        assert!(text.contains("人工仍需核对："), "{text}");
        let v = report.to_json(10);
        assert_eq!(v["ready"], false);
        assert_eq!(v["targetDuplicate"]["hit"]["via"], "imdb");
        assert_eq!(
            v["targetDuplicate"]["otherVersions"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(v["manualChecks"].as_array().unwrap().len(), 5);
    }

    #[test]
    fn preflight_reports_unchecked_other_versions_as_warning() {
        let report = PreflightReport {
            review: base_review(),
            gates: Vec::new(),
            duplicate: TargetDuplicateScan {
                checked: true,
                hit: None,
                other_versions: vec![TargetDuplicateHit {
                    detail_url: "https://x.example/details.php?id=2".into(),
                    title: "Same.Title.Other".into(),
                    via: "name",
                    note: Some("制作组不同".into()),
                }],
                other_versions_checked: false,
                other_versions_note: Some("接口只返回第一页".into()),
                local_existing: None,
                error: None,
            },
        };
        assert!(report.ready(), "没有命中时不能被“未核对完”误判为不可发");
        let text = report.render(10);
        assert!(text.contains("目标站判重：没有命中"), "{text}");
        assert!(text.contains("目标站另有同片其他版本 1 条"), "{text}");
        assert!(
            text.contains("同片其他版本：未核对完（接口只返回第一页）"),
            "{text}"
        );
        let v = report.to_json(10);
        let warnings: Vec<&str> = v["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert!(
            warnings.contains(&"同片其他版本未核对：接口只返回第一页"),
            "{warnings:?}"
        );
    }

    #[test]
    fn preflight_checked_without_hit_is_ready() {
        let report = PreflightReport {
            review: base_review(),
            gates: Vec::new(),
            duplicate: TargetDuplicateScan {
                checked: true,
                hit: None,
                other_versions: Vec::new(),
                other_versions_checked: true,
                other_versions_note: None,
                local_existing: None,
                error: None,
            },
        };
        assert!(report.ready());
        assert!(report.blockers().is_empty());
        assert_eq!(report.to_json(0)["ready"], true);
        assert!(report.render(0).contains("目标站判重：没有命中"));
    }

    #[test]
    fn imdb_hit_compares_target_size_to_allow_other_versions() {
        let page = |size_bytes| crate::sites::nexusphp::TorrentPage {
            name: "S01-S07 Mad Men 2007-2014 1080p Blu-ray x265 AC3".into(),
            download_url: "https://x.example/download.php?id=4183".into(),
            size_bytes,
            size_slack_bytes: None,
            uploader_uid: None,
            uploader_name: None,
            current_uid: None,
            current_name: None,
        };
        let local_size = 102_108_950_642_i64;
        // gtk 4183 总大小 112,904,575,823 字节，比本地大 10 GB 多：是另一份文件。
        assert_eq!(
            imdb_hit_size_differs(Some(local_size), &page(Some(112_904_575_823))),
            Some(true)
        );
        assert_eq!(
            imdb_hit_size_differs(Some(local_size), &page(Some(local_size))),
            Some(false),
            "总大小在显示精度内一致时仍按可能重复阻断"
        );
        assert_eq!(
            imdb_hit_size_differs(Some(local_size), &page(None)),
            None,
            "详情页大小读不出时不能猜成其他版本"
        );
        assert_eq!(
            imdb_hit_size_differs(Some(0), &page(Some(local_size))),
            None
        );
        assert_eq!(imdb_hit_size_differs(None, &page(Some(local_size))), None);
    }
}
