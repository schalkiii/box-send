//! 只读体检：把 qB 执行日志翻成能直接判读的结论。
//!
//! 背景：qB 遇到系统唤醒会“重新向所有 Tracker 广播”，四万多条种子一起排队时，
//! 单个种子的 tracker `status` 会长时间停在 1（未联系）。这看起来像被封，
//! 实际只是排队。这里只统计日志事实，不替 qB 做决定，也不改任何设置。

use crate::qbittorrent::QbLogEntry;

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
}
