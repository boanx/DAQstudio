use crate::schema_builder::build_daq_schema;
use crate::wal_ipc::ArrowWalWriter;
use arrow_array::{ArrayRef, Float64Array, Int64Array, RecordBatch};
use arrow_schema::SchemaRef;
use core_engine::{ChannelCalibration, LogFrame, LOG_AUX_COUNT, LOG_CMD_COUNT, LOG_FB_COUNT};
use parquet::arrow::ArrowWriter;
use parquet::basic::{Compression, Encoding, ZstdLevel};
use parquet::file::properties::WriterProperties;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct LoggerConfig {
    pub output_dir: PathBuf,
    pub scenario_name: String,
    pub loop_hz: f64,
    pub scenario_json: String,
    pub calibrations: Vec<ChannelCalibration>,
    /// Bir RowGroup olarak diske boşaltılacak maksimum satır sayısı (varsayılan 16.384).
    pub flush_rows: usize,
    /// Düşük örnekleme hızlarında (0.5 Hz / 20 Hz) verinin RAM'de beklememesi için azami süre.
    pub flush_interval: Duration,
    /// Parçalı dosya (segment) rotasyon satır sınırı.
    pub segment_max_rows: usize,
    pub enable_wal: bool,
}

impl Default for LoggerConfig {
    fn default() -> Self {
        Self {
            output_dir: PathBuf::from("logs"),
            scenario_name: "DAQstudio_Test".into(),
            loop_hz: core_engine::DEFAULT_LOOP_HZ,
            scenario_json: String::new(),
            calibrations: ChannelCalibration::default_channel_set(),
            flush_rows: 16_384,
            flush_interval: Duration::from_secs(3),
            segment_max_rows: 1_000_000,
            enable_wal: true,
        }
    }
}

#[derive(Debug, Default)]
pub struct LoggerStats {
    pub rows_written: AtomicU64,
    pub bytes_written: AtomicU64,
    pub segments_completed: AtomicU64,
    pub active: AtomicBool,
}

impl LoggerStats {
    pub fn snapshot(&self) -> (u64, u64, u64, bool) {
        (
            self.rows_written.load(Ordering::Relaxed),
            self.bytes_written.load(Ordering::Relaxed),
            self.segments_completed.load(Ordering::Relaxed),
            self.active.load(Ordering::Relaxed),
        )
    }
}

/// Yüksek frekanslı (25 kHz) asenkron Apache Arrow -> Zstd Parquet kayıt motoru.
pub struct ParquetLoggerHandle {
    pub session_dir: PathBuf,
    pub stats: Arc<LoggerStats>,
    stop: Arc<AtomicBool>,
    join_handle: Option<JoinHandle<Result<Vec<PathBuf>, String>>>,
}

impl ParquetLoggerHandle {
    pub fn spawn(
        config: LoggerConfig,
        mut rx: rtrb::Consumer<LogFrame>,
    ) -> Result<Self, String> {
        fs::create_dir_all(&config.output_dir)
            .map_err(|e| format!("Kayıt klasörü oluşturulamadı: {e}"))?;
        let schema = build_daq_schema(
            &config.scenario_name,
            config.loop_hz,
            &config.calibrations,
            &config.scenario_json,
        );
        let stats = Arc::new(LoggerStats::default());
        stats.active.store(true, Ordering::Release);
        let stop = Arc::new(AtomicBool::new(false));
        let stop_t = Arc::clone(&stop);
        let stats_t = Arc::clone(&stats);
        let session_dir = config.output_dir.clone();

        let jh = thread::Builder::new()
            .name("data-logger-io".into())
            .spawn(move || {
                let res = run_writer_loop(&config, schema, &mut rx, &stop_t, &stats_t);
                stats_t.active.store(false, Ordering::Release);
                res
            })
            .map_err(|e| format!("Logger thread başlatılamadı: {e}"))?;

        Ok(Self {
            session_dir,
            stats,
            stop,
            join_handle: Some(jh),
        })
    }

    pub fn stop_and_finalize(mut self) -> Result<Vec<PathBuf>, String> {
        self.stop.store(true, Ordering::Release);
        if let Some(h) = self.join_handle.take() {
            h.join().map_err(|_| "Logger thread panikledi".to_string())?
        } else {
            Ok(Vec::new())
        }
    }
}

impl Drop for ParquetLoggerHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(h) = self.join_handle.take() {
            let _ = h.join();
        }
    }
}

fn writer_props() -> WriterProperties {
    WriterProperties::builder()
        .set_compression(Compression::ZSTD(ZstdLevel::try_new(3).unwrap()))
        .set_encoding(Encoding::BYTE_STREAM_SPLIT)
        .set_dictionary_enabled(false)
        .build()
}

fn open_segment(
    dir: &Path,
    seg_idx: usize,
    schema: &SchemaRef,
    enable_wal: bool,
) -> Result<(PathBuf, ArrowWriter<File>, Option<(PathBuf, ArrowWalWriter)>), String> {
    let pq_path = dir.join(format!("part_{seg_idx:05}.parquet"));
    let file = File::create(&pq_path).map_err(|e| format!("Parquet oluşturulamadı: {e}"))?;
    let writer = ArrowWriter::try_new(file, Arc::clone(schema), Some(writer_props()))
        .map_err(|e| format!("ArrowWriter hatası: {e}"))?;
    let wal = if enable_wal {
        let wp = dir.join(format!("part_{seg_idx:05}.arrows"));
        let w = ArrowWalWriter::create(&wp, schema)?;
        Some((wp, w))
    } else {
        None
    };
    Ok((pq_path, writer, wal))
}

fn run_writer_loop(
    config: &LoggerConfig,
    schema: SchemaRef,
    rx: &mut rtrb::Consumer<LogFrame>,
    stop: &AtomicBool,
    stats: &LoggerStats,
) -> Result<Vec<PathBuf>, String> {
    let cap = config.flush_rows.max(64);
    let mut ts_col = Vec::<i64>::with_capacity(cap);
    let mut elapsed_col = Vec::<f64>::with_capacity(cap);
    let mut cmd_cols: Vec<Vec<f64>> = (0..LOG_CMD_COUNT).map(|_| Vec::with_capacity(cap)).collect();
    let mut fb_cols: Vec<Vec<f64>> = (0..LOG_FB_COUNT).map(|_| Vec::with_capacity(cap)).collect();
    let mut aux_cols: Vec<Vec<f64>> = (0..LOG_AUX_COUNT).map(|_| Vec::with_capacity(cap)).collect();

    let mut completed_files = Vec::new();
    let mut seg_idx = 1usize;
    let mut seg_rows = 0usize;
    let mut last_flush = Instant::now();

    let (mut cur_path, mut writer, mut wal_opt) =
        open_segment(&config.output_dir, seg_idx, &schema, config.enable_wal)?;

    let flush_batch = |writer: &mut ArrowWriter<File>,
                       wal_opt: &mut Option<(PathBuf, ArrowWalWriter)>,
                       ts_col: &mut Vec<i64>,
                       elapsed_col: &mut Vec<f64>,
                       cmd_cols: &mut Vec<Vec<f64>>,
                       fb_cols: &mut Vec<Vec<f64>>,
                       aux_cols: &mut Vec<Vec<f64>>|
     -> Result<usize, String> {
        let n = ts_col.len();
        if n == 0 {
            return Ok(0);
        }
        let mut arrays: Vec<ArrayRef> =
            Vec::with_capacity(2 + LOG_CMD_COUNT + LOG_FB_COUNT + LOG_AUX_COUNT);
        arrays.push(Arc::new(Int64Array::from(std::mem::take(ts_col))));
        arrays.push(Arc::new(Float64Array::from(std::mem::take(elapsed_col))));
        for c in cmd_cols.iter_mut() {
            arrays.push(Arc::new(Float64Array::from(std::mem::take(c))));
        }
        for c in fb_cols.iter_mut() {
            arrays.push(Arc::new(Float64Array::from(std::mem::take(c))));
        }
        for c in aux_cols.iter_mut() {
            arrays.push(Arc::new(Float64Array::from(std::mem::take(c))));
        }
        let batch =
            RecordBatch::try_new(Arc::clone(&schema), arrays).map_err(|e| e.to_string())?;
        if let Some((_, wal)) = wal_opt.as_mut() {
            wal.append(&batch)?;
        }
        writer.write(&batch).map_err(|e| e.to_string())?;
        writer.flush().map_err(|e| e.to_string())?;
        Ok(n)
    };

    loop {
        let mut drained = 0usize;
        while let Ok(frame) = rx.pop() {
            ts_col.push(frame.global_timestamp_ns);
            elapsed_col.push(frame.test_elapsed_ms);
            for i in 0..LOG_CMD_COUNT {
                cmd_cols[i].push(frame.commands[i]);
            }
            for i in 0..LOG_FB_COUNT {
                fb_cols[i].push(frame.feedbacks[i]);
            }
            for i in 0..LOG_AUX_COUNT {
                aux_cols[i].push(frame.aux_params[i]);
            }
            drained += 1;
            if ts_col.len() >= config.flush_rows {
                break;
            }
        }

        let need_flush = !ts_col.is_empty()
            && (ts_col.len() >= config.flush_rows
                || last_flush.elapsed() >= config.flush_interval
                || (stop.load(Ordering::Acquire) && drained == 0));

        if need_flush {
            let n = flush_batch(
                &mut writer,
                &mut wal_opt,
                &mut ts_col,
                &mut elapsed_col,
                &mut cmd_cols,
                &mut fb_cols,
                &mut aux_cols,
            )?;
            seg_rows += n;
            stats.rows_written.fetch_add(n as u64, Ordering::Relaxed);
            last_flush = Instant::now();

            if let Ok(meta) = fs::metadata(&cur_path) {
                stats.bytes_written.store(meta.len(), Ordering::Relaxed);
            }

            if seg_rows >= config.segment_max_rows {
                writer.close().map_err(|e| e.to_string())?;
                if let Some((wp, wal)) = wal_opt.take() {
                    let _ = wal.finish();
                    let _ = fs::remove_file(wp);
                }
                completed_files.push(cur_path);
                stats.segments_completed.fetch_add(1, Ordering::Relaxed);
                seg_idx += 1;
                seg_rows = 0;
                let next = open_segment(&config.output_dir, seg_idx, &schema, config.enable_wal)?;
                cur_path = next.0;
                writer = next.1;
                wal_opt = next.2;
            }
        }

        if stop.load(Ordering::Acquire) && rx.is_empty() && ts_col.is_empty() {
            break;
        }
        if drained == 0 {
            thread::sleep(Duration::from_millis(5));
        }
    }

    writer.close().map_err(|e| e.to_string())?;
    if let Some((wp, wal)) = wal_opt.take() {
        let _ = wal.finish();
        let _ = fs::remove_file(wp);
    }
    if let Ok(meta) = fs::metadata(&cur_path) {
        stats.bytes_written.store(meta.len(), Ordering::Relaxed);
    }
    completed_files.push(cur_path);
    stats.segments_completed.fetch_add(1, Ordering::Relaxed);
    Ok(completed_files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::inspect_parquet_file;

    #[test]
    fn high_rate_100k_frames_zero_drop_zstd_parquet_roundtrip() {
        let out_dir = std::env::temp_dir().join("daqstudio_pq_100k_test");
        let _ = fs::remove_dir_all(&out_dir);

        let (mut tx, rx) = rtrb::RingBuffer::<LogFrame>::new(131_072);
        let cfg = LoggerConfig {
            output_dir: out_dir.clone(),
            scenario_name: "25kHz_Stress".into(),
            loop_hz: 25_000.0,
            flush_rows: 16_384,
            flush_interval: Duration::from_secs(5),
            segment_max_rows: 500_000,
            enable_wal: true,
            ..Default::default()
        };
        let handle = ParquetLoggerHandle::spawn(cfg, rx).unwrap();

        let total = 100_000usize;
        for i in 0..total {
            let t_ms = i as f64 * 0.04; // 25 kHz = 40 us
            let mut frame = LogFrame {
                global_timestamp_ns: 1_766_600_000_000_000_000i64 + (i as i64) * 40_000,
                test_elapsed_ms: t_ms,
                ..Default::default()
            };
            frame.commands[0] = (t_ms * 0.01).sin() * 40.0;
            frame.feedbacks[0] = (t_ms * 0.01).sin() * 39.8;
            frame.aux_params[7] = (i as f64 / total as f64) * 100.0;
            while tx.push(frame).is_err() {
                thread::yield_now();
            }
        }

        let files = handle.stop_and_finalize().unwrap();
        assert_eq!(files.len(), 1);
        let summary = inspect_parquet_file(&files[0]).unwrap();
        assert_eq!(summary.num_rows, total, "Zero-drop ihlali!");
        assert!(summary.timestamps_monotonic);
        assert!(summary.column_names.iter().any(|c| c == "global_timestamp_ns"));
        assert!(summary.column_names.iter().any(|c| c == "test_elapsed_ms"));
        assert!(summary.column_names.iter().any(|c| c.starts_with("commands.")));
        assert!(summary.column_names.iter().any(|c| c.starts_with("feedbacks.")));
        assert!(summary.column_names.iter().any(|c| c.starts_with("aux_params.")));

        let _ = fs::remove_dir_all(&out_dir);
    }
}
