//! Named IANA zones (`America/New_York`, `Asia/Kolkata`) via the `jiff` crate,
//! which bundles the tz database so it also works on Windows.

use crate::local::{ZoneError, ZoneOffset, ZoneRules};
use jiff::{tz::TimeZone, Timestamp};

pub struct IanaZone {
    name: String,
    tz: TimeZone,
}

impl IanaZone {
    pub fn get(name: &str) -> Result<Self, ZoneError> {
        let tz = TimeZone::get(name).map_err(|_| ZoneError::Unknown(name.to_string()))?;
        Ok(Self { name: name.to_string(), tz })
    }

    /// The computer's own time zone.
    pub fn system() -> Result<Self, ZoneError> {
        let tz = TimeZone::system();
        let name = tz.iana_name().unwrap_or("local").to_string();
        Ok(Self { name, tz })
    }
}

impl ZoneRules for IanaZone {
    fn name(&self) -> &str {
        &self.name
    }

    fn offset_at(&self, unix_secs: i64) -> Result<ZoneOffset, ZoneError> {
        let ts = Timestamp::from_second(unix_secs).map_err(|e| ZoneError::Lookup(e.to_string()))?;
        let info = self.tz.to_offset_info(ts);
        Ok(ZoneOffset { seconds: info.offset().seconds(), abbrev: Some(info.abbreviation().to_string()) })
    }
}
