# Değişiklik Günlüğü (CHANGELOG)

Bu dosya, **DAQstudio** projesindeki tüm önemli sürüm değişikliklerini [Keep a Changelog](https://keepachangelog.com/tr/1.1.0/) ve [Semantic Versioning](https://semver.org/lang/tr/) ilkelerine göre belgeler.

## [0.1.1] — 2026-12-25

### Düzeltilenler
- **Windows Winsock2 TCP Loopback Testleri (`dmcp.rs`, `s7_iso.rs`):** Windows'ta `accept()` çağrısının dinleyici soketten `nonblocking = true` (`FIONBIO`) bayrağını miras alması nedeniyle `MockDmcpServer` ve `MockS7Server` istemcilerinin `UnexpectedEof` almasına yol açan hata giderildi; kabul edilen soketlerde açıkça `set_nonblocking(false)` + `set_nodelay(true)` ayarlanıp ilk bayt okuma sırasında boşta kalma kaynaklı `WouldBlock` / `TimedOut` hatalarında bağlantı korunuyor.
- **Taşınabilir Geçici Dizin (`std::env::temp_dir()`):** `--self-test` (`bins/daqstudio/src/main.rs`), `Argon2id` RBAC testi (`crates/ui/src/rbac.rs`) ve `100k` Parquet stres testi (`crates/data-logger/src/parquet_sink.rs`) sabit `/tmp/...` yerine çapraz platform `std::env::temp_dir()` kullanacak şekilde güncellendi.
- **Windows CI `--self-test` Güvenilirliği (`.github/workflows/ci-release.yml`):** `#![windows_subsystem = "windows"]` ikili dosyası PowerShell altında `Start-Process -Wait -PassThru` ile stdout/stderr yönlendirmeli ve açık çıkış kodu kontrollü çalıştırılıyor.

## [0.1.0] — 2026-12-25

İlk kararlı sürüm: sıfır kurulumlu, tek taşınabilir çalıştırılabilir dosya (`DAQstudio.exe` / `DAQstudio`) mimarisinde 6 crate'ten oluşan modüler Rust çalışma alanı.

### Eklenenler

#### `core-engine`
- `0.5 Hz – 25 000 Hz` (`25 kHz`) arası canlı ayarlanabilir, varsayılan **`20.0 Hz`** (`50 ms`) deterministik kontrol döngüsü (`RtLoopRunner`).
- Hibrit OS uyku + spin-wait zamanlayıcı ve `ClockSync` nanosaniye UTC + monotonik saat sabitleme (`loop_jitter_us` ölçümü).
- Kilit-serbest (lock-free) iletişim: Seqlock tabanlı `ProcessImage`, `rtrb` SPSC halkaları ve `crossbeam-channel` `EngineCommand` kanalı.
- 10 ön tanımlı fiziksel büyüklük (`PhysicalQuantity`), kapsamlı SI/endüstriyel birim dönüştürücüleri (`MeasurementUnit`) ve elektriksel sinyal ön ayarları (`ElectricalPreset`: `±10 V`, `0..10 V`, `±5 V`, `mV/V`, `4..20 mA`, `0..20 mA`, `PT100 Ω`, `PT1000 Ω`, `Potansiyometre kΩ`).
- `ChannelCalibration`: 2-Noktalı Doğrusal (+ canlı ham okuma yakalama), Fritsch-Carlson monoton kübik `PchipCurve` çok noktalı tablo, en küçük kareler polinom uydurma (R²), IEC 60751 Callendar–Van Dusen RTD ve canlı `Tare`.
- `SensorFault` tespiti (`4..20 mA < 3.6 mA` kablo kopukluğu, üst/alt aralık ihlali) ve her sensör ile her kontrolcü için bağımsız `[operating_min .. operating_max]` emniyet limitleri.
- 1 tick içinde devreye giren otomatik durdurma ve **`FirstOutTripRecord`** kök neden mandalı (latch).
- Native çok eksenli kaskat senaryo motoru (`CascadeScenario`, `CascadeExecutor`): paralel çoklu kontrolcü eylemleri (`Silindir A → Vana B + Silindir C`), `dwell_ms` bekleme, `timeout_s`, `AllAnd`/`AnyOr` geçiş koşulları.
- Döngü modları (`SingleRun`, `FiniteLoops { count }`, `InfiniteLoop`), sürekli `%` tamamlanma hesabı ve EMA tabanlı `ETA` tahmini.
- Çift eksenli profiller (`Konum – Zaman`, `Kuvvet – Zaman`, `Konum – Kuvvet`), `TableProfile` (`StepHold`, `Linear`, `MonotoneCubicPchip`; `OnceHoldLast`, `Loop`, `PingPong`) ve sıfır heap tahsisatlı `CompiledFormula` stack-bytecode VM (`MAX_FORMULA_OPS = 128`, `MAX_STACK_DEPTH = 32`).
- RMCTools referanslı `PidFfController` (`kp`, `ki` + anti-windup, ölçüm türevi `kd` + `deriv_filter_hz`, `vel_ff`, `acc_ff`, `jerk_ff`, `directional_gain_retract`, `deadband_pos`/`deadband_neg`, 2. derece Butterworth `BiquadFilter`).

#### `drivers`
- Ortak `HardwareDriver` trait'i, `DriverRegistry` ve sıfır-çökme `DriverHealth` izleme.
- **`CoupledHydraulicPlant`**: `Silindir A`, `Vana B`, `Silindir C` ve yardımcı sensörler (basınç, yağ sıcaklığı, valf akımı, besleme voltajı, RTD direnci) için kuplajlı fiziksel simülatör.
- **Delta Motion RMC (RMC75/150/200)**: %100 saf Rust **DMCP** (TCP/UDP port `1324`, `0x14`/`0x15` okuma/yazma, LSB/MSB, maks. 1 024 register), Plot Upload yardımcısı ve Modbus TCP (port `502`) adres haritası.
- **Siemens S7**: %100 saf Rust **ISO-on-TCP (RFC 1006, port `102`)** istemcisi (`snap7.dll` gerektirmez; `Inputs`, `Outputs`, `Merkers`, `DataBlock` IEEE-754 `f32`) ve OPC UA binary TCP (port `4840`) yoklama istemcisi.
- **Beckhoff TwinCAT**: %100 saf Rust **AMS/ADS TCP (port `48898`)** istemcisi (`ads 0.4.4`).
- **NI-DAQmx (cDAQ / mioDAQ / PCIe)**: Derleme zamanı statik/dinamik linklemesi olmadan (`#[link]` yok) çalışma anında `libloading` ile güvenli yükleme (`NiDaqMxApi`, `NiTaskGuard` RAII bırakma sırası garantisi, mutlak sistem yolu ile DLL hijacking koruması).

#### `node-graph`
- Tip güvenli görsel blok diyagramı şeması (11 `NodeBlockKind` bloğu, 5 port tipi: `Analog`, `Digital`, `Command`, `Feedback`, `Trigger`).
- JSON/TOML serileştirme ve Kahn topolojik sıralamalı sıfır-tahsisatlı `CompiledGraphPlan` (+ cebirsel döngü/cycle tespiti).

#### `data-logger`
- 38 sütunlu endüstriyel kayıt şeması (`global_timestamp_ns`, `test_elapsed_ms`, 8 `commands.*`, 16 `feedbacks.*`, 12 `aux_params.*`).
- `rtrb` SPSC ring buffer üzerinden bloklamayan asenkron **Apache Parquet** yazıcısı (Zstd Seviye 3 + `BYTE_STREAM_SPLIT` kodlaması, parçalı dosya ve periyodik flush).
- Elektrik kesintisi ve çökme riskine karşı **Arrow IPC WAL** günlüğü ve bütünlük denetleyici `inspect_parquet_file` okuyucu.

#### `ui`
- Saf Rust `eframe 0.38` / `egui 0.38` / `egui_plot 0.39` / `egui-snarl 0.14` (WebView2 / Chromium yok).
- `Argon2id` hash tabanlı RBAC (`./config/security.toml`, varsayılan Admin PIN: `1234`, 15 dakika hareketsizlikte otomatik kilitleme).
- 60+ FPS pik korumalı Min-Max grafik seyreltme (`decimation.rs`).
- 6 görünüm: **Operatör Ekranı**, **Kaskat & Eğri Editörü**, **Kalibrasyon & Emniyet Limitleri**, **Blok Diyagramı Editörü**, **RMCTools Tuning Stüdyosu**, **Donanım Matrisi**.

#### `daqstudio-app` (`DAQstudio` / `DAQstudio.exe`)
- `.cargo/config.toml` ile Windows için `+crt-static` (VC++ Redistributable gerektirmez).
- Çalıştırılabilir dosya yanında taşınabilir `./config`, `./scenarios`, `./logs` dizinleri.
- Başsız uçtan uca doğrulama için `--self-test` bayrağı (7 kapsamlı senaryo kontrolü).
- GitHub Actions CI/Release iş akışı (Linux `x86_64` + Windows `x86_64-pc-windows-msvc` portable EXE ve SHA-256 üretimi).
