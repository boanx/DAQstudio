pub mod hydraulic_plant;

pub use hydraulic_plant::CoupledHydraulicPlant;

use core_engine::{
    DeviceConfig, DriverCapabilityReport, DriverError, DriverState, HardwareDriver,
    IoWorkerHandle, ProcessImage, VendorKind,
};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

pub struct MockDriver {
    id: String,
}

impl Default for MockDriver {
    fn default() -> Self {
        Self::new("mock-hydraulic-rig")
    }
}

impl MockDriver {
    pub fn new(id: impl Into<String>) -> Self {
        Self { id: id.into() }
    }
}

impl HardwareDriver for MockDriver {
    fn driver_id(&self) -> &str {
        &self.id
    }

    fn vendor_kind(&self) -> VendorKind {
        VendorKind::Mock
    }

    fn probe_availability(&self) -> Result<DriverCapabilityReport, DriverError> {
        Ok(DriverCapabilityReport {
            vendor: VendorKind::Mock,
            available: true,
            state: DriverState::Running,
            protocol_summary: "Dahili Fizik Motoru (0.5 Hz – 25 kHz)".into(),
            message: "2-Eksenli servo-hidrolik simülatör ve çoklu sensör (V/mA/Ω) üreteci hazır.".into(),
        })
    }

    fn spawn_io_worker(
        &mut self,
        config: DeviceConfig,
        process_image: Arc<ProcessImage>,
        shutdown: Arc<AtomicBool>,
    ) -> Result<IoWorkerHandle, DriverError> {
        if let Some(dev) = process_image.device(config.device_index) {
            dev.set_state(DriverState::Running);
        }
        Ok(IoWorkerHandle {
            name: format!("mock-{}", self.id),
            shutdown,
            join_handle: None,
        })
    }
}
