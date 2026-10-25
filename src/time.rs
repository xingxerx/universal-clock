//! The TAI core and the UTC projection.

use crate::civil::{days_from_civil, DateTime};
use crate::leap::LeapTable;
use std::fmt;

pub const NANOS_PER_SEC: i128 = 1_000_000_000;

/// An instant: nanoseconds since 1970-01-01 00:00:00 TAI (International Atomic Time).
/// TAI has no leap seconds, so plain subtraction always gives true elapsed time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tai(pub i128);

impl Tai {
    pub fn from_seconds_nanos(secs: i64, nanos: u32) -> Self {
        Tai(secs as i128 * NANOS_PER_SEC + nanos as i128)
    }

    pub fn seconds_floor(self) -> i64 {
        self.0.div_euclid(NANOS_PER_SEC) as i64
    }

    pub fn subsec_nanos(self) -> u32 {
        self.0.rem_euclid(NANOS_PER_SEC) as u32
    }

    pub fn add_nanos(self, n: i128) -> Self {
        Tai(self.0 + n)
    }

    /// Elapsed nanoseconds from `earlier` to `self`.
    pub fn since(self, earlier: Tai) -> i128 {
        self.0 - earlier.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeError {
    /// Before 1972-01-01 UTC, when UTC did not use whole leap seconds.
    BeforeUtc,
    InvalidDate,
    /// A UTC label removed by a negative leap second (it never happens).
    NonexistentTime,
    /// Second 60 on a day without a positive leap second.
    NotALeapSecond,
}

impl fmt::Display for TimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TimeError::BeforeUtc => write!(f, "before 1972-01-01 UTC (not supported)"),
            TimeError::InvalidDate => write!(f, "invalid date or time"),
            TimeError::NonexistentTime => write!(f, "this UTC second was removed by a negative leap second"),
            TimeError::NotALeapSecond => write!(f, "second 60 only exists at a positive leap second"),
        }
    }
}

impl std::error::Error for TimeError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UtcInfo {
    pub datetime: DateTime,
    /// TAI-UTC in effect (during a leap second: the value before the change).
    pub tai_minus_utc: i64,
    /// True during 23:59:60.
    pub in_leap_second: bool,
}

/// Project a TAI instant onto UTC. Renders 23:59:60 during positive leaps and
/// never produces a label skipped by a negative leap.
pub fn tai_to_utc(t: Tai, table: &LeapTable) -> Result<UtcInfo, TimeError> {
    let s = t.seconds_floor();
    let ns = t.subsec_nanos();
    let e = table.entries();
    let i = table.index_for_tai(s).ok_or(TimeError::BeforeUtc)?;
    let d = e[i].tai_minus_utc;
    let u = s - d;
    if let Some(next) = e.get(i + 1) {
        if u >= next.utc_start {
            // Inside the inserted second(s) before `next` takes effect.
            let mut dt = DateTime::from_label_seconds(next.utc_start - 1, ns);
            dt.second = 60 + (u - next.utc_start) as u32;
            return Ok(UtcInfo { datetime: dt, tai_minus_utc: d, in_leap_second: true });
        }
    }
    Ok(UtcInfo { datetime: DateTime::from_label_seconds(u, ns), tai_minus_utc: d, in_leap_second: false })
}

/// Place a UTC calendar time on the TAI timeline.
pub fn utc_to_tai(dt: &DateTime, table: &LeapTable) -> Result<Tai, TimeError> {
    if !dt.is_valid() {
        return Err(TimeError::InvalidDate);
    }
    let e = table.entries();
    if dt.second == 60 {
        if dt.hour != 23 || dt.minute != 59 {
            return Err(TimeError::NotALeapSecond);
        }
        let u_next = (days_from_civil(dt.year, dt.month, dt.day) + 1) * 86_400;
        let j = e
            .iter()
            .position(|x| x.utc_start == u_next)
            .filter(|&j| j > 0 && e[j].tai_minus_utc == e[j - 1].tai_minus_utc + 1)
            .ok_or(TimeError::NotALeapSecond)?;
        return Ok(Tai::from_seconds_nanos(u_next + e[j - 1].tai_minus_utc, dt.nanos));
    }
    let u = dt.label_seconds();
    let i = table.index_for_utc(u).ok_or(TimeError::BeforeUtc)?;
    if let Some(next) = e.get(i + 1) {
        let removed = e[i].tai_minus_utc - next.tai_minus_utc;
        if removed > 0 && u >= next.utc_start - removed {
            return Err(TimeError::NonexistentTime);
        }
    }
    Ok(Tai::from_seconds_nanos(u + e[i].tai_minus_utc, dt.nanos))
}

/// Convert a Unix timestamp (what `SystemTime` reports) to TAI.
/// Unix time cannot represent 23:59:60, so during a positive leap the
/// system clock itself is ambiguous; that is a limit of the input.
pub fn unix_to_tai(unix_secs: i64, nanos: u32, table: &LeapTable) -> Result<Tai, TimeError> {
    utc_to_tai(&DateTime::from_label_seconds(unix_secs, nanos), table)
}
