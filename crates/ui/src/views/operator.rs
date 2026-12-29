use crate::session::TestSession;
use crate::theme::*;
use core_engine::{
    CascadeScenario, EngineCommand, MeasurementUnit, PhysicalQuantity, ScenarioLoopMode,
    SensorFault, UnitSystem,
};
use egui::{Button, Color32, ProgressBar, RichText, ScrollArea, Ui, Vec2};
use egui_plot::{Legend, Line, Plot, PlotPoints};
use std::collections::HashMap;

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

/// Operatör ekranından `DaqStudioApp` ana döngüsüne dönen oturum yönetim eylemleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStripAction {
    None,
    AddSimulatorSession,
    AddHardwareSession,
    RemoveSession(usize),
    StartAll,
    StopAll,
    EStopAll,
}

fn display_unit_for(
    quantity: PhysicalQuantity,
    base_unit: MeasurementUnit,
    sys: UnitSystem,
) -> MeasurementUnit {
    if sys == UnitSystem::All || base_unit.matches_system(sys) {
        base_unit
    } else {
        quantity.default_unit_for(sys)
    }
}

fn convert_for_display(
    val: f64,
    quantity: PhysicalQuantity,
    base_unit: MeasurementUnit,
    sys: UnitSystem,
) -> (f64, MeasurementUnit) {
    let target = display_unit_for(quantity, base_unit, sys);
    if target == base_unit {
        (val, base_unit)
    } else {
        (MeasurementUnit::convert_value(val, base_unit, target), target)
    }
}

/// Birden fazla aktif donanım oturumu aynı `output_channel`'ı kullanıyorsa çakışmaları döndürür.
fn detect_hw_output_conflicts(sessions: &[TestSession]) -> Vec<(usize, Vec<usize>)> {
    let mut owners: HashMap<usize, Vec<usize>> = HashMap::new();
    for s in sessions {
        if s.use_isolated_simulator {
            continue;
        }
        let st = s.engine.stats.snapshot();
        if !st.running {
            continue;
        }
        for c in &s.controllers {
            if c.enabled {
                owners.entry(c.output_channel).or_default().push(s.id);
            }
        }
    }
    let mut conflicts: Vec<(usize, Vec<usize>)> = owners
        .into_iter()
        .filter(|(_, ids)| ids.len() > 1)
        .collect();
    conflicts.sort_by_key(|(ch, _)| *ch);
    conflicts
}

#[allow(clippy::too_many_arguments)]
pub fn show_operator_view(
    ui: &mut Ui,
    state: &mut OperatorViewState,
    sessions: &mut [TestSession],
    active_session_idx: &mut usize,
    scenarios: &[CascadeScenario],
    global_unit_system: UnitSystem,
    status_msg: &mut String,
) -> SessionStripAction {
    let mut action = SessionStripAction::None;

    if sessions.is_empty() {
        return SessionStripAction::AddSimulatorSession;
    }
    if *active_session_idx >= sessions.len() {
        *active_session_idx = sessions.len() - 1;
    }

    // 0) PARALEL TEST OTURUMLARI (BAĞIMSIZ ÇALIŞTIRMA) ŞERİDİ
    card_frame().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Paralel Test Oturumları (Bağımsız Çalıştırma)")
                    .strong()
                    .color(ACCENT_CYAN),
            );
            ui.separator();
            if ui.small_button("➕ Yeni Oturum (Simülatör)").clicked() {
                action = SessionStripAction::AddSimulatorSession;
            }
            if ui.small_button("➕ Yeni Oturum (Donanım)").clicked() {
                action = SessionStripAction::AddHardwareSession;
            }
            ui.separator();
            if ui
                .add(
                    Button::new(RichText::new("▶ Tümünü Başlat").color(Color32::BLACK).small())
                        .fill(ACCENT_EMERALD),
                )
                .clicked()
            {
                action = SessionStripAction::StartAll;
            }
            if ui.small_button("⏹ Tümünü Durdur").clicked() {
                action = SessionStripAction::StopAll;
            }
            if ui
                .add(
                    Button::new(RichText::new("🛑 GENEL E-STOP (TÜMÜ)").color(Color32::WHITE).small())
                        .fill(Color32::from_rgb(185, 28, 28)),
                )
                .clicked()
            {
                action = SessionStripAction::EStopAll;
            }
        });

        ui.add_space(4.0);
        let can_remove = sessions.len() > 1;
        ScrollArea::horizontal()
            .id_salt("parallel_sessions_strip")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    for (idx, sess) in sessions.iter_mut().enumerate() {
                        let st = sess.engine.stats.snapshot();
                        let selected = *active_session_idx == idx;
                        let border = if st.estopped {
                            ACCENT_RED
                        } else if selected {
                            ACCENT_CYAN
                        } else if st.running {
                            ACCENT_EMERALD
                        } else {
                            BORDER_SUBTLE
                        };

                        egui::Frame::new()
                            .fill(if selected {
                                Color32::from_rgb(24, 38, 56)
                            } else {
                                BG_CARD
                            })
                            .stroke(egui::Stroke::new(if selected { 1.8 } else { 1.0 }, border))
                            .corner_radius(egui::CornerRadius::same(6))
                            .inner_margin(egui::Margin::same(6))
                            .show(ui, |ui| {
                                ui.set_min_width(250.0);
                                ui.horizontal(|ui| {
                                    let (dot_col, dot_txt) = if st.estopped {
                                        (ACCENT_RED, "●")
                                    } else if st.running {
                                        (ACCENT_EMERALD, "●")
                                    } else if st.completed_cleanly {
                                        (ACCENT_CYAN, "●")
                                    } else {
                                        (TEXT_MUTED, "●")
                                    };
                                    ui.label(RichText::new(dot_txt).color(dot_col).strong());
                                    if ui
                                        .selectable_label(
                                            selected,
                                            RichText::new(&sess.name).strong(),
                                        )
                                        .clicked()
                                    {
                                        *active_session_idx = idx;
                                    }
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            let badge = if sess.use_isolated_simulator {
                                                ("SIM", ACCENT_CYAN)
                                            } else {
                                                ("HW", ACCENT_AMBER)
                                            };
                                            ui.label(
                                                RichText::new(badge.0).small().strong().color(badge.1),
                                            );
                                        },
                                    );
                                });

                                let loop_lbl = if st.target_loops == 0 {
                                    format!("{}/∞", st.completed_loops)
                                } else {
                                    format!("{}/{}", st.completed_loops, st.target_loops)
                                };
                                let frac = (st.completion_pct / 100.0).clamp(0.0, 1.0) as f32;
                                ui.add(
                                    ProgressBar::new(frac)
                                        .desired_height(12.0)
                                        .fill(if st.estopped {
                                            ACCENT_RED
                                        } else if st.completed_cleanly {
                                            ACCENT_EMERALD
                                        } else {
                                            ACCENT_CYAN
                                        })
                                        .text(format!(
                                            "%{:.1} | Loop {} | {:.0} Hz",
                                            st.completion_pct, loop_lbl, st.loop_hz_actual
                                        )),
                                );

                                ui.horizontal(|ui| {
                                    if ui.small_button("▶").on_hover_text("Bu oturumu başlat").clicked() {
                                        sess.start();
                                        *status_msg = format!("{} başlatıldı.", sess.name);
                                    }
                                    if ui.small_button("⏹").on_hover_text("Bu oturumu durdur").clicked() {
                                        sess.stop();
                                        *status_msg = format!("{} durduruldu.", sess.name);
                                    }
                                    if ui
                                        .add(
                                            Button::new(RichText::new("🛑").small())
                                                .fill(Color32::from_rgb(153, 27, 27)),
                                        )
                                        .on_hover_text("Sadece bu oturumu E-STOP")
                                        .clicked()
                                    {
                                        sess.estop();
                                        *status_msg = format!("{} E-STOP tetiklendi!", sess.name);
                                    }
                                    if can_remove
                                        && ui
                                            .small_button("🗑")
                                            .on_hover_text("Oturumu kapat ve kaldır")
                                            .clicked()
                                    {
                                        action = SessionStripAction::RemoveSession(idx);
                                    }
                                });
                            });
                    }
                });
            });

        // Paylaşımlı donanım kanal çakışma uyarısı
        let conflicts = detect_hw_output_conflicts(sessions);
        if !conflicts.is_empty() {
            ui.add_space(4.0);
            alert_frame().show(ui, |ui| {
                let details: Vec<String> = conflicts
                    .iter()
                    .map(|(ch, ids)| format!("AO Ch{ch} → Oturum {:?}", ids))
                    .collect();
                ui.label(
                    RichText::new(format!(
                        "⚠ DONANIM ÇIKIŞ ÇAKIŞMASI: {}",
                        details.join(" | ")
                    ))
                    .color(Color32::WHITE)
                    .strong(),
                );
            });
        }
    });

    ui.add_space(6.0);

    // Seçili aktif oturumun görünümü
    let session = &mut sessions[*active_session_idx];
    let stats = session.engine.stats.snapshot();
    let eff_unit_sys = if global_unit_system == UnitSystem::All {
        session.scenario.axis_config.unit_system
    } else {
        global_unit_system
    };

    // 1) OTOMATİK EMNİYET DURUŞU (FIRST-OUT TRIP) ALARM BANDI
    if stats.estopped && stats.last_trip.tripped {
        let trip = stats.last_trip;
        let (src_name, unit_sym) = if trip.is_controller {
            session
                .controllers
                .iter()
                .find(|c| c.id == trip.source_index)
                .map(|c| (c.name.as_str(), c.unit.symbol()))
                .unwrap_or(("Kontrolcü", ""))
        } else {
            session
                .calibrations
                .get(trip.source_index)
                .map(|c| (c.name.as_str(), c.unit.symbol()))
                .unwrap_or(("Sensör", ""))
        };
        alert_frame().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("⚠").size(22.0).color(ACCENT_RED).strong());
                ui.label(
                    RichText::new(format!("[{}] {}", session.name, trip.describe(src_name, unit_sym)))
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
                        session.engine.reset_estop();
                        *status_msg = format!("{} emniyet kilidi sıfırlandı.", session.name);
                    }
                });
            });
        });
        ui.add_space(6.0);
    }

    // 2) CANLI SENARYO, KASKAT ADIMI VE LOOP % TAMAMLANMA İLERLEME BANDI
    card_frame().show(ui, |ui| {
        let target_loops = stats.target_loops;
        let stage_label = session
            .scenario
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
                    "{}  |  %{:.1}  |  Loop {}/{}  |  Adım {}/{}",
                    session.name,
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
        let cur_sc_name = session.scenario.name.clone();
        egui::ComboBox::from_id_salt(("op_scenario_combo", session.id))
            .selected_text(cur_sc_name)
            .width(280.0)
            .show_ui(ui, |ui| {
                for sc in scenarios {
                    if ui
                        .selectable_label(session.scenario.name == sc.name, &sc.name)
                        .clicked()
                    {
                        session.scenario = sc.clone();
                        session
                            .engine
                            .send(EngineCommand::SetCascadeScenario(Box::new(
                                session.scenario.clone(),
                            )));
                        *status_msg = format!("[{}] Senaryo yüklendi: {}", session.name, sc.name);
                    }
                }
            });

        ui.separator();
        ui.label(RichText::new("Loop:").strong());
        let mut loop_val = match session.scenario.loop_mode {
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
            session.scenario.loop_mode = if loop_val == 0 {
                ScenarioLoopMode::InfiniteLoop
            } else if loop_val == 1 {
                ScenarioLoopMode::SingleRun
            } else {
                ScenarioLoopMode::FiniteLoops { count: loop_val }
            };
            session
                .engine
                .send(EngineCommand::SetCascadeScenario(Box::new(
                    session.scenario.clone(),
                )));
        }

        ui.separator();
        ui.label(RichText::new("Hız (Hz):").strong());
        if ui
            .add(
                egui::DragValue::new(&mut session.loop_hz_edit)
                    .range(core_engine::MIN_LOOP_HZ..=core_engine::MAX_LOOP_HZ)
                    .speed(1.0)
                    .suffix(" Hz"),
            )
            .changed()
        {
            session
                .engine
                .send(EngineCommand::SetLoopHz(session.loop_hz_edit));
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
                .selectable_label((session.loop_hz_edit - preset_hz).abs() < 0.01, lbl)
                .clicked()
            {
                session.loop_hz_edit = preset_hz;
                session.engine.send(EngineCommand::SetLoopHz(preset_hz));
            }
        }

        ui.separator();
        if ui
            .checkbox(&mut session.logging_enabled, "Parquet Kayıt")
            .changed()
        {
            session
                .engine
                .send(EngineCommand::SetLoggingEnabled(session.logging_enabled));
        }
    });

    ui.add_space(6.0);

    ui.horizontal(|ui| {
        if ui
            .add_sized(
                Vec2::new(140.0, 38.0),
                Button::new(
                    RichText::new("▶ BAŞLAT")
                        .size(15.0)
                        .strong()
                        .color(Color32::BLACK),
                )
                .fill(ACCENT_EMERALD),
            )
            .clicked()
        {
            session.start();
            *status_msg = format!("{} başlatıldı.", session.name);
        }
        if ui
            .add_sized(
                Vec2::new(130.0, 38.0),
                Button::new(
                    RichText::new("⏹ DURDUR")
                        .size(15.0)
                        .strong()
                        .color(Color32::WHITE),
                )
                .fill(Color32::from_rgb(71, 85, 105)),
            )
            .clicked()
        {
            session.stop();
            *status_msg = format!("{} durduruldu.", session.name);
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
            session.estop();
            *status_msg = format!("{} E-STOP tetiklendi!", session.name);
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format!(
                    "Gerçek: {:.1} Hz  |  Jitter: {:.0} µs  |  Düşen Kayıt: {}  |  Birim: {}",
                    stats.loop_hz_actual,
                    stats.last_jitter_us,
                    stats.dropped_log_frames,
                    eff_unit_sys.short_name()
                ))
                .color(TEXT_MUTED)
                .small(),
            );
        });
    });

    ui.add_space(8.0);

    // 4) KALİBRELİ FİZİKSEL BÜYÜKLÜK KPI KARTLARI (SI/Imperial otomatik dönüşümlü)
    let latest = &session.history.latest;
    ui.columns(4, |cols| {
        for i in 0..8 {
            if let Some(cal) = session.calibrations.get(i) {
                let col_idx = i % 4;
                cols[col_idx].vertical(|ui| {
                    let eng_base = latest.channels_eng[i];
                    let (eng_disp, disp_unit) =
                        convert_for_display(eng_base, cal.quantity, cal.unit, eff_unit_sys);
                    let (min_disp, _) =
                        convert_for_display(cal.operating_min, cal.quantity, cal.unit, eff_unit_sys);
                    let (max_disp, _) =
                        convert_for_display(cal.operating_max, cal.quantity, cal.unit, eff_unit_sys);
                    let raw = latest.channels_raw[i];
                    let fault = SensorFault::from_code(latest.channels_fault[i]);
                    let near = cal.is_near_limit(eng_base);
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
                                ui.label(RichText::new(&cal.name).small().color(TEXT_MUTED));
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
                                RichText::new(format!("{eng_disp:.2} {}", disp_unit.symbol()))
                                    .size(20.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "Ham: {:.3} {}  |  Limit: [{:.0}..{:.0}]",
                                    raw,
                                    cal.electrical.raw_unit_symbol(),
                                    min_disp,
                                    max_disp
                                ))
                                .small()
                                .color(TEXT_MUTED),
                            );
                            let span = (cal.operating_max - cal.operating_min).max(1e-6);
                            let pos_frac =
                                ((eng_base - cal.operating_min) / span).clamp(0.0, 1.0) as f32;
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

    // 5) ÇOK MODLU CANLI TREND GRAFİĞİ (Min-Max Seyreltmeli 60+ FPS, SI/Imperial Dönüşümlü)
    let ax = &session.scenario.axis_config;
    let xy_tab_lbl = format!(
        "{} - {} (X-Y)",
        ax.x_quantity.display_name(),
        ax.y_quantity.display_name()
    );
    ui.horizontal_wrapped(|ui| {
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
        ui.selectable_value(&mut state.plot_tab, OperatorPlotTab::PositionForceXY, xy_tab_lbl);
        ui.selectable_value(
            &mut state.plot_tab,
            OperatorPlotTab::AuxSensors,
            "Basınç / Sıcaklık / Akım / V",
        );
    });

    let avail_h = ui.available_height().max(240.0);
    let u_a_base = session
        .controllers
        .first()
        .map(|c| c.unit)
        .unwrap_or(MeasurementUnit::Mm);
    let u_b_base = session
        .controllers
        .get(1)
        .map(|c| c.unit)
        .unwrap_or(MeasurementUnit::LPerMin);
    let u_c_base = session
        .controllers
        .get(2)
        .map(|c| c.unit)
        .unwrap_or(MeasurementUnit::KiloNewton);
    let u_a = display_unit_for(PhysicalQuantity::Position, u_a_base, eff_unit_sys);
    let u_b = display_unit_for(PhysicalQuantity::Flow, u_b_base, eff_unit_sys);
    let u_c = display_unit_for(PhysicalQuantity::Force, u_c_base, eff_unit_sys);

    match state.plot_tab {
        OperatorPlotTab::CascadeAll => {
            let a_act = session.history.series_decimated(2_000, |p| {
                [p.elapsed_s, MeasurementUnit::convert_value(p.ctrl_actuals[0], u_a_base, u_a)]
            });
            let b_act = session.history.series_decimated(2_000, |p| {
                [p.elapsed_s, MeasurementUnit::convert_value(p.ctrl_actuals[1], u_b_base, u_b)]
            });
            let c_act = session.history.series_decimated(2_000, |p| {
                [p.elapsed_s, MeasurementUnit::convert_value(p.ctrl_actuals[2], u_c_base, u_c)]
            });
            let a_tgt = session.history.series_decimated(1_500, |p| {
                [p.elapsed_s, MeasurementUnit::convert_value(p.ctrl_targets[0], u_a_base, u_a)]
            });
            let b_tgt = session.history.series_decimated(1_500, |p| {
                [p.elapsed_s, MeasurementUnit::convert_value(p.ctrl_targets[1], u_b_base, u_b)]
            });
            let c_tgt = session.history.series_decimated(1_500, |p| {
                [p.elapsed_s, MeasurementUnit::convert_value(p.ctrl_targets[2], u_c_base, u_c)]
            });

            Plot::new(("op_cascade_plot", session.id))
                .height(avail_h)
                .legend(Legend::default())
                .x_axis_label("Zaman (s)")
                .y_axis_label(format!("{} | {} | {}", u_a.symbol(), u_b.symbol(), u_c.symbol()))
                .show(ui, |plot_ui| {
                    plot_ui.line(Line::new(format!("Silindir A Hedef ({})", u_a.symbol()), PlotPoints::new(a_tgt)).color(Color32::from_rgb(125, 211, 252)).width(1.2));
                    plot_ui.line(Line::new(format!("Silindir A Gerçek ({})", u_a.symbol()), PlotPoints::new(a_act)).color(ACCENT_CYAN).width(2.2));
                    plot_ui.line(Line::new(format!("Vana B Hedef ({})", u_b.symbol()), PlotPoints::new(b_tgt)).color(Color32::from_rgb(253, 230, 138)).width(1.2));
                    plot_ui.line(Line::new(format!("Vana B Gerçek ({})", u_b.symbol()), PlotPoints::new(b_act)).color(ACCENT_AMBER).width(2.2));
                    plot_ui.line(Line::new(format!("Silindir C Hedef ({})", u_c.symbol()), PlotPoints::new(c_tgt)).color(Color32::from_rgb(167, 243, 208)).width(1.2));
                    plot_ui.line(Line::new(format!("Silindir C Gerçek ({})", u_c.symbol()), PlotPoints::new(c_act)).color(ACCENT_EMERALD).width(2.2));
                });
        }
        OperatorPlotTab::PositionTime => {
            let tgt = session.history.series_decimated(2_000, |p| {
                [p.elapsed_s, MeasurementUnit::convert_value(p.ctrl_targets[0], u_a_base, u_a)]
            });
            let act = session.history.series_decimated(2_000, |p| {
                [p.elapsed_s, MeasurementUnit::convert_value(p.ctrl_actuals[0], u_a_base, u_a)]
            });
            Plot::new(("op_pos_time", session.id))
                .height(avail_h)
                .legend(Legend::default())
                .x_axis_label("Zaman (s)")
                .y_axis_label(format!("Konum ({})", u_a.symbol()))
                .show(ui, |plot_ui| {
                    plot_ui.line(Line::new(format!("Hedef ({})", u_a.symbol()), PlotPoints::new(tgt)).color(ACCENT_AMBER).width(1.6));
                    plot_ui.line(Line::new(format!("Gerçek ({})", u_a.symbol()), PlotPoints::new(act)).color(ACCENT_CYAN).width(2.2));
                });
        }
        OperatorPlotTab::ForceTime => {
            let tgt = session.history.series_decimated(2_000, |p| {
                [p.elapsed_s, MeasurementUnit::convert_value(p.ctrl_targets[2], u_c_base, u_c)]
            });
            let act = session.history.series_decimated(2_000, |p| {
                [p.elapsed_s, MeasurementUnit::convert_value(p.ctrl_actuals[2], u_c_base, u_c)]
            });
            Plot::new(("op_force_time", session.id))
                .height(avail_h)
                .legend(Legend::default())
                .x_axis_label("Zaman (s)")
                .y_axis_label(format!("Kuvvet ({})", u_c.symbol()))
                .show(ui, |plot_ui| {
                    plot_ui.line(Line::new(format!("Hedef ({})", u_c.symbol()), PlotPoints::new(tgt)).color(ACCENT_AMBER).width(1.6));
                    plot_ui.line(Line::new(format!("Gerçek ({})", u_c.symbol()), PlotPoints::new(act)).color(ACCENT_EMERALD).width(2.2));
                });
        }
        OperatorPlotTab::PositionForceXY => {
            let x_ch = ax.x_channel;
            let y_ch = ax.y_channel.min(core_engine::UI_CHANNEL_COUNT - 1);
            let x_base = x_ch
                .and_then(|ch| session.calibrations.get(ch))
                .map(|c| c.unit)
                .unwrap_or(MeasurementUnit::Second);
            let y_base = session
                .calibrations
                .get(y_ch)
                .map(|c| c.unit)
                .unwrap_or(ax.y_unit);
            let x_target = if x_ch.is_some() {
                display_unit_for(ax.x_quantity, ax.x_unit, eff_unit_sys)
            } else {
                ax.x_unit
            };
            let y_target = display_unit_for(ax.y_quantity, ax.y_unit, eff_unit_sys);

            let n = session.history.points.len();
            let stride = (n / 3_000).max(1);
            let xy: Vec<[f64; 2]> = session
                .history
                .points
                .iter()
                .enumerate()
                .filter(|(i, _)| i % stride == 0 || *i + 1 == n)
                .map(|(_, p)| {
                    let xv = match x_ch {
                        None => MeasurementUnit::convert_value(p.elapsed_s, MeasurementUnit::Second, x_target),
                        Some(ch) => {
                            let c = ch.min(core_engine::UI_CHANNEL_COUNT - 1);
                            MeasurementUnit::convert_value(p.channels_eng[c], x_base, x_target)
                        }
                    };
                    let yv = MeasurementUnit::convert_value(p.channels_eng[y_ch], y_base, y_target);
                    [xv, yv]
                })
                .collect();

            Plot::new(("op_xy_plot", session.id))
                .height(avail_h)
                .legend(Legend::default())
                .x_axis_label(format!("{} ({})", ax.x_quantity.display_name(), x_target.symbol()))
                .y_axis_label(format!("{} ({})", ax.y_quantity.display_name(), y_target.symbol()))
                .show(ui, |plot_ui| {
                    plot_ui.line(
                        Line::new(
                            format!("{} - {}", ax.x_quantity.display_name(), ax.y_quantity.display_name()),
                            PlotPoints::new(xy),
                        )
                        .color(ACCENT_VIOLET)
                        .width(2.2),
                    );
                });
        }
        OperatorPlotTab::AuxSensors => {
            let p_base = session.calibrations.get(3).map(|c| c.unit).unwrap_or(MeasurementUnit::Bar);
            let t_base = session.calibrations.get(4).map(|c| c.unit).unwrap_or(MeasurementUnit::Celsius);
            let p_u = display_unit_for(PhysicalQuantity::Pressure, p_base, eff_unit_sys);
            let t_u = display_unit_for(PhysicalQuantity::Temperature, t_base, eff_unit_sys);
            let p_vals = session.history.series_decimated(1_500, |p| {
                [p.elapsed_s, MeasurementUnit::convert_value(p.channels_eng[3], p_base, p_u)]
            });
            let t_vals = session.history.series_decimated(1_500, |p| {
                [p.elapsed_s, MeasurementUnit::convert_value(p.channels_eng[4], t_base, t_u)]
            });
            let curr_ma = session.history.series_decimated(1_500, |p| [p.elapsed_s, p.channels_eng[5]]);
            let volt_v = session.history.series_decimated(1_500, |p| [p.elapsed_s, p.channels_eng[6]]);
            Plot::new(("op_aux_plot", session.id))
                .height(avail_h)
                .legend(Legend::default())
                .x_axis_label("Zaman (s)")
                .y_axis_label(format!("{} | {} | mA | V", p_u.symbol(), t_u.symbol()))
                .show(ui, |plot_ui| {
                    plot_ui.line(Line::new(format!("Basınç ({})", p_u.symbol()), PlotPoints::new(p_vals)).color(ACCENT_CYAN));
                    plot_ui.line(Line::new(format!("Yağ Sıcaklığı ({})", t_u.symbol()), PlotPoints::new(t_vals)).color(ACCENT_AMBER));
                    plot_ui.line(Line::new("Valf Akımı (mA)", PlotPoints::new(curr_ma)).color(ACCENT_EMERALD));
                    plot_ui.line(Line::new("Besleme (V)", PlotPoints::new(volt_v)).color(ACCENT_VIOLET));
                });
        }
    }

    action
}
