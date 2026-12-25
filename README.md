<img src="docs/assets/daqstudio-logo.svg" alt="DAQstudio logosu" width="96" />

# DAQstudio

**Hazırlayan: Ahmet Yusuf Özyurt**

[![CI & Portable Release](https://github.com/boanx/DAQstudio/actions/workflows/ci-release.yml/badge.svg)](https://github.com/boanx/DAQstudio/actions/workflows/ci-release.yml)
[![Rust Edition 2024](https://img.shields.io/badge/Rust-Edition_2024-orange?logo=rust)](Cargo.toml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Release v0.1.1](https://img.shields.io/badge/Release-v0.1.1-0ea5e9)](https://github.com/boanx/DAQstudio/releases/latest)

**NI (cDAQ, mioDAQ)**, **Delta Motion RMC (RMC75/150/200)**, **Siemens S7 PLC** ve **Beckhoff TwinCAT PLC/I/O** donanımlarını tek bir arayüzde birleştiren; **`0.5 Hz – 25 kHz`** (varsayılan **`20.0 Hz`**) yüksek frekanslı veri toplama (DAQ) ve kapalı çevrim kaskat kontrol yapabilen, **sıfır kurulumlu (tek taşınabilir `.exe`)** saf Rust masaüstü test otomasyon yazılımı.

---

## İndirme

- [Windows x64 için `DAQstudio.exe`](https://github.com/boanx/DAQstudio/releases/latest/download/DAQstudio.exe) *(VC++ Redistributable / WebView2 / Python / .NET gerektirmez)*
- [Linux x64 için `DAQstudio-linux-x86_64`](https://github.com/boanx/DAQstudio/releases/latest/download/DAQstudio-linux-x86_64)
- [Tüm sürüm dosyaları ve SHA-256 özetleri](https://github.com/boanx/DAQstudio/releases/latest)

> **Not:** İlk sürüm etiketini (`v0.1.0`) gönderdikten sonra GitHub Actions iş akışı taşınabilir ikili dosyaları otomatik derleyip Releases sayfasında yayımlar.

---

## Sistem Mimarisi

![DAQstudio Sistem Mimarisi](docs/assets/architecture-overview.svg)

---

## Temel Özellikler

- **Tek Taşınabilir Çalıştırılabilir Dosya:** Windows hedeflerinde [`.cargo/config.toml`](.cargo/config.toml) ile `+crt-static` derlenir; hiçbir harici runtime veya mühendislik yazılımı (LabVIEW, RMCTools, TIA Portal, TwinCAT) gerekmez.
- **Kilit-Serbest (Lock-Free) Gerçek Zamanlı Motor:** `64-byte` hizalı Seqlock `ProcessImage`, `rtrb` SPSC halkaları (`262 144` kayıt çerçevesi + `32 768` telemetri noktası) ve NTP sıçramalarına dayanıklı `ClockSync` (`global_timestamp_ns`).
- **Native Çok Aktüatörlü Kaskat Senaryolar (`CascadeScenario`):** *"Silindir A `40 mm` konumuna ulaştığında konumunu korurken eşzamanlı olarak Vana B'yi `32 L/min` akışa ve Silindir C'yi `18.5 kN` kuvvete ayarla"* gibi sıralı + paralel adımları kod yazmadan kurabilirsiniz.
- **Çift Eksenli Kontrol & Canlı X-Y Histerezis:** `Konum – Zaman`, `Kuvvet – Zaman` ve `Konum – Kuvvet` ($F = f(x)$, $x = f(F)$) modları.
- **Tablo (`PCHIP`) & Sıfır-Tahsisatlı Formül VM:** CSV/TSV yapıştırmalı `StepHold` / `Linear` / `MonotoneCubicPchip` tablolar ve `25 kHz` hızında sıfır heap tahsisatıyla çalışan stack-bytecode matematiksel formül motoru (`CompiledFormula`).
- **Ön Tanımlı Büyüklük, Birim & Elektriksel Kalibrasyon:** 10 fiziksel büyüklük (`Konum`, `Kuvvet`, `Basınç`, `Akış`, `Sıcaklık`, `Akım`, `Voltaj`, `Direnç`, `Hız`, `Tork`), `±10 V`, `0..10 V`, `±5 V`, `mV/V`, `4..20 mA` (`< 3.6 mA` kablo kopukluğu), `PT100/PT1000 Ω` (IEC 60751 Callendar–Van Dusen), 2-Nokta (+ canlı okuma), PCHIP tablo, Polinom uydurma ($R^2$) ve canlı `Tare`.
- **Sensör ve Kontrolcü Bazlı Emniyet Limitleri:** Her kanal ve kontrolcü için ayrı `[operating_min .. operating_max]`, `max_following_error`, `safe_output` ve **1-tick otomatik durdurma** + **`FirstOutTripRecord`** kök neden mandalı.
- **Loop Sayısı & Canlı `%` Tamamlanma:** `SingleRun`, `FiniteLoops { count: N }` ve `InfiniteLoop` modları; ana ekranda sürekli `%` tamamlanma çubuğu, `Loop: k / N`, aktif kaskat adımı ve EMA tabanlı `ETA`.
- **RMCTools Referanslı PID+FF Tuning:** `kp`, `ki` (anti-windup), ölçüm türevi `kd`, `vel_ff`, `acc_ff`, `jerk_ff`, `directional_gain_retract`, `deadband_pos/neg`, 2. derece Butterworth `BiquadFilter` ve Hayalet İz (**Ghost Trace**) kıyaslaması.
- **Görsel Blok Diyagramı Editörü (`egui-snarl`):** 11 blok tipi, 5 port tipi, Kahn topolojik derleyici (`CompiledGraphPlan`), cebirsel döngü koruması, JSON/TOML kayıt.
- **Yüksek Frekanslı Zero-Drop Veri Kaydı:** **38 sütunlu** Zstd Seviye 3 + `BYTE_STREAM_SPLIT` sıkıştırmalı parçalı **Apache Parquet** ve elektrik kesintisine karşı **Arrow IPC WAL**.
- **Saf Rust Arayüz & RBAC:** WebView2/Chromium olmadan `eframe 0.38` / `egui 0.38` / `egui_plot 0.39`; Min-Max pik korumalı 60+ FPS grafik çizimi; `Argon2id` korumalı **Admin Modu** (varsayılan PIN: **`1234`**, 15 dk otomatik kilitleme).

---

## Donanım ve Protokol Desteği

| Donanım / Üretici | Protokol | Port | Harici DLL / Sürücü | Durum |
| :--- | :--- | :---: | :---: | :---: |
| **Mock / Simülatör** | 3-aktüatörlü `CoupledHydraulicPlant` | Bellek içi | Yok | Hazır |
| **Delta Motion RMC75/150/200** | Saf Rust **DMCP** + Modbus TCP haritası | TCP/UDP `1324` / `502` | Yok | Hazır |
| **Siemens S7-1200/1500/300/400** | Saf Rust **ISO-on-TCP (RFC 1006)** + OPC UA HEL probe | TCP `102` / `4840` | Yok (`snap7.dll` yok) | Hazır |
| **Beckhoff TwinCAT 2 / 3** | Saf Rust **AMS/ADS** (`ads 0.4.4`) | TCP `48898` | Yok (`TwinCAT` yok) | Hazır |
| **NI (cDAQ, mioDAQ, PCIe)** | Dinamik `libloading` (`NiDaqMxApi` + `NiTaskGuard`) | USB / Eth / PCIe | Runtime opsiyonel (`#[link]` yok) | Zero-Crash |

---

## Ayrıntılı Dokümantasyon Dizini

| # | Kılavuz | Kapsam |
| :---: | :--- | :--- |
| 01 | [Mimari ve Gerçek Zamanlı Motor](docs/01-MIMARI-VE-GERCEK-ZAMANLI-MOTOR.md) | 6-crate workspace, thread modeli, Seqlock `ProcessImage`, `rtrb`, `ClockSync`, `0.5 Hz – 25 kHz` döngü, bant genişliği |
| 02 | [Donanım Protokolleri ve Sürücüler](docs/02-DONANIM-PROTOKOLLERI-VE-SURUCULER.md) | DMCP bayt-bayt paket tablosu, S7 ISO-on-TCP/TSAP/TIA ayarları, Beckhoff ADS Static Route, `libloading` NI-DAQmx, simülatör |
| 03 | [Kalibrasyon, Birimler ve Emniyet Limitleri](docs/03-KALIBRASYON-BIRIMLER-VE-EMNIYET.md) | 10 büyüklük, birimler, `V/mA/Ω` ön ayarları, 2-Nokta, `PCHIP`, Polinom `R²`, `PT100`, `Tare`, `FirstOutTripRecord` |
| 04 | [Kaskat Senaryo, Tablo ve Formül Motoru](docs/04-KASKAT-SENARYO-TABLO-VE-FORMUL-MOTORU.md) | `CascadeStage`, paralel eylemler, `Loop` & `%` ilerleme, CSV/TSV tablo, sıfır-tahsisatlı `CompiledFormula` VM ve 10 reçete |
| 05 | [PID+FF Tuning ve Blok Diyagramı](docs/05-PID-TUNING-VE-BLOK-DIYAGRAMI.md) | RMCTools `PidFfController` denklemi, adım adım tuning rehberi, 11 bloklu `node-graph` ve Kahn topolojik derleyici |
| 06 | [Veri Kayıt (Parquet & WAL) ve Analiz](docs/06-VERI-KAYIT-PARQUET-VE-ANALIZ.md) | Zstd-3 + `BYTE_STREAM_SPLIT`, Arrow IPC WAL, tam 38 sütunlu şema, Python `polars` / DuckDB / **TraceDock** CSV dönüştürme |
| 07 | [Operatör ve Admin Kullanım Kılavuzu](docs/07-OPERATOR-VE-ADMIN-KULLANIM-KILAVUZU.md) | RBAC (`PIN: 1234`), 6 ekranın tam kılavuzu, Min-Max pik korumalı grafik seyreltme ve fare kontrolleri |
| 08 | [Derleme, Dağıtım ve Sorun Giderme](docs/08-DERLEME-DAGITIM-VE-SORUN-GIDERME.md) | Windows `+crt-static` tek EXE, Linux derleme, `ldd`/`dumpbin` denetimi, `--self-test`, saha performans ve hata tablosu |
| — | [Örnek Senaryolar (`examples/scenarios/`)](examples/scenarios/README.md) | Entegrasyon testiyle doğrulanmış 3 hazır JSON kaskat senaryosu |
| — | [Değişiklik Günlüğü](CHANGELOG.md) · [Güvenlik Politikası](SECURITY.md) | `v0.1.0` sürüm envanteri, Argon2id, DLL hijacking önlemi ve OT ağ izolasyonu |

---

## Hızlı Başlangıç

1. `DAQstudio.exe` (veya Linux'ta `./DAQstudio`) dosyasını istediğiniz klasöre veya USB belleğe kopyalayın ve çalıştırın.
2. Uygulama kendi yanında otomatik olarak `config\`, `scenarios\` ve `logs\` klasörlerini oluşturur.
3. Varsayılan olarak **Operatör Modu** açılır; hazır 3-aktüatörlü kaskat senaryosunu (`Silindir A → Vana B + Silindir C`) hemen **Başlat** ile simülatör üzerinde deneyebilirsiniz.
4. Mühendislik ayarlarına (kalibrasyon, emniyet limitleri, kaskat editörü, node diyagramı, PID tuning, donanım IP'leri) erişmek için **Admin** kilidini açın (varsayılan PIN: **`1234`** — sahada mutlaka değiştirin).

### Kaynaktan Derleme ve Öz-Test

```bash
# Tüm birim ve entegrasyon testleri (örnek senaryo JSON doğrulaması dâhil)
cargo test --workspace --locked

# Release derleme (Linux)
cargo build --release --locked --bin DAQstudio

# Windows tek taşınabilir EXE (+crt-static, VC++ Redistributable gerektirmez)
cargo build --release --locked --target x86_64-pc-windows-msvc --bin DAQstudio

# Başsız uçtan uca öz-test (7 kritik kontrol)
./target/release/DAQstudio --self-test
```

### Doğrulama Özeti (`v0.1.0`)

- **`cargo test --workspace`:** Tüm crate'ler (`core-engine`, `drivers`, `node-graph`, `data-logger`, `ui` + `example_scenarios`) **0 hata, 0 uyarı**.
- **`DAQstudio --self-test`:**
  1. `Argon2id` RBAC doğrulandı (Varsayılan PIN: `1234`)
  2. Elektriksel kalibrasyon (`±10 V`, `4..20 mA` kablo kopukluğu, `PT100 Ω` + `80 °C` limit uyarısı) doğrulandı
  3. Tablo (`PCHIP`) ve sıfır-tahsisatlı Matematiksel Formül VM doğrulandı
  4. 5 donanım sürücüsü çökmeden sorgulandı (NI durum: `DriverLibraryMissing`)
  5. Kaskat (`Silindir A → Vana B + Silindir C`) `2/2` loop **`%100.0`** ile otomatik tamamlandı
  6. Zstd Parquet geri okuması: `560` satır, `38` sütun, monotonik zaman damgası = `true`
  7. Kontrolcü emniyet limiti aşımında (`15.00 mm`) otomatik durdurma ve `FirstOutTripRecord` mandalı doğrulandı
- **`ldd` Bağımlılık Denetimi:** Yalnızca standart işletim sistemi C/çekirdek kütüphaneleri bağlıdır (`nidaqmx`, `snap7`, `zstd`, `python`, `jvm`, `dotnet`, `webkit` yoktur).

---

## İlgili Proje

- **[TraceDock](https://github.com/boanx/TraceDock)** — CSV, NI TDMS ve Exlab ölçüm verileri için çok satırlı zaman çizelgesi ve grafik analiz uygulaması (`DAQstudio` Parquet çıktıları CSV'ye aktarılarak doğrudan TraceDock'ta açılabilir).

## Lisans

Bu proje [MIT Lisansı](LICENSE) ile lisanslanmıştır. Telif hakkı © 2026 **Ahmet Yusuf Özyurt**.
