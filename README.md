# universal-clock

One TAI timeline, many projections: UTC, TAI, GPS, TT, Unix, JD/MJD.

Every instant is stored once, as nanoseconds since 1970-01-01 00:00:00 TAI
(International Atomic Time). Every other time scale is a projection of that
single number, and nothing converts directly between two non-TAI scales. TAI has
no leap seconds, so subtracting two instants always gives true elapsed time.

The core has **no runtime dependencies**. The optional `tz` feature (on by
default) adds named time zones through `jiff`; use `default-features = false` to
stay dependency-free and use fixed UTC offsets only.

```
UTC   2026-10-24 19:00:41.483
TAI   2026-10-24 19:01:18.483   TAI-UTC = 37 s
GPS   2026-10-24 19:00:59.483   week 2441 + 586859.484 s   TAI-GPS = 19 s
TT    2026-10-24 19:01:50.667   TT-TAI = 32.184 s
Unix  1792868441.483
JD    2461338.292147 (UTC)   2461338.292948 (TT)
MJD   61337.792147 (UTC)   61337.792948 (TT)

Leap table valid until 2027-06-28 (246 days left)
Accuracy: only as good as the system clock. Run `universal-clock ntp` to measure it.
```

## Build

Requires a Rust toolchain (edition 2021).

```sh
cargo build --release
# binary: target/release/universal-clock(.exe)
```

`cargo build` does not put the binary on your `PATH`, so the bare
`universal-clock` command used below won't be found yet. Pick one:

```sh
# install to ~/.cargo/bin (on PATH after a normal rustup install)
cargo install --path .

# or run the built binary by path
.\target\release\universal-clock.exe ntp     # PowerShell
./target/release/universal-clock ntp         # bash

# or let cargo build and run it (arguments go after --)
cargo run --release -- ntp
```

## Usage

| Command | What it does |
| --- | --- |
| `universal-clock` | Show the current time in every scale |
| `universal-clock watch` | Refresh every second (Ctrl+C to stop) |
| `universal-clock ntp [SERVER...]` | Measure the system clock against one or more NTP servers (default `time.nist.gov`). `SERVER` is `HOST` or `HOST:PORT` |
| `universal-clock local [ZONE...] [--locale xx]` | Local time in any zone. `ZONE` is an IANA name (`America/New_York`), a fixed offset (`+05:30`), `UTC`, `QFLTL` (the shared reference zone, see below), or `local` (this computer; the default). `--locale en\|es\|fr\|de\|pt\|it\|ja\|zh` also prints the date as a person there would read it |
| `universal-clock stamp [ZONE...]` | Print one JSON timestamp (`tai_ns`, UTC, and the local times) for other programs |
| `universal-clock serve [--bind IP] [--ntp-port N] [--http-port N]` | Share this clock on your Tailscale network |
| `universal-clock leap-check FILE` | Compare the built-in leap table with an IANA `leap-seconds.list` file |

### Local time anywhere

```sh
universal-clock local America/New_York Asia/Tokyo Asia/Kolkata --locale ja
```

```
America/New_York         2026-10-24T18:17:17.595886900-04:00  EDT
                         2026年10月24日 土曜日 18:17:17
Asia/Tokyo               2026-10-25T07:17:17.595886900+09:00  JST
                         2026年10月25日 日曜日 07:17:17
```

No network or location service is used. The zone comes from what you type (or
from this computer for `local`), and daylight saving comes from the tz database
bundled with the build. Zone rules change a few times a year, so rebuild with an
updated `jiff` now and then.

During a leap second the local label also shows second 60 (for example Tokyo
shows `08:59:60`). That is exact for every zone whose offset is a whole number of
minutes, which is all current zones.

### The QFLTL zone

`QFLTL` is a zone name for one reference zone shared by QFLTL and the rest of
ATRIUM. It is an alias, not a new time scale: the instant is still the TAI
timeline, and `QFLTL` forwards the offset question to a real zone, so leap
seconds and daylight saving stay exact.

```sh
universal-clock local QFLTL
```

The real zone behind it is set in one place, the `QFLTL_ZONE` environment
variable (an IANA name, a fixed offset, `UTC`, or `local`). When it is not set,
the zone is `America/New_York`, the `DEFAULT_TARGET` constant in `src/qfltl.rs`
(`UTC` when built without the `tz` feature). A bad `QFLTL_ZONE` is an error, not
a silent fallback.

```powershell
$env:QFLTL_ZONE = "Asia/Tokyo"; universal-clock local QFLTL
```

### Sharing timestamps with other programs

`universal-clock stamp` prints one line of JSON. The authoritative field is
`tai_ns`, nanoseconds since 1970-01-01 00:00:00 TAI as a decimal **string** (it
does not fit in a JSON number). Everything else is a readable projection. The
real-time translator should store and exchange `tai_ns` and ask this crate for
any display form, so it never drifts from the clock.

```json
{"v":1,"tai_ns":"1792880274611240400","utc":"2026-10-24 22:17:17.611","tai_minus_utc":37,"in_leap_second":false,"local":[{"zone":"Asia/Tokyo","offset":"+09:00","abbrev":"JST","time":"2026-10-25T07:17:17.611240400+09:00"}]}
```

### Checking your system clock

The displayed time is only as accurate as the system clock. `ntp` reports the
offset, round-trip delay, and the error bound (half the round trip), and fails
if the clock is off by more than 0.5 s:

```sh
universal-clock ntp time.nist.gov time.cloudflare.com
```

### Sharing the clock over Tailscale

`serve` binds to this machine's Tailscale address (100.64.0.0/10) only, never
`0.0.0.0`, so nothing is exposed on the LAN or internet. It runs:

- an **NTP responder** on UDP `12300`, so another device can run
  `universal-clock ntp <host>:12300` to compare clocks;
- a **web page** on TCP `8787` (`/`, plus `/now.json`), so a phone can view the
  clock and see its own drift;
- a **self-check** against `time.nist.gov` every 5 minutes.

Pass `--bind IP` to use a different address; the server warns if it is not a
Tailscale address.

### Keeping the leap table current

The leap-second table in [src/leap.rs](src/leap.rs) is the clock's single point
of failure, so it carries an expiry date and the clock warns loudly once it has
passed. To verify it, download the current
[IANA leap-seconds.list](https://data.iana.org/time-zones/tzdb/leap-seconds.list)
and run:

```sh
universal-clock leap-check leap-seconds.list
```

If the entries don't match, update `EMBEDDED` and `EMBEDDED_EXPIRES` in
`src/leap.rs`.

## Windows helper scripts

Both need an elevated (Administrator) PowerShell.

- [scripts/fix-time-sync.ps1](scripts/fix-time-sync.ps1) — one-time setup for
  hourly Windows time sync against NIST, Cloudflare and pool.ntp.org.
- [scripts/allow-firewall.ps1](scripts/allow-firewall.ps1) — allows `serve`
  through Windows Firewall, only from Tailscale addresses. It points at
  `D:\dev\universal-clock\target\release\universal-clock.exe`; edit `$exe` if
  your path differs.

## Library

```rust
use universal_clock::{scales, tai_to_utc, utc_to_tai, DateTime, LeapTable};

let table = LeapTable::embedded();
let t = utc_to_tai(&DateTime::new(2016, 12, 31, 23, 59, 60, 0), &table)?; // a real leap second
let utc = tai_to_utc(t, &table)?;                                         // renders 23:59:60
let (week, tow) = scales::gps_week_tow(t);

// Local time anywhere, in the language of the reader
use universal_clock::{resolve_zone, to_local, Locale};
let zone = resolve_zone("Asia/Tokyo")?;            // or "+05:30", "UTC", "local"
let local = to_local(&utc, zone.as_ref())?;
println!("{}", local.iso());                         // 2026-10-25T04:00:41.483000000+09:00
println!("{}", Locale::Ja.format(&local));           // 2026年10月25日 日曜日 04:00:41
```

| Module | Contents |
| --- | --- |
| `time` | `Tai` instant type, UTC ⇄ TAI conversion, Unix → TAI |
| `leap` | Leap-second table, expiry, `leap-seconds.list` parser |
| `scales` | GPS, TT, Unix, Julian Date and MJD projections |
| `civil` | Proleptic Gregorian calendar math |
| `snapshot` | Everything shown at one instant (terminal lines and JSON) |
| `local` | `ZoneRules`, fixed offsets, `to_local`, `resolve_zone` |
| `tz` | Named IANA zones via `jiff` (feature `tz`) |
| `qfltl` | The `QFLTL` zone: a named alias that forwards to a real zone (`QFLTL_ZONE`) |
| `locale` | Weekday and month names and date order for en, es, fr, de, pt, it, ja, zh |
| `stamp` | The shared JSON timestamp (`tai_ns`) for other programs |
| `ntp` | Minimal SNTP client |
| `serve` | NTP responder and web page for Tailscale |

Notes:

- UTC is supported from 1972-01-01, when whole leap seconds began; earlier
  dates return `TimeError::BeforeUtc`.
- `23:59:60` is rendered during positive leap seconds, and labels removed by a
  negative leap second are rejected.
- Unix time cannot represent `23:59:60`, so it is flagged as ambiguous during a
  leap second.
- JD as `f64` has roughly 40 µs resolution at present-day dates.

## Tests

```sh
cargo test
```

- `tests/reference.rs` — fixed reference values from the standards (Unix epoch,
  J2000, GPS epoch), round trips, and leap-second edge cases.
- `tests/oracle.rs` — cross-checks against the
  [hifitime](https://crates.io/crates/hifitime) crate (dev-dependency only)
  from 1972 to 2026, including both sides of every leap second.
- `tests/local.rs` — fixed offsets, midnight, year and leap-day rollovers, leap
  second labels, locale formats, and the `tai_ns` round trip.
- `tests/local_tz.rs` — named zones, the New York fall-back hour, and a check of
  our calendar math against `jiff` for 44,000 random instants across 11 zones.

## License

MIT OR Apache-2.0
