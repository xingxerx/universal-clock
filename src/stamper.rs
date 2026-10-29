//! Cheap, strictly increasing TAI stamps for streams (video frames, audio
//! chunks, sync messages).
//!
//! `Snapshot::now` re-reads the system clock and walks the leap table on every
//! call, and the system clock can step backwards. A `Stamper` reads both once,
//! anchors a monotonic `Instant` to that TAI value, and from then on only does
//! integer math. Every stamp it returns is strictly greater than the one before,
//! even across threads (`SharedStamper`) and across a `resync`.

use crate::time::{unix_to_tai, Tai, TimeError};
use crate::LeapTable;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

fn system_tai(table: &LeapTable) -> Result<Tai, TimeError> {
    let d = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|_| TimeError::BeforeUtc)?;
    unix_to_tai(d.as_secs() as i64, d.subsec_nanos(), table)
}

#[derive(Debug)]
pub struct Stamper {
    anchor_tai: Tai,
    anchor_mono: Instant,
    last: Tai,
}

impl Stamper {
    /// Anchor to the system clock now.
    pub fn new(table: &LeapTable) -> Result<Self, TimeError> {
        Ok(Self::with_anchor(system_tai(table)?, Instant::now()))
    }

    fn with_anchor(anchor_tai: Tai, anchor_mono: Instant) -> Self {
        Self { anchor_tai, anchor_mono, last: Tai(i128::MIN) }
    }

    /// Next stamp. Strictly greater than every earlier stamp from this `Stamper`.
    pub fn stamp(&mut self) -> Tai {
        let elapsed = self.anchor_mono.elapsed().as_nanos() as i128;
        let mut t = self.anchor_tai.add_nanos(elapsed);
        if t <= self.last {
            t = self.last.add_nanos(1);
        }
        self.last = t;
        t
    }

    /// How far the monotonic-derived time has drifted from the system clock, in
    /// nanoseconds (positive: stamps are ahead of the system clock).
    pub fn drift_ns(&self, table: &LeapTable) -> Result<i128, TimeError> {
        let mono = self.anchor_tai.add_nanos(self.anchor_mono.elapsed().as_nanos() as i128);
        Ok(mono.since(system_tai(table)?))
    }

    /// Re-anchor to the system clock (for example after an NTP step). Stamps
    /// already issued stay ordered: if the new anchor is behind them, the next
    /// stamps are held at `last + 1` until real time catches up.
    pub fn resync(&mut self, table: &LeapTable) -> Result<(), TimeError> {
        self.anchor_tai = system_tai(table)?;
        self.anchor_mono = Instant::now();
        Ok(())
    }
}

/// One clock for many threads. Clone it into each capture/audio/sync thread so
/// every stream lands on the same ordered timeline.
#[derive(Clone, Debug)]
pub struct SharedStamper(Arc<Mutex<Stamper>>);

impl SharedStamper {
    pub fn new(table: &LeapTable) -> Result<Self, TimeError> {
        Ok(Self(Arc::new(Mutex::new(Stamper::new(table)?))))
    }

    pub fn stamp(&self) -> Tai {
        // A poisoned lock only means another thread panicked mid-stamp; the
        // state is still a valid anchor and `last`, so keep stamping.
        self.0.lock().unwrap_or_else(|e| e.into_inner()).stamp()
    }

    pub fn resync(&self, table: &LeapTable) -> Result<(), TimeError> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).resync(table)
    }

    pub fn drift_ns(&self, table: &LeapTable) -> Result<i128, TimeError> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).drift_ns(table)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Snapshot;
    use std::collections::HashSet;
    use std::time::Duration;

    #[test]
    fn stamps_strictly_increase() {
        let table = LeapTable::embedded();
        let mut s = Stamper::new(&table).unwrap();
        let mut prev = s.stamp();
        for _ in 0..10_000 {
            let t = s.stamp();
            assert!(t > prev, "{t:?} not after {prev:?}");
            prev = t;
        }
    }

    #[test]
    fn stamp_is_close_to_system_time() {
        let table = LeapTable::embedded();
        let mut s = Stamper::new(&table).unwrap();
        let sys = Snapshot::now(&table).unwrap().tai;
        let diff = (s.stamp().since(sys)).abs();
        assert!(diff < 50_000_000, "stamp is {diff} ns from system TAI");
        assert!(s.drift_ns(&table).unwrap().abs() < 50_000_000);
    }

    #[test]
    fn resync_never_goes_backwards() {
        let table = LeapTable::embedded();
        // Anchor one hour in the future, so a resync to the real clock would
        // jump backwards if stamps were not held.
        let now = system_tai(&table).unwrap();
        let mut s = Stamper::with_anchor(now.add_nanos(3_600_000_000_000), Instant::now());
        let before = s.stamp();
        s.resync(&table).unwrap();
        let mut prev = before;
        for _ in 0..1_000 {
            let t = s.stamp();
            assert!(t > prev);
            prev = t;
        }
    }

    #[test]
    fn stamps_track_real_elapsed_time() {
        let table = LeapTable::embedded();
        let mut s = Stamper::new(&table).unwrap();
        let a = s.stamp();
        std::thread::sleep(Duration::from_millis(100));
        let b = s.stamp();
        let ms = b.since(a) / 1_000_000;
        assert!((95..250).contains(&ms), "elapsed {ms} ms");
    }

    #[test]
    fn shared_stamper_is_unique_across_threads() {
        let table = LeapTable::embedded();
        let s = SharedStamper::new(&table).unwrap();
        let handles: Vec<_> = (0..4)
            .map(|_| {
                let s = s.clone();
                std::thread::spawn(move || (0..1_000).map(|_| s.stamp().0).collect::<Vec<_>>())
            })
            .collect();
        let mut seen = HashSet::new();
        for h in handles {
            for v in h.join().unwrap() {
                assert!(seen.insert(v), "duplicate stamp {v}");
            }
        }
        assert_eq!(seen.len(), 4_000);
    }
}
