//! The QFLTL zone forwards to a real zone and keeps its own name.
//! (Reads no environment variables; see `qfltl_env.rs` for that.)

use universal_clock::qfltl::{is_qfltl, DEFAULT_TARGET, NAME};
use universal_clock::{QfltlZone, ZoneError, ZoneRules};

#[test]
fn matches_the_name_loosely() {
    assert!(is_qfltl("QFLTL"));
    assert!(is_qfltl("  qfltl "));
    assert!(!is_qfltl("QFLTL2"));
    assert!(!is_qfltl("UTC"));
}

#[test]
fn fixed_target_forwards_offset_and_keeps_name() {
    let z = QfltlZone::with_target("+05:30").unwrap();
    assert_eq!(z.name(), NAME);
    assert_eq!(z.target(), "+05:30");
    assert_eq!(z.offset_at(0).unwrap().seconds, 5 * 3600 + 1800);
}

#[test]
fn cannot_point_at_itself() {
    assert!(matches!(QfltlZone::with_target("qfltl"), Err(ZoneError::Unknown(_))));
}

#[test]
fn rejects_bad_targets() {
    assert!(QfltlZone::with_target("+25:00").is_err());
    assert!(QfltlZone::with_target("Not/AZone").is_err());
}

#[test]
fn default_target_resolves() {
    let z = QfltlZone::with_target(DEFAULT_TARGET).unwrap();
    assert_eq!(z.name(), NAME);
    assert_eq!(z.target(), DEFAULT_TARGET);
}

#[cfg(feature = "tz")]
#[test]
fn default_target_follows_daylight_saving() {
    // 1_784_000_000 is mid-July 2026 and 1_800_000_000 is mid-January 2027.
    let z = QfltlZone::with_target("America/New_York").unwrap();
    let summer = z.offset_at(1_784_000_000).unwrap();
    let winter = z.offset_at(1_800_000_000).unwrap();
    assert_eq!((summer.seconds, summer.abbrev.as_deref()), (-4 * 3600, Some("EDT")));
    assert_eq!((winter.seconds, winter.abbrev.as_deref()), (-5 * 3600, Some("EST")));
}
