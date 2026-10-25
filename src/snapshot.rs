//! Everything the clock shows at one instant, in one place (terminal and web use the same values).

use crate::civil::DateTime;
use crate::scales;
use crate::{tai_to_utc, unix_to_tai, LeapTable, Tai, TimeError, UtcInfo};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy)]
pub struct Snapshot {
    pub tai: Tai,
    pub utc: UtcInfo,
    pub leap_expires: i64,
    pub leap_expired: bool,
}

fn date_only(label_secs: i64) -> String {
    let d = DateTime::from_label_seconds(label_secs, 0);
    format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
}

fn json_str(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

impl Snapshot {
    /// Read the system clock and project it onto every scale.
    pub fn now(table: &LeapTable) -> Result<Self, TimeError> {
        let d = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_| TimeError::BeforeUtc)?;
        let secs = d.as_secs() as i64;
        let tai = unix_to_tai(secs, d.subsec_nanos(), table)?;
        let utc = tai_to_utc(tai, table)?;
        Ok(Self { tai, utc, leap_expires: table.expires(), leap_expired: table.is_expired(secs) })
    }

    /// Human-readable lines for the terminal.
    pub fn lines(&self) -> Vec<String> {
        let (week, tow) = scales::gps_week_tow(self.tai);
        let (unix_s, unix_ns, ambiguous) = scales::unix_time(&self.utc);
        let jd_utc = scales::jd_utc(&self.utc);
        let jd_tt = scales::jd_tt(self.tai);
        vec![
            format!("UTC   {}{}", self.utc.datetime, if self.utc.in_leap_second { "  (leap second)" } else { "" }),
            format!("TAI   {}   TAI-UTC = {} s", scales::tai_calendar(self.tai), self.utc.tai_minus_utc),
            format!("GPS   {}   week {} + {:.3} s   TAI-GPS = 19 s", scales::gps_calendar(self.tai), week, tow),
            format!("TT    {}   TT-TAI = 32.184 s", scales::tt_calendar(self.tai)),
            format!("Unix  {}.{:03}{}", unix_s, unix_ns / 1_000_000, if ambiguous { "  (ambiguous: leap second)" } else { "" }),
            format!("JD    {:.6} (UTC)   {:.6} (TT)", jd_utc, jd_tt),
            format!("MJD   {:.6} (UTC)   {:.6} (TT)", scales::mjd(jd_utc), scales::mjd(jd_tt)),
        ]
    }

    /// JSON for the web page. `extra` is appended as raw `"key": value` pairs.
    pub fn to_json(&self, extra: &[(&str, String)]) -> String {
        let (week, tow) = scales::gps_week_tow(self.tai);
        let (unix_s, unix_ns, _) = scales::unix_time(&self.utc);
        let jd_utc = scales::jd_utc(&self.utc);
        let jd_tt = scales::jd_tt(self.tai);
        let mut f: Vec<(String, String)> = vec![
            ("utc".into(), json_str(&self.utc.datetime.to_string())),
            ("tai".into(), json_str(&scales::tai_calendar(self.tai).to_string())),
            ("gps".into(), json_str(&scales::gps_calendar(self.tai).to_string())),
            ("tt".into(), json_str(&scales::tt_calendar(self.tai).to_string())),
            ("tai_minus_utc".into(), self.utc.tai_minus_utc.to_string()),
            ("gps_week".into(), week.to_string()),
            ("gps_tow".into(), format!("{tow:.3}")),
            ("unix".into(), format!("{}.{:09}", unix_s, unix_ns)),
            ("jd_utc".into(), format!("{jd_utc:.6}")),
            ("jd_tt".into(), format!("{jd_tt:.6}")),
            ("mjd_utc".into(), format!("{:.6}", scales::mjd(jd_utc))),
            ("mjd_tt".into(), format!("{:.6}", scales::mjd(jd_tt))),
            ("in_leap_second".into(), self.utc.in_leap_second.to_string()),
            ("leap_expires".into(), json_str(&date_only(self.leap_expires))),
            ("leap_expired".into(), self.leap_expired.to_string()),
        ];
        for (k, v) in extra {
            f.push((k.to_string(), v.clone()));
        }
        let body: Vec<String> = f.iter().map(|(k, v)| format!("{}:{}", json_str(k), v)).collect();
        format!("{{{}}}", body.join(","))
    }
}

pub fn json_string(s: &str) -> String {
    json_str(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_escapes() {
        assert_eq!(json_str("a\"b\\c\n"), "\"a\\\"b\\\\c\\u000a\"");
    }

    #[test]
    fn snapshot_now_works() {
        let s = Snapshot::now(&LeapTable::embedded()).unwrap();
        let j = s.to_json(&[("host", json_str("x"))]);
        assert!(j.starts_with('{') && j.ends_with('}') && j.contains("\"tai_minus_utc\":37"));
    }
}
