//! Leap-second table: when TAI-UTC changed.
//!
//! The table is the single point of failure of the whole clock, so it has an
//! expiry date and the clock warns loudly once that date has passed.

use crate::civil::days_from_civil;
use std::fmt;

/// Seconds between the NTP (Network Time Protocol) epoch 1900-01-01 and the Unix epoch 1970-01-01.
pub const NTP_UNIX_OFFSET: i64 = 2_208_988_800;

/// From `utc_start` (UTC label seconds since 1970, always a midnight) onward, TAI-UTC = `tai_minus_utc`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeapEntry {
    pub utc_start: i64,
    pub tai_minus_utc: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeapError {
    Empty,
    NotMidnight(i64),
    NotSorted(i64),
    BadStep { utc_start: i64, step: i64 },
    MissingExpiry,
    Parse(String),
}

impl fmt::Display for LeapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LeapError::Empty => write!(f, "leap table has no entries"),
            LeapError::NotMidnight(u) => write!(f, "entry at {u} is not at 00:00:00 UTC"),
            LeapError::NotSorted(u) => write!(f, "entry at {u} is out of order"),
            LeapError::BadStep { utc_start, step } => write!(f, "entry at {utc_start} changes TAI-UTC by {step} s (must be +1 or -1)"),
            LeapError::MissingExpiry => write!(f, "no '#@' expiry line found"),
            LeapError::Parse(line) => write!(f, "cannot parse line: {line}"),
        }
    }
}

impl std::error::Error for LeapError {}

/// (year, month, TAI-UTC from the 1st of that month). Source: IERS (International Earth
/// Rotation and Reference Systems Service) Bulletin C history; last change 2017-01-01.
const EMBEDDED: [(i64, u32, i64); 28] = [
    (1972, 1, 10), (1972, 7, 11), (1973, 1, 12), (1974, 1, 13), (1975, 1, 14),
    (1976, 1, 15), (1977, 1, 16), (1978, 1, 17), (1979, 1, 18), (1980, 1, 19),
    (1981, 7, 20), (1982, 7, 21), (1983, 7, 22), (1985, 7, 23), (1988, 1, 24),
    (1990, 1, 25), (1991, 1, 26), (1992, 7, 27), (1993, 7, 28), (1994, 7, 29),
    (1996, 1, 30), (1997, 7, 31), (1999, 1, 32), (2006, 1, 33), (2009, 1, 34),
    (2012, 7, 35), (2015, 7, 36), (2017, 1, 37),
];

/// Bulletin C 72 (6 July 2026): no leap second at the end of December 2026.
/// IANA's leap-seconds.list built from it expires 2027-06-28.
const EMBEDDED_EXPIRES: (i64, u32, u32) = (2027, 6, 28);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeapTable {
    entries: Vec<LeapEntry>,
    expires: i64,
}

impl LeapTable {
    /// The table compiled into the binary.
    pub fn embedded() -> Self {
        let entries = EMBEDDED
            .iter()
            .map(|&(y, m, d)| LeapEntry { utc_start: days_from_civil(y, m, 1) * 86_400, tai_minus_utc: d })
            .collect();
        let (y, m, d) = EMBEDDED_EXPIRES;
        Self::from_entries(entries, days_from_civil(y, m, d) * 86_400).expect("embedded table is valid")
    }

    /// Build and validate a table. Steps must be exactly +1 s (positive leap) or -1 s (negative leap).
    pub fn from_entries(entries: Vec<LeapEntry>, expires: i64) -> Result<Self, LeapError> {
        if entries.is_empty() {
            return Err(LeapError::Empty);
        }
        for (i, e) in entries.iter().enumerate() {
            if e.utc_start.rem_euclid(86_400) != 0 {
                return Err(LeapError::NotMidnight(e.utc_start));
            }
            if i > 0 {
                let prev = entries[i - 1];
                if e.utc_start <= prev.utc_start {
                    return Err(LeapError::NotSorted(e.utc_start));
                }
                let step = e.tai_minus_utc - prev.tai_minus_utc;
                if step != 1 && step != -1 {
                    return Err(LeapError::BadStep { utc_start: e.utc_start, step });
                }
            }
        }
        Ok(Self { entries, expires })
    }

    /// Parse the IANA/IERS `leap-seconds.list` format.
    pub fn parse_leap_seconds_list(text: &str) -> Result<Self, LeapError> {
        let mut entries = Vec::new();
        let mut expires = None;
        for raw in text.lines() {
            let line = raw.trim();
            if let Some(rest) = line.strip_prefix("#@") {
                let ntp: i64 = rest.trim().parse().map_err(|_| LeapError::Parse(raw.to_string()))?;
                expires = Some(ntp - NTP_UNIX_OFFSET);
                continue;
            }
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let data = line.split('#').next().unwrap_or("");
            let mut it = data.split_whitespace();
            let (Some(a), Some(b)) = (it.next(), it.next()) else {
                return Err(LeapError::Parse(raw.to_string()));
            };
            let ntp: i64 = a.parse().map_err(|_| LeapError::Parse(raw.to_string()))?;
            let off: i64 = b.parse().map_err(|_| LeapError::Parse(raw.to_string()))?;
            entries.push(LeapEntry { utc_start: ntp - NTP_UNIX_OFFSET, tai_minus_utc: off });
        }
        Self::from_entries(entries, expires.ok_or(LeapError::MissingExpiry)?)
    }

    pub fn entries(&self) -> &[LeapEntry] {
        &self.entries
    }

    /// Expiry as UTC label seconds since 1970.
    pub fn expires(&self) -> i64 {
        self.expires
    }

    pub fn is_expired(&self, now_unix: i64) -> bool {
        now_unix >= self.expires
    }

    /// Index of the entry in effect at UTC label second `u`.
    pub fn index_for_utc(&self, u: i64) -> Option<usize> {
        self.entries.iter().rposition(|e| e.utc_start <= u)
    }

    /// Index of the entry in effect at TAI second `s` (TAI seconds since 1970-01-01 00:00:00 TAI).
    pub fn index_for_tai(&self, s: i64) -> Option<usize> {
        self.entries.iter().rposition(|e| e.utc_start + e.tai_minus_utc <= s)
    }

    /// A copy with one extra leap appended (for simulation and tests).
    pub fn with_leap(&self, utc_start: i64, step: i64, expires: i64) -> Result<Self, LeapError> {
        let last = *self.entries.last().ok_or(LeapError::Empty)?;
        let mut entries = self.entries.clone();
        entries.push(LeapEntry { utc_start, tai_minus_utc: last.tai_minus_utc + step });
        Self::from_entries(entries, expires)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_is_valid_and_current() {
        let t = LeapTable::embedded();
        assert_eq!(t.entries().len(), 28);
        assert_eq!(t.entries().last().unwrap().tai_minus_utc, 37);
    }

    #[test]
    fn parses_list_format() {
        let text = "\
#	Comment line
#@	3991593600
2272060800	10	# 1 Jan 1972
2287785600	11	# 1 Jul 1972
";
        let t = LeapTable::parse_leap_seconds_list(text).unwrap();
        assert_eq!(t.entries()[0], LeapEntry { utc_start: 63_072_000, tai_minus_utc: 10 });
        assert_eq!(t.entries()[1].tai_minus_utc, 11);
        assert_eq!(t.expires(), 3_991_593_600 - NTP_UNIX_OFFSET);
    }

    #[test]
    fn rejects_two_second_jump() {
        let e = vec![
            LeapEntry { utc_start: 0, tai_minus_utc: 10 },
            LeapEntry { utc_start: 86_400, tai_minus_utc: 12 },
        ];
        assert!(matches!(LeapTable::from_entries(e, 0), Err(LeapError::BadStep { .. })));
    }

    #[test]
    fn missing_expiry_is_an_error() {
        let text = "2272060800	10	# 1 Jan 1972\n";
        assert_eq!(LeapTable::parse_leap_seconds_list(text), Err(LeapError::MissingExpiry));
    }
}
