# Güvenlik ve Endüstriyel Emniyet Politikası (SECURITY)

**DAQstudio**, endüstriyel hidrolik/pnömatik/elektromekanik test tezgâhlarında doğrudan aktüatör sürme ve yüksek frekanslı veri toplama amacıyla tasarlanmıştır. Bu belge yazılım güvenliği, kütüphane yükleme güvenliği, ağ izolasyonu ve fonksiyonel emniyet önlemlerini açıklar.

## 1. Desteklenen Sürümler

| Sürüm | Güvenlik Güncellemesi |
| :--- | :--- |
| `0.1.x` | Aktif destek altında |

## 2. Güvenlik Açığı Bildirimi

Lütfen keşfedilen güvenlik veya emniyet açıklarını herkese açık Issue olarak **bildirmeyin**. Depo sahibine doğrudan özel kanal üzerinden veya GitHub Security Advisory (özel bildirim) mekanizmasıyla ulaşın.

## 3. Kimlik Doğrulama ve Rol Bazlı Erişim (RBAC)

- **Varsayılan Operatör Modu:** Uygulama açılışta her zaman en az yetkili **Operatör** modunda başlar. Donanım adresleri, kalibrasyon eğrileri, blok diyagramı, PID/Feed-Forward ayarları ve güvenlik limitleri kilitlidir.
- **Argon2id PIN Doğrulaması:** Admin PIN değeri düz metin olarak **asla** saklanmaz. Saf Rust `argon2` (`Argon2id`) algoritması ile özetlenerek `./config/security.toml` dosyasına yazılır.
- **Varsayılan PIN Rotasyonu:** İlk kurulumdaki varsayılan PIN (`1234`) yalnızca devreye alma kolaylığı içindir. Saha ortamına alınmadan önce **Admin** menüsünden mutlaka değiştirilmelidir.
- **Otomatik Kilitleme:** Admin oturumu `15` dakikalık kullanıcı hareketsizliği sonrasında otomatik olarak Operatör moduna geri döner.

## 4. Dinamik Kütüphane Yükleme Güvenliği (DLL Hijacking Önlemi)

NI-DAQmx (`nicaiu.dll` / `libnidaqmx.so`) kapalı kaynaklı olduğu için derleme zamanında statik veya dinamik olarak linklenmez (`#[link]` yasaktır). Çalışma anındaki `libloading` yükleyicisi ([`NiDaqMxApi::load_system_default`](crates/drivers/src/ni_daqmx/loader.rs)) şu kurallara uyar:

1. **Çalışma dizini (CWD) araması yapılmaz:** Saldırganın `DAQstudio.exe` yanına sahte bir `nicaiu.dll` koyarak kod çalıştırması engellenir; yalnızca işletim sisteminin mutlak güvenilir sistem yolları (`System32`, resmi NI kurulum dizinleri, Linux `/usr/lib/...`) denenir.
2. **Bellekten erken düşürme engeli (Use-After-Free önlemi):** [`NiTaskGuard`](crates/drivers/src/ni_daqmx/loader.rs) her aktif NI görevinde `Arc<NiDaqMxApi>` tutar; `_lib` alanı struct sonunda tutulduğundan `DAQmxStopTask` ve `DAQmxClearTask` tamamlanmadan paylaşımlı kütüphane bellekten kaldırılamaz.
3. **Zero-Crash:** NI sürücüsü kurulu olmayan sistemlerde uygulama çökmeden `DriverLibraryMissing` durumunu raporlar ve diğer protokoller ile simülatörle çalışmaya devam eder.

## 5. Endüstriyel Ağ Güvenliği (PLC / Kontrolcü Alt Ağı)

Aşağıdaki endüstriyel protokoller tasarım gereği şifrelemesiz TCP/UDP üzerinde çalışır:

| Protokol | Varsayılan Port | Önerilen Ağ Önlemi |
| :--- | :--- | :--- |
| Delta Motion DMCP | TCP/UDP `1324` | Yalıtılmış OT VLAN / doğrudan patch kablo |
| Modbus TCP | TCP `502` | Güvenlik duvarında yalnızca DAQ bilgisayarına izin |
| Siemens S7 ISO-on-TCP | TCP `102` | Ayrı OT alt ağı; TIA Portal'da sınırlı DB erişimi |
| OPC UA (yoklama) | TCP `4840` | Üretimde güvenlik politikası (Sign & Encrypt) tercih edilmeli |
| Beckhoff ADS | TCP `48898` | Sabit AMS Static Route tanımlaması (yalnızca tek kaynak IP) |

- DAQ bilgisayarını kurumsal ağ/internete doğrudan açmak yerine **çift Ethernet arayüzü** (NIC 1: yalıtılmış OT ağı, NIC 2: opsiyonel kurumsal veri aktarımı) kullanın.

## 6. Fonksiyonel Emniyet Uyarısı

> **KRİTİK UYARI:** `DAQstudio` bir yazılımsal test otomasyon ve kontrol arayüzüdür; **SIL / PL sertifikalı donanımsal emniyet rölesinin (Safety PLC / hard-wired E-Stop) yerine geçmez.**

- Her kontrolcü ve sensör için yazılım içi `[operating_min .. operating_max]`, `max_following_error`, kablo kopukluğu (`4..20 mA < 3.6 mA`) ve **1-tick `FirstOutTripRecord`** otomatik durdurma mekanizmaları mevcuttur.
- Buna rağmen hidrolik güç ünitesi ana beslemesi, acil stop mantar butonları ve mekanik strok sınır anahtarları **mutlaka donanımsal olarak** kablolanmalıdır.
