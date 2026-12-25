#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use core_engine::{
    CascadeScenario, ChannelCalibration, CompiledFormula, ControllerConfig, EngineCommand,
    FormulaVars, LogFrame, ProcessImage, RtLoopRunner, SafetyTripReason, ScenarioLoopMode,
    SensorFault, TableInterpMode, TableProfile, TableRepeatMode, TelemetryPoint,
};
use data_logger::{inspect_parquet_file, LoggerConfig, ParquetLoggerHandle};
use drivers::{CoupledHydraulicPlant, DriverRegistry};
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
    // Hızlı doğrulama için kısa dwell ve düşük nominal süre
    if let Some(s1) = sc.stages.get_mut(0) {
        s1.timeout_s = Some(15.0);
        s1.nominal_duration_s = 0.8;
    }
    if let Some(s2) = sc.stages.get_mut(1) {
        s2.conditions = vec![core_engine::TransitionCondition::StageDuration { seconds: 0.3 }];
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
    ctrls2[0].safety.operating_max = 15.0; // Silindir A 40 mm'ye giderken 15 mm'de kesmeli!
    let mut cals2 = cals;
    cals2[0].operating_max = 90.0; // Sensör değil kontrolcü limiti yakalasın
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
    let initial_scenario = CascadeScenario::preset_cascade_a_then_bc();

    let pi = Arc::new(ProcessImage::new());
    let (log_tx, log_rx) = rtrb::RingBuffer::<LogFrame>::new(262_144);
    let (tel_tx, tel_rx) = rtrb::RingBuffer::<TelemetryPoint>::new(32_768);

    // Parquet Logger (arka planda beklemede)
    let _logger = ParquetLoggerHandle::spawn(
        LoggerConfig {
            output_dir: logs_dir.join("session_live"),
            scenario_name: initial_scenario.name.clone(),
            loop_hz: core_engine::DEFAULT_LOOP_HZ,
            scenario_json: serde_json::to_string(&initial_scenario).unwrap_or_default(),
            calibrations: calibrations.clone(),
            ..Default::default()
        },
        log_rx,
    )
    .ok();

    let engine = RtLoopRunner::spawn(
        core_engine::DEFAULT_LOOP_HZ,
        initial_scenario,
        controllers.clone(),
        calibrations.clone(),
        pi,
        Some(Box::new(CoupledHydraulicPlant::new())),
        log_tx,
        tel_tx,
    );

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
                engine,
                tel_rx,
                controllers,
                calibrations,
                driver_reports,
            )))
        }),
    )
}
