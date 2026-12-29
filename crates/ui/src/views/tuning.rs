use crate::decimation::TelemetryHistory;
use crate::theme::*;
use core_engine::{
    CompiledFormula, ControllerConfig, CurveSource, EngineCommand, RtEngineHandle, TableInterpMode,
    TableProfile, TableRepeatMode, TuningCurvePreset, TuningMoveKind, WaveformKind,
};
use egui::{Button, Color32, RichText, ScrollArea, Ui};
use egui_plot::{Legend, Line, Plot, PlotPoints, VLine};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NewCurveType {
    #[default]
    Step,
    Ramp,
    SCurve,
    Sine,
    TableCsv,
    Formula,
}

pub struct TuningViewState {
    pub selected_ctrl: usize,
    pub goto_target: f64,
    pub move_mode: u8, // 0: InstantStep, 1: LinearRamp, 2: SCurve
    pub ramp_duration_s: f64,
    pub selected_curve_idx: usize,
    pub show_cursors: bool,
    pub cursor_1_t: f64,
    pub cursor_2_t: f64,
    // Yeni tuning eğrisi oluşturucu
    pub show_creator: bool,
    pub new_curve_name: String,
    pub new_curve_desc: String,
    pub new_curve_type: NewCurveType,
    pub new_curve_dur_s: f64,
    pub new_curve_repeat: bool,
    pub new_start_val: f64,
    pub new_target_val: f64,
    pub new_amp: f64,
    pub new_offset: f64,
    pub new_freq_hz: f64,
    pub new_csv_buf: String,
    pub new_formula_expr: String,
    pub creator_msg: String,
}

impl Default for TuningViewState {
    fn default() -> Self {
        Self {
            selected_ctrl: 0,
            goto_target: 30.0,
            move_mode: 2, // S-Curve varsayılan
            ramp_duration_s: 1.0,
            selected_curve_idx: 0,
            show_cursors: true,
            cursor_1_t: 0.2,
            cursor_2_t: 1.0,
            show_creator: false,
            new_curve_name: "Özel Tuning Eğrisi".into(),
            new_curve_desc: "PID ayar testi için özel profil.".into(),
            new_curve_type: NewCurveType::Sine,
            new_curve_dur_s: 4.0,
            new_curve_repeat: true,
            new_start_val: 0.0,
            new_target_val: 30.0,
            new_amp: 15.0,
            new_offset: 15.0,
            new_freq_hz: 0.5,
            new_csv_buf: "0; 0\n1; 15\n2; 30\n3; 10\n4; 0".into(),
            new_formula_expr: "20 + 15 * sin(2 * pi * 0.5 * t)".into(),
            creator_msg: String::new(),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show_tuning_view(
    ui: &mut Ui,
    state: &mut TuningViewState,
    engine: &RtEngineHandle,
    history: &mut TelemetryHistory,
    controllers: &mut [ControllerConfig],
    tuning_curves: &mut Vec<TuningCurvePreset>,
    config_dir: &Path,
    status_msg: &mut String,
) {
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new("RMCTools Tarzı Canlı PID + Komuta Git + Kayıtlı Eğri Tuning Stüdyosu")
                .size(16.0)
                .strong()
                .color(ACCENT_CYAN),
        );
        ui.separator();
        for c in controllers.iter() {
            if ui
                .selectable_label(
                    state.selected_ctrl == c.id,
                    format!("{} ({})", c.name, c.unit.symbol()),
                )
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
        ScrollArea::vertical()
            .id_salt("tuning_left_scroll")
            .show(&mut cols[0], |ui| {
                // 1) KOMUTA GİT (Go-to-Command & Jog) KARTI
                card_frame().show(ui, |ui| {
                    ui.label(
                        RichText::new("🎯 Komuta Git (Go-to-Command & Jog)")
                            .strong()
                            .color(ACCENT_EMERALD),
                    );
                    ui.label(
                        RichText::new("Senaryo ilerlemesini durdurup tek eksene doğrudan güvenli komut gönderir; tüm sensör/kontrolcü emniyet limitleri aktif kalır.")
                            .small()
                            .color(TEXT_MUTED),
                    );

                    ui.horizontal_wrapped(|ui| {
                        ui.label("Hedef:");
                        ui.add(
                            egui::DragValue::new(&mut state.goto_target)
                                .speed(0.5)
                                .suffix(format!(" {}", ctrl.unit.symbol())),
                        );
                        ui.separator();
                        ui.selectable_value(&mut state.move_mode, 0, "Anlık Step");
                        ui.selectable_value(&mut state.move_mode, 1, "Rampa");
                        ui.selectable_value(&mut state.move_mode, 2, "S-Curve");
                    });

                    if state.move_mode == 1 {
                        ui.horizontal(|ui| {
                            ui.label("Rampa Süresi:");
                            ui.add(
                                egui::DragValue::new(&mut state.ramp_duration_s)
                                    .range(0.05..=60.0)
                                    .speed(0.1)
                                    .suffix(" s"),
                            );
                        });
                    } else if state.move_mode == 2 {
                        ui.horizontal_wrapped(|ui| {
                            ui.add(egui::DragValue::new(&mut ctrl.tuning.max_vel).prefix("Vmax:"));
                            ui.add(egui::DragValue::new(&mut ctrl.tuning.max_acc).prefix("Amax:"));
                            ui.add(egui::DragValue::new(&mut ctrl.tuning.max_jerk).prefix("Jmax:"));
                        });
                    }

                    let build_move_kind = |mode: u8, ramp_s: f64, ctrl: &ControllerConfig| match mode {
                        0 => TuningMoveKind::InstantStep,
                        1 => TuningMoveKind::LinearRamp {
                            duration_s: ramp_s.max(0.05),
                        },
                        _ => TuningMoveKind::SCurve {
                            max_vel: ctrl.tuning.max_vel.max(0.1),
                            max_acc: ctrl.tuning.max_acc.max(0.1),
                            max_jerk: ctrl.tuning.max_jerk.max(0.1),
                        },
                    };

                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add(
                                Button::new(
                                    RichText::new("🎯 Komuta Git").color(Color32::BLACK).strong(),
                                )
                                .fill(ACCENT_EMERALD),
                            )
                            .clicked()
                        {
                            let mk = build_move_kind(state.move_mode, state.ramp_duration_s, ctrl);
                            engine.send(EngineCommand::StartTuningGoto {
                                controller_id: ctrl.id,
                                target: state.goto_target,
                                move_kind: mk,
                            });
                            *status_msg = format!(
                                "{} -> {:.2} {} ({}) komutu gönderildi.",
                                ctrl.name,
                                state.goto_target,
                                ctrl.unit.symbol(),
                                mk.display_name()
                            );
                        }
                        if ui.button("⏹ Durdur").clicked() {
                            engine.send(EngineCommand::StopTuningOverride);
                            *status_msg = "Tuning komutu / eğrisi durduruldu.".into();
                        }
                    });

                    ui.horizontal_wrapped(|ui| {
                        ui.label("Hızlı Jog:");
                        for delta in [-10.0, -1.0, 0.0, 1.0, 10.0] {
                            let lbl = if delta == 0.0 {
                                "0 (Sıfırla)".to_string()
                            } else if delta > 0.0 {
                                format!("+{delta:.0}")
                            } else {
                                format!("{delta:.0}")
                            };
                            if ui.small_button(lbl).clicked() {
                                let new_t = if delta == 0.0 {
                                    0.0
                                } else {
                                    (history.latest.ctrl_actuals[ctrl.id.min(3)] + delta)
                                        .clamp(ctrl.safety.operating_min, ctrl.safety.operating_max)
                                };
                                state.goto_target = new_t;
                                let mk = build_move_kind(state.move_mode, state.ramp_duration_s, ctrl);
                                engine.send(EngineCommand::StartTuningGoto {
                                    controller_id: ctrl.id,
                                    target: new_t,
                                    move_kind: mk,
                                });
                                *status_msg = format!(
                                    "Jog -> {:.2} {} ({})",
                                    new_t,
                                    ctrl.unit.symbol(),
                                    ctrl.name
                                );
                            }
                        }
                    });
                });

                ui.add_space(6.0);

                // 2) KAYITLI TUNİNG EĞRİLERİ (Oluştur / Kaydet / Koş) KARTI
                card_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("📈 Kayıtlı Tuning Eğrileri (Oluştur / Kaydet / Koş)")
                                .strong()
                                .color(ACCENT_AMBER),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .small_button(if state.show_creator {
                                    "▲ Oluşturucuyu Gizle"
                                } else {
                                    "➕ Yeni Eğri Oluştur"
                                })
                                .clicked()
                            {
                                state.show_creator = !state.show_creator;
                            }
                        });
                    });

                    if !tuning_curves.is_empty() {
                        if state.selected_curve_idx >= tuning_curves.len() {
                            state.selected_curve_idx = 0;
                        }
                        let sel_name = tuning_curves[state.selected_curve_idx].name.clone();
                        ui.horizontal_wrapped(|ui| {
                            egui::ComboBox::from_id_salt("tune_curve_combo")
                                .selected_text(sel_name)
                                .width(260.0)
                                .show_ui(ui, |ui| {
                                    for (i, p) in tuning_curves.iter().enumerate() {
                                        ui.selectable_value(
                                            &mut state.selected_curve_idx,
                                            i,
                                            &p.name,
                                        );
                                    }
                                });
                            if ui
                                .add(
                                    Button::new(RichText::new("▶ Koş").color(Color32::BLACK))
                                        .fill(ACCENT_CYAN),
                                )
                                .clicked()
                            {
                                let mut preset = tuning_curves[state.selected_curve_idx].clone();
                                match preset.rebuild_cache() {
                                    Ok(()) => {
                                        engine.send(EngineCommand::StartTuningCurve {
                                            controller_id: ctrl.id,
                                            preset: Box::new(preset.clone()),
                                        });
                                        *status_msg = format!(
                                            "Tuning eğrisi koşuluyor: {} ({})",
                                            preset.name, ctrl.name
                                        );
                                    }
                                    Err(e) => {
                                        *status_msg = format!("Eğri derleme hatası: {e}");
                                    }
                                }
                            }
                            if ui.small_button("⏹ Durdur").clicked() {
                                engine.send(EngineCommand::StopTuningOverride);
                            }
                            if ui.small_button("👻 Hayalet Eğri Al").clicked() {
                                history.capture_ghost(ctrl.id);
                                *status_msg = "Mevcut yanıt referans hayalet eğri olarak kaydedildi.".into();
                            }
                            if tuning_curves.len() > 1 && ui.small_button("🗑 Sil").clicked() {
                                let rm = tuning_curves.remove(state.selected_curve_idx);
                                state.selected_curve_idx = 0;
                                let _ = save_tuning_curves_json(config_dir, tuning_curves);
                                *status_msg = format!("Tuning eğrisi silindi: {}", rm.name);
                            }
                        });
                        if let Some(p) = tuning_curves.get(state.selected_curve_idx) {
                            if !p.description.is_empty() {
                                ui.label(RichText::new(&p.description).small().color(TEXT_MUTED));
                            }
                        }
                    }

                    if state.show_creator {
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label("Ad:");
                            ui.add(
                                egui::TextEdit::singleline(&mut state.new_curve_name)
                                    .desired_width(220.0),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label("Açıklama:");
                            ui.text_edit_singleline(&mut state.new_curve_desc);
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.selectable_value(&mut state.new_curve_type, NewCurveType::Step, "Step");
                            ui.selectable_value(&mut state.new_curve_type, NewCurveType::Ramp, "Rampa");
                            ui.selectable_value(&mut state.new_curve_type, NewCurveType::SCurve, "S-Curve");
                            ui.selectable_value(&mut state.new_curve_type, NewCurveType::Sine, "Sinüs");
                            ui.selectable_value(&mut state.new_curve_type, NewCurveType::TableCsv, "Tablo CSV");
                            ui.selectable_value(&mut state.new_curve_type, NewCurveType::Formula, "Formül");
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.add(
                                egui::DragValue::new(&mut state.new_curve_dur_s)
                                    .range(0.0..=300.0)
                                    .speed(0.5)
                                    .prefix("Süre(s):"),
                            );
                            ui.checkbox(&mut state.new_curve_repeat, "Tekrarla (Loop)");
                        });

                        match state.new_curve_type {
                            NewCurveType::Step | NewCurveType::Ramp | NewCurveType::SCurve => {
                                ui.horizontal_wrapped(|ui| {
                                    ui.add(
                                        egui::DragValue::new(&mut state.new_start_val)
                                            .prefix("Başlangıç:"),
                                    );
                                    ui.add(
                                        egui::DragValue::new(&mut state.new_target_val)
                                            .prefix("Hedef:"),
                                    );
                                });
                            }
                            NewCurveType::Sine => {
                                ui.horizontal_wrapped(|ui| {
                                    ui.add(egui::DragValue::new(&mut state.new_offset).prefix("Ofset:"));
                                    ui.add(egui::DragValue::new(&mut state.new_amp).prefix("Genlik:"));
                                    ui.add(
                                        egui::DragValue::new(&mut state.new_freq_hz)
                                            .range(0.01..=20.0)
                                            .speed(0.05)
                                            .prefix("Hz:"),
                                    );
                                });
                            }
                            NewCurveType::TableCsv => {
                                ui.add(
                                    egui::TextEdit::multiline(&mut state.new_csv_buf)
                                        .desired_rows(3),
                                );
                            }
                            NewCurveType::Formula => {
                                ui.text_edit_singleline(&mut state.new_formula_expr);
                                match CompiledFormula::compile(&state.new_formula_expr) {
                                    Ok(cf) => {
                                        ui.label(
                                            RichText::new(format!(
                                                "✓ Geçerli formül ({} işlem)",
                                                cf.op_count()
                                            ))
                                            .small()
                                            .color(ACCENT_EMERALD),
                                        );
                                    }
                                    Err(e) => {
                                        ui.label(
                                            RichText::new(format!("✖ {e}"))
                                                .small()
                                                .color(ACCENT_RED),
                                        );
                                    }
                                }
                            }
                        }

                        if ui.button("💾 Eğriyi Kaydet (tuning_curves.json)").clicked() {
                            let built = match state.new_curve_type {
                                NewCurveType::Step => Ok(CurveSource::Waveform(WaveformKind::Step {
                                    start_val: state.new_start_val,
                                    target_val: state.new_target_val,
                                    step_time: (state.new_curve_dur_s * 0.2).max(0.1),
                                })),
                                NewCurveType::Ramp => Ok(CurveSource::Waveform(WaveformKind::Ramp {
                                    start_val: state.new_start_val,
                                    end_val: state.new_target_val,
                                    start_time: 0.0,
                                    duration: state.new_curve_dur_s.max(0.2),
                                    repeat: state.new_curve_repeat,
                                })),
                                NewCurveType::SCurve => {
                                    Ok(CurveSource::Waveform(WaveformKind::SCurve {
                                        start_val: state.new_start_val,
                                        target_val: state.new_target_val,
                                        max_vel: ctrl.tuning.max_vel.max(1.0),
                                        max_acc: ctrl.tuning.max_acc.max(1.0),
                                        max_jerk: ctrl.tuning.max_jerk.max(1.0),
                                        repeat_ping_pong: state.new_curve_repeat,
                                    }))
                                }
                                NewCurveType::Sine => Ok(CurveSource::Waveform(WaveformKind::Sine {
                                    offset: state.new_offset,
                                    amplitude: state.new_amp,
                                    freq_hz: state.new_freq_hz,
                                    phase_deg: -90.0,
                                })),
                                NewCurveType::TableCsv => {
                                    let mut tbl = TableProfile::new(
                                        vec![(0.0, 0.0), (1.0, 10.0)],
                                        TableInterpMode::Linear,
                                        TableRepeatMode::Loop,
                                    );
                                    tbl.parse_csv(&state.new_csv_buf)
                                        .map(|_| CurveSource::Table(tbl))
                                }
                                NewCurveType::Formula => {
                                    CompiledFormula::compile(&state.new_formula_expr)
                                        .map(|_| CurveSource::Formula(state.new_formula_expr.clone()))
                                }
                            };

                            match built {
                                Ok(curve) => {
                                    let mut preset = TuningCurvePreset::default();
                                    preset.name = state.new_curve_name.clone();
                                    preset.description = state.new_curve_desc.clone();
                                    preset.curve = curve;
                                    preset.duration_s = state.new_curve_dur_s;
                                    preset.repeat = state.new_curve_repeat;
                                    if let Err(e) = preset.rebuild_cache() {
                                        state.creator_msg = format!("✖ {e}");
                                    } else {
                                        tuning_curves.push(preset);
                                        state.selected_curve_idx = tuning_curves.len() - 1;
                                        match save_tuning_curves_json(config_dir, tuning_curves) {
                                            Ok(()) => {
                                                state.creator_msg =
                                                    "✓ Eğri kaydedildi (tuning_curves.json).".into();
                                                *status_msg = format!(
                                                    "Yeni tuning eğrisi kaydedildi: {}",
                                                    state.new_curve_name
                                                );
                                            }
                                            Err(e) => state.creator_msg = format!("✖ {e}"),
                                        }
                                    }
                                }
                                Err(e) => state.creator_msg = format!("✖ {e}"),
                            }
                        }
                        if !state.creator_msg.is_empty() {
                            ui.label(
                                RichText::new(&state.creator_msg)
                                    .small()
                                    .color(ACCENT_AMBER),
                            );
                        }
                    }
                });

                ui.add_space(6.0);

                // 3) PID + FEED-FORWARD SLIDER'LARI
                let mut changed = false;
                card_frame().show(ui, |ui| {
                    ui.label(
                        RichText::new("Temel PID Parametreleri")
                            .strong()
                            .color(ACCENT_CYAN),
                    );
                    changed |= ui
                        .add(egui::Slider::new(&mut ctrl.tuning.kp, 0.0..=5.0).text("Proportional (Kp)"))
                        .changed();
                    changed |= ui
                        .add(egui::Slider::new(&mut ctrl.tuning.ki, 0.0..=5.0).text("Integral (Ki)"))
                        .changed();
                    changed |= ui
                        .add(egui::Slider::new(&mut ctrl.tuning.kd, 0.0..=0.5).text("Derivative (Kd)"))
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut ctrl.tuning.integral_limit, 0.1..=10.0)
                                .text("Anti-Windup Limit"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut ctrl.tuning.deriv_filter_hz, 0.0..=200.0)
                                .text("Türev Filtre (Hz)"),
                        )
                        .changed();

                    ui.separator();
                    ui.label(
                        RichText::new("Feed-Forward & Hidrolik Kompanzasyon")
                            .strong()
                            .color(ACCENT_AMBER),
                    );
                    changed |= ui
                        .add(egui::Slider::new(&mut ctrl.tuning.vel_ff, 0.0..=1.0).text("Velocity FF"))
                        .changed();
                    changed |= ui
                        .add(egui::Slider::new(&mut ctrl.tuning.acc_ff, 0.0..=0.05).text("Accel FF"))
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut ctrl.tuning.jerk_ff, 0.0..=0.005)
                                .text("Jerk / Rate FF"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut ctrl.tuning.directional_gain_retract, 0.2..=2.0)
                                .text("Yönlü Kazanç (Retract)"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut ctrl.tuning.output_filter_hz, 0.0..=200.0)
                                .text("Output Filter (Hz)"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut ctrl.tuning.deadband_pos, 0.0..=1.5)
                                .text("Deadband + (V)"),
                        )
                        .changed();
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut ctrl.tuning.deadband_neg, 0.0..=1.5)
                                .text("Deadband - (V)"),
                        )
                        .changed();

                    if changed {
                        engine.send(EngineCommand::SetControllerTuning {
                            controller_id: ctrl.id,
                            params: ctrl.tuning,
                        });
                    }

                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut state.show_cursors, "Çift Ölçüm İmleci (C1/C2)");
                        ui.add(
                            egui::DragValue::new(&mut state.cursor_1_t)
                                .speed(0.05)
                                .prefix("C1(s):"),
                        );
                        ui.add(
                            egui::DragValue::new(&mut state.cursor_2_t)
                                .speed(0.05)
                                .prefix("C2(s):"),
                        );
                    });
                });
            });

        // SAĞ: Canlı RMCTools Grafiği + İstatistikler
        let cid = ctrl.id.min(3);
        let tgt = history.series_decimated(2_000, |p| [p.elapsed_s, p.ctrl_targets[cid]]);
        let act = history.series_decimated(2_000, |p| [p.elapsed_s, p.ctrl_actuals[cid]]);
        let out = history.series_decimated(2_000, |p| [p.elapsed_s, p.ctrl_outputs[cid]]);
        let err = history.series_decimated(2_000, |p| [p.elapsed_s, p.ctrl_errors[cid]]);

        let (rms_err, peak_err) = if history.points.is_empty() {
            (0.0, 0.0)
        } else {
            let mut sum_sq = 0.0;
            let mut peak = 0.0f64;
            for p in &history.points {
                let e = p.ctrl_errors[cid];
                sum_sq += e * e;
                peak = peak.max(e.abs());
            }
            ((sum_sq / history.points.len() as f64).sqrt(), peak)
        };
        let dt = (state.cursor_2_t - state.cursor_1_t).abs();
        let sym = ctrl.unit.symbol();

        cols[1].horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "RMS Hata: {rms_err:.3} {sym}  |  Tepe Hata: {peak_err:.3} {sym}  |  Hedef: {:.2}  |  Gerçek: {:.2}  |  Δt(C1-C2): {dt:.3} s",
                    history.latest.ctrl_targets[cid],
                    history.latest.ctrl_actuals[cid]
                ))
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
                plot_ui.line(
                    Line::new("Target (Command)", PlotPoints::new(tgt))
                        .color(ACCENT_AMBER)
                        .width(1.6),
                );
                plot_ui.line(
                    Line::new("Actual (Feedback)", PlotPoints::new(act))
                        .color(ACCENT_CYAN)
                        .width(2.2),
                );
                plot_ui.line(
                    Line::new("Control Output (V)", PlotPoints::new(out))
                        .color(ACCENT_EMERALD)
                        .width(1.4),
                );
                plot_ui.line(
                    Line::new("Following Error", PlotPoints::new(err))
                        .color(ACCENT_RED)
                        .width(1.4),
                );
                if !history.ghost_trace.is_empty() {
                    plot_ui.line(
                        Line::new(
                            "Referans Hayalet Eğri",
                            PlotPoints::new(history.ghost_trace.clone()),
                        )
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

pub fn save_tuning_curves_json(
    dir: &Path,
    presets: &[TuningCurvePreset],
) -> Result<(), String> {
    let _ = std::fs::create_dir_all(dir);
    let txt = serde_json::to_string_pretty(presets).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("tuning_curves.json"), txt).map_err(|e| e.to_string())
}

pub fn load_tuning_curves_json(dir: &Path) -> Option<Vec<TuningCurvePreset>> {
    let path = dir.join("tuning_curves.json");
    let txt = std::fs::read_to_string(path).ok()?;
    let mut list: Vec<TuningCurvePreset> = serde_json::from_str(&txt).ok()?;
    for p in &mut list {
        let _ = p.rebuild_cache();
    }
    if list.is_empty() {
        None
    } else {
        Some(list)
    }
}
