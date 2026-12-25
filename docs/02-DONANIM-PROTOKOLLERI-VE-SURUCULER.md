# 02 — Donanım Protokolleri ve Sürücü Mimarisi

> **İlgili Kaynak Dosyaları:** [`crates/core-engine/src/hal.rs`](../crates/core-engine/src/hal.rs) · [`crates/drivers/src/registry.rs`](../crates/drivers/src/registry.rs) · [`crates/drivers/src/delta_rmc/dmcp.rs`](../crates/drivers/src/delta_rmc/dmcp.rs) · [`crates/drivers/src/siemens_s7/s7_iso.rs`](../crates/drivers/src/siemens_s7/s7_iso.rs) · [`crates/drivers/src/beckhoff_ads/mod.rs`](../crates/drivers/src/beckhoff_ads/mod.rs) · [`crates/drivers/src/ni_daqmx/loader.rs`](../crates/drivers/src/ni_daqmx/loader.rs) · [`crates/drivers/src/mock/hydraulic_plant.rs`](../crates/drivers/src/mock/hydraulic_plant.rs)

## 1. Genel Bakış: `%100 Saf Rust` + Zero-Crash Dinamik NI-DAQmx

Tüm üreticiler ortak [`HardwareDriver`](../crates/core-engine/src/hal.rs) trait'i altında soyutlanır:

| Üretici / Sürücü | Protokol | Varsayılan Port | Harici DLL / Sürücü | Uygulama Dosyası |
| :--- | :--- | :---: | :---: | :--- |
| **Mock / Simulator** | Bellek içi `CoupledHydraulicPlant` | — | **YOK** | `crates/drivers/src/mock/` |
| **Delta Motion RMC75/150/200** | DMCP (birincil) + Modbus TCP (yedek) | TCP/UDP `1324` / TCP `502` | **YOK (Saf Rust)** | `crates/drivers/src/delta_rmc/` |
| **Siemens S7-1200/1500/300/400** | ISO-on-TCP RFC 1006 + OPC UA probe | TCP `102` / TCP `4840` | **YOK (Snap7 yok)** | `crates/drivers/src/siemens_s7/` |
| **Beckhoff TwinCAT 2 / 3** | AMS/ADS TCP (`ads 0.4.4`) | TCP `48898` | **YOK (TwinCAT yok)** | `crates/drivers/src/beckhoff_ads/` |
| **NI cDAQ / mioDAQ / PCIe** | NI-DAQmx C ABI (`libloading`) | USB / Ethernet / PCIe | Runtime opsiyonel (`nicaiu.dll` / `libnidaqmx.so`) | `crates/drivers/src/ni_daqmx/` |

### `DriverState` Durum Makinesi

```mermaid
stateDiagram-v2
    [*] --> Disconnected
    Disconnected --> Connecting : spawn_io_worker()
    Connecting --> Running : İlk başarılı okuma/yazma
    Connecting --> DriverLibraryMissing : NI nicaiu.dll / .so yok
    Connecting --> Error : Ağ zaman aşımı / reddedildi
    Running --> Error : Paket hatası / bağlantı koptu
    Error --> Connecting : Otomatik yeniden bağlanma
    Running --> Disconnected : shutdown sinyali
```

---

## 2. Delta Motion RMC (RMC75 / RMC150 / RMC200)

**Harici bağımlılık:** Yok (RMCTools kurulumu gerekmez). **Kaynak:** [`dmcp.rs`](../crates/drivers/src/delta_rmc/dmcp.rs), [`modbus_map.rs`](../crates/drivers/src/delta_rmc/modbus_map.rs), [`plot_upload.rs`](../crates/drivers/src/delta_rmc/plot_upload.rs).

### DMCP (Delta Motion Control Protocol) — Port `1324`

DMCP, Delta Motion RMC kontrolcülerinin yerel ve en yüksek hızlı TCP/UDP ikili protokolüdür. İki seviyeli IEC `%MD<file>.<element>` 32-bit register adreslemesini kullanır ve tek pakette **en fazla `1 024` adet 32-bit register** (`DMCP_MAX_REGISTERS = 1024`) okuyup yazabilir.

#### Sabitler ve Fonksiyon Kodları

| Sabit | Değer | Açıklama |
| :--- | :---: | :--- |
| `DMCP_DEFAULT_PORT` | `1324` | Varsayılan TCP/UDP portu |
| `DMCP_MAGIC` | `0x00 0x02` | Protokol sihirli baytları |
| `DMCP_FC_READ_REQ` | `0x14` | Register okuma isteği |
| `DMCP_FC_READ_OK` | `0x94` | Başarılı okuma yanıtı |
| `DMCP_FC_READ_ERR` | `0x54` | Okuma hata yanıtı |
| `DMCP_FC_WRITE_REQ` | `0x15` | Register yazma isteği |
| `DMCP_FC_WRITE_OK` | `0x95` | Başarılı yazma yanıtı |
| `DMCP_FC_WRITE_ERR` | `0x55` | Yazma hata yanıtı |

#### DMCP Okuma İsteği (`0x14`) — Toplam 14 Bayt

| Bayt Aralığı | Alan | Değer / Biçim | Açıklama |
| :---: | :--- | :--- | :--- |
| `0..2` | Packet Length | `0x0C 0x00` (LE `12`) | İlk 2 bayt hariç paket uzunluğu |
| `2..4` | Magic | `0x00 0x02` | DMCP v2 başlığı |
| `4..6` | Transaction ID | `u16` (LE) | İstek/yanıt eşleştirme sayacı |
| `6` | Function Code | `0x14` | Okuma komutu |
| `7` | Byte Order | `0x00` (LSB) / `0x01` (MSB) | `DmcpByteOrder::LsbFirst` veya `MsbFirst` |
| `8..10` | File Number | `u16` | IEC `%MD<file>.<element>` dosya no |
| `10..12` | Element Offset | `u16` | Başlangıç register ofseti |
| `12..14` | Register Count | `u16` (`1..=1024`) | Okunacak 32-bit (`REAL`/`DINT`) sayısı |

#### DMCP Yazma İsteği (`0x15`) — `16 + 4 × N` Bayt

| Bayt Aralığı | Alan | Değer / Biçim |
| :---: | :--- | :--- |
| `0..2` | Packet Length | `(14 + 4 × N)` as `u16` (LE) |
| `2..4` | Magic | `0x00 0x02` |
| `4..6` | Transaction ID | `u16` (LE) |
| `6` | Function Code | `0x15` |
| `7` | Byte Order | `0x00` / `0x01` |
| `8..10` | File Number | `u16` |
| `10..12` | Element Offset | `u16` |
| `12..14` | Register Count | `u16` (`N`) |
| `14..16` | Reserved | `0x00 0x00` |
| `16..` | Payload | `N` adet 32-bit değer (`f32::to_bits()` / `u32`) |

### Modbus TCP Yedek Haritası (`Port 502`)

DMCP yerine Modbus TCP tercih edilen ortamlarda [`modbus_map.rs`](../crates/drivers/src/delta_rmc/modbus_map.rs) IEEE-754 `f32` değerlerini iki ardışık 16-bit holding register üzerinden eşler (`%MD<file>.<element>` → doğrusal register ofseti).

---

## 3. Siemens S7 PLC (S7-1200 / S7-1500 / S7-300 / S7-400)

**Harici bağımlılık:** Yok (`snap7.dll` veya `libsnap7.so` kullanılmaz). **Kaynak:** [`s7_iso.rs`](../crates/drivers/src/siemens_s7/s7_iso.rs), [`opcua_client.rs`](../crates/drivers/src/siemens_s7/opcua_client.rs).

### ISO-on-TCP (RFC 1006, Port `102`) Bağlantı Katmanları

```text
[ TPKT (4B): 0x03 0x00 <len_be> ]
  └── [ COTP CR/DT: 0xE0 Connect / 0xF0 Data ]
        └── [ S7Comm Header + Setup/Read/Write Job ]
```

#### 1. COTP Connect Request (`0xE0`) ve TSAP Hesabı

Hedef TSAP (Transport Service Access Point) rack ve slot numaralarından türetilir:

```text
dst_tsap = 0x0100 | (rack << 5) | slot
```

| PLC Modeli | Tipik Rack | Tipik Slot | `dst_tsap` |
| :--- | :---: | :---: | :---: |
| S7-1200 | `0` | `1` (veya `0`) | `0x0101` (`0x0100`) |
| S7-1500 | `0` | `1` | `0x0101` |
| S7-300 | `0` | `2` | `0x0102` |
| S7-400 | `0` | `3` | `0x0103` |

#### 2. S7Comm Setup Communication (`0xF0`) ve Bellek Alanları

Bağlantı kurulduktan sonra `s7_setup_comm(480)` ile azami PDU boyutu müzakere edilir. Desteklenen `S7Area` alanları:

| Enum | Kod | Siemens Gösterimi | Açıklama |
| :--- | :---: | :---: | :--- |
| `S7Area::Inputs` | `0x81` | `%IB / %ID` | Dijital/analog giriş imajı |
| `S7Area::Outputs` | `0x82` | `%QB / %QD` | Çıkış imajı |
| `S7Area::Merkers` | `0x83` | `%MB / %MD` | Yardımcı bellek bayrakları |
| `S7Area::DataBlock` | `0x84` | `DBn.DBDx` | Optimize edilmemiş Data Block (Big-Endian IEEE-754 `f32`) |

#### TIA Portal Hazırlık Kontrol Listesi (S7-1200 / S7-1500)

1. CPU **Properties → Protection & Security → Connection mechanisms** altında **"Permit access with PUT/GET communication from remote partner"** kutusunu işaretleyin.
2. Kullanılacak Data Block (ör. `DB1`) özelliklerinde **Attributes → Optimized block access** seçeneğini **kapatın**.
3. `DB1` içine `REAL` (32-bit Big-Endian) değişkenler ekleyin ve derleyip PLC'ye yükleyin.
4. S7-1200/1500 için `Rack = 0`, `Slot = 1` değerini girin.

### OPC UA Binary TCP Yoklaması (`Port 4840`)

[`opcua_client.rs`](../crates/drivers/src/siemens_s7/opcua_client.rs), yalnızca bağlantı doğrulama ve servis keşfi için saf Rust TCP üzerinden OPC UA `HEL` (Hello) / `ACK` çerçevesini gönderip yanıtlar.

---

## 4. Beckhoff TwinCAT 2 / 3 (AMS / ADS)

**Harici bağımlılık:** Yok (TwinCAT Runtime/IDE veya `TcAdsDll.dll` kurulumu gerekmez). **Kaynak:** [`crates/drivers/src/beckhoff_ads/`](../crates/drivers/src/beckhoff_ads/mod.rs), crate: `ads 0.4.4`.

### Varsayılan Bağlantı Parametreleri

| Parametre | Sabit / Varsayılan | Açıklama |
| :--- | :---: | :--- |
| Router Port | `ADS_ROUTER_PORT = 48898` | TwinCAT ADS TCP/IP yönlendirme portu |
| TwinCAT 3 PLC Runtime 1 | `ADS_TC3_PLC_PORT = 851` | Varsayılan `Port_851` |
| TwinCAT 2 PLC Runtime 1 | `801` | Eski TwinCAT 2 projeleri |
| NC Motion | `500` | TwinCAT NC eksen görevi |
| I/O Image (Task) | `300` | Doğrudan I/O görevi |
| Index Group (Okuma Örneği) | `0x4020` | `%MW` / `%MD` PLC bellek alanı (`offset = i * 4`) |

### TwinCAT Static Route Kurulumu (Geliştirme Aracı Olmadan)

Hedef IPC/PLC'nin `DAQstudio` bilgisayarından gelen ADS isteklerini kabul etmesi için hedef cihazda tek seferlik bir **Static Route** eklenmelidir (`C:\TwinCAT\3.1\Target\StaticRoutes.xml` veya TwinCAT System Tray → Router → Edit Routes):

```xml
<Route>
  <Name>DAQstudio-PC</Name>
  <Address>192.168.10.50</Address>   <!-- DAQstudio bilgisayarının IP'si -->
  <NetId>192.168.10.50.1.1</NetId>  <!-- Kaynak AMS NetID -->
  <Type>TCP_IP</Type>
  <Flags>64</Flags>
</Route>
```

> **Not — Doğrudan EtherCAT:** Harici `Npcap` sürücü zorunluluğunu önlemek için doğrudan ham EtherCAT katmanı ana yürütülebilir dosyaya dahil edilmemiştir; Beckhoff I/O kartları (EL3008, EL4008 vb.) TwinCAT IPC/CX PLC üzerinden sürücüsüz ADS ile okunup sürülür.

---

## 5. National Instruments — NI-DAQmx (cDAQ, mioDAQ, PCIe)

**Kaynak:** [`ffi.rs`](../crates/drivers/src/ni_daqmx/ffi.rs), [`loader.rs`](../crates/drivers/src/ni_daqmx/loader.rs), [`mod.rs`](../crates/drivers/src/ni_daqmx/mod.rs).

### Zero-Link & Zero-Crash Mimari Garantileri

NI-DAQmx kapalı kaynaklı olduğu için derleme zamanında statik veya dinamik bağlama (**`#[link(name = "nicaiu")]`**) **kesinlikle yasaktır**. Bunun yerine `libloading 0.9` ile çalışma anında dinamik olarak yüklenir:

```text
DAQstudio açılır
  └── NiDaqMxApi::load_system_default()
        ├── [Bulundu]    → 12 C ABI sembolü çözülür → NiTaskGuard ile güvenli donanım I/O
        └── [Bulunamadı] → Err(NiLoadError::LibraryNotFound)
                             → DriverState::DriverLibraryMissing
                             → Uygulama ÇÖKMEDEN Mock + RMC + S7 + ADS ile devam eder!
```

### Yüklenen NI-DAQmx C ABI Fonksiyon Tablosu

| C Sembol Adı | Rust İşaretçi Tipi | Görev |
| :--- | :--- | :--- |
| `DAQmxCreateTask` | `FnCreateTask` | Yeni donanım görevi oluştur |
| `DAQmxCreateAIVoltageChan` | `FnCreateAIVoltageChan` | Analog voltaj girişi (`±10 V`, `0..10 V`, `DAQMX_VAL_VOLTS = 10348`) |
| `DAQmxCreateAICurrentChan` | `FnCreateAICurrentChan` | Analog akım girişi (`4..20 mA`, `DAQMX_VAL_AMPS = 10342`) |
| `DAQmxCreateAIResistanceChan` | `FnCreateAIResistanceChan` | Direnç / RTD girişi (`PT100 Ω`, `DAQMX_VAL_OHMS = 10384`) |
| `DAQmxCreateAOVoltageChan` | `FnCreateAOVoltageChan` | Analog voltaj çıkışı (`AO`) |
| `DAQmxCfgSampClkTiming` | `FnCfgSampClkTiming` | Donanım örnekleme saati (`DAQMX_VAL_CONT_SAMPS = 10123`) |
| `DAQmxStartTask` | `FnStartTask` | Görevi başlat |
| `DAQmxReadAnalogF64` | `FnReadAnalogF64` | Blok halinde `f64` okuma |
| `DAQmxWriteAnalogF64` | `FnWriteAnalogF64` | `f64` çıkış yazma |
| `DAQmxStopTask` | `FnStopTask` | Görevi durdur |
| `DAQmxClearTask` | `FnClearTask` | Görev kaynağını serbest bırak |
| `DAQmxGetExtendedErrorInfo` | `FnGetExtendedErrorInfo` | NI genişletilmiş hata mesajını al |

### `NiTaskGuard` RAII Güvenlik Değişmezi

`NiDaqMxApi` struct'ında `_lib: Library` alanı **en sonda** tutulur ve `NiTaskGuard` bu struct'ı `Arc<NiDaqMxApi>` içinde taşır. Dolayısıyla `NiTaskGuard::drop()` çalıştığında:

1. Önce `DAQmxStopTask(task)` çağrılır,
2. Sonra `DAQmxClearTask(task)` çağrılır,
3. **Ancak tüm aktif görevler temizlenip `Arc` sayacı sıfıra indiğinde** `nicaiu.dll` / `libnidaqmx.so` bellekten kaldırılır.

Bu tasarım `use-after-free` ve uygulama kapanışındaki `SIGSEGV` çökmelerini yapısal olarak imkânsız kılar. Ayrıca `load_system_default()` yalnızca mutlak işletim sistemi dizinlerini tarayarak DLL hijacking saldırılarını engeller.

---

## 6. `CoupledHydraulicPlant` — 3-Aktüatörlü Fiziksel Simülatör

Donanım bağlı değilken kaskat kontrol, PID+FF tuning, kalibrasyon, kablo kopukluğu algılama ve emniyet limiti testleri için [`hydraulic_plant.rs`](../crates/drivers/src/mock/hydraulic_plant.rs) gerçekçi kuplajlı bir servo-hidrolik tezgâh simüle eder:

| Kanal | İsim | Fiziksel Büyüklük | Elektriksel Sinyal | Simüle Edilen Fiziksel Bağlantı |
| :---: | :--- | :--- | :--- | :--- |
| `Ch0` | Silindir A Konumu | Konum (`mm`) | `±10 V` | 2. derece servo-hidrolik dinamiği (ölü bölge + sönüm + viskoz sürtünme) |
| `Ch1` | Silindir C Kuvveti | Kuvvet (`kN`) | `4..20 mA` | Yay/yük sertliği + Vana B debi ve Silindir A konumundan kuplaj etkisi |
| `Ch2` | Vana B Akışı | Akış (`L/min`) | `0..10 V` | 1. derece oransal valf gecikmesi + basınç etkisi |
| `Ch3` | Hat Basıncı | Basınç (`bar`) | `4..20 mA` | `Silindir C` yükü ve `Vana B` akışından dinamik basınç üretimi |
| `Ch4` | Hidrolik Yağ Sıcaklığı | Sıcaklık (`°C`) | `PT100 Ω` | Ortam sıcaklığından yükle ısınma (IEC 60751 `Ω` ters dönüşümlü) |
| `Ch5` | Valf Akımı | Akım (`mA`) | `4..20 mA` | Oransal bobin sürücü geri beslemesi |
| `Ch6` | Besleme Voltajı | Voltaj (`V`) | `0..10 V` | `24 V DC` ölçekli referans sinyali |
| `Ch7` | RTD Referans Direnci | Direnç (`Ω`) | `PT100 Ω` | Doğrudan ham direnç izleme kanalı |
