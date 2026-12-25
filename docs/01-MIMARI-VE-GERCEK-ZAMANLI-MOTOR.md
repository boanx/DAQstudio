# 01 — Sistem Mimarisi ve Gerçek Zamanlı Kontrol Motoru

> **İlgili Kaynak Dosyaları:** [`Cargo.toml`](../Cargo.toml) · [`crates/core-engine/src/lib.rs`](../crates/core-engine/src/lib.rs) · [`crates/core-engine/src/clock.rs`](../crates/core-engine/src/clock.rs) · [`crates/core-engine/src/ipc.rs`](../crates/core-engine/src/ipc.rs) · [`crates/core-engine/src/rt_loop.rs`](../crates/core-engine/src/rt_loop.rs)

![DAQstudio Sistem Mimarisi](assets/architecture-overview.svg)

## 1. Tasarım Felsefesi: Sıfır Kurulum, Maksimum Determinizm

**DAQstudio**, endüstriyel test laboratuvarlarında ve saha devreye alma ortamlarında iki zorlu gereksinimi aynı anda karşılamak üzere tasarlanmıştır:

1. **Sıfır Kurulumlu Tek Taşınabilir Çalıştırılabilir Dosya (`DAQstudio.exe`):** Hedef bilgisayarda .NET, JVM, Python, VC++ Redistributable, WebView2/Chromium, LabVIEW, RMCTools, TIA Portal veya TwinCAT kurulumu gerektirmez. Windows için [`.cargo/config.toml`](../.cargo/config.toml) dosyasında `+crt-static` derleme bayrağı aktiftir; Linux ikili dosyası ise yalnızca standart işletim sistemi çekirdek/C kütüphanelerine (`libc`, `libm`, `libgcc_s`) bağlanır.
2. **UI'dan Tamamen İzole Gerçek Zamanlı Döngü:** Grafik çizimi, kullanıcı etkileşimi, dosya sistemi I/O ve Parquet sıkıştırması hiçbir zaman kontrol döngüsünü (`RtLoopRunner`) kilitlemez (zero-mutex hot path).

### Modüler Cargo Workspace Yapısı

```text
DAQstudio/
├── .cargo/config.toml            # Windows MSVC/GNU +crt-static yapılandırması
├── .github/workflows/            # Otomatik Linux + Windows EXE CI/Release
├── Cargo.toml                    # Workspace bağımlılık ve release profili (LTO thin, strip)
├── Cargo.lock                    # Tekrarlanabilir derleme kilidi
├── crates/
│   ├── core-engine/              # RT döngü, HAL, saat, kalibrasyon, kaskat, emniyet, VM, PID+FF
│   ├── drivers/                  # Mock, Delta DMCP/Modbus, Siemens S7/OPC UA, Beckhoff ADS, NI libloading
│   ├── node-graph/               # 11 bloklu görsel diyagram şeması ve Kahn topolojik derleyici
│   ├── data-logger/              # 38 sütunlu Zstd Parquet + Arrow IPC WAL kayıt motoru
│   └── ui/                       # Saf Rust eframe/egui/egui_plot/egui-snarl arayüz + Argon2id RBAC
├── bins/
│   └── daqstudio/                # DAQstudio (.exe) giriş noktası, taşınabilir dizinler, --self-test
├── examples/scenarios/           # Testle doğrulanmış 3 hazır JSON kaskat senaryosu
└── docs/                         # Ayrıntılı mühendislik ve kullanım kılavuzları (01–08)
```

| Crate | Bağımlılık Yönü | Temel Türler / Arayüzler | Hot-Path Heap Tahsisatı |
| :--- | :--- | :--- | :---: |
| `core-engine` | Temel katman (yalnızca çekirdek kütüphaneler) | `RtLoopRunner`, `ClockSync`, `ProcessImage`, `ChannelCalibration`, `CascadeScenario`, `CompiledFormula`, `PidFfController`, `FirstOutTripRecord` | **Sıfır** (ön-derlemeli bytecode & PCHIP) |
| `drivers` | `→ core-engine` | `DriverRegistry`, `CoupledHydraulicPlant`, `DmcpClient`, `S7IsoClient`, `BeckhoffAdsClient`, `NiDaqMxApi`, `NiTaskGuard` | Sürücü iş parçacığında izole |
| `node-graph` | `→ core-engine` | `NodeBlockKind`, `PortValueType`, `DiagramSchema`, `CompiledGraphPlan` | **Sıfır** (topolojik düz dizi) |
| `data-logger` | `→ core-engine` | `build_daq_schema`, `ParquetLoggerHandle`, `ArrowWalWriter`, `inspect_parquet_file` | Yazıcı iş parçacığında izole |
| `ui` | `→ core-engine`, `drivers`, `node-graph`, `data-logger` | `DaqStudioApp`, `SecurityManager`, `minmax_decimate` | 60 FPS UI iş parçacığında |
| `daqstudio-app` | `→ tüm crate'ler` | `portable_root`, `ensure_portable_dirs`, `run_self_test`, `main` | Başlangıçta tek sefer |

### Release Derleme Profili

[`Cargo.toml`](../Cargo.toml) içindeki `[profile.release]` ayarları:

```toml
[profile.release]
opt-level = 3
lto = "thin"
codegen-units = 1
panic = "abort"
strip = "symbols"
```

Bu ayarlarla Linux `x86_64` tek çalıştırılabilir dosyası yaklaşık **20 MB** boyutunda üretilir (gömülü fontlar, `egui` WebGL/glow katmanı, `arrow` + `parquet` + saf Rust `zstd`, `argon2` ve tüm endüstriyel protokoller dâhil).

---

## 2. İş Parçacığı (Thread) Modeli ve İzolasyon

Uygulama çalışma anında birbirinden bağımsız dört mantıksal iş parçacığı ailesi çalıştırır:

```mermaid
flowchart LR
    subgraph DRV["Donanım I/O İş Parçacıkları"]
        IO1["io-rmc-* / io-s7-* / io-ads-* / io-ni-*"]
    end

    subgraph RT["Thread: rt-control-loop"]
        LOOP["RtLoopRunner\n0.5 Hz – 25 kHz\n(Varsayılan 20 Hz)"]
    end

    subgraph IPC["Kilit-Serbest Bellek Köprüsü"]
        PI["ProcessImage\n64ch Seqlock (64B align)"]
        LOGR["rtrb LogRing\n262 144 LogFrame"]
        TELR["rtrb TelemetryRing\n32 768 TelemetryPoint"]
        CMD["crossbeam EngineCommand\n(UI → RT)"]
    end

    subgraph LOG["Thread: data-logger-io"]
        PQ["Apache Parquet\nZstd-3 + BYTE_STREAM_SPLIT"]
        WAL["Arrow IPC WAL"]
    end

    subgraph UI["Main Thread: eframe / egui (60 FPS)"]
        GUI["DaqStudioApp\nMin-Max Seyreltme + RBAC"]
    end

    IO1 <-->|"Seqlock read/write"| PI
    PI <-->|"Seqlock read/write"| LOOP
    LOOP -->|"try_push (bloklamaz)"| LOGR
    LOGR -->|"batch pop"| PQ
    LOGR -->|"crash-safe"| WAL
    LOOP -->|"try_push (bloklamaz)"| TELR
    TELR -->|"drain"| GUI
    GUI -->|"try_send"| CMD
    CMD -->|"try_recv"| LOOP
```

### Neden `Mutex<Vec<Sample>>` Kullanılmadı?

Klasik `Arc<Mutex<...>>` mimarisi `25 kHz` (`40 µs` periyot) altında **öncelik terslenmesi (priority inversion)** ve işletim sistemi zamanlayıcı beklemeleri yüzünden yüzlerce mikrosaniyelik kontrol sıçramalarına (jitter) yol açar. Bunun yerine `DAQstudio` üç farklı kilit-serbest yapı kullanır:

| Kanal | Yapı | Kapasite / Boyut | Yön | Çakışma Davranışı |
| :--- | :--- | :---: | :---: | :--- |
| **`ProcessImage`** | 64-byte hizalı `AtomicChannelSlot` (Seqlock) | `64` giriş + `64` çıkış kanalı + `16` cihaz slotu | Sürücü ↔ RT ↔ UI | Okuyucu en fazla 8 spin denemesi yapar; yazıcı **asla** beklemez |
| **`LogRing`** | `rtrb` SPSC Ring Buffer (`LogFrame`) | **`262 144` çerçeve** (~`10.5 sn` @ `25 kHz`) | RT → Logger | `try_push` ile O(1); disk duraksamasında bile RT döngüsü kilitlenmez |
| **`TelemetryRing`** | `rtrb` SPSC Ring Buffer (`TelemetryPoint`) | **`32 768` nokta** | RT → UI | UI geri kalırsa eski örnek düşürülür; kontrol ve kayıt etkilenmez |
| **`EngineCommand`** | `crossbeam-channel` | Sınırlı kontrol kuyruğu | UI → RT | Her tick başında `try_recv` ile boşaltılır (`Start`, `Stop`, `EStop`, `SetLoopHz`, Tuning/Kalibrasyon güncelleme) |

---

## 3. Seqlock `ProcessImage` İç Yapısı

[`crates/core-engine/src/ipc.rs`](../crates/core-engine/src/ipc.rs) içindeki her kanal slotu CPU önbellek satırı sahte paylaşımını (false sharing) önlemek için **`#[repr(align(64))]`** ile hizalanır:

```rust
#[repr(align(64))]
pub struct AtomicChannelSlot {
    seq: AtomicU64,                // Tek sayı = yazma devam ediyor, Çift sayı = tutarlı veri
    raw_value: UnsafeCell<f64>,    // Ham elektriksel ölçüm (V, mA, Ω)
    eng_value: UnsafeCell<f64>,    // Kalibre edilmiş mühendislik değeri (mm, kN, bar, L/min, °C)
    timestamp_ns: UnsafeCell<i64>, // Global UTC nanosaniye zaman damgası
    fault_code: AtomicU8,          // SensorFault kodu (0..4)
}
```

### Yazma ve Okuma Protokolü

1. **Yazıcı (`write`):** `seq` sayacını tek sayıya (`s + 1`) çıkarır, `fence(Ordering::AcqRel)` uygular, `(raw, eng, timestamp_ns, fault)` alanlarını günceller ve `seq` sayacını çift sayıya (`s + 2`, `Release`) çeker.
2. **Okuyucu (`read`):** `s1 = seq.load(Acquire)` okur. Tek sayıysa `spin_loop()` ile bekler. Alanları kopyalar, `fence(Ordering::Acquire)` sonrası `s2` okur. Yalnızca `s1 == s2` ise yırtılmamış (torn-read olmayan) `ChannelSnapshot` döndürür.

Bu tasarım sayesinde örneğin `Ch0`'daki ham voltaj ile mühendislik değeri **her zaman aynı ölçüm anına aittir**.

---

## 4. `ClockSync`: NTP Sıçramalarına Dayanıklı Zamanlama

[`crates/core-engine/src/clock.rs`](../crates/core-engine/src/clock.rs) oturum başında tek bir çapa (`anchor`) alır:

- `anchor_utc_ns`: `SystemTime::now()` üzerinden `UNIX_EPOCH` nanosaniye değeri.
- `anchor_instant`: İşletim sisteminin monotonik saati (`CLOCK_MONOTONIC` / Windows `QueryPerformanceCounter`).

Her örnekleme anında:

```text
elapsed_ns          = Instant::now() - anchor_instant
global_timestamp_ns = anchor_utc_ns + elapsed_ns
test_elapsed_ms     = elapsed_ns × 1e-6
```

**Kritik avantaj:** Test devam ederken sistem saati NTP ile 500 ms geri veya ileri alınsa bile `global_timestamp_ns` kesinlikle **kesintisiz ve monotonik** artmaya devam eder. Donanım zamanlamalı NI-DAQmx tampon okumalarında ise `sample_from_hardware_index(sample_index, sample_period_ns)` kullanılır.

---

## 5. Deterministik Döngü (`0.5 Hz – 25 kHz`, Varsayılan `20.0 Hz`)

`RtLoopRunner`, başlangıçta `DEFAULT_LOOP_HZ = 20.0` (`50 ms` periyot) ile başlar ve çalışma anında `EngineCommand::SetLoopHz(hz)` ile `0.5 Hz` (`2 s`) – `25 000.0 Hz` (`40 µs`) arasında canlı olarak değiştirilebilir.

### Her Bir Kontrol Tick'inde Çalışan Sıra

1. **Komutları İşle (`try_recv`):** Başlat, Durdur, E-Stop sıfırlama, yeni senaryo, yeni kalibrasyon, yeni PID parametreleri, kayıt aç/kapat veya yeni frekans.
2. **Ham Girdileri Oku:** Simülatörden (`CoupledHydraulicPlant`) veya dış sürücülerin yazdığı `ProcessImage` girişlerinden 8+ kanal okunur.
3. **Kalibrasyon & Sağlık Kontrolü:** `ChannelCalibration::apply_raw_to_eng(raw)` ile mühendislik değerleri ve `SensorFault` (`WireBreak`, `OverRange`, `UnderRange`) hesaplanır.
4. **Sensör Emniyet Denetimi:** Her sensör için `operating_min .. operating_max` ve kablo kopukluğu kontrol edilir; ihlal varsa **1 tick içinde** `FirstOutTripRecord` mandallanır ve tüm çıkışlar `safe_output` değerine çekilir.
5. **Kaskat Durum Makinesi (`CascadeExecutor`):** Aktif adım koşulları değerlendirilir, gerekiyorsa sonraki adıma veya sonraki loop'a geçilir; her kontrolcü için hedef `(value, vel, acc, jerk)` üretilir.
6. **Kontrolcü Emniyet Denetimi & PID+FF:** Her kontrolcünün geri besleme aralığı ve `max_following_error` limiti doğrulanır; kapalı çevrim `PidFfController` (veya açık çevrim ölçeği) analog çıkış voltajını üretir.
7. **Çıkışları Yaz:** `ProcessImage::write_output(...)` ve simülatör adımı çalıştırılır.
8. **Kayıt & Telemetri:** `LogFrame` kopyası `rtrb` üzerinden logger'a, `TelemetryPoint` ise UI'a **bloklamadan** (`try_push`) gönderilir.
9. **Hibrit Uyku + Spin-Wait:** Kalan süre uzun olduğunda `spin_sleep` ile CPU boşta bırakılır; son mikrosaniyelerde aktif spin-wait ile hedef `next_deadline` anı hassas biçimde yakalanır.

### Windows Zamanlayıcı Çözünürlüğü (Timer Coalescing)

Windows'ta standart `thread::sleep(1ms)` çağrısı `15.6 ms` çözünürlüğe takılabilir. `DAQstudio`, `spin_sleep 1.3` ve `core_affinity 0.8` kullanarak:
- Otomatik olarak `timeBeginPeriod(1)` benzeri yüksek hassasiyetli uyku modunu etkinleştirir,
- Yüksek frekanslarda (`≥ 1 kHz`) kalan son `< 250 µs`'lik dilimi `Instant::now()` spin-wait döngüsüyle tamamlar,
- Gerçek zamanlı `loop_jitter_us = |actual_period - target_period|` değerini her satırda Parquet'in `aux_params.loop_jitter_us` sütununa kaydeder.

---

## 6. `LogFrame` Bellek İzi ve Bant Genişliği Hesabı

[`crates/core-engine/src/ipc.rs`](../crates/core-engine/src/ipc.rs) içinde tanımlı sabit boyutlu kayıt yapısı:

| Alan | Tip | Eleman | Boyut (Bayt) |
| :--- | :--- | :---: | :---: |
| `global_timestamp_ns` | `i64` | 1 | 8 |
| `test_elapsed_ms` | `f64` | 1 | 8 |
| `commands` | `[f64; 8]` | 8 | 64 |
| `feedbacks` | `[f64; 16]` | 16 | 128 |
| `aux_params` | `[f64; 12]` | 12 | 96 |
| **Toplam** | **38 sütun** | **38** | **304 bayt / satır** |

**Ham Veri Hızı Karşılaştırması:**

| Örnekleme Hızı | Ham Hız (MB/s) | Ham 24 Saat (GB) | `262 144` Ring Tampon Süresi | Zstd-3 + `BYTE_STREAM_SPLIT` Tahmini |
| :---: | :---: | :---: | :---: | :---: |
| `20 Hz` (varsayılan) | `0.006 MB/s` | `0.5 GB` | `~3.6 saat` | `~0.10 – 0.18 GB` |
| `100 Hz` | `0.030 MB/s` | `2.6 GB` | `~43.7 dakika` | `~0.5 – 0.9 GB` |
| `1 kHz` | `0.30 MB/s` | `26.3 GB` | `~4.4 dakika` | `~4.5 – 8.5 GB` |
| `10 kHz` | `3.04 MB/s` | `262.7 GB` | `~26.2 saniye` | `~45 – 80 GB` |
| `25 kHz` (maks.) | `7.60 MB/s` | `656.6 GB` | `~10.5 saniye` | `~110 – 190 GB` |

*(Sıkıştırma oranı sensör gürültü seviyesine ve sabit/yavaş değişen kanallara göre değişir.)*
