pub mod opcua_client;
pub mod s7_iso;

pub use opcua_client::{probe_opcua_endpoint, OpcUaHelloProbe};
pub use s7_iso::{MockS7Server, S7Area, S7Error, S7IsoClient, S7_DEFAULT_PORT};

use core_engine::{
    ClockSync, DeviceConfig, DriverCapabilityReport, DriverError, DriverState, HardwareDriver,
    IoWorkerHandle, ProcessImage, SensorFault, VendorKind,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

pub struct SiemensS7Driver {
    id: String,
}

impl Default for SiemensS7Driver {
    fn default() -> Self {
        Self::new("siemens-s7-primary")
    }
}

impl SiemensS7Driver {
    pub fn new(id: impl Into<String>) -> Self {
        Self { id: id.into() }
    }
}

impl HardwareDriver for SiemensS7Driver {
    fn driver_id(&self) -> &str {
        &self.id
    }

    fn vendor_kind(&self) -> VendorKind {
        VendorKind::SiemensS7
    }

    fn probe_availability(&self) -> Result<DriverCapabilityReport, DriverError> {
        Ok(DriverCapabilityReport {
            vendor: VendorKind::SiemensS7,
            available: true,
            state: DriverState::Disconnected,
            protocol_summary: "Saf Rust ISO-on-TCP / RFC1006 (Port 102) + OPC UA (4840)".into(),
            message: "Snap7.dll veya TIA Portal gerektirmez. S7-300/400/1200/1500 DB/I/Q/M erişimi hazır.".into(),
        })
    }

    fn spawn_io_worker(
        &mut self,
        config: DeviceConfig,
        process_image: Arc<ProcessImage>,
        shutdown: Arc<AtomicBool>,
    ) -> Result<IoWorkerHandle, DriverError> {
        let name = format!("io-s7-{}", config.device_index);
        let stop = Arc::clone(&shutdown);
        let worker_name = name.clone();

        let jh = thread::Builder::new()
            .name(name)
            .spawn(move || {
                let addr = format!("{}:{}", config.host, config.port);
                let period = Duration::from_secs_f64((1.0 / config.poll_hz.max(0.5)).max(0.005));
                let clock = ClockSync::start_now();
                if let Some(dev) = process_image.device(config.device_index) {
                    dev.set_state(DriverState::Connecting);
                }

                let mut client_opt =
                    S7IsoClient::connect(&addr, config.rack, config.slot, Duration::from_millis(500)).ok();

                while !stop.load(Ordering::Acquire) {
                    let t0 = Instant::now();
                    if let Some(client) = &mut client_opt {
                        match client.read_bytes(S7Area::DataBlock, 1, 0, 16) {
                            Ok(bytes) => {
                                let (ts, _) = clock.now_sample();
                                let rtt_us = t0.elapsed().as_micros() as u64;
                                if let Some(dev) = process_image.device(config.device_index) {
                                    dev.set_running(rtt_us);
                                }
                                if config.channel_mappings.is_empty() {
                                    let count = bytes.len() / 4;
                                    for i in 0..count {
                                        let off = i * 4;
                                        let v = f32::from_be_bytes([
                                            bytes[off],
                                            bytes[off + 1],
                                            bytes[off + 2],
                                            bytes[off + 3],
                                        ]) as f64;
                                        process_image.write_input(
                                            config.channel_offset + i,
                                            v,
                                            v,
                                            ts,
                                            SensorFault::None,
                                        );
                                    }
                                } else {
                                    for (i, cal) in config.channel_mappings.iter().enumerate() {
                                        if !cal.is_output {
                                            let off = i * 4;
                                            if off + 4 <= bytes.len() {
                                                let v = f32::from_be_bytes([
                                                    bytes[off],
                                                    bytes[off + 1],
                                                    bytes[off + 2],
                                                    bytes[off + 3],
                                                ]) as f64;
                                                let (eng, fault) = cal.apply_raw_to_eng(v);
                                                process_image.write_input(
                                                    cal.channel_id,
                                                    v,
                                                    eng,
                                                    ts,
                                                    fault,
                                                );
                                            }
                                        }
                                    }
                                }
                            }
                            Err(_) => {
                                if let Some(dev) = process_image.device(config.device_index) {
                                    dev.record_error();
                                    dev.set_state(DriverState::Degraded);
                                }
                                client_opt = None;
                            }
                        }
                    } else {
                        thread::sleep(Duration::from_millis(500));
                        client_opt = S7IsoClient::connect(
                            &addr,
                            config.rack,
                            config.slot,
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
