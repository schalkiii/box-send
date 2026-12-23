//! CLI 各命令的处理函数；从 `main.rs` 拆出，参数解析仍在 `cli.rs`。

use super::*;

use bsend::sites::peergo::{PeergoClient, SubmitInput};
use std::cmp::Reverse;

/// doctor 待核验队列的一行：排序键 + hash + 名称 + 站点 + 旧备注。
type DoctorPick = (u8, Reverse<i64>, i64, String, String, String, String);

pub(super) fn cmd_scan(cfg: &Config) -> Result<()> {
    // 扫描会整份重写 coverage.json；和自动发种、回访共用同一把跨进程锁。
    let _coverage_lock = bsend::lock::coverage_lock(cfg)?;
    let qb = connect_qb(cfg)?;
    let started = std::time::Instant::now();
    let torrents = qb.list_torrents_cached(&cfg.qb_sync_cache_dir())?;
    let mut index = ContentIndex::load(&cfg.coverage_state_path());
    let files = prefetch_files(
        qb.as_ref(),
        &torrents,
        &index,
        cfg.coverage.scan_concurrency,
        |done, total| {
            if total >= 2000 && (done % 2000 == 0 || done == total) {
                println!(
                    "  读取文件清单 {done}/{total}（{}s）",
                    started.elapsed().as_secs()
                );
            }
        },
    );
    let files_of = |t: &bsend::models::LocalTorrent| files.get(&t.hash).cloned();
    let now = bsend::coverage::now_unix();
    let delta = index.merge_scan(&torrents, files_of, now, cfg.coverage.archive_days);
    if delta.changed {
        index.save()?;
    }
    println!(
        "扫描 {} 条种子：新内容 {}、并入 {}、移除 {}、归档 {}、跳过未完成 {}（耗时 {}s，{}）",
        torrents.len(),
        delta.new_contents,
        delta.merged,
        delta.removed_torrents,
        delta.purged_contents,
        delta.skipped_incomplete,
        started.elapsed().as_secs(),
        if delta.changed {
            "索引已更新"
        } else {
            "索引无变化，跳过重写"
        }
    );
    let size = std::fs::metadata(cfg.coverage_state_path())
        .map(|m| m.len())
        .unwrap_or(0);
    println!(
        "索引：{} 段内容、{} 条成员种子、{} MB → {}",
        index.contents.len(),
        index
            .contents
            .values()
            .map(|e| e.torrents.len())
            .sum::<usize>(),
        size / 1_048_576,
        cfg.coverage_state_path().display()
    );
    Ok(())
}

pub(super) fn cmd_round(
    cfg: &Config,
    limit: Option<usize>,
    sites: Option<Vec<String>>,
    only: Option<String>,
    dry_run: bool,
    persist: bool,
) -> Result<()> {
    // 必须先拿锁再读索引：读在锁外、写在锁内会拿旧快照盖掉别的进程刚写下的结论。
    let _coverage_lock = bsend::lock::coverage_lock(cfg)?;
    let qb = connect_qb(cfg)?;
    // 目标站过滤不能连带过滤源站：qB tracker 指向的源站必须在 adapters 里，
    // 否则 resolver 只能查 --sites 内的一两个源站（wait_source 的根因之一）。
    let adapters = build_adapters(cfg, &None)?;
    println!(
        "参与站点：源站适配器 {} 个（全量保留供源定位）；本轮目标：{}",
        adapters.len(),
        sites
            .as_ref()
            .map(|v| v.join("、"))
            .unwrap_or_else(|| "全部启用站".to_string())
    );
    // `run --dry-run` 也是试运行：扫描结果只在内存里用，不写覆盖记录。
    let mut index = ContentIndex::load(&cfg.coverage_state_path());
    let opts = RoundOptions {
        limit,
        site_filter: sites.map(|v| v.into_iter().collect()),
        dry_run,
        persist,
        content_filter: only,
    };
    let write_index = opts.writes_index();
    let report = bsend::coverage::run_round_locked(
        cfg,
        qb,
        &adapters,
        &mut index,
        print_event,
        opts,
        &_coverage_lock,
    )?;
    print_report(&report);
    if write_index {
        println!("索引已更新：{}", cfg.coverage_state_path().display());
    } else {
        println!("（预演模式：结论不落盘）");
    }
    Ok(())
}

pub(super) fn print_event(ev: Event) {
    match ev {
        Event::Log(m) => println!("{m}"),
        Event::ItemSkipped {
            site_id,
            key,
            reason,
        } => {
            println!("[{site_id}] 跳过 {}（{reason}）", short_key(&key));
        }
        Event::ItemDone {
            site_id,
            key,
            status,
            url,
            note,
            ..
        } => {
            let url_text = url.map(|u| format!(" → {u}")).unwrap_or_default();
            println!(
                "[{site_id}] {} {}（{}）{}",
                status.label(),
                short_key(&key),
                note,
                url_text
            );
        }
    }
}

pub(super) fn short_key(key: &str) -> &str {
    // contentKey 是 m:<16hex> / h:<40hex>，界面只露尾巴
    if key.len() > 10 {
        &key[..10.min(key.len())]
    } else {
        key
    }
}

pub(super) fn print_report(r: &RoundReport) {
    println!("\n==== 本轮汇总 ====");
    if !r.by_status.is_empty() {
        for (st, n) in &r.by_status {
            println!("  {} {}", st.label(), n);
        }
    }
    if r.preskipped > 0 {
        println!("  预筛跳过 {}", r.preskipped);
    }
    if r.skipped_no_budget > 0 {
        println!("  预算没排上（下轮再来） {}", r.skipped_no_budget);
    }
    for (kind, (used, max)) in &r.budget {
        println!("  预算 {kind}：{used}/{max}");
    }
    if !r.reseed_drafts.is_empty() {
        println!(
            "\n转种草稿（{} 条，不自动上传；`bsend reseed --draft N` 审阅，GUI「转种草稿」页或加 --yes 执行）：",
            r.reseed_drafts.len()
        );
        for d in &r.reseed_drafts {
            println!(
                "  「{}」源种 {} → 目标 {}",
                d.name, d.source_site, d.target_site
            );
        }
    }
}

/// 站上已发布、但下载/挂回 qB 失败的 note 前缀：`posted_unresolved` 是新发定位失败，
/// `existed_unresolved` 是判重命中后挂回失败。两者都要进“站上已发、qB 未挂回”待跟进，
/// 不能只认新发那一个前缀。
pub(super) fn is_qb_mount_unresolved(note: Option<&str>) -> bool {
    note.is_some_and(|n| n.starts_with("posted_unresolved") || n.starts_with("existed_unresolved"))
}

/// 待跟进清单的一行：「内容名」→ 站点：站点当时说的话（截掉操作提示和原始回包，最多 90 个字）
pub(super) fn follow_up_item(name: &str, site: &str, note: Option<&str>) -> String {
    let why: String = note
        .map(|n| {
            n.split("（原始回包")
                .next()
                .unwrap_or(n)
                .split("：需人工")
                .next()
                .unwrap_or(n)
                .trim()
                .to_string()
        })
        .unwrap_or_default();
    let short = |s: &str, n: usize| -> String {
        let head: String = s.chars().take(n).collect();
        if s.chars().count() > n {
            format!("{head}…")
        } else {
            head
        }
    };
    if why.is_empty() {
        format!("「{}」→ {site}", short(name, 48))
    } else {
        format!("「{}」→ {site}：{}", short(name, 48), short(&why, 90))
    }
}

pub(super) fn print_follow_up_items(items: &[String]) {
    for item in items.iter().take(10) {
        println!("      {item}");
    }
    if items.len() > 10 {
        println!("      ……还有 {} 条", items.len() - 10);
    }
}

pub(super) fn cmd_stats(cfg: &Config, json: bool) -> Result<()> {
    let data_dir = cfg
        .coverage_state_path()
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let rows = bsend::poststats::site_post_stats(&data_dir);
    if json {
        println!("{}", serde_json::to_string_pretty(&rows)?);
        return Ok(());
    }
    let total: usize = rows.iter().map(|r| r.posted).sum();
    println!(
        "发种统计（{}）：{} 个站点、去重后 {} 条\n",
        data_dir.display(),
        rows.len(),
        total
    );
    println!("| 站点 | 已发种 | 最后发种时间 | 最后一条种 |");
    println!("|------|--------|--------------|------------|");
    for r in rows {
        println!(
            "| {} | {} | {} | {} |",
            r.site,
            r.posted,
            if r.last_at_text().is_empty() {
                "—".to_string()
            } else {
                r.last_at_text()
            },
            if r.last_url.is_empty() {
                "—"
            } else {
                r.last_url.as_str()
            }
        );
    }
    Ok(())
}

fn warn_if_index_unreadable(index: &ContentIndex) {
    if let Some(err) = index.load_error() {
        eprintln!("警告：{err}");
        eprintln!(
            "当前读到的是空覆盖记录；写覆盖记录的命令会拒绝覆盖原文件，先修权限或磁盘再重试。"
        );
    }
}

/// 只读体检：不改 qB 设置、不发站内信，只把“为什么 tracker 不绿”的现场摆出来。
/// 判读顺序：日志告警/唤醒重播 → 待核验种子的 tracker 回报。
/// doctor 是否该查这条格子的 tracker。已发布但站点未审的种子，只有真的挂回了
/// qB（有 verify_hash）才查得到；没有 hash 的格子查了只会拿错种，不能算证据。
fn doctor_should_check(status: CoverageStatus, has_verify_hash: bool) -> bool {
    match status {
        CoverageStatus::Verifying | CoverageStatus::CandidatePending => true,
        CoverageStatus::PendingReview => has_verify_hash,
        _ => false,
    }
}

/// 等审核/候选的格子即使还没挂回 qB 也算“待处理”，只是没有 hash 可查 tracker。
/// doctor 要把这部分单独报出来，否则 `pendingTotal` 只算挂回过的种子，会被误读成全部待办。
fn doctor_review_status(status: CoverageStatus) -> bool {
    matches!(
        status,
        CoverageStatus::PendingReview | CoverageStatus::CandidatePending
    )
}

/// 等审核的正式种子如果没挂回 qB 才算缺口：审核通过后还要人去补挂。
/// 候选（如青蛙 offers）提交时本来就不上传种子，也不挂 qB，不能当成“漏挂”。
fn doctor_review_without_seed(status: CoverageStatus, has_verify_hash: bool) -> bool {
    status == CoverageStatus::PendingReview && !has_verify_hash
}

/// 审核没过、站上已找不到：不再等站点，但还要人决定改种、重发或清 qB 残留。
/// 这部分不进 `reviewWaiting`，否则会把“等审核”和“已出结论”混成一个数字。
/// 备注里写明“人工已确认不重发”的格子已经有人处理结论，保留原状态记录，
/// 但不再反复算作等人工。
fn doctor_review_needs_human(status: CoverageStatus, note: &str) -> bool {
    if note.contains("人工已确认不重发") {
        return false;
    }
    matches!(
        status,
        CoverageStatus::ReviewRejected | CoverageStatus::GoneFromSite
    )
}

/// 体检清单的一行：状态、内容名、站点和详情页链接；没有链接就不留尾空格。
pub(super) fn doctor_review_item_line(
    name: &str,
    site: &str,
    status: CoverageStatus,
    url: &str,
) -> String {
    let link = if url.is_empty() {
        String::new()
    } else {
        format!(" {url}")
    };
    format!("    [{}] {}（{}）{}", status.label(), name, site, link)
}

/// 待核验格子的排队顺序：刚发布、等 tracker 回包的排最前，其次候选待审，
/// 最后才是已发布但站点还在审的。否则按 hash 排序时，新发的种子会被
/// 一堆老格子挤到 10 条截断线以外，终端看起来“没有这条”。
fn doctor_pick_priority(status: CoverageStatus) -> u8 {
    match status {
        CoverageStatus::Verifying => 0,
        CoverageStatus::CandidatePending => 1,
        CoverageStatus::PendingReview => 2,
        _ => 3,
    }
}

/// 待核验格子的排序键：状态优先级升序、结论时间降序、上次核验时间升序。
/// 结论时间必须降序，否则刚发布的种子会被一堆结论更早、`lastSeedCheck=0`
/// 的老格子挤到 10 条截断线以外。
fn doctor_pick_order(
    status: CoverageStatus,
    at: i64,
    last_seed_check: i64,
) -> (u8, Reverse<i64>, i64) {
    (doctor_pick_priority(status), Reverse(at), last_seed_check)
}

/// doctor 的一行结论：当前 tracker 状态在前，覆盖记录里的旧备注单独标出来。
/// 旧备注可能是上一轮的结论，直接拼在状态后面会出现“已回包；还没回包”这种自相矛盾。
fn doctor_detail(state: &str, note: &str) -> String {
    if note.is_empty() {
        state.to_string()
    } else {
        format!("{state}；旧备注：{}", note.replace('\n', " "))
    }
}

/// 体检里的种子数：查不到时给 null 并单独放错误，不能拿 0 冒充“qB 里没有种子”。
fn doctor_torrent_count_json(count: usize, error: Option<&str>) -> serde_json::Value {
    if error.is_some() {
        serde_json::Value::Null
    } else {
        serde_json::Value::from(count)
    }
}

/// 终端那行种子数：查不到时说清原因，别让读者以为缓存里是 0 条。
fn doctor_torrent_count_text(count: usize, error: Option<&str>) -> String {
    match error {
        Some(err) => format!("种子数没查到：{err}"),
        None => format!("种子 {count} 条（缓存口径）"),
    }
}

/// 读 Windows 计划任务 `BoxSend Followup` 的运行状态。
/// 日志分不清手工回访和计划任务，这里直接问任务计划程序；读不到就返回 None，不影响体检其余部分。
#[cfg(windows)]
fn scheduled_followup_status() -> Option<bsend::doctor::ScheduledTaskStatus> {
    const SCRIPT: &str = r#"try { $i=Get-ScheduledTaskInfo -TaskName "BoxSend Followup" -ErrorAction Stop; [pscustomobject]@{LastRun=if ($i.LastRunTime) {[int64]([DateTimeOffset]$i.LastRunTime).ToUnixTimeSeconds()} else {0}; Result=$i.LastTaskResult; NextRun=if ($i.NextRunTime) {[int64]([DateTimeOffset]$i.NextRunTime).ToUnixTimeSeconds()} else {0}} | ConvertTo-Json -Compress } catch { exit 2 }"#;
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", SCRIPT])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    bsend::doctor::parse_scheduled_task_json(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(not(windows))]
fn scheduled_followup_status() -> Option<bsend::doctor::ScheduledTaskStatus> {
    None
}

pub(super) fn cmd_doctor(cfg: &Config, json: bool) -> Result<()> {
    const WAKE_WINDOW_SECS: i64 = 3600;
    // 不走 connect_qb：它会先把“登录成功”打到 stdout，--json 时会把 JSON 弄脏。
    let qb = bsend::qbittorrent::QBittorrent::new(
        &cfg.downloader.url,
        &cfg.downloader.username,
        &cfg.downloader.password,
    )?;
    let version = qb
        .test_connection()
        .with_context(|| "qB 连接失败，先查 url/账号/进程")?;
    // 种子数走增量缓存：缓存缺失时会拉一次全量，和 scan 的行为一致。
    // qB 刚启动、还在加载种子时，这步会按“缩水太多”直接报错；体检不能因此整个停掉，
    // 其余检查（日志、报错种子、覆盖记录）照样能看，只把种子数标成“没查到”。
    let (torrents, torrent_count_note) = match qb.list_torrents_cached(&cfg.qb_sync_cache_dir()) {
        Ok(list) => (list, None),
        Err(e) => (Vec::new(), Some(format!("{e:#}"))),
    };
    let (logs, log_error) = match qb.log_entries(-1) {
        Ok(logs) => (logs, None),
        Err(e) => (Vec::new(), Some(format!("{e:#}"))),
    };
    // 文件被移走、存储不可访问时 qB 会把种子留在错误态；这些内容已经不可能再做种，
    // 只靠日志告警刷屏看不全。这一步查不到只记错误，不挡体检。
    let (mut torrent_errors, torrent_error_note) = match qb.errored_torrents() {
        Ok(list) => (list, None),
        Err(e) => (Vec::new(), Some(format!("{e:#}"))),
    };
    torrent_errors.sort_by(|a, b| {
        (a.state.as_str(), a.name.as_str()).cmp(&(b.state.as_str(), b.name.as_str()))
    });
    let now = bsend::coverage::now_unix();
    // 后台回访是另一条常开的链路：脚本找不到 exe 或 qB 没开时只会 exit≠0，
    // 不看日志就发现不了。这里只读最近一份日志，不改任何状态。
    let followup_dir = cfg.data_dir.as_ref().map(|d| d.join("logs"));
    let followup = followup_dir
        .as_deref()
        .and_then(bsend::doctor::followup_status);
    let followup_note = bsend::doctor::followup_advice(followup.as_ref(), now);
    // 计划任务是后台那条链路本身：任务被禁用、上次结果非 0，日志里看不出来。
    let scheduled = scheduled_followup_status();
    let scheduled_note = bsend::doctor::scheduled_task_advice(scheduled.as_ref(), now);
    // 覆盖记录每次改写前都会另存一份 `coverage.json.bak-*`，只增不减；只读统计份数和体积，
    // 超过门槛才提示清理入口（脚本默认演练，提醒里写清先演练再加 --apply）。
    let state_path = cfg.coverage_state_path();
    let backup_summary = state_path.parent().and_then(bsend::doctor::backup_summary);
    let backup_note = bsend::doctor::backup_advice(backup_summary.as_ref());
    let summary = bsend::doctor::summarize_log(&logs, now, WAKE_WINDOW_SECS);
    // 种子数没查到时不猜唤醒影响范围：拿 0 条去算会写出误导性结论。
    let advice = if torrent_count_note.is_some() {
        None
    } else {
        bsend::doctor::wake_advice(summary.wakes_recent, torrents.len(), WAKE_WINDOW_SECS / 60)
    };

    // 待核验：覆盖记录里“发布后等 tracker 回包”“候选待审”“已发布但站上还在审、
    // 种子已挂回 qB”的格子。每个 hash 只查一次；查不到 tracker 时把错误写进结果。
    let index = ContentIndex::load(&cfg.coverage_state_path());
    warn_if_index_unreadable(&index);
    let mut picks: Vec<DoctorPick> = Vec::new();
    let mut review_cells = 0usize;
    let mut review_without_hash = 0usize;
    let mut review_needs_human = 0usize;
    // 体检不能只报数字：这几类都要能直接照着名称和链接去处理。
    let mut review_without_seed_items: Vec<(String, String, CoverageStatus, String)> = Vec::new();
    let mut review_needs_human_items: Vec<(String, String, CoverageStatus, String)> = Vec::new();
    // 等审核的格子有 100 多个，doctor 只报数量时看不出下一批该看谁。
    // 按上次回访时间从旧到新取前 10 个，带上链接。
    let mut review_waiting_items: Vec<(i64, String, String, CoverageStatus, String)> = Vec::new();
    for e in index.contents.values() {
        for (site, cell) in &e.coverage {
            if doctor_review_status(cell.status) {
                review_cells += 1;
                review_waiting_items.push((
                    // 和 followup 选条共用同一套时间口径：旧记录缺
                    // `last_review_check` 时退回 `last_seed_check`。
                    cell.review_check_time().unwrap_or(0),
                    site.clone(),
                    e.name.clone(),
                    cell.status,
                    cell.url.clone().unwrap_or_default(),
                ));
                if doctor_review_without_seed(cell.status, cell.verify_hash.is_some()) {
                    review_without_hash += 1;
                    review_without_seed_items.push((
                        e.name.clone(),
                        site.clone(),
                        cell.status,
                        cell.url.clone().unwrap_or_default(),
                    ));
                }
            }
            if doctor_review_needs_human(cell.status, cell.note.as_deref().unwrap_or("")) {
                review_needs_human += 1;
                review_needs_human_items.push((
                    e.name.clone(),
                    site.clone(),
                    cell.status,
                    cell.url.clone().unwrap_or_default(),
                ));
            }
            if !doctor_should_check(cell.status, cell.verify_hash.is_some()) {
                continue;
            }
            let hash = cell
                .verify_hash
                .clone()
                .or_else(|| e.torrents.keys().next().cloned());
            let Some(hash) = hash else { continue };
            let (priority, at_order, last_seed_check) =
                doctor_pick_order(cell.status, cell.at, cell.last_seed_check.unwrap_or(0));
            picks.push((
                priority,
                at_order,
                last_seed_check,
                hash,
                e.name.clone(),
                site.clone(),
                cell.note.clone().unwrap_or_default(),
            ));
        }
    }
    // 新发布/候选优先；同一优先级里刚出结论的排前面，再按最久没核验的排；
    // 最后才按 hash 稳定排序。新发种子的 `last_seed_check` 往往比老格子新，
    // 如果先按它升序，刚发的反而会被几十条老格子挤到截断线以外。
    picks.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(a.1.cmp(&b.1))
            .then(a.2.cmp(&b.2))
            .then(a.3.cmp(&b.3))
    });
    // 同一个 hash 可能出现在多个内容条目里；排序键已经变了，不能再用
    // `dedup_by` 指望相邻，按 hash 去重并保留排序后最靠前的那条。
    let mut seen = std::collections::HashSet::new();
    picks.retain(|pick| seen.insert(pick.3.clone()));
    let pending_total = picks.len();
    picks.truncate(10);
    review_without_seed_items
        .sort_by(|a, b| (a.1.as_str(), a.0.as_str()).cmp(&(b.1.as_str(), b.0.as_str())));
    review_needs_human_items
        .sort_by(|a, b| (a.1.as_str(), a.0.as_str()).cmp(&(b.1.as_str(), b.0.as_str())));
    review_waiting_items.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(a.1.as_str().cmp(b.1.as_str()))
            .then(a.2.as_str().cmp(b.2.as_str()))
    });
    review_waiting_items.truncate(10);
    let mut checks: Vec<(String, String, String, String, String)> = Vec::new();
    for (_, _, _, hash, name, site, note) in picks {
        let state = match qb.tracker_info(&hash) {
            Ok(infos) => bsend::qbittorrent::tracker_status_note(&infos),
            Err(e) => format!("查 tracker 失败：{e:#}"),
        };
        // 当前 tracker 状态放最前，旧备注单独交给展示层加“旧备注”前缀。
        checks.push((hash, name, site, state, note));
    }

    if json {
        let alert_json: Vec<serde_json::Value> = summary
            .recent_alerts
            .iter()
            .map(|(ts, level, message)| {
                serde_json::json!({"timestamp": ts, "level": level, "message": message})
            })
            .collect();
        let checks_json: Vec<serde_json::Value> = checks
            .iter()
            .map(|(hash, name, site, state, note)| {
                serde_json::json!({
                    "hash": hash,
                    "name": name,
                    "site": site,
                    "trackerState": state,
                    "note": if note.is_empty() { serde_json::Value::Null } else { serde_json::Value::String(note.clone()) },
                })
            })
            .collect();
        let review_items_json =
            |items: &[(String, String, CoverageStatus, String)]| -> Vec<serde_json::Value> {
                items
                    .iter()
                    .map(|(name, site, status, url)| {
                        serde_json::json!({
                            "name": name,
                            "site": site,
                            "status": status.label(),
                            "url": if url.is_empty() { serde_json::Value::Null } else { serde_json::Value::String(url.clone()) },
                        })
                    })
                    .collect()
            };
        let without_seed_json = review_items_json(&review_without_seed_items);
        let needs_human_json = review_items_json(&review_needs_human_items);
        let waiting_json: Vec<serde_json::Value> = review_waiting_items
            .iter()
            .map(|(last, site, name, status, url)| {
                serde_json::json!({
                    "name": name,
                    "site": site,
                    "status": status.label(),
                    "url": if url.is_empty() { serde_json::Value::Null } else { serde_json::Value::String(url.clone()) },
                    "lastReviewCheck": if *last > 0 { serde_json::Value::from(*last) } else { serde_json::Value::Null },
                })
            })
            .collect();
        let body = serde_json::json!({
            "qbittorrent": version,
            "torrentCount": doctor_torrent_count_json(
                torrents.len(),
                torrent_count_note.as_deref()
            ),
            "torrentCountError": torrent_count_note,
            "log": {
                "total": summary.total,
                "warnings": summary.warnings,
                "criticals": summary.criticals,
                "wakeEvents": summary.wake_events,
                "wakeEventsLastHour": summary.wakes_recent,
                "recentAlerts": alert_json,
                "error": log_error,
            },
            "wakeAdvice": advice,
            "torrentErrors": torrent_errors.len(),
            "torrentErrorsError": torrent_error_note,
            "torrentErrorItems": torrent_errors
                .iter()
                .map(|t| serde_json::json!({
                    "hash": t.hash,
                    "name": t.name,
                    "state": t.state,
                    "savePath": t.save_path,
                }))
                .collect::<Vec<_>>(),
            "followupLastExit": followup.as_ref().map(|f| f.exit_code),
            "followupLastRun": followup.as_ref().map(|f| f.finished_at),
            "followupLog": followup.as_ref().map(|f| f.log_name.clone()),
            "followupEmptyRun": followup.as_ref().map(|f| f.empty_run),
            "followupAdvice": followup_note,
            "scheduledLastRun": scheduled.as_ref().map(|s| s.last_run),
            "scheduledLastResult": scheduled.as_ref().map(|s| s.last_result),
            "scheduledNextRun": scheduled.as_ref().map(|s| s.next_run),
            "scheduledAdvice": scheduled_note,
            "coverageBackupCount": backup_summary.as_ref().map(|s| s.count),
            "coverageBackupBytes": backup_summary.as_ref().map(|s| s.bytes),
            "coverageBackupAdvice": backup_note,
            "pendingTotal": pending_total,
            "reviewWaiting": review_cells,
            "reviewWithoutSeed": review_without_hash,
            "reviewWithoutSeedItems": without_seed_json,
            "reviewNeedsHuman": review_needs_human,
            "reviewNeedsHumanItems": needs_human_json,
            "reviewWaitingItems": waiting_json,
            "pendingChecks": checks_json,
        });
        println!("{}", serde_json::to_string_pretty(&body)?);
        return Ok(());
    }

    println!("{version}");
    println!(
        "{}",
        doctor_torrent_count_text(torrents.len(), torrent_count_note.as_deref())
    );
    match &log_error {
        Some(err) => println!("日志读取失败：{err}"),
        None => {
            println!(
                "日志 {} 条：警告 {}、严重 {}；系统唤醒重播 {} 次（最近 {} 分钟 {} 次）",
                summary.total,
                summary.warnings,
                summary.criticals,
                summary.wake_events,
                WAKE_WINDOW_SECS / 60,
                summary.wakes_recent
            );
            if !summary.recent_alerts.is_empty() {
                println!("最近告警：");
                for (ts, level, message) in &summary.recent_alerts {
                    println!(
                        "  {} [{}] {}",
                        relative_time_text(*ts, now),
                        if *level >= 8 { "严重" } else { "警告" },
                        truncate_chars(message, 160)
                    );
                }
            }
        }
    }
    if let Some(advice) = advice {
        println!("\n唤醒判读：{advice}");
    }
    match &torrent_error_note {
        Some(err) => println!("\n下载器报错种子：查不到（{err}）"),
        None if torrent_errors.is_empty() => {}
        None => {
            println!(
                "\n下载器里报错的种子：{} 条（文件被移走或存储不可访问时这些内容已经不可能做种）",
                torrent_errors.len()
            );
            for t in torrent_errors.iter().take(5) {
                println!(
                    "  [{}] {}（{}）",
                    t.state,
                    truncate_chars(&t.name, 60),
                    t.save_path
                );
            }
            if torrent_errors.len() > 5 {
                println!("  另 {} 条看 --json", torrent_errors.len() - 5);
            }
        }
    }
    if let Some(dir) = followup_dir.as_deref() {
        match &followup {
            Some(f) => println!(
                "\n后台回访：上次 {}结束 exit={}（{}）",
                relative_time_text(f.finished_at, now),
                f.exit_code,
                f.log_name
            ),
            None => println!("\n后台回访：{} 里还没有 followup-*.log", dir.display()),
        }
        if let Some(note) = &followup_note {
            println!("  {note}");
        }
    }
    match &scheduled {
        Some(s) => {
            println!(
                "\n计划任务 BoxSend Followup：上次 {}（结果 {}），下次 {}",
                scheduled_last_text(s.last_run, now),
                s.last_result,
                scheduled_next_text(s.next_run, now)
            );
            if let Some(note) = &scheduled_note {
                println!("  {note}");
            }
        }
        None => println!("\n计划任务 BoxSend Followup：读不到状态（任务没装或不在 Windows）"),
    }
    if let Some(note) = &backup_note {
        println!("\n{note}");
    }
    if checks.is_empty() {
        println!("\n待核验种子：没有（覆盖记录里没有“校验中”或“候选待审”的格子）");
    } else {
        println!(
            "\n待核验种子：共 {pending_total} 条，列出前 {} 条（发布后等 tracker 的优先）",
            checks.len()
        );
        for (hash, name, site, state, note) in &checks {
            let detail = truncate_chars(&doctor_detail(state, note), 180);
            println!(
                "  {} {}（{}）：{}",
                hash,
                truncate_chars(name, 40),
                site,
                detail
            );
        }
    }
    if review_cells > 0 {
        println!(
            "\n等站点审核/候选：共 {review_cells} 个格子；下一批回访（最久没看的 {} 条）：",
            review_waiting_items.len()
        );
        for (last, name, site, status, url) in &review_waiting_items {
            println!(
                "  {}：{}",
                review_check_age_text(*last, now),
                doctor_review_item_line(name, site, *status, url).trim_start()
            );
        }
    }
    if review_without_hash > 0 {
        println!(
            "\n另有 {review_without_hash} 个站点格子等审核或候选，种子还没挂回 qB，不在上面的待核验队列里"
        );
        for (name, site, status, url) in &review_without_seed_items {
            println!("{}", doctor_review_item_line(name, site, *status, url));
        }
    }
    if review_needs_human > 0 {
        println!(
            "\n另有 {review_needs_human} 个格子审核没过或站上已找不到，需要人工处理（改种、重发或清 qB 残留）"
        );
        for (name, site, status, url) in &review_needs_human_items {
            println!("{}", doctor_review_item_line(name, site, *status, url));
        }
    }
    Ok(())
}

/// 计划任务上次运行：从未跑过时不能按 1970 年算成“两万天前”。
fn scheduled_last_text(last_run: i64, now: i64) -> String {
    if last_run <= 0 {
        "从未运行".to_string()
    } else {
        relative_time_text(last_run, now)
    }
}

/// 计划任务下次运行：没有触发器时写“没有下一次”，不能显示“已到期”让人误以为马上会跑。
fn scheduled_next_text(next_run: i64, now: i64) -> String {
    if next_run <= 0 {
        "没有下一次".to_string()
    } else {
        until_time_text(next_run, now)
    }
}

/// 下次运行离现在多久：计划任务的下一次时间是未来，不能套“x 分钟前”。
fn until_time_text(ts: i64, now: i64) -> String {
    let delta = ts - now;
    if delta <= 0 {
        "已到期".to_string()
    } else if delta < 3600 {
        format!("{} 分钟后", delta / 60)
    } else if delta < 86400 {
        format!("{} 小时后", delta / 3600)
    } else {
        format!("{} 天后", delta / 86400)
    }
}

fn relative_time_text(ts: i64, now: i64) -> String {
    // 只用于终端展示：告警离现在多久比绝对时间更好判读。
    let delta = (now - ts).max(0);
    if delta < 60 {
        format!("{delta} 秒前")
    } else if delta < 3600 {
        format!("{} 分钟前", delta / 60)
    } else if delta < 86400 {
        format!("{} 小时前", delta / 3600)
    } else {
        format!("{} 天前", delta / 86400)
    }
}

/// 待审核格子上次回访的时间：没有任何时间时说明这轮还没轮到，不要显示成 1970 年。
fn review_check_age_text(last: i64, now: i64) -> String {
    if last <= 0 {
        "还没回访".to_string()
    } else {
        format!("上次回访 {}", relative_time_text(last, now))
    }
}

fn truncate_chars(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max).collect();
    out.push('…');
    out
}

/// 待跟进清单至少要把站点给的地址带上；备注里已有同一地址就不重复。
fn follow_note_with_url(cell: &bsend::index::SiteCoverage) -> Option<String> {
    let note = cell.note.clone().unwrap_or_default();
    let Some(url) = cell.url.as_deref().filter(|u| !u.is_empty()) else {
        return cell.note.clone();
    };
    if note.contains(url) {
        return cell.note.clone();
    }
    Some(if note.is_empty() {
        url.to_string()
    } else {
        format!("{note}；{url}")
    })
}

fn status_key(status: CoverageStatus) -> String {
    serde_json::to_value(status)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_else(|| status.label().to_owned())
}

fn status_counts_json(counts: &BTreeMap<CoverageStatus, usize>) -> BTreeMap<String, usize> {
    counts.iter().map(|(st, n)| (status_key(*st), *n)).collect()
}

fn status_follow_json(follow: &BTreeMap<CoverageStatus, Vec<String>>) -> serde_json::Value {
    let mut out = serde_json::Map::new();
    for st in [
        CoverageStatus::PendingOffers,
        CoverageStatus::CandidatePending,
        CoverageStatus::PendingReview,
        CoverageStatus::ReviewRejected,
        CoverageStatus::GoneFromSite,
    ] {
        out.insert(status_key(st), serde_json::json!([]));
    }
    // 先铺齐五类空数组，再把实际条目（包括以后新增的待跟进状态）覆盖进去，避免漏分类。
    for (st, items) in follow {
        out.insert(status_key(*st), serde_json::json!(items));
    }
    serde_json::Value::Object(out)
}

pub(super) fn cmd_status(cfg: &Config, json: bool) -> Result<()> {
    let index = ContentIndex::load(&cfg.coverage_state_path());
    warn_if_index_unreadable(&index);
    let mut by_status: BTreeMap<CoverageStatus, usize> = BTreeMap::new();
    let mut member_torrents = 0usize;
    let mut gone = 0usize;
    let mut resolved_sources = 0usize;
    let mut posted_unresolved = 0usize;
    let mut drafts = Vec::new();
    // 待跟进的几类都要点名（光有总数没法跟进）：每类一个清单，附一句站点当时说的话
    let mut follow: BTreeMap<CoverageStatus, Vec<String>> = BTreeMap::new();
    let mut posted_unresolved_items: Vec<String> = Vec::new();
    let mut pending_by_status: BTreeMap<CoverageStatus, usize> = BTreeMap::new();
    for e in index.contents.values() {
        member_torrents += e.torrents.len();
        if e.torrents.is_empty() {
            gone += 1;
        }
        if e.source.as_ref().is_some_and(|s| s.is_resolved()) {
            resolved_sources += 1;
        }
        for (site, cell) in &e.coverage {
            *by_status.entry(cell.status).or_insert(0) += 1;
            if cell.status == CoverageStatus::ReviewPending
                && is_qb_mount_unresolved(cell.note.as_deref())
            {
                posted_unresolved += 1;
                posted_unresolved_items.push(follow_up_item(&e.name, site, cell.note.as_deref()));
            }
            // 等站点侧动作的几类（操作提示和原始回包留给 audit）
            if cell.status.is_review_related() || cell.status == CoverageStatus::PendingOffers {
                let note = follow_note_with_url(cell);
                follow.entry(cell.status).or_default().push(follow_up_item(
                    &e.name,
                    site,
                    note.as_deref(),
                ));
            }
            match cell.status {
                CoverageStatus::ReseedDraft => {
                    drafts.push(format!("「{}」→ {}", e.name, site));
                }
                // Listed from `report.wait_source` below (deduped by name);
                // keep it out of the pending bucket, same as before.
                CoverageStatus::WaitSource => {}
                st if !st.is_settled() => {
                    *pending_by_status.entry(st).or_insert(0) += 1;
                }
                _ => {}
            }
        }
    }
    // Per-site numbers come from the shared report builder, so `status` and
    // `report` stay on the same coverage counting rules.
    let path_text = cfg.coverage_state_path().display().to_string();
    let mut report = CoverageReport::build(
        &index,
        &cfg.sites,
        0,
        bsend::coverage::now_unix(),
        &path_text,
    );
    // 待发清单按 qB 里最后一次扫描到的 tracker 派生，与 autopost 的实时口径一致；
    // 这样 status 不会再显示只有旧记录才有的草稿。
    let allow: HashSet<String> = cfg.coverage.auto_reseed_sites.iter().cloned().collect();
    let mut limits: HashMap<String, usize> = HashMap::new();
    for site in &cfg.sites {
        let rules = cfg.coverage.rules_for(&site.id);
        limits.insert(site.id.clone(), rules.daily_limit() as usize);
    }
    report.derive_qb_gap_drafts_from_index(&index, &cfg.sites, &allow, &limits);

    // Whitelisted sites without a draft: call this out even on a fresh index,
    // because listing a site in the whitelist on its own never produces drafts.
    let no_draft = whitelist_without_drafts(&report, &cfg.coverage.auto_reseed_sites);

    // 草稿按白名单拆分：未启用组只计数、不改覆盖记录，不算待发
    let (enabled_drafts, disabled_drafts) = split_drafts_by_allow(&report, &allow);
    if json {
        let mut draft_counts = BTreeMap::new();
        for s in &report.sites {
            draft_counts.insert(s.site_id.clone(), draft_count_for_site(&report, &s.site_id));
        }
        let follow_up_total: usize =
            follow.values().map(Vec::len).sum::<usize>() + posted_unresolved;
        let value = serde_json::json!({
            "indexPath": path_text,
            "contents": index.contents.len(),
            "memberTorrents": member_torrents,
            "goneContents": gone,
            "resolvedSources": resolved_sources,
            "byStatus": status_counts_json(&by_status),
            "followUpTotal": follow_up_total,
            "followUp": status_follow_json(&follow),
            "postedUnresolved": posted_unresolved,
            "postedUnresolvedItems": posted_unresolved_items,
            "pendingByStatus": status_counts_json(&pending_by_status),
            "whitelistWithoutDrafts": no_draft,
            "draftCountsBySite": draft_counts,
            "enabledDrafts": enabled_drafts,
            "disabledDrafts": disabled_drafts,
            "reseedDraftItems": drafts,
            "totals": report.totals,
            "sites": report.sites,
            "waitSource": report.wait_source,
        });
        println!("{}", serde_json::to_string_pretty(&value)?);
        return Ok(());
    }

    println!(
        "索引（{}）：{} 段内容、{} 条成员种子",
        cfg.coverage_state_path().display(),
        index.contents.len(),
        member_torrents
    );
    if gone > 0 {
        println!("  归档倒计时中（下载器里已消失）：{gone}");
    }
    println!("  源种已定位：{resolved_sources}");

    // Whitelisted sites without a draft: call this out even on a fresh index,
    // because listing a site in the whitelist on its own never produces drafts.
    if !no_draft.is_empty() {
        let names: Vec<String> = no_draft
            .iter()
            .map(|id| {
                report
                    .sites
                    .iter()
                    .find(|s| s.site_id == *id)
                    .map(|s| {
                        if s.name.is_empty() {
                            id.clone()
                        } else {
                            format!("{}（{}）", s.name, id)
                        }
                    })
                    .unwrap_or_else(|| id.clone())
            })
            .collect();
        println!("\n白名单站点暂无草稿：{}", names.join("、"));
        println!(
            "  以上站点本轮没有可发条目：qB 里没有缺口，或源种子未定位、内容已消失。待发由 `bsend autopost` 每轮按 qB 实时缺口生成；`bsend scan` 只刷新索引。"
        );
    }

    if by_status.is_empty() {
        println!("还没有任何处理记录：先 `bsend scan` 建索引；辅种或发种成功后才会写处理记录。");
        return Ok(());
    }
    println!("覆盖分布：");
    for (st, n) in &by_status {
        println!("  {} {}", st.label(), n);
    }
    let follow_total: usize = follow.values().map(Vec::len).sum::<usize>() + posted_unresolved;
    if follow_total > 0 {
        println!("  待跟进（等站点侧动作，程序不自动重试）：");
        let groups: [(&CoverageStatus, &str); 5] = [
            (
                &CoverageStatus::PendingOffers,
                "等走候选入口（站点判种子过大，需到该站候选页提交）",
            ),
            (
                &CoverageStatus::CandidatePending,
                "候选已提交（等站点审核；审核通过后 followup 会自动挂回 qB，也可 `bsend pull`）",
            ),
            (
                &CoverageStatus::PendingReview,
                "等站点审核（每轮自动发种开头、以及 `bsend followup` 会回访；审完自动把站点种子挂回 qB）",
            ),
            (
                &CoverageStatus::ReviewRejected,
                "站点审核没过（要人改简介或种子后在站上处理；程序不重发）",
            ),
            (
                &CoverageStatus::GoneFromSite,
                "站上已找不到（下载器里那条还挂着该站 tracker，删不删由人定）",
            ),
        ];
        for (st, title) in groups {
            let Some(items) = follow.get(st) else {
                continue;
            };
            println!("    {title}：{}", items.len());
            print_follow_up_items(items);
        }
        if posted_unresolved > 0 {
            println!(
                "    站上已发、qB 未挂回：{posted_unresolved}（按详情页用 `bsend pull` 挂回，勿重发）"
            );
            print_follow_up_items(&posted_unresolved_items);
        }
        println!(
            "      （清单只列前 10 条；回访：`bsend followup`，明细：`bsend audit --days 7`）"
        );
    }

    println!("\n单站覆盖（按 qB 里是否已有该站 tracker 计算）：");
    let header = [
        pad_right("站点", 14),
        pad_left("已有", 6),
        pad_left("缺口", 6),
        pad_left("覆盖率", 8),
        pad_left("草稿", 6),
        pad_left("已跳过", 6),
    ];
    println!("  {}", header.join(" "));
    for s in &report.sites {
        let label = if s.name.is_empty() {
            s.site_id.as_str()
        } else {
            s.name.as_str()
        };
        let skipped = s
            .by_status
            .get(&CoverageStatus::Skipped)
            .copied()
            .unwrap_or(0);
        let row = [
            pad_right(label, 14),
            pad_left(&commas(s.qb_covered as i64), 6),
            pad_left(&commas(s.qb_missing as i64), 6),
            pad_left(&format!("{:.1}%", s.qb_ratio * 100.0), 8),
            pad_left(&commas(draft_count_for_site(&report, &s.site_id) as i64), 6),
            pad_left(&commas(skipped as i64), 6),
        ];
        println!("  {}", row.join(" "));
    }
    println!(
        "  已有 = qB 里有该站 tracker 的内容数；缺口 = 全库内容数 − 已有；覆盖率 = 已有 / 全库内容数（当前 {} 条）",
        commas(report.totals.contents as i64)
    );
    println!("  已跳过 = 命中内容类型黑名单等按策略不再自动发的草稿（第二轮起不再入队）");
    println!("\n待发草稿 {} 条", enabled_drafts.len());
    if !disabled_drafts.is_empty() {
        let mut disabled_sites: Vec<&str> = disabled_drafts
            .iter()
            .map(|d| d.target_site.as_str())
            .collect();
        disabled_sites.sort_unstable();
        disabled_sites.dedup();
        println!(
            "目标站未启用 {} 条（{}）—— 不在自动发种白名单，不算待发；以后加白名单仍可用",
            disabled_drafts.len(),
            disabled_sites.join("、")
        );
    }

    if !pending_by_status.is_empty() {
        let total: usize = pending_by_status.values().sum();
        let parts: Vec<String> = pending_by_status
            .iter()
            .map(|(st, n)| format!("{} {n}", st.label()))
            .collect();
        println!(
            "\n待办覆盖记录（共 {total}）：{}（下一轮会接着处理）",
            parts.join("、")
        );
    }
    if !drafts.is_empty() {
        println!("\n转种草稿（{}）：", drafts.len());
        for d in drafts.iter().take(20) {
            println!("  {d}");
        }
        if drafts.len() > 20 {
            println!("  … 共 {} 条", drafts.len());
        }
    }
    // Reuse the report's wait-source list: per-site cells would count the same
    // content name once per site, while the report dedupes by content name.
    if !report.wait_source.is_empty() {
        println!("\n待找源（{}）：", report.wait_source.len());
        for n in report.wait_source.iter().take(20) {
            println!("  {n}");
        }
        if report.wait_source.len() > 20 {
            println!("  … 共 {} 条", report.wait_source.len());
        }
    }
    Ok(())
}

/// 读取 qB 实时缺口生成的草稿，并按目标站过滤。只读索引，不拿覆盖锁。
fn draft_allow_sites(
    auto_reseed_sites: &[String],
    sites: &[bsend::config::SiteConf],
    requested: Option<&str>,
) -> HashSet<String> {
    let mut allow: HashSet<String> = auto_reseed_sites.iter().cloned().collect();
    let Some(requested) = requested.map(str::trim).filter(|s| !s.is_empty()) else {
        return allow;
    };
    if let Some(conf) = sites.iter().find(|s| s.id.eq_ignore_ascii_case(requested)) {
        // 手动点名某个目标站时，不能因为它不在自动发种白名单里就被过滤掉。
        allow.insert(conf.id.clone());
    }
    allow
}

fn draft_site_limits(cfg: &Config, only: Option<&str>) -> HashMap<String, usize> {
    if only.is_some() {
        return HashMap::new();
    }
    let mut limits = HashMap::new();
    for site in &cfg.sites {
        let rules = cfg.coverage.rules_for(&site.id);
        limits.insert(site.id.clone(), rules.daily_limit() as usize);
    }
    limits
}

fn load_draft_candidates(
    cfg: &Config,
    site: Option<&str>,
    only: Option<&str>,
    quiet: bool,
    candidate: bool,
) -> Result<Vec<bsend::report::DraftRow>> {
    let index = ContentIndex::load(&cfg.coverage_state_path());
    let path_text = cfg.coverage_state_path().display().to_string();
    let mut report = CoverageReport::build(
        &index,
        &cfg.sites,
        20,
        bsend::coverage::now_unix(),
        &path_text,
    );
    let allow = draft_allow_sites(&cfg.coverage.auto_reseed_sites, &cfg.sites, site);
    let limits = draft_site_limits(cfg, only);
    report
        .derive_qb_gap_drafts_from_index_candidate(&index, &cfg.sites, &allow, &limits, candidate);
    if report.drafts.is_empty() {
        if !quiet {
            println!(
                "没有可发条目：qB 里没有目标站缺口，或源种子还没定位。先 `bsend scan` 刷新索引。"
            );
        }
        return Ok(Vec::new());
    }
    let site_filter = site.map(str::trim).filter(|s| !s.is_empty());
    let candidates: Vec<bsend::report::DraftRow> = report
        .drafts
        .into_iter()
        .filter(|d| site_filter.is_none_or(|s| d.target_site.eq_ignore_ascii_case(s)))
        .collect();
    if candidates.is_empty() && !quiet {
        let wanted = site_filter.unwrap_or("指定站");
        println!("没有可发条目：目标站「{wanted}」当前没有缺口草稿。");
    }
    Ok(candidates)
}

fn print_draft_list(candidates: &[bsend::report::DraftRow], hint: &str) {
    println!(
        "可发条目（{} 条，按 qB 缺口现场生成）。{hint}",
        candidates.len()
    );
    for (i, d) in candidates.iter().take(200).enumerate() {
        println!(
            "  #{} 「{}」{} → {}（源：{}）",
            i + 1,
            d.name,
            d.source_site,
            d.target_site,
            d.source_url
        );
    }
    if candidates.len() > 200 {
        println!("  ……只显示前 200 条，共 {} 条。", candidates.len());
    }
}

fn pick_draft(
    candidates: &[bsend::report::DraftRow],
    draft: Option<usize>,
    only: Option<&str>,
) -> Result<bsend::report::DraftRow> {
    if let Some(filter) = only.map(str::trim).filter(|s| !s.is_empty()) {
        candidates
            .iter()
            .find(|d| d.name.contains(filter) || d.content_key.starts_with(filter))
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("没有名称或 content key 含「{filter}」的草稿"))
    } else {
        let n = draft.ok_or_else(|| anyhow::anyhow!("草稿序号和筛选条件至少要有一个"))?;
        candidates
            .get(n.checked_sub(1).unwrap_or(usize::MAX))
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("没有第 {n} 条草稿（共 {} 条）", candidates.len()))
    }
}

fn drafts_json(candidates: &[bsend::report::DraftRow]) -> serde_json::Value {
    serde_json::json!(candidates
        .iter()
        .map(|d| serde_json::json!({
            "contentKey": d.content_key,
            "name": d.name,
            "sourceSite": d.source_site,
            "targetSite": d.target_site,
            "sourceUrl": d.source_url,
        }))
        .collect::<Vec<_>>())
}

/// 发种前只读检查：选定草稿后跑审阅、目标站判重和发布门禁，不写覆盖记录。
pub(super) fn cmd_preflight(
    cfg: &Config,
    draft: Option<usize>,
    only: Option<&str>,
    site: Option<&str>,
    auto_images: bool,
    candidate: bool,
    json: bool,
) -> Result<()> {
    let candidates = load_draft_candidates(cfg, site, only, json, candidate)?;
    if candidates.is_empty() {
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({"drafts": []}))?
            );
        }
        return Ok(());
    }
    if draft.is_none() && only.is_none() {
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "drafts": drafts_json(&candidates),
                    "selected": null,
                }))?
            );
        } else {
            print_draft_list(
                &candidates,
                "`bsend preflight --draft N` 检查第 N 条（只读，不上传）：",
            );
        }
        return Ok(());
    }
    let d = pick_draft(&candidates, draft, only)?;
    let req = bsend::reseed::request_from_draft(
        &d.content_key,
        &d.name,
        &d.source_site,
        &d.source_url,
        &d.target_site,
    );
    let mut log = |line: &str| {
        if json {
            eprintln!("  {line}");
        } else {
            println!("  {line}");
        }
    };
    // 预检也要按站点节奏走：判重可能是两次搜索（IMDb + 片名），
    // 传 None 会让 hdtime 这类“两次搜索间隔 60 秒”的站直接撞限流。
    let throttle = bsend::SiteThrottle::from_coverage(&cfg.coverage).with_state_path(
        cfg.coverage_state_path()
            .with_file_name("throttle-state.json"),
    );
    let report = bsend::reseed::preflight_reseed_candidate(
        cfg,
        &req,
        &mut log,
        Some(&throttle),
        auto_images,
        candidate,
    )?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report.to_json(0))?);
    } else {
        println!("{}", report.render(200));
        println!("以上为只读检查（未提交）。确认无误后再用 `bsend reseed --draft N --yes` 真发。");
    }
    Ok(())
}

/// 转种草稿的审阅与提交：`--draft N` 审阅第 N 条（不 POST），加 `--yes` 才真发
pub(super) fn cmd_reseed(
    cfg: &Config,
    draft: Option<usize>,
    yes: bool,
    candidate: bool,
    only: Option<&str>,
    site: Option<&str>,
    auto_images: bool,
) -> Result<()> {
    if yes {
        bsend::config::ensure_publish_enabled(cfg)?;
    }
    // 只有真提交会写覆盖记录；审阅路径不拿锁，避免看草稿也卡住后台任务。
    let _coverage_lock = if yes {
        Some(bsend::lock::coverage_lock(cfg)?)
    } else {
        None
    };
    let candidates = load_draft_candidates(cfg, site, only, false, candidate)?;
    if candidates.is_empty() {
        return Ok(());
    }
    if draft.is_none() && only.is_none() {
        // 按站点筛选时序号只在该站列表里有效；提示里带上同一站，避免复制命令后
        // 落到全局列表的第 N 条，发到别的站。
        let hint = match site.map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => {
                format!("`bsend reseed --site {s} --draft N` 审阅第 N 条，加 `--yes` 真提交：")
            }
            None => "`bsend reseed --draft N` 审阅第 N 条，加 `--yes` 真提交：".to_string(),
        };
        print_draft_list(&candidates, &hint);
        return Ok(());
    }
    let d = pick_draft(&candidates, draft, only)?;
    let req = bsend::reseed::request_from_draft(
        &d.content_key,
        &d.name,
        &d.source_site,
        &d.source_url,
        &d.target_site,
    );
    let mut log = |line: &str| println!("  {line}");
    if !yes {
        let rep = bsend::reseed::review_reseed_with_options_candidate(
            cfg,
            &req,
            &mut log,
            None,
            auto_images,
            candidate,
        )?;
        println!();
        println!("{}", rep.render(200));
        // 审阅标题里的“预检通过”只看预检项，不含发布门禁；这里把最终门禁
        // 一起摆出来，避免禁发词、图片下限这类硬阻断被人工看成“可以发”。
        let gates =
            bsend::reseed::review_gate_results_candidate(cfg, &req.target_site, &rep, candidate);
        for line in review_gate_lines(&gates) {
            println!("{line}");
        }
        if bsend::gates::all_passed(&gates) {
            println!("以上为审阅（未提交）。确认无误后加 `--yes` 真提交。");
        } else {
            println!("以上为审阅（未提交）；发布门禁未通过，不能真提交。");
        }
        return Ok(());
    }
    let mut index = ContentIndex::load(&cfg.coverage_state_path());
    let qb = connect_qb(cfg)?;
    let outcome = if candidate {
        bsend::reseed::run_reseed_candidate(cfg, &qb, &req, &mut index, &mut log, None)?
    } else {
        bsend::reseed::run_reseed(cfg, &qb, &req, &mut index, &mut log, None)?
    };
    println!("{}", outcome.display());
    // 手动发布同样要进 auto-audit：自动队列的日限额/失败冷却不能漏看这批。
    if let Err(e) = bsend::autopost::append_manual_audit(
        cfg,
        &req.target_site,
        &req.content_key,
        outcome.audit_result(),
        outcome.url(),
        &outcome.display(),
    ) {
        eprintln!("写发种审计失败（本次发布已成功，审计缺口需人工补）：{e}");
    }
    Ok(())
}

pub(super) fn cmd_pull(
    cfg: &Config,
    site: &str,
    url: &str,
    key: Option<&str>,
    file: Option<&std::path::Path>,
    force: bool,
) -> Result<()> {
    let _coverage_lock = bsend::lock::coverage_lock(cfg)?;
    let qb = connect_qb(cfg)?;
    let mut index = ContentIndex::load(&cfg.coverage_state_path());
    let mut log = |line: &str| println!("  {line}");
    let (status, detail) =
        bsend::reseed::pull_published(cfg, &qb, site, url, key, file, force, &mut index, &mut log)?;
    println!("挂回结果：{} → {}", status.label(), detail);
    Ok(())
}

/// 只读巡检各站收件箱：GET `messages.php` 列表页，列标题、发件人、时间、已读/未读和粗分类；
/// 带 `--bodies` 时只打开“审核不通过/删种/警告/下载受限”这几类消息读正文。
/// 带 `--unread` 时只保留未读消息，读正文也只读这些。
/// 不发站内信、不点“标记已读”、不改覆盖记录。
pub(super) fn cmd_inbox(
    cfg: &Config,
    sites: Option<Vec<String>>,
    limit: usize,
    concurrency: usize,
    bodies: usize,
    only_unread: bool,
    as_json: bool,
) -> Result<()> {
    let wanted: Vec<String> = match sites {
        Some(v) => v,
        None => {
            // 没指定站点时只扫“有发种记录”的站：数据源与 `bsend stats` 相同，
            // 避免把 147 个配置站全打开一遍。手动发过、日志里没有的站用 --sites 补。
            let data_dir = cfg
                .coverage_state_path()
                .parent()
                .map(std::path::Path::to_path_buf)
                .unwrap_or_else(|| std::path::PathBuf::from("."));
            bsend::poststats::site_post_stats(&data_dir)
                .into_iter()
                .map(|s| s.site)
                .collect()
        }
    };
    let mut ids: Vec<String> = wanted
        .into_iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    ids.sort();
    ids.dedup();
    if ids.is_empty() {
        anyhow::bail!("没有可巡检的站点：发种统计里没有记录；用 --sites 指定站点 id");
    }
    let adapters = build_adapters(cfg, &Some(ids.clone()))?;
    let missing: Vec<String> = ids
        .iter()
        .filter(|id| !adapters.iter().any(|a| &a.site_id == *id))
        .cloned()
        .collect();
    if !missing.is_empty() {
        eprintln!(
            "注意：这些站不在当前参与列表里，未巡检：{}",
            missing.join("、")
        );
    }
    if adapters.is_empty() {
        anyhow::bail!(
            "这些站点不在当前参与列表里，或不是可访问的 NexusPHP 站：{}",
            ids.join("、")
        );
    }
    if !as_json {
        println!(
            "只读巡检 {} 个站的收件箱（GET messages.php；{}）",
            adapters.len(),
            if bodies > 0 {
                format!(
                    "{}每站顺带读最多 {bodies} 条消息正文，不回信",
                    if only_unread { "只列未读；" } else { "" }
                )
            } else if only_unread {
                "只列未读，不点消息、不回信".to_string()
            } else {
                "不点消息、不回信".to_string()
            }
        );
    }
    let reports = bsend::inbox::scan_sites(&adapters, limit, concurrency);
    let mut reports = reports;
    if only_unread {
        let dropped = bsend::inbox::retain_unread(&mut reports);
        if !as_json {
            println!("只列未读消息，已忽略 {dropped} 条已读");
        }
    }
    if bodies > 0 {
        let errors = bsend::inbox::attach_bodies(&mut reports, &adapters, bodies);
        if !as_json {
            println!("顺带打开了每站最多 {bodies} 条需要看原因的消息正文");
        }
        for e in errors {
            eprintln!("读正文失败：{e}");
        }
    }
    if as_json {
        println!("{}", serde_json::to_string_pretty(&reports)?);
        return Ok(());
    }

    let ok = reports.iter().filter(|r| r.status == "ok").count();
    let failed = reports.len().saturating_sub(ok);
    let unread = reports
        .iter()
        .flat_map(|r| &r.messages)
        .filter(|m| m.unread)
        .count();
    let rejected = reports
        .iter()
        .flat_map(|r| &r.messages)
        .filter(|m| m.kind == bsend::inbox::InboxKind::ReviewRejected)
        .count();
    let approved = reports
        .iter()
        .flat_map(|r| &r.messages)
        .filter(|m| m.kind == bsend::inbox::InboxKind::ReviewApproved)
        .count();
    let removed = reports
        .iter()
        .flat_map(|r| &r.messages)
        .filter(|m| m.kind == bsend::inbox::InboxKind::TorrentRemoved)
        .count();
    let restricted = reports
        .iter()
        .flat_map(|r| &r.messages)
        .filter(|m| m.kind == bsend::inbox::InboxKind::DownloadRestricted)
        .count();
    let warned = reports
        .iter()
        .flat_map(|r| &r.messages)
        .filter(|m| m.kind == bsend::inbox::InboxKind::Warning)
        .count();
    println!(
        "结果：成功 {ok} 站、打不开 {failed} 站；未读 {unread} 条，审核不通过 {rejected} 条（含历史）、审核通过 {approved} 条（提示）、删种 {removed} 条、下载受限 {restricted} 条、警告 {warned} 条"
    );
    for report in &reports {
        if report.status != "ok" {
            let why = if report.login_expired {
                "登录态可能失效"
            } else {
                "请求失败"
            };
            println!("  {}：{why} — {}", report.site, report.error);
            continue;
        }
        let total = report.messages.len();
        let unread_here = report.messages.iter().filter(|m| m.unread).count();
        let head = if only_unread {
            format!("未读 {total} 条")
        } else {
            format!("最近 {total} 条消息，未读 {unread_here}")
        };
        println!(
            "  {}：{}{}",
            report.site,
            head,
            if report.title.is_empty() {
                String::new()
            } else {
                format!("（{}）", report.title)
            }
        );
        let mut other = 0;
        for msg in &report.messages {
            if msg.kind == bsend::inbox::InboxKind::Other {
                other += 1;
                continue;
            }
            println!(
                "    [{}]{} {}（{} / {}）{}",
                msg.kind.label(),
                if msg.unread { " [未读]" } else { "" },
                msg.title,
                if msg.sender.is_empty() {
                    "发件人未知"
                } else {
                    msg.sender.as_str()
                },
                if msg.at.is_empty() {
                    "时间未知"
                } else {
                    msg.at.as_str()
                },
                if msg.url.is_empty() {
                    String::new()
                } else {
                    format!(" {}", msg.url)
                }
            );
            if let Some(body) = &msg.body {
                println!("      正文：{body}");
            }
        }
        if other > 0 {
            println!("    其他消息 {other} 条（用 --json 看全部）");
        }
    }
    Ok(())
}

/// 回访站点审核：逐条打开“等站点审核 / 审核没过 / 站上已找不到”的详情页，按页面上的结论改格子；
/// 审完了就把站点种子下回来挂进 qB。不上传、不发帖。自动发种每轮开头也会跑一遍同样的回访。
#[allow(clippy::too_many_arguments)] // 命令入口：回访开关、站点、额度、筛选都要从 CLI 显式传入
pub(super) fn cmd_followup(
    cfg: &Config,
    dry_run: bool,
    all: bool,
    sites: Option<Vec<String>>,
    limit: Option<usize>,
    seeding_limit: usize,
    seeding_only: Option<String>,
    as_json: bool,
) -> Result<()> {
    // 回访会改格子、挂回 qB；和自动发种/扫描/补挂共用同一把锁。
    // 演练也拿锁：避免两个演练同时读、或和真写进程交错。
    let _coverage_lock = bsend::lock::coverage_lock(cfg)?;
    let qb = connect_qb(cfg)?;
    let mut index = ContentIndex::load(&cfg.coverage_state_path());
    let site_set: Option<HashSet<String>> = sites.map(|v| v.into_iter().collect());
    let opts = ReviewCheckOptions {
        all_posted: all,
        dry_run,
        sites: site_set.clone(),
        limit,
    };
    if !as_json && dry_run {
        println!("演练：照样打开详情页、下载站点种子来看结论，但不改覆盖记录、不往下载器里加种子");
    }
    let mut log = |line: &str| println!("  {line}");
    let s = bsend::review::recheck_reviews(cfg, &qb, &mut index, &opts, &mut log)?;
    let seed_opts = SeedingCheckOptions {
        dry_run,
        sites: site_set,
        limit: Some(seeding_limit),
        content_filter: seeding_only,
    };
    let seed = bsend::review::check_seeding(cfg, &qb, &mut index, &seed_opts, &mut log)?;
    if as_json {
        let mut out = serde_json::to_value(&s)?;
        out["seeding"] = serde_json::to_value(&seed)?;
        println!("{}", serde_json::to_string_pretty(&out)?);
        return Ok(());
    }
    println!(
        "回访结果：选出 {} 条，打开了 {} 条详情页（{}）",
        s.selected,
        s.checked,
        cfg.coverage_state_path().display()
    );
    println!(
        "  结论没变：仍在等审核 {}、仍是不通过或站上没有 {}",
        s.still_pending, s.still_bad
    );
    if s.still_fixed > 0 {
        println!(
            "  已按退审修正、站点还挂着旧横幅：{}（继续等审核，不退回“审核没过”）",
            s.still_fixed
        );
    }
    println!(
        "  新记下：等站点审核 {}、候选待审 {}、站点审核没过 {}、站上已找不到 {}",
        s.marked_pending, s.marked_candidate, s.marked_rejected, s.marked_gone
    );
    if dry_run {
        println!(
            "  审完了（正式回访才会改格子、挂回 qB）：{}",
            s.would_settle
        );
    }
    println!(
        "  审核结束已收尾：{}（站点种子已挂进 qB，或下载器里本来就在做种）",
        s.settled
    );
    println!(
        "  页面正常没有审核标记：{}；打不开不算结论：{}；没领到请求额度：{}",
        s.clean, s.errors, s.no_budget
    );
    if !s.items.is_empty() {
        println!("  逐条：");
        for item in &s.items {
            println!(
                "    [{}] {}（{}）{}",
                item.outcome.label(),
                item.name,
                item.site,
                if item.url.is_empty() {
                    String::new()
                } else {
                    format!(" {}", item.url)
                }
            );
            if !item.detail.is_empty() {
                println!("      {}", item.detail);
            }
        }
    }
    if s.selected == 0 {
        println!(
            "  没有要回访的条目（只看记了审核结论的格子{}）",
            if all {
                ""
            } else {
                "；加 --all 连自己发的、已在做种的也看一遍"
            }
        );
    }
    if seeding_limit == 0 {
        println!("做种核验：这轮按 --seeding-limit 0 跳过");
    } else {
        println!(
            "做种核验：选出 {} 条，查了 {} 条；确认在做种 {}、还在等 {}、站上没有 {}、下载器里找不到 {}；打不开 {}、没领到额度 {}、需人工补记录 {}",
            seed.selected,
            seed.checked,
            seed.confirmed,
            seed.pending,
            seed.gone,
            seed.missing,
            seed.errors,
            seed.no_budget,
            seed.needs_manual
        );
        if !seed.items.is_empty() {
            println!("  逐条：");
            for item in &seed.items {
                println!(
                    "    [{}] {}（{}）{}",
                    item.outcome.label(),
                    item.name,
                    item.site,
                    if item.url.is_empty() {
                        String::new()
                    } else {
                        format!(" {}", item.url)
                    }
                );
                if !item.detail.is_empty() {
                    println!("      {}", item.detail);
                }
            }
        }
    }
    Ok(())
}

/// 单站 formcheck 落盘记录。旧字段（site/verdict/fields/selects/core/soft/error/at）
/// 保持不变以兼容 sites 总账与 scripts/site-matrix.ps1；新增 action（绝对提交地址）
/// 与 selectOptions（下拉名 -> [[value, label], …] 选项表）。
pub(super) fn formcheck_fact(
    d: &bsend::reseed::FormDrill,
    core: &[String],
    soft: &[String],
) -> serde_json::Value {
    let select_options: serde_json::Map<String, serde_json::Value> = d
        .select_options
        .iter()
        .map(|(name, opts)| {
            let pairs: Vec<serde_json::Value> = opts
                .iter()
                .map(|(v, l)| serde_json::json!([v, l]))
                .collect();
            (name.clone(), serde_json::Value::Array(pairs))
        })
        .collect();
    let tag_options: Vec<serde_json::Value> = d
        .tag_decisions
        .iter()
        .map(|x| {
            serde_json::json!({
                "field": x.field,
                "value": x.value,
                "label": x.label,
                "check": x.check,
                "decision": if x.check {
                    "check"
                } else if x.reason.starts_with("未配置判据") {
                    "unknown"
                } else {
                    "skip"
                },
                "reason": x.reason,
            })
        })
        .collect();
    serde_json::json!({
        "site": d.site_id,
        "verdict": if d.error.is_some() { "fail" } else if core.is_empty() { "ok" } else { "gap" },
        "fields": d.field_count,
        "selects": d.select_count,
        "core": core,
        "soft": soft,
        "error": d.error,
        "errorKind": d.error_kind,
        "action": d.action,
        "selectOptions": serde_json::Value::Object(select_options),
        "tagOptions": tag_options,
        "tagUnknown": d.tag_unknown,
        "at": bsend::coverage::now_unix(),
    })
}

/// 发种表格演练（只审不发）：逐站拉 upload.php 跑与真实转种同一套字段构造，
/// 核对表单完备性与选档映射，绝不 POST。
pub(super) fn cmd_formcheck(cfg: &Config, sites: Option<Vec<String>>) -> Result<()> {
    let adapters = build_adapters(cfg, &sites)?;
    let info = bsend::reseed::drill_release();
    println!(
        "发种表格演练（只审不发，绝不 POST）｜样本「{}」｜共 {} 站\n",
        info.name,
        adapters.len()
    );
    let mut ok_n = 0usize;
    let mut gap_n = 0usize;
    let mut fail_n = 0usize;
    let mut facts: Vec<serde_json::Value> = Vec::new();
    for a in &adapters {
        let site_rules = cfg.coverage.rules_for(&a.site_id);
        let d = bsend::reseed::drill_upload_form_with_config(cfg, a, &site_rules);
        let core = d.core_gaps();
        let soft = d.soft_gaps();
        let icon = if d.error.is_some() {
            fail_n += 1;
            "✗"
        } else if core.is_empty() {
            ok_n += 1;
            "✅"
        } else {
            gap_n += 1;
            "⚠ "
        };
        let picks: Vec<String> = d
            .select_picks
            .iter()
            .map(|(f, l)| {
                let k = match f.as_str() {
                    "type" => "分类",
                    s if s.starts_with("source_sel") => "来源",
                    s if s.starts_with("medium_sel") => "媒介",
                    s if s.starts_with("codec_sel") => "编码",
                    s if s.starts_with("standard_sel") => "分辨率",
                    s if s.starts_with("audiocodec_sel") => "音频",
                    s if s.starts_with("processing_sel") => "处理",
                    s if s.starts_with("team_sel") => "制作组",
                    _ => "其他",
                };
                format!("{k}={l}")
            })
            .collect();
        let media = d.mediainfo_field.as_deref().unwrap_or("缺");
        let tags = if d.picked_tags.is_empty() {
            "—".to_string()
        } else {
            d.picked_tags.join("、")
        };
        let picks_text = if picks.is_empty() {
            "—".to_string()
        } else {
            picks.join(" ")
        };
        println!(
            "{icon} {:<16} 字段{:<3} 下拉{:<2} MediaInfo:{:<6} 标签:{:<4} 选档：{picks_text}",
            d.site_id, d.field_count, d.select_count, media, tags,
        );
        for g in core.iter().chain(soft.iter()) {
            println!("     · {g}");
        }
        facts.push(formcheck_fact(&d, &core, &soft));
    }
    println!(
        "\n汇总：{} 站｜表单齐 {}｜有缺口 {}｜不可发种 {}（权限/登录/无表单/其他）",
        adapters.len(),
        ok_n,
        gap_n,
        fail_n
    );
    let path = cfg
        .coverage_state_path()
        .parent()
        .map(|p| p.join("formcheck.json"))
        .unwrap_or_else(|| PathBuf::from("formcheck.json"));
    // 按站点合并历史结论：单站/小批实测只覆盖本次跑到的站，
    // 其余站保留最近一次结论（sites 总账按站点取最近，整体覆盖会把历史抹成「未测」）
    let mut old_results: Vec<serde_json::Value> = Vec::new();
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(arr) = v.get("results").and_then(|r| r.as_array()) {
                old_results = arr.clone();
            }
        }
    }
    let merged = merge_formcheck_results(&old_results, facts);
    let payload = serde_json::json!({
        "at": bsend::coverage::now_unix(),
        "sample": info.name,
        "results": merged,
    });
    let body = serde_json::to_string_pretty(&payload)?;
    match bsend::atomic_write(&path, body.as_bytes()) {
        Ok(_) => println!("实测结论已落盘：{}", path.display()),
        Err(e) => println!("实测结论落盘失败（不影响演练）：{e}"),
    }

    Ok(())
}

/// formcheck 结论按站点合并：未重跑站保留旧结论，重跑站以本次为准
pub(super) fn merge_formcheck_results(
    old: &[serde_json::Value],
    facts: Vec<serde_json::Value>,
) -> Vec<serde_json::Value> {
    let rerun: HashSet<&str> = facts
        .iter()
        .filter_map(|f| f.get("site").and_then(|s| s.as_str()))
        .collect();
    let mut merged: Vec<serde_json::Value> = old
        .iter()
        .filter(|o| {
            o.get("site")
                .and_then(|s| s.as_str())
                .is_some_and(|id| !rerun.contains(id))
        })
        .cloned()
        .collect();
    merged.extend(facts);
    merged
}

/// 落盘核对用的一条成员种子（hash + 下载器实时记账 + 文件清单）
pub(super) struct LayoutMember {
    hash: String,
    meta: bsend::models::LocalTorrent,
    files: Vec<(String, i64)>,
}

/// 落盘核对（只读）：抽若干内容，用下载器实时 name/save_path/文件清单，
/// 模拟「把这一段内容的种子推到另一个站时」会用哪个 savepath（与真实推种同一套判定）。
pub(super) fn cmd_layoutcheck(cfg: &Config, limit: usize, only: Option<String>) -> Result<()> {
    let index = ContentIndex::load(&cfg.coverage_state_path());
    warn_if_index_unreadable(&index);
    let qb = connect_qb(cfg)?;
    let only_lc = only.as_ref().map(|s| s.to_lowercase());
    let (mut shown, mut same_n, mut remap_n, mut bad_n) = (0usize, 0usize, 0usize, 0usize);
    println!("落盘核对（只读，不推种）｜按下载器实时 name/savePath/文件清单判定\n");
    for (key, entry) in index.contents.iter() {
        if shown >= limit {
            break;
        }
        if let Some(sub) = &only_lc {
            if !key.to_lowercase().contains(sub) && !entry.name.to_lowercase().contains(sub) {
                continue;
            }
        }
        // 实时记账（最多 4 条成员；拿不到的文件清单留空，判定会退回沿用）
        let mut members: Vec<LayoutMember> = Vec::new();
        for h in entry.torrents.keys().take(4) {
            let Some(meta) = qb.torrent_meta(h).ok().flatten() else {
                continue;
            };
            let files = qb.torrent_files(h).unwrap_or_default();
            members.push(LayoutMember {
                hash: h.to_string(),
                meta,
                files,
            });
        }
        if members.is_empty() {
            continue;
        }
        shown += 1;
        println!(
            "== 「{}」（{} 个成员在下载器里）",
            entry.name,
            members.len()
        );
        let base = &members[0];
        println!(
            "   基准 {:<10} {:<44} save={}  {} 个文件",
            &base.hash[..base.hash.len().min(10)],
            base.meta.name,
            base.meta.save_path,
            base.files.len()
        );
        for m in members.iter().skip(1) {
            let l = bsend::layout::plan_add_layout(
                &m.meta.name,
                &m.files,
                &base.meta.name,
                &base.meta.save_path,
                &base.files,
            );
            let tag = match &l {
                bsend::layout::AddLayout::Same { .. } => {
                    same_n += 1;
                    "同盘沿用"
                }
                bsend::layout::AddLayout::Remap { .. } => {
                    remap_n += 1;
                    "复用既有目录"
                }
                bsend::layout::AddLayout::Mismatch(_) => {
                    bad_n += 1;
                    "不能推"
                }
            };
            println!(
                "   {:<10} {:<44} save={}  → {}：{}",
                &m.hash[..m.hash.len().min(10)],
                m.meta.name,
                m.meta.save_path,
                tag,
                l.describe()
            );
        }
    }
    println!("\n汇总：{shown} 段内容｜同盘沿用 {same_n}｜复用既有目录 {remap_n}｜不能推 {bad_n}");
    Ok(())
}

pub(super) fn cmd_report(
    cfg: &Config,
    top: usize,
    json: Option<PathBuf>,
    sites: Option<Vec<String>>,
) -> Result<()> {
    let index = ContentIndex::load(&cfg.coverage_state_path());
    warn_if_index_unreadable(&index);
    let allow: Option<HashSet<String>> = sites.map(|v| v.into_iter().collect());
    let picked: Vec<bsend::config::SiteConf> = cfg
        .sites
        .iter()
        .filter(|s| allow.as_ref().is_none_or(|a| a.contains(&s.id)))
        .cloned()
        .collect();
    let path_text = cfg.coverage_state_path().display().to_string();
    let mut report = CoverageReport::build(
        &index,
        &picked,
        top,
        bsend::coverage::now_unix(),
        &path_text,
    );
    let allowed: HashSet<String> = cfg.coverage.auto_reseed_sites.iter().cloned().collect();
    let mut limits: HashMap<String, usize> = HashMap::new();
    for site in &picked {
        let rules = cfg.coverage.rules_for(&site.id);
        limits.insert(site.id.clone(), rules.daily_limit() as usize);
    }
    report.derive_qb_gap_drafts_from_index(&index, &picked, &allowed, &limits);
    if report.totals.contents == 0 {
        println!("索引是空的（{path_text}）：先跑 bsend scan");
        return Ok(());
    }

    let when = chrono::DateTime::from_timestamp(report.generated_at, 0)
        .map(|d| {
            d.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| report.generated_at.to_string());
    println!("覆盖报告 {path_text}");
    println!("生成时间 {when}");
    println!(
        "索引：{} 段内容、{} 条成员种子（归档倒计时 {}、源种已定位 {}）",
        commas(report.totals.contents as i64),
        commas(report.totals.member_torrents as i64),
        report.totals.gone_contents,
        report.totals.resolved_sources
    );
    println!();
    // 表头与数据行都按「终端显示宽度」补齐：中文是 2 列，用 {:<12} 会错位
    const COLS: [(&str, usize, bool); 14] = [
        ("站点", 12, false),
        ("历史已判", 8, true),
        ("历史已覆盖", 10, true),
        ("做种", 8, true),
        ("辅种", 6, true),
        ("转种", 6, true),
        ("站内没有", 9, true),
        ("待找源", 7, true),
        ("待人工", 7, true),
        ("失败", 6, true),
        ("已跳过", 6, true),
        ("qB已有", 8, true),
        ("qB缺口", 8, true),
        ("qB覆盖率", 9, true),
    ];
    let header: Vec<String> = COLS
        .iter()
        .map(|(t, w, right)| {
            if *right {
                pad_left(t, *w)
            } else {
                pad_right(t, *w)
            }
        })
        .collect();
    println!("{}", header.join(" "));
    for s in &report.sites {
        let n = |st: CoverageStatus| s.by_status.get(&st).copied().unwrap_or(0) as i64;
        let cells = [
            pad_right(&s.site_id, 12),
            pad_left(&commas(s.cells as i64), 8),
            pad_left(&commas(s.covered as i64), 10),
            pad_left(&commas(n(CoverageStatus::Seeding)), 8),
            pad_left(&commas(n(CoverageStatus::Assisted)), 6),
            pad_left(&commas(n(CoverageStatus::Reseeded)), 6),
            pad_left(&commas(n(CoverageStatus::Miss)), 9),
            pad_left(&commas(n(CoverageStatus::WaitSource)), 7),
            pad_left(&commas(n(CoverageStatus::ReviewPending)), 7),
            pad_left(&commas(n(CoverageStatus::Failed)), 6),
            pad_left(&commas(n(CoverageStatus::Skipped)), 6),
            pad_left(&commas(s.qb_covered as i64), 8),
            pad_left(&commas(s.qb_missing as i64), 8),
            pad_left(&format!("{:.1}%", s.qb_ratio * 100.0), 9),
        ];
        println!("{}", cells.join(" "));
    }
    println!(
        "历史已判/历史已覆盖是旧记录口径，仅供历史对比；qB 已有 = qB 里有该站 tracker 的内容数，缺口 = 全库内容数 − 已有，覆盖率 = 已有 / 全库内容数（{} 条）。",
        commas(report.totals.contents as i64)
    );

    if !report.uncovered.is_empty() {
        println!(
            "\n未覆盖最多（前 {} 条，按缺站数→体积）：",
            report.uncovered.len()
        );
        for it in &report.uncovered {
            println!(
                "  缺 {:>2} 站  {:>8}  {}",
                it.missing_sites.len(),
                size_text(it.total_size),
                it.name
            );
        }
    }
    if !report.drafts.is_empty() || !report.wait_source.is_empty() {
        println!(
            "\n转种草稿 {} 条、待找源 {} 条（详见 bsend status / --json）",
            report.drafts.len(),
            report.wait_source.len()
        );
    }
    if let Some(p) = &json {
        report.write_json(p)?;
        println!("\nJSON 已写入 {}", p.display());
    }
    Ok(())
}

/// 发种审计周报（只读）：聚合 auto-audit.jsonl，按天 × 站点出计数；不写覆盖记录、不发请求。
pub(super) fn cmd_audit(
    cfg: &Config,
    days: usize,
    site: Option<String>,
    as_json: bool,
) -> Result<()> {
    let path = bsend::autopost::audit_path_of(cfg);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            println!(
                "没有审计记录（{}）：先跑 bsend autopost 产生审计。",
                path.display()
            );
            return Ok(());
        }
        Err(e) => return Err(e).with_context(|| format!("读审计文件 {} 失败", path.display())),
    };
    let report =
        bsend::report::audit_daily(&text, bsend::coverage::now_unix(), days, site.as_deref());

    if as_json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }

    let when = chrono::DateTime::from_timestamp(report.generated_at, 0)
        .map(|d| {
            d.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| report.generated_at.to_string());
    let site_note = site
        .as_deref()
        .map(|s| format!("｜站点 {s}"))
        .unwrap_or_default();
    println!("发种审计周报（最近 {days} 天，北京时间日界）{site_note}");
    println!("审计文件 {}｜生成时间 {when}", path.display());
    println!();

    if report.days.is_empty() {
        println!("窗口内没有审计记录。");
        if report.totals.malformed > 0 {
            println!("其中畸形行 {} 条（已跳过）。", report.totals.malformed);
        }
        return Ok(());
    }

    const COLS: [(&str, usize, bool); 7] = [
        ("站点", 14, false),
        ("发布", 8, true),
        ("拦截", 8, true),
        ("失败", 8, true),
        ("重复", 8, true),
        ("其他版本", 9, true),
        ("其他", 8, true),
    ];
    let header: Vec<String> = COLS
        .iter()
        .map(|(t, w, right)| {
            if *right {
                pad_left(t, *w)
            } else {
                pad_right(t, *w)
            }
        })
        .collect();

    for day in &report.days {
        println!("{}", day.date);
        println!("  {}", header.join(" "));
        let mut sub = (0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
        let mut pending = 0usize;
        let mut waiting = 0usize;
        let mut refused = 0usize;
        let mut unresolved = 0usize;
        let mut candidate = 0usize;
        for (sid, c) in &day.by_site {
            let row = [
                pad_right(sid, 14),
                pad_left(&commas(c.posted as i64), 8),
                pad_left(&commas(c.blocked as i64), 8),
                pad_left(&commas(c.failed as i64), 8),
                pad_left(&commas(c.duplicate as i64), 8),
                pad_left(&commas(c.other_version as i64), 9),
                pad_left(&commas(c.other as i64), 8),
            ];
            println!("  {}", row.join(" "));
            sub.0 += c.posted;
            sub.1 += c.blocked;
            sub.2 += c.failed;
            sub.3 += c.duplicate;
            sub.4 += c.other_version;
            sub.5 += c.other;
            pending += c.pending_offers;
            waiting += c.pending_review;
            refused += c.review_rejected;
            unresolved += c.posted_unresolved;
            candidate += c.candidate_pending;
        }
        let sub_row = [
            pad_right("当日小计", 14),
            pad_left(&commas(sub.0 as i64), 8),
            pad_left(&commas(sub.1 as i64), 8),
            pad_left(&commas(sub.2 as i64), 8),
            pad_left(&commas(sub.3 as i64), 8),
            pad_left(&commas(sub.4 as i64), 9),
            pad_left(&commas(sub.5 as i64), 8),
        ];
        println!("  {}", sub_row.join(" "));
        if pending + waiting + refused + unresolved + candidate > 0 {
            println!(
                "  其中待跟进（不是失败）：候选待审 {candidate}｜待走候选入口 {pending}｜等站点审核 {waiting}｜站点审核没过 {refused}｜站上已发未挂回 {unresolved}"
            );
        }
        println!();
    }

    let t = &report.totals;
    println!(
        "合计：发布 {}｜拦截 {}｜失败 {}｜重复 {}｜其他版本 {}｜其他 {}",
        t.posted, t.blocked, t.failed, t.duplicate, t.other_version, t.other
    );
    println!(
        "待跟进：候选待审 {}｜待走候选入口 {}｜等站点审核 {}｜站点审核没过 {}｜站上已发未挂回 {}（等回访或人工处理，不算失败、不重试）",
        t.candidate_pending, t.pending_offers, t.pending_review, t.review_rejected, t.posted_unresolved
    );
    let blocked_total = t.no_permission + t.two_fa + t.challenge_gate + t.spa_api;
    if blocked_total > 0 {
        println!(
            "站侧阻塞（不是失败、不进冷却）：无权限 {}｜2FA {}｜人机验证 {}｜单页应用 {}",
            t.no_permission, t.two_fa, t.challenge_gate, t.spa_api
        );
    }
    println!(
        "计入记录 {} 条；畸形行 {} 条（跳过未计入）。",
        t.records, t.malformed
    );
    Ok(())
}

/// 终端显示宽度：CJK 全角字符占 2 列（表格对齐不能按 char 数算）
pub(super) fn disp_width(s: &str) -> usize {
    s.chars()
        .map(|c| {
            let cp = c as u32;
            let wide = matches!(cp,
                0x1100..=0x115F
                | 0x2E80..=0xA4CF
                | 0xAC00..=0xD7A3
                | 0xF900..=0xFAFF
                | 0xFE30..=0xFE6F
                | 0xFF00..=0xFF60
                | 0xFFE0..=0xFFE6
                | 0x1F300..=0x1F64F
                | 0x20000..=0x3FFFD
            );
            if wide {
                2
            } else {
                1
            }
        })
        .sum()
}

pub(super) fn pad_left(s: &str, width: usize) -> String {
    let d = disp_width(s);
    format!("{}{}", " ".repeat(width.saturating_sub(d)), s)
}

pub(super) fn pad_right(s: &str, width: usize) -> String {
    let d = disp_width(s);
    format!("{}{}", s, " ".repeat(width.saturating_sub(d)))
}

/// 千分位（表格里 4 万和 4 千一眼要能分清）
pub(super) fn commas(n: i64) -> String {
    let neg = n < 0;
    // `abs()` 在 i64::MIN 上会溢出；`unsigned_abs()` 保留完整绝对值。
    let digits = n.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        // 从右往左每 3 位插逗号。等价写法 `(len-i) % 3 == 0` 会被 clippy 要求用
        // is_multiple_of（1.87 才稳定），而 Cargo.toml 承诺 MSRV 1.82
        if i > 0 && i % 3 == digits.len() % 3 {
            out.push(',');
        }
        out.push(c);
    }
    if neg {
        format!("-{out}")
    } else {
        out
    }
}

/// 字节数 → 人看的大小（GB 起算，辅种看的都是大文件）
pub(super) fn size_text(bytes: i64) -> String {
    let gb = bytes as f64 / 1_073_741_824.0;
    if gb >= 1.0 {
        format!("{gb:.1} GB")
    } else {
        format!("{:.0} MB", bytes as f64 / 1_048_576.0)
    }
}

/// 从 CookieCloud 拉取并合入本进程的 cookie（不写盘）
pub(super) fn apply_cookiecloud(cfg: &mut Config) -> Result<()> {
    let Some(settings) = cfg.cookie_cloud.clone() else {
        anyhow::bail!(
            "boxsend.json 里没有配 cookieCloud（host/key/password），先在 GUI 设置里填好再试"
        );
    };
    let cc = CookieCloud::new(settings)?;
    let pulled = cc.pull()?;
    let n = cfg.merge_cookies(pulled);
    println!("CookieCloud：拉取并解密 {n} 个域名的 cookie");
    Ok(())
}

/// `bsend cookies`：逐站看 cookie 现状（绝不打印 cookie 值）
pub(super) fn cmd_cookies(cfg: &mut Config, from: &str, write: bool, all: bool) -> Result<()> {
    match from {
        "json" => {}
        "cookiecloud" | "cc" => apply_cookiecloud(cfg)?,
        other => anyhow::bail!("--from 只支持 json / cookiecloud，收到 {other}"),
    }
    if write {
        let path = cfg.save_cookies()?;
        println!("已写入 {}（旧文件备份为 cookies.json.bak）", path.display());
    }
    if cfg.cookies.is_empty() {
        println!("没有任何 cookie（cookies.json 为空，且没有从 CookieCloud 拉到）");
        return Ok(());
    }

    // host 匹配：相等或子域（.pterclub.net 覆盖 tracker.pterclub.net）
    let matched = |host: &str| -> Vec<&bsend::config::CookieEntry> {
        let host = host.to_lowercase();
        let mut out = Vec::new();
        for (key, list) in &cfg.cookies {
            let key = key.to_lowercase();
            if host == key || host.ends_with(&format!(".{key}")) {
                out.extend(list.iter());
            }
        }
        out
    };
    // 鉴权字段：NexusPHP 系 c_secure_uid / c_secure_pass，Unit3D 系 token，Discuz 系 auth
    let looks_authed = |list: &[&bsend::config::CookieEntry]| {
        list.iter().any(|c| {
            let n = c.name.to_lowercase();
            n.contains("uid")
                || n.contains("pass")
                || n.contains("token")
                || n.contains("auth")
                || n == "session"
        })
    };
    let fmt_expiry = |list: &[&bsend::config::CookieEntry]| -> String {
        let earliest = list
            .iter()
            .filter_map(|c| c.expiration_date)
            .filter(|d| *d > 0.0)
            .fold(f64::INFINITY, f64::min);
        if !earliest.is_finite() {
            return "会话级".to_string();
        }
        let expired = earliest <= chrono::Local::now().timestamp() as f64;
        let text = chrono::DateTime::from_timestamp(earliest as i64, 0)
            .map(|d| {
                d.with_timezone(&chrono::Local)
                    .format("%Y-%m-%d")
                    .to_string()
            })
            .unwrap_or_else(|| "-".to_string());
        if expired {
            format!("{text}（已过期）")
        } else {
            text
        }
    };

    if all {
        let mut keys: Vec<&String> = cfg.cookies.keys().collect();
        keys.sort();
        println!("\n{:<28} {:>4}  {:>16}  鉴权", "域名", "条目", "最早过期");
        for host in keys {
            let list: Vec<&bsend::config::CookieEntry> = cfg.cookies[host].iter().collect();
            println!(
                "{:<28} {:>4}  {:>16}  {}",
                host,
                list.len(),
                fmt_expiry(&list),
                if looks_authed(&list) { "有" } else { "无" }
            );
        }
        println!("\n（--all：共 {} 个域名）", cfg.cookies.len());
        return Ok(());
    }

    // 默认只看参与辅种的站点
    println!(
        "\n{:<12} {:<22} {:>4}  {:>16}  鉴权",
        "站点", "域名", "条目", "最早过期"
    );
    let mut missing: Vec<&str> = Vec::new();
    for site in &cfg.sites {
        let host = site.primary_host();
        let list = matched(host);
        if list.is_empty() {
            missing.push(site.id.as_str());
            println!("{:<12} {:<22} {:>4}  {:>16}  -", site.id, host, 0, "缺");
        } else {
            println!(
                "{:<12} {:<22} {:>4}  {:>16}  {}",
                site.id,
                host,
                list.len(),
                fmt_expiry(&list),
                if looks_authed(&list) { "有" } else { "无" }
            );
        }
    }
    println!(
        "\n参与站点 {} 个，有 cookie 的 {} 个；cookies 库共 {} 个域名（--all 看全部）",
        cfg.sites.len(),
        cfg.sites.len() - missing.len(),
        cfg.cookies.len()
    );
    if !missing.is_empty() {
        println!("这些站没有 cookie，跑到会 failed：{}", missing.join("、"));
    }
    Ok(())
}

/// 站点档案汇总：把「配置开关 + 最近一次实测 + pieces 支持 + cookie」并到一处。
/// `--json` 给脚本；`--md` 生成文档表格；默认人读对齐表。
pub(super) fn cmd_sites(cfg: &Config, as_json: bool, as_md: bool) -> Result<()> {
    use serde_json::Value;
    let raw = std::fs::read_to_string(&cfg.config_path)
        .with_context(|| format!("读配置 {} 失败", cfg.config_path.display()))?;
    let root: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
    let entries = root
        .get("sourceSites")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let data_dir = cfg
        .coverage_state_path()
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default();

    // 最近一次 formcheck 结论（dataDir/formcheck.json）
    let mut drill: BTreeMap<String, Value> = BTreeMap::new();
    if let Ok(text) = std::fs::read_to_string(data_dir.join("formcheck.json")) {
        if let Ok(v) = serde_json::from_str::<Value>(&text) {
            if let Some(arr) = v.get("results").and_then(|r| r.as_array()) {
                for r in arr {
                    if let Some(id) = r.get("site").and_then(|s| s.as_str()) {
                        drill.insert(id.to_string(), r.clone());
                    }
                }
            }
        }
    }
    // pieces-hash 能力表（dataDir/pieces-cache.json）
    let mut pieces: BTreeMap<String, String> = BTreeMap::new();
    if let Ok(text) = std::fs::read_to_string(data_dir.join("pieces-cache.json")) {
        if let Ok(v) = serde_json::from_str::<Value>(&text) {
            if let Some(m) = v.get("capabilities").and_then(|c| c.as_object()) {
                for (k, val) in m {
                    if let Some(s) = val.as_str() {
                        pieces.insert(k.clone(), s.to_string());
                    }
                }
            }
        }
    }
    // cookie 条目数：用 Config 里已合并（含 --cookiecloud）且未过期的视图，
    // 不再直读 cookies.json——否则 --cookiecloud 场景下报表与真实运行态不一致
    let now_ts = bsend::coverage::now_unix() as f64;
    let mut cookies: BTreeMap<String, usize> = BTreeMap::new();
    for (host, list) in &cfg.cookies {
        let alive = list
            .iter()
            .filter(|c| !c.value.is_empty())
            .filter(|c| !c.expiration_date.is_some_and(|e| e > 0.0 && e < now_ts))
            .count();
        cookies.insert(
            host.to_lowercase().trim_start_matches("www.").to_string(),
            alive,
        );
    }
    let paused: HashSet<String> = cfg.coverage.paused_sites.iter().cloned().collect();
    let rpaused: HashSet<String> = cfg.coverage.reseed_paused_sites.iter().cloned().collect();

    let mut rows: Vec<Value> = Vec::new();
    for e in entries {
        let id = e
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let name = e
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let url = e
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let host = bsend::url_host(&url)
            .map(|h| h.trim_start_matches("www.").to_string())
            .unwrap_or_default();
        let fw = e
            .get("framework")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let enabled = e.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false);
        let note = e
            .get("statusNote")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let d = drill.get(&id);
        let verdict = d
            .and_then(|x| x.get("verdict"))
            .and_then(|v| v.as_str())
            .unwrap_or("未测")
            .to_string();
        let reason = d
            .and_then(|x| {
                x.get("error")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .or_else(|| {
                        x.get("core")
                            .and_then(|c| c.as_array())
                            .and_then(|a| a.first())
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                    })
                    .or_else(|| {
                        x.get("soft")
                            .and_then(|c| c.as_array())
                            .and_then(|a| a.first())
                            .and_then(|v| v.as_str())
                            .map(|s| s.to_string())
                    })
            })
            .unwrap_or_default();
        rows.push(serde_json::json!({
            "site": id,
            "name": name,
            "host": host,
            "framework": fw,
            "enabled": enabled,
            "paused": paused.contains(&id),
            "reseedPaused": rpaused.contains(&id),
            "drill": verdict,
            "drillReason": reason,
            "pieces": pieces.get(&id).cloned().unwrap_or_else(|| "未测".into()),
            "cookies": cookies.get(&host).copied().unwrap_or(0),
            "note": note,
        }));
    }
    // 排序：失败 → 缺口 → 齐 → 未测，同档按站点 id
    rows.sort_by_key(|r| {
        let d = r.get("drill").and_then(|v| v.as_str()).unwrap_or("");
        let pr = match d {
            "fail" => 0,
            "gap" => 1,
            "ok" => 2,
            _ => 3,
        };
        (
            pr,
            r.get("site")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
        )
    });

    if as_json {
        println!("{}", serde_json::to_string_pretty(&rows)?);
        return Ok(());
    }
    if as_md {
        println!("| 站点 | 名称 | 域名 | 框架 | 启用 | 全停 | 停转种 | 实测 | 实测原因 | pieces | cookie | 备注 |");
        println!("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |");
        for r in &rows {
            let g = |k: &str| r.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
            println!(
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                g("site"),
                g("name"),
                g("host"),
                g("framework"),
                yn(r, "enabled"),
                yn(r, "paused"),
                yn(r, "reseedPaused"),
                g("drill"),
                g("drillReason").replace('|', "/"),
                g("pieces"),
                r.get("cookies").and_then(|v| v.as_u64()).unwrap_or(0),
                g("note").replace('|', "/"),
            );
        }
        return Ok(());
    }
    println!(
        "站点档案（{} 个）｜启用=参与辅种/转种；全停=pausedSites；停转种=reseedPausedSites；实测=最近一次 formcheck\n",
        rows.len()
    );
    println!(
        "{:<14}{:<10}{:<30}{:<10}{:<5}{:<5}{:<7}{:<6}{:<10}{:<7}",
        "站点", "名称", "域名", "框架", "启用", "全停", "停转种", "实测", "pieces", "cookie"
    );
    for r in &rows {
        let g = |k: &str| r.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        println!(
            "{:<14}{:<10}{:<30}{:<10}{:<5}{:<5}{:<7}{:<6}{:<10}{:<7}",
            g("site"),
            g("name"),
            g("host"),
            g("framework"),
            yn(r, "enabled"),
            yn(r, "paused"),
            yn(r, "reseedPaused"),
            g("drill"),
            g("pieces"),
            r.get("cookies").and_then(|v| v.as_u64()).unwrap_or(0),
        );
    }
    Ok(())
}

pub(super) fn yn(v: &serde_json::Value, k: &str) -> &'static str {
    if v.get(k).and_then(|x| x.as_bool()).unwrap_or(false) {
        "是"
    } else {
        "—"
    }
}

/// 自动发种：核心流程在 bsend::autopost（CLI/GUI 共用），这里只把事件渲染成终端输出。
pub(super) fn cmd_autopost(
    cfg: &Config,
    dry_run: bool,
    limit: Option<usize>,
    sites: Option<Vec<String>>,
    no_reconcile: bool,
    loop_mode: bool,
    interval_secs: u64,
) -> Result<()> {
    use anyhow::Context as _;
    use bsend::autopost::{run_autopost, AutopostEvent, AutopostOptions};
    let opts = AutopostOptions {
        dry_run,
        limit,
        sites,
        reconcile: !no_reconcile,
        loop_mode,
        interval_secs,
    };
    let mut emit = |ev: AutopostEvent| {
        match ev {
        AutopostEvent::Log(line) => println!("{line}"),
        AutopostEvent::DraftStart {
            name,
            source_site,
            target_site,
        } => println!("== 「{name}」{source_site} → {target_site}"),
        AutopostEvent::Gates { gates, .. } => {
            for r in &gates {
                println!("   [{:5}] {}：{}", r.verdict.as_str(), r.gate, r.message);
            }
        }
        AutopostEvent::Outcome {
            result, url, error, ..
        } => match result {
            "review_failed" => println!("   审阅失败：{}", error.unwrap_or_default()),
            "blocked" => println!("   → 发布检查拦截，转人工\n"),
            "skipped_duplicate" => println!("   → 已跳过：目标站已有同条目，未上传\n"),
            "posted" => println!("   → 已发布：{}\n", url.unwrap_or_default()),
            "posted_unresolved" => println!(
                "   → 已上传但站内定位不到条目，待人工/下轮复核：{}\n",
                url.unwrap_or_default()
            ),
            "pending_offers" => {
                println!("   → 站点要求走候选入口（offers.php），已记入待跟进，不自动重试\n")
            }
            "pending_review" => println!(
                "   → 站点收下了，但还没审完，暂时拿不到站点种子；已记入待跟进，审完会自动挂回 qB\n      {}\n",
                error.unwrap_or_default()
            ),
            "review_rejected" => println!(
                "   → 站点审核没过：已记入待跟进，要人改简介或种子后在站上处理；程序不重发\n      {}\n",
                error.unwrap_or_default()
            ),
            "no_permission" => println!(
                "   → 站侧阻塞：账号在该站无发布权限，待人工确认后再处理；不算失败、程序不自动重发\n      {}\n",
                error.unwrap_or_default()
            ),
            "two_fa" => println!(
                "   → 站侧阻塞：站点要求先过二次验证，待在前台浏览器完成后再处理；不算失败、程序不自动重发\n      {}\n",
                error.unwrap_or_default()
            ),
            "challenge_gate" => println!(
                "   → 站侧阻塞：被人机验证拦截，待在前台浏览器过一次验证后再处理；不算失败、程序不自动重发\n      {}\n",
                error.unwrap_or_default()
            ),
            "spa_api" => println!(
                "   → 站侧阻塞：上传界面是纯前端/接口，程序暂不支持；不算失败、程序不自动重发\n      {}\n",
                error.unwrap_or_default()
            ),
            "failed" => println!("   → 发布失败：{}\n", error.unwrap_or_default()),
            _ => {}
        },
    }
    };
    if !loop_mode {
        run_autopost(cfg, &opts, &mut emit)?;
        return Ok(());
    }
    // 循环模式：单进程串行跑多轮，每轮都是一次完整 `run_autopost`。
    // 失败冷却 / 日限额 / 白名单 / 跨进程锁都在 `run_autopost` 内部，这里不重复实现。
    // 退出语义：单轮返回 `Err` 属致命错误（连不上下载器、发布总闸未开、锁拿不到等），
    // 打印后以非零退出；单条草稿级失败已在审计里记，不会让整轮 Err。
    // `--limit` 按轮计：每轮各自受 limit 约束。Ctrl+C 走默认 SIGINT 终止，不装信号处理器。
    let interval = std::time::Duration::from_secs(interval_secs.max(1));
    let mut round = 1usize;
    loop {
        println!("====== 第 {round} 轮开始 ======");
        run_autopost(cfg, &opts, &mut emit)
            .with_context(|| format!("第 {round} 轮自动发种失败（致命，终止循环）"))?;
        let next = chrono::Local::now() + chrono::Duration::seconds(interval.as_secs() as i64);
        println!(
            "第 {round} 轮结束；下次运行 {}，间隔 {} 秒\n",
            next.format("%Y-%m-%d %H:%M:%S"),
            interval.as_secs()
        );
        round += 1;
        std::thread::sleep(interval);
    }
}

/// 全站发布检查演练：用演练样本逐站构造上传字段 → 官方预审（有则调，不上传种子）→ 发布检查矩阵。
/// 全程只 GET 上传页 / SPA 只读接口、必要时 POST 官方预审接口，绝不调用 takeupload.php 或发种接口。
#[derive(Debug, serde::Serialize)]
pub(super) struct GatecheckRow {
    site: String,
    name: String,
    verdict: String,
    note: String,
    audit: String,
    audit_details: Vec<String>,
    core_gaps: Vec<String>,
    gates: Vec<(String, String, String)>,
    /// 构造出来的提交字段（演练留证用，不 POST）
    fields: Vec<(String, String)>,
}

/// gatecheck 与真实发种共用的最终门禁入口。
///
/// 单独留一个窄函数，CLI 测试可以直接喂构造好的上传字段，证明演练结果里
/// 也会出现候选区、图片门槛等最终门禁，而不是只在 `autopost` 路径生效。
pub(super) fn gatecheck_gate_results(
    site_id: &str,
    site_name: &str,
    rules: &bsend::gates::SiteRules,
    prep: &bsend::reseed::PreparedUpload,
    info: &bsend::reseed::ReleaseInfo,
    audit_passed: Option<bool>,
) -> Vec<bsend::gates::GateResult> {
    bsend::reseed::evaluate_publish_gates(
        site_id,
        site_name,
        rules,
        prep,
        info,
        audit_passed,
        false,
    )
}

/// 审阅页要显示的发布门禁结论。预检通过只代表预检项没问题，禁发词、
/// 图片下限这类门禁阻断必须单独列出来，不能让人把审阅当成可以提交。
fn review_gate_lines(gates: &[bsend::gates::GateResult]) -> Vec<String> {
    let blockers: Vec<_> = gates
        .iter()
        .filter(|gate| gate.verdict != bsend::gates::Verdict::Pass)
        .collect();
    if blockers.is_empty() {
        return vec!["发布门禁：通过".into()];
    }
    let mut lines = vec![format!("发布门禁：未通过（{} 项）", blockers.len())];
    for gate in blockers {
        lines.push(format!("  阻断：{}：{}", gate.gate, gate.message));
    }
    lines
}

pub(super) fn cmd_gatecheck(cfg: &Config, sites: Option<Vec<String>>, as_json: bool) -> Result<()> {
    let adapters = build_adapters(cfg, &sites)?;
    let info = bsend::reseed::drill_release();
    let mut rows: Vec<GatecheckRow> = Vec::new();
    println!(
        "全站发布检查演练（只构造字段 + 官方预审，绝不上传种子）｜样本「{}」｜{} 站",
        info.name,
        adapters.len()
    );
    for a in &adapters {
        let site_rules = cfg.coverage.rules_for(&a.site_id);
        let mut prep = match bsend::reseed::prepare_upload_with_config(cfg, a, &info) {
            Ok(mut p) => {
                bsend::reseed::prepare_category_fields(a, &mut p, &info, &site_rules);
                p
            }
            Err(e) => {
                rows.push(GatecheckRow {
                    site: a.site_id.clone(),
                    name: a.site_name.clone(),
                    verdict: "error".into(),
                    note: format!("{e:#}"),
                    audit: "—".into(),
                    audit_details: vec![],
                    core_gaps: vec![],
                    gates: vec![],
                    fields: vec![],
                });
                continue;
            }
        };
        bsend::reseed::apply_site_rules(&mut prep, &site_rules, None);
        let drill = bsend::reseed::analyze_prepared(&a.site_id, &a.site_name, &prep, &info);
        let core = drill.core_gaps();
        let rules = site_rules;
        let mut audit_text = "站点无预审".to_string();
        let mut audit_details = Vec::new();
        let mut audit_passed = None;
        if bsend::reseed::pre_audit_supported(&prep.form_html) {
            match bsend::reseed::run_pre_audit(a, &info, &prep) {
                Ok(v) => {
                    audit_text = v.summary();
                    audit_details = v
                        .details
                        .iter()
                        .map(|d| d.line())
                        .chain(v.suggestions.iter().cloned())
                        .collect();
                    audit_passed = Some(v.passed);
                }
                Err(e) => audit_text = format!("预审接口失败：{e:#}"),
            }
        }
        // 与真实发种复用同一份最终门禁，避免 gatecheck 少一条、真发多一条。
        let results =
            gatecheck_gate_results(&a.site_id, &a.site_name, &rules, &prep, &info, audit_passed);
        let pass = bsend::gates::all_passed(&results);
        let gates = results
            .iter()
            .map(|r| {
                (
                    r.gate.to_string(),
                    r.verdict.as_str().to_string(),
                    r.message.clone(),
                )
            })
            .collect();
        rows.push(GatecheckRow {
            site: a.site_id.clone(),
            name: a.site_name.clone(),
            verdict: if pass { "pass" } else { "block" }.into(),
            note: format!(
                "字段{} / 下拉{} / MediaInfo:{}",
                drill.field_count,
                drill.select_count,
                drill.mediainfo_field.as_deref().unwrap_or("缺")
            ),
            audit: audit_text,
            audit_details,
            core_gaps: core,
            gates,
            fields: prep.fields.clone(),
        });
    }
    let save_path = cfg
        .coverage_state_path()
        .parent()
        .map(|p| p.join("gatecheck.json"))
        .unwrap_or_else(|| PathBuf::from("gatecheck.json"));
    let payload = serde_json::to_string_pretty(&rows)?;
    if let Err(e) = bsend::atomic_write(&save_path, payload.as_bytes()) {
        println!("发布检查结果落盘失败（不影响演练）：{e}");
    }
    if as_json {
        println!("{payload}");
        return Ok(());
    }
    println!(
        "{:<14}{:<10}{:<8}{:<44}阻断项",
        "站点", "名称", "发布检查", "官方预审"
    );
    for r in &rows {
        let blockers: Vec<String> = r
            .gates
            .iter()
            .filter(|(_, v, _)| v == "block")
            .map(|(g, _, m)| format!("{g}:{m}"))
            .collect();
        println!(
            "{:<14}{:<10}{:<8}{:<44}{}",
            r.site,
            r.name,
            r.verdict,
            r.audit.chars().take(42).collect::<String>(),
            blockers.join("；").chars().take(90).collect::<String>()
        );
    }
    let ok = rows.iter().filter(|r| r.verdict == "pass").count();
    println!(
        "\n汇总：{} 站｜发布检查通过 {}｜阻断 {}｜错误 {}",
        rows.len(),
        ok,
        rows.iter().filter(|r| r.verdict == "block").count(),
        rows.iter().filter(|r| r.verdict == "error").count()
    );
    Ok(())
}

/// 走 PeerGo JSON 接口发一个种子。默认只检查；`--apply` 才真提交。
#[allow(clippy::too_many_arguments)]
pub(super) fn cmd_upload_api(
    cfg: &Config,
    site: &str,
    torrent: &std::path::Path,
    title: &str,
    subtitle: &str,
    description_file: &std::path::Path,
    media_info_file: &std::path::Path,
    screenshots: &[PathBuf],
    category: &str,
    facets: &[String],
    anonymous: bool,
    apply: bool,
) -> Result<()> {
    let description = std::fs::read_to_string(description_file)
        .with_context(|| format!("读取简介失败：{}", description_file.display()))?;
    let media_info = std::fs::read_to_string(media_info_file)
        .with_context(|| format!("读取 MediaInfo 失败：{}", media_info_file.display()))?;
    let mut selected: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for raw in facets {
        let Some((key, value)) = raw.split_once('=') else {
            anyhow::bail!("--facet 要用 key=value：{raw}");
        };
        let key = key.trim();
        let value = value.trim();
        if key.is_empty() || value.is_empty() {
            anyhow::bail!("--facet 的 key 和 value 都不能为空：{raw}");
        }
        selected
            .entry(key.to_string())
            .or_default()
            .push(value.to_string());
    }

    let client = PeergoClient::from_config(cfg, site)?;
    let input = SubmitInput {
        category_id: category.to_string(),
        title: title.to_string(),
        subtitle: subtitle.to_string(),
        description,
        media_info,
        anonymous,
        imdb_id: None,
        tmdb_id: None,
        douban_id: None,
        facets: selected,
        screenshots: screenshots.to_vec(),
        torrent: torrent.to_path_buf(),
    };
    let plan = client.plan(input)?;

    println!(
        "{} 接口检查：{}（邮箱已验证={}）",
        site,
        client.session().username,
        client.session().email_verified
    );
    println!("发种权限 torrent.submit=true");
    println!("分类：{}={}", plan.category.id, plan.category.name);
    println!(
        "种子：{}；{} 字节；{} 片；private={}；纯 v1={}；info_hash={}",
        plan.torrent.name,
        plan.torrent.bytes,
        plan.torrent.num_pieces,
        plan.torrent.private,
        plan.torrent.pure_v1,
        plan.torrent.info_hash_v1
    );
    println!("截图：{} 张", plan.screenshots.len());
    for warning in &plan.warnings {
        println!("提示：{warning}");
    }
    if !apply {
        println!("未提交（默认只检查）；确认无误后加 --apply 才真发。");
        return Ok(());
    }
    let receipt = client.submit(&plan)?;
    println!("提交回包 HTTP {}：{}", receipt.status, receipt.message);
    if let Some(id) = receipt.id {
        println!("种子 id：{id}");
    }
    if let Some(url) = receipt.detail_url {
        println!("详情页：{url}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scheduled_task_text_handles_never_run_and_disabled() {
        // 任务从未跑过：last_run=0 不能按 1970 年算成“两万天前”。
        assert_eq!(scheduled_last_text(0, 1_000), "从未运行");
        // 没有下一次运行时间：不能显示“已到期”让人以为马上会跑。
        assert_eq!(scheduled_next_text(0, 1_000), "没有下一次");
        assert!(scheduled_last_text(1_000, 1_600).contains("10 分钟前"));
        assert!(scheduled_next_text(1_600, 1_000).contains("10 分钟后"));
    }

    #[test]
    fn doctor_checks_awaiting_review_only_with_verify_hash() {
        assert!(doctor_should_check(CoverageStatus::Verifying, false));
        assert!(doctor_should_check(CoverageStatus::CandidatePending, false));
        assert!(doctor_should_check(CoverageStatus::PendingReview, true));
        assert!(
            !doctor_should_check(CoverageStatus::PendingReview, false),
            "没挂回 qB 的待审种没有可查的目标 hash，不能拿别的种冒充"
        );
        assert!(!doctor_should_check(CoverageStatus::Seeding, true));
    }

    #[test]
    fn doctor_reports_unknown_torrent_count_instead_of_zero() {
        // qB 还在加载、缓存缩水被拦时，这条命令不能报 0 条骗人。
        let err = "qB 只回了 30000 条种子，缓存里有 40000 条";
        let json = doctor_torrent_count_json(0, Some(err));
        assert!(json.is_null(), "查不到必须给 null：{json}");
        let text = doctor_torrent_count_text(0, Some(err));
        assert!(text.starts_with("种子数没查到"), "{text}");
        assert!(text.contains(err), "{text}");
        // 正常读到条数时照旧。
        assert_eq!(
            doctor_torrent_count_json(40388, None),
            serde_json::json!(40388)
        );
        assert_eq!(
            doctor_torrent_count_text(40388, None),
            "种子 40388 条（缓存口径）"
        );
    }

    #[test]
    fn doctor_review_item_line_carries_name_site_status_and_url() {
        let line = doctor_review_item_line(
            "Some.Title",
            "ptba",
            CoverageStatus::GoneFromSite,
            "https://ptba/details.php?id=1",
        );
        assert!(line.contains("[站上已找不到]"));
        assert!(line.contains("Some.Title"));
        assert!(line.contains("ptba"));
        assert!(line.contains("https://ptba/details.php?id=1"));
        let no_url =
            doctor_review_item_line("Other.Title", "qilinq", CoverageStatus::PendingReview, "");
        assert!(no_url.ends_with("）"), "没有链接时不能留尾空格：{no_url}");
    }

    #[test]
    fn review_check_age_handles_never_checked_and_old_cells() {
        assert_eq!(review_check_age_text(0, 1000), "还没回访");
        assert!(review_check_age_text(6400, 10000).contains("小时前"));
        assert!(review_check_age_text(10000, 96400).contains("天前"));
    }

    #[test]
    fn doctor_separates_waiting_review_from_finished_review() {
        assert!(doctor_review_status(CoverageStatus::CandidatePending));
        assert!(doctor_review_status(CoverageStatus::PendingReview));
        assert!(!doctor_review_status(CoverageStatus::Verifying));
        assert!(!doctor_review_status(CoverageStatus::Seeding));
        assert!(
            !doctor_review_status(CoverageStatus::ReviewRejected),
            "审核没过是结论，不再算等审核"
        );
        assert!(doctor_review_needs_human(
            CoverageStatus::ReviewRejected,
            ""
        ));
        assert!(doctor_review_needs_human(CoverageStatus::GoneFromSite, ""));
        assert!(
            !doctor_review_needs_human(
                CoverageStatus::GoneFromSite,
                "站上已找不到\n人工已确认不重发（站规禁发合集）"
            ),
            "人工已确认不重发的格子不再反复算等人工"
        );
        assert!(
            !doctor_review_needs_human(CoverageStatus::PendingReview, ""),
            "等审核不能算进已出结论的人工项"
        );
        assert!(
            doctor_review_without_seed(CoverageStatus::PendingReview, false),
            "正式种子待审却没挂回 qB 才是漏挂"
        );
        assert!(!doctor_review_without_seed(
            CoverageStatus::PendingReview,
            true
        ));
        assert!(
            !doctor_review_without_seed(CoverageStatus::CandidatePending, false),
            "候选提交时本来就不上传种子，不能当成漏挂 qB"
        );
    }

    #[test]
    fn doctor_pick_priority_puts_new_posts_before_pending_review() {
        assert!(
            doctor_pick_priority(CoverageStatus::Verifying)
                < doctor_pick_priority(CoverageStatus::CandidatePending)
        );
        assert!(
            doctor_pick_priority(CoverageStatus::CandidatePending)
                < doctor_pick_priority(CoverageStatus::PendingReview)
        );
        assert!(
            doctor_pick_priority(CoverageStatus::Seeding)
                > doctor_pick_priority(CoverageStatus::PendingReview)
        );
    }

    #[test]
    fn doctor_pick_order_keeps_newer_post_ahead_of_older_zero_check() {
        let new_post = doctor_pick_order(CoverageStatus::Verifying, 2_000, 2_000);
        let old_post = doctor_pick_order(CoverageStatus::Verifying, 1_000, 0);
        assert!(
            new_post < old_post,
            "刚发布的格子要先于结论更早、lastSeedCheck=0 的老格子"
        );
    }

    #[test]
    fn doctor_detail_marks_stale_note_instead_of_appending_it() {
        assert_eq!(
            doctor_detail("tracker 已回包（做种 1 / 下载 0）", ""),
            "tracker 已回包（做种 1 / 下载 0）"
        );
        assert_eq!(
            doctor_detail("tracker 已回包（做种 1 / 下载 0）", "tracker 还没回包"),
            "tracker 已回包（做种 1 / 下载 0）；旧备注：tracker 还没回包"
        );
        assert_eq!(
            doctor_detail("tracker 还没回包", "看种子\n等下一轮回访"),
            "tracker 还没回包；旧备注：看种子 等下一轮回访"
        );
    }

    #[test]
    fn formcheck_merge_keeps_unrerun_sites() {
        let old = vec![
            serde_json::json!({"site": "a", "verdict": "ok"}),
            serde_json::json!({"site": "b", "verdict": "fail", "error": "无权限"}),
        ];
        let facts = vec![serde_json::json!({"site": "b", "verdict": "ok"})];
        let merged = merge_formcheck_results(&old, facts);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0]["site"], "a");
        assert_eq!(merged[1]["site"], "b");
        assert_eq!(merged[1]["verdict"], "ok");
        assert!(merged[1].get("error").is_none());
    }

    #[test]
    fn formcheck_merge_empty_old_and_new_site() {
        let merged = merge_formcheck_results(&[], vec![serde_json::json!({"site": "x"})]);
        assert_eq!(merged.len(), 1);
        let old = vec![serde_json::json!({"site": "a"})];
        let merged = merge_formcheck_results(&old, vec![serde_json::json!({"site": "b"})]);
        assert_eq!(merged.len(), 2);
    }

    #[test]
    fn gatecheck_surfaces_candidate_only_gate() {
        let info = bsend::reseed::drill_release();
        let prep = bsend::reseed::PreparedUpload {
            action: "https://example.test/takeupload.php".into(),
            form_url: "https://example.test/upload.php".into(),
            fields: vec![(
                "descr".into(),
                "海报 [img]https://img3.pixhost.to/images/1/a.jpg[/img]".into(),
            )],
            picked_tags: vec![],
            tag_warn: None,
            select_notes: vec![],
            required_gaps: vec![],
            form_html: "<form action=\"takeupload.php\" method=\"post\">\
                <input type=\"file\" name=\"file\"><textarea name=\"descr\"></textarea></form>\
                <p>您的等级还不支持直接发布，本次发种会进入候选区等待审核。</p>"
                .into(),
            poster_field: None,
            screenshot_field: None,
            spa: None,
        };
        let rules = bsend::gates::SiteRules::default();
        let gates = gatecheck_gate_results("audiences", "观众", &rules, &prep, &info, None);
        assert!(
            gates.iter().any(|g| {
                g.gate == "G1 发布入口" && g.verdict == bsend::gates::Verdict::Block
            }),
            "gatecheck 必须复用候选区最终门禁：{gates:?}"
        );
    }

    #[test]
    fn review_gate_lines_surface_blockers() {
        let pass = bsend::gates::GateResult {
            gate: "G4 转载权限",
            verdict: bsend::gates::Verdict::Pass,
            message: "源页没有种子级禁转/限转声明".into(),
        };
        let block = bsend::gates::GateResult {
            gate: "G4 禁发词",
            verdict: bsend::gates::Verdict::Block,
            message: "命中禁发词：hdhome".into(),
        };
        assert_eq!(
            review_gate_lines(std::slice::from_ref(&pass)),
            vec!["发布门禁：通过".to_string()]
        );
        let lines = review_gate_lines(&[pass, block]);
        assert_eq!(lines[0], "发布门禁：未通过（1 项）");
        assert!(lines[1].contains("G4 禁发词"), "{lines:?}");
        assert!(lines[1].contains("hdhome"), "{lines:?}");
    }

    fn cli_test_config(tag: &str) -> Config {
        let dir = std::env::temp_dir().join(format!("bsend-cli-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("boxsend.json");
        let root = serde_json::json!({
            "dataDir": dir.to_string_lossy(),
            "downloader": {"url": "http://127.0.0.1:1"},
            "sourceSites": [
                {"id": "nx", "name": "NX", "url": "https://nx.example/", "framework": "NexusPHP", "enabled": true}
            ]
        });
        std::fs::write(&path, root.to_string()).unwrap();
        Config::load(&path).unwrap()
    }

    #[test]
    fn manual_site_is_allowed_even_outside_auto_reseed_list() {
        let sites = vec![
            bsend::config::SiteConf {
                id: "yinghua".into(),
                ..Default::default()
            },
            bsend::config::SiteConf {
                id: "other".into(),
                ..Default::default()
            },
        ];
        let auto = vec!["other".to_string()];
        let allow = draft_allow_sites(&auto, &sites, Some(" YINGHUA "));
        assert!(
            allow.contains("yinghua"),
            "手动 --site 必须把目标站加入草稿筛选：{allow:?}"
        );
        assert!(allow.contains("other"));
        assert!(!draft_allow_sites(&auto, &sites, None).contains("yinghua"));
        assert!(!draft_allow_sites(&auto, &sites, Some("missing")).contains("missing"));
    }

    #[test]
    fn named_draft_bypasses_per_site_limit() {
        let cfg = cli_test_config("draft-limit");
        assert!(draft_site_limits(&cfg, None).contains_key("nx"));
        assert!(
            draft_site_limits(&cfg, Some("The.Disguiser")).is_empty(),
            "按名称挑草稿时不能先被每站额度截断"
        );
    }

    #[test]
    fn round_takes_lock_before_reading_or_connecting() {
        let cfg = cli_test_config("round-lock");
        let _held = bsend::lock::coverage_lock(&cfg).unwrap();
        let err = cmd_round(
            &cfg,
            Some(0),
            Some(vec!["nx".to_string()]),
            None,
            true,
            false,
        )
        .unwrap_err();
        let msg = format!("{err:#}");
        assert!(
            msg.contains("已有长任务在跑"),
            "应该先撞锁，而不是先连下载器：{msg}"
        );
    }

    #[test]
    fn status_with_empty_index_is_ok() {
        assert!(cmd_status(&cli_test_config("status-empty"), false).is_ok());
    }

    #[test]
    fn status_with_empty_index_json_is_ok() {
        assert!(cmd_status(&cli_test_config("status-empty-json"), true).is_ok());
    }

    #[test]
    fn status_json_uses_stable_status_keys_and_all_follow_up_buckets() {
        assert_eq!(
            status_key(CoverageStatus::Verifying),
            "published_checking_seed"
        );
        assert_eq!(
            status_key(CoverageStatus::PendingReview),
            "published_awaiting_review"
        );
        assert_eq!(
            status_key(CoverageStatus::ReviewRejected),
            "published_review_rejected"
        );
        assert_eq!(status_key(CoverageStatus::OtherVersion), "other_version");

        let mut follow = BTreeMap::new();
        follow.insert(
            CoverageStatus::PendingOffers,
            vec!["「A」→ mock".to_string()],
        );
        // 以后新增待跟进状态时，合并逻辑不能丢掉它。
        follow.insert(CoverageStatus::Failed, vec!["「B」→ mock".to_string()]);
        let value = status_follow_json(&follow);
        for key in [
            "pending_offers",
            "candidate_pending",
            "published_awaiting_review",
            "published_review_rejected",
            "gone_from_site",
        ] {
            assert!(value[key].is_array(), "缺少待跟进分类 {key}: {value}");
        }
        assert_eq!(value["pending_offers"][0], "「A」→ mock");
        assert_eq!(value["candidate_pending"].as_array().unwrap().len(), 0);
        assert_eq!(value["failed"][0], "「B」→ mock");
    }

    #[test]
    fn audit_without_file_is_ok() {
        assert!(cmd_audit(&cli_test_config("audit-empty"), 7, None, false).is_ok());
    }

    #[test]
    fn report_with_empty_index_is_ok() {
        assert!(cmd_report(&cli_test_config("report-empty"), 10, None, None).is_ok());
    }

    #[test]
    fn parses_pull_command() {
        let cli = Cli::try_parse_from([
            "bsend",
            "pull",
            "--site",
            "hdvideo",
            "--url",
            "https://hdvideo.top/details.php?id=78856",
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
                assert_eq!(site, "hdvideo");
                assert!(url.contains("78856"));
                assert!(key.is_none());
                assert!(file.is_none());
                assert!(!force);
            }
            _ => panic!("expected pull command"),
        }
    }

    #[test]
    fn pull_command_keeps_old_name_as_hidden_alias() {
        use clap::CommandFactory as _;

        // 命令改名前写下的脚本还能跑；旧名不出现在 --help 里。
        let cli = Cli::try_parse_from([
            "bsend",
            "reattach",
            "--site",
            "hdvideo",
            "--url",
            "https://hdvideo.top/details.php?id=78856",
        ])
        .unwrap();
        assert!(matches!(cli.cmd, Cmd::Pull { .. }));
        let help = Cli::command().render_long_help().to_string();
        assert!(help.contains("pull"));
        assert!(!help.contains("reattach"), "{help}");
    }

    #[test]
    fn followup_command_keeps_old_name_as_hidden_alias() {
        use clap::CommandFactory as _;

        // 回访命令一开始叫 reviewcheck，当天改名 followup；旧名照样能跑，但不出现在 --help 里。
        let cli = Cli::try_parse_from(["bsend", "reviewcheck", "--dry-run"]).unwrap();
        assert!(matches!(
            cli.cmd,
            Cmd::Followup {
                dry_run: true,
                seeding_limit: 20,
                ..
            }
        ));
        let help = Cli::command().render_long_help().to_string();
        assert!(help.contains("followup"));
        assert!(!help.contains("reviewcheck"), "{help}");
    }

    #[test]
    fn formcheck_fact_keeps_legacy_fields_and_adds_action_options() {
        let d = bsend::reseed::FormDrill {
            site_id: "kufei".into(),
            field_count: 16,
            select_count: 9,
            action: Some("https://kufei.example/takeupload.php".into()),
            select_options: vec![("type".into(), vec![("404".into(), "剧集".into())])],
            ..Default::default()
        };
        let fact = formcheck_fact(&d, &[], &["team_sel[4] 未选".into()]);
        // 旧字段原样保留（sites 总账 / site-matrix.ps1 依赖）
        assert_eq!(fact["site"], "kufei");
        assert_eq!(fact["fields"], 16);
        assert_eq!(fact["selects"], 9);
        assert_eq!(fact["verdict"], "ok");
        assert!(fact["core"].as_array().unwrap().is_empty());
        assert_eq!(fact["soft"][0], "team_sel[4] 未选");
        assert!(fact.get("at").is_some());
        // 新增字段：绝对提交地址 + 下拉选项表
        assert_eq!(fact["action"], "https://kufei.example/takeupload.php");
        assert_eq!(
            fact["selectOptions"]["type"][0],
            serde_json::json!(["404", "剧集"])
        );
    }

    #[test]
    fn formcheck_fact_reports_every_tag_decision_once() {
        let d = bsend::reseed::FormDrill {
            site_id: "pthome".into(),
            tag_decisions: vec![
                bsend::reseed::TagDecision {
                    field: "tags[1][]".into(),
                    value: "18".into(),
                    label: "演唱会".into(),
                    check: false,
                    reason: "题材/分类标签，自动发种不靠标题猜，默认不勾".into(),
                },
                bsend::reseed::TagDecision {
                    field: "tags[1][]".into(),
                    value: "99".into(),
                    label: "未知标签".into(),
                    check: false,
                    reason: "未配置判据：补 tags.rs 映射后才能发布".into(),
                },
            ],
            tag_unknown: vec!["tags[1][]=99「未知标签」".into()],
            ..Default::default()
        };
        let fact = formcheck_fact(&d, &[], &[]);
        let tags = fact["tagOptions"].as_array().unwrap();
        assert_eq!(tags.len(), 2);
        assert_eq!(tags[0]["decision"], "skip");
        assert_eq!(tags[1]["decision"], "unknown");
        assert_eq!(
            fact["tagUnknown"],
            serde_json::json!(["tags[1][]=99「未知标签」"])
        );
    }

    #[test]
    fn status_defaults_to_boxsend_json_and_no_cookiecloud() {
        let cli = Cli::try_parse_from(["bsend", "status"]).expect("status 可解析");
        assert_eq!(cli.config, PathBuf::from("boxsend.json"));
        assert!(!cli.cookiecloud);
        assert!(matches!(cli.cmd, Cmd::Status { json: false }));
    }

    #[test]
    fn global_cookiecloud_is_accepted_after_subcommand() {
        // 文档里的写法是 `bsend status --cookiecloud`；global 参数必须允许放在子命令后面。
        let cli = Cli::try_parse_from(["bsend", "status", "--cookiecloud"]).expect("global 参数");
        assert!(cli.cookiecloud);
        assert!(matches!(cli.cmd, Cmd::Status { json: false }));
    }

    #[test]
    fn report_parses_site_list_and_top() {
        let cli = Cli::try_parse_from(["bsend", "report", "--top", "3", "--sites", "hdsky,pter"])
            .expect("report 可解析");
        match cli.cmd {
            Cmd::Report { top, sites, json } => {
                assert_eq!(top, 3);
                assert_eq!(sites, Some(vec!["hdsky".into(), "pter".into()]));
                assert!(json.is_none());
            }
            _ => panic!("expected report"),
        }
    }

    #[test]
    fn audit_defaults_to_seven_days_and_text_output() {
        let cli = Cli::try_parse_from(["bsend", "audit"]).expect("audit 可解析");
        match cli.cmd {
            Cmd::Audit { days, site, json } => {
                assert_eq!(days, 7);
                assert!(site.is_none());
                assert!(!json);
            }
            _ => panic!("expected audit"),
        }
    }

    #[test]
    fn autopost_loop_mode_flag_is_parsed() {
        let cli = Cli::try_parse_from([
            "bsend",
            "autopost",
            "--loop-mode",
            "--interval-secs",
            "5",
            "--no-reconcile",
        ])
        .expect("autopost 可解析");
        match cli.cmd {
            Cmd::Autopost {
                loop_mode,
                interval_secs,
                no_reconcile,
                ..
            } => {
                assert!(loop_mode);
                assert_eq!(interval_secs, 5);
                assert!(no_reconcile);
            }
            _ => panic!("expected autopost"),
        }
    }

    #[test]
    fn commas_handles_zero_negatives_and_max() {
        assert_eq!(commas(0), "0");
        assert_eq!(commas(999), "999");
        assert_eq!(commas(1_000), "1,000");
        assert_eq!(commas(1_234_567), "1,234,567");
        assert_eq!(commas(-1_234), "-1,234");
        assert_eq!(commas(i64::MAX), "9,223,372,036,854,775,807");
        assert_eq!(commas(i64::MIN), "-9,223,372,036,854,775,808");
    }

    #[test]
    fn size_text_switches_units_at_expected_boundaries() {
        assert_eq!(size_text(0), "0 MB");
        assert_eq!(size_text(1_048_576), "1 MB");
        assert_eq!(size_text(1_073_741_824), "1.0 GB");
        assert_eq!(size_text(1_610_612_736), "1.5 GB");
    }

    #[test]
    fn display_width_and_padding_handle_cjk_and_emoji() {
        assert_eq!(disp_width("abc"), 3);
        assert_eq!(disp_width("中"), 2);
        assert_eq!(disp_width("a中b"), 4);
        assert_eq!(disp_width("😀"), 2);
        assert_eq!(pad_right("中", 4), "中  ");
        assert_eq!(pad_left("中", 4), "  中");
        // 宽度不够时只补空格，不截断内容
        assert_eq!(pad_right("abcdef", 3), "abcdef");
    }

    #[test]
    fn unresolved_notes_cover_posted_and_existed() {
        assert!(is_qb_mount_unresolved(Some(
            "posted_unresolved：回包没给详情页"
        )));
        assert!(is_qb_mount_unresolved(Some(
            "existed_unresolved：目标种下载失败"
        )));
        assert!(!is_qb_mount_unresolved(Some("review_pending：清单对不上")));
        assert!(!is_qb_mount_unresolved(None));
    }

    #[test]
    fn follow_up_item_strips_raw_reply_and_truncates() {
        let long_name = "A".repeat(60);
        let item = follow_up_item(
            &long_name,
            "hdsky",
            Some("站点说不行（原始回包：HTTP 500 很长很长的正文）"),
        );
        assert!(item.contains("站点说不行"), "{item}");
        assert!(!item.contains("原始回包"), "{item}");
        assert!(item.contains('…'), "{item}");
        assert_eq!(item.chars().filter(|c| *c == 'A').count(), 48);
        assert_eq!(follow_up_item("短名", "pter", None), "「短名」→ pter");
    }
}
