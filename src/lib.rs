//! Universal clock core.
//!
//! Every instant is stored once, as nanoseconds on the TAI (International
//! Atomic Time) timeline. Every other scale is a projection of that number.
//! Nothing converts directly between two non-TAI scales.

pub mod civil;
pub mod leap;
pub mod locale;
pub mod local;
pub mod ntp;
pub mod qfltl;
pub mod scales;
pub mod serve;
pub mod snapshot;
pub mod stamp;
pub mod stamper;
pub mod time;
#[cfg(feature = "tz")]
pub mod tz;

pub use civil::DateTime;
pub use leap::{LeapEntry, LeapError, LeapTable};
pub use time::{tai_to_utc, unix_to_tai, utc_to_tai, Tai, TimeError, UtcInfo, NANOS_PER_SEC};
pub use snapshot::Snapshot;
pub use local::{offset_string, resolve_zone, to_local, FixedZone, LocalTime, ZoneError, ZoneOffset, ZoneRules};
pub use locale::Locale;
pub use qfltl::QfltlZone;
pub use stamp::{parse_tai_ns, stamp_json, STAMP_VERSION};
pub use stamper::{SharedStamper, Stamper};
