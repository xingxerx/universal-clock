//! Named-zone tests, plus an oracle check against jiff over 1972-2037.
#![cfg(feature = "tz")]

use jiff::Timestamp;
use universal_clock::{resolve_zone, tai_to_utc, to_local, unix_to_tai, DateTime, LeapTable, ZoneError};

fn local_at(zone: &str, y: i64, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> universal_clock::LocalTime {
    let table = LeapTable::embedded();
    let t = universal_clock::utc_to_tai(&DateTime::new(y, mo, d, h, mi, s, 0), &table).unwrap();
    let utc = tai_to_utc(t, &table).unwrap();
    to_local(&utc, resolve_zone(zone).unwrap().as_ref()).unwrap()
}

#[test]
fn known_zones_on_the_readme_instant() {
    // Saturday 2026-10-24 19:00:41 UTC.
    let ny = local_at("America/New_York", 2026, 10, 24, 19, 0, 41);
    assert_eq!((ny.offset_seconds, ny.abbrev.as_deref()), (-4 * 3600, Some("EDT")));
    assert_eq!(ny.datetime, DateTime::new(2026, 10, 24, 15, 0, 41, 0));

    let tokyo = local_at("Asia/Tokyo", 2026, 10, 24, 19, 0, 41);
    assert_eq!((tokyo.offset_seconds, tokyo.abbrev.as_deref()), (9 * 3600, Some("JST")));
    assert_eq!(tokyo.datetime, DateTime::new(2026, 10, 25, 4, 0, 41, 0));

    let kolkata = local_at("Asia/Kolkata", 2026, 10, 24, 19, 0, 41);
    assert_eq!(kolkata.offset_seconds, 5 * 3600 + 1800);

    let kathmandu = local_at("Asia/Kathmandu", 2026, 10, 24, 19, 0, 41);
    assert_eq!(kathmandu.offset_seconds, 5 * 3600 + 2700);

    // Southern hemisphere is already on summer time (DST began 2026-10-04).
    let sydney = local_at("Australia/Sydney", 2026, 10, 24, 19, 0, 41);
    assert_eq!(sydney.offset_seconds, 11 * 3600);
    assert_eq!(sydney.datetime, DateTime::new(2026, 10, 25, 6, 0, 41, 0));

    let london = local_at("Europe/London", 2026, 10, 24, 19, 0, 41);
    assert_eq!(london.offset_seconds, 3600, "BST until 2026-10-25");
}

#[test]
fn new_york_falls_back_on_2026_11_01() {
    let before = local_at("America/New_York", 2026, 11, 1, 5, 59, 59);
    assert_eq!((before.offset_seconds, before.datetime.hour), (-4 * 3600, 1));
    let after = local_at("America/New_York", 2026, 11, 1, 6, 0, 0);
    assert_eq!((after.offset_seconds, after.datetime.hour), (-5 * 3600, 1), "01:00 happens twice");
}

#[test]
fn leap_second_in_a_named_zone() {
    let tokyo = local_at("Asia/Tokyo", 2016, 12, 31, 23, 59, 60);
    assert_eq!(tokyo.datetime, DateTime::new(2017, 1, 1, 8, 59, 60, 0));
    let ny = local_at("America/New_York", 2016, 12, 31, 23, 59, 60);
    assert_eq!(ny.datetime, DateTime::new(2016, 12, 31, 18, 59, 60, 0));
}

#[test]
fn unknown_names_error() {
    assert!(matches!(resolve_zone("Mars/Olympus_Mons"), Err(ZoneError::Unknown(_))));
    assert!(matches!(resolve_zone("+25:00"), Err(ZoneError::BadOffset(_))));
}

#[test]
fn system_zone_resolves() {
    assert!(resolve_zone("local").is_ok());
}

/// Our calendar math must agree with jiff for every sampled second.
#[test]
fn oracle_matches_jiff_1972_to_2037() {
    let table = LeapTable::embedded();
    let zones = [
        "UTC", "America/New_York", "America/Los_Angeles", "Europe/London", "Europe/Berlin", "Asia/Tokyo",
        "Asia/Kolkata", "Asia/Kathmandu", "Australia/Sydney", "Pacific/Auckland", "America/St_Johns",
    ];
    let (lo, hi) = (63_072_000_i64, 2_145_916_800_i64); // 1972-01-01 .. 2038-01-01
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut checked = 0;
    for name in zones {
        let rules = resolve_zone(name).unwrap();
        let tz = jiff::tz::TimeZone::get(name).unwrap();
        for _ in 0..4000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let unix = lo + (x % (hi - lo) as u64) as i64;
            let tai = unix_to_tai(unix, 0, &table).unwrap();
            let utc = tai_to_utc(tai, &table).unwrap();
            if utc.in_leap_second {
                continue;
            }
            let ours = to_local(&utc, rules.as_ref()).unwrap().datetime;
            let theirs = Timestamp::from_second(unix).unwrap().to_zoned(tz.clone()).datetime();
            let got = (ours.year, ours.month, ours.day, ours.hour, ours.minute, ours.second);
            let want = (
                theirs.year() as i64,
                theirs.month() as u32,
                theirs.day() as u32,
                theirs.hour() as u32,
                theirs.minute() as u32,
                theirs.second() as u32,
            );
            assert_eq!(got, want, "{name} at unix {unix}");
            checked += 1;
        }
    }
    assert_eq!(checked, zones.len() * 4000);
}
