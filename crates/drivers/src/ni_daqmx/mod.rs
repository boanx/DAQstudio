pub mod ffi;
pub mod loader;

pub use loader::{NiDaqMxApi, NiLoadError, NiTaskGuard};

use core_engine::{
    ClockSync, DeviceConfig, DriverCapabilityReport, DriverError, DriverState, HardwareDriver,
    IoWorkerHandle, ProcessImage, VendorKind,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

/// Sıfır-çökme garantili, çalışma zamanında dinamik `libloading` tabanlı NI cDAQ / mioDAQ sürücüsü.
pub struct NiDaqMxDriver {
    id: String,
}

impl Default for NiDaqMxDriver {
    fn default() -> Self {
        Self::new("ni-daqmx-dynamic")
    }
}

impl NiDaqMxDriver {
    pub fn new(id: impl Into<String>) -> Self {
        Self { id: id.into() }
    }
}

impl HardwareDriver for NiDaqMxDriver {
    fn driver_id(&self) -> &str {
        &self.id
    }

    fn vendor_kind(&self) -> VendorKind {
        VendorKind::NiDaqMx
    }

    fn probe_availability(&self) -> Result<DriverCapabilityReport, DriverError> {
        match NiDaqMxApi::load_system_default() {
            Ok(api) => Ok(DriverCapabilityReport {
                vendor: VendorKind::NiDaqMx,
                available: true,
                state: DriverState::Disconnected,
                protocol_summary: "Dinamik libloading (nicaiu.dll / libnidaqmx.so)".into(),
                message: format!("NI-DAQmx çalışma zamanında yüklendi: {}", api.loaded_path),
            }),
            Err(e) => Ok(DriverCapabilityReport {
                vendor: VendorKind::NiDaqMx,
                available: false,
                state: DriverState::DriverLibraryMissing,
                protocol_summary: "Dinamik libloading (derleme-zamanı linkleme YOK)".into(),
                message: e.to_string(),
            }),
        }
    }

    fn spawn_io_worker(
        &mut self,
        config: DeviceConfig,
        process_image: Arc<ProcessImage>,
        shutdown: Arc<AtomicBool>,
    ) -> Result<IoWorkerHandle, DriverError> {
        let api = match NiDaqMxApi::load_system_default() {
            Ok(a) => a,
            Err(e) => {
                if let Some(dev) = process_image.device(config.device_index) {
                    dev.set_state(DriverState::DriverLibraryMissing);
                }
                return Err(DriverError::LibraryMissing(e.to_string()));
            }
        };

        let name = format!("io-nidaq-{}", config.device_index);
        let worker_name = name.clone();
        let stop = Arc::clone(&shutdown);

        let jh = thread::Builder::new()
            .name(name)
            .spawn(move || {
                let clock = ClockSync::start_now();
                let period = Duration::from_secs_f64((1.0 / config.poll_hz.max(0.5)).max(0.001));
                let task = match NiTaskGuard::create(Arc::clone(&api), "daqstudio_ai") {
                    Ok(t) => t,
                    Err(_) => {
                        if let Some(dev) = process_image.device(config.device_index) {
                            dev.set_state(DriverState::Faulted);
                        }
                        return;
                    }
                };
                for cal in &config.channel_mappings {
                    if !cal.is_output {
                        let (lo, hi) = cal.electrical.raw_range();
                        let ch_name = format!("{}/ai{}", config.ni_device_name, cal.channel_id);
                        let _ = task.add_ai_voltage(&ch_name, lo, hi);
                    }
                }
                if task.start().is_err() {
                    if let Some(dev) = process_image.device(config.device_index) {
                        dev.set_state(DriverState::Faulted);
                    }
                    return;
                }

                let mut buf = vec![0.0f64; config.channel_mappings.len().max(1)];
                while !stop.load(Ordering::Acquire) {
                    let t0 = Instant::now();
                    if let Ok(n) = task.read_f64(&mut buf, 0.2) {
                        let (ts, _) = clock.now_sample();
                        if let Some(dev) = process_image.device(config.device_index) {
                            dev.set_running(t0.elapsed().as_micros() as u64);
                        }
                        for (i, cal) in config.channel_mappings.iter().enumerate() {
                            if !cal.is_output && (i as i32) < n {
                                let (eng, fault) = cal.apply_raw_to_eng(buf[i]);
                                process_image.write_input(cal.channel_id, buf[i], eng, ts, fault);
                            }
                        }
                    } else if let Some(dev) = process_image.device(config.device_index) {
                        dev.record_error();
                    }
                    let el = t0.elapsed();
                    if el < period {
                        thread::sleep(period - el);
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::process::Command;

    #[test]
    fn ni_missing_library_never_crashes() {
        let mut drv = NiDaqMxDriver::default();
        let report = drv.probe_availability().expect("probe paniklememeli");
        if !report.available {
            assert_eq!(report.state, DriverState::DriverLibraryMissing);
        }
        let pi = Arc::new(ProcessImage::new());
        let shutdown = Arc::new(AtomicBool::new(false));
        let res = drv.spawn_io_worker(DeviceConfig::default_ni_daqmx(), pi, shutdown);
        if !report.available {
            assert!(matches!(res, Err(DriverError::LibraryMissing(_))));
        }
    }

    #[cfg(unix)]
    #[test]
    fn ni_dynamic_load_mock_shared_library() {
        let c_src = r#"
#include <stdint.h>
#include <string.h>
static double last_ao = 0.0;
static int cleared = 0;
int32_t DAQmxCreateTask(const char* name, void** handle) { *handle = (void*)0x1234; return 0; }
int32_t DAQmxCreateAIVoltageChan(void* h, const char* ch, const char* nm, int32_t cfg, double lo, double hi, int32_t u, const char* sc) { return 0; }
int32_t DAQmxCreateAICurrentChan(void* h, const char* ch, const char* nm, int32_t cfg, double lo, double hi, int32_t u, int32_t sh, double rv, const char* sc) { return 0; }
int32_t DAQmxCreateAIResistanceChan(void* h, const char* ch, const char* nm, double lo, double hi, int32_t u, int32_t rc, int32_t ex, double ev, const char* sc) { return 0; }
int32_t DAQmxCreateAOVoltageChan(void* h, const char* ch, const char* nm, double lo, double hi, int32_t u, const char* sc) { return 0; }
int32_t DAQmxCfgSampClkTiming(void* h, const char* s, double r, int32_t e, int32_t m, uint64_t n) { return 0; }
int32_t DAQmxStartTask(void* h) { return 0; }
int32_t DAQmxReadAnalogF64(void* h, int32_t n, double to, uint32_t fm, double* buf, uint32_t sz, int32_t* rd, uint32_t* rsv) {
    if (sz >= 1) buf[0] = 3.25 + last_ao * 0.5;
    *rd = 1;
    return 0;
}
int32_t DAQmxWriteAnalogF64(void* h, int32_t n, uint32_t a, double to, uint32_t fm, const double* buf, int32_t* wr, uint32_t* rsv) {
    if (n >= 1) last_ao = buf[0];
    *wr = n;
    return 0;
}
int32_t DAQmxStopTask(void* h) { return 0; }
int32_t DAQmxClearTask(void* h) { cleared = 1; return 0; }
int32_t DAQmxGetExtendedErrorInfo(char* b, uint32_t sz) { strncpy(b, "OK", sz); return 0; }
"#;
        let dir = PathBuf::from("/tmp/daqstudio_ni_mock_test");
        let _ = std::fs::create_dir_all(&dir);
        let c_path = dir.join("mock_nidaqmx.c");
        let so_path = dir.join("libmock_nidaqmx.so");
        std::fs::write(&c_path, c_src).unwrap();

        let status = Command::new("gcc")
            .args(["-shared", "-fPIC", "-O2", "-o"])
            .arg(&so_path)
            .arg(&c_path)
            .status();
        if !status.map(|s| s.success()).unwrap_or(false) {
            return; // gcc yoksa atla
        }

        let api = NiDaqMxApi::load_from_path(&so_path).expect("mock .so yüklenemedi");
        {
            let task = NiTaskGuard::create(Arc::clone(&api), "test_ai_ao").unwrap();
            task.add_ai_voltage("cDAQ1Mod1/ai0", -10.0, 10.0).unwrap();
            task.add_ao_voltage("cDAQ1Mod2/ao0", -10.0, 10.0).unwrap();
            task.start().unwrap();
            let wr = task.write_f64(&[4.0], 1.0).unwrap();
            assert_eq!(wr, 1);
            let mut buf = [0.0f64; 1];
            let rd = task.read_f64(&mut buf, 1.0).unwrap();
            assert_eq!(rd, 1);
            assert!((buf[0] - 5.25).abs() < 1e-9);
        } // NiTaskGuard Drop burada stop + clear çağırır, api hâlâ canlı!

        drop(api);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
