# 06 — Yüksek Frekanslı Veri Kaydı (Apache Parquet & Arrow IPC WAL)

> **İlgili Kaynak Dosyaları:** [`crates/data-logger/src/schema_builder.rs`](../crates/data-logger/src/schema_builder.rs) · [`crates/data-logger/src/parquet_sink.rs`](../crates/data-logger/src/parquet_sink.rs) · [`crates/data-logger/src/wal_ipc.rs`](../crates/data-logger/src/wal_ipc.rs) · [`crates/data-logger/src/reader.rs`](../crates/data-logger/src/reader.rs)

## 1. Zero-Drop Kayıt Mimarisi

Saatler veya günler süren `25 kHz` testlerde klasik CSV/metin yazımı hem diskte aşırı yer kaplar hem de kontrol döngüsünde bloklamaya (jitter) yol açar. `DAQstudio`, tümü saf Rust `arrow-array 60.2`, `arrow-ipc 60.2` ve `parquet 60.2` crate'leri ile gömülü olarak şu hattı çalıştırır:

```text
RtLoopRunner (Thread 1)
   │  try_push(LogFrame, 304 bayt)  ← kilit yok, disk I/O yok
   ▼
rtrb SPSC Ring Buffer (262 144 çerçeve ≈ 10.5 s @ 25 kHz)
   │
   ▼
ParquetLoggerHandle (Thread: data-logger-io)
   ├── [Paralel] ArrowWalWriter → *.arrows (elektrik kesintisi korumalı akış günlüğü)
   └── [RowGroup: 16 384 satır veya 3 sn] Apache Parquet (Zstd Seviye 3 + BYTE_STREAM_SPLIT)
         └── Segment rotasyonu: 1 000 000 satırda yeni part_*.parquet dosyası
```

### Neden Zstd (Seviye 3) + `BYTE_STREAM_SPLIT`?

- **Zstd Seviye 3:** Yüksek sıkıştırma oranı ile düşük CPU tüketimini dengeler; `100 000` satır `25 kHz` sentetik veri testi tek çekirdekte milisaniyeler içinde sıfır kayıpla yazılır.
- **`BYTE_STREAM_SPLIT`:** IEEE-754 `Float64` sayılarının üs (exponent), işaret ve anlamlı (mantissa) baytlarını ayrı akışlara ayırarak ardışık sensör ölçümlerinde klasik sözlük sıkıştırmasına göre belirgin ek küçülme sağlar.
- **Elektrik Kesintisi Kurtarma (`recover_wal_to_parquet`):** Ani güç kesintisinde aktif `.parquet` dosyasının footer bloğu yazılamamış olsa bile paralel tutulan `.arrows` (Arrow IPC Stream) WAL dosyası okunarak bozulmamış tüm batch'ler kurtarılabilir.

### `LoggerConfig` Varsayılan Parametreleri

| Alan | Varsayılan Değer | Açıklama |
| :--- | :---: | :--- |
| `output_dir` | `./logs/session_live` | Oturum çıktı klasörü |
| `flush_rows` | `16 384` | Her RowGroup başına maksimum satır sayısı |
| `flush_interval` | `3 s` | Düşük hızlarda (`0.5 Hz` / `20 Hz`) verinin RAM'de beklememesi için azami süre |
| `segment_max_rows` | `1 000 000` | Yeni `part_*.parquet` segment dosyasına geçiş sınırı |
| `enable_wal` | `true` | Arrow IPC crash-safe WAL açık |

---

## 2. Tam 38 Sütunlu Apache Parquet Şeması

[`schema_builder.rs`](../crates/data-logger/src/schema_builder.rs) tarafından üretilen şema:

### Zaman Sütunları (2 Sütun)

| # | Sütun Adı | Arrow Tipi | Birim / Anlam |
| :---: | :--- | :---: | :--- |
| 1 | `global_timestamp_ns` | `Int64` | UTC Unix epoch nanosaniye (`ClockSync`, kesin monotonik) |
| 2 | `test_elapsed_ms` | `Float64` | Test başlangıcından itibaren geçen süre (milisaniye) |

### Komut Sütunları — `commands.*` (8 Sütun)

| # | Sütun Adı | Arrow Tipi | Anlam |
| :---: | :--- | :---: | :--- |
| 3 | `commands.silindir_a_target` | `Float64` | Silindir A hedef konumu (`mm`) |
| 4 | `commands.vana_b_target` | `Float64` | Vana B hedef akışı (`L/min`) |
| 5 | `commands.silindir_c_target` | `Float64` | Silindir C hedef kuvveti (`kN`) |
| 6 | `commands.ao0_valve_v` | `Float64` | Kontrolcü 0 analog çıkışı (`V`) |
| 7 | `commands.ao1_flow_v` | `Float64` | Kontrolcü 1 analog çıkışı (`V`) |
| 8 | `commands.ao2_force_v` | `Float64` | Kontrolcü 2 analog çıkışı (`V`) |
| 9 | `commands.target_vel_a` | `Float64` | Silindir A hedef hız ileri besleme (`mm/s`) |
| 10 | `commands.target_acc_a` | `Float64` | Silindir A hedef ivme ileri besleme (`mm/s²`) |

### Geri Besleme Sütunları — `feedbacks.*` (16 Sütun: 8 Mühendislik + 8 Ham Elektriksel)

| # | Sütun Adı | Arrow Tipi | Anlam |
| :---: | :--- | :---: | :--- |
| 11 | `feedbacks.ch0_pos_a_mm` | `Float64` | Ch0 kalibre konum (`mm`) |
| 12 | `feedbacks.ch1_force_c_kn` | `Float64` | Ch1 kalibre kuvvet (`kN`) |
| 13 | `feedbacks.ch2_flow_b_lpm` | `Float64` | Ch2 kalibre akış (`L/min`) |
| 14 | `feedbacks.ch3_pressure_bar` | `Float64` | Ch3 kalibre basınç (`bar`) |
| 15 | `feedbacks.ch4_temp_c` | `Float64` | Ch4 kalibre yağ sıcaklığı (`°C`) |
| 16 | `feedbacks.ch5_valve_current_ma` | `Float64` | Ch5 kalibre valf akımı (`mA`) |
| 17 | `feedbacks.ch6_supply_v` | `Float64` | Ch6 kalibre besleme voltajı (`V`) |
| 18 | `feedbacks.ch7_rtd_ohm` | `Float64` | Ch7 kalibre RTD direnci (`Ω`) |
| 19 | `feedbacks.ch0_raw_v` | `Float64` | Ch0 ham elektriksel sinyal (`V`) |
| 20 | `feedbacks.ch1_raw_ma` | `Float64` | Ch1 ham elektriksel sinyal (`mA`) |
| 21 | `feedbacks.ch2_raw_v` | `Float64` | Ch2 ham elektriksel sinyal (`V`) |
| 22 | `feedbacks.ch3_raw_ma` | `Float64` | Ch3 ham elektriksel sinyal (`mA`) |
| 23 | `feedbacks.ch4_raw_ohm` | `Float64` | Ch4 ham elektriksel sinyal (`Ω`) |
| 24 | `feedbacks.ch5_raw_ma` | `Float64` | Ch5 ham elektriksel sinyal (`mA`) |
| 25 | `feedbacks.ch6_raw_v` | `Float64` | Ch6 ham elektriksel sinyal (`V`) |
| 26 | `feedbacks.ch7_raw_ohm` | `Float64` | Ch7 ham elektriksel sinyal (`Ω`) |

### Yardımcı ve Tanılama Sütunları — `aux_params.*` (12 Sütun)

| # | Sütun Adı | Arrow Tipi | Anlam |
| :---: | :--- | :---: | :--- |
| 27 | `aux_params.err_a` | `Float64` | Silindir A takip hatası (`mm`) |
| 28 | `aux_params.err_b` | `Float64` | Vana B takip hatası (`L/min`) |
| 29 | `aux_params.err_c` | `Float64` | Silindir C takip hatası (`kN`) |
| 30 | `aux_params.loop_jitter_us` | `Float64` | Deterministik döngü sapması (`µs`) |
| 31 | `aux_params.actual_hz` | `Float64` | Gerçekleşen anlık örnekleme frekansı (`Hz`) |
| 32 | `aux_params.active_stage_idx` | `Float64` | Aktif kaskat adımı indeksi (`0, 1, 2...`) |
| 33 | `aux_params.completed_loops` | `Float64` | Tamamlanan loop sayısı |
| 34 | `aux_params.completion_pct` | `Float64` | Anlık `%` tamamlanma (`0.0 – 100.0`) |
| 35 | `aux_params.safety_trip_reason` | `Float64` | `SafetyTripReason` kodu (`0 = Normal`, `1..8 = Trip`) |
| 36 | `aux_params.estop_active` | `Float64` | `1.0` = E-Stop/Trip aktif, `0.0` = Normal |
| 37 | `aux_params.fault_count` | `Float64` | Anlık sensör arıza sayısı |
| 38 | `aux_params.cycle_tick` | `Float64` | Test başlangıcından itibaren toplam tick sayacı |

### Gömülü Parquet Üst Verileri (Schema Metadata)

Her `.parquet` dosyası, harici bir yapılandırma dosyasına ihtiyaç duymadan kendi kendini açıklar:
- `daqstudio.version` (`0.1.0`)
- `daqstudio.scenario` (Senaryo adı)
- `daqstudio.loop_hz` (Kayıt frekansı)
- `daqstudio.scenario_json` (Tam `CascadeScenario` JSON kopyası)
- `daqstudio.ch{i}.meta` (`Ad|Büyüklük|Birim|Elektriksel|limits=[min,max]`)

---

## 3. Veri Analizi ve `TraceDock` Uyumlu Dışa Aktarma

### Python (`polars`) ile Hızlı Okuma ve Analiz

```python
import polars as pl

df = pl.read_parquet("logs/session_live/part_000000.parquet")
print(df.shape)

# Loop #2 ve Adım #2 içindeki Silindir C ortalama ve tepe kuvvetini hesapla
summary = (
    df.filter((pl.col("aux_params.completed_loops") == 1) & (pl.col("aux_params.active_stage_idx") == 1))
    .select(
        pl.col("feedbacks.ch1_force_c_kn").mean().alias("ort_kuvvet_kn"),
        pl.col("feedbacks.ch1_force_c_kn").max().alias("max_kuvvet_kn"),
        pl.col("aux_params.loop_jitter_us").quantile(0.99).alias("p99_jitter_us"),
    )
)
print(summary)
```

### DuckDB SQL ile Doğrudan Sorgulama

```sql
SELECT
    CAST("aux_params.completed_loops" AS INT) AS loop_no,
    ROUND(MAX("feedbacks.ch0_pos_a_mm"), 3)   AS peak_pos_mm,
    ROUND(MAX("feedbacks.ch1_force_c_kn"), 3) AS peak_force_kn,
    ROUND(MAX("aux_params.loop_jitter_us"), 1) AS max_jitter_us
FROM 'logs/session_live/*.parquet'
GROUP BY loop_no
ORDER BY loop_no;
```

### Parquet → CSV Dönüştürücü ([`TraceDock`](https://github.com/boanx/TraceDock) ile Açmak İçin)

Kayıtları görsel zaman çizelgesi analizi için **TraceDock**'ta açmak üzere CSV'ye aktarabilirsiniz:

```python
import pyarrow.parquet as pq
import pyarrow.csv as pa_csv

table = pq.read_table("logs/session_live/part_000000.parquet")
pa_csv.write_csv(table, "daqstudio_export.csv")
print(f"{table.num_rows} satır TraceDock uyumlu CSV olarak kaydedildi.")
```
