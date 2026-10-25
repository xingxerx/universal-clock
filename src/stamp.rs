//! The shared timestamp contract for other projects (the standalone translator
//! reads this). The one authoritative field is `tai_ns`: nanoseconds since
//! 1970-01-01 00:00:00 TAI, as a decimal *string* (it does not fit in a JSON
//! double). Everything else is a readable projection of it.

use crate::local::{LocalTime, offset_string};
use crate::snapshot::json_string;
use crate::time::{tai_to_utc, Tai, TimeError};
use crate::LeapTable;

/// Version of the stamp layout. Bump when fields change meaning.
pub const STAMP_VERSION: u32 = 1;

pub fn stamp_json(tai: Tai, table: &LeapTable, locals: &[LocalTime]) -> Result<String, TimeError> {
    let utc = tai_to_utc(tai, table)?;
    let zones: Vec<String> = locals
        .iter()
        .map(|l| {
            format!(
                "{{\"zone\":{},\"offset\":{},\"abbrev\":{},\"time\":{}}}",
                json_string(&l.zone),
                json_string(&offset_string(l.offset_seconds)),
                l.abbrev.as_deref().map(json_string).unwrap_or_else(|| "null".into()),
                json_string(&l.iso()),
            )
        })
        .collect();
    Ok(format!(
        "{{\"v\":{},\"tai_ns\":{},\"utc\":{},\"tai_minus_utc\":{},\"in_leap_second\":{},\"local\":[{}]}}",
        STAMP_VERSION,
        json_string(&tai.0.to_string()),
        json_string(&utc.datetime.to_string()),
        utc.tai_minus_utc,
        utc.in_leap_second,
        zones.join(",")
    ))
}

/// Read `tai_ns` back out of a stamp. Returns `None` if it is missing or malformed.
pub fn parse_tai_ns(stamp: &str) -> Option<Tai> {
    let key = "\"tai_ns\":\"";
    let start = stamp.find(key)? + key.len();
    let rest = &stamp[start..];
    let end = rest.find('"')?;
    let digits = &rest[..end];
    let body = digits.strip_prefix('-').unwrap_or(digits);
    if body.is_empty() || !body.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<i128>().ok().map(Tai)
}
