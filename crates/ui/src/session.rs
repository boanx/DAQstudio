use crate::decimation::TelemetryHistory;
use core_engine::{
    CascadeScenario, ChannelCalibration, ControllerConfig, EngineCommand, LogFrame, ProcessImage,
    RtEngineHandle, RtLoopRunner, TelemetryPoint,
};
use data_logger::{LoggerConfig, ParquetLoggerHandle};
use drivers::CoupledHydraulicPlant;
use std::path::Path;
use std::sync::Arc;

/// Bağımsız çalışan tek bir test senaryosu oturumu (kendi RT kontrol döngüsü,
/// telemetri geçmişi ve Parquet kayıt işçisi ile).
pub struct TestSession {
    pub id: usize,
    pub name: String,
    pub scenario: CascadeScenario,
    pub controllers: Vec<ControllerConfig>,
    pub calibrations: Vec<ChannelCalibration>,
    pub engine: RtEngineHandle,
    pub telemetry_rx: rtrb::Consumer<TelemetryPoint>,
    pub history: TelemetryHistory,
    pub logger: Option<ParquetLoggerHandle>,
    pub loop_hz_edit: f64,
    pub logging_enabled: bool,
    /// `true`: tamamen izole sanal tesis (`ProcessImage` + `CoupledHydraulicPlant`).
    /// `false`: `DaqStudioApp::shared_hw_image` üzerinden gerçek kontrolcülere bağlı.
    pub use_isolated_simulator: bool,
}

impl TestSession {
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        id: usize,
        name: String,
        scenario: CascadeScenario,
        controllers: Vec<ControllerConfig>,
        calibrations: Vec<ChannelCalibration>,
        shared_hw_image: Arc<ProcessImage>,
        logs_dir: &Path,
        loop_hz: f64,
        use_isolated_simulator: bool,
    ) -> Self {
        let clamped_hz = loop_hz.clamp(core_engine::MIN_LOOP_HZ, core_engine::MAX_LOOP_HZ);
        let (log_tx, log_rx) = rtrb::RingBuffer::<LogFrame>::new(262_144);
        let (tel_tx, tel_rx) = rtrb::RingBuffer::<TelemetryPoint>::new(32_768);

        let slug: String = name
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '_' })
            .collect();
        let session_log_dir = logs_dir.join(format!("slot_{id}_{slug}"));
        let logger = ParquetLoggerHandle::spawn(
            LoggerConfig {
                output_dir: session_log_dir,
                scenario_name: scenario.name.clone(),
                loop_hz: clamped_hz,
                scenario_json: serde_json::to_string(&scenario).unwrap_or_default(),
                calibrations: calibrations.clone(),
                ..Default::default()
            },
            log_rx,
        )
        .ok();

        let (process_image, plant_backend): (
            Arc<ProcessImage>,
            Option<Box<dyn core_engine::PlantStepBackend>>,
        ) = if use_isolated_simulator {
            (
                Arc::new(ProcessImage::new()),
                Some(Box::new(CoupledHydraulicPlant::new())),
            )
        } else {
            (shared_hw_image, None)
        };

        let engine = RtLoopRunner::spawn(
            clamped_hz,
            scenario.clone(),
            controllers.clone(),
            calibrations.clone(),
            process_image,
            plant_backend,
            log_tx,
            tel_tx,
        );

        Self {
            id,
            name,
            scenario,
            controllers,
            calibrations,
            engine,
            telemetry_rx: tel_rx,
            history: TelemetryHistory::new(40_000),
            logger,
            loop_hz_edit: clamped_hz,
            logging_enabled: false,
            use_isolated_simulator,
        }
    }

    pub fn drain_telemetry(&mut self) {
        while let Ok(pt) = self.telemetry_rx.pop() {
            self.history.push(pt);
        }
    }

    pub fn start(&self) {
        self.engine
            .send(EngineCommand::SetCascadeScenario(Box::new(
                self.scenario.clone(),
            )));
        self.engine
            .send(EngineCommand::SetLoggingEnabled(self.logging_enabled));
        self.engine.send(EngineCommand::StartTest);
    }

    pub fn stop(&self) {
        self.engine.send(EngineCommand::StopTest);
    }

    pub fn estop(&self) {
        self.engine.trigger_estop();
    }

    pub fn shutdown_cleanly(&mut self) {
        self.engine.shutdown();
        if let Some(logger) = self.logger.take() {
            let _ = logger.stop_and_finalize();
        }
    }
}

impl Drop for TestSession {
    fn drop(&mut self) {
        self.shutdown_cleanly();
    }
}
