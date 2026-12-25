use crate::beckhoff_ads::BeckhoffAdsDriver;
use crate::delta_rmc::DeltaRmcDriver;
use crate::mock::MockDriver;
use crate::ni_daqmx::NiDaqMxDriver;
use crate::siemens_s7::SiemensS7Driver;
use core_engine::{DriverCapabilityReport, HardwareDriver};

/// Tüm desteklenen donanım sürücülerini sorgulayıp raporlayan merkezi kayıt defteri.
pub struct DriverRegistry {
    drivers: Vec<Box<dyn HardwareDriver>>,
}

impl Default for DriverRegistry {
    fn default() -> Self {
        Self::new_default()
    }
}

impl DriverRegistry {
    pub fn new_default() -> Self {
        Self {
            drivers: vec![
                Box::new(MockDriver::default()),
                Box::new(DeltaRmcDriver::default()),
                Box::new(SiemensS7Driver::default()),
                Box::new(BeckhoffAdsDriver::default()),
                Box::new(NiDaqMxDriver::default()),
            ],
        }
    }

    /// Hiçbir sürücü eksikliğinde çökmeden tüm donanım yeteneklerini raporlar.
    pub fn probe_all(&self) -> Vec<DriverCapabilityReport> {
        self.drivers
            .iter()
            .filter_map(|d| d.probe_availability().ok())
            .collect()
    }
}
