//! Local-time tests that need no named zones (fixed offsets, locales, stamps).

use universal_clock::{
    parse_tai_ns, stamp_json, tai_to_utc, to_local, utc_to_tai, DateTime, FixedZone, LeapTable, Locale, LocalTime, Tai,
    ZoneError, ZoneRules,
};

fn at(y: i64, mo: u32, d: u32, h: u32, mi: u32, s: u32, ns: u32) -> (Tai, universal_clock::UtcInfo) {
    let table = LeapTable::embedded();
    let t = utc_to_tai(&DateTime::new(y, mo, d, h, mi, s, ns), &table).unwrap();
    (t, tai_to_utc(t, &table).unwrap())
}

fn local(utc: &universal_clock::UtcInfo, spec: &str) -> LocalTime {
    let z = FixedZone::parse(spec).unwrap();
    to_local(utc, &z).unwrap()
}

#[test]
fn parses_offset_forms() {
    for (spec, secs) in [
        ("UTC", 0),
        ("z", 0),
        ("+09:00", 9 * 3600),
        ("+0900", 9 * 3600),
        ("+9", 9 * 3600),
        ("-08", -8 * 3600),
        ("+05:30", 5 * 3600 + 1800),
        ("+05:45", 5 * 3600 + 2700),
        ("-03:30", -(3 * 3600 + 1800)),
    ] {
        let z = FixedZone::parse(spec).unwrap();
        assert_eq!(z.offset_at(0).unwrap().seconds, secs, "{spec}");
    }
}

#[test]
fn rejects_bad_offsets() {
    for spec in ["+24:00", "+05:60", "+5:3x", "+", "-", "+123"] {
        assert!(matches!(FixedZone::parse(spec), Err(ZoneError::BadOffset(_))), "{spec}");
    }
    assert!(matches!(FixedZone::parse("Mars/Olympus"), Err(ZoneError::Unknown(_))));
}

#[test]
fn same_instant_different_walls() {
    // README example instant: Saturday 2026-10-24 19:00:41.483 UTC.
    let (_, utc) = at(2026, 10, 24, 19, 0, 41, 483_000_000);
    let tokyo = local(&utc, "+09:00");
    assert_eq!(tokyo.datetime, DateTime::new(2026, 10, 25, 4, 0, 41, 483_000_000));
    assert_eq!(tokyo.weekday(), 0, "Sunday in Tokyo");
    let kolkata = local(&utc, "+05:30");
    assert_eq!((kolkata.datetime.day, kolkata.datetime.hour, kolkata.datetime.minute), (25, 0, 30));
    let kathmandu = local(&utc, "+05:45");
    assert_eq!((kathmandu.datetime.hour, kathmandu.datetime.minute), (0, 45));
    let ny = local(&utc, "-04:00");
    assert_eq!(ny.datetime, DateTime::new(2026, 10, 24, 15, 0, 41, 483_000_000));
    assert_eq!(ny.weekday(), 6, "Saturday in New York");
    assert_eq!(ny.iso(), "2026-10-24T15:00:41.483000000-04:00");
}

#[test]
fn crosses_year_and_leap_day_boundaries() {
    let (_, utc) = at(2028, 2, 28, 20, 0, 0, 0);
    assert_eq!(local(&utc, "+09:00").datetime, DateTime::new(2028, 2, 29, 5, 0, 0, 0));
    let (_, utc) = at(2027, 1, 1, 2, 0, 0, 0);
    assert_eq!(local(&utc, "-05:00").datetime, DateTime::new(2026, 12, 31, 21, 0, 0, 0));
}

#[test]
fn leap_second_shows_as_second_60_locally() {
    // 2016-12-31 23:59:60 UTC was a real leap second.
    let (_, utc) = at(2016, 12, 31, 23, 59, 60, 0);
    assert!(utc.in_leap_second);
    let tokyo = local(&utc, "+09:00");
    assert_eq!(tokyo.datetime, DateTime::new(2017, 1, 1, 8, 59, 60, 0));
    assert!(tokyo.in_leap_second);
    let ny = local(&utc, "-05:00");
    assert_eq!(ny.datetime, DateTime::new(2016, 12, 31, 18, 59, 60, 0));
    let kolkata = local(&utc, "+05:30");
    assert_eq!(kolkata.datetime, DateTime::new(2017, 1, 1, 5, 29, 60, 0));
    // One second later it is an ordinary second again.
    let (_, after) = at(2017, 1, 1, 0, 0, 0, 0);
    assert_eq!(local(&after, "+09:00").datetime, DateTime::new(2017, 1, 1, 9, 0, 0, 0));
}

#[test]
fn locale_formats() {
    let (_, utc) = at(2026, 10, 24, 19, 0, 41, 0);
    let ny = local(&utc, "-04:00");
    assert_eq!(Locale::En.format(&ny), "Saturday, October 24, 2026, 3:00:41 PM");
    assert_eq!(Locale::Es.format(&ny), "sábado, 24 de octubre de 2026, 15:00:41");
    assert_eq!(Locale::Fr.format(&ny), "samedi 24 octobre 2026, 15:00:41");
    assert_eq!(Locale::De.format(&ny), "Samstag, 24. Oktober 2026, 15:00:41");
    assert_eq!(Locale::Pt.format(&ny), "sábado, 24 de outubro de 2026, 15:00:41");
    assert_eq!(Locale::It.format(&ny), "sabato 24 ottobre 2026, 15:00:41");
    let tokyo = local(&utc, "+09:00");
    assert_eq!(Locale::Ja.format(&tokyo), "2026年10月25日 日曜日 04:00:41");
    assert_eq!(Locale::Zh.format(&tokyo), "2026年10月25日 星期日 04:00:41");
}

#[test]
fn english_twelve_hour_edges() {
    let (_, utc) = at(2026, 10, 24, 0, 5, 0, 0);
    assert!(Locale::En.format(&local(&utc, "UTC")).ends_with("12:05:00 AM"));
    let (_, utc) = at(2026, 10, 24, 12, 5, 0, 0);
    assert!(Locale::En.format(&local(&utc, "UTC")).ends_with("12:05:00 PM"));
}

#[test]
fn locale_tags() {
    assert_eq!(Locale::parse("en-US"), Some(Locale::En));
    assert_eq!(Locale::parse("PT_br"), Some(Locale::Pt));
    assert_eq!(Locale::parse("zh-CN"), Some(Locale::Zh));
    assert_eq!(Locale::parse("xx"), None);
}

#[test]
fn stamp_round_trips_tai() {
    let table = LeapTable::embedded();
    let (tai, utc) = at(2026, 10, 24, 19, 0, 41, 483_000_000);
    let locals = [local(&utc, "+09:00"), local(&utc, "-04:00")];
    let json = stamp_json(tai, &table, &locals).unwrap();
    assert_eq!(parse_tai_ns(&json), Some(tai));
    assert!(json.contains("\"v\":1"));
    assert!(json.contains("\"offset\":\"+09:00\""));
    assert!(json.contains("2026-10-25T04:00:41.483000000+09:00"));
    assert!(json.starts_with('{') && json.ends_with('}'));
}

#[test]
fn stamp_parse_rejects_garbage() {
    assert_eq!(parse_tai_ns("{}"), None);
    assert_eq!(parse_tai_ns("{\"tai_ns\":\"12x\"}"), None);
    assert_eq!(parse_tai_ns("{\"tai_ns\":\"\"}"), None);
    assert_eq!(parse_tai_ns("{\"tai_ns\":\"-5\"}"), Some(Tai(-5)));
}
