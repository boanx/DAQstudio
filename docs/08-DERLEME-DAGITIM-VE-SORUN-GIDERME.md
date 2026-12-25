# 08 — Derleme, Taşınabilir Dağıtım, CI/CD ve Sorun Giderme

> **İlgili Kaynak Dosyaları:** [`.cargo/config.toml`](../.cargo/config.toml) · [`.github/workflows/ci-release.yml`](../.github/workflows/ci-release.yml) · [`bins/daqstudio/src/main.rs`](../bins/daqstudio/src/main.rs)

## 1. Windows İçin Tek Taşınabilir `DAQstudio.exe` Üretimi

[`.cargo/config.toml`](../.cargo/config.toml) dosyası Windows hedefleri için C çalışma zamanını statik olarak bağlar (`+crt-static`):

```toml
[target.x86_64-pc-windows-msvc]
rustflags = ["-C", "target-feature=+crt-static"]

[target.x86_64-pc-windows-gnu]
rustflags = ["-C", "target-feature=+crt-static"]
```

### Yöntem A — GitHub Actions (Önerilen, Otomatik)
Depoya `v*` biçiminde bir sürüm etiketi (`git tag -a v0.1.0 -m "..." && git push origin v0.1.0`) gönderildiğinde [`.github/workflows/ci-release.yml`](../.github/workflows/ci-release.yml) otomatik olarak hem Windows `DAQstudio.exe` hem Linux `DAQstudio-linux-x86_64` dosyalarını SHA-256 özetleriyle birlikte **GitHub Releases** sayfasına yayımlar.

### Yöntem B — Windows Makinede Yerel Derleme
```powershell
rustup target add x86_64-pc-windows-msvc
cargo build --release --locked --target x86_64-pc-windows-msvc --bin DAQstudio
.\target\x86_64-pc-windows-msvc\release\DAQstudio.exe --self-test
```

### Yöntem C — Linux Üzerinden `cargo-xwin` Çapraz Derleme
```bash
cargo install cargo-xwin
cargo xwin build --release --target x86_64-pc-windows-msvc --bin DAQstudio
```

---

## 2. Linux `x86_64` Derleme

Ubuntu/Debian sistemlerde yalnızca derleme anında GUI başlık dosyaları gereklidir:

```bash
sudo apt-get update && sudo apt-get install -y \
  libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev \
  libxi-dev libxrandr-dev libgl1-mesa-dev pkg-config

cargo test --workspace --locked
cargo build --release --locked --bin DAQstudio
./target/release/DAQstudio --self-test
```

---

## 3. Taşınabilir Çalışma Klasörü Düzeni

`DAQstudio.exe` USB bellekten veya herhangi bir yerel klasörden kurulum gerektirmeden çalıştırılır; ilk açılışta kendi yanında üç alt klasör oluşturur:

```text
C:\TestIstasyonu\DAQstudio\
├── DAQstudio.exe                  # Tek taşınabilir çalıştırılabilir dosya
├── config\
│   └── security.toml              # Argon2id Admin PIN özeti ve oto-kilit süresi
├── scenarios\
│   └── *.json                     # Kaydedilmiş / içe aktarılmış kaskat senaryoları
└── logs\
    └── session_live\
        ├── part_000000.parquet    # Zstd-3 sıkıştırmalı 38 sütunlu ölçüm verisi
        └── wal_*.arrows           # Çökme korumalı Arrow IPC WAL günlüğü
```

---

## 4. Bağımlılık Denetimi ve `--self-test` Doğrulaması

### Linux (`ldd`)
```bash
ldd ./target/release/DAQstudio
```
Beklenen çıktı yalnızca temel sistem kütüphaneleridir (`linux-vdso.so.1`, `libgcc_s.so.1`, `libm.so.6`, `libc.so.6`, `/lib64/ld-linux-x86-64.so.2`). `libnidaqmx`, `libsnap7`, `libzstd`, `libpython`, `libwebkit` **kesinlikle görünmemelidir**.

### Windows (`dumpbin`)
```powershell
dumpbin /dependents .\target\x86_64-pc-windows-msvc\release\DAQstudio.exe
```
`VCRUNTIME140.dll`, `MSVCP140.dll`, `nicaiu.dll` veya `snap7.dll` listelenmemelidir (yalnızca `kernel32.dll`, `user32.dll`, `gdi32.dll`, `ws2_32.dll`, `opengl32.dll` gibi çekirdek Windows bileşenleri bulunur).

### Başsız Öz-Test (`--self-test`)
Uygulama `DAQstudio --self-test` parametresiyle çalıştırıldığında GUI açmadan 7 kritik kontrolü sırayla doğrular ve hata varsa sıfır olmayan çıkış kodu döndürür:
1. `Argon2id` RBAC doğrulaması (yanlış PIN reddi, `1234` kabulü)
2. Elektriksel kalibrasyon (`±10 V`, `4..20 mA` kablo kopukluğu, `PT100 Ω` + `80 °C` limit)
3. `PCHIP` tablo enterpolasyonu ve sıfır-tahsisatlı `CompiledFormula` VM
4. 5 donanım sürücüsünün çökmeden yoklanması (`DriverLibraryMissing` toleransı)
5. 3-aktüatörlü `Silindir A → (Vana B + Silindir C)` kaskad senaryosunun `2/2` loop `%100.0` ile tamamlanması
6. Zstd Parquet dosyasının geri okunması (`560` satır, `38` sütun, monotonik zaman damgası)
7. Kontrolcü emniyet limiti aşımında (`15.00 mm`) otomatik durdurma ve `FirstOutTripRecord` mandallaması

---

## 5. Saha ve Gerçek Zamanlı Performans İpuçları

- **Windows Güç Planı:** `Yüksek Performans` (High Performance) veya `Nihai Performans` planını seçin; CPU frekans düşürmeyi (power throttling) ve ağ kartı güç tasarrufunu (*Energy-Efficient Ethernet*) kapatın.
- **Ethernet Ağ Kartı:** `10 kHz` ve üzeri çevrimlerde USB-Ethernet adaptörleri yerine doğrudan PCIe Gigabit ağ kartı ve yönetilmeyen/düşük gecikmeli endüstriyel switch kullanın.
- **Antivirüs İstisnası:** `./logs/` klasörünü gerçek zamanlı antivirüs taramasından hariç tutun; aksi hâlde Parquet flush sırasında yapay disk gecikmesi oluşabilir.

---

## 6. Sorun Giderme Matrisi

| Belirti | Olası Neden | Çözüm |
| :--- | :--- | :--- |
| NI donanımı `DriverLibraryMissing` görünüyor | Sistemde NI-DAQmx Runtime kurulu değil | Uygulama diğer sürücüler ve simülatörle normal çalışır. Gerçek cDAQ/mioDAQ için resmi NI-DAQmx Runtime kurun (`DAQstudio` yeniden derleme gerektirmez). |
| Siemens S7-1200/1500 bağlantı reddediliyor | PUT/GET kapalı veya Optimize DB aktif | TIA Portal'da **Permit PUT/GET** açın, Data Block'ta **Optimized block access** kapatın (`Rack=0, Slot=1`). |
| Beckhoff ADS `Target port/route` hatası | TwinCAT Static Route eksik | Hedef PLC'de `DAQstudio` bilgisayarının IP + NetID bilgisini `StaticRoutes.xml` içine ekleyin (`TCP 48898`). |
| Delta Motion DMCP `TransactionMismatch` veya byte sırası ters | Yanlış `DmcpByteOrder` seçimi | `DmcpByteOrder::LsbFirst` (RMC75/150/200 varsayılan) ayarını kontrol edin. |
| `4..20 mA` sensörde sürekli `Kablo Kopuk` (`WireBreak`) | Akım `< 3.6 mA` veya şönt direnç hatası | Kablaj/besleme `24 V DC` kontrolü yapın; test sırasında `Ch1` sensör bağlantısını doğrulayın. |
| Yüksek frekansta (`≥ 5 kHz`) `loop_jitter_us` yüksek | Arka plan antivirüs / güç tasarrufu / sanal makine | Yüksek Performans güç planını açın, `./logs/` dizinini antivirüs dışı bırakın, gerçek Ethernet NIC kullanın. |
| Admin PIN unutuldu | `./config/security.toml` özel PIN içeriyor | Uygulamayı kapatıp `./config/security.toml` dosyasını silin (ilk açılışta varsayılan `1234` yeniden oluşturulur). |
