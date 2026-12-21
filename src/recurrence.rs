//! Due-date math. Mirrored in `web/src/lib/recurrence.ts` so the phone can
//! reschedule a task while offline; both share the cases in
//! `web/src/lib/recurrence.cases.json`.

use chrono::{Datelike, Days, Months, NaiveDate};

use crate::model::{Repeat, RepeatMode, Unit};

/// The due date after completing an occurrence (`due`) on `done_on`.
pub fn next_due(repeat: &Repeat, due: Option<NaiveDate>, done_on: NaiveDate) -> NaiveDate {
    let every = repeat.every.max(1);
    match repeat.mode {
        RepeatMode::AfterDone => add(done_on, every, repeat.unit),
        RepeatMode::Fixed => {
            // Finishing early moves past the current occurrence. Finishing late
            // skips anything missed instead of piling it up.
            let base = due.map_or(done_on, |d| d.max(done_on));
            first_on_or_after(repeat, base + Days::new(1))
        }
    }
}

/// First due date for a newly created repeating task, starting at `start`.
pub fn first_due(repeat: &Repeat, start: NaiveDate) -> NaiveDate {
    match repeat.mode {
        RepeatMode::AfterDone => start,
        RepeatMode::Fixed => first_on_or_after(repeat, start),
    }
}

fn add(date: NaiveDate, n: u32, unit: Unit) -> NaiveDate {
    match unit {
        Unit::Day => date + Days::new(n.into()),
        Unit::Week => date + Days::new(u64::from(n) * 7),
        // chrono clamps Jan 31 + 1 month to Feb 28/29.
        Unit::Month => date
            .checked_add_months(Months::new(n))
            .unwrap_or(NaiveDate::MAX),
    }
}

/// Earliest date >= `from` that the fixed schedule lands on.
pub fn first_on_or_after(repeat: &Repeat, from: NaiveDate) -> NaiveDate {
    let every = i64::from(repeat.every.max(1));
    let anchor = repeat.anchor;
    let from = from.max(anchor);
    match repeat.unit {
        Unit::Day => {
            let gap = (from - anchor).num_days();
            let steps = (gap + every - 1) / every;
            anchor + Days::new((steps * every) as u64)
        }
        Unit::Week => {
            let days: Vec<u32> = if repeat.weekdays.is_empty() {
                vec![anchor.weekday().number_from_monday()]
            } else {
                repeat.weekdays.iter().map(|d| u32::from(*d)).collect()
            };
            let anchor_monday = monday_of(anchor);
            // Any valid date is at most `every` weeks away.
            for offset in 0..(7 * every + 7) {
                let day = from + Days::new(offset as u64);
                let week = (monday_of(day) - anchor_monday).num_days() / 7;
                if week % every == 0 && days.contains(&day.weekday().number_from_monday()) {
                    return day;
                }
            }
            from
        }
        Unit::Month => {
            let wanted = u32::from(repeat.month_day.unwrap_or(anchor.day() as u8)).clamp(1, 31);
            let anchor_index = month_index(anchor);
            let first = NaiveDate::from_ymd_opt(from.year(), from.month(), 1).unwrap_or(from);
            for m in 0..=(2 * every) {
                let Some(month_start) = first.checked_add_months(Months::new(m as u32)) else {
                    break;
                };
                if (month_index(month_start) - anchor_index) % every != 0 {
                    continue;
                }
                let day = wanted.min(days_in_month(month_start));
                let candidate = month_start.with_day(day).unwrap_or(month_start);
                if candidate >= from {
                    return candidate;
                }
            }
            from
        }
    }
}

fn monday_of(date: NaiveDate) -> NaiveDate {
    date - Days::new(u64::from(date.weekday().num_days_from_monday()))
}

fn month_index(date: NaiveDate) -> i64 {
    i64::from(date.year()) * 12 + i64::from(date.month0())
}

fn days_in_month(month_start: NaiveDate) -> u32 {
    let next = month_start
        .checked_add_months(Months::new(1))
        .unwrap_or(month_start);
    (next - month_start).num_days() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        repeat: Repeat,
        due: Option<NaiveDate>,
        done_on: NaiveDate,
        expected: NaiveDate,
    }

    #[test]
    fn shared_cases() {
        let raw = include_str!("../web/src/lib/recurrence.cases.json");
        let cases: Vec<Case> = serde_json::from_str(raw).unwrap();
        assert!(cases.len() > 10);
        for c in cases {
            assert_eq!(
                next_due(&c.repeat, c.due, c.done_on),
                c.expected,
                "case: {}",
                c.name
            );
        }
    }
}
