# 04 — Native Kaskat Senaryolar, Tablo Profilleri ve Matematiksel Formül Motoru

> **İlgili Kaynak Dosyaları:** [`crates/core-engine/src/cascade.rs`](../crates/core-engine/src/cascade.rs) · [`crates/core-engine/src/profiles/mod.rs`](../crates/core-engine/src/profiles/mod.rs) · [`crates/core-engine/src/profiles/table.rs`](../crates/core-engine/src/profiles/table.rs) · [`crates/core-engine/src/profiles/waveforms.rs`](../crates/core-engine/src/profiles/waveforms.rs) · [`crates/core-engine/src/profiles/formula.rs`](../crates/core-engine/src/profiles/formula.rs)

## 1. İki Eksenli ve Çok Aktüatörlü Çalışma Alanları

`DAQstudio`, hem klasik çift eksenli testleri (`ScenarioDomainMode`) hem de birden fazla aktüatörün birbirini tetiklediği **native kaskat senaryoları** (`CascadeScenario`) destekler:

| Mod | Gösterim | Açıklama |
| :--- | :---: | :--- |
| `PositionTime` | `Konum - Zaman` | $x_{\text{hedef}} = f(t)$ — Konum rampası, S-Curve veya çevrim testi |
| `ForceTime` | `Kuvvet - Zaman` | $F_{\text{hedef}} = f(t)$ — Yük hücresi kontrollü yorulma ve creep testi |
| `PositionForce` | `Konum - Kuvvet` | $F = f(x_{\text{actual}})$, $x = f(F_{\text{actual}})$ veya senkron X-Y histerezis grafiği |

---

## 2. Native Kaskat Durum Makinesi (`CascadeScenario`)

> **Örnek Kullanıcı Senaryosu:** *"Silindir A, `x = 40 mm` konumuna gittiğinde; konumunu korurken aynı anda Vana B'yi `y = 32 L/min` akışa ayarla ve Silindir C'ye `z = 18.5 kN` kuvvet verdir; ardından boşaltıp başa dön."*

```mermaid
stateDiagram-v2
    [*] --> Adim1
    Adim1 : Adım 1 — Silindir A → 40 mm (S-Curve)\nVana B = 0 L/min • Silindir C = 0 kN
    Adim2 : Adım 2 — EŞZAMANLI KASKAT\nSilindir A: HoldCurrent (40 mm)\nVana B: RampTo 32 L/min\nSilindir C: RampTo 18.5 kN
    Adim3 : Adım 3 — Boşaltma & Dönüş\nVana B → 0 • Silindir C → 0 • Silindir A → 0 mm

    Adim1 --> Adim2 : |Pos_A - 40| ≤ 1.0 mm\ndwell = 80 ms
    Adim2 --> Adim3 : ALL(B=32±1.8, C=18.5±1.2, t≥1.2s)\ndwell = 100 ms
    Adim3 --> Adim1 : Loop < N ise yeni Loop
    Adim3 --> [*] : Loop == N (%100.0)
```

### Bir Adımdaki Eylem Türleri (`StageAction`)

Her `CascadeStage.actions` vektörü `(controller_id, StageAction)` çiftlerinden oluşur ve adıma girildiği anda **eşzamanlı** olarak etkinleşir:

| Eylem (`StageAction`) | Parametreler | Davranış |
| :--- | :--- | :--- |
| `HoldCurrent` | — | Adıma girildiği andaki mevcut değeri sarsıntısız (bumpless) korur |
| `ConstantTarget(v)` | `f64` | Anlık sabit hedef |
| `RampTo` | `target`, `duration_s` | Mevcut değerden hedefe doğrusal rampa |
| `SCurveTo` | `target`, `max_vel`, `max_acc`, `max_jerk` | 7-segment jerk-sınırlı yumuşak konumlanma |
| `FollowCurve` | `curve` (`Waveform` / `Table` / `Formula`), `indep` | Seçilen bağımsız değişkene göre dinamik profil (`StageTime`, `TotalTime` veya `ChannelValue(ch)`) |
| `SafeIdle` | — | Kontrolcüyü `safe_output` çıkışına çeker |

### Geçiş Koşulları (`TransitionCondition`) ve Mantık Birleştirici (`LogicCombine`)

| Koşul | Parametreler | Açıklama |
| :--- | :--- | :--- |
| `ControllerTargetReached` | `controller_id`, `target`, `tolerance`, `dwell_ms` | Hedef bandında `dwell_ms` boyunca kesintisiz kalma |
| `SensorCondition` | `channel_id`, `op` (`>=`, `<=`, `InTolerance`), `target`, `dwell_ms` | Herhangi bir sensör kanalında (basınç, sıcaklık vb.) eşik koşulu |
| `StageDuration` | `seconds` | Minimum/sabit adım süresi |

- **`AllAnd` (`TÜMÜ SAĞLANINCA`):** Listedeki tüm koşulların aynı anda sağlanması gerekir.
- **`AnyOr` (`HERHANGİ BİRİ`):** Herhangi bir koşul sağlandığında hemen sonraki adıma geçilir.
- **`timeout_s`:** Belirtilen sürede koşullar sağlanmazsa `SafetyTripReason::StageTimeout` ile otomatik emniyet duruşu tetiklenir.

---

## 3. Loop Sayısı, `%` Tamamlanma ve EMA ETA

`ScenarioLoopMode`:
- `SingleRun` — `1` loop çalışır ve temiz biçimde durur.
- `FiniteLoops { count: N }` — Tam `N` loop çalıştıktan sonra `%100.0` ile tamamlanır (`completed_cleanly = true`).
- `InfiniteLoop` — Operatör durdurana veya emniyet limiti tetiklenene kadar çalışır.

### Sürekli Yüzde İlerleme Hesabı

Her adımda yalnızca adım indeksi değil, **adım içi ilerleme oranı** (`stage_progress ∈ [0, 1]`) da nominal süre ve yaklaşma oranından hesaplanır:

$$\text{completion\_pct} = \frac{\text{completed\_loops} + \frac{\text{stage\_idx} + \text{stage\_progress}}{\text{stage\_count}}}{N} \times 100$$

`ETA` (kalan tahmini süre) ise tamamlanan adımların gerçek sürelerine uygulanan **üstel hareketli ortalama (EMA)** üzerinden hesaplanır; böylece ilk adımlar hızlı/yavaş olsa bile kalan süre tahmini dinamik olarak düzeltilir.

---

## 4. Tablo Profilleri (`TableProfile`)

[`table.rs`](../crates/core-engine/src/profiles/table.rs), Excel veya metin editöründen doğrudan `CSV` / `TSV` yapıştırmayı destekler (noktalı virgül `;`, sekme `\t` ve virgül `,` ayırıcıları ile Türkçe virgüllü ondalık desteği dâhil).

| Ayar | Seçenekler | Kullanım |
| :--- | :--- | :--- |
| Enterpolasyon (`TableInterpMode`) | `StepHold` | Kademeli test adımları (ör. 10 → 20 → 30 bar) |
| | `Linear` | Üçgen/trapez parçalı doğrusal yükleme |
| | `MonotoneCubicPchip` | Aşım yapmayan yumuşak kübik profil |
| Tekrar (`TableRepeatMode`) | `OnceHoldLast` | Tablo bitince son değeri tut |
| | `Loop` | Baştan tekrar et |
| | `PingPong` | İleri-geri (simetrik yorulma) |

**Örnek CSV Yapıştırma Verisi:**
```csv
# zaman_s; kuvvet_kN
0.0; 0.0
0.5; 4.0
1.0; 9.5
1.5; 13.5
2.0; 15.0
```

---

## 5. Sıfır-Tahsisatlı Matematiksel Formül Motoru (`CompiledFormula` VM)

[`formula.rs`](../crates/core-engine/src/profiles/formula.rs), kullanıcı tarafından girilen matematiksel ifadeleri **derleme anında** sabit boyutlu bir stack-bytecode dizisine (`MAX_FORMULA_OPS = 128`, `MAX_STACK_DEPTH = 32`) çevirir. `CompiledFormula` türü `Copy` olduğu için **25 kHz** kontrol döngüsünde tek bir heap tahsisatı yapmadan nanosaniyeler içinde çalışır.

### Değişkenler ve Sabitler

| Sembol | Anlamı |
| :--- | :--- |
| `t` | Bağımsız zaman değişkeni (saniye) |
| `x` veya `konum` | Konum değeri (ör. `Ch0` gerçek ölçümü) |
| `f` veya `kuvvet` | Kuvvet değeri |
| `cycle` | Güncel çevrim/loop sayacı |
| `pi` | `3.141592653589793...` |
| `e` | `2.718281828459045...` |

### Operatör Önceliği ve Desteklenen Fonksiyonlar

1. **Tekli (Unary) Fonksiyonlar (16 adet):** `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `abs`, `sqrt`, `exp`, `ln`, `log10`, `step`, `ramp`, `tri`, `sq`, `s_curve` *(+ tekli `-`, `!`)*
2. **İkili (Binary) Operatörler:** `+`, `-`, `*`, `/`, `^` (üs alma), `min(a, b)`, `max(a, b)`
3. **Karşılaştırma:** `<`, `<=`, `>`, `>=`, `==`, `!=` (`1.0` veya `0.0` üretir)
4. **Üçlü (Ternary) Fonksiyonlar:**
   - `clamp(deger, alt, ust)` — güvenli aralık sınırlama
   - `if(kosul, dogru_deger, yanlis_deger)` — koşullu profil geçişi
5. **Feed-Forward Türevleri:** `eval_with_derivatives(vars, wrt)` merkezî sonlu farklarla otomatik `vel`, `acc` ve `jerk` türevlerini çıkarıp `PidFfController` ileri besleme terimlerine iletir.
6. **Sıfıra Bölme Koruması:** Payda `0` veya `NaN` olduğunda panic üretmeden güvenli sonlu değere döner.

### 10 Hazır Endüstriyel Formül Reçetesi

| Kullanım Amacı | `DAQstudio` Formül İfadesi |
| :--- | :--- |
| Harmonik sinüs (`2 Hz`, `15 ± 10 kN`) | `15 + 10 * sin(2 * pi * 2 * t)` |
| Faz kaymalı sıfırdan başlayan sinüs | `15 + 15 * sin(2 * pi * 0.25 * t - pi / 2)` |
| Doğrusal olmayan yay (`F = f(konum)`) | `clamp(0.45 * konum + 0.006 * konum * konum, 0, 35)` |
| Genlik modülasyonlu (beating) yorulma | `10 + (5 + 3 * sin(2 * pi * 0.1 * t)) * sin(2 * pi * 2.0 * t)` |
| Sönümlü titreşim / darbe yanıtı | `25 * exp(-0.8 * t) * sin(2 * pi * 3.0 * t)` |
| `0 → 50 mm` yumuşak S-Curve | `50 * s_curve(t / 2.0)` |
| 1 Hz üçgen dalga (`0..40 mm`) | `20 + 20 * tri(t)` |
| Koşullu ön yükleme → sinüs geçişi | `if(t < 2, 10 * ramp(t / 2), 10 + 5 * sin(2 * pi * 1 * (t - 2)))` |
| Çift frekanslı yol simülasyonu | `12 * sin(2 * pi * 0.5 * t) + 3 * sin(2 * pi * 4.5 * t)` |
| Konum bazlı valf debi karakteristiği | `clamp(1.2 * sqrt(abs(konum)) * 8, 0, 60)` |

Hazır doğrulanmış JSON örnekleri için [`examples/scenarios/`](../examples/scenarios/README.md) klasörüne bakın.
