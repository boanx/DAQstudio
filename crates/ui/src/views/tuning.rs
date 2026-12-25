use crate::decimation::TelemetryHistory;
use crate::theme::*;
use core_engine::{ControllerConfig, EngineCommand, RtEngineHandle};
use egui::{Color32, RichText, Ui};
use egui_plot::{Legend, Line, Plot, PlotPoints, VLine};

pub struct TuningViewState {
    pub selected_ctrl: usize,
    pub step_target: f64,
    pub show_cursors: bool,
    pub cursor_1_t: f64,
    pub cursor_2_t: f64,
}

impl Default for TuningViewState {
    fn default() -> Self {
        Self {
            selected_ctrl: 0,
            step_target: 30.0,
            show_cursors: true,
            cursor_1_t: 0.2,
            cursor_2_t: 1.0,
        }
    }
}

pub fn show_tuning_view(
    ui: &mut Ui,
    state: &mut TuningViewState,
    engine: &RtEngineHandle,
    history: &TelemetryHistory,
    controllers: &mut [ControllerConfig],
    status_msg: &mut String,
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("RMCTools Tarzı Canlı PID + Feed-Forward Tuning Stüdyosu").size(16.0).strong().color(ACCENT_CYAN));
        ui.separator();
        for c in controllers.iter() {
            if ui
                .selectable_label(state.selected_ctrl == c.id, format!("{} ({})", c.name, c.unit.symbol()))
                .clicked()
            {
                state.selected_ctrl = c.id;
            }
        }
    });
    ui.separator();

    let Some(ctrl) = controllers.iter_mut().find(|c| c.id == state.selected_ctrl) else {
        return;
    };

    ui.columns(2, |cols| {
        let mut changed = false;
        card_frame().show(&mut cols[0], |ui| {
            ui.label(RichText::new("Temel PID Parametreleri").strong().color(ACCENT_CYAN));
            changed |= ui.add(egui::Slider::new(&mut ctrl.tuning.kp, 0.0..=5.0).text("Proportional (Kp)")).changed();
            changed |= ui.add(egui::Slider::new(&mut ctrl.tuning.ki, 0.0..=5.0).text("Integral (Ki)")).changed();
            changed |= ui.add(egui::Slider::new(&mut ctrl.tuning.kd, 0.0..=0.5).text("Derivative (Kd)")).changed();
            changed |= ui.add(egui::Slider::new(&mut ctrl.tuning.integral_limit, 0.1..=10.0).text("Anti-Windup Limit")).changed();
            changed |= ui.add(egui::Slider::new(&mut ctrl.tuning.deriv_filter_hz, 0.0..=200.0).text("Türev Filtre (Hz)")).changed();

            ui.separator();
            ui.label(RichText::new("Feed-Forward & Hidrolik Kompanzasyon").strong().color(ACCENT_AMBER));
            changed |= ui.add(egui::Slider::new(&mut ctrl.tuning.vel_ff, 0.0..=1.0).text("Velocity FF")).changed();
            changed |= ui.add(egui::Slider::new(&mut ctrl.tuning.acc_ff, 0.0..=0.05).text("Accel FF")).changed();
            changed |= ui.add(egui::Slider::new(&mut ctrl.tuning.jerk_ff, 0.0..=0.005).text("Jerk / Rate FF")).changed();
            changed |= ui.add(egui::Slider::new(&mut ctrl.tuning.directional_gain_retract, 0.2..=2.0).text("Yönlü Kazanç (Retract)")).changed();
            changed |= ui.add(egui::Slider::new(&mut ctrl.tuning.output_filter_hz, 0.0..=200.0).text("Output Filter (Hz)")).changed();
            changed |= ui.add(egui::Slider::new(&mut ctrl.tuning.deadband_pos, 0.0..=1.5).text("Deadband + (V)")).changed();
            changed |= ui.add(egui::Slider::new(&mut ctrl.tuning.deadband_neg, 0.0..=1.5).text("Deadband - (V)")).changed();

            ui.separator();
            ui.label(RichText::new("S-Curve Hareket Limitleri").strong());
            ui.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut ctrl.tuning.max_vel).prefix("Vmax:"));
                ui.add(egui::DragValue::new(&mut ctrl.tuning.max_acc).prefix("Amax:"));
                ui.add(egui::DragValue::new(&mut ctrl.tuning.max_jerk).prefix("Jmax:"));
            });

            if changed {
                engine.send(EngineCommand::SetControllerTuning {
                    controller_id: ctrl.id,
                    params: ctrl.tuning,
                });
            }

            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::DragValue::new(&mut state.step_target).prefix("Step Hedef:").suffix(ctrl.unit.symbol()));
                if ui.button("⚡ Step Darbesi Gönder").clicked() {
                    engine.send(EngineCommand::TriggerTuningStep {
                        controller_id: ctrl.id,
                        target: state.step_target,
                    });
                    *status_msg = format!("{} için {:.1} step darbesi gönderildi.", ctrl.name, state.step_target);
                }
                if ui.button("Step Temizle").clicked() {
                    engine.send(EngineCommand::ClearTuningStep);
                }
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut state.show_cursors, "Çift Ölçüm İmleci (C1/C2)");
                ui.add(egui::DragValue::new(&mut state.cursor_1_t).speed(0.05).prefix("C1(s):"));
                ui.add(egui::DragValue::new(&mut state.cursor_2_t).speed(0.05).prefix("C2(s):"));
            });
        });

        let cid = ctrl.id.min(3);
        let tgt = history.series_decimated(2_000, |p| [p.elapsed_s, p.ctrl_targets[cid]]);
        let act = history.series_decimated(2_000, |p| [p.elapsed_s, p.ctrl_actuals[cid]]);
        let out = history.series_decimated(2_000, |p| [p.elapsed_s, p.ctrl_outputs[cid]]);
        let err = history.series_decimated(2_000, |p| [p.elapsed_s, p.ctrl_errors[cid]]);

        let rms_err = if history.points.is_empty() {
            0.0
        } else {
            (history.points.iter().map(|p| p.ctrl_errors[cid].powi(2)).sum::<f64>()
                / history.points.len() as f64)
                .sqrt()
        };
        let dt = (state.cursor_2_t - state.cursor_1_t).abs();

        cols[1].horizontal(|ui| {
            ui.label(
                RichText::new(format!("RMS Takip Hatası: {rms_err:.3} {}  |  Δt(C1-C2): {dt:.3} s", ctrl.unit.symbol()))
                    .color(ACCENT_EMERALD)
                    .strong(),
            );
        });

        Plot::new("rmc_tuning_plot")
            .height(cols[1].available_height().max(320.0))
            .legend(Legend::default())
            .x_axis_label("Zaman (s)")
            .y_axis_label("Target / Actual / Output(V) / Error")
            .show(&mut cols[1], |plot_ui| {
                plot_ui.line(Line::new("Target (Command)", PlotPoints::new(tgt)).color(ACCENT_AMBER).width(1.6));
                plot_ui.line(Line::new("Actual (Feedback)", PlotPoints::new(act)).color(ACCENT_CYAN).width(2.2));
                plot_ui.line(Line::new("Control Output (V)", PlotPoints::new(out)).color(ACCENT_EMERALD).width(1.4));
                plot_ui.line(Line::new("Following Error", PlotPoints::new(err)).color(ACCENT_RED).width(1.4));
                if !history.ghost_trace.is_empty() {
                    plot_ui.line(
                        Line::new("Referans Hayalet Eğri", PlotPoints::new(history.ghost_trace.clone()))
                            .color(Color32::from_rgba_unmultiplied(192, 132, 252, 140))
                            .width(1.4),
                    );
                }
                if state.show_cursors {
                    plot_ui.vline(VLine::new("C1", state.cursor_1_t).color(ACCENT_VIOLET));
                    plot_ui.vline(VLine::new("C2", state.cursor_2_t).color(ACCENT_VIOLET));
                }
            });
    });
}
