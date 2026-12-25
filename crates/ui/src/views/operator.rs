use crate::decimation::TelemetryHistory;
use crate::theme::*;
use core_engine::{
    ChannelCalibration, ControllerConfig, EngineCommand, RtEngineHandle, RtStatsSnapshot,
    ScenarioLoopMode, SensorFault,
};
use egui::{Button, Color32, ProgressBar, RichText, Ui, Vec2};
use egui_plot::{Legend, Line, Plot, PlotPoints};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OperatorPlotTab {
    #[default]
    CascadeAll,
    PositionTime,
    ForceTime,
    PositionForceXY,
    AuxSensors,
}

pub struct OperatorViewState {
    pub plot_tab: OperatorPlotTab,
}

impl Default for OperatorViewState {
    fn default() -> Self {
        Self {
            plot_tab: OperatorPlotTab::CascadeAll,
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show_operator_view(
    ui: &mut Ui,
    state: &mut OperatorViewState,
    engine: &RtEngineHandle,
    stats: &RtStatsSnapshot,
    history: &TelemetryHistory,
    scenarios: &[core_engine::CascadeScenario],
    active_scenario_idx: &mut usize,
    active_scenario: &mut core_engine::CascadeScenario,
    loop_hz_edit: &mut f64,
    controllers: &[ControllerConfig],
    calibrations: &[ChannelCalibration],
    logging_enabled: &mut bool,
    status_msg: &mut String,
) {
    // 1) OTOMATİK EMNİYET DURUŞU (FIRST-OUT TRIP) ALARM BANDI
    if stats.estopped && stats.last_trip.tripped {
        let trip = stats.last_trip;
        let (src_name, unit_sym) = if trip.is_controller {
            controllers
                .iter()
                .find(|c| c.id == trip.source_index)
                .map(|c| (c.name.as_str(), c.unit.symbol()))
                .unwrap_or(("Kontrolcü", ""))
        } else {
            calibrations
                .get(trip.source_index)
                .map(|c| (c.name.as_str(), c.unit.symbol()))
                .unwrap_or(("Sensör", ""))
        };
        alert_frame().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new("⚠")
                        .size(22.0)
                        .color(ACCENT_RED)
                        .strong(),
                );
                ui.label(
                    RichText::new(trip.describe(src_name, unit_sym))
                        .color(Color32::WHITE)
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            Button::new(RichText::new("Emniyet Kilidini Sıfırla").strong())
                                .fill(Color32::from_rgb(153, 27, 27)),
                        )
                        .clicked()
                    {
                        engine.reset_estop();
                        *status_msg = "Emniyet kilidi sıfırlandı; sistem hazır.".into();
                    }
                });
            });
        });
        ui.add_space(6.0);
    }

    // 2) CANLI SENARYO, KASKAT ADIMI VE LOOP % TAMAMLANMA İLERLEME BANDI
    card_frame().show(ui, |ui| {
        let target_loops = stats.target_loops;
        let stage_label = active_scenario
            .stages
            .get(stats.active_stage_idx)
            .map(|s| s.name.as_str())
            .unwrap_or("-");

        ui.horizontal_wrapped(|ui| {
            let pct_text = if stats.completed_cleanly {
                "%100.0 TAMAMLANDI".to_string()
            } else if target_loops == 0 {
                format!("Tur İçi %{:.1} (Süresiz)", stats.completion_pct)
            } else {
                format!("%{:.1} Tamamlandı", stats.completion_pct)
            };
            ui.label(
                RichText::new(&pct_text)
                    .size(18.0)
                    .strong()
                    .color(if stats.completed_cleanly {
                        ACCENT_EMERALD
                    } else if stats.running {
                        ACCENT_CYAN
                    } else {
                        Color32::WHITE
                    }),
            );
            ui.separator();
            let loop_str = if target_loops == 0 {
                format!("Loop: #{} / ∞", stats.completed_loops + 1)
            } else {
                format!(
                    "Loop: {} / {}",
                    stats.completed_loops.min(target_loops),
                    target_loops
                )
            };
            ui.label(RichText::new(loop_str).size(15.0).strong().color(ACCENT_AMBER));
            ui.separator();
            ui.label(
                RichText::new(format!(
                    "Aktif Kaskat Adımı {}/{}: {}",
                    (stats.active_stage_idx + 1).min(stats.total_stages.max(1)),
                    stats.total_stages.max(1),
                    stage_label
                ))
                .color(Color32::from_rgb(226, 232, 240)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let eta_str = if target_loops == 0 {
                    "ETA: Süresiz".into()
                } else {
                    format!("ETA: ~{}", fmt_duration(stats.eta_remaining_s))
                };
                ui.label(RichText::new(eta_str).color(TEXT_MUTED));
                ui.separator();
                ui.label(
                    RichText::new(format!("Geçen: {}", fmt_duration(stats.elapsed_s)))
                        .color(TEXT_MUTED),
                );
            });
        });

        ui.add_space(4.0);
        let frac = (stats.completion_pct / 100.0).clamp(0.0, 1.0) as f32;
        ui.add(
            ProgressBar::new(frac)
                .desired_height(18.0)
                .fill(if stats.estopped {
                    ACCENT_RED
                } else if stats.completed_cleanly {
                    ACCENT_EMERALD
                } else {
                    ACCENT_CYAN
                })
                .text(format!(
                    "%{:.1}  |  Loop {}/{}  |  Adım {}/{}",
                    stats.completion_pct,
                    stats.completed_loops,
                    if target_loops == 0 {
                        "∞".into()
                    } else {
                        target_loops.to_string()
                    },
                    (stats.active_stage_idx + 1).min(stats.total_stages.max(1)),
                    stats.total_stages.max(1)
                )),
        );
    });

    ui.add_space(6.0);

    // 3) KONTROL ÇUBUĞU (Senaryo, Loop Sayısı, Frekans 0.5-25kHz, BAŞLAT / DURDUR / E-STOP)
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Senaryo:").strong());
        egui::ComboBox::from_id_salt("op_scenario_combo")
            .selected_text(active_scenario.name.as_str())
            .width(290.0)
            .show_ui(ui, |ui| {
                for (i, sc) in scenarios.iter().enumerate() {
                    if ui
                        .selectable_label(*active_scenario_idx == i, &sc.name)
                        .clicked()
                    {
                        *active_scenario_idx = i;
                        *active_scenario = sc.clone();
                        engine.send(EngineCommand::SetCascadeScenario(Box::new(
                            active_scenario.clone(),
                        )));
                        *status_msg = format!("Senaryo yüklendi: {}", sc.name);
                    }
                }
            });

        ui.separator();
        ui.label(RichText::new("Loop:").strong());
        let mut loop_val = match active_scenario.loop_mode {
            ScenarioLoopMode::SingleRun => 1u64,
            ScenarioLoopMode::FiniteLoops { count } => count,
            ScenarioLoopMode::InfiniteLoop => 0,
        };
        if ui
            .add(
                egui::DragValue::new(&mut loop_val)
                    .range(0..=1_000_000)
                    .speed(1.0)
                    .prefix("N="),
            )
            .on_hover_text("0 = Süresiz Loop, 1 = Tek Sefer, >1 = Hedef Loop Sayısı")
            .changed()
        {
            active_scenario.loop_mode = if loop_val == 0 {
                ScenarioLoopMode::InfiniteLoop
            } else if loop_val == 1 {
                ScenarioLoopMode::SingleRun
            } else {
                ScenarioLoopMode::FiniteLoops { count: loop_val }
            };
            engine.send(EngineCommand::SetCascadeScenario(Box::new(
                active_scenario.clone(),
            )));
        }

        ui.separator();
        ui.label(RichText::new("Hız (Hz):").strong());
        if ui
            .add(
                egui::DragValue::new(loop_hz_edit)
                    .range(core_engine::MIN_LOOP_HZ..=core_engine::MAX_LOOP_HZ)
                    .speed(1.0)
                    .suffix(" Hz"),
            )
            .changed()
        {
            engine.send(EngineCommand::SetLoopHz(*loop_hz_edit));
        }
        for &preset_hz in &[0.5, 20.0, 100.0, 1_000.0, 10_000.0, 25_000.0] {
            let lbl = if preset_hz >= 1_000.0 {
                format!("{}k", (preset_hz / 1_000.0) as u32)
            } else if preset_hz < 1.0 {
                format!("{preset_hz:.1}")
            } else {
                format!("{}", preset_hz as u32)
            };
            if ui
                .selectable_label((*loop_hz_edit - preset_hz).abs() < 0.01, lbl)
                .clicked()
            {
                *loop_hz_edit = preset_hz;
                engine.send(EngineCommand::SetLoopHz(preset_hz));
            }
        }

        ui.separator();
        if ui
            .checkbox(logging_enabled, "Parquet Kayıt")
            .changed()
        {
            engine.send(EngineCommand::SetLoggingEnabled(*logging_enabled));
        }
    });

    ui.add_space(6.0);

    ui.horizontal(|ui| {
        if ui
            .add_sized(
                Vec2::new(140.0, 38.0),
                Button::new(RichText::new("▶ BAŞLAT").size(15.0).strong().color(Color32::BLACK))
                    .fill(ACCENT_EMERALD),
            )
            .clicked()
        {
            engine.send(EngineCommand::SetCascadeScenario(Box::new(
                active_scenario.clone(),
            )));
            engine.send(EngineCommand::SetLoggingEnabled(*logging_enabled));
            engine.send(EngineCommand::StartTest);
            *status_msg = "Test başlatıldı.".into();
        }
        if ui
            .add_sized(
                Vec2::new(130.0, 38.0),
                Button::new(RichText::new("⏹ DURDUR").size(15.0).strong().color(Color32::WHITE))
                    .fill(Color32::from_rgb(71, 85, 105)),
            )
            .clicked()
        {
            engine.send(EngineCommand::StopTest);
            *status_msg = "Test durduruldu.".into();
        }
        if ui
            .add_sized(
                Vec2::new(190.0, 38.0),
                Button::new(
                    RichText::new("🛑 ACİL DURDUR (E-STOP)")
                        .size(14.0)
                        .strong()
                        .color(Color32::WHITE),
                )
                .fill(Color32::from_rgb(185, 28, 28)),
            )
            .clicked()
        {
            engine.trigger_estop();
            *status_msg = "E-STOP tetiklendi!".into();
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format!(
                    "Gerçek: {:.1} Hz  |  Jitter: {:.0} µs  |  Düşen Kayıt: {}",
                    stats.loop_hz_actual, stats.last_jitter_us, stats.dropped_log_frames
                ))
                .color(TEXT_MUTED)
                .small(),
            );
        });
    });

    ui.add_space(8.0);

    // 4) KALİBRELİ FİZİKSEL BÜYÜKLÜK KPI KARTLARI (V/mA/Ω ham + emniyet limit çubuğu)
    let latest = &history.latest;
    ui.columns(4, |cols| {
        for i in 0..8 {
            if let Some(cal) = calibrations.get(i) {
                let col_idx = i % 4;
                cols[col_idx].vertical(|ui| {
                    let eng = latest.channels_eng[i];
                    let raw = latest.channels_raw[i];
                    let fault = SensorFault::from_code(latest.channels_fault[i]);
                    let near = cal.is_near_limit(eng);
                    let border_color = if fault != SensorFault::None {
                        ACCENT_RED
                    } else if near {
                        ACCENT_AMBER
                    } else {
                        BORDER_SUBTLE
                    };
                    egui::Frame::new()
                        .fill(BG_CARD)
                        .stroke(egui::Stroke::new(1.2, border_color))
                        .corner_radius(egui::CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(&cal.name)
                                        .small()
                                        .color(TEXT_MUTED),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let fc = if fault == SensorFault::None {
                                            ACCENT_EMERALD
                                        } else {
                                            ACCENT_RED
                                        };
                                        ui.label(
                                            RichText::new(fault.display_name()).small().color(fc),
                                        );
                                    },
                                );
                            });
                            ui.label(
                                RichText::new(format!("{eng:.2} {}", cal.unit.symbol()))
                                    .size(20.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "Ham: {:.3} {}  |  Limit: [{:.0}..{:.0}]",
                                    raw,
                                    cal.electrical.raw_unit_symbol(),
                                    cal.operating_min,
                                    cal.operating_max
                                ))
                                .small()
                                .color(TEXT_MUTED),
                            );
                            let span = (cal.operating_max - cal.operating_min).max(1e-6);
                            let pos_frac =
                                ((eng - cal.operating_min) / span).clamp(0.0, 1.0) as f32;
                            ui.add(ProgressBar::new(pos_frac).desired_height(4.0).fill(
                                if fault != SensorFault::None {
                                    ACCENT_RED
                                } else if near {
                                    ACCENT_AMBER
                                } else {
                                    ACCENT_CYAN
                                },
                            ));
                        });
                    ui.add_space(4.0);
                });
            }
        }
    });

    ui.add_space(6.0);

    // 5) ÇOK MODLU CANLI TREND GRAFİĞİ (Min-Max Seyreltmeli 60+ FPS)
    ui.horizontal(|ui| {
        ui.selectable_value(
            &mut state.plot_tab,
            OperatorPlotTab::CascadeAll,
            "Kaskat (A Konum + B Akış + C Kuvvet)",
        );
        ui.selectable_value(
            &mut state.plot_tab,
            OperatorPlotTab::PositionTime,
            "Konum - Zaman",
        );
        ui.selectable_value(
            &mut state.plot_tab,
            OperatorPlotTab::ForceTime,
            "Kuvvet - Zaman",
        );
        ui.selectable_value(
            &mut state.plot_tab,
            OperatorPlotTab::PositionForceXY,
            "Konum - Kuvvet (X-Y Eğrisi)",
        );
        ui.selectable_value(
            &mut state.plot_tab,
            OperatorPlotTab::AuxSensors,
            "Basınç / Sıcaklık / Akım / V",
        );
    });

    let avail_h = ui.available_height().max(260.0);
    match state.plot_tab {
        OperatorPlotTab::CascadeAll => {
            let a_act = history.series_decimated(2_000, |p| [p.elapsed_s, p.ctrl_actuals[0]]);
            let b_act = history.series_decimated(2_000, |p| [p.elapsed_s, p.ctrl_actuals[1]]);
            let c_act = history.series_decimated(2_000, |p| [p.elapsed_s, p.ctrl_actuals[2]]);
            let a_tgt = history.series_decimated(1_500, |p| [p.elapsed_s, p.ctrl_targets[0]]);
            let b_tgt = history.series_decimated(1_500, |p| [p.elapsed_s, p.ctrl_targets[1]]);
            let c_tgt = history.series_decimated(1_500, |p| [p.elapsed_s, p.ctrl_targets[2]]);

            Plot::new("op_cascade_plot")
                .height(avail_h)
                .legend(Legend::default())
                .x_axis_label("Zaman (s)")
                .y_axis_label("mm | L/min | kN")
                .show(ui, |plot_ui| {
                    plot_ui.line(Line::new("Silindir A Hedef (mm)", PlotPoints::new(a_tgt)).color(Color32::from_rgb(125, 211, 252)).width(1.2));
                    plot_ui.line(Line::new("Silindir A Gerçek (mm)", PlotPoints::new(a_act)).color(ACCENT_CYAN).width(2.2));
                    plot_ui.line(Line::new("Vana B Hedef (L/min)", PlotPoints::new(b_tgt)).color(Color32::from_rgb(253, 230, 138)).width(1.2));
                    plot_ui.line(Line::new("Vana B Gerçek (L/min)", PlotPoints::new(b_act)).color(ACCENT_AMBER).width(2.2));
                    plot_ui.line(Line::new("Silindir C Hedef (kN)", PlotPoints::new(c_tgt)).color(Color32::from_rgb(167, 243, 208)).width(1.2));
                    plot_ui.line(Line::new("Silindir C Gerçek (kN)", PlotPoints::new(c_act)).color(ACCENT_EMERALD).width(2.2));
                });
        }
        OperatorPlotTab::PositionTime => {
            let tgt = history.series_decimated(2_000, |p| [p.elapsed_s, p.ctrl_targets[0]]);
            let act = history.series_decimated(2_000, |p| [p.elapsed_s, p.ctrl_actuals[0]]);
            Plot::new("op_pos_time")
                .height(avail_h)
                .legend(Legend::default())
                .x_axis_label("Zaman (s)")
                .y_axis_label("Konum (mm)")
                .show(ui, |plot_ui| {
                    plot_ui.line(Line::new("Hedef (mm)", PlotPoints::new(tgt)).color(ACCENT_AMBER).width(1.6));
                    plot_ui.line(Line::new("Gerçek (mm)", PlotPoints::new(act)).color(ACCENT_CYAN).width(2.2));
                });
        }
        OperatorPlotTab::ForceTime => {
            let tgt = history.series_decimated(2_000, |p| [p.elapsed_s, p.ctrl_targets[2]]);
            let act = history.series_decimated(2_000, |p| [p.elapsed_s, p.ctrl_actuals[2]]);
            Plot::new("op_force_time")
                .height(avail_h)
                .legend(Legend::default())
                .x_axis_label("Zaman (s)")
                .y_axis_label("Kuvvet (kN)")
                .show(ui, |plot_ui| {
                    plot_ui.line(Line::new("Hedef (kN)", PlotPoints::new(tgt)).color(ACCENT_AMBER).width(1.6));
                    plot_ui.line(Line::new("Gerçek (kN)", PlotPoints::new(act)).color(ACCENT_EMERALD).width(2.2));
                });
        }
        OperatorPlotTab::PositionForceXY => {
            let xy = history.xy_trajectory(3_000);
            Plot::new("op_xy_plot")
                .height(avail_h)
                .legend(Legend::default())
                .x_axis_label("Silindir A Konum (mm)")
                .y_axis_label("Silindir C Kuvvet (kN)")
                .show(ui, |plot_ui| {
                    plot_ui.line(Line::new("Konum-Kuvvet (X-Y)", PlotPoints::new(xy)).color(ACCENT_VIOLET).width(2.2));
                });
        }
        OperatorPlotTab::AuxSensors => {
            let p_bar = history.series_decimated(1_500, |p| [p.elapsed_s, p.channels_eng[3]]);
            let temp_c = history.series_decimated(1_500, |p| [p.elapsed_s, p.channels_eng[4]]);
            let curr_ma = history.series_decimated(1_500, |p| [p.elapsed_s, p.channels_eng[5]]);
            let volt_v = history.series_decimated(1_500, |p| [p.elapsed_s, p.channels_eng[6]]);
            Plot::new("op_aux_plot")
                .height(avail_h)
                .legend(Legend::default())
                .x_axis_label("Zaman (s)")
                .y_axis_label("bar | °C | mA | V")
                .show(ui, |plot_ui| {
                    plot_ui.line(Line::new("Basınç (bar)", PlotPoints::new(p_bar)).color(ACCENT_CYAN));
                    plot_ui.line(Line::new("Yağ Sıcaklığı (°C)", PlotPoints::new(temp_c)).color(ACCENT_AMBER));
                    plot_ui.line(Line::new("Valf Akımı (mA)", PlotPoints::new(curr_ma)).color(ACCENT_EMERALD));
                    plot_ui.line(Line::new("Besleme (V)", PlotPoints::new(volt_v)).color(ACCENT_VIOLET));
                });
        }
    }
}
