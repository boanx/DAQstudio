use arrow_array::{Array, Float64Array, Int64Array};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use std::fs::File;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct ParquetSummary {
    pub file_path: String,
    pub num_rows: usize,
    pub num_columns: usize,
    pub column_names: Vec<String>,
    pub timestamps_monotonic: bool,
    pub first_ts_ns: i64,
    pub last_ts_ns: i64,
    pub pos_a_min: f64,
    pub pos_a_max: f64,
}

/// Üretilen Parquet dosyalarını doğrulamak ve özet istatistik çıkarmak için okuyucu.
pub fn inspect_parquet_file(path: &Path) -> Result<ParquetSummary, String> {
    let file = File::open(path).map_err(|e| format!("Parquet açılamadı: {e}"))?;
    let builder = ParquetRecordBatchReaderBuilder::try_new(file)
        .map_err(|e| format!("Parquet başlık hatası: {e}"))?;
    let schema = builder.schema().clone();
    let reader = builder.build().map_err(|e| e.to_string())?;

    let mut num_rows = 0usize;
    let mut prev_ts: Option<i64> = None;
    let mut first_ts_ns = 0i64;
    let mut last_ts_ns = 0i64;
    let mut monotonic = true;
    let mut pos_min = f64::INFINITY;
    let mut pos_max = f64::NEG_INFINITY;

    let pos_idx = schema.index_of("feedbacks.ch0_pos_a_mm").ok();

    for batch_res in reader {
        let batch = batch_res.map_err(|e| e.to_string())?;
        num_rows += batch.num_rows();

        let ts_col = batch
            .column(0)
            .as_any()
            .downcast_ref::<Int64Array>()
            .ok_or("global_timestamp_ns sütunu Int64 değil")?;
        for i in 0..ts_col.len() {
            let t = ts_col.value(i);
            if let Some(p) = prev_ts {
                if t < p {
                    monotonic = false;
                }
            } else {
                first_ts_ns = t;
            }
            prev_ts = Some(t);
            last_ts_ns = t;
        }

        if let Some(pidx) = pos_idx {
            if let Some(arr) = batch.column(pidx).as_any().downcast_ref::<Float64Array>() {
                for i in 0..arr.len() {
                    let v = arr.value(i);
                    if v < pos_min {
                        pos_min = v;
                    }
                    if v > pos_max {
                        pos_max = v;
                    }
                }
            }
        }
    }

    Ok(ParquetSummary {
        file_path: path.display().to_string(),
        num_rows,
        num_columns: schema.fields().len(),
        column_names: schema.fields().iter().map(|f| f.name().clone()).collect(),
        timestamps_monotonic: monotonic,
        first_ts_ns,
        last_ts_ns,
        pos_a_min: if pos_min.is_finite() { pos_min } else { 0.0 },
        pos_a_max: if pos_max.is_finite() { pos_max } else { 0.0 },
    })
}
