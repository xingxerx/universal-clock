//! Fixed reference values from the standards, plus round-trip and leap-second checks.

use universal_clock::civil::{days_from_civil, DateTime};
use universal_clock::scales::{self, J2000_JD, UNIX_EPOCH_JD};
use universal_clock::{tai_to_utc, utc_to_tai, LeapTable, Tai, TimeError, UtcInfo, NANOS_PER_SEC};

fn dt(y: i64, mo: u32, d: u32, h: u32, mi: u32, s: u32, ns: u32) -> DateTime {
    DateTime::new(y, mo, d, h, mi, s, ns)
}

fn tai(table: &LeapTable, d: DateTime) -> Tai {
    utc_to_tai(&d, table).unwrap()
}

fn midnight(y: i64, m: u32, d: u32) -> i64 {
    days_from_civil(y, m, d) * 86_400
}

#[test]
fn unix_epoch_is_jd_2440587_5() {
    let u = UtcInfo { datetime: dt(1970, 1, 1, 0, 0, 0, 0), tai_minus_utc: 0, in_leap_second: false };
    assert_eq!(scales::jd_utc(&u), UNIX_EPOCH_JD);
}

#[test]
fn j2000_is_jd_2451545_tt() {
    let t = LeapTable::embedded();
    // 2000-01-01 12:00:00 TT = 11:59:27.816 TAI = 11:58:55.816 UTC
    let j2000 = tai(&t, dt(2000, 1, 1, 11, 58, 55, 816_000_000));
    assert_eq!(scales::jd_tt(j2000), J2000_JD);
    assert_eq!(scales::tt_calendar(j2000), dt(2000, 1, 1, 12, 0, 0, 0));
    assert_eq!(scales::tai_calendar(j2000), dt(2000, 1, 1, 11, 59, 27, 816_000_000));
}

#[test]
fn gps_epoch_is_week_zero() {
    let t = LeapTable::embedded();
    let g = tai(&t, dt(1980, 1, 6, 0, 0, 0, 0));
    assert_eq!(scales::gps_nanos(g), 0);
    assert_eq!(scales::gps_week_tow(g), (0, 0.0));
    assert_eq!(scales::gps_calendar(g), dt(1980, 1, 6, 0, 0, 0, 0));
}

#[test]
fn tai_minus_utc_is_37_today() {
    let t = LeapTable::embedded();
    let d = dt(2026, 10, 24, 12, 0, 0, 0);
    let x = tai(&t, d);
    assert_eq!(x.seconds_floor() - d.label_seconds(), 37);
    assert_eq!(tai_to_utc(x, &t).unwrap().tai_minus_utc, 37);
}

#[test]
fn leap_second_2016_exists_and_counts() {
    let t = LeapTable::embedded();
    let a = tai(&t, dt(2016, 12, 31, 23, 59, 59, 0));
    let leap = tai(&t, dt(2016, 12, 31, 23, 59, 60, 0));
    let b = tai(&t, dt(2017, 1, 1, 0, 0, 0, 0));
    assert_eq!(leap.since(a), NANOS_PER_SEC);
    assert_eq!(b.since(a), 2 * NANOS_PER_SEC, "2 real seconds; Unix time would say 1");
    let u = tai_to_utc(leap.add_nanos(500_000_000), &t).unwrap();
    assert!(u.in_leap_second);
    assert_eq!(u.datetime, dt(2016, 12, 31, 23, 59, 60, 500_000_000));
    assert_eq!(tai_to_utc(b, &t).unwrap().tai_minus_utc, 37);
}

#[test]
fn second_60_only_on_leap_days() {
    let t = LeapTable::embedded();
    assert_eq!(utc_to_tai(&dt(2016, 12, 30, 23, 59, 60, 0), &t), Err(TimeError::NotALeapSecond));
    assert_eq!(utc_to_tai(&dt(2016, 12, 31, 12, 0, 60, 0), &t), Err(TimeError::NotALeapSecond));
    assert_eq!(utc_to_tai(&dt(2026, 12, 31, 23, 59, 60, 0), &t), Err(TimeError::NotALeapSecond));
    assert!(utc_to_tai(&dt(2015, 6, 30, 23, 59, 60, 0), &t).is_ok());
}

#[test]
fn invalid_and_pre_1972_rejected() {
    let t = LeapTable::embedded();
    assert_eq!(utc_to_tai(&dt(2026, 2, 29, 0, 0, 0, 0), &t), Err(TimeError::InvalidDate));
    assert_eq!(utc_to_tai(&dt(1971, 12, 31, 23, 59, 59, 0), &t), Err(TimeError::BeforeUtc));
    assert!(utc_to_tai(&dt(1972, 1, 1, 0, 0, 0, 0), &t).is_ok());
}

/// Walk across a boundary in quarter seconds: labels strictly increase and every step round-trips.
fn walk(table: &LeapTable, center_tai_s: i64) {
    let start = Tai::from_seconds_nanos(center_tai_s - 3, 0);
    let mut prev: Option<DateTime> = None;
    for k in 0..24 {
        let x = start.add_nanos(k * 250_000_000);
        let u = tai_to_utc(x, table).unwrap();
        assert_eq!(utc_to_tai(&u.datetime, table).unwrap(), x, "round trip failed at {}", u.datetime);
        if let Some(p) = prev {
            assert!(u.datetime > p, "UTC went backwards: {} then {}", p, u.datetime);
        }
        prev = Some(u.datetime);
    }
}

#[test]
fn round_trip_across_every_leap() {
    let t = LeapTable::embedded();
    for e in &t.entries()[1..] {
        walk(&t, e.utc_start + e.tai_minus_utc);
    }
}

#[test]
fn round_trip_random_instants() {
    let t = LeapTable::embedded();
    let lo = (midnight(1972, 1, 1) + 10) as i128 * NANOS_PER_SEC;
    let hi = midnight(2030, 1, 1) as i128 * NANOS_PER_SEC;
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    for _ in 0..200_000 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let t_ns = lo + (x as i128).rem_euclid(hi - lo);
        let p = Tai(t_ns);
        let u = tai_to_utc(p, &t).unwrap();
        assert_eq!(utc_to_tai(&u.datetime, &t).unwrap(), p);
    }
}

#[test]
fn negative_leap_second_simulation() {
    // Hypothetical: one second removed at the end of 2029-06-30.
    let base = LeapTable::embedded();
    let at = midnight(2029, 7, 1);
    let t = base.with_leap(at, -1, midnight(2030, 1, 1)).unwrap();
    assert_eq!(utc_to_tai(&dt(2029, 6, 30, 23, 59, 59, 0), &t), Err(TimeError::NonexistentTime));
    let a = tai(&t, dt(2029, 6, 30, 23, 59, 58, 0));
    let b = tai(&t, dt(2029, 7, 1, 0, 0, 0, 0));
    assert_eq!(b.since(a), NANOS_PER_SEC, "23:59:58 is followed directly by 00:00:00");
    assert_eq!(tai_to_utc(b, &t).unwrap().tai_minus_utc, 36);
    walk(&t, at + 36);
}

#[test]
fn future_positive_leap_simulation() {
    let base = LeapTable::embedded();
    let at = midnight(2028, 1, 1);
    let t = base.with_leap(at, 1, midnight(2029, 1, 1)).unwrap();
    let leap = tai(&t, dt(2027, 12, 31, 23, 59, 60, 0));
    assert!(tai_to_utc(leap, &t).unwrap().in_leap_second);
    walk(&t, at + 38);
}

#[test]
fn stale_table_is_detected() {
    let t = LeapTable::embedded();
    assert!(!t.is_expired(midnight(2026, 10, 24)));
    assert!(t.is_expired(midnight(2027, 6, 28)));
}

#[test]
fn gps_and_tt_offsets_are_constant() {
    let t = LeapTable::embedded();
    for d in [dt(1985, 3, 1, 0, 0, 0, 0), dt(2026, 10, 24, 6, 0, 0, 0)] {
        let x = tai(&t, d);
        let tai_s = scales::tai_calendar(x).label_seconds();
        assert_eq!(tai_s - scales::gps_calendar(x).label_seconds(), 19);
        let tt = scales::tt_calendar(x);
        assert_eq!(tt.label_seconds() - tai_s, 32);
        assert_eq!(tt.nanos, 184_000_000);
    }
}
