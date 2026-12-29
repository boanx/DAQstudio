use crate::calibration::ChannelCalibration;
use crate::ipc::ProcessImage;
use crate::quantities::{MeasurementUnit, PhysicalQuantity};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::thread::JoinHandle;
use thiserror::Error;

/// Desteklenen donanım üretici/sürücü türleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VendorKind {
    Mock,
    DeltaRmc,
    SiemensS7,
    BeckhoffAds,
    NiDaqMx,
}

impl VendorKind {
    pub fn display_name(&self) -> &'static str {
        match self {
            VendorKind::Mock => "Sanal Hidrolik Simülatör (Mock)",
            VendorKind::DeltaRmc => "Delta Motion RMC (DMCP/Modbus)",
            VendorKind::SiemensS7 => "Siemens S7 PLC (ISO-on-TCP / OPC UA)",
            VendorKind::BeckhoffAds => "Beckhoff TwinCAT (ADS/AMS)",
            VendorKind::NiDaqMx => "NI cDAQ / mioDAQ (Dinamik nicaiu.dll)",
        }
    }
}

impl fmt::Display for VendorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.display_name())
    }
}

/// Bir sürücü işçisinin canlı çalışma durumu.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum DriverState {
    #[default]
    Disconnected = 0,
    Connecting = 1,
    Running = 2,
    Degraded = 3,
    /// Örn: sistemde nicaiu.dll / libnidaqmx.so kurulu değil (çökme yok!).
    DriverLibraryMissing = 4,
    Faulted = 5,
}

impl DriverState {
    pub fn from_code(code: u8) -> Self {
        match code {
            0 => DriverState::Disconnected,
            1 => DriverState::Connecting,
            2 => DriverState::Running,
            3 => DriverState::Degraded,
            4 => DriverState::DriverLibraryMissing,
            _ => DriverState::Faulted,
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            DriverState::Disconnected => "Bağlı Değil",
            DriverState::Connecting => "Bağlanıyor",
            DriverState::Running => "Çalışıyor",
            DriverState::Degraded => "Gecikmeli / Bozulmuş",
            DriverState::DriverLibraryMissing => "Sürücü DLL Eksik (Güvenli Mod)",
            DriverState::Faulted => "Hata",
        }
    }
}

/// Kanal tanımlayıcı metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelDescriptor {
    pub channel_id: usize,
    pub name: String,
    pub quantity: PhysicalQuantity,
    pub unit: MeasurementUnit,
    pub is_output: bool,
    pub address: String,
}

/// Sürücü bağlantı ve adres yapılandırması.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceConfig {
    pub device_index: usize,
    pub name: String,
    pub vendor: VendorKind,
    pub host: String,
    pub port: u16,
    pub poll_hz: f64,
    /// Siemens Rack/Slot veya RMC UDP/TCP seçimi için ek parametreler.
    pub rack: u8,
    pub slot: u8,
    pub ams_net_id: String,
    pub ni_device_name: String,
    pub use_udp: bool,
    pub enabled: bool,
    /// Paylaşımlı 64-kanallı ProcessImage üzerinde bu cihazın başlangıç kanal ofseti.
    #[serde(default)]
    pub channel_offset: usize,
    pub channel_mappings: Vec<ChannelCalibration>,
}

impl DeviceConfig {
    pub fn default_mock() -> Self {
        Self {
            device_index: 0,
            name: "Dahili 2-Eksen Servo-Hidrolik Simülatör".into(),
            vendor: VendorKind::Mock,
            host: "127.0.0.1".into(),
            port: 0,
            poll_hz: crate::DEFAULT_LOOP_HZ,
            rack: 0,
            slot: 1,
            ams_net_id: "192.168.1.50.1.1".into(),
            ni_device_name: "cDAQ1Mod1".into(),
            use_udp: false,
            enabled: true,
            channel_offset: 0,
            channel_mappings: ChannelCalibration::default_channel_set(),
        }
    }

    pub fn default_delta_rmc() -> Self {
        Self {
            device_index: 1,
            name: "Delta Motion RMC150E / RMC200".into(),
            vendor: VendorKind::DeltaRmc,
            host: "192.168.0.10".into(),
            port: 1324,
            poll_hz: 100.0,
            rack: 0,
            slot: 0,
            ams_net_id: String::new(),
            ni_device_name: String::new(),
            use_udp: false,
            enabled: false,
            channel_offset: 12,
            channel_mappings: Vec::new(),
        }
    }

    pub fn default_siemens_s7() -> Self {
        Self {
            device_index: 2,
            name: "Siemens S7-1500 PLC".into(),
            vendor: VendorKind::SiemensS7,
            host: "192.168.0.20".into(),
            port: 102,
            poll_hz: 50.0,
            rack: 0,
            slot: 1,
            ams_net_id: String::new(),
            ni_device_name: String::new(),
            use_udp: false,
            enabled: false,
            channel_offset: 20,
            channel_mappings: Vec::new(),
        }
    }

    pub fn default_beckhoff_ads() -> Self {
        Self {
            device_index: 3,
            name: "Beckhoff CX / TwinCAT 3".into(),
            vendor: VendorKind::BeckhoffAds,
            host: "192.168.0.30".into(),
            port: 851,
            poll_hz: 100.0,
            rack: 0,
            slot: 0,
            ams_net_id: "192.168.0.30.1.1".into(),
            ni_device_name: String::new(),
            use_udp: false,
            enabled: false,
            channel_offset: 28,
            channel_mappings: Vec::new(),
        }
    }

    pub fn default_ni_daqmx() -> Self {
        Self {
            device_index: 4,
            name: "NI cDAQ / mioDAQ".into(),
            vendor: VendorKind::NiDaqMx,
            host: "local".into(),
            port: 0,
            poll_hz: 1000.0,
            rack: 0,
            slot: 0,
            ams_net_id: String::new(),
            ni_device_name: "cDAQ1Mod1".into(),
            use_udp: false,
            enabled: true,
            channel_offset: 36,
            channel_mappings: Vec::new(),
        }
    }

    pub fn new_for_vendor(device_index: usize, vendor: VendorKind, channel_offset: usize) -> Self {
        let mut cfg = match vendor {
            VendorKind::Mock => Self::default_mock(),
            VendorKind::DeltaRmc => Self::default_delta_rmc(),
            VendorKind::SiemensS7 => Self::default_siemens_s7(),
            VendorKind::BeckhoffAds => Self::default_beckhoff_ads(),
            VendorKind::NiDaqMx => Self::default_ni_daqmx(),
        };
        cfg.device_index = device_index;
        cfg.channel_offset = channel_offset;
        cfg.enabled = true;
        cfg.name = format!("{} #{}", match vendor {
            VendorKind::Mock => "Simülatör",
            VendorKind::DeltaRmc => "Delta RMC",
            VendorKind::SiemensS7 => "Siemens S7",
            VendorKind::BeckhoffAds => "Beckhoff ADS",
            VendorKind::NiDaqMx => "NI-DAQmx",
        }, device_index + 1);
        cfg
    }
}

/// Sürücü kullanılabilirlik raporu (`probe_availability`).
#[derive(Debug, Clone)]
pub struct DriverCapabilityReport {
    pub vendor: VendorKind,
    pub available: bool,
    pub state: DriverState,
    pub protocol_summary: String,
    pub message: String,
}

#[derive(Debug, Error)]
pub enum DriverError {
    #[error("Sürücü kütüphanesi bulunamadı: {0}")]
    LibraryMissing(String),
    #[error("Bağlantı hatası: {0}")]
    Connection(String),
    #[error("Protokol hatası: {0}")]
    Protocol(String),
    #[error("Yapılandırma hatası: {0}")]
    Config(String),
    #[error("G/Ç hatası: {0}")]
    Io(#[from] std::io::Error),
}

/// İzole I/O işçi thread tutucusu.
pub struct IoWorkerHandle {
    pub name: String,
    pub shutdown: Arc<AtomicBool>,
    pub join_handle: Option<JoinHandle<()>>,
}

impl IoWorkerHandle {
    pub fn stop(&mut self) {
        self.shutdown
            .store(true, std::sync::atomic::Ordering::Release);
        if let Some(h) = self.join_handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for IoWorkerHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Tüm donanım sürücülerinin (Mock, Delta RMC, Siemens S7, Beckhoff ADS, NI-DAQmx) uyguladığı ortak HAL trait'i.
pub trait HardwareDriver: Send + 'static {
    fn driver_id(&self) -> &str;
    fn vendor_kind(&self) -> VendorKind;
    fn probe_availability(&self) -> Result<DriverCapabilityReport, DriverError>;
    fn spawn_io_worker(
        &mut self,
        config: DeviceConfig,
        process_image: Arc<ProcessImage>,
        shutdown: Arc<AtomicBool>,
    ) -> Result<IoWorkerHandle, DriverError>;
}
