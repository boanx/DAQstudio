use crate::decimation::TelemetryHistory;
use crate::rbac::SecurityManager;
use crate::theme::*;
use crate::views::admin_hw::show_admin_hw_view;
use crate::views::calibration::{show_calibration_view, CalibrationViewState};
use crate::views::node_editor::{show_node_editor_view, NodeEditorState};
use crate::views::operator::{show_operator_view, OperatorViewState};
use crate::views::scenario_editor::{show_scenario_editor_view, ScenarioEditorState};
use crate::views::tuning::{show_tuning_view, TuningViewState};
use core_engine::{
    CascadeScenario, ChannelCalibration, ControllerConfig, DeviceConfig, DriverCapabilityReport,
    EngineCommand, RtEngineHandle, TelemetryPoint,
};
use egui::{Button, Color32, RichText, Ui};
use std::path::PathBuf;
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
    pub engine: RtEngineHandle,
    pub telemetry_rx: rtrb::Consumer<TelemetryPoint>,
    pub history: TelemetryHistory,
    pub security: SecurityManager,
    pub active_tab: ActiveTab,
    pub scenarios: Vec<CascadeScenario>,
    pub active_scenario_idx: usize,
    pub active_scenario: CascadeScenario,
    pub controllers: Vec<ControllerConfig>,
    pub calibrations: Vec<ChannelCalibration>,
    pub devices: Vec<DeviceConfig>,
    pub driver_reports: Vec<DriverCapabilityReport>,
    pub loop_hz_edit: f64,
    pub logging_enabled: bool,
    pub status_msg: String,
    pub op_state: OperatorViewState,
    pub sc_state: ScenarioEditorState,
    pub cal_state: CalibrationViewState,
    pub node_state: NodeEditorState,
    pub tune_state: TuningViewState,
}

impl DaqStudioApp {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config_dir: PathBuf,
        scenarios_dir: PathBuf,
        logs_dir: PathBuf,
        engine: RtEngineHandle,
        telemetry_rx: rtrb::Consumer<TelemetryPoint>,
        controllers: Vec<ControllerConfig>,
        calibrations: Vec<ChannelCalibration>,
        driver_reports: Vec<DriverCapabilityReport>,
    ) -> Self {
        apply_industrial_theme(&cc.egui_ctx);
        let scenarios = CascadeScenario::default_presets();
        let active_scenario = scenarios[0].clone();
        let security = SecurityManager::load_or_create(&config_dir);
        let devices = vec![
            DeviceConfig::default_mock(),
            DeviceConfig::default_delta_rmc(),
            DeviceConfig::default_siemens_s7(),
            DeviceConfig::default_beckhoff_ads(),
            DeviceConfig::default_ni_daqmx(),
        ];

        Self {
            config_dir,
            scenarios_dir,
            logs_dir,
            engine,
            telemetry_rx,
            history: TelemetryHistory::new(40_000),
            security,
            active_tab: ActiveTab::Operator,
            scenarios,
            active_scenario_idx: 0,
            active_scenario,
            controllers,
            calibrations,
            devices,
            driver_reports,
            loop_hz_edit: core_engine::DEFAULT_LOOP_HZ,
            logging_enabled: false,
            status_msg: "Sistem hazır. Varsayılan Admin PIN: 1234 (ilk kurulum).".into(),
            op_state: OperatorViewState::default(),
            sc_state: ScenarioEditorState::default(),
            cal_state: CalibrationViewState::default(),
            node_state: NodeEditorState::default(),
            tune_state: TuningViewState::default(),
        }
    }

    fn drain_telemetry(&mut self) {
        while let Ok(pt) = self.telemetry_rx.pop() {
            self.history.push(pt);
        }
    }

    fn show_top_bar(&mut self, ui: &mut Ui) {
        let stats = self.engine.stats.snapshot();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("DAQstudio")
                    .size(20.0)
                    .strong()
                    .color(ACCENT_CYAN),
            );
            ui.label(
                RichText::new("Endüstriyel DAQ & Kaskat Kontrol")
                    .small()
                    .color(TEXT_MUTED),
            );
            ui.separator();

            let (st_txt, st_col) = if stats.estopped {
                ("● EMNİYET / E-STOP", ACCENT_RED)
            } else if stats.running {
                ("● TEST ÇALIŞIYOR", ACCENT_EMERALD)
            } else if stats.completed_cleanly {
                ("● TAMAMLANDI", ACCENT_CYAN)
            } else {
                ("● HAZIR", TEXT_MUTED)
            };
            ui.label(RichText::new(st_txt).strong().color(st_col));

            ui.separator();
            ui.selectable_value(&mut self.active_tab, ActiveTab::Operator, "Operatör Ekranı");
            if self.security.is_admin() {
                ui.selectable_value(&mut self.active_tab, ActiveTab::ScenarioEditor, "Kaskat & Eğri");
                ui.selectable_value(&mut self.active_tab, ActiveTab::CalibrationSafety, "Kalibrasyon & Limit");
                ui.selectable_value(&mut self.active_tab, ActiveTab::NodeEditor, "Blok Diyagramı");
                ui.selectable_value(&mut self.active_tab, ActiveTab::TuningStudio, "PID Tuning");
                ui.selectable_value(&mut self.active_tab, ActiveTab::HardwareMatrix, "Donanım");
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.security.is_admin() {
                    if ui
                        .add(
                            Button::new(RichText::new("🔓 Admin Açık (Kilitle)").color(Color32::BLACK))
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
        self.drain_telemetry();
        self.security.check_auto_lock();
        if !self.security.is_admin() && self.active_tab != ActiveTab::Operator {
            self.active_tab = ActiveTab::Operator;
        }

        // Acil Durdurma kısayolu: Escape
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.engine.trigger_estop();
            self.status_msg = "Klavye (ESC) ile E-STOP tetiklendi!".into();
        }

        let stats = self.engine.stats.snapshot();

        egui::Panel::top("top_nav_bar").show(ui, |ui| {
            self.show_top_bar(ui);
        });

        egui::Panel::bottom("bottom_status_bar").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&self.status_msg).small().color(TEXT_MUTED));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "Taşınabilir Dizin: {}  |  Kayıt: {}",
                            self.config_dir.parent().unwrap_or(&self.config_dir).display(),
                            if self.logging_enabled { "AÇIK" } else { "KAPALI" }
                        ))
                        .small()
                        .color(TEXT_MUTED),
                    );
                });
            });
        });

        egui::CentralPanel::default().show(ui, |ui| {
            if self.security.is_admin() {
                self.security.touch_admin();
            }
            match self.active_tab {
                ActiveTab::Operator => {
                    show_operator_view(
                        ui,
                        &mut self.op_state,
                        &self.engine,
                        &stats,
                        &self.history,
                        &self.scenarios,
                        &mut self.active_scenario_idx,
                        &mut self.active_scenario,
                        &mut self.loop_hz_edit,
                        &self.controllers,
                        &self.calibrations,
                        &mut self.logging_enabled,
                        &mut self.status_msg,
                    );
                }
                ActiveTab::ScenarioEditor => {
                    show_scenario_editor_view(
                        ui,
                        &mut self.sc_state,
                        &self.engine,
                        &mut self.active_scenario,
                        &self.controllers,
                        &self.scenarios_dir,
                        &mut self.status_msg,
                    );
                }
                ActiveTab::CalibrationSafety => {
                    show_calibration_view(
                        ui,
                        &mut self.cal_state,
                        &self.engine,
                        &self.history,
                        &mut self.calibrations,
                        &mut self.controllers,
                        &self.config_dir,
                        &mut self.status_msg,
                    );
                }
                ActiveTab::NodeEditor => {
                    show_node_editor_view(
                        ui,
                        &mut self.node_state,
                        &self.engine,
                        &self.scenarios_dir,
                        &mut self.status_msg,
                    );
                }
                ActiveTab::TuningStudio => {
                    show_tuning_view(
                        ui,
                        &mut self.tune_state,
                        &self.engine,
                        &self.history,
                        &mut self.controllers,
                        &mut self.status_msg,
                    );
                }
                ActiveTab::HardwareMatrix => {
                    show_admin_hw_view(
                        ui,
                        &self.driver_reports,
                        &mut self.devices,
                        &mut self.status_msg,
                    );
                }
            }
        });

        self.show_pin_modal(&ctx);

        // Akıcı 30-60 FPS canlı güncelleme
        let _ = EngineCommand::StartTest;
        ctx.request_repaint_after(Duration::from_millis(33));
    }
}
