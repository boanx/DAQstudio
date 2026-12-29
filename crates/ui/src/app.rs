use crate::rbac::SecurityManager;
use crate::session::TestSession;
use crate::theme::*;
use crate::views::admin_hw::{load_devices_toml, show_admin_hw_view, AdminHwViewState};
use crate::views::calibration::{show_calibration_view, CalibrationViewState};
use crate::views::node_editor::{show_node_editor_view, NodeEditorState};
use crate::views::operator::{show_operator_view, OperatorViewState, SessionStripAction};
use crate::views::scenario_editor::{show_scenario_editor_view, ScenarioEditorState};
use crate::views::tuning::{load_tuning_curves_json, show_tuning_view, TuningViewState};
use core_engine::{
    CascadeScenario, ChannelCalibration, ControllerConfig, DeviceConfig, DriverCapabilityReport,
    ProcessImage, TuningCurvePreset, UnitSystem,
};
use drivers::MultiConnectionManager;
use egui::{Button, Color32, RichText, Ui};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ActiveTab {
    #[default]
    Operator,
    ScenarioEditor,
    CalibrationSafety,
    NodeEditor,
    TuningStudio,
    HardwareMatrix,
}

pub struct DaqStudioApp {
    pub config_dir: PathBuf,
    pub scenarios_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub shared_hw_image: Arc<ProcessImage>,
    pub connection_manager: MultiConnectionManager,
    pub sessions: Vec<TestSession>,
    pub active_session_idx: usize,
    pub next_session_id: usize,
    pub default_controllers: Vec<ControllerConfig>,
    pub default_calibrations: Vec<ChannelCalibration>,
    pub security: SecurityManager,
    pub active_tab: ActiveTab,
    pub scenarios: Vec<CascadeScenario>,
    pub devices: Vec<DeviceConfig>,
    pub driver_reports: Vec<DriverCapabilityReport>,
    pub global_unit_system: UnitSystem,
    pub tuning_curves: Vec<TuningCurvePreset>,
    pub status_msg: String,
    pub op_state: OperatorViewState,
    pub sc_state: ScenarioEditorState,
    pub cal_state: CalibrationViewState,
    pub node_state: NodeEditorState,
    pub tune_state: TuningViewState,
    pub hw_state: AdminHwViewState,
}

impl DaqStudioApp {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config_dir: PathBuf,
        scenarios_dir: PathBuf,
        logs_dir: PathBuf,
        shared_hw_image: Arc<ProcessImage>,
        controllers: Vec<ControllerConfig>,
        calibrations: Vec<ChannelCalibration>,
        driver_reports: Vec<DriverCapabilityReport>,
    ) -> Self {
        apply_industrial_theme(&cc.egui_ctx);
        let scenarios = CascadeScenario::default_presets();
        let security = SecurityManager::load_or_create(&config_dir);

        let devices = load_devices_toml(&config_dir).unwrap_or_else(|| {
            vec![
                DeviceConfig::default_mock(),
                DeviceConfig::default_delta_rmc(),
                DeviceConfig::default_siemens_s7(),
                DeviceConfig::default_beckhoff_ads(),
                DeviceConfig::default_ni_daqmx(),
            ]
        });

        let tuning_curves = load_tuning_curves_json(&config_dir)
            .unwrap_or_else(TuningCurvePreset::default_presets);

        let initial_session = TestSession::spawn(
            1,
            "Oturum #1".into(),
            scenarios[0].clone(),
            controllers.clone(),
            calibrations.clone(),
            Arc::clone(&shared_hw_image),
            &logs_dir,
            core_engine::DEFAULT_LOOP_HZ,
            true,
        );

        Self {
            config_dir,
            scenarios_dir,
            logs_dir,
            shared_hw_image,
            connection_manager: MultiConnectionManager::new(),
            sessions: vec![initial_session],
            active_session_idx: 0,
            next_session_id: 2,
            default_controllers: controllers,
            default_calibrations: calibrations,
            security,
            active_tab: ActiveTab::Operator,
            scenarios,
            devices,
            driver_reports,
            global_unit_system: UnitSystem::Metric,
            tuning_curves,
            status_msg: "Sistem hazır. Varsayılan Admin PIN: 1234 (ilk kurulum).".into(),
            op_state: OperatorViewState::default(),
            sc_state: ScenarioEditorState::default(),
            cal_state: CalibrationViewState::default(),
            node_state: NodeEditorState::default(),
            tune_state: TuningViewState::default(),
            hw_state: AdminHwViewState::default(),
        }
    }

    pub fn spawn_new_session(&mut self, use_isolated_simulator: bool) {
        let id = self.next_session_id;
        self.next_session_id += 1;
        let sc_idx = (id - 1) % self.scenarios.len().max(1);
        let scenario = self
            .scenarios
            .get(sc_idx)
            .cloned()
            .unwrap_or_else(CascadeScenario::preset_cascade_a_then_bc);
        let name = if use_isolated_simulator {
            format!("Oturum #{id}")
        } else {
            format!("Oturum #{id} (HW)")
        };
        let sess = TestSession::spawn(
            id,
            name.clone(),
            scenario,
            self.default_controllers.clone(),
            self.default_calibrations.clone(),
            Arc::clone(&self.shared_hw_image),
            &self.logs_dir,
            core_engine::DEFAULT_LOOP_HZ,
            use_isolated_simulator,
        );
        self.sessions.push(sess);
        self.active_session_idx = self.sessions.len() - 1;
        self.status_msg = format!(
            "Yeni bağımsız oturum açıldı: {name} ({})",
            if use_isolated_simulator {
                "İzole Simülatör"
            } else {
                "Paylaşılan Donanım"
            }
        );
    }

    pub fn remove_session(&mut self, idx: usize) {
        if self.sessions.len() <= 1 || idx >= self.sessions.len() {
            return;
        }
        let mut removed = self.sessions.remove(idx);
        removed.shutdown_cleanly();
        if self.active_session_idx >= self.sessions.len() {
            self.active_session_idx = self.sessions.len() - 1;
        }
        self.status_msg = format!("Oturum kapatıldı ve kaldırıldı: {}", removed.name);
    }

    pub fn start_all_sessions(&self) {
        for s in &self.sessions {
            s.start();
        }
    }

    pub fn stop_all_sessions(&self) {
        for s in &self.sessions {
            s.stop();
        }
    }

    pub fn estop_all_sessions(&self) {
        self.shared_hw_image.trigger_estop();
        for s in &self.sessions {
            s.estop();
        }
    }

    fn drain_all_telemetry(&mut self) {
        for s in &mut self.sessions {
            s.drain_telemetry();
        }
    }

    fn show_top_bar(&mut self, ui: &mut Ui) {
        let active_stats = self
            .sessions
            .get(self.active_session_idx)
            .map(|s| s.engine.stats.snapshot())
            .unwrap_or_default();
        let running_sessions = self
            .sessions
            .iter()
            .filter(|s| s.engine.stats.snapshot().running)
            .count();
        let hw_conn_count = self.connection_manager.active_count();

        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("DAQstudio")
                    .size(20.0)
                    .strong()
                    .color(ACCENT_CYAN),
            );
            ui.separator();

            let (st_txt, st_col) = if active_stats.estopped {
                ("● EMNİYET / E-STOP", ACCENT_RED)
            } else if running_sessions > 0 {
                ("● TEST ÇALIŞIYOR", ACCENT_EMERALD)
            } else if active_stats.completed_cleanly {
                ("● TAMAMLANDI", ACCENT_CYAN)
            } else {
                ("● HAZIR", TEXT_MUTED)
            };
            ui.label(RichText::new(st_txt).strong().color(st_col));
            ui.label(
                RichText::new(format!(
                    "[{running_sessions}/{} Oturum | {hw_conn_count} Kontrolcü]",
                    self.sessions.len()
                ))
                .small()
                .color(TEXT_MUTED),
            );

            ui.separator();
            ui.selectable_value(&mut self.active_tab, ActiveTab::Operator, "Operatör Ekranı");
            if self.security.is_admin() {
                ui.selectable_value(
                    &mut self.active_tab,
                    ActiveTab::ScenarioEditor,
                    "Kaskat & Eğri",
                );
                ui.selectable_value(
                    &mut self.active_tab,
                    ActiveTab::CalibrationSafety,
                    "Kalibrasyon & Limit",
                );
                ui.selectable_value(
                    &mut self.active_tab,
                    ActiveTab::NodeEditor,
                    "Blok Diyagramı",
                );
                ui.selectable_value(
                    &mut self.active_tab,
                    ActiveTab::TuningStudio,
                    "PID Tuning",
                );
                ui.selectable_value(
                    &mut self.active_tab,
                    ActiveTab::HardwareMatrix,
                    "Donanım",
                );
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.security.is_admin() {
                    if ui
                        .add(
                            Button::new(
                                RichText::new("🔓 Admin Açık (Kilitle)").color(Color32::BLACK),
                            )
                            .fill(ACCENT_AMBER),
                        )
                        .clicked()
                    {
                        self.security.lock();
                        self.active_tab = ActiveTab::Operator;
                    }
                } else if ui.button("🔒 Admin Girişi").clicked() {
                    self.security.show_pin_modal = true;
                }

                ui.separator();
                for &sys in UnitSystem::ALL.iter().rev() {
                    ui.selectable_value(&mut self.global_unit_system, sys, sys.short_name());
                }
            });
        });
    }

    fn show_pin_modal(&mut self, ctx: &egui::Context) {
        if !self.security.show_pin_modal {
            return;
        }
        let mut open = self.security.show_pin_modal;
        egui::Window::new("Admin Yetkilendirme (PIN)")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label("Konfigürasyon, kalibrasyon ve blok diyagramı için PIN girin:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.security.pin_input)
                        .password(true)
                        .hint_text("Varsayılan: 1234"),
                );
                if !self.security.pin_error.is_empty() {
                    ui.label(RichText::new(&self.security.pin_error).color(ACCENT_RED));
                }
                ui.horizontal(|ui| {
                    if ui.button("Giriş Yap").clicked() {
                        let pin = self.security.pin_input.clone();
                        if self.security.try_unlock(&pin) {
                            self.status_msg = "Admin modu açıldı.".into();
                        }
                    }
                    if ui.button("İptal").clicked() {
                        self.security.show_pin_modal = false;
                        self.security.pin_error.clear();
                    }
                });
            });
        if !open {
            self.security.show_pin_modal = false;
        }
    }
}

impl eframe::App for DaqStudioApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.drain_all_telemetry();
        self.security.check_auto_lock();
        if !self.security.is_admin() && self.active_tab != ActiveTab::Operator {
            self.active_tab = ActiveTab::Operator;
        }

        // Acil Durdurma kısayolu: Escape (tüm oturumlarda genel E-STOP)
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.estop_all_sessions();
            self.status_msg = "Klavye (ESC) ile TÜM oturumlarda GENEL E-STOP tetiklendi!".into();
        }

        egui::Panel::top("top_nav_bar").show(ui, |ui| {
            self.show_top_bar(ui);
        });

        let active_logging = self
            .sessions
            .get(self.active_session_idx)
            .map(|s| s.logging_enabled)
            .unwrap_or(false);

        egui::Panel::bottom("bottom_status_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&self.status_msg).small().color(TEXT_MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "Taşınabilir Dizin: {}  |  Birim: {}  |  Kayıt: {}",
                            self.config_dir
                                .parent()
                                .unwrap_or(&self.config_dir)
                                .display(),
                            self.global_unit_system.short_name(),
                            if active_logging { "AÇIK" } else { "KAPALI" }
                        ))
                        .small()
                        .color(TEXT_MUTED),
                    );
                });
            });
        });

        let mut pending_strip_action = SessionStripAction::None;

        egui::CentralPanel::default().show(ui, |ui| {
            if self.security.is_admin() {
                self.security.touch_admin();
            }
            if self.active_session_idx >= self.sessions.len() && !self.sessions.is_empty() {
                self.active_session_idx = self.sessions.len() - 1;
            }
            match self.active_tab {
                ActiveTab::Operator => {
                    pending_strip_action = show_operator_view(
                        ui,
                        &mut self.op_state,
                        &mut self.sessions,
                        &mut self.active_session_idx,
                        &self.scenarios,
                        self.global_unit_system,
                        &mut self.status_msg,
                    );
                }
                ActiveTab::ScenarioEditor => {
                    if let Some(sess) = self.sessions.get_mut(self.active_session_idx) {
                        show_scenario_editor_view(
                            ui,
                            &mut self.sc_state,
                            &sess.engine,
                            &mut sess.scenario,
                            &sess.controllers,
                            &self.scenarios_dir,
                            &mut self.status_msg,
                        );
                    }
                }
                ActiveTab::CalibrationSafety => {
                    if let Some(sess) = self.sessions.get_mut(self.active_session_idx) {
                        show_calibration_view(
                            ui,
                            &mut self.cal_state,
                            &sess.engine,
                            &sess.history,
                            &mut sess.calibrations,
                            &mut sess.controllers,
                            &self.devices,
                            &mut self.global_unit_system,
                            &self.config_dir,
                            &mut self.status_msg,
                        );
                    }
                }
                ActiveTab::NodeEditor => {
                    if let Some(sess) = self.sessions.get_mut(self.active_session_idx) {
                        show_node_editor_view(
                            ui,
                            &mut self.node_state,
                            &sess.engine,
                            &self.scenarios_dir,
                            &mut self.status_msg,
                        );
                    }
                }
                ActiveTab::TuningStudio => {
                    if let Some(sess) = self.sessions.get_mut(self.active_session_idx) {
                        show_tuning_view(
                            ui,
                            &mut self.tune_state,
                            &sess.engine,
                            &mut sess.history,
                            &mut sess.controllers,
                            &mut self.tuning_curves,
                            &self.config_dir,
                            &mut self.status_msg,
                        );
                    }
                }
                ActiveTab::HardwareMatrix => {
                    show_admin_hw_view(
                        ui,
                        &mut self.hw_state,
                        &self.driver_reports,
                        &mut self.devices,
                        &mut self.connection_manager,
                        &self.shared_hw_image,
                        &self.config_dir,
                        &mut self.status_msg,
                    );
                }
            }
        });

        match pending_strip_action {
            SessionStripAction::None => {}
            SessionStripAction::AddSimulatorSession => self.spawn_new_session(true),
            SessionStripAction::AddHardwareSession => self.spawn_new_session(false),
            SessionStripAction::RemoveSession(idx) => self.remove_session(idx),
            SessionStripAction::StartAll => {
                self.start_all_sessions();
                self.status_msg = format!("{} oturumun tamamı başlatıldı.", self.sessions.len());
            }
            SessionStripAction::StopAll => {
                self.stop_all_sessions();
                self.status_msg = "Tüm oturumlar durduruldu.".into();
            }
            SessionStripAction::EStopAll => {
                self.estop_all_sessions();
                self.status_msg = "TÜM oturumlarda GENEL E-STOP tetiklendi!".into();
            }
        }

        self.show_pin_modal(&ctx);

        // Akıcı 30-60 FPS canlı güncelleme
        ctx.request_repaint_after(Duration::from_millis(33));
    }
}
