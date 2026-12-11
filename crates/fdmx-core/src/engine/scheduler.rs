use crate::models::{SchedulerKind, SchedulerTask};
use chrono::{DateTime, Local, NaiveTime, TimeZone, Timelike};

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    StartAll(Vec<String>),
    PauseAll,
    SetSpeedLimit(u64),
}

#[derive(Debug, Clone, Default)]
pub struct SchedulerTick {
    pub actions: Vec<Action>,
    pub inside_window: Option<bool>,
    pub next_run: Option<String>,
}

pub fn parse_hhmm(value: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(value.trim(), "%H:%M").ok()
}

pub fn parse_at(value: &str) -> Option<DateTime<Local>> {
    if let Ok(dt) = DateTime::parse_from_rfc3339(value) {
        return Some(dt.with_timezone(&Local));
    }
    if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%dT%H:%M") {
        return Local.from_local_datetime(&naive).single();
    }
    None
}

fn minutes(t: NaiveTime) -> u32 {
    t.hour() * 60 + t.minute()
}

pub fn in_window(now_min: u32, start_min: u32, end_min: u32) -> bool {
    if start_min == end_min {
        return true;
    }
    if start_min < end_min {
        now_min >= start_min && now_min < end_min
    } else {
        now_min >= start_min || now_min < end_min
    }
}

fn next_boundary(now: DateTime<Local>, start: NaiveTime, end: NaiveTime, inside: bool) -> String {
    let today = now.date_naive();
    let target = if inside { end } else { start };
    let mut candidate = Local
        .from_local_datetime(&today.and_time(target))
        .single()
        .unwrap_or(now);
    if candidate <= now {
        candidate += chrono::Duration::days(1);
    }
    if let Some(c) = Local
        .from_local_datetime(&(today + chrono::Duration::days(1)).and_time(target))
        .single()
    {
        if c < candidate && c > now {
            candidate = c;
        }
    }
    candidate.to_rfc3339()
}

/// Pure, testable evaluation of a scheduler task. `previous_inside` is the last
/// observed window state for daily tasks (None on first evaluation).
pub fn evaluate(
    task: &SchedulerTask,
    now: DateTime<Local>,
    previous_inside: Option<bool>,
) -> SchedulerTick {
    let mut tick = SchedulerTick::default();
    if !task.enabled {
        return tick;
    }
    let now_min = now.hour() * 60 + now.minute();
    match task.kind {
        SchedulerKind::StartAt | SchedulerKind::PauseAt => {
            let Some(at) = task.at.as_deref().and_then(parse_at) else {
                return tick;
            };
            let already = task
                .last_run
                .as_deref()
                .and_then(parse_at)
                .map(|last| last >= at)
                .unwrap_or(false);
            if now >= at && !already {
                if task.kind == SchedulerKind::StartAt {
                    let ids = task
                        .payload
                        .get("downloadIds")
                        .map(|s| {
                            s.split(',')
                                .map(|x| x.trim().to_string())
                                .filter(|x| !x.is_empty())
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    tick.actions.push(Action::StartAll(ids));
                } else {
                    tick.actions.push(Action::PauseAll);
                }
            }
        }
        SchedulerKind::DailyWindow => {
            let (Some(start), Some(end)) = (
                task.start_time.as_deref().and_then(parse_hhmm),
                task.end_time.as_deref().and_then(parse_hhmm),
            ) else {
                return tick;
            };
            let inside = in_window(now_min, minutes(start), minutes(end));
            if previous_inside != Some(inside) {
                if inside {
                    tick.actions.push(Action::StartAll(Vec::new()));
                } else {
                    tick.actions.push(Action::PauseAll);
                }
            }
            tick.inside_window = Some(inside);
            tick.next_run = Some(next_boundary(now, start, end, inside));
        }
        SchedulerKind::SpeedWindow => {
            let (Some(start), Some(end)) = (
                task.start_time.as_deref().and_then(parse_hhmm),
                task.end_time.as_deref().and_then(parse_hhmm),
            ) else {
                return tick;
            };
            let inside = in_window(now_min, minutes(start), minutes(end));
            if previous_inside != Some(inside) {
                tick.actions.push(Action::SetSpeedLimit(if inside {
                    task.speed_limit.unwrap_or(0)
                } else {
                    0
                }));
            }
            tick.inside_window = Some(inside);
            tick.next_run = Some(next_boundary(now, start, end, inside));
        }
    }
    tick
}

pub fn describe(task: &SchedulerTask) -> String {
    match task.kind {
        SchedulerKind::StartAt => format!(
            "Starts all downloads at {}",
            task.at.clone().unwrap_or_else(|| "?".into())
        ),
        SchedulerKind::PauseAt => format!(
            "Pauses all downloads at {}",
            task.at.clone().unwrap_or_else(|| "?".into())
        ),
        SchedulerKind::DailyWindow => format!(
            "Active every day {} - {}",
            task.start_time.clone().unwrap_or_else(|| "?".into()),
            task.end_time.clone().unwrap_or_else(|| "?".into())
        ),
        SchedulerKind::SpeedWindow => format!(
            "Speed cap {} - {}",
            task.start_time.clone().unwrap_or_else(|| "?".into()),
            task.end_time.clone().unwrap_or_else(|| "?".into())
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(kind: SchedulerKind) -> SchedulerTask {
        SchedulerTask {
            id: "t".into(),
            name: "n".into(),
            kind,
            enabled: true,
            at: None,
            start_time: None,
            end_time: None,
            speed_limit: None,
            next_run: None,
            last_run: None,
            payload: Default::default(),
            created_at: String::new(),
        }
    }

    #[test]
    fn parses_times() {
        assert!(parse_hhmm("01:30").is_some());
        assert!(parse_hhmm("25:00").is_none());
        assert!(parse_hhmm("bad").is_none());
    }

    #[test]
    fn detects_simple_and_wrapping_windows() {
        assert!(in_window(600, 540, 660));
        assert!(!in_window(700, 540, 660));
        assert!(in_window(30, 1380, 120));
        assert!(!in_window(600, 1380, 120));
    }

    #[test]
    fn speed_window_emits_limit_on_entry_and_reset_on_exit() {
        let mut t = task(SchedulerKind::SpeedWindow);
        t.start_time = Some("01:00".into());
        t.end_time = Some("06:00".into());
        t.speed_limit = Some(500_000);
        let now = Local.with_ymd_and_hms(2026, 1, 1, 2, 0, 0).unwrap();
        let tick = evaluate(&t, now, None);
        assert_eq!(tick.actions, vec![Action::SetSpeedLimit(500_000)]);
        assert_eq!(tick.inside_window, Some(true));
        let inside_tick = evaluate(&t, now, Some(true));
        assert!(inside_tick.actions.is_empty());
        let out = Local.with_ymd_and_hms(2026, 1, 1, 7, 0, 0).unwrap();
        let tick = evaluate(&t, out, Some(true));
        assert_eq!(tick.actions, vec![Action::SetSpeedLimit(0)]);
    }

    #[test]
    fn daily_window_starts_and_pauses() {
        let mut t = task(SchedulerKind::DailyWindow);
        t.start_time = Some("01:00".into());
        t.end_time = Some("06:00".into());
        let now = Local.with_ymd_and_hms(2026, 1, 1, 1, 5, 0).unwrap();
        assert_eq!(
            evaluate(&t, now, None).actions,
            vec![Action::StartAll(vec![])]
        );
        assert_eq!(evaluate(&t, now, Some(true)).actions, Vec::<Action>::new());
        let later = Local.with_ymd_and_hms(2026, 1, 1, 6, 5, 0).unwrap();
        assert_eq!(
            evaluate(&t, later, Some(true)).actions,
            vec![Action::PauseAll]
        );
    }

    #[test]
    fn start_at_runs_once() {
        let mut t = task(SchedulerKind::StartAt);
        let at = Local.with_ymd_and_hms(2026, 1, 1, 3, 0, 0).unwrap();
        t.at = Some(at.to_rfc3339());
        let now = Local.with_ymd_and_hms(2026, 1, 1, 3, 1, 0).unwrap();
        assert_eq!(evaluate(&t, now, None).actions.len(), 1);
        t.last_run = Some(now.to_rfc3339());
        assert!(evaluate(&t, now, None).actions.is_empty());
    }

    #[test]
    fn disabled_tasks_do_nothing() {
        let mut t = task(SchedulerKind::DailyWindow);
        t.enabled = false;
        t.start_time = Some("00:00".into());
        t.end_time = Some("23:59".into());
        let now = Local.with_ymd_and_hms(2026, 1, 1, 12, 0, 0).unwrap();
        assert!(evaluate(&t, now, None).actions.is_empty());
    }
}
