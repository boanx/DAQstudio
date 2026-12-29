pub mod dmcp;
pub mod modbus_map;
pub mod plot_upload;

pub use dmcp::{DmcpByteOrder, DmcpClient, DmcpError, MockDmcpServer, DMCP_DEFAULT_PORT};
pub use modbus_map::RmcModbusClient;
pub use plot_upload::{upload_static_plot_channel, RmcPlotBuffer};

use core_engine::{
    ClockSync, DeviceConfig, DriverCapabilityReport, DriverError, DriverState, HardwareDriver,
    IoWorkerHandle, ProcessImage, SensorFault, VendorKind,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

pub struct DeltaRmcDriver {
    id: String,
}

impl Default for DeltaRmcDriver {
    fn default() -> Self {
        Self::new("delta-rmc-primary")
    }
}

impl DeltaRmcDriver {
    pub fn new(id: impl Into<String>) -> Self {
        Self { id: id.into() }
    }
}

impl HardwareDriver for DeltaRmcDriver {
    fn driver_id(&self) -> &str {
        &self.id
    }

    fn vendor_kind(&self) -> VendorKind {
        VendorKind::DeltaRmc
    }

    fn probe_availability(&self) -> Result<DriverCapabilityReport, DriverError> {
        Ok(DriverCapabilityReport {
            vendor: VendorKind::DeltaRmc,
            available: true,
            state: DriverState::Disconnected,
            protocol_summary: "Saf Rust DMCP (TCP/UDP 1324) + Modbus TCP (502)".into(),
            message: "RMCLink veya .NET gerektirmez. %MD<file>.<element> 32-bit erişimi ve Plot Upload hazır.".into(),
        })
    }

    fn spawn_io_worker(
        &mut self,
        config: DeviceConfig,
        process_image: Arc<ProcessImage>,
        shutdown: Arc<AtomicBool>,
    ) -> Result<IoWorkerHandle, DriverError> {
        let name = format!("io-rmc-{}", config.device_index);
        let stop = Arc::clone(&shutdown);
        let worker_name = name.clone();

        let jh = thread::Builder::new()
            .name(name.clone())
            .spawn(move || {
                let addr = format!("{}:{}", config.host, config.port);
                let period = Duration::from_secs_f64((1.0 / config.poll_hz.max(0.5)).max(0.001));
                let clock = ClockSync::start_now();
                if let Some(dev) = process_image.device(config.device_index) {
                    dev.set_state(DriverState::Connecting);
                }

                let mut client_opt = if config.use_udp {
                    DmcpClient::connect_udp(&addr, Duration::from_millis(250)).ok()
                } else {
                    DmcpClient::connect_tcp(&addr, Duration::from_millis(500)).ok()
                };

                while !stop.load(Ordering::Acquire) {
                    let t0 = Instant::now();
                    if let Some(client) = &mut client_opt {
                        // RMC75/150/200 örnek eksen durum dosyası okuma (%MD8.0..3)
                        match client.read_registers_f32(8, 0, 4) {
                            Ok(vals) => {
                                let (ts, _) = clock.now_sample();
                                let rtt_us = t0.elapsed().as_micros() as u64;
                                if let Some(dev) = process_image.device(config.device_index) {
                                    dev.set_running(rtt_us);
                                }
                                if config.channel_mappings.is_empty() {
                                    for (i, &v) in vals.iter().enumerate() {
                                        let ch = config.channel_offset + i;
                                        process_image.write_input(
                                            ch,
                                            v as f64,
                                            v as f64,
                                            ts,
                                            SensorFault::None,
                                        );
                                    }
                                } else {
                                    for (i, cal) in config.channel_mappings.iter().enumerate() {
                                        if !cal.is_output {
                                            if let Some(&v) = vals.get(i) {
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
                        if let Some(dev) = process_image.device(config.device_index) {
                            dev.set_state(DriverState::Connecting);
                        }
                        thread::sleep(Duration::from_millis(500));
                        client_opt = if config.use_udp {
                            DmcpClient::connect_udp(&addr, Duration::from_millis(250)).ok()
                        } else {
                            DmcpClient::connect_tcp(&addr, Duration::from_millis(500)).ok()
                        };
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
