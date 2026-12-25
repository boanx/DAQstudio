use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Monotonik saat (QPC / CLOCK_MONOTONIC) ile sabitlenmiş global UTC nanosaniye zamanlayıcı.
/// NTP saat sıçramalarından etkilenmeden kesinlikle monotonik zaman damgası üretir.
#[derive(Debug, Clone, Copy)]
pub struct ClockSync {
    anchor_utc_ns: i64,
    anchor_instant: Instant,
}

impl ClockSync {
    /// Test veya oturum başlangıcında ($t_0$) tek seferlik UTC ve monotonik çapa alır.
    pub fn start_now() -> Self {
        let anchor_instant = Instant::now();
        let anchor_utc_ns = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos().min(i64::MAX as u128) as i64)
            .unwrap_or(0);
        Self {
            anchor_utc_ns,
            anchor_instant,
        }
    }

    #[inline]
    pub fn anchor_utc_ns(&self) -> i64 {
        self.anchor_utc_ns
    }

    /// Çapadan itibaren `(global_timestamp_ns, test_elapsed_ms)` döndürür.
    #[inline]
    pub fn now_sample(&self) -> (i64, f64) {
        let elapsed_ns = self.anchor_instant.elapsed().as_nanos();
        let elapsed_i64 = elapsed_ns.min((i64::MAX - self.anchor_utc_ns) as u128) as i64;
        let global_ns = self.anchor_utc_ns + elapsed_i64;
        let elapsed_ms = (elapsed_ns as f64) * 1e-6;
        (global_ns, elapsed_ms)
    }

    /// Verilen `Instant` anı için `(global_timestamp_ns, test_elapsed_ms)` hesaplar.
    #[inline]
    pub fn sample_at(&self, instant: Instant) -> (i64, f64) {
        let elapsed_ns = instant.saturating_duration_since(self.anchor_instant).as_nanos();
        let elapsed_i64 = elapsed_ns.min((i64::MAX - self.anchor_utc_ns) as u128) as i64;
        let global_ns = self.anchor_utc_ns + elapsed_i64;
        let elapsed_ms = (elapsed_ns as f64) * 1e-6;
        (global_ns, elapsed_ms)
    }

    /// Donanım zamanlamalı akışlar (ör. NI-DAQmx) için örnek indeksi ve örnekleme periyodundan
    /// sentetik ama monotonik zaman damgası üretir.
    #[inline]
    pub fn sample_from_hardware_index(&self, sample_index: u64, sample_period_ns: f64) -> (i64, f64) {
        let elapsed_ns_f = (sample_index as f64) * sample_period_ns;
        let elapsed_i64 = elapsed_ns_f.max(0.0).min((i64::MAX - self.anchor_utc_ns) as f64) as i64;
        (self.anchor_utc_ns + elapsed_i64, elapsed_ns_f * 1e-6)
    }
}

impl Default for ClockSync {
    fn default() -> Self {
        Self::start_now()
    }
}
