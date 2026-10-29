//! Local time anywhere: project an instant into the wall-clock time of a zone.
//!
//! The clock core stays on TAI/UTC. A zone only answers one question: "what is
//! your UTC offset at this Unix second?" ([`ZoneRules`]). Fixed offsets work with
//! no dependencies ([`FixedZone`]). Named IANA zones (`America/New_York`) need the
//! `tz` feature (on by default; turn it off with `default-features = false` to keep
//! the crate dependency-free).

use crate::civil::{days_from_civil, DateTime};
use crate::time::UtcInfo;
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ZoneError {
    /// Not a known zone name or offset.
    Unknown(String),
    /// Looks like an offset but is out of range or malformed.
    BadOffset(String),
    /// A named zone was requested but the `tz` feature is off.
    NeedsTzFeature(String),
    /// The zone database could not answer for this instant.
    Lookup(String),
}

impl fmt::Display for ZoneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ZoneError::Unknown(s) => write!(f, "unknown time zone or offset: {s}"),
            ZoneError::BadOffset(s) => write!(f, "bad UTC offset: {s} (use +HH:MM, -HHMM, or UTC)"),
            ZoneError::NeedsTzFeature(s) => write!(
                f,
                "{s}: named zones need the `tz` feature; use a fixed offset like +09:00 instead"
            ),
            ZoneError::Lookup(s) => write!(f, "zone lookup failed: {s}"),
        }
    }
}

impl std::error::Error for ZoneError {}

/// A zone's UTC offset at one instant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZoneOffset {
    /// Seconds east of UTC (negative = west).
    pub seconds: i32,
    /// Short label such as `EDT` or `JST`, when the zone has one.
    pub abbrev: Option<String>,
}

/// Anything that can say what the UTC offset is at a given Unix second.
pub trait ZoneRules {
    fn name(&self) -> &str;
    fn offset_at(&self, unix_secs: i64) -> Result<ZoneOffset, ZoneError>;
}

/// A constant UTC offset (no daylight saving).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixedZone {
    name: String,
    seconds: i32,
}

impl FixedZone {
    pub fn from_offset_seconds(seconds: i32) -> Result<Self, ZoneError> {
        if seconds.abs() >= 24 * 3600 {
            return Err(ZoneError::BadOffset(seconds.to_string()));
        }
        let name = if seconds == 0 { "UTC".to_string() } else { offset_string(seconds) };
        Ok(Self { name, seconds })
    }

    /// Accepts `UTC`, `Z`, `GMT`, `+HH`, `+HHMM`, `+HH:MM` (and the `-` forms).
    pub fn parse(spec: &str) -> Result<Self, ZoneError> {
        let s = spec.trim();
        if matches!(s.to_ascii_uppercase().as_str(), "UTC" | "UT" | "Z" | "GMT") {
            return Self::from_offset_seconds(0);
        }
        let (sign, rest) = match s.chars().next() {
            Some('+') => (1, &s[1..]),
            Some('-') => (-1, &s[1..]),
            _ => return Err(ZoneError::Unknown(spec.to_string())),
        };
        let bad = || ZoneError::BadOffset(spec.to_string());
        let (h, m) = if let Some((h, m)) = rest.split_once(':') {
            (h, m)
        } else if rest.len() == 4 {
            rest.split_at(2)
        } else if (1..=2).contains(&rest.len()) {
            (rest, "0")
        } else {
            return Err(bad());
        };
        if !h.chars().all(|c| c.is_ascii_digit()) || !m.chars().all(|c| c.is_ascii_digit()) || h.is_empty() || m.is_empty() {
            return Err(bad());
        }
        let h: i32 = h.parse().map_err(|_| bad())?;
        let m: i32 = m.parse().map_err(|_| bad())?;
        if h >= 24 || m >= 60 {
            return Err(bad());
        }
        Self::from_offset_seconds(sign * (h * 3600 + m * 60))
    }
}

impl ZoneRules for FixedZone {
    fn name(&self) -> &str {
        &self.name
    }
    fn offset_at(&self, _unix_secs: i64) -> Result<ZoneOffset, ZoneError> {
        Ok(ZoneOffset { seconds: self.seconds, abbrev: if self.seconds == 0 { Some("UTC".into()) } else { None } })
    }
}

/// `+05:30`, `-08:00`, or `+05:53:28` when the offset has stray seconds.
pub fn offset_string(seconds: i32) -> String {
    let sign = if seconds < 0 { '-' } else { '+' };
    let a = seconds.unsigned_abs();
    let (h, m, s) = (a / 3600, a % 3600 / 60, a % 60);
    if s == 0 {
        format!("{sign}{h:02}:{m:02}")
    } else {
        format!("{sign}{h:02}:{m:02}:{s:02}")
    }
}

/// An instant as wall-clock time in one zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalTime {
    pub zone: String,
    pub offset_seconds: i32,
    pub abbrev: Option<String>,
    pub datetime: DateTime,
    /// True during a UTC leap second (the local label then shows second 60).
    pub in_leap_second: bool,
}

impl LocalTime {
    /// Day of week, 0 = Sunday ... 6 = Saturday.
    pub fn weekday(&self) -> u32 {
        let d = &self.datetime;
        (days_from_civil(d.year, d.month, d.day) + 4).rem_euclid(7) as u32
    }

    pub fn offset_string(&self) -> String {
        offset_string(self.offset_seconds)
    }

    /// ISO 8601 with full nanoseconds and the offset, e.g. `2026-10-24T15:00:41.483000000-04:00`.
    pub fn iso(&self) -> String {
        let d = &self.datetime;
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:09}{}",
            d.year, d.month, d.day, d.hour, d.minute, d.second, d.nanos, self.offset_string()
        )
    }
}

/// Project a UTC reading into a zone.
///
/// During a positive leap second the UTC label is 23:59:60. The offset is looked
/// up at 23:59:59, and the local label shows second 60 too. That is exact for
/// every zone whose offset is a whole number of minutes (all current zones).
pub fn to_local(utc: &UtcInfo, zone: &dyn ZoneRules) -> Result<LocalTime, ZoneError> {
    let mut base = utc.datetime;
    if utc.in_leap_second {
        base.second = 59;
    }
    let unix = base.label_seconds();
    let off = zone.offset_at(unix)?;
    let mut local = DateTime::from_label_seconds(unix + off.seconds as i64, base.nanos);
    if utc.in_leap_second && local.second == 59 {
        local.second = 60;
    }
    Ok(LocalTime {
        zone: zone.name().to_string(),
        offset_seconds: off.seconds,
        abbrev: off.abbrev,
        datetime: local,
        in_leap_second: utc.in_leap_second,
    })
}

/// Turn user input into a zone: a fixed offset, `local`/`system`, `QFLTL`, or an IANA name.
pub fn resolve_zone(spec: &str) -> Result<Box<dyn ZoneRules>, ZoneError> {
    let s = spec.trim();
    if crate::qfltl::is_qfltl(s) {
        return Ok(Box::new(crate::qfltl::QfltlZone::from_env()?));
    }
    match FixedZone::parse(s) {
        Ok(f) => Ok(Box::new(f)),
        Err(e @ ZoneError::BadOffset(_)) => Err(e),
        Err(_) => resolve_named(s),
    }
}

#[cfg(feature = "tz")]
fn resolve_named(s: &str) -> Result<Box<dyn ZoneRules>, ZoneError> {
    if s.eq_ignore_ascii_case("local") || s.eq_ignore_ascii_case("system") {
        Ok(Box::new(crate::tz::IanaZone::system()?))
    } else {
        Ok(Box::new(crate::tz::IanaZone::get(s)?))
    }
}

#[cfg(not(feature = "tz"))]
fn resolve_named(s: &str) -> Result<Box<dyn ZoneRules>, ZoneError> {
    Err(ZoneError::NeedsTzFeature(s.to_string()))
}
