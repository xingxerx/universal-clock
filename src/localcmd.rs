//! `local` and `stamp` subcommands.

use std::process::ExitCode;
use universal_clock::{resolve_zone, stamp_json, to_local, LeapTable, LocalTime, Locale, Snapshot};

struct Opts {
    zones: Vec<String>,
    locale: Option<Locale>,
}

fn parse(args: &[String]) -> Result<Opts, String> {
    let mut zones = Vec::new();
    let mut locale = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let tag = if a == "--locale" {
            Some(it.next().ok_or("--locale needs a value, e.g. --locale ja")?.as_str())
        } else {
            a.strip_prefix("--locale=")
        };
        match tag {
            Some(t) => locale = Some(Locale::parse(t).ok_or(format!("unsupported locale: {t} (try en, es, fr, de, pt, it, ja, zh)"))?),
            None => zones.push(a.clone()),
        }
    }
    if zones.is_empty() {
        zones.push(if cfg!(feature = "tz") { "local" } else { "UTC" }.to_string());
    }
    Ok(Opts { zones, locale })
}

fn project(snap: &Snapshot, zones: &[String]) -> Result<Vec<LocalTime>, String> {
    zones
        .iter()
        .map(|z| {
            let rules = resolve_zone(z).map_err(|e| e.to_string())?;
            to_local(&snap.utc, rules.as_ref()).map_err(|e| e.to_string())
        })
        .collect()
}

fn fail(msg: &str) -> ExitCode {
    eprintln!("{msg}");
    ExitCode::from(2)
}

pub fn run_local(args: &[String]) -> ExitCode {
    let opts = match parse(args) {
        Ok(o) => o,
        Err(e) => return fail(&e),
    };
    let snap = match Snapshot::now(&LeapTable::embedded()) {
        Ok(s) => s,
        Err(e) => return fail(&format!("cannot read the clock: {e}")),
    };
    let locals = match project(&snap, &opts.zones) {
        Ok(l) => l,
        Err(e) => return fail(&e),
    };
    for l in &locals {
        let abbrev = l.abbrev.as_deref().unwrap_or("");
        println!("{:<24} {}  {}", l.zone, l.iso(), abbrev);
        if let Some(loc) = opts.locale {
            println!("{:<24} {}", "", loc.format(l));
        }
    }
    ExitCode::SUCCESS
}

pub fn run_stamp(args: &[String]) -> ExitCode {
    let opts = match parse(args) {
        Ok(o) => o,
        Err(e) => return fail(&e),
    };
    let table = LeapTable::embedded();
    let snap = match Snapshot::now(&table) {
        Ok(s) => s,
        Err(e) => return fail(&format!("cannot read the clock: {e}")),
    };
    let locals = match project(&snap, &opts.zones) {
        Ok(l) => l,
        Err(e) => return fail(&e),
    };
    match stamp_json(snap.tai, &table, &locals) {
        Ok(j) => {
            println!("{j}");
            ExitCode::SUCCESS
        }
        Err(e) => fail(&format!("cannot build stamp: {e}")),
    }
}
