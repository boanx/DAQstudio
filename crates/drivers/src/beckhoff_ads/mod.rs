pub mod ads_client;

pub use ads_client::{AdsDriverError, BeckhoffAdsClient, ADS_ROUTER_PORT, ADS_TC3_PLC_PORT};

use core_engine::{
    ClockSync, DeviceConfig, DriverCapabilityReport, DriverError, DriverState, HardwareDriver,
    IoWorkerHandle, ProcessImage, SensorFault, VendorKind,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

pub struct BeckhoffAdsDriver {
    id: String,
}

impl Default for BeckhoffAdsDriver {
    fn default() -> Self {
        Self::new("beckhoff-ads-primary")
    }
}

impl BeckhoffAdsDriver {
    pub fn new(id: impl Into<String>) -> Self {
        Self { id: id.into() }
    }
}

impl HardwareDriver for BeckhoffAdsDriver {
    fn driver_id(&self) -> &str {
        &self.id
    }

    fn vendor_kind(&self) -> VendorKind {
        VendorKind::BeckhoffAds
    }

    fn probe_availability(&self) -> Result<DriverCapabilityReport, DriverError> {
        Ok(DriverCapabilityReport {
            vendor: VendorKind::BeckhoffAds,
            available: true,
            state: DriverState::Disconnected,
            protocol_summary: "Saf Rust TwinCAT ADS/AMS (TCP 48898, ads crate)".into(),
            message: "TwinCAT veya TcAdsDll.dll kurulumu gerektirmez. Doğrudan AMS yönlendirmeli okuma/yazma hazır.".into(),
        })
    }

    fn spawn_io_worker(
        &mut self,
        config: DeviceConfig,
        process_image: Arc<ProcessImage>,
        shutdown: Arc<AtomicBool>,
    ) -> Result<IoWorkerHandle, DriverError> {
        let name = format!("io-ads-{}", config.device_index);
        let worker_name = name.clone();
        let stop = Arc::clone(&shutdown);

        let jh = thread::Builder::new()
            .name(name)
            .spawn(move || {
                let clock = ClockSync::start_now();
                let period = Duration::from_secs_f64((1.0 / config.poll_hz.max(0.5)).max(0.002));
                if let Some(dev) = process_image.device(config.device_index) {
                    dev.set_state(DriverState::Connecting);
                }

                let mut client_opt = BeckhoffAdsClient::connect(
                    &config.host,
                    ADS_ROUTER_PORT,
                    &config.ams_net_id,
                    config.port,
                    Duration::from_millis(500),
                )
                .ok();

                while !stop.load(Ordering::Acquire) {
                    let t0 = Instant::now();
                    if let Some(client) = &client_opt {
                        let mut ok_any = false;
                        let (ts, _) = clock.now_sample();
                        if config.channel_mappings.is_empty() {
                            for i in 0..4usize {
                                if let Ok(v) = client.read_f32(0x4020, (i * 4) as u32) {
                                    ok_any = true;
                                    process_image.write_input(
                                        config.channel_offset + i,
                                        v as f64,
                                        v as f64,
                                        ts,
                                        SensorFault::None,
                                    );
                                }
                            }
                        } else {
                            for (i, cal) in config.channel_mappings.iter().enumerate() {
                                if !cal.is_output {
                                    if let Ok(v) = client.read_f32(0x4020, (i * 4) as u32) {
                                        ok_any = true;
                                        let (eng, fault) = cal.apply_raw_to_eng(v as f64);
                                        process_image.write_input(
                                            cal.channel_id,
                                            v as f64,
                                            eng,
                                            ts,
                                            fault,
                                        );
                                    }
                                }
                            }
                        }
                        if ok_any {
                            if let Some(dev) = process_image.device(config.device_index) {
                                dev.set_running(t0.elapsed().as_micros() as u64);
                            }
                        } else {
                            if let Some(dev) = process_image.device(config.device_index) {
                                dev.record_error();
                                dev.set_state(DriverState::Degraded);
                            }
                            client_opt = None;
                        }
                    } else {
                        thread::sleep(Duration::from_millis(500));
                        client_opt = BeckhoffAdsClient::connect(
                            &config.host,
                            ADS_ROUTER_PORT,
                            &config.ams_net_id,
                            config.port,
                            Duration::from_millis(500),
                        )
                        .ok();
                        for cal in &config.channel_mappings {
                            if !cal.is_output {
                                let (ts, _) = clock.now_sample();
                                process_image.write_input(
                                    cal.channel_id,
                                    0.0,
                                    0.0,
                                    ts,
                                    SensorFault::HardwareOffline,
                                );
                            }
                        }
                    }
                    let elapsed = t0.elapsed();
                    if elapsed < period {
                        thread::sleep(period - elapsed);
                    }
                }
                if let Some(dev) = process_image.device(config.device_index) {
                    dev.set_state(DriverState::Disconnected);
                }
            })
            .map_err(DriverError::Io)?;

        Ok(IoWorkerHandle {
            name: worker_name,
            shutdown,
            join_handle: Some(jh),
        })
    }
}
