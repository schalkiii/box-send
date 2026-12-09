//! 后台任务：扫描 / 跑一轮 / 转种 / 自动发种 / CookieCloud。
//! 全部在 std::thread 里跑，事件经 mpsc 回 GUI；纯搬运自 main.rs，行为不变。

use std::sync::mpsc::Sender;
use std::sync::Arc;

use anyhow::{Context as _, Result};
use bsend::autopost::{run_autopost, AutopostEvent, AutopostOptions};
use bsend::config::Config;
use bsend::cookiecloud::CookieCloud;
use bsend::coverage::{now_unix, prefetch_files, run_round_locked, Event, RoundOptions};
use bsend::index::ContentIndex;
use bsend::index::CoverageStatus;
use bsend::lock::coverage_lock;
use bsend::qbittorrent::QBittorrent;
use bsend::report::CoverageReport;

use crate::status_chip;
use crate::types::{GuiEvent, SiteRow, Snapshot};

pub(crate) fn snapshot(cfg: &Config) -> Result<Snapshot> {
    let index = ContentIndex::load(&cfg.coverage_state_path());
    if let Some(error) = index.load_error() {
        anyhow::bail!("{error}；拒绝用空快照代替覆盖记录");
    }
    let path = cfg.coverage_state_path().display().to_string();
    let report = CoverageReport::build(&index, &cfg.sites, 200, now_unix(), &path);
    let members: usize = index.contents.values().map(|e| e.torrents.len()).sum();
    let stats = format!(
        "{} 段内容、{} 条成员种子、{} 条草稿；索引 {}",
        report.totals.contents, members, report.totals.drafts, path
    );
    let sites = report
        .sites
        .into_iter()
        .map(|s| SiteRow {
            // qB 真值口径：已有 = qB 里带该站 tracker 的内容数，缺口与覆盖率同源派生
            have: s.qb_covered,
            gap: s.qb_missing,
            ratio: s.qb_ratio,
            drafts: report
                .drafts
                .iter()
                .filter(|d| d.target_site.eq_ignore_ascii_case(&s.site_id))
                .count(),
            skipped: s
                .by_status
                .get(&CoverageStatus::Skipped)
                .copied()
                .unwrap_or(0),
            site: s.site_id,
            chips: s
                .by_status
                .into_iter()
                .filter(|(_, n)| *n > 0)
                .map(|(st, n)| status_chip(st, n))
                .collect(),
        })
        .collect();
    let post_stats = bsend::poststats::site_post_stats(
        cfg.coverage_state_path()
            .parent()
            .unwrap_or_else(|| std::path::Path::new(".")),
    );
    Ok(Snapshot {
        stats,
        sites,
        drafts: report.drafts,
        post_stats,
    })
}

pub(crate) fn send_snapshot_or_log(cfg: &Config, tx: &Sender<GuiEvent>) {
    match snapshot(cfg) {
        Ok(snapshot) => {
            let _ = tx.send(GuiEvent::Snapshot(snapshot));
        }
        Err(error) => {
            let _ = tx.send(GuiEvent::Log(format!("快照刷新失败：{error:#}")));
        }
    }
}

pub(crate) fn run_scan(cfg: &Config, tx: &Sender<GuiEvent>) -> Result<()> {
    let _coverage_lock = coverage_lock(cfg)?;
    let qb = Arc::new(QBittorrent::new(
        &cfg.downloader.url,
        &cfg.downloader.username,
        &cfg.downloader.password,
    )?);
    let hello = qb.test_connection().context("连不上下载器")?;
    let _ = tx.send(GuiEvent::Log(hello));
    let torrents = qb.list_torrents_cached(&cfg.qb_sync_cache_dir())?;
    let mut index = ContentIndex::load(&cfg.coverage_state_path());
    let files = prefetch_files(
        qb.as_ref(),
        &torrents,
        &index,
        cfg.coverage.scan_concurrency,
        |done, total| {
            if done % 5000 == 0 || done == total {
                let _ = tx.send(GuiEvent::Log(format!("文件清单 {done}/{total}")));
            }
        },
    );
    let delta = index.merge_scan(
        &torrents,
        |t| files.get(&t.hash).cloned(),
        now_unix(),
        cfg.coverage.archive_days,
    );
    if delta.changed {
        index.save()?;
    }
    let _ = tx.send(GuiEvent::Log(format!(
        "扫描 {} 条种子：新内容 {}、并入 {}、移除 {}、{}",
        torrents.len(),
        delta.new_contents,
        delta.merged,
        delta.removed_torrents,
        if delta.changed {
            "索引已更新"
        } else {
            "索引无变化，跳过重写"
        }
    )));
    let _ = tx.send(GuiEvent::Snapshot(snapshot(cfg)?));
    Ok(())
}

pub(crate) fn run_round_job(cfg: &Config, opts: RoundOptions, tx: &Sender<GuiEvent>) -> Result<()> {
    // 先拿锁再读索引：读在锁外、写在锁内会拿旧快照盖掉别的进程刚写下的结论。
    let _coverage_lock = coverage_lock(cfg)?;
    let qb = Arc::new(QBittorrent::new(
        &cfg.downloader.url,
        &cfg.downloader.username,
        &cfg.downloader.password,
    )?);
    let _ = tx.send(GuiEvent::Log(qb.test_connection().context("连不上下载器")?));

    // 与 CLI 共用同一份适配器构造：缺 cookie 的站点名点进日志（以前 GUI 静默跳过）
    let adapters = bsend::sites::build_adapters(cfg, None, |missing| {
        let _ = tx.send(GuiEvent::Log(format!(
            "注意：这些站没有 cookie，本轮到它们只会得到 failed：{}（诊断页可拉 CookieCloud）",
            missing.join("、")
        )));
    })?;
    if let Some(n) = cfg.skipped_notice() {
        let _ = tx.send(GuiEvent::Log(n));
    }

    let mut index = ContentIndex::load(&cfg.coverage_state_path());
    let report = run_round_locked(
        cfg,
        qb,
        &adapters,
        &mut index,
        |ev| {
            let is_cell = matches!(ev, Event::ItemDone { .. } | Event::ItemSkipped { .. });
            let line = match ev {
                Event::Log(m) => m,
                Event::ItemSkipped {
                    site_id,
                    key,
                    reason,
                } => {
                    format!("[{site_id}] {key} 跳过：{reason}")
                }
                Event::ItemDone {
                    site_id,
                    status,
                    note,
                    ..
                } => {
                    format!("[{site_id}] {} {note}", status.label())
                }
            };
            let _ = tx.send(GuiEvent::Log(line));
            if is_cell {
                let _ = tx.send(GuiEvent::CellDone);
            }
        },
        opts,
        &_coverage_lock,
    )?;
    let _ = tx.send(GuiEvent::Log(format!(
        "本轮：{:?}；检索预算 {}/{}",
        report.by_status,
        report.budget.get("search").map(|v| v.0).unwrap_or(0),
        report.budget.get("search").map(|v| v.1).unwrap_or(0)
    )));
    let _ = tx.send(GuiEvent::Snapshot(snapshot(cfg)?));
    Ok(())
}

pub(crate) fn test_qb_job(cfg: &Config, tx: &Sender<GuiEvent>) -> Result<()> {
    let qb = QBittorrent::new(
        &cfg.downloader.url,
        &cfg.downloader.username,
        &cfg.downloader.password,
    )
    .context("下载器配置不合法")?;
    let msg = qb.test_connection().context("连不上下载器")?;
    let _ = tx.send(GuiEvent::Log(msg));
    Ok(())
}

pub(crate) fn pull_cookies_job(config_path: &std::path::Path, tx: &Sender<GuiEvent>) -> Result<()> {
    let mut cfg = Config::load(config_path).context("重载配置失败")?;
    let settings = cfg
        .cookie_cloud
        .take()
        .context("配置里没有 CookieCloud 段（host/key/password 齐了才算配好）")?;
    let cc = CookieCloud::new(settings)?;
    let pulled = cc
        .pull()
        .context("CookieCloud 拉取失败（服务没起或密钥不对）")?;
    let merged = cfg.merge_cookies(pulled);
    let path = cfg.save_cookies()?;
    let _ = tx.send(GuiEvent::Log(format!(
        "CookieCloud 合并 {merged} 个 host 的 cookie，已写 {}",
        path.display()
    )));
    let _ = tx.send(GuiEvent::ReloadConfig);
    Ok(())
}

/// 自动发种结果只负责展示；未知结果必须保留人工核对空间，不能诱导重发。
fn outcome_message(site: &str, result: &str, url: Option<&str>, error: Option<&str>) -> String {
    let url = url.unwrap_or_default();
    let error = error.unwrap_or_default();
    match result {
        "posted" => format!("→ 已发布（{site}）：{url}"),
        "posted_verifying" => {
            format!("→ 已发布，做种校验中（{site}）：{url}；尚未确认做种，勿重发")
        }
        "posted_unresolved" => {
            format!("→ 站点可能已发布，结果待人工核对（{site}）：{error}；勿重发")
        }
        "pending_review" => format!("→ 已发布，等站点审核（{site}）：{url}；勿重发"),
        "candidate_pending" => {
            format!("→ 候选已提交，等站点审核（{site}）：{url}；审核通过后 followup 会自动挂回 qB，勿重发")
        }
        "pending_offers" => format!("→ 需走候选入口，待人工处理（{site}）：{error}；不自动重发"),
        "review_rejected" => format!("→ 站点审核未通过（{site}）：{error}；勿重发，先处理审核意见"),
        "same_hash_skipped" => {
            format!("→ 同 info hash 跳过（{site}）：当前未确认做种，待人工处理；勿重发")
        }
        "other_version" => format!("→ 站上已有其他版本（{site}）：按规则未重复发布"),
        "existed_pending" => format!("→ 站上已有同条目，待人工确认（{site}）：{url}；勿重发"),
        "gone_from_site" => format!("→ 站上条目已不存在（{site}）：待人工核对；勿重发"),
        "skipped_duplicate" => format!("→ 已跳过（{site}）：目标站已有同条目"),
        "blocked" => format!("→ 发布检查拦截（{site}），转人工"),
        "review_failed" => format!("→ 审阅未通过（{site}）：{error}"),
        "no_permission" => {
            format!("→ 站侧阻塞（{site}）：账号无发布权限，待人工处理，不自动重发：{error}")
        }
        "two_fa" => format!(
            "→ 站侧阻塞（{site}）：站点要求先过二次验证，待人工在浏览器完成，不自动重发：{error}"
        ),
        "challenge_gate" => format!(
            "→ 站侧阻塞（{site}）：被人机验证拦截，待人工在浏览器过一次验证，不自动重发：{error}"
        ),
        "spa_api" => format!(
            "→ 站侧阻塞（{site}）：上传界面是纯前端/接口，程序暂不支持，不自动重发：{error}"
        ),
        "failed" => format!("→ 发布失败（{site}）：{error}"),
        _ => format!("→ 未知结果（{site}）：{result}；{error}。未知结果，勿重发"),
    }
}

pub(crate) fn run_autopost_job(
    cfg: &Config,
    opts: AutopostOptions,
    tx: &Sender<GuiEvent>,
) -> Result<()> {
    let summary = run_autopost(cfg, &opts, &mut |ev| {
        let lines: Vec<String> = match ev {
            AutopostEvent::Log(m) => vec![m],
            AutopostEvent::DraftStart {
                name,
                source_site,
                target_site,
            } => vec![format!("== 「{name}」{source_site} → {target_site}")],
            AutopostEvent::Gates { gates, .. } => gates
                .iter()
                .map(|g| format!("   [{}] {}：{}", g.verdict.as_str(), g.gate, g.message))
                .collect(),
            AutopostEvent::Outcome {
                site,
                result,
                url,
                error,
                ..
            } => vec![outcome_message(
                &site,
                result,
                url.as_deref(),
                error.as_deref(),
            )],
        };
        for line in lines {
            let _ = tx.send(GuiEvent::Log(line));
        }
    })?;
    let _ = tx.send(GuiEvent::Log(format!(
        "自动发种结束：本次发布 {} 条",
        summary.posted
    )));
    send_snapshot_or_log(cfg, tx);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEST_DIR: AtomicU64 = AtomicU64::new(0);

    fn test_config() -> Config {
        let id = NEXT_TEST_DIR.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("bsend-gui-jobs-{}-{id}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let data_dir = dir.join("data");
        let path = dir.join("boxsend.json");
        let raw = serde_json::json!({
            "dataDir": data_dir.to_string_lossy(),
            "sourceSites": [],
            "downloader": {"url": "http://127.0.0.1:8080"}
        });
        std::fs::write(&path, serde_json::to_vec(&raw).unwrap()).unwrap();
        Config::load(&path).unwrap()
    }

    #[test]
    fn outcome_messages_cover_every_audit_result() {
        let cases = [
            ("posted", Some("https://target.example/1"), None, "→ 已发布（target）：https://target.example/1"),
            ("posted_verifying", Some("https://target.example/2"), None, "→ 已发布，做种校验中（target）：https://target.example/2；尚未确认做种，勿重发"),
            ("posted_unresolved", None, Some("回包未识别"), "→ 站点可能已发布，结果待人工核对（target）：回包未识别；勿重发"),
            ("pending_review", Some("https://target.example/3"), None, "→ 已发布，等站点审核（target）：https://target.example/3；勿重发"),
            ("candidate_pending", Some("https://target.example/offers.php?id=8"), None, "→ 候选已提交，等站点审核（target）：https://target.example/offers.php?id=8；审核通过后 followup 会自动挂回 qB，勿重发"),
            ("pending_offers", None, Some("种子过大"), "→ 需走候选入口，待人工处理（target）：种子过大；不自动重发"),
            ("review_rejected", None, Some("简介缺图"), "→ 站点审核未通过（target）：简介缺图；勿重发，先处理审核意见"),
            ("same_hash_skipped", None, None, "→ 同 info hash 跳过（target）：当前未确认做种，待人工处理；勿重发"),
            ("other_version", None, None, "→ 站上已有其他版本（target）：按规则未重复发布"),
            ("existed_pending", Some("https://target.example/4"), None, "→ 站上已有同条目，待人工确认（target）：https://target.example/4；勿重发"),
            ("gone_from_site", None, None, "→ 站上条目已不存在（target）：待人工核对；勿重发"),
            ("skipped_duplicate", None, None, "→ 已跳过（target）：目标站已有同条目"),
            ("blocked", None, None, "→ 发布检查拦截（target），转人工"),
            ("review_failed", None, Some("预检缺项"), "→ 审阅未通过（target）：预检缺项"),
            ("no_permission", None, Some("等级不足"), "→ 站侧阻塞（target）：账号无发布权限，待人工处理，不自动重发：等级不足"),
            ("two_fa", None, Some("需要验证"), "→ 站侧阻塞（target）：站点要求先过二次验证，待人工在浏览器完成，不自动重发：需要验证"),
            ("challenge_gate", None, Some("人机验证"), "→ 站侧阻塞（target）：被人机验证拦截，待人工在浏览器过一次验证，不自动重发：人机验证"),
            ("spa_api", None, Some("接口发布"), "→ 站侧阻塞（target）：上传界面是纯前端/接口，程序暂不支持，不自动重发：接口发布"),
            ("failed", None, Some("网络中断"), "→ 发布失败（target）：网络中断"),
            ("future_result", None, Some("尚不认识"), "→ 未知结果（target）：future_result；尚不认识。未知结果，勿重发"),
        ];
        for (result, url, error, expected) in cases {
            assert_eq!(
                outcome_message("target", result, url, error),
                expected,
                "结果 {result} 的文案不准确"
            );
        }
    }

    #[test]
    fn successful_and_pending_outcomes_are_not_reported_as_failures() {
        for result in [
            "posted",
            "posted_verifying",
            "posted_unresolved",
            "pending_review",
            "candidate_pending",
            "pending_offers",
            "review_rejected",
            "same_hash_skipped",
            "other_version",
            "existed_pending",
            "gone_from_site",
            "skipped_duplicate",
            "blocked",
            "review_failed",
            "no_permission",
            "two_fa",
            "challenge_gate",
            "spa_api",
            "future_result",
        ] {
            let message = outcome_message("target", result, None, None);
            assert!(!message.contains("失败"), "{result}：{message}");
        }
    }

    #[test]
    fn snapshot_rejects_coverage_path_that_is_a_directory() {
        let cfg = test_config();
        let coverage_path = cfg.coverage_state_path();
        std::fs::create_dir_all(&coverage_path).unwrap();

        let error = snapshot(&cfg)
            .err()
            .expect("目录冒充 coverage.json 时必须报读取错误");
        assert!(format!("{error:#}").contains("读取覆盖记录失败"));
        assert!(coverage_path.is_dir(), "失败时不能把原目录替换成空索引");
    }

    #[test]
    fn snapshot_failure_is_logged_instead_of_silently_ignored() {
        let cfg = test_config();
        std::fs::create_dir_all(cfg.coverage_state_path()).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();

        send_snapshot_or_log(&cfg, &tx);

        match rx.recv().unwrap() {
            GuiEvent::Log(message) => assert!(message.contains("快照刷新失败"), "{message}"),
            GuiEvent::Snapshot(_) => panic!("坏索引不能生成空快照"),
            _ => panic!("快照失败只应产生日志事件"),
        }
    }
}
