//! The scheduling rules. No windows or files here, so it can be tested on its own.

use chrono::{Duration, Local, NaiveDate, NaiveDateTime, TimeZone};
use serde::{Deserialize, Serialize};

pub const MAX_TASKS: usize = 10;

/// A task that is later than this (computer off or asleep) is skipped, not opened late.
const GRACE_MINUTES: i64 = 5;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Outcome {
    Opened(NaiveDateTime),
    Missed(NaiveDateTime),
    Failed(NaiveDateTime, String),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Task {
    pub id: u64,
    pub name: String,
    pub target: String,
    pub hour: u32,
    pub minute: u32,
    pub date: NaiveDate,
    pub enabled: bool,
    pub next: Option<NaiveDateTime>,
    pub last: Option<Outcome>,
}

impl Task {
    /// The chosen date and time, if it is still ahead of `after`.
    pub fn next_after(&self, after: NaiveDateTime) -> Option<NaiveDateTime> {
        self.date.and_hms_opt(self.hour, self.minute, 0).filter(|t| *t > after)
    }

    pub fn set_enabled(&mut self, on: bool, now: NaiveDateTime) {
        self.enabled = on;
        self.next = if on { self.next_after(now) } else { None };
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Store {
    pub tasks: Vec<Task>,
    #[serde(default)]
    pub keep_awake: bool,
}

/// Work out what is due. Returns (tasks to open now, whether anything changed).
pub fn tick(tasks: &mut [Task], now: NaiveDateTime) -> (Vec<(u64, String)>, bool) {
    let mut run = Vec::new();
    let mut changed = false;
    for t in tasks.iter_mut().filter(|t| t.enabled) {
        let Some(due) = t.next else { continue };
        if now < due {
            continue;
        }
        changed = true;
        // When clocks jump forward, 2:30 may not exist that day: run it straight after the jump.
        let skipped_by_clock_change = Local.from_local_datetime(&due).earliest().is_none()
            && now - due < Duration::hours(2);
        if now - due <= Duration::minutes(GRACE_MINUTES) || skipped_by_clock_change {
            run.push((t.id, t.target.clone()));
        } else {
            t.last = Some(Outcome::Missed(due));
        }
        t.set_enabled(false, now); // each task opens once
    }
    (run, changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").unwrap()
    }
    fn task(id: u64, when: &str, now: &str) -> Task {
        use chrono::Timelike;
        let w = at(when);
        let mut t = Task {
            id, date: w.date(), hour: w.hour(), minute: w.minute(), name: "t".into(),
            target: format!("f{id}"), enabled: true, next: None, last: None,
        };
        t.set_enabled(true, at(now));
        t
    }

    #[test]
    fn each_file_opens_once_at_its_time() {
        let start = "2026-12-30 12:00:00";
        let times = ["2026-12-30 23:00:00", "2026-12-30 13:00:00", "2026-12-31 04:00:00", "2027-01-01 12:00:00"];
        let mut ts: Vec<Task> = times.iter().zip(1..).map(|(t, id)| task(id, t, start)).collect();
        let mut now = at(start);
        let mut log = vec![];
        while now < at("2027-01-03 12:00:00") {
            for (id, _) in tick(&mut ts, now).0 {
                log.push((id, now));
            }
            now += Duration::seconds(1);
        }
        assert_eq!(log, [(2, 1), (1, 0), (3, 2), (4, 3)].map(|(id, i)| (id, at(times[i]))));
        assert!(ts.iter().all(|t| !t.enabled));
    }

    #[test]
    fn missed_while_off_is_not_opened_late() {
        let mut ts = vec![task(1, "2026-12-23 04:00:00", "2026-12-22 12:00:00")];
        let (run, changed) = tick(&mut ts, at("2026-12-23 08:00:00"));
        assert!(run.is_empty() && changed && !ts[0].enabled);
        assert_eq!(ts[0].last, Some(Outcome::Missed(at("2026-12-23 04:00:00"))));
    }

    #[test]
    fn slightly_late_still_opens() {
        let mut ts = vec![task(1, "2026-12-23 04:00:00", "2026-12-22 12:00:00")];
        assert_eq!(tick(&mut ts, at("2026-12-23 04:04:00")).0.len(), 1);
    }

    #[test]
    fn a_past_time_is_refused() {
        assert_eq!(task(1, "2026-12-22 12:00:00", "2026-12-22 12:00:00").next, None);
    }
}
