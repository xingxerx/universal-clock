//! `QFLTL_ZONE` handling. It changes the process environment, so it lives in its
//! own test binary with a single test (no other test can race it).

use universal_clock::resolve_zone;

#[test]
fn qfltl_zone_follows_the_environment_variable() {
    std::env::set_var("QFLTL_ZONE", "+09:00");
    let z = resolve_zone("QFLTL").unwrap();
    assert_eq!(z.name(), "QFLTL");
    assert_eq!(z.offset_at(0).unwrap().seconds, 9 * 3600);

    std::env::set_var("QFLTL_ZONE", "+99:99");
    assert!(resolve_zone("qfltl").is_err(), "a bad QFLTL_ZONE must fail, not fall back");

    std::env::set_var("QFLTL_ZONE", "QFLTL");
    assert!(resolve_zone("QFLTL").is_err(), "QFLTL_ZONE must not point back at QFLTL");

    std::env::set_var("QFLTL_ZONE", "   ");
    assert!(resolve_zone("QFLTL").is_ok(), "a blank value falls back to the default");

    std::env::remove_var("QFLTL_ZONE");
    assert_eq!(resolve_zone("QFLTL").unwrap().name(), "QFLTL");
}
