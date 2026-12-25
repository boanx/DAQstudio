use arrow_array::RecordBatch;
use arrow_ipc::reader::StreamReader;
use arrow_ipc::writer::StreamWriter;
use arrow_schema::SchemaRef;
use parquet::arrow::ArrowWriter;
use parquet::basic::{Compression, ZstdLevel};
use parquet::file::properties::WriterProperties;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

/// Aktif açık Parquet segmenti elektrik kesintisinde kaybolmasın diye paralel tutulan
/// Arrow IPC Stream crash-journal (WAL) yazıcısı.
pub struct ArrowWalWriter {
    writer: StreamWriter<File>,
}

impl ArrowWalWriter {
    pub fn create(path: &Path, schema: &SchemaRef) -> Result<Self, String> {
        let file = File::create(path).map_err(|e| format!("WAL oluşturulamadı: {e}"))?;
        let writer = StreamWriter::try_new(file, schema)
            .map_err(|e| format!("Arrow IPC StreamWriter hatası: {e}"))?;
        Ok(Self { writer })
    }

    pub fn append(&mut self, batch: &RecordBatch) -> Result<(), String> {
        self.writer
            .write(batch)
            .map_err(|e| format!("WAL yazma hatası: {e}"))
    }

    pub fn finish(mut self) -> Result<(), String> {
        self.writer
            .finish()
            .map_err(|e| format!("WAL kapatma hatası: {e}"))
    }
}

/// Elektrik kesintisi sonrası yarım kalan `.arrows` WAL dosyasını `.parquet` dosyasına kurtarır.
pub fn recover_wal_to_parquet(wal_path: &Path, parquet_path: &Path) -> Result<usize, String> {
    let f = File::open(wal_path).map_err(|e| e.to_string())?;
    let reader = StreamReader::try_new(BufReader::new(f), None).map_err(|e| e.to_string())?;
    let schema = reader.schema();
    let out = File::create(parquet_path).map_err(|e| e.to_string())?;
    let props = WriterProperties::builder()
        .set_compression(Compression::ZSTD(ZstdLevel::try_new(3).unwrap()))
        .build();
    let mut pw = ArrowWriter::try_new(out, schema, Some(props)).map_err(|e| e.to_string())?;
    let mut rows = 0usize;
    for batch_res in reader {
        match batch_res {
            Ok(batch) => {
                rows += batch.num_rows();
                pw.write(&batch).map_err(|e| e.to_string())?;
            }
            Err(_) => break, // Elektrik kesintisi noktasında güvenli dur
        }
    }
    pw.close().map_err(|e| e.to_string())?;
    Ok(rows)
}
