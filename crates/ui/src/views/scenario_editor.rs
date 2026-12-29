use crate::theme::*;
use core_engine::{
    ActionIndepVar, CascadeScenario, CascadeStage, CompareOp, CompiledFormula, ControllerConfig,
    CurveSource, ElseBranchMode, EngineCommand, FormulaVars, LogicCombine, PhysicalQuantity,
    RtEngineHandle, ScenarioAxisConfig, ScenarioDomainMode, ScenarioLoopMode, StageAction,
    StageJumpTarget, TableInterpMode, TableProfile, TableRepeatMode, TransitionCondition,
    UnitSystem, WaveformKind,
};
use egui::{Button, Color32, RichText, ScrollArea, Ui};
use egui_plot::{Legend, Line, Plot, PlotPoints};
use std::path::Path;

pub struct ScenarioEditorState {
    pub selected_stage: usize,
    pub selected_action: usize,
    pub csv_import_buf: String,
    pub csv_msg: String,
    pub new_formula_expr: String,
    pub preview_domain_max: f64,
}

impl Default for ScenarioEditorState {
    fn default() -> Self {
        Self {
            selected_stage: 0,
            selected_action: 0,
            csv_import_buf: "0; 0\n1; 15\n2; 32\n3; 20\n4; 0".into(),
            csv_msg: String::new(),
            new_formula_expr: "15 + 12 * sin(2 * pi * 0.5 * t)".into(),
            preview_domain_max: 5.0,
        }
    }
}

fn draw_jump_target_picker(
    ui: &mut Ui,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
    label: &str,
    target: &mut StageJumpTarget,
    stage_count: usize,
) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(label).strong());
        egui::ComboBox::from_id_salt(id_salt)
            .selected_text(target.display_name())
            .width(160.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(target, StageJumpTarget::NextStage, "Sonraki Adım");
                for i in 0..stage_count {
                    ui.selectable_value(
                        target,
                        StageJumpTarget::StageIndex(i),
                        format!("Adım #{}", i + 1),
                    );
                }
                ui.selectable_value(target, StageJumpTarget::FinishLoop, "Loop'u Tamamla");
                ui.selectable_value(target, StageJumpTarget::StopTest, "Testi Durdur");
                ui.selectable_value(target, StageJumpTarget::SafetyTrip, "Emniyet Duruşu");
            });
        if let StageJumpTarget::StageIndex(idx) = target {
            let mut one_based = (*idx + 1).clamp(1, stage_count.max(1));
            if ui
                .add(
                    egui::DragValue::new(&mut one_based)
                        .range(1..=stage_count.max(1))
                        .prefix("Adım #"),
                )
                .changed()
            {
                *idx = one_based.saturating_sub(1);
            }
        }
    });
}

pub fn show_scenario_editor_view(
    ui: &mut Ui,
    state: &mut ScenarioEditorState,
    engine: &RtEngineHandle,
    scenario: &mut CascadeScenario,
    controllers: &[ControllerConfig],
    scenarios_dir: &Path,
    status_msg: &mut String,
) {
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new("Kaskat Senaryo, İki Eksen (SI/Imperial), Koşullu Dallanma & Formül Editörü")
                .size(16.0)
                .strong()
                .color(ACCENT_CYAN),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("🚀 Canlı Devreye Al").clicked() {
                match scenario.rebuild_caches() {
                    Ok(()) => {
                        engine.send(EngineCommand::SetCascadeScenario(Box::new(scenario.clone())));
                        *status_msg = format!("Senaryo derlendi ve devreye alındı: {}", scenario.name);
                    }
                    Err(e) => {
                        *status_msg = format!("Senaryo derleme hatası: {e}");
                    }
                }
            }
            if ui.button("💾 JSON Kaydet").clicked() {
                let _ = std::fs::create_dir_all(scenarios_dir);
                let slug = scenario
                    .name
                    .chars()
                    .map(|c| if c.is_alphanumeric() { c } else { '_' })
                    .collect::<String>();
                let path = scenarios_dir.join(format!("{slug}.json"));
                match serde_json::to_string_pretty(&scenario) {
                    Ok(txt) => {
                        if std::fs::write(&path, txt).is_ok() {
                            *status_msg = format!("Kaydedildi: {}", path.display());
                        }
                    }
                    Err(e) => *status_msg = e.to_string(),
                }
            }
        });
    });
    ui.separator();

    // Genel Senaryo Bilgileri + Loop Modu & Sayısı + Birim Sistemi + X/Y Eksen Tanımı
    card_frame().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label("Ad:");
            ui.add(egui::TextEdit::singleline(&mut scenario.name).desired_width(240.0));
            ui.separator();
            ui.label("Birim Sistemi:");
            for &sys in UnitSystem::ALL {
                if ui
                    .selectable_label(scenario.axis_config.unit_system == sys, sys.display_name())
                    .clicked()
                {
                    scenario.axis_config.switch_unit_system(sys);
                }
            }
            ui.separator();
            ui.label("Döngü (Loop):");
            let is_single = matches!(scenario.loop_mode, ScenarioLoopMode::SingleRun);
            let is_finite = matches!(scenario.loop_mode, ScenarioLoopMode::FiniteLoops { .. });
            let is_inf = matches!(scenario.loop_mode, ScenarioLoopMode::InfiniteLoop);
            if ui.selectable_label(is_single, "Tek Sefer").clicked() {
                scenario.loop_mode = ScenarioLoopMode::SingleRun;
            }
            if ui.selectable_label(is_finite, "N Loop").clicked() {
                scenario.loop_mode = ScenarioLoopMode::FiniteLoops { count: 5 };
            }
            if ui.selectable_label(is_inf, "Süresiz").clicked() {
                scenario.loop_mode = ScenarioLoopMode::InfiniteLoop;
            }
            if let ScenarioLoopMode::FiniteLoops { count } = &mut scenario.loop_mode {
                ui.add(egui::DragValue::new(count).range(1..=1_000_000).prefix("Loop Sayısı: "));
            }
        });

        ui.add_space(4.0);
        // Hızlı eksen hazır ayarları
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Hızlı Eksen Şablonu:").small().color(TEXT_MUTED));
            let sys = scenario.axis_config.unit_system;
            let presets: &[(&str, ScenarioDomainMode, PhysicalQuantity, Option<usize>, PhysicalQuantity, usize)] = &[
                ("Konum-Zaman", ScenarioDomainMode::PositionTime, PhysicalQuantity::Time, None, PhysicalQuantity::Position, 0),
                ("Kuvvet-Zaman", ScenarioDomainMode::ForceTime, PhysicalQuantity::Time, None, PhysicalQuantity::Force, 1),
                ("Konum-Kuvvet", ScenarioDomainMode::PositionForce, PhysicalQuantity::Position, Some(0), PhysicalQuantity::Force, 1),
                ("Basınç-Akış", ScenarioDomainMode::PositionForce, PhysicalQuantity::Flow, Some(2), PhysicalQuantity::Pressure, 3),
                ("Tork-Açı", ScenarioDomainMode::PositionForce, PhysicalQuantity::Angle, Some(0), PhysicalQuantity::Torque, 1),
                ("Gerilme-Strain", ScenarioDomainMode::PositionForce, PhysicalQuantity::Strain, Some(0), PhysicalQuantity::Stress, 1),
                ("Sıcaklık-Zaman", ScenarioDomainMode::PositionTime, PhysicalQuantity::Time, None, PhysicalQuantity::Temperature, 4),
            ];
            for (lbl, dom, xq, xch, yq, ych) in presets {
                if ui.small_button(*lbl).clicked() {
                    scenario.domain_badge = *dom;
                    scenario.axis_config = ScenarioAxisConfig {
                        unit_system: sys,
                        x_quantity: *xq,
                        x_unit: xq.default_unit_for(sys),
                        x_channel: *xch,
                        y_quantity: *yq,
                        y_unit: yq.default_unit_for(sys),
                        y_channel: *ych,
                    };
                }
            }
        });

        // Tam X/Y Ekseni (22 Fiziksel Büyüklük + Metrik/Imperial Birim Filtresi)
        let cur_sys = scenario.axis_config.unit_system;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("X Ekseni:").strong().color(ACCENT_CYAN));
            egui::ComboBox::from_id_salt("sc_x_qty")
                .selected_text(scenario.axis_config.x_quantity.display_name())
                .width(155.0)
                .show_ui(ui, |ui| {
                    for &q in PhysicalQuantity::ALL {
                        if ui
                            .selectable_label(scenario.axis_config.x_quantity == q, q.display_name())
                            .clicked()
                        {
                            scenario.axis_config.x_quantity = q;
                            scenario.axis_config.x_unit = q.default_unit_for(cur_sys);
                            if q == PhysicalQuantity::Time {
                                scenario.axis_config.x_channel = None;
                            } else if scenario.axis_config.x_channel.is_none() {
                                scenario.axis_config.x_channel = Some(0);
                            }
                        }
                    }
                });
            let x_units = scenario.axis_config.x_quantity.units_for_system(cur_sys);
            egui::ComboBox::from_id_salt("sc_x_unit")
                .selected_text(format!(
                    "{} ({})",
                    scenario.axis_config.x_unit.symbol(),
                    scenario.axis_config.x_unit.system().short_name()
                ))
                .width(105.0)
                .show_ui(ui, |ui| {
                    for &u in &x_units {
                        ui.selectable_value(
                            &mut scenario.axis_config.x_unit,
                            u,
                            format!("{} ({})", u.symbol(), u.system().short_name()),
                        );
                    }
                });
            let x_ch_lbl = match scenario.axis_config.x_channel {
                None => "Zaman (t)".to_string(),
                Some(ch) => format!("Kanal #{ch}"),
            };
            egui::ComboBox::from_id_salt("sc_x_ch")
                .selected_text(x_ch_lbl)
                .width(96.0)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut scenario.axis_config.x_channel, None, "Zaman (t)");
                    for ch in 0..12 {
                        ui.selectable_value(
                            &mut scenario.axis_config.x_channel,
                            Some(ch),
                            format!("Kanal #{ch}"),
                        );
                    }
                });

            ui.separator();

            ui.label(RichText::new("Y Ekseni:").strong().color(ACCENT_EMERALD));
            egui::ComboBox::from_id_salt("sc_y_qty")
                .selected_text(scenario.axis_config.y_quantity.display_name())
                .width(155.0)
                .show_ui(ui, |ui| {
                    for &q in PhysicalQuantity::ALL {
                        if ui
                            .selectable_label(scenario.axis_config.y_quantity == q, q.display_name())
                            .clicked()
                        {
                            scenario.axis_config.y_quantity = q;
                            scenario.axis_config.y_unit = q.default_unit_for(cur_sys);
                        }
                    }
                });
            let y_units = scenario.axis_config.y_quantity.units_for_system(cur_sys);
            egui::ComboBox::from_id_salt("sc_y_unit")
                .selected_text(format!(
                    "{} ({})",
                    scenario.axis_config.y_unit.symbol(),
                    scenario.axis_config.y_unit.system().short_name()
                ))
                .width(105.0)
                .show_ui(ui, |ui| {
                    for &u in &y_units {
                        ui.selectable_value(
                            &mut scenario.axis_config.y_unit,
                            u,
                            format!("{} ({})", u.symbol(), u.system().short_name()),
                        );
                    }
                });
            egui::ComboBox::from_id_salt("sc_y_ch")
                .selected_text(format!("Kanal #{}", scenario.axis_config.y_channel))
                .width(96.0)
                .show_ui(ui, |ui| {
                    for ch in 0..12 {
                        ui.selectable_value(
                            &mut scenario.axis_config.y_channel,
                            ch,
                            format!("Kanal #{ch}"),
                        );
                    }
                });
        });
    });

    ui.add_space(6.0);

    let stage_count = scenario.stages.len();

    ui.columns(2, |cols| {
        // Sol: Kaskat Adım Sırası & Paralel Kontrolcü Eylemleri
        cols[0].horizontal_wrapped(|ui| {
            ui.label(RichText::new("Kaskat Adımları").strong());
            if ui.button("+ Adım Ekle").clicked() {
                let n = scenario.stages.len() + 1;
                scenario.stages.push(CascadeStage::new(format!("Adım {n}")));
                state.selected_stage = scenario.stages.len() - 1;
            }
            if ui
                .add(
                    Button::new(
                        RichText::new("+ 🔀 Koşullu Dallanma Adımı (Eğer/Değilse)")
                            .color(Color32::BLACK)
                            .small(),
                    )
                    .fill(ACCENT_AMBER),
                )
                .clicked()
            {
                let n = scenario.stages.len() + 1;
                scenario
                    .stages
                    .push(CascadeStage::new_conditional_branch(format!(
                        "Koşul / Dallanma #{n}"
                    )));
                state.selected_stage = scenario.stages.len() - 1;
            }
        });
        if state.selected_stage >= scenario.stages.len() && !scenario.stages.is_empty() {
            state.selected_stage = scenario.stages.len() - 1;
        }
        cols[0].horizontal_wrapped(|ui| {
            for (i, st) in scenario.stages.iter().enumerate() {
                let prefix = if st.else_mode != ElseBranchMode::Disabled {
                    "🔀 "
                } else {
                    ""
                };
                if ui
                    .selectable_label(
                        state.selected_stage == i,
                        format!("#{} {prefix}{}", i + 1, st.name),
                    )
                    .clicked()
                {
                    state.selected_stage = i;
                    state.selected_action = 0;
                }
            }
        });

        let can_delete = scenario.stages.len() > 1;
        let mut delete_stage = false;
        let sel_stage_idx = state.selected_stage;

        if let Some(stage) = scenario.stages.get_mut(sel_stage_idx) {
            ScrollArea::vertical().id_salt("stage_editor_scroll").show(&mut cols[0], |ui| {
                card_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Adım Adı:");
                        ui.text_edit_singleline(&mut stage.name);
                        if can_delete && ui.small_button("🗑 Adımı Sil").clicked() {
                            delete_stage = true;
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Tahmini Süre (ETA):");
                        ui.add(egui::DragValue::new(&mut stage.nominal_duration_s).range(0.1..=3600.0).speed(0.1).suffix(" s"));
                        let mut has_to = stage.timeout_s.is_some();
                        if ui.checkbox(&mut has_to, "Zaman Aşımı Emniyeti").changed() {
                            stage.timeout_s = if has_to { Some(10.0) } else { None };
                        }
                        if let Some(to) = &mut stage.timeout_s {
                            ui.add(egui::DragValue::new(to).range(0.2..=3600.0).speed(0.5).suffix(" s"));
                        }
                    });

                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Eşzamanlı Kontrolcü Eylemleri").strong().color(ACCENT_EMERALD));
                        if ui.small_button("+ Kontrolcü Eylemi").clicked() {
                            stage.actions.push((0, StageAction::ConstantTarget(0.0)));
                            state.selected_action = stage.actions.len() - 1;
                        }
                    });

                    let mut rm_act = None;
                    for (aidx, (ctrl_id, action)) in stage.actions.iter_mut().enumerate() {
                        ui.group(|ui| {
                            ui.horizontal_wrapped(|ui| {
                                if ui.selectable_label(state.selected_action == aidx, format!("Eylem {}", aidx + 1)).clicked() {
                                    state.selected_action = aidx;
                                }
                                let cname = controllers
                                    .iter()
                                    .find(|c| c.id == *ctrl_id)
                                    .map(|c| c.name.as_str())
                                    .unwrap_or("Kontrolcü");
                                egui::ComboBox::from_id_salt(("act_ctrl", sel_stage_idx, aidx))
                                    .selected_text(cname)
                                    .show_ui(ui, |ui| {
                                        for c in controllers {
                                            ui.selectable_value(ctrl_id, c.id, &c.name);
                                        }
                                    });
                                egui::ComboBox::from_id_salt(("act_kind", sel_stage_idx, aidx))
                                    .selected_text(action.kind_name())
                                    .show_ui(ui, |ui| {
                                        if ui.selectable_label(matches!(action, StageAction::HoldCurrent), "Mevcut Değeri Tut").clicked() {
                                            *action = StageAction::HoldCurrent;
                                        }
                                        if ui.selectable_label(matches!(action, StageAction::ConstantTarget(_)), "Sabit Hedef").clicked() {
                                            *action = StageAction::ConstantTarget(20.0);
                                        }
                                        if ui.selectable_label(matches!(action, StageAction::RampTo { .. }), "Rampa").clicked() {
                                            *action = StageAction::RampTo { target: 30.0, duration_s: 0.5 };
                                        }
                                        if ui.selectable_label(matches!(action, StageAction::SCurveTo { .. }), "S-Curve").clicked() {
                                            *action = StageAction::SCurveTo { target: 40.0, max_vel: 50.0, max_acc: 150.0, max_jerk: 800.0 };
                                        }
                                        if ui.selectable_label(matches!(action, StageAction::FollowCurve { curve: CurveSource::Table(_), .. }), "Tablo Eğrisi").clicked() {
                                            *action = StageAction::FollowCurve { curve: CurveSource::Table(TableProfile::default()), indep: ActionIndepVar::StageTime };
                                        }
                                        if ui.selectable_label(matches!(action, StageAction::FollowCurve { curve: CurveSource::Formula(_), .. }), "Matematiksel Formül").clicked() {
                                            *action = StageAction::FollowCurve { curve: CurveSource::Formula(state.new_formula_expr.clone()), indep: ActionIndepVar::StageTime };
                                        }
                                        if ui.selectable_label(matches!(action, StageAction::SafeIdle), "Güvenli Boşta").clicked() {
                                            *action = StageAction::SafeIdle;
                                        }
                                    });
                                if ui.small_button("✖").clicked() {
                                    rm_act = Some(aidx);
                                }
                            });

                            match action {
                                StageAction::ConstantTarget(v) => {
                                    ui.add(egui::DragValue::new(v).speed(0.5).prefix("Hedef: "));
                                }
                                StageAction::RampTo { target, duration_s } => {
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(target).speed(0.5).prefix("Hedef: "));
                                        ui.add(egui::DragValue::new(duration_s).range(0.05..=600.0).speed(0.1).prefix("Süre(s): "));
                                    });
                                }
                                StageAction::SCurveTo { target, max_vel, max_acc, max_jerk } => {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.add(egui::DragValue::new(target).prefix("Hedef:"));
                                        ui.add(egui::DragValue::new(max_vel).prefix("V:"));
                                        ui.add(egui::DragValue::new(max_acc).prefix("A:"));
                                        ui.add(egui::DragValue::new(max_jerk).prefix("J:"));
                                    });
                                }
                                StageAction::FollowCurve { curve, indep } => {
                                    ui.horizontal(|ui| {
                                        ui.label("Bağımsız Değ.:");
                                        egui::ComboBox::from_id_salt(("indep", sel_stage_idx, aidx))
                                            .selected_text(indep.display_name())
                                            .show_ui(ui, |ui| {
                                                ui.selectable_value(indep, ActionIndepVar::StageTime, "Adım Zamanı (t)");
                                                ui.selectable_value(indep, ActionIndepVar::TotalTime, "Toplam Süre");
                                                ui.selectable_value(indep, ActionIndepVar::ChannelValue(0), "Silindir A Konum (x)");
                                                ui.selectable_value(indep, ActionIndepVar::ChannelValue(1), "Silindir C Kuvvet (f)");
                                            });
                                    });
                                    match curve {
                                        CurveSource::Formula(expr) => {
                                            ui.text_edit_singleline(expr);
                                            match CompiledFormula::compile(expr) {
                                                Ok(cf) => ui.label(RichText::new(format!("✓ Geçerli ({} işlem, sıfır tahsisat)", cf.op_count())).small().color(ACCENT_EMERALD)),
                                                Err(e) => ui.label(RichText::new(format!("✖ {e}")).small().color(ACCENT_RED)),
                                            };
                                            ui.horizontal_wrapped(|ui| {
                                                for snip in ["sin(2*pi*0.5*t)", "clamp(x,0,40)", "if(t<2,10*t,20)", "s_curve(t/2)*40"] {
                                                    if ui.small_button(snip).clicked() {
                                                        *expr = snip.into();
                                                    }
                                                }
                                            });
                                        }
                                        CurveSource::Table(tbl) => {
                                            ui.horizontal_wrapped(|ui| {
                                                egui::ComboBox::from_id_salt(("t_int", sel_stage_idx, aidx))
                                                    .selected_text(tbl.interp.display_name())
                                                    .show_ui(ui, |ui| {
                                                        ui.selectable_value(&mut tbl.interp, TableInterpMode::StepHold, "Adım Tutma");
                                                        ui.selectable_value(&mut tbl.interp, TableInterpMode::Linear, "Doğrusal");
                                                        ui.selectable_value(&mut tbl.interp, TableInterpMode::MonotoneCubicPchip, "PCHIP Kübik");
                                                    });
                                                egui::ComboBox::from_id_salt(("t_rep", sel_stage_idx, aidx))
                                                    .selected_text(tbl.repeat.display_name())
                                                    .show_ui(ui, |ui| {
                                                        ui.selectable_value(&mut tbl.repeat, TableRepeatMode::OnceHoldLast, "Tek Sefer");
                                                        ui.selectable_value(&mut tbl.repeat, TableRepeatMode::Loop, "Döngü");
                                                        ui.selectable_value(&mut tbl.repeat, TableRepeatMode::PingPong, "Git-Gel");
                                                    });
                                            });
                                            ui.add(egui::TextEdit::multiline(&mut state.csv_import_buf).desired_rows(3));
                                            if ui.small_button("CSV/Tablo Yapıştır & Uygula").clicked() {
                                                match tbl.parse_csv(&state.csv_import_buf) {
                                                    Ok(n) => state.csv_msg = format!("✓ {n} nokta yüklendi"),
                                                    Err(e) => state.csv_msg = format!("✖ {e}"),
                                                }
                                            }
                                            if !state.csv_msg.is_empty() {
                                                ui.label(RichText::new(&state.csv_msg).small().color(ACCENT_AMBER));
                                            }
                                        }
                                        CurveSource::Waveform(w) => {
                                            if let WaveformKind::Sine { offset, amplitude, freq_hz, .. } = w {
                                                ui.horizontal(|ui| {
                                                    ui.add(egui::DragValue::new(offset).prefix("Ofset:"));
                                                    ui.add(egui::DragValue::new(amplitude).prefix("Genlik:"));
                                                    ui.add(egui::DragValue::new(freq_hz).prefix("Hz:"));
                                                });
                                            }
                                        }
                                    }
                                }
                                _ => {}
                            }
                        });
                    }
                    if let Some(rm) = rm_act {
                        stage.actions.remove(rm);
                    }

                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Geçiş Koşulları:").strong().color(ACCENT_AMBER));
                        egui::ComboBox::from_id_salt(("combine", sel_stage_idx))
                            .selected_text(stage.combine.display_name())
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut stage.combine, LogicCombine::AllAnd, "VE (AND)");
                                ui.selectable_value(&mut stage.combine, LogicCombine::AnyOr, "VEYA (OR)");
                            });
                        if ui.small_button("+ Hedefe Ulaşınca").clicked() {
                            stage.conditions.push(TransitionCondition::ControllerTargetReached {
                                controller_id: 0,
                                target: 40.0,
                                tolerance: 1.0,
                                dwell_ms: 80.0,
                            });
                        }
                        if ui.small_button("+ Sensör Koşulu").clicked() {
                            stage.conditions.push(TransitionCondition::SensorCondition {
                                channel_id: 1,
                                op: CompareOp::GreaterOrEqual,
                                target: 15.0,
                                dwell_ms: 50.0,
                            });
                        }
                        if ui.small_button("+ Süre").clicked() {
                            stage.conditions.push(TransitionCondition::StageDuration { seconds: 1.5 });
                        }
                    });
                    let mut rm_cond = None;
                    for (ci, cond) in stage.conditions.iter_mut().enumerate() {
                        ui.horizontal_wrapped(|ui| {
                            match cond {
                                TransitionCondition::ControllerTargetReached {
                                    controller_id,
                                    target,
                                    tolerance,
                                    dwell_ms,
                                } => {
                                    ui.label("Kontrolcü:");
                                    ui.add(egui::DragValue::new(controller_id).range(0..=7));
                                    ui.add(egui::DragValue::new(target).prefix("Hedef:"));
                                    ui.add(egui::DragValue::new(tolerance).prefix("±Tol:"));
                                    ui.add(egui::DragValue::new(dwell_ms).prefix("Bekle:").suffix(" ms"));
                                }
                                TransitionCondition::SensorCondition {
                                    channel_id,
                                    op,
                                    target,
                                    dwell_ms,
                                } => {
                                    ui.label("Sensör:");
                                    ui.add(egui::DragValue::new(channel_id).range(0..=63).prefix("Ch"));
                                    egui::ComboBox::from_id_salt(("sc_op", sel_stage_idx, ci))
                                        .selected_text(op.display_name())
                                        .width(96.0)
                                        .show_ui(ui, |ui| {
                                            ui.selectable_value(op, CompareOp::GreaterOrEqual, ">=");
                                            ui.selectable_value(op, CompareOp::LessOrEqual, "<=");
                                            if ui
                                                .selectable_label(
                                                    matches!(op, CompareOp::InTolerance { .. }),
                                                    "Hedef ± Tol",
                                                )
                                                .clicked()
                                            {
                                                *op = CompareOp::InTolerance { tolerance: 1.0 };
                                            }
                                        });
                                    ui.add(egui::DragValue::new(target).speed(0.5).prefix("Değer:"));
                                    if let CompareOp::InTolerance { tolerance } = op {
                                        ui.add(
                                            egui::DragValue::new(tolerance)
                                                .range(0.001..=1000.0)
                                                .speed(0.1)
                                                .prefix("±Tol:"),
                                        );
                                    }
                                    ui.add(
                                        egui::DragValue::new(dwell_ms)
                                            .range(0.0..=60_000.0)
                                            .speed(10.0)
                                            .prefix("Bekle:")
                                            .suffix(" ms"),
                                    );
                                }
                                TransitionCondition::StageDuration { seconds } => {
                                    ui.add(egui::DragValue::new(seconds).range(0.05..=3600.0).speed(0.1).prefix("Adım Süresi >= ").suffix(" s"));
                                }
                            }
                            if ui.small_button("✖").clicked() {
                                rm_cond = Some(ci);
                            }
                        });
                    }
                    if let Some(rc) = rm_cond {
                        stage.conditions.remove(rc);
                    }

                    // Koşullu Dallanma (EĞER / DEĞİLSE) Kartı
                    ui.separator();
                    ui.group(|ui| {
                        ui.label(
                            RichText::new("🔀 Koşullu Dallanma (EĞER / DEĞİLSE)")
                                .strong()
                                .color(ACCENT_VIOLET),
                        );
                        ui.label(
                            RichText::new("Koşul sağlanırsa 'EĞER DOĞRUYSA' hedefine, aksi halde seçilen modda 'DEĞİLSE' hedefine atlar.")
                                .small()
                                .color(TEXT_MUTED),
                        );
                        draw_jump_target_picker(
                            ui,
                            ("on_true", sel_stage_idx),
                            "EĞER DOĞRUYSA →",
                            &mut stage.on_true,
                            stage_count,
                        );
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new("Değilse Modu:").strong());
                            egui::ComboBox::from_id_salt(("else_mode", sel_stage_idx))
                                .selected_text(stage.else_mode.display_name())
                                .width(190.0)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut stage.else_mode,
                                        ElseBranchMode::Disabled,
                                        ElseBranchMode::Disabled.display_name(),
                                    );
                                    ui.selectable_value(
                                        &mut stage.else_mode,
                                        ElseBranchMode::ImmediateCheck,
                                        ElseBranchMode::ImmediateCheck.display_name(),
                                    );
                                    if ui
                                        .selectable_label(
                                            matches!(stage.else_mode, ElseBranchMode::AfterDuration { .. }),
                                            "Süre Dolunca (s)",
                                        )
                                        .clicked()
                                    {
                                        stage.else_mode =
                                            ElseBranchMode::AfterDuration { check_after_s: 1.0 };
                                    }
                                    ui.selectable_value(
                                        &mut stage.else_mode,
                                        ElseBranchMode::OnTimeout,
                                        ElseBranchMode::OnTimeout.display_name(),
                                    );
                                });
                            if let ElseBranchMode::AfterDuration { check_after_s } =
                                &mut stage.else_mode
                            {
                                ui.add(
                                    egui::DragValue::new(check_after_s)
                                        .range(0.05..=3600.0)
                                        .speed(0.1)
                                        .prefix("Süre:")
                                        .suffix(" s"),
                                );
                            }
                        });
                        if stage.else_mode != ElseBranchMode::Disabled {
                            draw_jump_target_picker(
                                ui,
                                ("on_false", sel_stage_idx),
                                "DEĞİLSE →",
                                &mut stage.on_false,
                                stage_count,
                            );
                        }
                    });
                });
            });
        }
        if delete_stage {
            scenario.stages.remove(state.selected_stage);
            state.selected_stage = 0;
        }

        // Sağ: Seçili Formül / Tablo / S-Curve Canlı Önizleme Grafiği
        cols[1].horizontal(|ui| {
            ui.label(RichText::new("Eğri Önizleme Grafiği").strong());
            ui.add(
                egui::DragValue::new(&mut state.preview_domain_max)
                    .range(0.5..=200.0)
                    .prefix("Önizleme Aralığı: "),
            );
        });
        let x_label = format!(
            "{} ({})",
            scenario.axis_config.x_quantity.display_name(),
            scenario.axis_config.x_unit.symbol()
        );
        let y_label = format!(
            "{} ({})",
            scenario.axis_config.y_quantity.display_name(),
            scenario.axis_config.y_unit.symbol()
        );
        let preview_pts = build_action_preview(
            scenario,
            state.selected_stage,
            state.selected_action,
            state.preview_domain_max,
        );
        Plot::new("scenario_curve_preview")
            .height(cols[1].available_height().max(300.0))
            .legend(Legend::default())
            .x_axis_label(x_label)
            .y_axis_label(y_label)
            .show(&mut cols[1], |plot_ui| {
                plot_ui.line(
                    Line::new("Seçili Eylem Profili", PlotPoints::new(preview_pts))
                        .color(ACCENT_CYAN)
                        .width(2.2),
                );
            });
    });
}

fn build_action_preview(
    scenario: &CascadeScenario,
    stage_idx: usize,
    action_idx: usize,
    u_max: f64,
) -> Vec<[f64; 2]> {
    let mut pts = Vec::with_capacity(201);
    let Some(stage) = scenario.stages.get(stage_idx) else {
        return pts;
    };
    let Some((_, action)) = stage.actions.get(action_idx) else {
        return pts;
    };
    for i in 0..=200 {
        let u = (i as f64 / 200.0) * u_max;
        let y = match action {
            StageAction::HoldCurrent | StageAction::SafeIdle => 0.0,
            StageAction::ConstantTarget(v) => *v,
            StageAction::RampTo { target, duration_s } => {
                target * (u / duration_s.max(1e-4)).clamp(0.0, 1.0)
            }
            StageAction::SCurveTo {
                target,
                max_vel,
                max_acc,
                max_jerk,
            } => {
                core_engine::eval_scurve_7seg(0.0, *target, *max_vel, *max_acc, *max_jerk, false, u)
                    .value
            }
            StageAction::FollowCurve { curve, indep } => match curve {
                CurveSource::Waveform(w) => w.eval(u).value,
                CurveSource::Table(t) => t.eval(u).0.value,
                CurveSource::Formula(expr) => CompiledFormula::compile(expr)
                    .map(|cf| {
                        let vars = match indep {
                            ActionIndepVar::ChannelValue(0) => FormulaVars {
                                x: u,
                                ..Default::default()
                            },
                            ActionIndepVar::ChannelValue(1) => FormulaVars {
                                f: u,
                                ..Default::default()
                            },
                            _ => FormulaVars {
                                t: u,
                                ..Default::default()
                            },
                        };
                        cf.eval(vars)
                    })
                    .unwrap_or(0.0),
            },
        };
        pts.push([u, y]);
    }
    pts
}
