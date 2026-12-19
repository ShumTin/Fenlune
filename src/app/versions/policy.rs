use std::collections::HashSet;
use std::num::NonZeroU32;

use chrono::{DateTime, Datelike, IsoWeek, Local, NaiveDate, Timelike};
use serde::{Deserialize, Serialize};

const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;
pub(crate) const SNAPSHOT_LIMIT: usize = 200;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Policy {
    Fixed,
    #[default]
    Tiered,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    // 关闭记录只改变开关，存量快照继续使用最近一次启用的策略。
    pub enabled: bool,
    pub policy: Policy,
    pub interval_minutes: NonZeroU32,
    pub fixed_days: NonZeroU32,
    pub tiered_days: NonZeroU32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: true,
            policy: Policy::Tiered,
            interval_minutes: NonZeroU32::new(5).unwrap(),
            fixed_days: NonZeroU32::new(30).unwrap(),
            tiered_days: NonZeroU32::new(90).unwrap(),
        }
    }
}

impl Settings {
    pub fn days(&mut self) -> &mut NonZeroU32 {
        match self.policy {
            Policy::Fixed => &mut self.fixed_days,
            Policy::Tiered => &mut self.tiered_days,
        }
    }

    fn lifetime(mut self) -> i64 {
        i64::from(self.days().get()) * DAY
    }

    pub(super) fn next(self, time: i64, latest: Option<Entry>) -> Entry {
        let interval = i64::from(self.interval_minutes.get()) * 60_000;
        let Some(last) = latest else {
            return Entry {
                start: time,
                saved: time,
            };
        };
        // 段起点固定，段内反复保存不会推迟下一段。毫秒内连续写入也有独立文件名。
        let saved = time.max(last.saved.saturating_add(1));
        let start = if saved.saturating_sub(last.start) < interval {
            last.start
        } else {
            saved
        };
        Entry { start, saved }
    }

    // 只处理同一篇文稿的记录，列表从新到旧，遇到的第一份就是该时段的最终稿。
    pub(super) fn keep(self, entries: &[Entry], now: i64) -> HashSet<Entry> {
        let mut keep = HashSet::new();
        let mut intervals = HashSet::new();
        let mut periods = HashSet::new();
        for &entry in entries {
            let age = now.saturating_sub(entry.saved);
            if age >= self.lifetime() || keep.len() == SNAPSHOT_LIMIT {
                break;
            }
            if !intervals.insert(entry.start) {
                continue;
            }
            if self.policy == Policy::Tiered
                && age >= DAY
                && let Some(period) = period(entry.saved, age)
                && !periods.insert(period)
            {
                continue;
            }
            keep.insert(entry);
        }
        keep
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Entry {
    pub start: i64,
    pub saved: i64,
}

impl Entry {
    pub fn label(self) -> String {
        DateTime::from_timestamp_millis(self.saved)
            .map(|time| {
                time.with_timezone(&Local)
                    .format("%Y-%m-%d %H:%M:%S")
                    .to_string()
            })
            .unwrap_or_else(|| "时间不可用".to_owned())
    }
}

#[derive(PartialEq, Eq, Hash)]
enum Period {
    Hour(NaiveDate, u32),
    Day(NaiveDate),
    Week(IsoWeek),
}

fn period(saved: i64, age: i64) -> Option<Period> {
    let at = DateTime::from_timestamp_millis(saved)?.with_timezone(&Local);
    let date = at.date_naive();
    Some(if age < 7 * DAY {
        Period::Hour(date, at.hour())
    } else if age < 30 * DAY {
        Period::Day(date)
    } else {
        // ISO 周以当地周一为起点，跨年时也按同一周归组。
        Period::Week(date.iso_week())
    })
}
