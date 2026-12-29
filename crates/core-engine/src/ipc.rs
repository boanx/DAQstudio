use crate::calibration::{ChannelCalibration, SensorFault};
use crate::cascade::{CascadeScenario, ControllerConfig};
use crate::control::AxisTuningParams;
use crate::hal::DriverState;
use crate::profiles::DualAxisScenario;
use crate::safety::FirstOutTripRecord;
use std::cell::UnsafeCell;
use std::sync::atomic::{fence, AtomicBool, AtomicU64, AtomicU8, Ordering};

pub const MAX_CHANNELS: usize = 64;
pub const MAX_DEVICES: usize = 16;
pub const UI_CHANNEL_COUNT: usize = 12;
pub const LOG_CMD_COUNT: usize = 8;
pub const LOG_FB_COUNT: usize = 16;
pub const LOG_AUX_COUNT: usize = 12;

/// Önbellek satırı hizalı (false-sharing önleyici) tek kanal Seqlock yuvası.
#[repr(align(64))]
pub struct AtomicChannelSlot {
    seq: AtomicU64,
    raw_value: UnsafeCell<f64>,
    eng_value: UnsafeCell<f64>,
    timestamp_ns: UnsafeCell<i64>,
    fault_code: AtomicU8,
}

unsafe impl Send for AtomicChannelSlot {}
unsafe impl Sync for AtomicChannelSlot {}

impl Default for AtomicChannelSlot {
    fn default() -> Self {
        Self::new()
    }
}

impl AtomicChannelSlot {
    pub const fn new() -> Self {
        Self {
            seq: AtomicU64::new(0),
            raw_value: UnsafeCell::new(0.0),
            eng_value: UnsafeCell::new(0.0),
            timestamp_ns: UnsafeCell::new(0),
            fault_code: AtomicU8::new(0),
        }
    }

    #[inline]
    pub fn write(&self, raw: f64, eng: f64, timestamp_ns: i64, fault: SensorFault) {
        let s = self.seq.load(Ordering::Relaxed);
        self.seq.store(s.wrapping_add(1), Ordering::Release);
        fence(Ordering::AcqRel);
        unsafe {
            *self.raw_value.get() = raw;
            *self.eng_value.get() = eng;
            *self.timestamp_ns.get() = timestamp_ns;
        }
        self.fault_code.store(fault as u8, Ordering::Relaxed);
        self.seq.store(s.wrapping_add(2), Ordering::Release);
    }

    #[inline]
    pub fn read(&self) -> ChannelSnapshot {
        for _ in 0..8 {
            let s1 = self.seq.load(Ordering::Acquire);
            if s1 & 1 == 1 {
                std::hint::spin_loop();
                continue;
            }
            let (raw, eng, ts) = unsafe {
                (
                    *self.raw_value.get(),
                    *self.eng_value.get(),
                    *self.timestamp_ns.get(),
                )
            };
            let fault = SensorFault::from_code(self.fault_code.load(Ordering::Relaxed));
            fence(Ordering::Acquire);
            let s2 = self.seq.load(Ordering::Relaxed);
            if s1 == s2 {
                return ChannelSnapshot {
                    raw,
                    eng,
                    timestamp_ns: ts,
                    fault,
                    seq: s1,
                };
            }
        }
        ChannelSnapshot::default()
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ChannelSnapshot {
    pub raw: f64,
    pub eng: f64,
    pub timestamp_ns: i64,
    pub fault: SensorFault,
    pub seq: u64,
}

/// Cihaz sağlık / heartbeat atomik bloğu.
#[repr(align(64))]
pub struct DeviceStatusSlot {
    pub state: AtomicU8,
    pub heartbeat_tick: AtomicU64,
    pub last_rtt_us: AtomicU64,
    pub error_count: AtomicU64,
}

impl Default for DeviceStatusSlot {
    fn default() -> Self {
        Self::new()
    }
}

impl DeviceStatusSlot {
    pub const fn new() -> Self {
        Self {
            state: AtomicU8::new(DriverState::Disconnected as u8),
            heartbeat_tick: AtomicU64::new(0),
            last_rtt_us: AtomicU64::new(0),
            error_count: AtomicU64::new(0),
        }
    }

    pub fn set_running(&self, rtt_us: u64) {
        self.state.store(DriverState::Running as u8, Ordering::Release);
        self.last_rtt_us.store(rtt_us, Ordering::Relaxed);
        self.heartbeat_tick.fetch_add(1, Ordering::Release);
    }

    pub fn set_state(&self, state: DriverState) {
        self.state.store(state as u8, Ordering::Release);
    }

    pub fn get_state(&self) -> DriverState {
        DriverState::from_code(self.state.load(Ordering::Acquire))
    }

    pub fn record_error(&self) {
        self.error_count.fetch_add(1, Ordering::Relaxed);
    }
}

/// Sürücü I/O işçileri, RT Kontrol Döngüsü ve UI arasındaki sıfır-kilitli Process Image.
pub struct ProcessImage {
    inputs: [AtomicChannelSlot; MAX_CHANNELS],
    outputs: [AtomicChannelSlot; MAX_CHANNELS],
    output_generation: AtomicU64,
    devices: [DeviceStatusSlot; MAX_DEVICES],
    pub estop_latch: AtomicBool,
}

impl Default for ProcessImage {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcessImage {
    pub fn new() -> Self {
        Self {
            inputs: std::array::from_fn(|_| AtomicChannelSlot::new()),
            outputs: std::array::from_fn(|_| AtomicChannelSlot::new()),
            output_generation: AtomicU64::new(0),
            devices: std::array::from_fn(|_| DeviceStatusSlot::new()),
            estop_latch: AtomicBool::new(false),
        }
    }

    #[inline]
    pub fn write_input(&self, ch: usize, raw: f64, eng: f64, ts_ns: i64, fault: SensorFault) {
        if ch < MAX_CHANNELS {
            self.inputs[ch].write(raw, eng, ts_ns, fault);
        }
    }

    #[inline]
    pub fn read_input(&self, ch: usize) -> ChannelSnapshot {
        if ch < MAX_CHANNELS {
            self.inputs[ch].read()
        } else {
            ChannelSnapshot::default()
        }
    }

    #[inline]
    pub fn write_output(&self, ch: usize, raw: f64, eng: f64, ts_ns: i64) {
        if ch < MAX_CHANNELS {
            self.outputs[ch].write(raw, eng, ts_ns, SensorFault::None);
            self.output_generation.fetch_add(1, Ordering::Release);
        }
    }

    #[inline]
    pub fn read_output(&self, ch: usize) -> ChannelSnapshot {
        if ch < MAX_CHANNELS {
            self.outputs[ch].read()
        } else {
            ChannelSnapshot::default()
        }
    }

    #[inline]
    pub fn output_generation(&self) -> u64 {
        self.output_generation.load(Ordering::Acquire)
    }

    #[inline]
    pub fn device(&self, idx: usize) -> Option<&DeviceStatusSlot> {
        self.devices.get(idx)
    }

    #[inline]
    pub fn trigger_estop(&self) {
        self.estop_latch.store(true, Ordering::Release);
    }

    #[inline]
    pub fn clear_estop(&self) {
        self.estop_latch.store(false, Ordering::Release);
    }

    #[inline]
    pub fn is_estopped(&self) -> bool {
        self.estop_latch.load(Ordering::Acquire)
    }
}

/// Parquet veri kaydediciye `rtrb` SPSC halkası üzerinden gönderilen sabit boyutlu kayıt çerçevesi.
#[derive(Debug, Clone, Copy)]
pub struct LogFrame {
    pub global_timestamp_ns: i64,
    pub test_elapsed_ms: f64,
    /// `[silindir_a_target, vana_b_target, silindir_c_target, ao0_v, ao1_v, ao2_v, target_vel_a, target_acc_a]`
    pub commands: [f64; LOG_CMD_COUNT],
    /// `[ch0..ch7 eng, ch0..ch7 raw]`
    pub feedbacks: [f64; LOG_FB_COUNT],
    /// `[err_a, err_b, err_c, jitter_us, actual_hz, active_stage_idx, completed_loops, completion_pct, safety_trip_reason, estop_active, fault_count, cycle_id]`
    pub aux_params: [f64; LOG_AUX_COUNT],
}

impl Default for LogFrame {
    fn default() -> Self {
        Self {
            global_timestamp_ns: 0,
            test_elapsed_ms: 0.0,
            commands: [0.0; LOG_CMD_COUNT],
            feedbacks: [0.0; LOG_FB_COUNT],
            aux_params: [0.0; LOG_AUX_COUNT],
        }
    }
}

/// Canlı UI çizimi, `%` tamamlanma ve KPI kartları için hafif telemetri noktası.
#[derive(Debug, Clone, Copy, Default)]
pub struct TelemetryPoint {
    pub elapsed_s: f64,
    /// İlk 4 kontrolcü (0: Silindir A, 1: Vana B, 2: Silindir C, 3: Yedek)
    pub ctrl_targets: [f64; 4],
    pub ctrl_actuals: [f64; 4],
    pub ctrl_outputs: [f64; 4],
    pub ctrl_errors: [f64; 4],
    pub channels_eng: [f64; UI_CHANNEL_COUNT],
    pub channels_raw: [f64; UI_CHANNEL_COUNT],
    pub channels_fault: [u8; UI_CHANNEL_COUNT],
    pub loop_jitter_us: f64,
    pub actual_hz: f64,
    pub active_stage_idx: usize,
    pub total_stages: usize,
    pub completed_loops: u64,
    pub target_loops: u64,
    pub completion_pct: f64,
    pub eta_remaining_s: f64,
    pub completed_cleanly: bool,
    pub running: bool,
    pub estopped: bool,
    pub last_trip: FirstOutTripRecord,
}

/// UI'dan RT döngüsüne `crossbeam_channel::bounded` ile gönderilen komutlar.
pub enum EngineCommand {
    StartTest,
    StopTest,
    TriggerEStop,
    ResetEStop,
    SetLoopHz(f64),
    SetCascadeScenario(Box<CascadeScenario>),
    SetControllers(Vec<ControllerConfig>),
    SetLegacyScenario(Box<DualAxisScenario>),
    SetControllerTuning {
        controller_id: usize,
        params: AxisTuningParams,
    },
    SetChannelCalibrations(Vec<ChannelCalibration>),
    SetCustomHook(Option<Box<dyn RtPlanHook>>),
    TriggerTuningStep {
        controller_id: usize,
        target: f64,
    },
    ClearTuningStep,
    StartTuningGoto {
        controller_id: usize,
        target: f64,
        move_kind: crate::control::TuningMoveKind,
    },
    StartTuningCurve {
        controller_id: usize,
        preset: Box<crate::control::TuningCurvePreset>,
    },
    StopTuningOverride,
    SetLoggingEnabled(bool),
    Shutdown,
}

/// RT döngüsünün canlı durum özeti.
#[derive(Debug, Clone, Copy, Default)]
pub struct RtStatsSnapshot {
    pub running: bool,
    pub estopped: bool,
    pub completed_cleanly: bool,
    pub loop_hz_target: f64,
    pub loop_hz_actual: f64,
    pub last_jitter_us: f64,
    pub max_jitter_us: f64,
    pub total_ticks: u64,
    pub dropped_log_frames: u64,
    pub elapsed_s: f64,
    pub active_stage_idx: usize,
    pub total_stages: usize,
    pub completed_loops: u64,
    pub target_loops: u64,
    pub completion_pct: f64,
    pub eta_remaining_s: f64,
    pub last_trip: FirstOutTripRecord,
}

/// Özel `node-graph` planı yürütme context'i.
pub struct EngineStepContext<'a> {
    pub elapsed_s: f64,
    pub dt_s: f64,
    pub estopped: bool,
    pub running: bool,
    pub targets: [f64; 4],
    pub outputs: &'a mut [f64; 4],
    pub process_image: &'a ProcessImage,
    pub calibrations: &'a [ChannelCalibration],
    pub timestamp_ns: i64,
}

/// RT döngüsüne takılabilen opsiyonel plan/derlenmiş blok diyagramı kancası.
pub trait RtPlanHook: Send + 'static {
    fn execute_tick(&mut self, ctx: &mut EngineStepContext<'_>);
    fn reset(&mut self) {}
    fn name(&self) -> &str;
}

/// 3-aktüatörlü fiziksel tesis (Mock rig) trait'i.
/// `ao_volts`: `[Silindir A (±10V), Vana B (0..10V), Silindir C (±10V)]`.
pub trait PlantStepBackend: Send + 'static {
    fn step_plant(
        &mut self,
        ao_volts: &[f64; 3],
        dt_s: f64,
        estopped: bool,
        calibrations: &[ChannelCalibration],
        raw_out: &mut [f64; UI_CHANNEL_COUNT],
        eng_out: &mut [f64; UI_CHANNEL_COUNT],
        faults_out: &mut [SensorFault; UI_CHANNEL_COUNT],
    );
    fn reset(&mut self);
}
