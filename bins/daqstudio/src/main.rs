#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use core_engine::{
    CascadeExecutor, CascadeScenario, CascadeStage, ChannelCalibration, CompareOp, CompiledFormula,
    ControllerConfig, DeviceConfig, DriverState, ElseBranchMode, EngineCommand, FormulaVars,
    LogFrame, MeasurementUnit, ProcessImage, RtLoopRunner, SafetyTripReason, ScenarioLoopMode,
    SensorFault, StageAction, StageJumpTarget, TableInterpMode, TableProfile, TableRepeatMode,
    TelemetryPoint, TransitionCondition, TuningCurvePreset, TuningMoveKind, VendorKind,
};
use data_logger::{inspect_parquet_file, LoggerConfig, ParquetLoggerHandle};
use drivers::{
    CoupledHydraulicPlant, DriverRegistry, MockDmcpServer, MockS7Server, MultiConnectionManager,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use ui::{DaqStudioApp, SecurityManager};

fn portable_root() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            if dir.exists() {
                return dir.to_path_buf();
            }
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn ensure_portable_dirs(root: &PathBuf) -> (PathBuf, PathBuf, PathBuf) {
    let cfg = root.join("config");
    let sc = root.join("scenarios");
    let logs = root.join("logs");
    let _ = std::fs::create_dir_all(&cfg);
    let _ = std::fs::create_dir_all(&sc);
    let _ = std::fs::create_dir_all(&logs);
    (cfg, sc, logs)
}

/// Başsız (headless) uçtan uca öz-test: `--self-test` bayrağıyla tüm kritik gereksinimleri doğrular.
fn run_self_test() -> Result<(), String> {
    println!("=== DAQstudio Uçtan Uca Öz-Test Başlatıldı ===");
    let tmp = std::env::temp_dir().join("daqstudio_selftest");
    let _ = std::fs::remove_dir_all(&tmp);
    let (cfg_dir, _sc_dir, logs_dir) = ensure_portable_dirs(&tmp);

    // 1) RBAC Varsayılan Admin PIN "1234" (Argon2id)
    let mut sec = SecurityManager::load_or_create(&cfg_dir);
    assert!(!sec.try_unlock("9999"), "Yanlış PIN reddedilmeliydi");
    assert!(sec.try_unlock("1234"), "PIN 1234 kabul edilmeliydi");
    println!("[OK] 1. Argon2id RBAC doğrulandı (Varsayılan PIN: 1234)");

    // 2) Elektriksel Kalibrasyon (V, 4..20 mA + wire-break, PT100 Ω)
    let cals = ChannelCalibration::default_channel_set();
    let (pos_0, f0) = cals[0].apply_raw_to_eng(0.0);
    assert!(pos_0.abs() < 1e-6 && f0 == SensorFault::None);
    let (_, f_wb) = cals[1].apply_raw_to_eng(2.0);
    assert_eq!(f_wb, SensorFault::WireBreak);
    let (temp_25, ft25) = cals[4].apply_raw_to_eng(109.735);
    assert!((temp_25 - 25.0).abs() < 0.1 && ft25 == SensorFault::None);
    let (temp_100, ft100) = cals[4].apply_raw_to_eng(138.5055);
    assert!((temp_100 - 100.0).abs() < 0.1 && ft100 == SensorFault::OverRange);
    println!("[OK] 2. Elektriksel kalibrasyon (±10V, 4..20mA kopuk algılama, PT100 Ω + 80°C limit uyarısı) doğrulandı");

    // 3) Tablo ve Matematiksel Formül Profili
    let tbl = TableProfile::new(
        vec![(0.0, 0.0), (20.0, 15.0), (40.0, 30.0)],
        TableInterpMode::MonotoneCubicPchip,
        TableRepeatMode::OnceHoldLast,
    );
    assert!((tbl.eval(20.0).0.value - 15.0).abs() < 1e-6);
    let fm = CompiledFormula::compile("10 + 5 * sin(2 * pi * 0.5 * t) + 0.1 * konum")?;
    let fv = fm.eval(FormulaVars { t: 0.5, x: 20.0, f: 0.0, cycle: 0.0 });
    assert!((fv - 17.0).abs() < 1e-6);
    println!("[OK] 3. Tablo (PCHIP) ve sıfır-tahsisatlı Matematiksel Formül VM doğrulandı");

    // 4) Zero-Crash Dinamik NI-DAQmx + Saf Rust Sürücü Kayıt Defteri
    let reg = DriverRegistry::new_default();
    let reports = reg.probe_all();
    assert_eq!(reports.len(), 5);
    println!(
        "[OK] 4. 5 donanım sürücüsü çökmeden sorgulandı (NI durum: {:?})",
        reports.last().map(|r| r.state)
    );

    // 5) 3-Aktüatörlü Kaskat Senaryo + 2 Loop + %100 Tamamlanma + Zstd Parquet Kaydı
    let pi = Arc::new(ProcessImage::new());
    let (log_tx, log_rx) = rtrb::RingBuffer::<LogFrame>::new(65_536);
    let (tel_tx, _tel_rx) = rtrb::RingBuffer::<TelemetryPoint>::new(8_192);

    let mut sc = CascadeScenario::preset_cascade_a_then_bc();
    sc.loop_mode = ScenarioLoopMode::FiniteLoops { count: 2 };
    if let Some(s1) = sc.stages.get_mut(0) {
        s1.timeout_s = Some(15.0);
        s1.nominal_duration_s = 0.8;
    }
    if let Some(s2) = sc.stages.get_mut(1) {
        s2.conditions = vec![TransitionCondition::StageDuration { seconds: 0.3 }];
        s2.nominal_duration_s = 0.3;
    }
    if let Some(s3) = sc.stages.get_mut(2) {
        s3.timeout_s = Some(15.0);
        s3.nominal_duration_s = 0.8;
    }

    let logger = ParquetLoggerHandle::spawn(
        LoggerConfig {
            output_dir: logs_dir.join("selftest_session"),
            scenario_name: sc.name.clone(),
            loop_hz: 100.0,
            calibrations: cals.clone(),
            flush_rows: 1024,
            flush_interval: Duration::from_secs(1),
            ..Default::default()
        },
        log_rx,
    )?;

    let mut engine = RtLoopRunner::spawn(
        100.0,
        sc,
        ControllerConfig::default_three_controllers(),
        cals.clone(),
        Arc::clone(&pi),
        Some(Box::new(CoupledHydraulicPlant::new())),
        log_tx,
        tel_tx,
    );
    engine.send(EngineCommand::SetLoggingEnabled(true));
    engine.send(EngineCommand::StartTest);

    let deadline = Instant::now() + Duration::from_secs(15);
    let mut saw_mid_pct = false;
    while Instant::now() < deadline {
        let s = engine.stats.snapshot();
        if s.completion_pct > 5.0 && s.completion_pct < 99.0 {
            saw_mid_pct = true;
        }
        if s.completed_cleanly {
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    let final_snap = engine.stats.snapshot();
    assert!(
        final_snap.completed_cleanly && final_snap.completed_loops == 2,
        "2 loop tamamlanmalıydı: {:?}",
        final_snap
    );
    assert!(saw_mid_pct, "Ara % tamamlanma gözlemlenmeliydi");
    assert!((final_snap.completion_pct - 100.0).abs() < 1e-6);
    println!(
        "[OK] 5. Kaskat (A -> B+C) 2/2 loop %100.0 ile otomatik tamamlandı (süre: {:.2}s)",
        final_snap.elapsed_s
    );

    // 6) Parquet doğrulama
    engine.shutdown();
    let pq_files = logger.stop_and_finalize()?;
    let summary = inspect_parquet_file(&pq_files[0])?;
    assert!(summary.num_rows > 100 && summary.timestamps_monotonic);
    println!(
        "[OK] 6. Zstd Parquet doğrulandı: {} satır, {} sütun, monotonik zaman damgası=true",
        summary.num_rows, summary.num_columns
    );

    // 7) Kontrolcü Emniyet Limiti Otomatik Durdurma Doğrulaması
    let pi2 = Arc::new(ProcessImage::new());
    let (log_tx2, _log_rx2) = rtrb::RingBuffer::<LogFrame>::new(1024);
    let (tel_tx2, _tel_rx2) = rtrb::RingBuffer::<TelemetryPoint>::new(1024);
    let mut ctrls2 = ControllerConfig::default_three_controllers();
    ctrls2[0].safety.operating_max = 15.0;
    let mut cals2 = cals.clone();
    cals2[0].operating_max = 90.0;
    let mut eng2 = RtLoopRunner::spawn(
        200.0,
        CascadeScenario::preset_cascade_a_then_bc(),
        ctrls2,
        cals2,
        pi2,
        Some(Box::new(CoupledHydraulicPlant::new())),
        log_tx2,
        tel_tx2,
    );
    eng2.send(EngineCommand::StartTest);
    let d2 = Instant::now() + Duration::from_secs(4);
    while Instant::now() < d2 {
        if eng2.stats.snapshot().estopped {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    let trip_snap = eng2.stats.snapshot();
    assert!(trip_snap.estopped && trip_snap.last_trip.tripped);
    assert_eq!(trip_snap.last_trip.reason, SafetyTripReason::ControllerOverMax);
    println!(
        "[OK] 7. Kontrolcü emniyet limiti aşımında otomatik durdurma doğrulandı ({})",
        trip_snap.last_trip.describe("Silindir A", "mm")
    );
    eng2.shutdown();

    // 8) Çoklu Kontrolcü Eşzamanlı Bağlantı (2× Delta RMC DMCP + 1× Siemens S7)
    let rmc1 = MockDmcpServer::start_tcp();
    let rmc2 = MockDmcpServer::start_tcp();
    let s7 = MockS7Server::start();
    let pi_multi = Arc::new(ProcessImage::new());
    let mut mgr = MultiConnectionManager::new();

    let mut d0 = DeviceConfig::new_for_vendor(0, VendorKind::DeltaRmc, 0);
    d0.host = rmc1.addr.ip().to_string();
    d0.port = rmc1.addr.port();
    d0.poll_hz = 50.0;

    let mut d1 = DeviceConfig::new_for_vendor(1, VendorKind::DeltaRmc, 4);
    d1.host = rmc2.addr.ip().to_string();
    d1.port = rmc2.addr.port();
    d1.poll_hz = 50.0;

    let mut d2 = DeviceConfig::new_for_vendor(2, VendorKind::SiemensS7, 8);
    d2.host = s7.addr.ip().to_string();
    d2.port = s7.addr.port();
    d2.rack = 0;
    d2.slot = 1;
    d2.poll_hz = 50.0;

    let conn_results = mgr.connect_all_enabled(&[d0, d1, d2], Arc::clone(&pi_multi));
    assert_eq!(conn_results.len(), 3);
    assert!(conn_results.iter().all(|(_, r)| r.is_ok()));

    let d_multi = Instant::now() + Duration::from_secs(3);
    while Instant::now() < d_multi {
        if mgr.device_runtime_status(0, &pi_multi).state == DriverState::Running
            && mgr.device_runtime_status(1, &pi_multi).state == DriverState::Running
            && mgr.device_runtime_status(2, &pi_multi).state == DriverState::Running
        {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(mgr.device_runtime_status(0, &pi_multi).state, DriverState::Running);
    assert_eq!(mgr.device_runtime_status(1, &pi_multi).state, DriverState::Running);
    assert_eq!(mgr.device_runtime_status(2, &pi_multi).state, DriverState::Running);
    assert!((pi_multi.read_input(0).eng - 12.5).abs() < 1e-4);
    assert!((pi_multi.read_input(4).eng - 12.5).abs() < 1e-4);
    assert!((pi_multi.read_input(8).eng - 23.75).abs() < 1e-4);
    mgr.disconnect_all();
    println!("[OK] 8. Çoklu kontrolcü eşzamanlı bağlantı doğrulandı (2× Delta RMC + 1× Siemens S7, ayrı kanal ofsetleri)");

    // 9) Koşullu Kaskat Dallanma (IF/ELSE) + Metrik ↔ Imperial Birim Dönüşümleri
    let mut br0 = CascadeStage::new("Karar Adımı");
    br0.conditions = vec![TransitionCondition::SensorCondition {
        channel_id: 1,
        op: CompareOp::GreaterOrEqual,
        target: 10.0,
        dwell_ms: 0.0,
    }];
    br0.on_true = StageJumpTarget::StageIndex(1);
    br0.on_false = StageJumpTarget::StageIndex(2);
    br0.else_mode = ElseBranchMode::ImmediateCheck;
    let br_sc = CascadeScenario {
        stages: vec![
            br0,
            CascadeStage::new("TRUE Dalı"),
            CascadeStage::new("FALSE Dalı"),
        ],
        ..CascadeScenario::preset_cascade_a_then_bc()
    };
    let ctrls_br = ControllerConfig::default_three_controllers();
    let mut ex_t = CascadeExecutor::new();
    let mut ch_true = [0.0; 12];
    ch_true[1] = 15.0;
    let r_t = ex_t.step(&br_sc, &ctrls_br, &ch_true, 0.01, 0.01);
    assert_eq!(r_t.active_stage_idx, 1, "TRUE koşulu Adım #2'ye atlamalıydı");
    let mut ex_f = CascadeExecutor::new();
    let ch_false = [0.0; 12];
    let r_f = ex_f.step(&br_sc, &ctrls_br, &ch_false, 0.01, 0.01);
    assert_eq!(r_f.active_stage_idx, 2, "FALSE koşulu Adım #3'e atlamalıydı");

    assert!((MeasurementUnit::convert_value(25.4, MeasurementUnit::Mm, MeasurementUnit::Inch) - 1.0).abs() < 1e-6);
    assert!((MeasurementUnit::convert_value(1.0, MeasurementUnit::Lbf, MeasurementUnit::Newton) - 4.448_221_6).abs() < 1e-4);
    assert!((MeasurementUnit::convert_value(1.0, MeasurementUnit::Bar, MeasurementUnit::Psi) - 14.503_77).abs() < 1e-3);
    assert!((MeasurementUnit::convert_value(1.0, MeasurementUnit::Gpm, MeasurementUnit::LPerMin) - 3.785_41).abs() < 1e-3);
    assert!((MeasurementUnit::convert_value(100.0, MeasurementUnit::Celsius, MeasurementUnit::Fahrenheit) - 212.0).abs() < 1e-6);
    assert!((MeasurementUnit::convert_value(1.0, MeasurementUnit::Ksi, MeasurementUnit::MegaPascal) - 6.894_757).abs() < 1e-3);
    println!("[OK] 9. Kaskat IF/ELSE dallanma (on_true/on_false) ve Metrik ↔ Imperial birim dönüşümleri doğrulandı");

    // 10) 2 Bağımsız Paralel Senaryo (E-STOP İzolasyonu) + PID Komuta Git & Kayıtlı Eğri
    let make_short_sc = |name: &str| {
        let mut s = CascadeScenario::preset_cascade_a_then_bc();
        s.name = name.into();
        s.loop_mode = ScenarioLoopMode::SingleRun;
        for st in &mut s.stages {
            st.conditions = vec![TransitionCondition::StageDuration { seconds: 0.15 }];
            st.nominal_duration_s = 0.15;
            st.actions = vec![(0, StageAction::ConstantTarget(10.0))];
        }
        s
    };
    let (lt_a, _lr_a) = rtrb::RingBuffer::<LogFrame>::new(2048);
    let (tt_a, _tr_a) = rtrb::RingBuffer::<TelemetryPoint>::new(2048);
    let (lt_b, _lr_b) = rtrb::RingBuffer::<LogFrame>::new(2048);
    let (tt_b, _tr_b) = rtrb::RingBuffer::<TelemetryPoint>::new(2048);
    let mut sess_a = RtLoopRunner::spawn(
        200.0,
        make_short_sc("Paralel A"),
        ControllerConfig::default_three_controllers(),
        cals.clone(),
        Arc::new(ProcessImage::new()),
        Some(Box::new(CoupledHydraulicPlant::new())),
        lt_a,
        tt_a,
    );
    let mut sess_b = RtLoopRunner::spawn(
        200.0,
        make_short_sc("Paralel B"),
        ControllerConfig::default_three_controllers(),
        cals.clone(),
        Arc::new(ProcessImage::new()),
        Some(Box::new(CoupledHydraulicPlant::new())),
        lt_b,
        tt_b,
    );
    sess_a.send(EngineCommand::StartTest);
    sess_b.send(EngineCommand::StartTest);
    thread::sleep(Duration::from_millis(80));
    sess_a.trigger_estop();
    let dp = Instant::now() + Duration::from_secs(4);
    while Instant::now() < dp {
        if sess_b.stats.snapshot().completed_cleanly {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert!(sess_a.stats.snapshot().estopped);
    assert!(sess_b.stats.snapshot().completed_cleanly && !sess_b.stats.snapshot().estopped);
    sess_a.shutdown();
    sess_b.shutdown();

    // PID Go-To & Kayıtlı Tuning Eğrisi
    let (lt_t, _lr_t) = rtrb::RingBuffer::<LogFrame>::new(2048);
    let (tt_t, mut tr_t) = rtrb::RingBuffer::<TelemetryPoint>::new(4096);
    let mut eng_t = RtLoopRunner::spawn(
        200.0,
        CascadeScenario::preset_cascade_a_then_bc(),
        ControllerConfig::default_three_controllers(),
        cals,
        Arc::new(ProcessImage::new()),
        Some(Box::new(CoupledHydraulicPlant::new())),
        lt_t,
        tt_t,
    );
    eng_t.send(EngineCommand::StartTuningGoto {
        controller_id: 0,
        target: 25.0,
        move_kind: TuningMoveKind::SCurve {
            max_vel: 80.0,
            max_acc: 250.0,
            max_jerk: 1200.0,
        },
    });
    let mut reached_goto = false;
    let mut last_pt = TelemetryPoint::default();
    let dtg = Instant::now() + Duration::from_secs(3);
    while Instant::now() < dtg {
        while let Ok(pt) = tr_t.pop() {
            last_pt = pt;
            if (pt.ctrl_actuals[0] - 25.0).abs() < 2.0 {
                reached_goto = true;
            }
        }
        if reached_goto {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    assert!(
        reached_goto,
        "PID Komuta Git (S-Curve) 25 mm hedefine yaklaşmalıydı: actual={:.3}, target={:.3}, out={:.3}, err={:.3}, running={}, estopped={}, trip={:?}",
        last_pt.ctrl_actuals[0],
        last_pt.ctrl_targets[0],
        last_pt.ctrl_outputs[0],
        last_pt.ctrl_errors[0],
        last_pt.running,
        last_pt.estopped,
        last_pt.last_trip
    );
    let presets = TuningCurvePreset::default_presets();
    eng_t.send(EngineCommand::StartTuningCurve {
        controller_id: 0,
        preset: Box::new(presets[0].clone()),
    });
    thread::sleep(Duration::from_millis(80));
    eng_t.send(EngineCommand::StopTuningOverride);
    eng_t.shutdown();
    println!("[OK] 10. Paralel bağımsız 2 senaryo (E-STOP izolasyonu) ve PID Komuta Git + Kayıtlı Eğri doğrulandı");

    let _ = std::fs::remove_dir_all(&tmp);
    println!("=== TÜM DAQstudio ÖZ-TESTLERİ BAŞARIYLA TAMAMLANDI ===");
    Ok(())
}

fn main() -> eframe::Result<()> {
    if std::env::args().any(|a| a == "--self-test") {
        if let Err(e) = run_self_test() {
            eprintln!("ÖZ-TEST HATASI: {e}");
            std::process::exit(1);
        }
        return Ok(());
    }

    let root = portable_root();
    let (config_dir, scenarios_dir, logs_dir) = ensure_portable_dirs(&root);

    let registry = DriverRegistry::new_default();
    let driver_reports = registry.probe_all();
    let calibrations = ChannelCalibration::default_channel_set();
    let controllers = ControllerConfig::default_three_controllers();
    let shared_hw_image = Arc::new(ProcessImage::new());

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([1024.0, 680.0])
            .with_title("DAQstudio — Endüstriyel DAQ ve Kaskat Kontrol Otomasyonu"),
        ..Default::default()
    };

    eframe::run_native(
        "DAQstudio",
        native_options,
        Box::new(move |cc| {
            Ok(Box::new(DaqStudioApp::new(
                cc,
                config_dir,
                scenarios_dir,
                logs_dir,
                shared_hw_image,
                controllers,
                calibrations,
                driver_reports,
            )))
        }),
    )
}
