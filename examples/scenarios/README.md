# Örnek Kaskat Test Senaryoları

Bu klasördeki JSON dosyaları `crates/core-engine/tests/example_scenarios.rs` entegrasyon testi tarafından otomatik olarak `CascadeScenario` şemasına göre doğrulanır ve derlenen `CompiledFormula` / `PchipCurve` önbellekleri test edilir.

## Kullanım

1. `DAQstudio.exe` (veya Linux'ta `./DAQstudio`) uygulamasının yanındaki `./scenarios/` klasörüne istediğiniz JSON dosyasını kopyalayın.
2. Uygulamada **Admin** modunu açın (varsayılan PIN: `1234`).
3. **Kaskat & Eğri Editörü** ekranında **Senaryo Yükle (JSON)** düğmesiyle dosyayı seçin.
4. **Operatör** ekranına dönüp **Başlat** ile çalıştırın; `%` ilerleme çubuğu, aktif loop sayacı (`k / N`) ve ETA canlı olarak güncellenir.

## Senaryo Özeti

| Dosya | Eksen Modu | Döngü | Hız | Açıklama |
| :--- | :--- | :---: | :---: | :--- |
| [`01_kaskat_silindir_vana_kuvvet.json`](01_kaskat_silindir_vana_kuvvet.json) | `Konum - Zaman` | `5` | `20 Hz` | **Silindir A → (Vana B + Silindir C)**: A `40 mm`'ye S-Curve ile gidip tutarken B `35 L/min` ve C `18 kN`'a eşzamanlı rampalanır. |
| [`02_konum_kuvvet_histerezis_yay.json`](02_konum_kuvvet_histerezis_yay.json) | `Konum - Kuvvet` | `3` | `100 Hz` | **F = f(Konum)**: Silindir C kuvvet hedefi `ChannelValue(0)` üzerinden gerçek zamanlı formülle (`clamp(0.45 * konum + 0.006 * konum * konum, 0, 35)`) hesaplanır. |
| [`03_yorulma_sinus_tablo_1000_cevrim.json`](03_yorulma_sinus_tablo_1000_cevrim.json) | `Kuvvet - Zaman` | `1000` | `500 Hz` | **PCHIP Tablo + Sinüs Yorulma**: Monoton kübik tablo ile ön yükleme sonrası `15 ± 10 kN` `2 Hz` sinüs yorulma çevrimi ve sensör koşullu boşaltma. |
