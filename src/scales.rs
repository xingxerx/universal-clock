//! Projections of a TAI instant onto other time scales.

use crate::civil::DateTime;
use crate::time::{Tai, UtcInfo, NANOS_PER_SEC};

/// TT (Terrestrial Time) - TAI, fixed by definition.
pub const TT_MINUS_TAI_NS: i128 = 32_184_000_000;
/// TAI - GPS time, fixed since the GPS epoch.
pub const TAI_MINUS_GPS_S: i64 = 19;
/// GPS epoch 1980-01-06 00:00:00 UTC = 00:00:19 TAI, in TAI seconds since 1970.
pub const GPS_EPOCH_TAI_S: i64 = 315_964_800 + TAI_MINUS_GPS_S;
/// J2000 epoch (2000-01-01 12:00:00 TT) on the TAI timeline.
pub const J2000_TAI_NS: i128 = 946_728_000 * NANOS_PER_SEC - TT_MINUS_TAI_NS;
pub const UNIX_EPOCH_JD: f64 = 2_440_587.5;
pub const J2000_JD: f64 = 2_451_545.0;
/// MJD (Modified Julian Date) = JD (Julian Date) - this.
pub const MJD_OFFSET: f64 = 2_400_000.5;
const NANOS_PER_DAY: f64 = 86_400e9;

/// TAI shown as a calendar (TAI days are uniform, so no leap handling).
pub fn tai_calendar(t: Tai) -> DateTime {
    DateTime::from_label_seconds(t.seconds_floor(), t.subsec_nanos())
}

/// TT shown as a calendar.
pub fn tt_calendar(t: Tai) -> DateTime {
    tai_calendar(t.add_nanos(TT_MINUS_TAI_NS))
}

/// GPS time shown as a calendar.
pub fn gps_calendar(t: Tai) -> DateTime {
    tai_calendar(t.add_nanos(-(TAI_MINUS_GPS_S as i128) * NANOS_PER_SEC))
}

/// Nanoseconds since the GPS epoch.
pub fn gps_nanos(t: Tai) -> i128 {
    t.0 - GPS_EPOCH_TAI_S as i128 * NANOS_PER_SEC
}

/// (GPS week, seconds of week). Week number is the full count, not mod 1024.
pub fn gps_week_tow(t: Tai) -> (i64, f64) {
    let n = gps_nanos(t);
    let week_ns = 604_800 * NANOS_PER_SEC;
    let week = n.div_euclid(week_ns) as i64;
    let tow = n.rem_euclid(week_ns) as f64 / 1e9;
    (week, tow)
}

/// Julian Date in TT. f64 holds about 40 microseconds of resolution at today's JD.
pub fn jd_tt(t: Tai) -> f64 {
    J2000_JD + (t.0 - J2000_TAI_NS) as f64 / NANOS_PER_DAY
}

/// Julian Date in UTC. During a leap second this repeats the next midnight (UTC days are not uniform).
pub fn jd_utc(u: &UtcInfo) -> f64 {
    let ns = u.datetime.label_seconds() as i128 * NANOS_PER_SEC + u.datetime.nanos as i128;
    UNIX_EPOCH_JD + ns as f64 / NANOS_PER_DAY
}

pub fn mjd(jd: f64) -> f64 {
    jd - MJD_OFFSET
}

/// Unix seconds as POSIX defines them, plus a flag when the value is ambiguous (leap second).
pub fn unix_time(u: &UtcInfo) -> (i64, u32, bool) {
    (u.datetime.label_seconds(), u.datetime.nanos, u.in_leap_second)
}
