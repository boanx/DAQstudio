# 03 — Sensör Kalibrasyonu, Birim Sistemi ve Emniyet Limitleri

> **İlgili Kaynak Dosyaları:** [`crates/core-engine/src/quantities.rs`](../crates/core-engine/src/quantities.rs) · [`crates/core-engine/src/calibration.rs`](../crates/core-engine/src/calibration.rs) · [`crates/core-engine/src/safety.rs`](../crates/core-engine/src/safety.rs) · [`crates/ui/src/views/calibration.rs`](../crates/ui/src/views/calibration.rs)

## 1. Ön Tanımlı Fiziksel Büyüklükler ve Birimler

[`quantities.rs`](../crates/core-engine/src/quantities.rs) içinde tanımlanan 10 endüstriyel fiziksel büyüklük (`PhysicalQuantity`) ve desteklenen tüm birimler (`MeasurementUnit`):

| Büyüklük (`PhysicalQuantity`) | Varsayılan Birim | Desteklenen Birimler (`MeasurementUnit`) |
| :--- | :---: | :--- |
| **Konum** (`Position`) | `mm` | `mm`, `cm`, `m`, `µm`, `in`, `°` (deg), `rad` |
| **Kuvvet** (`Force`) | `kN` | `N`, `kN`, `MN`, `kgf`, `gf`, `lbf` |
| **Basınç** (`Pressure`) | `bar` | `bar`, `mbar`, `kPa`, `MPa`, `Pa`, `psi` |
| **Akış / Debi** (`Flow`) | `L/min` | `L/min`, `L/s`, `m³/h`, `mL/min`, `GPM` |
| **Sıcaklık** (`Temperature`) | `°C` | `°C`, `°F`, `K` *(doğrusal ofsetli dönüşüm)* |
| **Akım** (`Current`) | `mA` | `mA`, `A`, `µA` |
| **Voltaj** (`Voltage`) | `V` | `V`, `mV` |
| **Direnç** (`Resistance`) | `Ω` | `Ω`, `kΩ`, `mΩ` |
| **Hız** (`Velocity`) | `mm/s` | `mm/s`, `m/s`, `RPM` |
| **Tork** (`Torque`) | `N·m` | `N·m`, `kN·m` |

### Elektriksel Giriş Ön Ayarları (`ElectricalPreset`)

Her sensör kanalında ham ölçümün elektriksel türü ve kablo kopukluğu/aralık dışı eşikleri hazır profillerden seçilebilir:

| Elektriksel Ön Ayar | Tipik Aralık | Kablo Kopukluğu Eşiği | Tipik Kullanım |
| :--- | :---: | :---: | :--- |
| `±10 V` | `-10.0 .. +10.0 V` | — | LVDT, magnetostriktif cetvel, servo valf LVDT |
| `0..10 V` | `0.0 .. +10.0 V` | — | Oransal valf debi, basınç transmitteri |
| `±5 V` | `-5.0 .. +5.0 V` | — | Çift yönlü kuvvet/tork amplifikatörü |
| `mV/V` | `-3.0 .. +3.0 mV/V` | — | Yük hücresi (Load cell), strain gauge köprüsü |
| `4..20 mA` | `4.0 .. 20.0 mA` | **`< 3.6 mA` (`WireBreak`)** | Endüstriyel basınç, seviye, akış, kuvvet |
| `0..20 mA` | `0.0 .. 20.0 mA` | — | Eski tip akım döngüleri |
| `PT100 Ω` | `18.5 .. 390.5 Ω` | Açık/kısa devre | IEC 60751 `-200 .. +850 °C` sıcaklık |
| `PT1000 Ω` | `185 .. 3905 Ω` | Açık/kısa devre | Yüksek empedanslı RTD sıcaklık |
| `Potansiyometre kΩ` | `0 .. 10 kΩ` | — | Lineer/döner potansiyometre |

---

## 2. Desteklenen 4 Kalibrasyon Yöntemi + Canlı `Tare`

[`ChannelCalibration::apply_raw_to_eng`](../crates/core-engine/src/calibration.rs) her tick'te aşağıdaki dönüşüm zincirini çalıştırır:

```text
ham_sinyal (V / mA / Ω)
  ──► [1] Kablo kopukluğu & elektriksel aralık denetimi (SensorFault)
  ──► [2] Seçili kalibrasyon eğrisi (2-Nokta / PCHIP / Polinom / RTD)
  ──► [3] Canlı Tare ofset çıkarması (eng_final = eng_cal - tare_offset)
  ──► [4] Sensör çalışma aralığı denetimi (operating_min .. operating_max)
```

### Yöntem A — 2-Noktalı Doğrusal Kalibrasyon (`TwoPointLinear`)

İki bilinen fiziksel nokta için canlı ham voltaj/akım/direnç yakalanarak (`Canlı Oku`) eğim ve ofset otomatik hesaplanır:

$$y = y_1 + \frac{x - x_1}{x_2 - x_1} \cdot (y_2 - y_1)$$

- **Örnek (`4..20 mA` → `0..100 kN`):** `(4.0 mA, 0.0 kN)` ve `(20.0 mA, 100.0 kN)` → `12.0 mA` = **`50.0 kN`**.

### Yöntem B — Çok Noktalı Tablo (`Linear` veya `PchipCurve`)

Doğrusal olmayan sensörler (ör. elastomer yay, kelebek valf debi karakteristiği, çok kademeli basınç sensörü) için `N` adet `(ham, mühendislik)` çifti girilir:

- **`Linear`:** Düğümler arası parçalı doğrusal enterpolasyon.
- **`MonotoneCubicPchip` (Fritsch–Carlson):** Ağırlıklı harmonik ortalama türevleri kullanarak düğüm noktaları arasında **kesinlikle aşım (overshoot / ringing) üretmeyen** $C^1$ sürekli kübik eğri. Türevler ön hesaplama (`PchipCurve::from_points`) aşamasında çıkarıldığı için `25 kHz` döngüde sıfır heap tahsisatıyla çalışır.

### Yöntem C — En Küçük Kareler Polinom Uydurma (`Polynomial`)

1. ile 5. derece arasında polinom katsayıları normal denklem çözümüyle hesaplanır ve uyum kalitesi determinasyon katsayısı (**$R^2$**) ile raporlanır:

$$y(x) = a_0 + a_1 x + a_2 x^2 + \dots + a_d x^d, \qquad R^2 = 1 - \frac{\sum (y_i - \hat{y}_i)^2}{\sum (y_i - \bar{y})^2}$$

- $R^2 \ge 0.9999$ ise kalibrasyon mükemmel kabul edilir; $R^2 < 0.995$ durumunda sensörde histerezis veya hatalı kalibrasyon noktası kontrol edilmelidir.

### Yöntem D — IEC 60751 Callendar–Van Dusen RTD (`PT100` / `PT1000`)

Platin dirençli sıcaklık sensörleri için uluslararası standart katsayılar kullanılır ($A = 3.9083 \times 10^{-3}$, $B = -5.775 \times 10^{-7}$, $C = -4.183 \times 10^{-12}$):

- $T \ge 0^\circ\text{C}$ için tam analitik ters çözüm:

$$T = \frac{-A + \sqrt{A^2 - 4 B \left(1 - \frac{R}{R_0}\right)}}{2 B}$$

- $T < 0^\circ\text{C}$ için Newton–Raphson iterasyonu ile milikelvin mertebesinde doğruluk elde edilir.
- **Doğrulama değeri (`PT100`):** `100.000 Ω → 0.00 °C`, `109.735 Ω → 25.00 °C`, `138.5055 Ω → 100.00 °C`.

### Canlı Sıfırlama (`Tare`)

Fikstür ağırlığı veya başlangıç ön yükünü sıfırlamak için **Tare** düğmesi o anki kalibre değeri `tare_offset` olarak saklar. Fiziksel kalibrasyon eğrisi bozulmaz; **Tare Sıfırla** ile anında geri alınır.

---

## 3. Sensör ve Kontrolcü Emniyet Çalışma Aralığı Limitleri

**DAQstudio**, yalnızca üst seviye yazılım sınırları değil, **her sensör** ve **her kontrolcü** için ayrı ayrı tanımlanan çok katmanlı bir emniyet gözetimi içerir:

### A. Sensör Bazlı Limitler (`ChannelCalibration`)

| Parametre | Varsayılan (`Ch0..Ch4` örnek) | İhlal Kodu (`SafetyTripReason`) |
| :--- | :--- | :--- |
| `operating_min` .. `operating_max` (`Ch0 Silindir A`) | `-98.0 .. +98.0 mm` | `SensorUnderMin` / `SensorOverMax` |
| `operating_min` .. `operating_max` (`Ch1 Silindir C`) | `-50.0 .. +50.0 kN` | `SensorUnderMin` / `SensorOverMax` |
| `operating_min` .. `operating_max` (`Ch2 Vana B`) | `-2.0 .. +80.0 L/min` | `SensorUnderMin` / `SensorOverMax` |
| `operating_min` .. `operating_max` (`Ch3 Basınç`) | `0.0 .. +250.0 bar` | `SensorUnderMin` / `SensorOverMax` |
| `operating_min` .. `operating_max` (`Ch4 Yağ Sıc.`) | `0.0 .. +80.0 °C` | `SensorUnderMin` / `SensorOverMax` |
| `4..20 mA` kablo kopukluğu | `< 3.6 mA` | `SensorWireBreak` |

### B. Kontrolcü Bazlı Limitler (`ControllerSafetyLimits`)

| Alan | Açıklama | Varsayılan (Silindir A / Vana B / Silindir C) |
| :--- | :--- | :--- |
| `enabled` | Kontrolcü limit denetimi aktif mi | `true` |
| `operating_min` | Alt güvenli çalışma sınırı | `-96.0 mm` / `-2.0 L/min` / `-48.0 kN` |
| `operating_max` | Üst güvenli çalışma sınırı | `96.0 mm` / `76.0 L/min` / `48.0 kN` |
| `max_following_error` | Azami takip hatası `|Hedef - Gerçek|` | `120.0 mm` / `85.0 L/min` / `70.0 kN` |
| `out_min` .. `out_max` | Fiziksel çıkış kırpma aralığı (V / mA) | `-10..10 V` / `0..10 V` / `-10..10 V` |
| `safe_output` | E-Stop veya ihlal anında yazılacak güvenli çıkış | `0.0` |
| `auto_stop_on_violation` | İhlalde sistemi **1 tick içinde** durdur | `true` |

---

## 4. `FirstOutTripRecord`: İlk Hata Kök Neden Mandalı

Bir hidrolik arızada örneğin `Silindir A` üst limiti aştığında, 50 ms sonra basınç yükselmesi ve takip hatası artışı gibi ikincil alarmlar oluşur. [`FirstOutTripRecord`](../crates/core-engine/src/safety.rs) yalnızca **sistemi durduran İLK olayı** mandallar; sonraki yan etkiler bu kaydı **ezemez**:

```text
OTOMATİK EMNİYET DURUŞU: Silindir A kontrolcüsü (15.17 mm) üst limiti (15.00 mm) aştı [Loop #1, Adım #1, t=0.59s]
```

Mandallanan alanlar:
- `reason`: `SafetyTripReason` (kod `0..8`, Parquet `aux_params.safety_trip_reason` sütununa da yazılır)
- `source_index` & `is_controller`: İhlali yapan sensör veya kontrolcü ID'si
- `measured_value`, `limit_min`, `limit_max`: İhlal anındaki ham/mühendislik ölçüm ve aşılan sınırlar
- `stage_index`, `loop_index`, `elapsed_s`: Olayın tam gerçekleştiği kaskat adımı, loop ve saniye

**Not:** `DAQstudio --self-test` testi, `Silindir A` üst limitini `15.0 mm` yaparak otomatik durdurmanın **15.17 mm**'de `ControllerOverMax` koduyla devreye girdiğini her CI koşusunda otomatik doğrular.
