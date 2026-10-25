//! `serve`: share this clock with your other devices over Tailscale.
//!
//! * NTP (Network Time Protocol) responder on UDP, so `universal-clock ntp` on another
//!   machine can compare clocks against this one.
//! * Small web page plus `/now.json`, so a phone can view the clock and see its own drift.
//!
//! Binds to the Tailscale address only, never 0.0.0.0, so nothing is exposed on the LAN or internet.

use crate::ntp::{self, to_ntp_bytes, unix_now, NtpSample};
use crate::snapshot::{json_string, Snapshot};
use crate::LeapTable;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const DEFAULT_NTP_PORT: u16 = 12300;
pub const DEFAULT_HTTP_PORT: u16 = 8787;
/// Reference server the PC checks itself against, every `CHECK_EVERY`.
pub const REFERENCE: &str = "time.nist.gov";
const CHECK_EVERY: Duration = Duration::from_secs(300);

/// True for the Tailscale CGNAT (carrier-grade NAT) range 100.64.0.0/10.
pub fn is_tailscale(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            o[0] == 100 && (64..=127).contains(&o[1])
        }
        IpAddr::V6(_) => false,
    }
}

/// This machine's Tailscale IPv4 address. A UDP "connect" sends no packets; it only asks the
/// OS which local address would route to Tailscale's service address 100.100.100.100.
pub fn tailscale_ip() -> Option<IpAddr> {
    let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    s.connect("100.100.100.100:53").ok()?;
    let ip = s.local_addr().ok()?.ip();
    is_tailscale(ip).then_some(ip)
}

/// Last self-check of this PC against the reference server.
#[derive(Debug, Clone, Copy)]
pub struct SelfCheck {
    pub sample: NtpSample,
    pub at: Instant,
}

pub type Shared = Arc<Mutex<Option<SelfCheck>>>;

/// Build one NTP server reply for a client request. Returns None for anything that is not a client request.
pub fn ntp_reply(req: &[u8], t_recv: f64, t_send: f64) -> Option<[u8; 48]> {
    if req.len() < 48 || req[0] & 0b111 != 3 {
        return None;
    }
    let vn = ((req[0] >> 3) & 0b111).clamp(1, 4);
    let mut r = [0u8; 48];
    r[0] = (vn << 3) | 4; // LI 0, client's version, mode 4 (server)
    r[1] = 15; // lowest valid stratum: this PC is not a reference clock
    r[2] = req[2]; // echo poll interval
    r[3] = (-20i8) as u8; // precision about 1 microsecond
    r[12..16].copy_from_slice(b"UCLK");
    r[16..24].copy_from_slice(&to_ntp_bytes(t_recv)); // reference time
    r[24..32].copy_from_slice(&req[40..48]); // originate = client's transmit
    r[32..40].copy_from_slice(&to_ntp_bytes(t_recv));
    r[40..48].copy_from_slice(&to_ntp_bytes(t_send));
    Some(r)
}

pub fn run_ntp(sock: UdpSocket) {
    let mut buf = [0u8; 512];
    loop {
        let (n, peer) = match sock.recv_from(&mut buf) {
            Ok(x) => x,
            Err(_) => continue,
        };
        let t_recv = unix_now();
        if let Some(r) = ntp_reply(&buf[..n], t_recv, unix_now()) {
            let _ = sock.send_to(&r, peer);
        }
    }
}

/// Check this PC against the reference server forever, storing the latest result.
pub fn run_self_check(shared: Shared) {
    loop {
        if let Ok(s) = ntp::query(REFERENCE, Duration::from_secs(3)) {
            if let Ok(mut g) = shared.lock() {
                *g = Some(SelfCheck { sample: s, at: Instant::now() });
            }
        }
        thread::sleep(CHECK_EVERY);
    }
}

/// No inline code, no third-party anything, no framing, no referrer leaks.
const SECURITY_HEADERS: &str = "Content-Security-Policy: default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nCross-Origin-Resource-Policy: same-origin\r\nCross-Origin-Opener-Policy: same-origin\r\nPermissions-Policy: camera=(), microphone=(), geolocation=()\r\n";

/// Maximum connections handled at once; extra connections are dropped.
pub const MAX_CONNECTIONS: usize = 32;

/// Allowed `Host` header values (DNS rebinding defense): the Tailscale IP, the machine
/// name, and its MagicDNS name under `.ts.net`, each with or without the port.
pub fn host_allowed(host_header: &str, ip: IpAddr, machine: &str) -> bool {
    let h = host_header.trim().to_ascii_lowercase();
    let name = h.rsplit_once(':').map(|(n, p)| if p.chars().all(|c| c.is_ascii_digit()) { n } else { h.as_str() }).unwrap_or(&h);
    let m = machine.to_ascii_lowercase();
    name == ip.to_string() || name == m || (name.starts_with(&format!("{m}.")) && name.ends_with(".ts.net"))
}

fn respond(s: &mut TcpStream, status: &str, ctype: &str, body: &[u8]) -> io::Result<()> {
    write!(
        s,
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n{SECURITY_HEADERS}Connection: close\r\n\r\n",
        body.len()
    )?;
    s.write_all(body)
}

fn handle(mut s: TcpStream, table: &LeapTable, shared: &Shared, host: &str, ip: IpAddr) -> io::Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(2)))?;
    s.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut buf = [0u8; 2048];
    let n = s.read(&mut buf)?;
    let req = String::from_utf8_lossy(&buf[..n]);
    let mut parts = req.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("/").split('?').next().unwrap_or("/");
    if method != "GET" {
        return respond(&mut s, "405 Method Not Allowed", "text/plain", b"GET only");
    }
    let host_hdr = req
        .lines()
        .find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case("host")).map(|(_, v)| v.trim().to_string()))
        .unwrap_or_default();
    if !host_allowed(&host_hdr, ip, host) {
        return respond(&mut s, "421 Misdirected Request", "text/plain", b"unknown host");
    }
    match path {
        "/" => respond(&mut s, "200 OK", "text/html; charset=utf-8", PAGE.as_bytes()),
        "/app.css" => respond(&mut s, "200 OK", "text/css; charset=utf-8", CSS.as_bytes()),
        "/app.js" => respond(&mut s, "200 OK", "text/javascript; charset=utf-8", JS.as_bytes()),
        "/now.json" => {
            let snap = match Snapshot::now(table) {
                Ok(x) => x,
                Err(e) => return respond(&mut s, "500 Internal Server Error", "text/plain", e.to_string().as_bytes()),
            };
            let mut extra = vec![("host", json_string(host)), ("reference", json_string(REFERENCE))];
            if let Some(c) = shared.lock().ok().and_then(|g| *g) {
                extra.push(("pc_offset_ms", format!("{:.3}", c.sample.offset_s * 1000.0)));
                extra.push(("pc_bound_ms", format!("{:.3}", c.sample.max_error_s() * 1000.0)));
                extra.push(("pc_checked_s_ago", c.at.elapsed().as_secs().to_string()));
            }
            respond(&mut s, "200 OK", "application/json", snap.to_json(&extra).as_bytes())
        }
        _ => respond(&mut s, "404 Not Found", "text/plain", b"not found"),
    }
}

pub fn run_http(listener: TcpListener, table: LeapTable, shared: Shared, host: String) {
    let ip = listener.local_addr().map(|a| a.ip()).unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    let active = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let Ok(stream) = stream else { continue };
        if active.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            active.fetch_sub(1, Ordering::SeqCst);
            continue; // dropping the stream closes it
        }
        let (table, shared, host, active) = (table.clone(), shared.clone(), host.clone(), active.clone());
        thread::spawn(move || {
            let _ = handle(stream, &table, &shared, &host, ip);
            active.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

const PAGE: &str = r##"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Universal Clock</title>
<link rel="stylesheet" href="/app.css"></head><body><main>
<div class="big" id="local">--:--:--</div>
<div class="sub" id="sub">connecting...</div>
<h2>Time scales (from PC)</h2>
<div class="card" id="scales"></div>
<h2>Accuracy (+ means ahead)</h2>
<div class="card" id="acc"></div>
</main><script src="/app.js"></script></body></html>
"##;

const CSS: &str = r##"
:root{--bg:#f6f5f2;--card:#fff;--ink:#16181d;--mute:#6b6f78;--line:#e3e1dc;--ok:#1f7a4d;--warn:#a35a00;--bad:#b42318}
@media (prefers-color-scheme:dark){:root{--bg:#0f1115;--card:#171a20;--ink:#eceef2;--mute:#9aa1ad;--line:#262a33;--ok:#4cc38a;--warn:#f0a646;--bad:#f97066}}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--ink);font:15px/1.45 system-ui,-apple-system,Segoe UI,sans-serif}
main{max-width:560px;margin:0 auto;padding:20px 16px 40px}
.big{font:600 44px/1.1 ui-monospace,SFMono-Regular,Consolas,monospace;letter-spacing:-.5px}
.sub{color:var(--mute);margin:4px 0 18px}
.card{background:var(--card);border:1px solid var(--line);border-radius:14px;padding:4px 14px;margin-bottom:14px}
.row{display:flex;justify-content:space-between;gap:12px;padding:9px 0;border-top:1px solid var(--line)}
.row:first-child{border-top:0}.k{color:var(--mute)}.v{font-family:ui-monospace,SFMono-Regular,Consolas,monospace;text-align:right}
.ok{color:var(--ok)}.warn{color:var(--warn)}.bad{color:var(--bad)}h2{font-size:13px;text-transform:uppercase;letter-spacing:.06em;color:var(--mute);margin:18px 2px 8px}
"##;

const JS: &str = r##"
const $=id=>document.getElementById(id);
const best=[];
function row(k,v,c){return `<div class="row"><span class="k">${k}</span><span class="v ${c||''}">${v}</span></div>`}
function fmt(ms){return (ms>=0?'+':'')+ms.toFixed(0)+' ms'}
function grade(ms){const a=Math.abs(ms);return a<100?'ok':a<500?'warn':'bad'}
async function tick(){
  try{
    const d0=Date.now(),p0=performance.now();
    const r=await fetch('/now.json',{cache:'no-store'});const j=await r.json();
    const rtt=performance.now()-p0;
    const off=d0+rtt/2-parseFloat(j.unix)*1000; // phone minus PC
    best.push({rtt,off});best.sort((a,b)=>a.rtt-b.rtt);if(best.length>20)best.pop();
    const b=best[0];
    const pc=new Date(parseFloat(j.unix)*1000);
    $('local').textContent=pc.toLocaleTimeString([], {hour:'2-digit',minute:'2-digit',second:'2-digit'});
    $('sub').textContent=pc.toLocaleDateString([], {weekday:'long',year:'numeric',month:'long',day:'numeric'})+' · '+j.host;
    $('scales').innerHTML=row('UTC',j.utc+(j.in_leap_second?' (leap)':''))+row('TAI',j.tai)+row('GPS',j.gps)+row('TT',j.tt)
      +row('GPS week',j.gps_week+' + '+j.gps_tow+' s')+row('JD (TT)',j.jd_tt)+row('MJD (UTC)',j.mjd_utc)+row('TAI-UTC',j.tai_minus_utc+' s');
    let acc=row('Phone vs PC',fmt(b.off)+' ±'+(b.rtt/2).toFixed(0),grade(b.off));
    if(j.pc_offset_ms!==undefined){
      const pcErr=-parseFloat(j.pc_offset_ms); // PC minus true time
      acc=row('PC vs '+j.reference,fmt(pcErr)+' ±'+parseFloat(j.pc_bound_ms).toFixed(0),grade(pcErr))+acc
        +row('Phone vs true time',fmt(b.off+pcErr),grade(b.off+pcErr));
    }else{acc+=row('PC vs '+j.reference,'checking...');}
    acc+=row('Leap table',j.leap_expired?'EXPIRED':'valid until '+j.leap_expires,j.leap_expired?'bad':'ok');
    $('acc').innerHTML=acc;
  }catch(e){$('sub').textContent='PC unreachable: is serve running and Tailscale on?';}
}
tick();setInterval(tick,500);
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_header_allowlist() {
        let ip: IpAddr = "100.64.0.20".parse().unwrap();
        for ok in ["100.64.0.20:8787", "100.64.0.20", "example-pc:8787", "example-pc", "example-pc.tail1234.ts.net:8787"] {
            assert!(host_allowed(ok, ip, "example-pc"), "{ok}");
        }
        for bad in ["evil.com", "evil.com:8787", "example-pc.evil.com", "100.64.0.21:8787", "", "example-pc.ts.net.evil.com"] {
            assert!(!host_allowed(bad, ip, "example-pc"), "{bad}");
        }
    }

    #[test]
    fn tailscale_range() {
        assert!(is_tailscale("100.64.0.20".parse().unwrap()));
        assert!(is_tailscale("100.64.0.1".parse().unwrap()));
        assert!(!is_tailscale("100.128.0.1".parse().unwrap()));
        assert!(!is_tailscale("192.168.1.5".parse().unwrap()));
    }

    #[test]
    fn reply_echoes_client_transmit() {
        let mut req = [0u8; 48];
        req[0] = 0b00_100_011;
        req[40..48].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        let r = ntp_reply(&req, 1.0e9, 1.0e9 + 0.001).unwrap();
        assert_eq!(r[0] & 0b111, 4);
        assert_eq!(r[1], 15);
        assert_eq!(&r[24..32], &[1, 2, 3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn ignores_non_client_packets() {
        let mut req = [0u8; 48];
        req[0] = 0b00_100_100; // mode 4: a server reply, not a request
        assert!(ntp_reply(&req, 0.0, 0.0).is_none());
        assert!(ntp_reply(&[0u8; 10], 0.0, 0.0).is_none());
    }
}
