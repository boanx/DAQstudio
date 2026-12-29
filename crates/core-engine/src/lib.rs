pub mod calibration;
pub mod cascade;
pub mod clock;
pub mod control;
pub mod hal;
pub mod ipc;
pub mod profiles;
pub mod quantities;
pub mod rt_loop;
pub mod safety;

/// Kullanıcı onaylı deterministik kontrol / örnekleme frekansı sınırları.
pub const MIN_LOOP_HZ: f64 = 0.5;
pub const MAX_LOOP_HZ: f64 = 25_000.0;
pub const DEFAULT_LOOP_HZ: f64 = 20.0;

pub use calibration::{
    celsius_to_pt_resistance, fit_least_squares, pt_resistance_to_celsius, CalibrationMethod,
    ChannelCalibration, PchipCurve, SensorFault,
};
pub use cascade::{
    ActionIndepVar, CascadeExecutor, CascadeScenario, CascadeStage, CascadeStepResult, CompareOp,
    ControllerConfig, ElseBranchMode, LogicCombine, ScenarioLoopMode, StageAction, StageJumpTarget,
    TransitionCondition, MAX_CONTROLLERS, MAX_STAGE_CONDITIONS,
};
pub use clock::ClockSync;
pub use control::{
    AxisTuningParams, BiquadFilter, ControlOutput, FirstOrderLpf, PidFfController,
    TuningCurvePreset, TuningMoveKind,
};
pub use hal::{
    ChannelDescriptor, DeviceConfig, DriverCapabilityReport, DriverError, DriverState,
    HardwareDriver, IoWorkerHandle, VendorKind,
};
pub use ipc::{
    AtomicChannelSlot, ChannelSnapshot, DeviceStatusSlot, EngineCommand, EngineStepContext,
    LogFrame, PlantStepBackend, ProcessImage, RtPlanHook, RtStatsSnapshot, TelemetryPoint,
    LOG_AUX_COUNT, LOG_CMD_COUNT, LOG_FB_COUNT, MAX_CHANNELS, MAX_DEVICES, UI_CHANNEL_COUNT,
};
pub use profiles::{
    eval_scurve_7seg, AxisScenarioConfig, CompiledFormula, CurveSource, DualAxisScenario,
    FormulaVars, IndepVar, PositionForceSubMode, ProfilePoint, ScenarioAxisConfig,
    ScenarioDomainMode, TableInterpMode, TableProfile, TableRepeatMode, WaveformKind,
};
pub use quantities::{
    ElectricalInputKind, ElectricalPreset, MeasurementUnit, PhysicalQuantity, UnitSystem,
};
pub use rt_loop::{RtEngineHandle, RtLoopRunner, SharedRtStats};
pub use safety::{ControllerSafetyLimits, FirstOutTripRecord, SafetyPolicy, SafetyTripReason};
