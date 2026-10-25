//! Independent check: compare against the hifitime crate (dev-dependency only).

use hifitime::Epoch;
use universal_clock::civil::DateTime;
use universal_clock::leap::NTP_UNIX_OFFSET;
use universal_clock::{scales, utc_to_tai, LeapTable};

fn hifi(d: &DateTime) -> Epoch {
    Epoch::from_gregorian_utc(d.year as i32, d.month as u8, d.day as u8, d.hour as u8, d.minute as u8, d.second as u8, d.nanos)
}

/// One sample every 13 days from 1972 to 2026, plus each side of every leap.
fn samples(table: &LeapTable) -> Vec<DateTime> {
    let mut v = Vec::new();
    let start = DateTime::new(1972, 1, 1, 0, 0, 0, 0).label_seconds();
    let end = DateTime::new(2026, 12, 31, 0, 0, 0, 0).label_seconds();
    let mut s = start;
    let mut k = 0i64;
    while s < end {
        v.push(DateTime::from_label_seconds(s + (k * 7919) % 86_400, 123_000_000));
        s += 13 * 86_400;
        k += 1;
    }
    for e in &table.entries()[1..] {
        v.push(DateTime::from_label_seconds(e.utc_start - 1, 0));
        v.push(DateTime::from_label_seconds(e.utc_start, 0));
    }
    v
}

/// Absolute TAI. hifitime counts TAI seconds from 1900-01-01 TAI; we count from 1970-01-01 TAI.
/// (Epoch subtraction in hifitime works in the epoch's own scale, UTC here, so it skips leap
/// seconds; absolute TAI is the fair comparison.)
#[test]
fn tai_seconds_match_hifitime() {
    let t = LeapTable::embedded();
    for d in samples(&t) {
        let ours = utc_to_tai(&d, &t).unwrap().0 as f64 / 1e9 + NTP_UNIX_OFFSET as f64;
        let theirs = hifi(&d).to_tai_seconds();
        assert!((ours - theirs).abs() < 1e-5, "{d}: ours {ours} vs hifitime {theirs}");
    }
}

#[test]
fn jd_tt_matches_hifitime() {
    let t = LeapTable::embedded();
    for d in samples(&t) {
        let ours = scales::jd_tt(utc_to_tai(&d, &t).unwrap());
        let theirs = hifi(&d).to_jde_tt_days();
        assert!((ours - theirs).abs() < 1e-8, "{d}: ours {ours} vs hifitime {theirs}");
    }
}

#[test]
fn gps_seconds_match_hifitime() {
    let t = LeapTable::embedded();
    for d in samples(&t).into_iter().filter(|d| d.year >= 1980) {
        let ours = scales::gps_nanos(utc_to_tai(&d, &t).unwrap()) as f64 / 1e9;
        let theirs = hifi(&d).to_gpst_seconds();
        assert!((ours - theirs).abs() < 1e-6, "{d}: ours {ours} vs hifitime {theirs}");
    }
}
