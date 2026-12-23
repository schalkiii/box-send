//! 只读体检：把 qB 执行日志翻成能直接判读的结论。
//!
//! 背景：qB 遇到系统唤醒会“重新向所有 Tracker 广播”，四万多条种子一起排队时，
//! 单个种子的 tracker `status` 会长时间停在 1（未联系）。这看起来像被封，
//! 实际只是排队。这里只统计日志事实，不替 qB 做决定，也不改任何设置。

use crate::qbittorrent::QbLogEntry;
use std::path::Path;

/// 日志体检结果。时间窗口只影响 `wakes_recent` 与 `recent_alerts`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogSummary {
    pub total: usize,
    /// qB 警告（type=4）
    pub warnings: usize,
    /// qB 严重（type=8）
    pub criticals: usize,
    /// 全部“系统唤醒后重新广播”次数
    pub wake_events: usize,
    /// 时间窗口内的“系统唤醒后重新广播”次数
    pub wakes_recent: usize,
    /// 时间窗口内的告警/严重日志，最多 5 条（时间正序）
    pub recent_alerts: Vec<(i64, i32, String)>,
}

/// 统计一份 qB 日志。`recent_window_secs` 由调用方定（命令行默认 1 小时），
/// 日志时间戳是 unix 秒，和 `now` 同基准。
pub fn summarize_log(entries: &[QbLogEntry], now: i64, recent_window_secs: i64) -> LogSummary {
    let cutoff = now.saturating_sub(recent_window_secs.max(0));
    let mut summary = LogSummary {
        total: entries.len(),
        warnings: 0,
        criticals: 0,
        wake_events: 0,
        wakes_recent: 0,
        recent_alerts: Vec::new(),
    };
    for e in entries {
        match e.level {
            4 => summary.warnings += 1,
            8 => summary.criticals += 1,
            _ => {}
        }
        if e.is_wake_broadcast() {
            summary.wake_events += 1;
            if e.timestamp >= cutoff {
                summary.wakes_recent += 1;
            }
        }
        if e.level >= 4 && e.timestamp >= cutoff {
            summary
                .recent_alerts
                .push((e.timestamp, e.level, e.message.clone()));
        }
    }
    // 日志按时间正序返回；只留最近 5 条，避免把整页告警刷到终端。
    const KEEP: usize = 5;
    if summary.recent_alerts.len() > KEEP {
        summary
            .recent_alerts
            .drain(..summary.recent_alerts.len() - KEEP);
    }
    summary
}

/// 唤醒风暴的判读。没有窗口内唤醒就返回 None，不硬凑结论。
/// 不建议重启 qB：每次重启又会向全部种子重播一次，只会让队列更长。
pub fn wake_advice(
    wakes_recent: usize,
    torrent_count: usize,
    window_minutes: i64,
) -> Option<String> {
    if wakes_recent == 0 {
        return None;
    }
    let window = if window_minutes > 0 {
        format!("最近 {window_minutes} 分钟")
    } else {
        "日志覆盖范围内".to_string()
    };
    Some(format!(
        "{window}有 {wakes_recent} 次系统唤醒触发了全库重新广播；{torrent_count} 条种子的 announce 会排队，排队期间 tracker 显示“未联系”属正常，不是站点封禁。等队列消化；不要反复重启 qB，每次重启又会重播一轮。"
    ))
}

/// 后台回访日志的一份结论。日志由 `scripts/bsend-followup.ps1` 每 6 小时写一份
/// `followup-YYYYMMDD.log`，最后一行固定是“回访结束 exit=N”。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FollowupStatus {
    pub log_name: String,
    /// 文件最后写时间（unix 秒）。脚本每次追加都会刷新，能代表这一轮的结束时间。
    pub finished_at: i64,
    pub exit_code: i32,
    /// 这一轮是 `--limit 0 --seeding-limit 0` 的手工空跑：只验证 qB 连接，
    /// 不能代表计划任务真的跑过，体检要单独说明。
    pub empty_run: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedRun {
    exit_code: i32,
    empty: bool,
    /// 结束行前缀里的本地时间；解析不出来时为 None，调用方退回文件修改时间。
    finished_at: Option<i64>,
}

/// 从 `[2026-12-15 05:13:04] ...` 取时间戳，按本机时区换 unix 秒。
fn line_timestamp(line: &str) -> Option<i64> {
    let rest = line.strip_prefix('[')?;
    let end = rest.find(']')?;
    let ts = &rest[..end];
    let dt = chrono::NaiveDateTime::parse_from_str(ts, "%Y-%m-%d %H:%M:%S").ok()?;
    dt.and_local_timezone(chrono::Local)
        .single()
        .map(|d| d.timestamp())
}

/// 解析日志里成对的“开始回访 … / 回访结束 exit=N”。
/// 只有开始行没有结束行的（正在跑或中途被杀）不返回。
fn parse_followup_runs(text: &str) -> Vec<ParsedRun> {
    let mut runs = Vec::new();
    let mut pending_empty: Option<bool> = None;
    for line in text.lines() {
        if let Some(rest) = line.split("开始回访").nth(1) {
            let limit = number_after(rest, " limit=");
            let seeding = number_after(rest, " seeding-limit=");
            // 旧脚本只写 limit=0：缺 seeding-limit 时按 0 算，同样视为空跑。
            let empty = limit == Some(0) && seeding.unwrap_or(0) == 0;
            pending_empty = Some(empty);
            continue;
        }
        if line.contains("回访跳过") {
            // 撞运行锁跳过本轮不写结束行；清掉开始行，避免与后面的结束行错配。
            pending_empty = None;
            continue;
        }
        if let Some(tail) = line.split("回访结束 exit=").nth(1) {
            let Some(empty) = pending_empty.take() else {
                continue;
            };
            let Ok(exit_code) = tail.trim().parse::<i32>() else {
                continue;
            };
            runs.push(ParsedRun {
                exit_code,
                empty,
                finished_at: line_timestamp(line),
            });
        }
    }
    runs
}

fn number_after(text: &str, key: &str) -> Option<u32> {
    let start = text.find(key)? + key.len();
    let digits: String = text[start..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// 读最近一次真实回访的结论：从新到旧找 `followup-*.log`，每份取最后一条非空跑；
/// 只有空跑记录时退回最近一次空跑并标 `empty_run`，不能当成计划任务正常。
pub fn followup_status(log_dir: &Path) -> Option<FollowupStatus> {
    let mut logs: Vec<(std::time::SystemTime, std::path::PathBuf)> = Vec::new();
    for entry in std::fs::read_dir(log_dir).ok()? {
        let entry = entry.ok()?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !(name.starts_with("followup-") && name.ends_with(".log")) {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let Ok(modified) = meta.modified() else {
            continue;
        };
        logs.push((modified, entry.path()));
    }
    logs.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    let mut fallback: Option<FollowupStatus> = None;
    for (modified, path) in logs {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let runs = parse_followup_runs(&text);
        if runs.is_empty() {
            continue;
        }
        let log_name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let finished_at = modified
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        if let Some(run) = runs.iter().rev().find(|r| !r.empty) {
            return Some(FollowupStatus {
                log_name,
                finished_at: run.finished_at.unwrap_or(finished_at),
                exit_code: run.exit_code,
                empty_run: false,
            });
        }
        if fallback.is_none() {
            if let Some(run) = runs.last() {
                fallback = Some(FollowupStatus {
                    log_name,
                    finished_at: run.finished_at.unwrap_or(finished_at),
                    exit_code: run.exit_code,
                    empty_run: true,
                });
            }
        }
    }
    fallback
}

/// 多久没跑算异常：计划任务每 6 小时一次，留两轮宽限。
const FOLLOWUP_STALE_SECS: i64 = 12 * 3600;

/// 后台回访的判读。正常（最近一轮 exit=0 且 12 小时内跑过）返回 None。
pub fn followup_advice(status: Option<&FollowupStatus>, now: i64) -> Option<String> {
    let Some(st) = status else {
        return Some(
            "还没找到后台回访日志（logs\\followup-*.log）：确认计划任务 BoxSend Followup 是否在跑"
                .into(),
        );
    };
    if st.empty_run {
        let exit_note = if st.exit_code == 0 {
            "连接正常".to_string()
        } else {
            format!("exit={}", st.exit_code)
        };
        return Some(format!(
            "后台回访最近一次是手工空跑（{}，limit=0，{exit_note}）：只验证 qB 连接，不能代表计划任务跑过；等下一次计划任务，或手工跑一次带额度的回访",
            st.log_name
        ));
    }
    if st.exit_code != 0 {
        return Some(format!(
            "上次后台回访 exit={}（{}）：打开这份日志看原因；最常见是找不到 bsend.exe、qB 没开，或 qB WebUI 暂时卡住（端口通但几十秒不回包）",
            st.exit_code, st.log_name
        ));
    }
    let age = (now - st.finished_at).max(0);
    if age > FOLLOWUP_STALE_SECS {
        return Some(format!(
            "后台回访最近一次是 {} 小时前（{}）：计划任务可能没触发，检查 BoxSend Followup",
            age / 3600,
            st.log_name
        ));
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduledTaskStatus {
    /// 上次运行开始时间（unix 秒）；从未运行是 0。
    pub last_run: i64,
    /// Windows 的 LastTaskResult：0 才算成功。
    pub last_result: i64,
    /// 下次计划运行时间（unix 秒）；0 表示没有下一次（被禁用或触发器坏了）。
    pub next_run: i64,
}

/// 解析 `Get-ScheduledTaskInfo` 输出的紧凑 JSON。
/// 只看这三个字段，PowerShell 版本差异带出的其他字段不影响结果。
pub fn parse_scheduled_task_json(text: &str) -> Option<ScheduledTaskStatus> {
    let value: serde_json::Value = serde_json::from_str(text.trim()).ok()?;
    Some(ScheduledTaskStatus {
        last_run: value.get("LastRun")?.as_i64()?,
        last_result: value.get("Result")?.as_i64()?,
        next_run: value.get("NextRun")?.as_i64()?,
    })
}

fn epoch_label(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|d| {
            d.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| ts.to_string())
}

/// 计划任务本身的判读。日志只能说明“有一次回访跑过”，
/// 但分不清是手工还是计划任务，也看不到任务被禁用或上次失败。
pub fn scheduled_task_advice(status: Option<&ScheduledTaskStatus>, now: i64) -> Option<String> {
    /// Windows 任务计划程序：任务正在运行（0x41301）。
    const TASK_RUNNING: i64 = 267_009;
    /// Windows 任务计划程序：任务从未运行（0x41303）。
    const TASK_NEVER_RUN: i64 = 267_011;

    let st = status?;
    if st.last_result == TASK_RUNNING {
        return Some(
            "计划任务正在运行（结果 267009 = 0x41301）：等这一轮结束再看结果，别把它当成失败"
                .into(),
        );
    }
    if st.last_result == TASK_NEVER_RUN || st.last_run <= 0 {
        return Some(
            "计划任务 BoxSend Followup 从来没跑过：确认任务已启用，动作指向 scripts\\bsend-followup.cmd"
                .into(),
        );
    }
    if st.last_result != 0 {
        return Some(format!(
            "计划任务上次运行结果是 {}（0 才算成功；上次 {}，下次 {}）：回访日志不能代替它，打开任务计划程序看 BoxSend Followup 的上次运行结果",
            st.last_result,
            epoch_label(st.last_run),
            if st.next_run > 0 {
                epoch_label(st.next_run)
            } else {
                "没有下一次".into()
            }
        ));
    }
    if st.next_run <= 0 {
        return Some(
            "计划任务 BoxSend Followup 没有下一次运行时间（可能被禁用或触发器坏了）：打开任务计划程序检查"
                .into(),
        );
    }
    let age = (now - st.last_run).max(0);
    if age > FOLLOWUP_STALE_SECS {
        return Some(format!(
            "计划任务上次运行是 {} 小时前（{}）：计划任务可能没触发，检查 BoxSend Followup 的触发器和电源设置",
            age / 3600,
            epoch_label(st.last_run)
        ));
    }
    None
}

/// 覆盖记录自动备份的体检：`coverage.json.bak-*` 只增不减（每次改写前另存一份），
/// 长期运行会堆到上百份、几 GB，占用数据目录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupSummary {
    pub count: usize,
    pub bytes: u64,
}

/// 超过份数或体积门槛就提示清理；每份约 15–23 MB，30 份/512 MB 已值得看一眼。
const BACKUP_COUNT_ADVICE: usize = 30;
const BACKUP_BYTES_ADVICE: u64 = 512 * 1024 * 1024;

/// 和 `scripts/prune-coverage-backups.py` 同一口径的时间戳自动命名判断：
/// `coverage.json.bak-YYYYmmdd-HHMMSS`，同秒重名再带 `-序号`。
/// 手工命名的备份（如 `coverage.json.bak-20261223-before-rousi-whitelist`）脚本默认不删，
/// 这里也不计入清理提示，否则清完自动备份后提示还会一直挂着。
fn is_auto_backup_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("coverage.json.bak-") else {
        return false;
    };
    let parts: Vec<&str> = rest.split('-').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return false;
    }
    let digits = |s: &str, len: usize| s.len() == len && s.bytes().all(|b| b.is_ascii_digit());
    digits(parts[0], 8)
        && digits(parts[1], 6)
        && (parts.len() == 2
            || (!parts[2].is_empty() && parts[2].bytes().all(|b| b.is_ascii_digit())))
}

/// 扫描数据目录里的 `coverage.json.bak-*` 普通文件；不算 `coverage.json` 本身、
/// 不算目录、不跟符号链接；手工命名的备份不计入（清理脚本默认也不删它们）。
/// 目录读不到时返回 `None`，体检其余部分照常。
pub fn backup_summary(dir: &Path) -> Option<BackupSummary> {
    let mut summary = BackupSummary { count: 0, bytes: 0 };
    for entry in std::fs::read_dir(dir).ok()? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name();
        if !is_auto_backup_name(&name.to_string_lossy()) {
            continue;
        }
        // `DirEntry::metadata` 判断的是链接本身，不会跟随符号链接。
        let Ok(meta) = entry.metadata() else { continue };
        if meta.is_file() {
            summary.count += 1;
            summary.bytes = summary.bytes.saturating_add(meta.len());
        }
    }
    Some(summary)
}

fn backup_size_text(bytes: u64) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    if bytes as f64 >= 1024.0 * MIB {
        format!("{:.1} GB", bytes as f64 / (1024.0 * MIB))
    } else {
        format!("{:.1} MB", bytes as f64 / MIB)
    }
}

/// 备份超过门槛时的清理提示；平时返回 `None`，不打扰正常体检输出。
pub fn backup_advice(summary: Option<&BackupSummary>) -> Option<String> {
    let summary = summary?;
    if summary.count < BACKUP_COUNT_ADVICE && summary.bytes < BACKUP_BYTES_ADVICE {
        return None;
    }
    Some(format!(
        "覆盖记录自动备份 {} 份、{}：coverage.json.bak-* 只增不减，先跑 scripts\\prune-coverage-backups.py --keep 20 --older-than 7 演练，确认后再加 --apply 清理",
        summary.count,
        backup_size_text(summary.bytes)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: i64, timestamp: i64, level: i32, message: &str) -> QbLogEntry {
        QbLogEntry {
            id,
            timestamp,
            level,
            message: message.to_string(),
        }
    }

    #[test]
    fn counts_levels_and_wake_events() {
        let now = 1_000_000;
        let logs = vec![
            entry(1, now - 10, 1, "添加了新 Torrent"),
            entry(2, now - 20, 4, "Port forwarding failed"),
            entry(3, now - 30, 8, "磁盘写入失败"),
            entry(
                4,
                now - 40,
                1,
                "检测到系统唤醒事件。正重新向所有 Tracker 广播...",
            ),
            entry(
                5,
                now - 50,
                1,
                "检测到系统唤醒事件。正重新向所有 Tracker 广播...",
            ),
        ];
        let s = summarize_log(&logs, now, 3600);
        assert_eq!(s.total, 5);
        assert_eq!(s.warnings, 1);
        assert_eq!(s.criticals, 1);
        assert_eq!(s.wake_events, 2);
        assert_eq!(s.wakes_recent, 2);
        assert_eq!(s.recent_alerts.len(), 2);
        assert_eq!(s.recent_alerts[0].1, 4);
    }

    #[test]
    fn old_wake_events_do_not_count_as_recent() {
        let now = 1_000_000;
        let logs = vec![entry(
            1,
            now - 7200,
            1,
            "检测到系统唤醒事件。正重新向所有 Tracker 广播...",
        )];
        let s = summarize_log(&logs, now, 3600);
        assert_eq!(s.wake_events, 1);
        assert_eq!(s.wakes_recent, 0);
        assert!(s.recent_alerts.is_empty());
    }

    #[test]
    fn english_wake_message_is_recognized() {
        let now = 1_000_000;
        let logs = vec![entry(
            1,
            now - 5,
            1,
            "System wake-up event detected. Re-announcing all torrents...",
        )];
        assert_eq!(summarize_log(&logs, now, 3600).wakes_recent, 1);
    }

    #[test]
    fn recent_alerts_keep_only_last_five() {
        let now = 1_000_000;
        let logs: Vec<QbLogEntry> = (0..8)
            .map(|i| entry(i, now - 100 + i, 4, &format!("warning {i}")))
            .collect();
        let s = summarize_log(&logs, now, 3600);
        assert_eq!(s.recent_alerts.len(), 5);
        assert!(s.recent_alerts[0].2.ends_with("3"));
        assert!(s.recent_alerts[4].2.ends_with("7"));
    }

    #[test]
    fn wake_advice_is_silent_without_wakes() {
        assert!(wake_advice(0, 43_000, 60).is_none());
        let text = wake_advice(3, 43_000, 60).unwrap();
        assert!(text.contains("3 次"));
        assert!(text.contains("43000 条"));
    }

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("bsend-doctor-{tag}-{nanos}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn followup_status_skips_empty_manual_runs() {
        let dir = temp_dir("followup");
        std::fs::write(
            dir.join("followup-20251214.log"),
            "[2026-12-14 23:08:00] 开始回访 limit=80 seeding-limit=40 timeout=45min exe=Z:\\bsend.exe\n[2026-12-14 23:08:01] 回访结束 exit=1\n",
        )
        .unwrap();
        // 稍等再写第二份，保证 mtime 更新；这份只是手工空跑。
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(
            dir.join("followup-20251215.log"),
            "[2026-12-15 02:57:23] 开始回访 limit=0 seeding-limit=0 timeout=45min exe=Z:\\bsend.exe\n[2026-12-15 02:57:24] 回访结束 exit=0\n",
        )
        .unwrap();
        let st = followup_status(&dir).expect("应该读到回访日志");
        assert_eq!(st.log_name, "followup-20251214.log", "空跑要被跳过");
        assert_eq!(st.exit_code, 1);
        assert!(!st.empty_run);
        assert!(st.finished_at > 0);
        use chrono::TimeZone;
        let when = chrono::Local
            .timestamp_opt(st.finished_at, 0)
            .single()
            .expect("时间戳应有效")
            .format("%Y-%m-%d %H:%M:%S")
            .to_string();
        assert_eq!(
            when, "2026-12-14 23:08:01",
            "结束时间要取日志行，不能取文件修改时间"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn followup_status_marks_empty_when_only_empty_runs() {
        let dir = temp_dir("followup-empty");
        std::fs::write(
            dir.join("followup-20251215.log"),
            "[2026-12-15 05:34:58] 开始回访 limit=0 seeding-limit=0 timeout=45min exe=Z:\\bsend.exe\n[2026-12-15 05:34:59] 回访结束 exit=0\n",
        )
        .unwrap();
        let st = followup_status(&dir).expect("空跑也要能读出来，但要标记");
        assert!(st.empty_run);
        assert_eq!(st.exit_code, 0);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn followup_status_ignores_logs_without_finish_line() {
        let dir = temp_dir("followup-nofinish");
        std::fs::write(dir.join("followup-20251215.log"), "只有开头没有结束\n").unwrap();
        assert!(followup_status(&dir).is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn followup_status_keeps_previous_run_after_lock_busy_skip() {
        let dir = temp_dir("followup-lock-skip");
        std::fs::write(
            dir.join("followup-20261222.log"),
            "[2026-12-22 05:28:37] 开始回访 limit=80 seeding-limit=40 timeout=45min exe=Z:\\bsend.exe\n\
             [2026-12-22 05:28:38] 回访结束 exit=0\n\
             [2026-12-22 11:08:05] 开始回访 limit=80 seeding-limit=40 timeout=45min exe=Z:\\bsend.exe\n\
             Error: 已有长任务在跑（锁文件 C:/tmp/bsend-state.lock，持有者 pid=95216）。\n\
             [2026-12-22 11:08:07] 回访跳过：另一个长任务正在占用运行锁，本轮不记失败\n",
        )
        .unwrap();
        let st = followup_status(&dir).expect("应该读到上一条真正跑完的回访");
        assert_eq!(st.exit_code, 0);
        assert!(!st.empty_run);
        use chrono::TimeZone;
        let when = chrono::Local
            .timestamp_opt(st.finished_at, 0)
            .single()
            .expect("时间戳应有效")
            .format("%Y-%m-%d %H:%M:%S")
            .to_string();
        assert_eq!(when, "2026-12-22 05:28:38", "跳过轮不能顶替上次真实回访");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn parse_followup_runs_clears_pending_on_lock_busy_skip() {
        let text = "[2026-12-22 11:08:05] 开始回访 limit=80 seeding-limit=40 timeout=45min exe=Z:\\bsend.exe\n\
                    [2026-12-22 11:08:07] 回访跳过：另一个长任务正在占用运行锁，本轮不记失败\n\
                    [2026-12-22 11:10:00] 回访结束 exit=1\n";
        assert!(
            parse_followup_runs(text).is_empty(),
            "撞锁跳过轮没有结束行，不能与后面的孤立结束行错配"
        );
    }

    #[test]
    fn followup_advice_flags_failure_and_stale_runs() {
        let missing = followup_advice(None, 1_000_000).unwrap();
        assert!(missing.contains("计划任务"), "{missing}");

        let failed = FollowupStatus {
            log_name: "followup-20251214.log".into(),
            finished_at: 1_000_000,
            exit_code: 1,
            empty_run: false,
        };
        let text = followup_advice(Some(&failed), 1_000_100).unwrap();
        assert!(text.contains("exit=1"), "{text}");
        assert!(text.contains("找不到 bsend.exe"), "{text}");

        let empty = FollowupStatus {
            log_name: "followup-20251215.log".into(),
            finished_at: 1_000_000,
            exit_code: 0,
            empty_run: true,
        };
        let text = followup_advice(Some(&empty), 1_000_100).unwrap();
        assert!(text.contains("手工空跑"), "{text}");
        assert!(text.contains("不能代表计划任务"), "{text}");

        let stale = FollowupStatus {
            log_name: "followup-20251215.log".into(),
            finished_at: 1_000_000,
            exit_code: 0,
            empty_run: false,
        };
        let text = followup_advice(Some(&stale), 1_000_000 + 13 * 3600).unwrap();
        assert!(text.contains("13 小时前"), "{text}");

        // 正常：exit=0 且两小时内跑过，不报。
        assert!(followup_advice(Some(&stale), 1_000_000 + 2 * 3600).is_none());
    }

    #[test]
    fn parses_scheduled_task_json_and_advises() {
        let raw = r#"{"LastRun":1797282481,"Result":1,"NextRun":1797304080}"#;
        let st = parse_scheduled_task_json(raw).expect("计划任务 JSON 应能解析");
        assert_eq!(st.last_run, 1_797_282_481);
        assert_eq!(st.last_result, 1);
        assert_eq!(st.next_run, 1_797_304_080);
        assert!(parse_scheduled_task_json("{}").is_none());
        assert!(parse_scheduled_task_json("not json").is_none());

        let text = scheduled_task_advice(Some(&st), st.last_run + 60).unwrap();
        assert!(text.contains("上次运行结果是 1"), "{text}");
        assert!(text.contains("0 才算成功"), "{text}");
        assert!(text.contains("回访日志不能代替它"), "{text}");

        // 结果 0、时间正常：不报。
        let ok = ScheduledTaskStatus {
            last_result: 0,
            ..st.clone()
        };
        assert!(scheduled_task_advice(Some(&ok), st.last_run + 60).is_none());

        // 没有下一次运行时间：任务可能被禁用。
        let disabled = ScheduledTaskStatus {
            next_run: 0,
            ..ok.clone()
        };
        let text = scheduled_task_advice(Some(&disabled), st.last_run + 60).unwrap();
        assert!(text.contains("没有下一次运行时间"), "{text}");

        // 从未运行：不能只报“上次 N 小时前”这种空话。
        let never = ScheduledTaskStatus {
            last_run: 0,
            last_result: 0,
            next_run: st.next_run,
        };
        let text = scheduled_task_advice(Some(&never), 1_000).unwrap();
        assert!(text.contains("从来没跑过"), "{text}");

        // 任务正在运行：Windows 返回 0x41301，不能按失败报。
        let running = ScheduledTaskStatus {
            last_result: 267_009,
            ..ok.clone()
        };
        let text = scheduled_task_advice(Some(&running), st.last_run + 60).unwrap();
        assert!(text.contains("正在运行"), "{text}");
        assert!(!text.contains("上次运行结果是"), "{text}");

        // 服务端“从未运行”结果码 0x41303，和 last_run=0 一样按从未运行处理。
        let never_code = ScheduledTaskStatus {
            last_run: 0,
            last_result: 267_011,
            next_run: st.next_run,
        };
        let text = scheduled_task_advice(Some(&never_code), 1_000).unwrap();
        assert!(text.contains("从来没跑过"), "{text}");

        // 超过 12 小时没跑：触发可能失效。
        let stale_now = st.last_run + 13 * 3600;
        let text = scheduled_task_advice(Some(&ok), stale_now).unwrap();
        assert!(text.contains("13 小时前"), "{text}");

        // 非 Windows 或读不到时没有结论，不硬报错。
        assert!(scheduled_task_advice(None, 0).is_none());
    }

    #[test]
    fn backup_summary_counts_only_auto_bak_files() {
        let dir = temp_dir("backups");
        std::fs::write(dir.join("coverage.json"), b"{}").unwrap();
        std::fs::write(dir.join("coverage.json.bak-20261220-010000"), b"12345").unwrap();
        std::fs::write(dir.join("coverage.json.bak-20261223-reattach"), b"123").unwrap();
        std::fs::write(dir.join("other.bak-123"), b"1234567").unwrap();
        std::fs::create_dir(dir.join("coverage.json.bak-dir")).unwrap();
        let summary = backup_summary(&dir).expect("数据目录应能扫描");
        assert_eq!(
            summary.count, 1,
            "只算时间戳自动命名的 coverage.json.bak-* 普通文件"
        );
        assert_eq!(summary.bytes, 5);
        assert!(
            backup_summary(&dir.join("missing")).is_none(),
            "目录不存在时返回 None，不挡体检"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn auto_backup_name_accepts_timestamp_and_sequence_only() {
        assert!(is_auto_backup_name("coverage.json.bak-20261220-010000"));
        assert!(is_auto_backup_name("coverage.json.bak-20261220-010000-1"));
        assert!(!is_auto_backup_name("coverage.json.bak-20261123-reattach"));
        assert!(!is_auto_backup_name("coverage.json.bak-before-rousi"));
        assert!(!is_auto_backup_name("coverage.json"));
        assert!(!is_auto_backup_name("coverage.json.bak-2026122-010000"));
        assert!(!is_auto_backup_name("coverage.json.bak-20261220-01000x"));
        assert!(!is_auto_backup_name("coverage.json.bak-20261220-010000-x"));
    }

    #[test]
    fn backup_advice_triggers_on_count_or_size() {
        assert!(backup_advice(None).is_none());
        assert!(
            backup_advice(Some(&BackupSummary {
                count: 29,
                bytes: 500 * 1024 * 1024,
            }))
            .is_none(),
            "未到门槛时保持安静"
        );
        let text = backup_advice(Some(&BackupSummary {
            count: 152,
            bytes: 3_436_000_000,
        }))
        .unwrap();
        assert!(text.contains("152 份"), "{text}");
        assert!(text.contains("GB"), "{text}");
        assert!(text.contains("prune-coverage-backups.py"), "{text}");
        assert!(text.contains("--apply"), "{text}");
        let big = backup_advice(Some(&BackupSummary {
            count: 25,
            bytes: 600 * 1024 * 1024,
        }))
        .unwrap();
        assert!(big.contains("25 份"), "{big}");
        assert!(big.contains("MB"), "{big}");
    }
}
