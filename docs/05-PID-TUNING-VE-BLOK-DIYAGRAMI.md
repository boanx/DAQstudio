# 05 — RMCTools Referanslı PID+FF Tuning ve Görsel Blok Diyagramı

> **İlgili Kaynak Dosyaları:** [`crates/core-engine/src/control/pid_ff.rs`](../crates/core-engine/src/control/pid_ff.rs) · [`crates/core-engine/src/control/filters.rs`](../crates/core-engine/src/control/filters.rs) · [`crates/node-graph/src/blocks.rs`](../crates/node-graph/src/blocks.rs) · [`crates/node-graph/src/compiler.rs`](../crates/node-graph/src/compiler.rs) · [`crates/ui/src/views/tuning.rs`](../crates/ui/src/views/tuning.rs) · [`crates/ui/src/views/node_editor.rs`](../crates/ui/src/views/node_editor.rs)

## 1. Delta Motion RMCTools Referanslı `PidFfController`

Endüstriyel servo-hidrolik ve yüksek dinamikli elektrikli aktüatörlerde yalnızca klasik P-I-D yeterli değildir; yüksek ivmeli hareketlerde **Velocity / Acceleration / Jerk Feed-Forward**, tek milli silindirlerde **yönlü alan oranı kazancı**, oransal valflerde **ölü bölge (deadband) kompanzasyonu** ve sensör gürültüsüne karşı **Biquad alçak geçiren filtre** gerekir.

### Kontrol Yasası Denklemi

$$u(t) = \text{DeadbandComp}\!\Big(\text{BiquadLPF}\!\big(g_{\text{dir}} \cdot (P + I + D + FF)\big)\Big)$$

Burada:
- $e(t) = r(t) - y(t)$ (takip hatası, `following_error`)
- $P = K_p \cdot e(t)$
- $I = \text{clamp}\!\big(I_{k-1} + K_i \cdot e(t) \cdot \Delta t,\; -I_{\text{lim}},\; +I_{\text{lim}}\big)$ *(anti-windup)*
- $D = -K_d \cdot \text{LPF}_{\text{1st}}\!\left(\frac{y_k - y_{k-1}}{\Delta t}\right)$ *(hedef sıçramasında derivative-kick önlemek için ölçüm üzerinden türev)*
- $FF = K_{vf} \cdot \dot{r}(t) + K_{af} \cdot \ddot{r}(t) + K_{jf} \cdot \dddot{r}(t)$

### `AxisTuningParams` Referans Tablosu

| Alan | Varsayılan (`Konum`) | Varsayılan (`Kuvvet`) | Fiziksel Rolü |
| :--- | :---: | :---: | :--- |
| `kp` | `0.45` | `0.35` | Oransal kazanç — tepki sertliği |
| `ki` | `0.12` | `0.25` | İntegral kazanç — kalıcı durum hatasını sıfırlar |
| `kd` | `0.015` | `0.008` | Türev kazanç — aşım ve titreşimi sönümler |
| `integral_limit` | `4.0` | `5.0` | İntegral doyma sınırı (anti-windup) |
| `deriv_filter_hz` | `40.0` | `30.0` | Türev gürültü filtresi kesim frekansı (Hz) |
| `vel_ff` | `0.08` | `0.04` | Hız ileri besleme (`v_target` çarpanı) |
| `acc_ff` | `0.002` | `0.0` | İvme ileri besleme (kütle/atalet kompanzasyonu) |
| `jerk_ff` | `0.0` | `0.0` | Sarsıntı ileri besleme |
| `directional_gain_retract` | `1.0` | `1.0` | Tek milli silindirde geri yön alan oranı (`A_retract / A_extend`) |
| `output_filter_hz` | `50.0` | `35.0` | 2. derece Butterworth `BiquadFilter` çıkış filtresi (Hz) |
| `deadband_pos` / `deadband_neg` | `0.12` | `0.05` | Oransal valf bindirme (overlap) ölü bölge atlatması |
| `out_min` .. `out_max` | `-10..10` | `-10..10` | Fiziksel analog çıkış limitleri (V / mA) |
| `max_vel`, `max_acc`, `max_jerk` | `80 / 200 / 1000` | `50 / 150 / 800` | S-Curve hareket sınırı varsayılanları |

---

## 2. Adım Adım Servo-Hidrolik Tuning Rehberi

**Admin → RMCTools Tuning Stüdyosu** ekranında dört eşzamanlı eğri yüksek çözünürlükte çizilir:
- **Target (`Command`)** — Hedef profil eğrisi
- **Actual (`Feedback`)** — Gerçek sensör geri beslemesi
- **Control Output** — Valf/sürücüye giden çıkış voltajı/akımı (`±10 V`)
- **Following Error** — `Target - Actual` farkı

### Önerilen Ayar Sırası

1. **Güvenli Başlangıç:** `ki = 0`, `kd = 0`, `vel_ff = 0`, `acc_ff = 0` yapın; `output_filter_hz` değerini `40–50 Hz` aralığında tutun.
2. **Ölü Bölge (Deadband):** Çok küçük çıkış (`±0.1 V`) komutlarında aktüatör hareket etmiyorsa, hareketin başladığı eşiği `deadband_pos` / `deadband_neg` olarak girin (tipik oransal valflerde `0.05 – 0.4 V`).
3. **Oransal Kazanç (`kp`):** Küçük bir S-Curve veya Step komutuyla `kp`'yi kademeli artırın; belirgin salınım başlamadan önceki stabil noktada bırakın.
4. **Hız İleri Besleme (`vel_ff`):** Sabit hızlı rampa sırasında takip hatasını (`Following Error`) doğrudan sıfıra yaklaştırmak için `vel_ff` değerini artırın. *İyi ayarlanmış bir hidrolik eksende çıkışın `%70–85`'i `vel_ff`'ten gelir.*
5. **Türev (`kd`) ve İntegral (`ki`):** Hareket sonundaki aşımı `kd` ile sönümleyin; duruş anındaki küçük sürtünme hatasını sıfırlamak için düşük bir `ki` ekleyin.
6. **Tek Milli Silindirler:** İleri ve geri hızlar asimetrikse `directional_gain_retract` değerini `A_retract / A_extend` (ör. `0.65`) oranına ayarlayın.

---

## 3. Kodsuz Görsel Blok Diyagramı (`node-graph` + `egui-snarl`)

Kullanıcılar Rust kodu yazmadan sürükle-bırak blokları birbirine bağlayarak özel test ve kontrol mantıkları kurabilir. Diyagramlar **JSON** veya **TOML** formatında dışa/içe aktarılır.

### Port Tipleri (`PortValueType`)

| Port Tipi | Anlam |
| :--- | :--- |
| `Analog` | Genel ölçeklenmiş analog değer |
| `Digital` | Mantıksal `0.0 / 1.0` sinyali |
| `Command` | Aktüatör / kontrolcü hedef komutu |
| `Feedback` | Sensörden okunan gerçek geri besleme |
| `Trigger` | Kaskat geçişi veya kayıt kapısı tetikleyicisi |

### Desteklenen 11 Blok Türü (`NodeBlockKind`)

| Blok | Giriş Portları | Çıkış Portları | Açıklama |
| :--- | :--- | :--- | :--- |
| `HardwareInput` | — | `Değer (Feedback)` | Fiziksel/simülatör kanal okuma |
| `HardwareOutput` | `Komut (Command)` | — | Fiziksel/simülatör çıkış yazma |
| `Waveform` | — | `Hedef (Command)` | `Step`, `Ramp`, `Sine`, `SCurve` |
| `TableCurve` | `X Giriş (Analog)` | `Y Hedef (Command)` | `StepHold` / `Linear` / `PCHIP` tablo |
| `MathFormula` | `x (Konum)`, `f (Kuvvet)` | `Sonuç (Command)` | `CompiledFormula` VM ifadesi |
| `CascadeTrigger` | `İzlenen`, `Aktif Komut` | `Tetik`, `Kapılı Komut` | Eşik + tolerans + `dwell_ms` |
| `PidFf` | `Hedef`, `Geri Besleme` | `Çıkış`, `Hata` | Tam `AxisTuningParams` PID+FF |
| `ScaleOffset` | `Giriş (Analog)` | `Çıkış (Analog)` | `y = gain × x + offset` |
| `Comparator` | `Değer (Analog)` | `Tetik (Trigger)` | `>` veya `<` eşik karşılaştırma |
| `SafetyLimit` | `Değer (Analog)` | `Güvenli Değer`, `Alarm` | Aralık kırpma ve otomatik durdurma |
| `LoggerGate` | `Tetik (Trigger)` | — | Koşullu veri kayıt başlat/durdur |

### Kahn Topolojik Derleme ve Döngü Koruması

[`compiler.rs`](../crates/node-graph/src/compiler.rs), tuvaldeki diyagramı **Kahn topolojik sıralama** algoritmasıyla sıfır-tahsisatlı düz bir `CompiledGraphPlan` yürütme listesine derler:
- Herhangi bir **cebirsel döngü (algebraic cycle)** tespit edildiğinde derleme açıklayıcı bir hatayla reddedilir.
- Çalışma anında düğümler tam bağımlılık sırasıyla tek geçişte (single pass) değerlendirilir.
