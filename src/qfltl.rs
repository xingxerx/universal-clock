//! The QFLTL zone: one named reference zone for QFLTL and the rest of ATRIUM.
//!
//! `QFLTL` is an alias, not a new time scale. The instant still comes from the
//! TAI timeline, and the zone only answers "what is your UTC offset at this Unix
//! second?" by forwarding to a real zone. That keeps leap seconds and daylight
//! saving exact, and lets every program say "QFLTL" and mean the same place.
//!
//! The real zone behind it is set in one place:
//! - the `QFLTL_ZONE` environment variable (an IANA name such as
//!   `America/New_York`, a fixed offset such as `+05:30`, `UTC`, or `local`), else
//! - [`DEFAULT_TARGET`].

use crate::local::{resolve_zone, ZoneError, ZoneOffset, ZoneRules};
use std::env::{self, VarError};

/// The name this zone answers to (matched case-insensitively) and reports.
pub const NAME: &str = "QFLTL";

/// Environment variable that picks the real zone behind `QFLTL`.
pub const ENV_VAR: &str = "QFLTL_ZONE";

/// The zone behind `QFLTL` when `QFLTL_ZONE` is not set. This is the one place to
/// change the default definition.
#[cfg(feature = "tz")]
pub const DEFAULT_TARGET: &str = "America/New_York";
/// Without the `tz` feature only fixed offsets exist, so the default is UTC.
#[cfg(not(feature = "tz"))]
pub const DEFAULT_TARGET: &str = "UTC";

/// True when `spec` names the QFLTL zone.
pub fn is_qfltl(spec: &str) -> bool {
    spec.trim().eq_ignore_ascii_case(NAME)
}

/// The QFLTL zone: reports its own name, forwards offsets to the real zone.
pub struct QfltlZone {
    inner: Box<dyn ZoneRules>,
}

impl QfltlZone {
    /// Build the zone from an explicit target (`Asia/Tokyo`, `+05:30`, `UTC`, ...).
    /// `QFLTL` itself is rejected so the alias cannot point at itself.
    pub fn with_target(spec: &str) -> Result<Self, ZoneError> {
        if is_qfltl(spec) {
            return Err(ZoneError::Unknown(format!("{} (the QFLTL zone cannot point at itself)", spec.trim())));
        }
        Ok(Self { inner: resolve_zone(spec)? })
    }

    /// Build the zone from `QFLTL_ZONE`, or [`DEFAULT_TARGET`] when it is unset or blank.
    pub fn from_env() -> Result<Self, ZoneError> {
        match env::var(ENV_VAR) {
            Ok(v) if v.trim().is_empty() => Self::with_target(DEFAULT_TARGET),
            Ok(v) => Self::with_target(&v).map_err(|e| ZoneError::Lookup(format!("{ENV_VAR}={}: {e}", v.trim()))),
            Err(VarError::NotPresent) => Self::with_target(DEFAULT_TARGET),
            Err(VarError::NotUnicode(_)) => Err(ZoneError::Lookup(format!("{ENV_VAR} is not valid text"))),
        }
    }

    /// Name of the real zone this forwards to, such as `America/New_York`.
    pub fn target(&self) -> &str {
        self.inner.name()
    }
}

impl ZoneRules for QfltlZone {
    fn name(&self) -> &str {
        NAME
    }

    fn offset_at(&self, unix_secs: i64) -> Result<ZoneOffset, ZoneError> {
        self.inner.offset_at(unix_secs)
    }
}
