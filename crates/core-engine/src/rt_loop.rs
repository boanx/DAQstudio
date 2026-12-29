use crate::calibration::{ChannelCalibration, SensorFault};
use crate::cascade::{CascadeExecutor, CascadeScenario, ControllerConfig, MAX_CONTROLLERS};
use crate::clock::ClockSync;
use crate::control::{PidFfController, TuningCurvePreset, TuningMoveKind};
use crate::ipc::{
    EngineCommand, EngineStepContext, LogFrame, PlantStepBackend, ProcessImage, RtPlanHook,
    RtStatsSnapshot, TelemetryPoint, UI_CHANNEL_COUNT,
};
use crate::profiles::ProfilePoint;
use crate::safety::{FirstOutTripRecord, SafetyTripReason};
use crate::{MAX_LOOP_HZ, MIN_LOOP_HZ};
use crossbeam_channel::{bounded, Sender, TryRecvError};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

enum ActiveTuningMode {
    Goto {
        controller_id: usize,
        start_val: f64,
        target: f64,
        move_kind: TuningMoveKind,
        start_instant: Instant,
    },
    Curve {
        controller_id: usize,
        preset: Box<TuningCurvePreset>,
        start_instant: Instant,
    },
}

/// Paylaşımlı RT telemetri istatistik bloğu (UI her karede bloklanmadan okur).
pub struct SharedRtStats {
    running: AtomicBool,
    estopped: AtomicBool,
    completed_cleanly: AtomicBool,
    loop_hz_target_bits: AtomicU64,
    loop_hz_actual_bits: AtomicU64,
    last_jitter_us_bits: AtomicU64,
    max_jitter_us_bits: AtomicU64,
    total_ticks: AtomicU64,
    dropped_log_frames: AtomicU64,
    elapsed_s_bits: AtomicU64,
    active_stage_idx: AtomicU64,
    total_stages: AtomicU64,
    completed_loops: AtomicU64,
    target_loops: AtomicU64,
    completion_pct_bits: AtomicU64,
    eta_remaining_s_bits: AtomicU64,
    trip_reason_code: AtomicU8,
    /// Kök neden yalnızca arıza anında yazılır (sıcak döngüde kilit alınmaz!).
    last_trip: Mutex<FirstOutTripRecord>,
}

impl Default for SharedRtStats {
    fn default() -> Self {
        Self {
            running: AtomicBool::new(false),
            estopped: AtomicBool::new(false),
            completed_cleanly: AtomicBool::new(false),
            loop_hz_target_bits: AtomicU64::new(0),
            loop_hz_actual_bits: AtomicU64::new(0),
            last_jitter_us_bits: AtomicU64::new(0),
            max_jitter_us_bits: AtomicU64::new(0),
            total_ticks: AtomicU64::new(0),
            dropped_log_frames: AtomicU64::new(0),
            elapsed_s_bits: AtomicU64::new(0),
            active_stage_idx: AtomicU64::new(0),
            total_stages: AtomicU64::new(1),
            completed_loops: AtomicU64::new(0),
            target_loops: AtomicU64::new(1),
            completion_pct_bits: AtomicU64::new(0),
            eta_remaining_s_bits: AtomicU64::new(0),
            trip_reason_code: AtomicU8::new(0),
            last_trip: Mutex::new(FirstOutTripRecord::default()),
        }
    }
}

impl SharedRtStats {
    pub fn snapshot(&self) -> RtStatsSnapshot {
        let last_trip = if self.trip_reason_code.load(Ordering::Acquire) != 0 {
            self.last_trip.try_lock().map(|g| *g).unwrap_or_default()
        } else {
            FirstOutTripRecord::default()
        };
        RtStatsSnapshot {
            running: self.running.load(Ordering::Relaxed),
            estopped: self.estopped.load(Ordering::Relaxed),
            completed_cleanly: self.completed_cleanly.load(Ordering::Relaxed),
            loop_hz_target: f64::from_bits(self.loop_hz_target_bits.load(Ordering::Relaxed)),
            loop_hz_actual: f64::from_bits(self.loop_hz_actual_bits.load(Ordering::Relaxed)),
            last_jitter_us: f64::from_bits(self.last_jitter_us_bits.load(Ordering::Relaxed)),
            max_jitter_us: f64::from_bits(self.max_jitter_us_bits.load(Ordering::Relaxed)),
            total_ticks: self.total_ticks.load(Ordering::Relaxed),
            dropped_log_frames: self.dropped_log_frames.load(Ordering::Relaxed),
            elapsed_s: f64::from_bits(self.elapsed_s_bits.load(Ordering::Relaxed)),
            active_stage_idx: self.active_stage_idx.load(Ordering::Relaxed) as usize,
            total_stages: self.total_stages.load(Ordering::Relaxed) as usize,
            completed_loops: self.completed_loops.load(Ordering::Relaxed),
            target_loops: self.target_loops.load(Ordering::Relaxed),
            completion_pct: f64::from_bits(self.completion_pct_bits.load(Ordering::Relaxed)),
            eta_remaining_s: f64::from_bits(self.eta_remaining_s_bits.load(Ordering::Relaxed)),
            last_trip,
        }
    }

    fn store_trip(&self, rec: FirstOutTripRecord) {
        if let Ok(mut g) = self.last_trip.try_lock() {
            *g = rec;
        }
        self.trip_reason_code.store(rec.reason as u8, Ordering::Release);
    }
}

/// UI ve otomasyon testleri için RT kontrol motoru tutamacı.
pub struct RtEngineHandle {
    pub cmd_tx: Sender<EngineCommand>,
    pub process_image: Arc<ProcessImage>,
    pub stats: Arc<SharedRtStats>,
    pub shutdown: Arc<AtomicBool>,
    join_handle: Option<JoinHandle<()>>,
    drop_join: Option<JoinHandle<()>>,
}

impl RtEngineHandle {
    pub fn send(&self, cmd: EngineCommand) {
        let _ = self.cmd_tx.try_send(cmd);
    }

    pub fn trigger_estop(&self) {
        self.process_image.trigger_estop();
        let _ = self.cmd_tx.try_send(EngineCommand::TriggerEStop);
    }

    pub fn reset_estop(&self) {
        self.process_image.clear_estop();
        let _ = self.cmd_tx.try_send(EngineCommand::ResetEStop);
    }

    pub fn shutdown(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        let _ = self.cmd_tx.try_send(EngineCommand::Shutdown);
        if let Some(h) = self.join_handle.take() {
            let _ = h.join();
        }
        if let Some(h) = self.drop_join.take() {
            let _ = h.join();
        }
    }
}

impl Drop for RtEngineHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Deterministik kaskat kontrol döngüsü (`0.5 Hz ..= 25_000 Hz`, varsayılan `20 Hz`).
pub struct RtLoopRunner;

impl RtLoopRunner {
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        initial_loop_hz: f64,
        initial_scenario: CascadeScenario,
        initial_controllers: Vec<ControllerConfig>,
        initial_calibrations: Vec<ChannelCalibration>,
        process_image: Arc<ProcessImage>,
        mut plant_backend: Option<Box<dyn PlantStepBackend>>,
        mut log_tx: rtrb::Producer<LogFrame>,
        mut telemetry_tx: rtrb::Producer<TelemetryPoint>,
    ) -> RtEngineHandle {
        let (cmd_tx, cmd_rx) = bounded::<EngineCommand>(256);
        let (garbage_tx, garbage_rx) = bounded::<Box<dyn RtPlanHook>>(16);
        let stats = Arc::new(SharedRtStats::default());
        let shutdown = Arc::new(AtomicBool::new(false));

        let target_hz_init = initial_loop_hz.clamp(MIN_LOOP_HZ, MAX_LOOP_HZ);
        stats
            .loop_hz_target_bits
            .store(target_hz_init.to_bits(), Ordering::Relaxed);
        stats
            .total_stages
            .store(initial_scenario.stages.len() as u64, Ordering::Relaxed);
        stats
            .target_loops
            .store(initial_scenario.loop_mode.target_loops_u64(), Ordering::Relaxed);

        let drop_join = thread::Builder::new()
            .name("rt-garbage-drop".into())
            .spawn(move || {
                while let Ok(retired_hook) = garbage_rx.recv() {
                    drop(retired_hook);
                }
            })
            .ok();

        let stats_rt = Arc::clone(&stats);
        let pi_rt = Arc::clone(&process_image);
        let shutdown_rt = Arc::clone(&shutdown);

        let join_handle = thread::Builder::new()
            .name("core-rt-loop".into())
            .spawn(move || {
                if let Some(cores) = core_affinity::get_core_ids() {
                    if let Some(core) = cores.last().copied() {
                        let _ = core_affinity::set_for_current(core);
                    }
                }

                let mut scenario = initial_scenario;
                let _ = scenario.rebuild_caches();
                let mut controllers = initial_controllers;
                let mut calibrations = initial_calibrations;
                for c in &mut calibrations {
                    c.rebuild_cache();
                }

                let mut pids: [PidFfController; MAX_CONTROLLERS] = std::array::from_fn(|i| {
                    let params = controllers
                        .iter()
                        .find(|c| c.id == i)
                        .map(|c| c.tuning)
                        .unwrap_or_default();
                    PidFfController::new(params)
                });
                let mut executor = CascadeExecutor::new();
                let mut custom_hook: Option<Box<dyn RtPlanHook>> = None;
                let mut first_out_trip = FirstOutTripRecord::default();

                let mut loop_hz = target_hz_init;
                let mut running = false;
                let mut completed_cleanly = false;
                let mut logging_enabled = false;
                let mut active_tuning: Option<ActiveTuningMode> = None;

                let mut clock = ClockSync::start_now();
                let mut test_start_instant = Instant::now();
                let mut last_run_elapsed_s: f64 = 0.0;
                let mut last_tick_instant = Instant::now();
                let mut next_deadline = Instant::now();
                let mut last_telemetry_instant = Instant::now();
                let mut last_hz_sample_instant = Instant::now();
                let mut ticks_in_window: u64 = 0;
                let mut actual_hz_est = loop_hz;
                let mut max_jitter_us: f64 = 0.0;
                let mut total_ticks: u64 = 0;
                let mut dropped_log_frames: u64 = 0;

                let mut raw_buf = [0.0f64; UI_CHANNEL_COUNT];
                let mut eng_buf = [0.0f64; UI_CHANNEL_COUNT];
                let mut fault_buf = [SensorFault::None; UI_CHANNEL_COUNT];
                let mut ao_volts = [0.0f64; 3];
                let mut last_ctrl_outputs = [0.0f64; MAX_CONTROLLERS];

                let sleeper = spin_sleep::SpinSleeper::default();

                while !shutdown_rt.load(Ordering::Acquire) {
                    // 1) Bekleyen komutları sıfır-bekleme ile boşalt
                    loop {
                        match cmd_rx.try_recv() {
                            Ok(EngineCommand::StartTest) => {
                                if !pi_rt.is_estopped() {
                                    running = true;
                                    completed_cleanly = false;
                                    active_tuning = None;
                                    first_out_trip.clear();
                                    stats_rt.store_trip(first_out_trip);
                                    clock = ClockSync::start_now();
                                    test_start_instant = Instant::now();
                                    last_run_elapsed_s = 0.0;
                                    max_jitter_us = 0.0;
                                    let mut init_act = [0.0f64; MAX_CONTROLLERS];
                                    for c in &controllers {
                                        if c.id < MAX_CONTROLLERS && c.feedback_channel < UI_CHANNEL_COUNT {
                                            init_act[c.id] = eng_buf[c.feedback_channel];
                                        }
                                    }
                                    executor.reset(&init_act);
                                    for p in &mut pids {
                                        p.reset();
                                    }
                                    if let Some(h) = &mut custom_hook {
                                        h.reset();
                                    }
                                    next_deadline = Instant::now();
                                }
                            }
                            Ok(EngineCommand::StopTest) => {
                                running = false;
                                active_tuning = None;
                                ao_volts = [0.0; 3];
                                apply_safe_outputs(&controllers, &mut last_ctrl_outputs);
                            }
                            Ok(EngineCommand::TriggerEStop) => {
                                pi_rt.trigger_estop();
                                running = false;
                                active_tuning = None;
                                ao_volts = [0.0; 3];
                                if !first_out_trip.tripped {
                                    first_out_trip = FirstOutTripRecord {
                                        tripped: true,
                                        reason: SafetyTripReason::ManualEStop,
                                        source_index: 0,
                                        is_controller: false,
                                        measured_value: 0.0,
                                        limit_min: 0.0,
                                        limit_max: 0.0,
                                        stage_index: executor.active_stage,
                                        loop_index: executor.completed_loops,
                                        elapsed_s: test_start_instant.elapsed().as_secs_f64(),
                                    };
                                    stats_rt.store_trip(first_out_trip);
                                }
                            }
                            Ok(EngineCommand::ResetEStop) => {
                                pi_rt.clear_estop();
                                first_out_trip.clear();
                                completed_cleanly = false;
                                stats_rt.store_trip(first_out_trip);
                                for p in &mut pids {
                                    p.reset();
                                }
                                if let Some(p) = &mut plant_backend {
                                    p.reset();
                                }
                            }
                            Ok(EngineCommand::SetLoopHz(hz)) => {
                                loop_hz = hz.clamp(MIN_LOOP_HZ, MAX_LOOP_HZ);
                                stats_rt
                                    .loop_hz_target_bits
                                    .store(loop_hz.to_bits(), Ordering::Relaxed);
                                next_deadline = Instant::now();
                            }
                            Ok(EngineCommand::SetCascadeScenario(mut new_sc)) => {
                                let _ = new_sc.rebuild_caches();
                                stats_rt
                                    .total_stages
                                    .store(new_sc.stages.len() as u64, Ordering::Relaxed);
                                stats_rt
                                    .target_loops
                                    .store(new_sc.loop_mode.target_loops_u64(), Ordering::Relaxed);
                                scenario = *new_sc;
                            }
                            Ok(EngineCommand::SetControllers(new_ctrls)) => {
                                for c in &new_ctrls {
                                    if c.id < MAX_CONTROLLERS {
                                        pids[c.id].params = c.tuning;
                                    }
                                }
                                controllers = new_ctrls;
                            }
                            Ok(EngineCommand::SetLegacyScenario(_)) => {
                                // Geriye uyumluluk: yeni arayüz SetCascadeScenario kullanır
                            }
                            Ok(EngineCommand::SetControllerTuning {
                                controller_id,
                                params,
                            }) => {
                                if controller_id < MAX_CONTROLLERS {
                                    pids[controller_id].params = params;
                                }
                                if let Some(c) = controllers.iter_mut().find(|c| c.id == controller_id) {
                                    c.tuning = params;
                                }
                            }
                            Ok(EngineCommand::SetChannelCalibrations(mut new_cal)) => {
                                for c in &mut new_cal {
                                    c.rebuild_cache();
                                }
                                calibrations = new_cal;
                            }
                            Ok(EngineCommand::SetCustomHook(new_hook)) => {
                                if let Some(old) = custom_hook.take() {
                                    let _ = garbage_tx.try_send(old);
                                }
                                custom_hook = new_hook;
                            }
                            Ok(EngineCommand::TriggerTuningStep {
                                controller_id,
                                target,
                            }) => {
                                let start_val = controllers
                                    .iter()
                                    .find(|c| c.id == controller_id)
                                    .and_then(|c| eng_buf.get(c.feedback_channel).copied())
                                    .unwrap_or(0.0);
                                active_tuning = Some(ActiveTuningMode::Goto {
                                    controller_id,
                                    start_val,
                                    target,
                                    move_kind: TuningMoveKind::InstantStep,
                                    start_instant: Instant::now(),
                                });
                                if !running && !pi_rt.is_estopped() {
                                    running = true;
                                    completed_cleanly = false;
                                    first_out_trip.clear();
                                    stats_rt.store_trip(first_out_trip);
                                    clock = ClockSync::start_now();
                                    test_start_instant = Instant::now();
                                    last_run_elapsed_s = 0.0;
                                    if controller_id < MAX_CONTROLLERS {
                                        pids[controller_id].reset();
                                    }
                                    next_deadline = Instant::now();
                                }
                            }
                            Ok(EngineCommand::StartTuningGoto {
                                controller_id,
                                target,
                                move_kind,
                            }) => {
                                let start_val = controllers
                                    .iter()
                                    .find(|c| c.id == controller_id)
                                    .and_then(|c| eng_buf.get(c.feedback_channel).copied())
                                    .unwrap_or(0.0);
                                active_tuning = Some(ActiveTuningMode::Goto {
                                    controller_id,
                                    start_val,
                                    target,
                                    move_kind,
                                    start_instant: Instant::now(),
                                });
                                if !running && !pi_rt.is_estopped() {
                                    running = true;
                                    completed_cleanly = false;
                                    first_out_trip.clear();
                                    stats_rt.store_trip(first_out_trip);
                                    clock = ClockSync::start_now();
                                    test_start_instant = Instant::now();
                                    last_run_elapsed_s = 0.0;
                                    if controller_id < MAX_CONTROLLERS {
                                        pids[controller_id].reset();
                                    }
                                    next_deadline = Instant::now();
                                }
                            }
                            Ok(EngineCommand::StartTuningCurve {
                                controller_id,
                                mut preset,
                            }) => {
                                let _ = preset.rebuild_cache();
                                active_tuning = Some(ActiveTuningMode::Curve {
                                    controller_id,
                                    preset,
                                    start_instant: Instant::now(),
                                });
                                if !running && !pi_rt.is_estopped() {
                                    running = true;
                                    completed_cleanly = false;
                                    first_out_trip.clear();
                                    stats_rt.store_trip(first_out_trip);
                                    clock = ClockSync::start_now();
                                    test_start_instant = Instant::now();
                                    last_run_elapsed_s = 0.0;
                                    if controller_id < MAX_CONTROLLERS {
                                        pids[controller_id].reset();
                                    }
                                    next_deadline = Instant::now();
                                }
                            }
                            Ok(EngineCommand::ClearTuningStep)
                            | Ok(EngineCommand::StopTuningOverride) => {
                                active_tuning = None;
                                running = false;
                                ao_volts = [0.0; 3];
                                apply_safe_outputs(&controllers, &mut last_ctrl_outputs);
                            }
                            Ok(EngineCommand::SetLoggingEnabled(en)) => {
                                logging_enabled = en;
                            }
                            Ok(EngineCommand::Shutdown) => {
                                shutdown_rt.store(true, Ordering::Release);
                                break;
                            }
                            Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
                        }
                    }
                    if shutdown_rt.load(Ordering::Acquire) {
                        break;
                    }

                    // 2) Anında E-Stop mandalı
                    let estopped = pi_rt.is_estopped();
                    if estopped {
                        running = false;
                        ao_volts = [0.0; 3];
                    }

                    let tick_now = Instant::now();
                    let target_period = Duration::from_secs_f64(1.0 / loop_hz);
                    let dt_real = tick_now
                        .saturating_duration_since(last_tick_instant)
                        .as_secs_f64()
                        .clamp(1e-6, 2.5);
                    last_tick_instant = tick_now;

                    let jitter_us = if total_ticks > 0 {
                        tick_now
                            .saturating_duration_since(next_deadline)
                            .as_secs_f64()
                            * 1e6
                    } else {
                        0.0
                    };
                    if jitter_us > max_jitter_us && running {
                        max_jitter_us = jitter_us;
                    }

                    let (global_ts_ns, test_elapsed_ms) = clock.sample_at(tick_now);
                    let elapsed_s = if running {
                        let e = tick_now
                            .saturating_duration_since(test_start_instant)
                            .as_secs_f64();
                        last_run_elapsed_s = e;
                        e
                    } else {
                        last_run_elapsed_s
                    };

                    // 3) Fiziksel tesis (3-aktüatör Mock) veya dış ProcessImage sensör okuması
                    if let Some(plant) = &mut plant_backend {
                        plant.step_plant(
                            &ao_volts,
                            dt_real,
                            estopped,
                            &calibrations,
                            &mut raw_buf,
                            &mut eng_buf,
                            &mut fault_buf,
                        );
                        for i in 0..8 {
                            pi_rt.write_input(i, raw_buf[i], eng_buf[i], global_ts_ns, fault_buf[i]);
                        }
                        for k in 0..3 {
                            pi_rt.write_input(
                                8 + k,
                                ao_volts[k],
                                ao_volts[k],
                                global_ts_ns,
                                SensorFault::None,
                            );
                        }
                    } else {
                        for i in 0..UI_CHANNEL_COUNT {
                            let snap = pi_rt.read_input(i);
                            raw_buf[i] = snap.raw;
                            eng_buf[i] = snap.eng;
                            fault_buf[i] = snap.fault;
                        }
                    }

                    // 4) Native Kaskat Yürütme + Her Sensör/Kontrolcü Emniyet Aralığı Denetimi
                    let mut ctrl_targets = [0.0f64; 4];
                    let mut ctrl_actuals = [0.0f64; 4];
                    let mut ctrl_outputs = [0.0f64; 4];
                    let mut ctrl_errors = [0.0f64; 4];
                    let mut target_vel_a = 0.0f64;
                    let mut target_acc_a = 0.0f64;

                    let mut active_stage_idx = executor.active_stage;
                    let mut total_stages = scenario.stages.len();
                    let mut completed_loops = executor.completed_loops;
                    let mut target_loops = scenario.loop_mode.target_loops_u64();
                    let mut completion_pct = if completed_cleanly { 100.0 } else { 0.0 };
                    let mut eta_remaining_s = 0.0;

                    for c in &controllers {
                        if c.id < 4 && c.feedback_channel < UI_CHANNEL_COUNT {
                            ctrl_actuals[c.id] = eng_buf[c.feedback_channel];
                        }
                    }

                    if running && !estopped {
                        let step_res = if let Some(ref mode) = active_tuning {
                            let mut targets = [ProfilePoint::default(); MAX_CONTROLLERS];
                            let mut active_mask = [false; MAX_CONTROLLERS];
                            let mut safe_idle_mask = [true; MAX_CONTROLLERS];
                            match mode {
                                ActiveTuningMode::Goto {
                                    controller_id,
                                    start_val,
                                    target,
                                    move_kind,
                                    start_instant,
                                } => {
                                    let t = start_instant.elapsed().as_secs_f64();
                                    if *controller_id < MAX_CONTROLLERS {
                                        targets[*controller_id] = TuningCurvePreset::eval_goto(
                                            *start_val, *target, *move_kind, t,
                                        );
                                        active_mask[*controller_id] = true;
                                        safe_idle_mask[*controller_id] = false;
                                    }
                                }
                                ActiveTuningMode::Curve {
                                    controller_id,
                                    preset,
                                    start_instant,
                                } => {
                                    let t = start_instant.elapsed().as_secs_f64();
                                    if *controller_id < MAX_CONTROLLERS {
                                        targets[*controller_id] = preset.eval(t);
                                        active_mask[*controller_id] = true;
                                        safe_idle_mask[*controller_id] = false;
                                    }
                                }
                            }
                            crate::cascade::CascadeStepResult {
                                targets,
                                active_mask,
                                safe_idle_mask,
                                active_stage_idx: 0,
                                total_stages: 1,
                                completed_loops: 0,
                                target_loops: 0,
                                completion_pct: 0.0,
                                eta_remaining_s: 0.0,
                                finished: false,
                                stage_timed_out: false,
                                timeout_limit_s: 0.0,
                                stage_changed: false,
                            }
                        } else {
                            executor.step(&scenario, &controllers, &eng_buf, elapsed_s, dt_real)
                        };
                        active_stage_idx = step_res.active_stage_idx;
                        total_stages = step_res.total_stages;
                        completed_loops = step_res.completed_loops;
                        target_loops = step_res.target_loops;
                        completion_pct = step_res.completion_pct;
                        eta_remaining_s = step_res.eta_remaining_s;
                        target_vel_a = step_res.targets[0].vel;
                        target_acc_a = step_res.targets[0].acc;

                        if step_res.stage_timed_out {
                            first_out_trip = FirstOutTripRecord {
                                tripped: true,
                                reason: SafetyTripReason::StageTimeout,
                                source_index: step_res.active_stage_idx,
                                is_controller: false,
                                measured_value: executor.stage_elapsed_s,
                                limit_min: 0.0,
                                limit_max: step_res.timeout_limit_s,
                                stage_index: step_res.active_stage_idx,
                                loop_index: step_res.completed_loops,
                                elapsed_s,
                            };
                            stats_rt.store_trip(first_out_trip);
                            pi_rt.trigger_estop();
                            running = false;
                            ao_volts = [0.0; 3];
                        } else if step_res.finished {
                            running = false;
                            completed_cleanly = true;
                            completion_pct = 100.0;
                            eta_remaining_s = 0.0;
                            ao_volts = [0.0; 3];
                            apply_safe_outputs(&controllers, &mut last_ctrl_outputs);
                        } else {
                            // Darbesiz geçiş (Bumpless Transfer)
                            if step_res.stage_changed {
                                for c in &controllers {
                                    if c.id < MAX_CONTROLLERS && c.closed_loop {
                                        let act = eng_buf
                                            .get(c.feedback_channel)
                                            .copied()
                                            .unwrap_or(0.0);
                                        let tgt = step_res.targets[c.id].value;
                                        pids[c.id]
                                            .bumpless_align(last_ctrl_outputs[c.id], tgt - act);
                                    }
                                }
                            }

                            // Sensör Çalışma Aralığı Emniyet Kontrolü (Her AI kanalı için ayrı)
                            let mut trip_hit: Option<FirstOutTripRecord> = None;
                            for cal in calibrations.iter().take(8) {
                                if !cal.safety_enabled || cal.is_output {
                                    continue;
                                }
                                let f = fault_buf[cal.channel_id];
                                let eng_v = eng_buf[cal.channel_id];
                                if f == SensorFault::WireBreak && cal.auto_stop_on_wire_break {
                                    trip_hit = Some(FirstOutTripRecord {
                                        tripped: true,
                                        reason: SafetyTripReason::SensorWireBreak,
                                        source_index: cal.channel_id,
                                        is_controller: false,
                                        measured_value: raw_buf[cal.channel_id],
                                        limit_min: cal.operating_min,
                                        limit_max: cal.operating_max,
                                        stage_index: active_stage_idx,
                                        loop_index: completed_loops,
                                        elapsed_s,
                                    });
                                    break;
                                }
                                if cal.auto_stop_on_out_of_range {
                                    if eng_v < cal.operating_min {
                                        trip_hit = Some(FirstOutTripRecord {
                                            tripped: true,
                                            reason: SafetyTripReason::SensorUnderMin,
                                            source_index: cal.channel_id,
                                            is_controller: false,
                                            measured_value: eng_v,
                                            limit_min: cal.operating_min,
                                            limit_max: cal.operating_max,
                                            stage_index: active_stage_idx,
                                            loop_index: completed_loops,
                                            elapsed_s,
                                        });
                                        break;
                                    } else if eng_v > cal.operating_max {
                                        trip_hit = Some(FirstOutTripRecord {
                                            tripped: true,
                                            reason: SafetyTripReason::SensorOverMax,
                                            source_index: cal.channel_id,
                                            is_controller: false,
                                            measured_value: eng_v,
                                            limit_min: cal.operating_min,
                                            limit_max: cal.operating_max,
                                            stage_index: active_stage_idx,
                                            loop_index: completed_loops,
                                            elapsed_s,
                                        });
                                        break;
                                    }
                                }
                            }

                            // Kontrolcü Çıkış Hesabı + Kontrolcü Emniyet Aralığı Kontrolü
                            if trip_hit.is_none() {
                                if let Some(hook) = &mut custom_hook {
                                    let mut hook_outs = [0.0f64; 4];
                                    let mut ctx = EngineStepContext {
                                        elapsed_s,
                                        dt_s: dt_real,
                                        estopped,
                                        running,
                                        targets: [
                                            step_res.targets[0].value,
                                            step_res.targets[1].value,
                                            step_res.targets[2].value,
                                            step_res.targets[3].value,
                                        ],
                                        outputs: &mut hook_outs,
                                        process_image: &pi_rt,
                                        calibrations: &calibrations,
                                        timestamp_ns: global_ts_ns,
                                    };
                                    hook.execute_tick(&mut ctx);
                                    ctrl_outputs = hook_outs;
                                    for i in 0..3 {
                                        ao_volts[i] = hook_outs[i];
                                        ctrl_targets[i] = step_res.targets[i].value;
                                        ctrl_errors[i] = ctrl_targets[i] - ctrl_actuals[i];
                                    }
                                } else {
                                    for c in &controllers {
                                        if !c.enabled || c.id >= MAX_CONTROLLERS {
                                            continue;
                                        }
                                        let actual = eng_buf
                                            .get(c.feedback_channel)
                                            .copied()
                                            .unwrap_or(0.0);
                                        let tgt = step_res.targets[c.id];

                                        let (out_val, err_val) = if step_res.safe_idle_mask[c.id] {
                                            (c.safety.safe_output, 0.0)
                                        } else if c.closed_loop {
                                            let co = pids[c.id].step(tgt, actual, dt_real);
                                            (
                                                co.output.clamp(c.safety.out_min, c.safety.out_max),
                                                co.following_error,
                                            )
                                        } else {
                                            let o = (tgt.value * c.open_loop_scale)
                                                .clamp(c.safety.out_min, c.safety.out_max);
                                            (o, tgt.value - actual)
                                        };

                                        // Kontrolcü çalışma aralığı ve takip hatası kontrolü
                                        if c.safety.enabled && c.safety.auto_stop_on_violation {
                                            if actual < c.safety.operating_min {
                                                trip_hit = Some(FirstOutTripRecord {
                                                    tripped: true,
                                                    reason: SafetyTripReason::ControllerUnderMin,
                                                    source_index: c.id,
                                                    is_controller: true,
                                                    measured_value: actual,
                                                    limit_min: c.safety.operating_min,
                                                    limit_max: c.safety.operating_max,
                                                    stage_index: active_stage_idx,
                                                    loop_index: completed_loops,
                                                    elapsed_s,
                                                });
                                                break;
                                            } else if actual > c.safety.operating_max {
                                                trip_hit = Some(FirstOutTripRecord {
                                                    tripped: true,
                                                    reason: SafetyTripReason::ControllerOverMax,
                                                    source_index: c.id,
                                                    is_controller: true,
                                                    measured_value: actual,
                                                    limit_min: c.safety.operating_min,
                                                    limit_max: c.safety.operating_max,
                                                    stage_index: active_stage_idx,
                                                    loop_index: completed_loops,
                                                    elapsed_s,
                                                });
                                                break;
                                            } else if err_val.abs() > c.safety.max_following_error
                                                && !step_res.safe_idle_mask[c.id]
                                            {
                                                trip_hit = Some(FirstOutTripRecord {
                                                    tripped: true,
                                                    reason: SafetyTripReason::ControllerFollowingError,
                                                    source_index: c.id,
                                                    is_controller: true,
                                                    measured_value: err_val,
                                                    limit_min: -c.safety.max_following_error,
                                                    limit_max: c.safety.max_following_error,
                                                    stage_index: active_stage_idx,
                                                    loop_index: completed_loops,
                                                    elapsed_s,
                                                });
                                                break;
                                            }
                                        }

                                        last_ctrl_outputs[c.id] = out_val;
                                        if c.id < 4 {
                                            ctrl_targets[c.id] = tgt.value;
                                            ctrl_outputs[c.id] = out_val;
                                            ctrl_errors[c.id] = err_val;
                                        }
                                        if c.id < 3 {
                                            ao_volts[c.id] = out_val;
                                        }
                                        pi_rt.write_output(c.output_channel, out_val, out_val, global_ts_ns);
                                    }
                                }
                            }

                            if let Some(rec) = trip_hit {
                                first_out_trip = rec;
                                stats_rt.store_trip(rec);
                                pi_rt.trigger_estop();
                                running = false;
                                ao_volts = [0.0; 3];
                                apply_safe_outputs(&controllers, &mut last_ctrl_outputs);
                                for c in &controllers {
                                    pi_rt.write_output(
                                        c.output_channel,
                                        c.safety.safe_output,
                                        c.safety.safe_output,
                                        global_ts_ns,
                                    );
                                }
                            }
                        }
                    } else {
                        for k in 0..3 {
                            pi_rt.write_output(8 + k, 0.0, 0.0, global_ts_ns);
                        }
                    }

                    // 5) Tam frekanslı Parquet LogFrame aktarımı (wait-free)
                    if running && logging_enabled {
                        let fault_count = fault_buf[..8]
                            .iter()
                            .filter(|f| **f != SensorFault::None)
                            .count() as f64;
                        let frame = LogFrame {
                            global_timestamp_ns: global_ts_ns,
                            test_elapsed_ms,
                            commands: [
                                ctrl_targets[0],
                                ctrl_targets[1],
                                ctrl_targets[2],
                                ao_volts[0],
                                ao_volts[1],
                                ao_volts[2],
                                target_vel_a,
                                target_acc_a,
                            ],
                            feedbacks: [
                                eng_buf[0], eng_buf[1], eng_buf[2], eng_buf[3],
                                eng_buf[4], eng_buf[5], eng_buf[6], eng_buf[7],
                                raw_buf[0], raw_buf[1], raw_buf[2], raw_buf[3],
                                raw_buf[4], raw_buf[5], raw_buf[6], raw_buf[7],
                            ],
                            aux_params: [
                                ctrl_errors[0],
                                ctrl_errors[1],
                                ctrl_errors[2],
                                jitter_us,
                                actual_hz_est,
                                active_stage_idx as f64,
                                completed_loops as f64,
                                completion_pct,
                                first_out_trip.reason as u8 as f64,
                                if estopped { 1.0 } else { 0.0 },
                                fault_count,
                                total_ticks as f64,
                            ],
                        };
                        if log_tx.push(frame).is_err() {
                            dropped_log_frames += 1;
                        }
                    }

                    // 6) UI telemetrisi (~200 Hz üst limit)
                    let min_ui_interval_s = if loop_hz <= 250.0 { 0.0 } else { 0.005 };
                    if min_ui_interval_s == 0.0
                        || tick_now
                            .saturating_duration_since(last_telemetry_instant)
                            .as_secs_f64()
                            >= min_ui_interval_s
                    {
                        last_telemetry_instant = tick_now;
                        let mut fc = [0u8; UI_CHANNEL_COUNT];
                        for i in 0..UI_CHANNEL_COUNT {
                            fc[i] = fault_buf[i] as u8;
                        }
                        let mut eng_disp = eng_buf;
                        let mut raw_disp = raw_buf;
                        for k in 0..3 {
                            eng_disp[8 + k] = ao_volts[k];
                            raw_disp[8 + k] = ao_volts[k];
                        }

                        let _ = telemetry_tx.push(TelemetryPoint {
                            elapsed_s,
                            ctrl_targets,
                            ctrl_actuals,
                            ctrl_outputs,
                            ctrl_errors,
                            channels_eng: eng_disp,
                            channels_raw: raw_disp,
                            channels_fault: fc,
                            loop_jitter_us: jitter_us,
                            actual_hz: actual_hz_est,
                            active_stage_idx,
                            total_stages,
                            completed_loops,
                            target_loops,
                            completion_pct,
                            eta_remaining_s,
                            completed_cleanly,
                            running,
                            estopped,
                            last_trip: first_out_trip,
                        });
                    }

                    // 7) İstatistikleri güncelle
                    total_ticks += 1;
                    ticks_in_window += 1;
                    let hz_dt = tick_now
                        .saturating_duration_since(last_hz_sample_instant)
                        .as_secs_f64();
                    if hz_dt >= 0.25 {
                        actual_hz_est = (ticks_in_window as f64) / hz_dt;
                        ticks_in_window = 0;
                        last_hz_sample_instant = tick_now;
                    }

                    stats_rt.running.store(running, Ordering::Relaxed);
                    stats_rt.estopped.store(pi_rt.is_estopped(), Ordering::Relaxed);
                    stats_rt
                        .completed_cleanly
                        .store(completed_cleanly, Ordering::Relaxed);
                    stats_rt
                        .loop_hz_actual_bits
                        .store(actual_hz_est.to_bits(), Ordering::Relaxed);
                    stats_rt
                        .last_jitter_us_bits
                        .store(jitter_us.to_bits(), Ordering::Relaxed);
                    stats_rt
                        .max_jitter_us_bits
                        .store(max_jitter_us.to_bits(), Ordering::Relaxed);
                    stats_rt.total_ticks.store(total_ticks, Ordering::Relaxed);
                    stats_rt
                        .dropped_log_frames
                        .store(dropped_log_frames, Ordering::Relaxed);
                    stats_rt
                        .elapsed_s_bits
                        .store(elapsed_s.to_bits(), Ordering::Relaxed);
                    stats_rt
                        .active_stage_idx
                        .store(active_stage_idx as u64, Ordering::Relaxed);
                    stats_rt
                        .total_stages
                        .store(total_stages as u64, Ordering::Relaxed);
                    stats_rt
                        .completed_loops
                        .store(completed_loops, Ordering::Relaxed);
                    stats_rt
                        .target_loops
                        .store(target_loops, Ordering::Relaxed);
                    stats_rt
                        .completion_pct_bits
                        .store(completion_pct.to_bits(), Ordering::Relaxed);
                    stats_rt
                        .eta_remaining_s_bits
                        .store(eta_remaining_s.to_bits(), Ordering::Relaxed);

                    // 8) Deterministik zamanlama (0.5 Hz'de < 2 ms E-Stop tepkisi, 25 kHz'de spin loop)
                    next_deadline += target_period;
                    let now_after = Instant::now();
                    if next_deadline > now_after {
                        let rem = next_deadline - now_after;
                        if rem > Duration::from_millis(4) {
                            let mut left = rem;
                            while left > Duration::from_millis(2)
                                && !shutdown_rt.load(Ordering::Acquire)
                                && !pi_rt.is_estopped()
                            {
                                let slice = left.min(Duration::from_millis(2));
                                thread::sleep(slice);
                                left = next_deadline.saturating_duration_since(Instant::now());
                            }
                            if !shutdown_rt.load(Ordering::Acquire) && !pi_rt.is_estopped() {
                                let final_rem =
                                    next_deadline.saturating_duration_since(Instant::now());
                                if !final_rem.is_zero() {
                                    sleeper.sleep(final_rem);
                                }
                            }
                        } else if rem > Duration::from_micros(250) {
                            sleeper.sleep(rem);
                        } else {
                            while Instant::now() < next_deadline {
                                std::hint::spin_loop();
                            }
                        }
                    } else if now_after.saturating_duration_since(next_deadline)
                        > target_period.saturating_mul(4)
                    {
                        next_deadline = now_after;
                    }
                }
            })
            .expect("core-rt-loop thread oluşturulamadı");

        RtEngineHandle {
            cmd_tx,
            process_image,
            stats,
            shutdown,
            join_handle: Some(join_handle),
            drop_join,
        }
    }
}

fn apply_safe_outputs(controllers: &[ControllerConfig], outputs: &mut [f64; MAX_CONTROLLERS]) {
    for c in controllers {
        if c.id < MAX_CONTROLLERS {
            outputs[c.id] = c.safety.safe_output;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cascade::ScenarioLoopMode;

    struct DummyTripPlant {
        force_pos: f64,
    }

    impl PlantStepBackend for DummyTripPlant {
        fn reset(&mut self) {
            self.force_pos = 0.0;
        }

        fn step_plant(
            &mut self,
            _ao_volts: &[f64; 3],
            _dt_s: f64,
            _estopped: bool,
            calibrations: &[ChannelCalibration],
            raw_out: &mut [f64; UI_CHANNEL_COUNT],
            eng_out: &mut [f64; UI_CHANNEL_COUNT],
            faults_out: &mut [SensorFault; UI_CHANNEL_COUNT],
        ) {
            for i in 0..8 {
                let phys = if i == 0 {
                    self.force_pos
                } else if i == 3 {
                    120.0 // Hat basıncı normal
                } else if i == 4 {
                    30.0 // Sıcaklık normal
                } else if i == 6 {
                    24.0 // Besleme voltajı normal
                } else if i == 7 {
                    111.0 // PT100 ohm normal
                } else {
                    0.0
                };
                if let Some(cal) = calibrations.get(i) {
                    let raw = cal.apply_eng_to_raw(phys);
                    let (eng, f) = cal.apply_raw_to_eng(raw);
                    raw_out[i] = raw;
                    eng_out[i] = eng;
                    faults_out[i] = f;
                }
            }
        }
    }

    #[test]
    fn sensor_operating_limit_triggers_first_out_auto_stop() {
        let pi = Arc::new(ProcessImage::new());
        let (log_tx, _log_rx) = rtrb::RingBuffer::new(1024);
        let (tel_tx, _tel_rx) = rtrb::RingBuffer::new(1024);
        let mut sc = CascadeScenario::preset_cascade_a_then_bc();
        sc.loop_mode = ScenarioLoopMode::FiniteLoops { count: 2 };
        let mut handle = RtLoopRunner::spawn(
            100.0,
            sc,
            ControllerConfig::default_three_controllers(),
            ChannelCalibration::default_channel_set(),
            pi,
            Some(Box::new(DummyTripPlant { force_pos: 99.5 })), // > 96.0 mm limit!
            log_tx,
            tel_tx,
        );
        handle.send(EngineCommand::StartTest);
        thread::sleep(Duration::from_millis(80));
        let snap = handle.stats.snapshot();
        assert!(snap.estopped, "Limit aşımında sistem otomatik durmalıydı");
        assert!(snap.last_trip.tripped);
        assert_eq!(snap.last_trip.reason, SafetyTripReason::SensorOverMax);
        assert_eq!(snap.last_trip.source_index, 0);
        handle.shutdown();
    }

    struct FirstOrderServoPlant {
        pos: f64,
    }

    impl PlantStepBackend for FirstOrderServoPlant {
        fn reset(&mut self) {
            self.pos = 0.0;
        }

        fn step_plant(
            &mut self,
            ao_volts: &[f64; 3],
            dt_s: f64,
            estopped: bool,
            calibrations: &[ChannelCalibration],
            raw_out: &mut [f64; UI_CHANNEL_COUNT],
            eng_out: &mut [f64; UI_CHANNEL_COUNT],
            faults_out: &mut [SensorFault; UI_CHANNEL_COUNT],
        ) {
            if !estopped {
                self.pos += ao_volts[0] * 12.0 * dt_s;
            }
            for i in 0..8 {
                let phys = match i {
                    0 => self.pos,
                    3 => 120.0,
                    4 => 30.0,
                    6 => 24.0,
                    7 => 111.0,
                    _ => 0.0,
                };
                if let Some(cal) = calibrations.get(i) {
                    let raw = cal.apply_eng_to_raw(phys);
                    let (eng, f) = cal.apply_raw_to_eng(raw);
                    raw_out[i] = raw;
                    eng_out[i] = eng;
                    faults_out[i] = f;
                }
            }
        }
    }

    #[test]
    fn tuning_goto_scurve_and_saved_curve_converge_safely() {
        let pi = Arc::new(ProcessImage::new());
        let (log_tx, _log_rx) = rtrb::RingBuffer::new(1024);
        let (tel_tx, mut tel_rx) = rtrb::RingBuffer::new(2048);
        let mut handle = RtLoopRunner::spawn(
            100.0,
            CascadeScenario::preset_cascade_a_then_bc(),
            ControllerConfig::default_three_controllers(),
            ChannelCalibration::default_channel_set(),
            pi,
            Some(Box::new(FirstOrderServoPlant { pos: 0.0 })),
            log_tx,
            tel_tx,
        );

        handle.send(EngineCommand::StartTuningGoto {
            controller_id: 0,
            target: 25.0,
            move_kind: TuningMoveKind::SCurve {
                max_vel: 80.0,
                max_acc: 300.0,
                max_jerk: 1200.0,
            },
        });
        thread::sleep(Duration::from_millis(900));
        let mut last = TelemetryPoint::default();
        while let Ok(pt) = tel_rx.pop() {
            last = pt;
        }
        assert!(last.running && !last.estopped);
        assert!(
            (last.ctrl_actuals[0] - 25.0).abs() < 3.0,
            "S-Curve Komuta Git 25 mm'ye yaklaşmalıydı, mevcut={}",
            last.ctrl_actuals[0]
        );

        let preset = TuningCurvePreset::default_presets().into_iter().nth(2).unwrap();
        handle.send(EngineCommand::StartTuningCurve {
            controller_id: 0,
            preset: Box::new(preset),
        });
        thread::sleep(Duration::from_millis(400));
        while let Ok(pt) = tel_rx.pop() {
            last = pt;
        }
        assert!(last.running && !last.estopped);
        assert!(last.ctrl_targets[0].is_finite() && last.ctrl_targets[0] > 0.0);

        handle.send(EngineCommand::StopTuningOverride);
        thread::sleep(Duration::from_millis(60));
        assert!(!handle.stats.snapshot().running);
        handle.shutdown();
    }

    #[test]
    fn two_independent_scenarios_run_concurrently_and_isolate_estop() {
        let mut sc1 = CascadeScenario::preset_force_time_formula();
        sc1.loop_mode = ScenarioLoopMode::InfiniteLoop;
        let mut sc2 = CascadeScenario::preset_position_time_scurve();
        sc2.loop_mode = ScenarioLoopMode::SingleRun;
        sc2.stages = vec![{
            let mut st = crate::cascade::CascadeStage::new("Hızlı Tek Adım");
            st.actions = vec![(0, crate::cascade::StageAction::ConstantTarget(5.0))];
            st.conditions = vec![crate::cascade::TransitionCondition::StageDuration {
                seconds: 0.25,
            }];
            st.nominal_duration_s = 0.25;
            st
        }];

        let (lt1, _lr1) = rtrb::RingBuffer::new(1024);
        let (tt1, _tr1) = rtrb::RingBuffer::new(1024);
        let mut r1 = RtLoopRunner::spawn(
            100.0,
            sc1,
            ControllerConfig::default_three_controllers(),
            ChannelCalibration::default_channel_set(),
            Arc::new(ProcessImage::new()),
            Some(Box::new(FirstOrderServoPlant { pos: 0.0 })),
            lt1,
            tt1,
        );

        let (lt2, _lr2) = rtrb::RingBuffer::new(1024);
        let (tt2, _tr2) = rtrb::RingBuffer::new(1024);
        let mut r2 = RtLoopRunner::spawn(
            50.0,
            sc2,
            ControllerConfig::default_three_controllers(),
            ChannelCalibration::default_channel_set(),
            Arc::new(ProcessImage::new()),
            Some(Box::new(FirstOrderServoPlant { pos: 0.0 })),
            lt2,
            tt2,
        );

        r1.send(EngineCommand::StartTest);
        r2.send(EngineCommand::StartTest);
        thread::sleep(Duration::from_millis(80));
        r1.trigger_estop();
        thread::sleep(Duration::from_millis(450));

        let s1 = r1.stats.snapshot();
        let s2 = r2.stats.snapshot();
        assert!(s1.estopped && !s1.running, "Runner 1 E-Stop olmalıydı");
        assert!(
            !s2.estopped && s2.completed_cleanly && (s2.completion_pct - 100.0).abs() < 1e-6,
            "Runner 2 izole biçimde %100 tamamlanmalıydı: {:?}",
            s2
        );

        r1.shutdown();
        r2.shutdown();
    }
}
