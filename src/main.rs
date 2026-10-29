use std::net::{IpAddr, TcpListener, UdpSocket};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
mod localcmd;
use universal_clock::civil::DateTime;
use universal_clock::{ntp, serve, LeapTable, Snapshot};

const USAGE: &str = "\
universal-clock: one TAI timeline, many projections

USAGE:
  universal-clock                 show the current time in every scale
  universal-clock watch           refresh every second (Ctrl+C to stop)
  universal-clock ntp [SERVER...] measure the system clock against one or more servers (default time.nist.gov)
                                  SERVER can be HOST or HOST:PORT, e.g. example-pc:12300 for another device running serve
  universal-clock serve [--bind IP] [--ntp-port N] [--http-port N]
                                  share this clock on your Tailscale network (NTP on 12300, web page on 8787)
  universal-clock local [ZONE...] [--locale xx]
                                  local time in any zone: America/New_York, Asia/Tokyo, +05:30, UTC, QFLTL, or local
                                  --locale en|es|fr|de|pt|it|ja|zh also prints the date as a person there would read it
  universal-clock stamp [ZONE...] print one JSON timestamp (tai_ns + UTC + local times) for other programs
  universal-clock leap-check FILE compare the built-in leap table with an IANA leap-seconds.list file
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        None | Some("now") => show_now(),
        Some("watch") => loop {
            print!("\x1b[2J\x1b[H");
            let code = show_now();
            if code != ExitCode::SUCCESS {
                return code;
            }
            std::thread::sleep(Duration::from_millis(1000));
        },
        Some("ntp") => {
            let servers: Vec<&str> = if args.len() > 1 { args[1..].iter().map(String::as_str).collect() } else { vec!["time.nist.gov"] };
            let mut code = ExitCode::SUCCESS;
            for (i, s) in servers.iter().enumerate() {
                if i > 0 {
                    println!();
                }
                if ntp_check(s) != ExitCode::SUCCESS {
                    code = ExitCode::FAILURE;
                }
            }
            code
        }
        Some("local") => localcmd::run_local(&args[1..]),
        Some("stamp") => localcmd::run_stamp(&args[1..]),
        Some("serve") => serve(&args[1..]),
        Some("leap-check") => match args.get(1) {
            Some(path) => leap_check(path),
            None => {
                eprintln!("leap-check needs a file path\n\n{USAGE}");
                ExitCode::from(2)
            }
        },
        Some("help" | "-h" | "--help") => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("unknown command: {other}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn date_of(label_secs: i64) -> String {
    let d = DateTime::from_label_seconds(label_secs, 0);
    format!("{:04}-{:02}-{:02}", d.year, d.month, d.day)
}

fn show_now() -> ExitCode {
    let table = LeapTable::embedded();
    let snap = match Snapshot::now(&table) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("cannot place the system time on TAI: {e}");
            return ExitCode::FAILURE;
        }
    };
    for line in snap.lines() {
        println!("{line}");
    }
    println!();
    let now_s = snap.utc.datetime.label_seconds();
    if snap.leap_expired {
        println!(
            "WARNING: leap table expired on {}. A leap second may have happened since; UTC-based values could be off by whole seconds.",
            date_of(table.expires())
        );
    } else {
        println!("Leap table valid until {} ({} days left)", date_of(table.expires()), (table.expires() - now_s) / 86_400);
    }
    println!("Accuracy: only as good as the system clock. Run `universal-clock ntp` to measure it.");
    ExitCode::SUCCESS
}

fn serve(opts: &[String]) -> ExitCode {
    let mut bind: Option<IpAddr> = None;
    let mut ntp_port = serve::DEFAULT_NTP_PORT;
    let mut http_port = serve::DEFAULT_HTTP_PORT;
    let mut it = opts.iter();
    while let Some(o) = it.next() {
        let val = it.next();
        let ok = match (o.as_str(), val) {
            ("--bind", Some(v)) => v.parse().map(|ip| bind = Some(ip)).is_ok(),
            ("--ntp-port", Some(v)) => v.parse().map(|p| ntp_port = p).is_ok(),
            ("--http-port", Some(v)) => v.parse().map(|p| http_port = p).is_ok(),
            _ => false,
        };
        if !ok {
            eprintln!("bad option: {o}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    }
    let ip = match bind.or_else(serve::tailscale_ip) {
        Some(ip) => ip,
        None => {
            eprintln!("Tailscale address not found. Start Tailscale, or pass --bind IP.");
            return ExitCode::FAILURE;
        }
    };
    if !serve::is_tailscale(ip) {
        println!("NOTE: {ip} is not a Tailscale address; anything that can reach it can use this clock.");
    }
    let udp = match UdpSocket::bind((ip, ntp_port)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("cannot open NTP port {ip}:{ntp_port}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let tcp = match TcpListener::bind((ip, http_port)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("cannot open web port {ip}:{http_port}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let host = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| ip.to_string());
    let shared: serve::Shared = Arc::new(Mutex::new(None));
    {
        let shared = shared.clone();
        std::thread::spawn(move || serve::run_self_check(shared));
    }
    std::thread::spawn(move || serve::run_ntp(udp));
    println!("Serving on Tailscale ({host})");
    println!("  web page   http://{ip}:{http_port}");
    println!("  NTP        {ip}:{ntp_port}   (from another device: universal-clock ntp {ip}:{ntp_port})");
    println!("  self-check against {} every 5 min", serve::REFERENCE);
    println!("Ctrl+C to stop.");
    serve::run_http(tcp, LeapTable::embedded(), shared, host);
    ExitCode::SUCCESS
}

fn ntp_check(server: &str) -> ExitCode {
    match ntp::query(server, Duration::from_secs(3)) {
        Ok(s) => {
            println!("server   {server} (stratum {})", s.stratum);
            println!("offset   {:+.3} ms  (positive = your clock is behind)", s.offset_s * 1000.0);
            println!("delay    {:.3} ms round trip", s.delay_s * 1000.0);
            println!("bound    offset is certain to about +/-{:.3} ms (half the round trip)", s.max_error_s() * 1000.0);
            match s.leap_indicator {
                1 => println!("NOTE     server announces a positive leap second at the end of this month"),
                2 => println!("NOTE     server announces a NEGATIVE leap second at the end of this month"),
                3 => println!("WARNING  server reports it is not synchronized"),
                _ => {}
            }
            if s.offset_s.abs() > 0.5 {
                println!("VERDICT  system clock is off by more than 0.5 s; resync Windows time (w32tm /resync)");
                ExitCode::FAILURE
            } else {
                println!("VERDICT  system clock OK");
                ExitCode::SUCCESS
            }
        }
        Err(e) => {
            eprintln!("NTP query to {server} failed: {e}");
            ExitCode::FAILURE
        }
    }
}

fn leap_check(path: &str) -> ExitCode {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("cannot read {path}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let file = match LeapTable::parse_leap_seconds_list(&text) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("cannot parse {path}: {e}");
            return ExitCode::FAILURE;
        }
    };
    let built_in = LeapTable::embedded();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let same = file.entries() == built_in.entries();
    println!("entries     file {} / built-in {}  -> {}", file.entries().len(), built_in.entries().len(), if same { "MATCH" } else { "MISMATCH" });
    println!("file expiry {}{}", date_of(file.expires()), if file.is_expired(now) { "  (EXPIRED)" } else { "" });
    println!("built-in    {}{}", date_of(built_in.expires()), if built_in.is_expired(now) { "  (EXPIRED)" } else { "" });
    if !same {
        println!("Built-in table is out of date: update EMBEDDED in src/leap.rs.");
        return ExitCode::FAILURE;
    }
    if file.is_expired(now) {
        println!("The file itself is expired: download a fresh copy.");
        return ExitCode::FAILURE;
    }
    println!("VERDICT     leap table OK");
    ExitCode::SUCCESS
}
