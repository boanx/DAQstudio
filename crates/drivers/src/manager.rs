use crate::beckhoff_ads::BeckhoffAdsDriver;
use crate::delta_rmc::DeltaRmcDriver;
use crate::mock::MockDriver;
use crate::ni_daqmx::NiDaqMxDriver;
use crate::siemens_s7::SiemensS7Driver;
use core_engine::{
    DeviceConfig, DriverError, DriverState, HardwareDriver, IoWorkerHandle, ProcessImage,
    VendorKind, MAX_DEVICES,
};
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

/// Bir donanım bağlantısının canlı çalışma zamanı özeti.
#[derive(Debug, Clone, Copy, Default)]
pub struct DeviceRuntimeStatus {
    pub state: DriverState,
    pub rtt_us: u64,
    pub heartbeat_tick: u64,
    pub error_count: u64,
    pub worker_active: bool,
}

/// Aynı anda birden fazla kontrolcü / PLC / DAQ cihazı (`MAX_DEVICES = 16`)
/// ile eşzamanlı bağlantı kuran ve izole I/O iş parçacıklarını yöneten yönetici.
pub struct MultiConnectionManager {
    workers: HashMap<usize, IoWorkerHandle>,
}

impl Default for MultiConnectionManager {
    fn default() -> Self {
        Self::new()
    }
}

impl MultiConnectionManager {
    pub fn new() -> Self {
        Self {
            workers: HashMap::new(),
        }
    }

    fn build_driver(vendor: VendorKind, device_index: usize) -> Box<dyn HardwareDriver> {
        let id = format!("{vendor:?}-{device_index}");
        match vendor {
            VendorKind::Mock => Box::new(MockDriver::new(id)),
            VendorKind::DeltaRmc => Box::new(DeltaRmcDriver::new(id)),
            VendorKind::SiemensS7 => Box::new(SiemensS7Driver::new(id)),
            VendorKind::BeckhoffAds => Box::new(BeckhoffAdsDriver::new(id)),
            VendorKind::NiDaqMx => Box::new(NiDaqMxDriver::new(id)),
        }
    }

    /// Belirtilen kontrolcü için izole bir I/O bağlantısı başlatır.
    /// Aynı `device_index` zaten aktifse önce eski bağlantı temizce kapatılır.
    pub fn connect_device(
        &mut self,
        config: DeviceConfig,
        process_image: Arc<ProcessImage>,
    ) -> Result<(), DriverError> {
        if config.device_index >= MAX_DEVICES {
            return Err(DriverError::Config(format!(
                "Azami cihaz sayısı ({MAX_DEVICES}) aşıldı: {}",
                config.device_index
            )));
        }
        self.disconnect_device(config.device_index);

        let mut driver = Self::build_driver(config.vendor, config.device_index);
        let shutdown = Arc::new(AtomicBool::new(false));
        let handle = driver.spawn_io_worker(config.clone(), process_image, shutdown)?;
        self.workers.insert(config.device_index, handle);
        Ok(())
    }

    /// Tek bir cihazın bağlantısını güvenli şekilde kapatır.
    pub fn disconnect_device(&mut self, device_index: usize) {
        if let Some(mut handle) = self.workers.remove(&device_index) {
            handle.stop();
        }
    }

    /// Etkin (`enabled = true`) tüm kontrolcülere eşzamanlı olarak bağlanır.
    pub fn connect_all_enabled(
        &mut self,
        devices: &[DeviceConfig],
        process_image: Arc<ProcessImage>,
    ) -> Vec<(usize, Result<(), String>)> {
        let mut results = Vec::new();
        for cfg in devices {
            if !cfg.enabled {
                continue;
            }
            let r = self
                .connect_device(cfg.clone(), Arc::clone(&process_image))
                .map_err(|e| e.to_string());
            results.push((cfg.device_index, r));
        }
        results
    }

    /// Tüm aktif bağlantıları durdurur.
    pub fn disconnect_all(&mut self) {
        for (_, mut handle) in self.workers.drain() {
            handle.stop();
        }
    }

    pub fn is_worker_active(&self, device_index: usize) -> bool {
        self.workers.contains_key(&device_index)
    }

    pub fn active_count(&self) -> usize {
        self.workers.len()
    }

    pub fn device_runtime_status(
        &self,
        device_index: usize,
        process_image: &ProcessImage,
    ) -> DeviceRuntimeStatus {
        let worker_active = self.is_worker_active(device_index);
        if let Some(slot) = process_image.device(device_index) {
            DeviceRuntimeStatus {
                state: slot.get_state(),
                rtt_us: slot.last_rtt_us.load(std::sync::atomic::Ordering::Relaxed),
                heartbeat_tick: slot
                    .heartbeat_tick
                    .load(std::sync::atomic::Ordering::Acquire),
                error_count: slot
                    .error_count
                    .load(std::sync::atomic::Ordering::Relaxed),
                worker_active,
            }
        } else {
            DeviceRuntimeStatus {
                worker_active,
                ..Default::default()
            }
        }
    }
}

impl Drop for MultiConnectionManager {
    fn drop(&mut self) {
        self.disconnect_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::delta_rmc::MockDmcpServer;
    use crate::siemens_s7::MockS7Server;
    use std::thread;
    use std::time::{Duration, Instant};

    #[test]
    fn multi_controller_concurrent_connections_write_distinct_channels() {
        let rmc1 = MockDmcpServer::start_tcp();
        let rmc2 = MockDmcpServer::start_tcp();
        let s7 = MockS7Server::start();

        let pi = Arc::new(ProcessImage::new());
        let mut mgr = MultiConnectionManager::new();

        let mut cfg1 = DeviceConfig::new_for_vendor(0, VendorKind::DeltaRmc, 0);
        cfg1.host = rmc1.addr.ip().to_string();
        cfg1.port = rmc1.addr.port();
        cfg1.poll_hz = 50.0;

        let mut cfg2 = DeviceConfig::new_for_vendor(1, VendorKind::DeltaRmc, 4);
        cfg2.host = rmc2.addr.ip().to_string();
        cfg2.port = rmc2.addr.port();
        cfg2.poll_hz = 50.0;

        let mut cfg3 = DeviceConfig::new_for_vendor(2, VendorKind::SiemensS7, 8);
        cfg3.host = s7.addr.ip().to_string();
        cfg3.port = s7.addr.port();
        cfg3.rack = 0;
        cfg3.slot = 1;
        cfg3.poll_hz = 50.0;

        let results = mgr.connect_all_enabled(&[cfg1, cfg2, cfg3], Arc::clone(&pi));
        assert_eq!(results.len(), 3);
        assert!(results.iter().all(|(_, r)| r.is_ok()));
        assert_eq!(mgr.active_count(), 3);

        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            let st0 = mgr.device_runtime_status(0, &pi).state;
            let st1 = mgr.device_runtime_status(1, &pi).state;
            let st2 = mgr.device_runtime_status(2, &pi).state;
            if st0 == DriverState::Running
                && st1 == DriverState::Running
                && st2 == DriverState::Running
            {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }

        assert_eq!(mgr.device_runtime_status(0, &pi).state, DriverState::Running);
        assert_eq!(mgr.device_runtime_status(1, &pi).state, DriverState::Running);
        assert_eq!(mgr.device_runtime_status(2, &pi).state, DriverState::Running);

        // MockDmcpServer default %MD8.0 = 12.5, MockS7Server default DB1.DBD0 = 23.75
        assert!((pi.read_input(0).eng - 12.5).abs() < 1e-4);
        assert!((pi.read_input(4).eng - 12.5).abs() < 1e-4);
        assert!((pi.read_input(8).eng - 23.75).abs() < 1e-4);

        mgr.disconnect_all();
        assert_eq!(mgr.active_count(), 0);
    }
}
