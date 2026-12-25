use crate::ni_daqmx::ffi::*;
use libloading::{Library, Symbol};
use std::ffi::{c_char, CStr, CString};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum NiLoadError {
    #[error("NI-DAQmx sürücüsü sistemde kurulu değil ({0}). Uygulama diğer donanımlar ve simülatörle çalışmaya devam ediyor.")]
    LibraryNotFound(String),
    #[error("NI-DAQmx sembolü eksik: {0}")]
    MissingSymbol(String),
    #[error("NI-DAQmx çalışma anı hatası ({code}): {message}")]
    DaqError { code: i32, message: String },
}

/// Dinamik yüklenmiş NI-DAQmx API tablosu.
/// `_lib` alanı en sonda tutulur; `NiTaskGuard` bu struct'ı `Arc` içinde taşıdığından
/// tüm NI görevleri durdurulup temizlenmeden DLL/SO bellekten asla düşürülmez!
pub struct NiDaqMxApi {
    pub create_task: FnCreateTask,
    pub create_ai_voltage_chan: FnCreateAIVoltageChan,
    pub create_ai_current_chan: FnCreateAICurrentChan,
    pub create_ai_resistance_chan: FnCreateAIResistanceChan,
    pub create_ao_voltage_chan: FnCreateAOVoltageChan,
    pub cfg_samp_clk_timing: FnCfgSampClkTiming,
    pub start_task: FnStartTask,
    pub read_analog_f64: FnReadAnalogF64,
    pub write_analog_f64: FnWriteAnalogF64,
    pub stop_task: FnStopTask,
    pub clear_task: FnClearTask,
    pub get_extended_error_info: FnGetExtendedErrorInfo,
    pub loaded_path: String,
    _lib: Library,
}

unsafe impl Send for NiDaqMxApi {}
unsafe impl Sync for NiDaqMxApi {}

impl NiDaqMxApi {
    /// İşletim sistemi güvenli arama yollarından `nicaiu.dll` / `libnidaqmx.so` yüklemeyi dener.
    /// DLL Hijacking riskini önlemek için çalışma dizini (CWD) yerine mutlak sistem yolları kullanılır.
    pub fn load_system_default() -> Result<Arc<Self>, NiLoadError> {
        let candidates = system_library_candidates();
        let mut last_err = String::new();
        for path in candidates {
            match Self::load_from_path(&path) {
                Ok(api) => return Ok(api),
                Err(e) => last_err = e.to_string(),
            }
        }
        Err(NiLoadError::LibraryNotFound(last_err))
    }

    /// Belirtilen mutlak yoldan dinamik olarak yükler (unit testlerde mock C `.so`/`.dll` için kullanılır).
    pub fn load_from_path(path: &Path) -> Result<Arc<Self>, NiLoadError> {
        unsafe {
            let lib = Library::new(path).map_err(|e| {
                NiLoadError::LibraryNotFound(format!("{} ({e})", path.display()))
            })?;

            macro_rules! sym {
                ($name:literal, $ty:ty) => {{
                    let s: Symbol<'_, $ty> = lib
                        .get($name)
                        .map_err(|e| NiLoadError::MissingSymbol(format!("{}: {e}", String::from_utf8_lossy($name))))?;
                    *s
                }};
            }

            let api = Self {
                create_task: sym!(b"DAQmxCreateTask\0", FnCreateTask),
                create_ai_voltage_chan: sym!(b"DAQmxCreateAIVoltageChan\0", FnCreateAIVoltageChan),
                create_ai_current_chan: sym!(b"DAQmxCreateAICurrentChan\0", FnCreateAICurrentChan),
                create_ai_resistance_chan: sym!(b"DAQmxCreateAIResistanceChan\0", FnCreateAIResistanceChan),
                create_ao_voltage_chan: sym!(b"DAQmxCreateAOVoltageChan\0", FnCreateAOVoltageChan),
                cfg_samp_clk_timing: sym!(b"DAQmxCfgSampClkTiming\0", FnCfgSampClkTiming),
                start_task: sym!(b"DAQmxStartTask\0", FnStartTask),
                read_analog_f64: sym!(b"DAQmxReadAnalogF64\0", FnReadAnalogF64),
                write_analog_f64: sym!(b"DAQmxWriteAnalogF64\0", FnWriteAnalogF64),
                stop_task: sym!(b"DAQmxStopTask\0", FnStopTask),
                clear_task: sym!(b"DAQmxClearTask\0", FnClearTask),
                get_extended_error_info: sym!(b"DAQmxGetExtendedErrorInfo\0", FnGetExtendedErrorInfo),
                loaded_path: path.display().to_string(),
                _lib: lib,
            };
            Ok(Arc::new(api))
        }
    }

    pub fn format_error(&self, code: i32) -> NiLoadError {
        let mut buf = [0u8; 512];
        unsafe {
            (self.get_extended_error_info)(buf.as_mut_ptr() as *mut c_char, buf.len() as u32);
        }
        let msg = unsafe { CStr::from_ptr(buf.as_ptr() as *const c_char) }
            .to_string_lossy()
            .into_owned();
        NiLoadError::DaqError { code, message: msg }
    }
}

/// RAII koruyucusu: `Drop` sırasında görevi durdurup temizler, `Arc<NiDaqMxApi>` referansı
/// sayesinde kütüphanenin görevden önce bellekten kaldırılmasını imkânsız kılar.
pub struct NiTaskGuard {
    pub handle: TaskHandle,
    pub api: Arc<NiDaqMxApi>,
}

unsafe impl Send for NiTaskGuard {}

impl NiTaskGuard {
    pub fn create(api: Arc<NiDaqMxApi>, name: &str) -> Result<Self, NiLoadError> {
        let c_name = CString::new(name).unwrap_or_else(|_| CString::new("daq_task").unwrap());
        let mut handle: TaskHandle = std::ptr::null_mut();
        let rc = unsafe { (api.create_task)(c_name.as_ptr(), &mut handle) };
        if rc < 0 {
            return Err(api.format_error(rc));
        }
        Ok(Self { handle, api })
    }

    pub fn add_ai_voltage(&self, phys_ch: &str, min_v: f64, max_v: f64) -> Result<(), NiLoadError> {
        let c_ch = CString::new(phys_ch).map_err(|e| NiLoadError::DaqError { code: -1, message: e.to_string() })?;
        let empty = CString::new("").unwrap();
        let rc = unsafe {
            (self.api.create_ai_voltage_chan)(
                self.handle,
                c_ch.as_ptr(),
                empty.as_ptr(),
                DAQMX_VAL_CFG_DEFAULT,
                min_v,
                max_v,
                DAQMX_VAL_VOLTS,
                std::ptr::null(),
            )
        };
        if rc < 0 {
            return Err(self.api.format_error(rc));
        }
        Ok(())
    }

    pub fn add_ao_voltage(&self, phys_ch: &str, min_v: f64, max_v: f64) -> Result<(), NiLoadError> {
        let c_ch = CString::new(phys_ch).map_err(|e| NiLoadError::DaqError { code: -1, message: e.to_string() })?;
        let empty = CString::new("").unwrap();
        let rc = unsafe {
            (self.api.create_ao_voltage_chan)(
                self.handle,
                c_ch.as_ptr(),
                empty.as_ptr(),
                min_v,
                max_v,
                DAQMX_VAL_VOLTS,
                std::ptr::null(),
            )
        };
        if rc < 0 {
            return Err(self.api.format_error(rc));
        }
        Ok(())
    }

    pub fn start(&self) -> Result<(), NiLoadError> {
        let rc = unsafe { (self.api.start_task)(self.handle) };
        if rc < 0 {
            return Err(self.api.format_error(rc));
        }
        Ok(())
    }

    pub fn read_f64(&self, buf: &mut [f64], timeout_s: f64) -> Result<i32, NiLoadError> {
        let mut samps_read = 0i32;
        let rc = unsafe {
            (self.api.read_analog_f64)(
                self.handle,
                -1,
                timeout_s,
                DAQMX_VAL_GROUP_BY_CHANNEL,
                buf.as_mut_ptr(),
                buf.len() as u32,
                &mut samps_read,
                std::ptr::null_mut(),
            )
        };
        if rc < 0 {
            return Err(self.api.format_error(rc));
        }
        Ok(samps_read)
    }

    pub fn write_f64(&self, vals: &[f64], timeout_s: f64) -> Result<i32, NiLoadError> {
        let mut written = 0i32;
        let rc = unsafe {
            (self.api.write_analog_f64)(
                self.handle,
                vals.len() as i32,
                1,
                timeout_s,
                DAQMX_VAL_GROUP_BY_CHANNEL,
                vals.as_ptr(),
                &mut written,
                std::ptr::null_mut(),
            )
        };
        if rc < 0 {
            return Err(self.api.format_error(rc));
        }
        Ok(written)
    }
}

impl Drop for NiTaskGuard {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe {
                let _ = (self.api.stop_task)(self.handle);
                let _ = (self.api.clear_task)(self.handle);
            }
            self.handle = std::ptr::null_mut();
        }
    }
}

fn system_library_candidates() -> Vec<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let mut list = Vec::new();
        if let Ok(sysroot) = std::env::var("SystemRoot") {
            list.push(PathBuf::from(sysroot).join("System32").join("nicaiu.dll"));
        } else {
            list.push(PathBuf::from(r"C:\Windows\System32\nicaiu.dll"));
        }
        list
    }
    #[cfg(not(target_os = "windows"))]
    {
        vec![
            PathBuf::from("/usr/lib/x86_64-linux-gnu/libnidaqmx.so"),
            PathBuf::from("/usr/lib/libnidaqmx.so"),
            PathBuf::from("libnidaqmx.so.1"),
        ]
    }
}
