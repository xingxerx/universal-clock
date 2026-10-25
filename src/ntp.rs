//! Minimal SNTP (Simple Network Time Protocol) client: measures how far the
//! system clock is from a time server. Standard library only.

use crate::leap::NTP_UNIX_OFFSET;
use std::io;
use std::net::UdpSocket;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy)]
pub struct NtpSample {
    /// Positive = the system clock is behind the server.
    pub offset_s: f64,
    /// Network round trip excluding server processing time.
    pub delay_s: f64,
    pub stratum: u8,
    /// 0 = no warning, 1 = leap second +1 pending, 2 = -1 pending, 3 = server unsynchronized.
    pub leap_indicator: u8,
}

impl NtpSample {
    /// Honest error bound: with an asymmetric path the offset can be wrong by up to half the round trip.
    pub fn max_error_s(&self) -> f64 {
        self.delay_s / 2.0
    }
}

pub(crate) fn unix_now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

pub(crate) fn to_ntp_bytes(unix: f64) -> [u8; 8] {
    let secs = unix.floor();
    let frac = ((unix - secs) * 4_294_967_296.0) as u32;
    let s = (secs as i64 + NTP_UNIX_OFFSET) as u32;
    let mut b = [0u8; 8];
    b[..4].copy_from_slice(&s.to_be_bytes());
    b[4..].copy_from_slice(&frac.to_be_bytes());
    b
}

fn from_ntp_bytes(b: &[u8]) -> f64 {
    let s = u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as f64;
    let f = u32::from_be_bytes([b[4], b[5], b[6], b[7]]) as f64 / 4_294_967_296.0;
    s + f - NTP_UNIX_OFFSET as f64
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}

/// Query one server, e.g. "time.nist.gov" (port 123 added if missing).
pub fn query(server: &str, timeout: Duration) -> io::Result<NtpSample> {
    let addr = if server.contains(':') { server.to_string() } else { format!("{server}:123") };
    let sock = UdpSocket::bind("0.0.0.0:0")?;
    sock.set_read_timeout(Some(timeout))?;
    sock.connect(&addr)?;

    let mut req = [0u8; 48];
    req[0] = 0b00_100_011; // LI 0, version 4, mode 3 (client)
    let t0 = unix_now();
    let t0_bytes = to_ntp_bytes(t0);
    req[40..48].copy_from_slice(&t0_bytes);
    sock.send(&req)?;

    let mut buf = [0u8; 48];
    let n = sock.recv(&mut buf)?;
    let t3 = unix_now();
    if n < 48 {
        return Err(bad("short NTP reply"));
    }
    // The server must echo our transmit timestamp; anything else is stale or spoofed.
    if buf[24..32] != t0_bytes {
        return Err(bad("reply does not match request (origin timestamp mismatch)"));
    }
    let mode = buf[0] & 0b111;
    let stratum = buf[1];
    if mode != 4 {
        return Err(bad("reply is not in server mode"));
    }
    if stratum == 0 {
        return Err(bad("server sent a kiss-o'-death (rate limited or refused)"));
    }
    let t1 = from_ntp_bytes(&buf[32..40]);
    let t2 = from_ntp_bytes(&buf[40..48]);
    Ok(NtpSample {
        offset_s: ((t1 - t0) + (t2 - t3)) / 2.0,
        delay_s: (t3 - t0) - (t2 - t1),
        stratum,
        leap_indicator: buf[0] >> 6,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamp_round_trip() {
        let t = 1_793_000_000.25;
        assert!((from_ntp_bytes(&to_ntp_bytes(t)) - t).abs() < 1e-6);
    }
}
