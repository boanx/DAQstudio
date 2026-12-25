# 07 — Operatör ve Admin Kullanım Kılavuzu

> **İlgili Kaynak Dosyaları:** [`crates/ui/src/app.rs`](../crates/ui/src/app.rs) · [`crates/ui/src/rbac.rs`](../crates/ui/src/rbac.rs) · [`crates/ui/src/decimation.rs`](../crates/ui/src/decimation.rs) · [`crates/ui/src/views/`](../crates/ui/src/views/)

## 1. Rol Bazlı Erişim (RBAC) ve PIN Yönetimi

`DAQstudio` her zaman sadeleştirilmiş ve güvenli **Operatör Modu** ile açılır. Mühendislik ve yapılandırma ekranları **`Argon2id`** ile korunan **Admin Modu** arkasında gizlidir.

| Özellik | Operatör Modu (Varsayılan) | Admin Modu (PIN Korumalı) |
| :--- | :---: | :---: |
| Senaryo seçimi ve Başlat / Durdur / Acil Durdur (E-Stop) | Evet | Evet |
| Canlı `%` tamamlanma, Loop (`k / N`), ETA ve `First-Out Trip` bandı | Evet | Evet |
| Canlı KPI göstergeleri ve trend / X-Y grafiği | Evet | Evet |
| Örnekleme hızı (`0.5 Hz – 25 kHz`), kayıt aç/kapat | Sınırlı görüntüleme | Tam düzenleme |
| Kaskat senaryo, tablo ve matematiksel formül düzenleme | — | Evet |
| Sensör kalibrasyonu (`V/mA/Ω`, `PCHIP`, `R²`, `PT100`, `Tare`) & limitler | — | Evet |
| Blok diyagramı (`Node Editor`) düzenleme ve JSON/TOML kayıt | — | Evet |
| RMCTools PID + Feed-Forward + Deadband Tuning | — | Evet |
| Donanım IP / AMS NetID / NI-DAQmx sürücü ayarları | — | Evet |

- **Varsayılan Admin PIN:** **`1234`** (ilk açılışta `Argon2id` özeti `./config/security.toml` içine kaydedilir).
- **Otomatik Kilitleme:** `15` dakika işlem yapılmadığında otomatik olarak Operatör moduna geri döner.
- **PIN Değiştirme:** Admin kilidi açıkken üst araç çubuğundaki güvenlik menüsünden yeni PIN tanımlanabilir.

---

## 2. Ekranlar ve İşlevler

### 1. Operatör Ekranı (`views/operator.rs`)
Günlük test yürütme için karmaşadan arındırılmış tek ana kontrol paneli:
- **Üst Kontroller:** Senaryo seçici, **Başlat**, **Durdur**, yüksek görünürlüklü kırmızı **E-STOP** ve **E-Stop Sıfırla**.
- **İlerleme Şeridi:** Anlık **`%` tamamlanma çubuğu**, `Loop: k / N`, aktif kaskat adımı adı, kalan tahmini süre (**`ETA`**) ve Parquet kayıt durumu (`satır / MB`).
- **Emniyet Bandı (`First-Out Trip`):** Sensör veya kontrolcü limiti aşıldığında sistemi durduran **ilk kök neden** kırmızı uyarı bandında açık Türkçe mesajla sabitlenir.
- **Anlık KPI Kartları:** Silindir A (`mm`), Vana B (`L/min`), Silindir C (`kN`), Basınç (`bar`), Yağ Sıcaklığı (`°C`), Döngü Hızı (`Hz`) ve Jitter (`µs`).
- **Canlı Grafikler:** Zaman tabanlı çoklu kanal trend grafiği ve **`Konum – Kuvvet` X-Y histerezis grafiği**.

### 2. Kaskat & Eğri Editörü (`views/scenario_editor.rs`) — *Admin*
- `Konum - Zaman`, `Kuvvet - Zaman`, `Konum - Kuvvet` mod seçimi.
- `Loop` modu (`SingleRun`, `FiniteLoops { count: N }`, `InfiniteLoop`) ve `0.5 Hz – 25 kHz` hız ayarı.
- Adım ekleme / silme / sıralama; her adımda tüm kontrolcüler için paralel `HoldCurrent`, `ConstantTarget`, `RampTo`, `SCurveTo`, `FollowCurve` (`Waveform`, `Table`, `Formula`) veya `SafeIdle` eylemleri.
- CSV/TSV yapıştırmalı tablo editörü ve anlık sözdizimi doğrulamalı matematiksel formül editörü + canlı önizleme grafiği.
- JSON olarak `./scenarios/` klasörüne kaydetme ve geri yükleme.

### 3. Kalibrasyon & Emniyet Limitleri Stüdyosu (`views/calibration.rs`) — *Admin*
- Her kanal (`Ch0..Ch7`) için büyüklük (`PhysicalQuantity`), birim (`MeasurementUnit`) ve elektriksel ön ayar (`±10 V`, `4..20 mA`, `PT100 Ω` vb.) seçimi.
- 2-Noktalı Doğrusal (+ tek tık canlı ham sinyal yakalama), Çok Noktalı `PCHIP`/`Linear` tablo, Polinom Uydurma (`R²`), `IEC 60751 RTD` ve **Tare** / **Tare Sıfırla**.
- Her sensör için `[operating_min .. operating_max]` ve her kontrolcü için `[operating_min .. operating_max]` + `max_following_error` + `safe_output` ayarları.

### 4. Görsel Blok Diyagramı Editörü (`views/node_editor.rs`) — *Admin*
- `egui-snarl 0.14` tabanlı yakınlaştırılabilir/kaydırılabilir tuval.
- 11 blok tipini ekleyip `Analog`, `Digital`, `Command`, `Feedback`, `Trigger` portlarını bağlama, **Kahn topolojik plan** doğrulama ve JSON/TOML kayıt.

### 5. RMCTools Tuning Stüdyosu (`views/tuning.rs`) — *Admin*
- `Target (Command)`, `Actual (Feedback)`, `Control Output` ve `Following Error` eğrilerini üst üste yüksek çözünürlükte gösteren canlı **Plot Manager** görünümü.
- Hayalet iz (**Ghost Trace**) yakalama: eski bir Tuning denemesini grafikte silik referans olarak tutup yeni PID/FF sonucuyla kıyaslama.
- Canlı `kp`, `ki`, `kd`, `vel_ff`, `acc_ff`, `jerk_ff`, `directional_gain_retract`, `deadband_pos/neg`, `output_filter_hz` kaydırıcıları ve anlık RT motora gönderim.

### 6. Donanım Matrisi (`views/admin_hw.rs`) — *Admin*
- 5 sürücünün (`CoupledHydraulicPlant`, `Delta RMC`, `Siemens S7`, `Beckhoff ADS`, `NI-DAQmx`) canlı sağlık (`DriverState`), gecikme (`RTT µs`), hata sayacı ve bağlantı durumu raporu.
- NI sürücüsü kurulu olmayan sistemlerde uyarı sarı rozetle (`DriverLibraryMissing`) gösterilir; uygulama kesintisiz çalışır.

---

## 3. 60+ FPS Canlı Grafik ve Min-Max Pik Korumalı Seyreltme

`25 kHz` veri hızında ekrana on binlerce ham nokta çizmek UI iş parçacığını yavaşlatır; ancak basit atlama (stride sampling) kısa süreli kritik darbe/spike arızalarını gizler.

[`crates/ui/src/decimation.rs`](../crates/ui/src/decimation.rs) içindeki `decimate_minmax` algoritması:
- Görünür zaman penceresini ekran piksel bütçesiyle eşleşen dilimlere (`bucket`) böler,
- Her dilimde yalnızca **en küçük (`min`)** ve **en büyük (`max`)** değerleri kronolojik sırayla korur,
- Böylece `20 000` nokta `≤ 2 000` noktaya indirilirken **tek bir mikro-saniyelik darbe (`spike`) bile görsel olarak kaybolmaz**.

### Fare Kontrolleri (`egui_plot`)

| Hareket | İşlev |
| :--- | :--- |
| Sol tuşla sürükle | Grafiği kaydır (pan) |
| Sağ tuşla sürükle | Kutu seçimiyle yakınlaştır (box zoom) |
| Fare tekerleği | X / Y yakınlaştır – uzaklaştır |
| Çift tık | Otomatik ölçeğe (auto-fit) dön |
| Fare üzerinde beklet | Tam koordinat ve imleç (cursor) ölçümü |
