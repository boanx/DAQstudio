use crate::decimation::TelemetryHistory;
use crate::theme::*;
use core_engine::{
    fit_least_squares, CalibrationMethod, ChannelCalibration, ControllerConfig, DeviceConfig,
    ElectricalPreset, EngineCommand, MeasurementUnit, PhysicalQuantity, RtEngineHandle, UnitSystem,
};
use egui::{RichText, ScrollArea, Ui};
use egui_plot::{HLine, Legend, Line, Plot, PlotPoints, Points};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CalibSubTab {
    #[default]
    Sensors,
    Controllers,
}

pub struct CalibrationViewState {
    pub sub_tab: CalibSubTab,
    pub selected_channel: usize,
    pub poly_degree: usize,
    pub last_fit_msg: String,
    pub new_pt_raw: f64,
    pub new_pt_phys: f64,
    pub convert_target_unit: Option<MeasurementUnit>,
}

impl Default for CalibrationViewState {
    fn default() -> Self {
        Self {
            sub_tab: CalibSubTab::Sensors,
            selected_channel: 0,
            poly_degree: 2,
            last_fit_msg: String::new(),
            new_pt_raw: 0.0,
            new_pt_phys: 0.0,
            convert_target_unit: None,
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show_calibration_view(
    ui: &mut Ui,
    state: &mut CalibrationViewState,
    engine: &RtEngineHandle,
    history: &TelemetryHistory,
    calibrations: &mut Vec<ChannelCalibration>,
    controllers: &mut Vec<ControllerConfig>,
    devices: &[DeviceConfig],
    unit_system: &mut UnitSystem,
    config_dir: &Path,
    status_msg: &mut String,
) {
    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(
            &mut state.sub_tab,
            CalibSubTab::Sensors,
            "Sensör Kanalları (V / mA / Ω Kalibrasyon & Emniyet Aralığı)",
        );
        ui.selectable_value(
            &mut state.sub_tab,
            CalibSubTab::Controllers,
            "Kontrolcü Emniyet Limitleri & Cihaz Eşleme",
        );
        ui.separator();
        ui.label("Birim Sistemi:");
        for &sys in UnitSystem::ALL {
            ui.selectable_value(unit_system, sys, sys.display_name());
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.button("💾 Kaydet & Uygula").clicked() {
                for c in calibrations.iter_mut() {
                    c.rebuild_cache();
                }
                let _ = save_channels_toml(config_dir, calibrations);
                let _ = save_controllers_toml(config_dir, controllers);
                engine.send(EngineCommand::SetChannelCalibrations(calibrations.clone()));
                engine.send(EngineCommand::SetControllers(controllers.clone()));
                *status_msg = "Kalibrasyon ve emniyet limitleri kaydedildi ve devreye alındı.".into();
            }
        });
    });
    ui.separator();

    match state.sub_tab {
        CalibSubTab::Sensors => {
            show_sensors_tab(ui, state, history, calibrations, *unit_system, status_msg);
        }
        CalibSubTab::Controllers => {
            show_controllers_safety_tab(ui, controllers, devices);
        }
    }
}

fn show_sensors_tab(
    ui: &mut Ui,
    state: &mut CalibrationViewState,
    history: &TelemetryHistory,
    calibrations: &mut [ChannelCalibration],
    unit_system: UnitSystem,
    status_msg: &mut String,
) {
    ui.columns(3, |cols| {
        // Sol: Kanal listesi
        cols[0].label(RichText::new("Sensör & Çıkış Kanalları").strong());
        ScrollArea::vertical().id_salt("cal_ch_list").show(&mut cols[0], |ui| {
            for (i, ch) in calibrations.iter().enumerate() {
                let sel = state.selected_channel == i;
                let lbl = format!(
                    "Ch{} {} [{} | {}]",
                    ch.channel_id,
                    ch.name,
                    ch.unit.symbol(),
                    ch.electrical.raw_unit_symbol()
                );
                if ui.selectable_label(sel, lbl).clicked() {
                    state.selected_channel = i;
                    state.convert_target_unit = None;
                }
            }
        });

        let Some(cal) = calibrations.get_mut(state.selected_channel) else {
            return;
        };
        let live_raw = history
            .latest
            .channels_raw
            .get(cal.channel_id)
            .copied()
            .unwrap_or(0.0);
        let live_eng = history
            .latest
            .channels_eng
            .get(cal.channel_id)
            .copied()
            .unwrap_or(0.0);

        // Orta: Büyüklük, Birim, Elektriksel Aralık, Yöntem ve Emniyet Limiti
        ScrollArea::vertical().id_salt("cal_editor").show(&mut cols[1], |ui| {
            card_frame().show(ui, |ui| {
                ui.label(
                    RichText::new(format!(
                        "Büyüklük ve Birim ({} — 22 Büyüklük)",
                        unit_system.short_name()
                    ))
                    .strong()
                    .color(ACCENT_CYAN),
                );
                ui.text_edit_singleline(&mut cal.name);

                ui.horizontal(|ui| {
                    ui.label("Fiziksel Büyüklük:");
                    egui::ComboBox::from_id_salt("cal_qty")
                        .selected_text(cal.quantity.display_name())
                        .show_ui(ui, |ui| {
                            for &q in PhysicalQuantity::ALL {
                                if ui
                                    .selectable_label(cal.quantity == q, q.display_name())
                                    .clicked()
                                {
                                    cal.quantity = q;
                                    cal.unit = q.default_unit_for(unit_system);
                                    state.convert_target_unit = Some(cal.unit);
                                }
                            }
                        });
                });

                let filtered_units = cal.quantity.units_for_system(unit_system);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Mühendislik Birimi:");
                    egui::ComboBox::from_id_salt("cal_unit")
                        .selected_text(format!(
                            "{} ({})",
                            cal.unit.symbol(),
                            cal.unit.system().short_name()
                        ))
                        .show_ui(ui, |ui| {
                            for &u in &filtered_units {
                                if ui
                                    .selectable_label(
                                        cal.unit == u,
                                        format!("{} ({})", u.symbol(), u.system().short_name()),
                                    )
                                    .clicked()
                                {
                                    cal.unit = u;
                                }
                            }
                        });
                });

                // Tek tıkla Birim Dönüştür (Metrik <-> Imperial dahil)
                let all_units = cal.quantity.supported_units();
                let target_u = state
                    .convert_target_unit
                    .filter(|u| all_units.contains(u))
                    .unwrap_or_else(|| {
                        if cal.unit.system() == UnitSystem::Imperial {
                            cal.quantity.default_unit_for(UnitSystem::Metric)
                        } else {
                            cal.quantity.default_unit_for(UnitSystem::Imperial)
                        }
                    });
                state.convert_target_unit = Some(target_u);

                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Dönüştür →").small().color(TEXT_MUTED));
                    egui::ComboBox::from_id_salt("cal_conv_target")
                        .selected_text(target_u.symbol())
                        .width(90.0)
                        .show_ui(ui, |ui| {
                            for &u in all_units {
                                ui.selectable_value(
                                    &mut state.convert_target_unit,
                                    Some(u),
                                    format!("{} ({})", u.symbol(), u.system().short_name()),
                                );
                            }
                        });
                    if ui.small_button("🔄 Birim Dönüştür").clicked() {
                        if let Some(to) = state.convert_target_unit {
                            let from = cal.unit;
                            if from != to {
                                cal.operating_min =
                                    MeasurementUnit::convert_value(cal.operating_min, from, to);
                                cal.operating_max =
                                    MeasurementUnit::convert_value(cal.operating_max, from, to);
                                match &mut cal.method {
                                    CalibrationMethod::TwoPointLinear {
                                        phys_1, phys_2, ..
                                    } => {
                                        *phys_1 =
                                            MeasurementUnit::convert_value(*phys_1, from, to);
                                        *phys_2 =
                                            MeasurementUnit::convert_value(*phys_2, from, to);
                                    }
                                    CalibrationMethod::MultiPointTable { points, .. } => {
                                        for (_, p) in points.iter_mut() {
                                            *p = MeasurementUnit::convert_value(*p, from, to);
                                        }
                                    }
                                    _ => {}
                                }
                                cal.unit = to;
                                cal.rebuild_cache();
                                *status_msg = format!(
                                    "{} birimi {} → {} olarak dönüştürüldü.",
                                    cal.name,
                                    from.symbol(),
                                    to.symbol()
                                );
                            }
                        }
                    }
                });

                ui.horizontal(|ui| {
                    ui.label("Elektriksel Giriş:");
                    egui::ComboBox::from_id_salt("cal_elec")
                        .selected_text(cal.electrical.display_name())
                        .show_ui(ui, |ui| {
                            for preset in ElectricalPreset::standard_presets() {
                                if ui
                                    .selectable_label(
                                        cal.electrical.display_name() == preset.display_name(),
                                        preset.display_name(),
                                    )
                                    .clicked()
                                {
                                    cal.electrical = preset;
                                }
                            }
                        });
                });

                ui.separator();
                ui.label(
                    RichText::new(format!(
                        "Canlı Okuma: {:.4} {}  →  {:.3} {}",
                        live_raw,
                        cal.electrical.raw_unit_symbol(),
                        live_eng,
                        cal.unit.symbol()
                    ))
                    .color(ACCENT_EMERALD)
                    .strong(),
                );
                ui.horizontal(|ui| {
                    if ui.button("Sıfırla (Tare)").clicked() {
                        cal.tare_at_raw(live_raw);
                    }
                    if ui.button("Tare Temizle").clicked() {
                        cal.clear_tare();
                    }
                    ui.label(format!("Ofset: {:.3}", cal.tare_offset));
                });

                ui.separator();
                ui.label(RichText::new("Kalibrasyon Yöntemi").strong().color(ACCENT_CYAN));
                ui.horizontal_wrapped(|ui| {
                    let cur_kind = std::mem::discriminant(&cal.method);
                    let linear_d = std::mem::discriminant(&CalibrationMethod::TwoPointLinear {
                        raw_1: 0.0,
                        phys_1: 0.0,
                        raw_2: 1.0,
                        phys_2: 1.0,
                    });
                    if ui.selectable_label(cur_kind == linear_d, "2-Nokta Doğrusal").clicked() {
                        let (r1, r2) = cal.electrical.raw_range();
                        cal.method = CalibrationMethod::TwoPointLinear {
                            raw_1: r1,
                            phys_1: 0.0,
                            raw_2: r2,
                            phys_2: 100.0,
                        };
                    }
                    let tbl_d = std::mem::discriminant(&CalibrationMethod::MultiPointTable {
                        points: Vec::new(),
                        use_cubic_pchip: true,
                    });
                    if ui.selectable_label(cur_kind == tbl_d, "Çok Noktalı Tablo").clicked() {
                        let (r1, r2) = cal.electrical.raw_range();
                        cal.method = CalibrationMethod::MultiPointTable {
                            points: vec![(r1, 0.0), (0.5 * (r1 + r2), 50.0), (r2, 100.0)],
                            use_cubic_pchip: true,
                        };
                    }
                    let rtd_d = std::mem::discriminant(&CalibrationMethod::RtdCallendarVanDusen {
                        r0_ohm: 100.0,
                    });
                    if ui.selectable_label(cur_kind == rtd_d, "RTD IEC 60751").clicked() {
                        cal.method = CalibrationMethod::RtdCallendarVanDusen { r0_ohm: 100.0 };
                    }
                });

                let mut pending_method: Option<CalibrationMethod> = None;
                match &mut cal.method {
                    CalibrationMethod::TwoPointLinear {
                        raw_1,
                        phys_1,
                        raw_2,
                        phys_2,
                    } => {
                        ui.horizontal(|ui| {
                            ui.label("Nokta 1:");
                            ui.add(
                                egui::DragValue::new(raw_1)
                                    .speed(0.05)
                                    .suffix(cal.electrical.raw_unit_symbol()),
                            );
                            ui.label("→");
                            ui.add(
                                egui::DragValue::new(phys_1)
                                    .speed(0.5)
                                    .suffix(cal.unit.symbol()),
                            );
                            if ui.button("Yakala").clicked() {
                                *raw_1 = live_raw;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Nokta 2:");
                            ui.add(
                                egui::DragValue::new(raw_2)
                                    .speed(0.05)
                                    .suffix(cal.electrical.raw_unit_symbol()),
                            );
                            ui.label("→");
                            ui.add(
                                egui::DragValue::new(phys_2)
                                    .speed(0.5)
                                    .suffix(cal.unit.symbol()),
                            );
                            if ui.button("Yakala").clicked() {
                                *raw_2 = live_raw;
                            }
                        });
                    }
                    CalibrationMethod::MultiPointTable {
                        points,
                        use_cubic_pchip,
                    } => {
                        ui.checkbox(use_cubic_pchip, "Yumuşak Kübik (PCHIP) Enterpolasyon");
                        let mut remove_idx = None;
                        for (idx, (r, p)) in points.iter_mut().enumerate() {
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::DragValue::new(r)
                                        .speed(0.05)
                                        .suffix(cal.electrical.raw_unit_symbol()),
                                );
                                ui.label("→");
                                ui.add(
                                    egui::DragValue::new(p)
                                        .speed(0.5)
                                        .suffix(cal.unit.symbol()),
                                );
                                if ui.small_button("✖").clicked() {
                                    remove_idx = Some(idx);
                                }
                            });
                        }
                        if let Some(rm) = remove_idx {
                            if points.len() > 2 {
                                points.remove(rm);
                            }
                        }
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut state.new_pt_raw).prefix("Ham:"));
                            ui.add(egui::DragValue::new(&mut state.new_pt_phys).prefix("Değer:"));
                            if ui.button("+ Ekle").clicked() {
                                points.push((state.new_pt_raw, state.new_pt_phys));
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Polinom Derecesi:");
                            ui.add(egui::DragValue::new(&mut state.poly_degree).range(1..=3));
                            if ui.button("Polinom Uydur").clicked() {
                                match fit_least_squares(points, state.poly_degree) {
                                    Ok((coeffs, r2)) => {
                                        state.last_fit_msg = format!("Uyduruldu (R² = {r2:.6})");
                                        pending_method = Some(CalibrationMethod::Polynomial {
                                            coeffs,
                                            degree: state.poly_degree as u8,
                                            r_squared: r2,
                                        });
                                    }
                                    Err(e) => state.last_fit_msg = e,
                                }
                            }
                        });
                        if !state.last_fit_msg.is_empty() {
                            ui.label(
                                RichText::new(&state.last_fit_msg)
                                    .small()
                                    .color(ACCENT_AMBER),
                            );
                        }
                    }
                    CalibrationMethod::Polynomial {
                        coeffs,
                        degree,
                        r_squared,
                    } => {
                        ui.label(format!("Derece: {degree}  |  R² = {r_squared:.6}"));
                        ui.label(format!(
                            "y = {:.4} + {:.4}x + {:.4}x² + {:.4}x³",
                            coeffs[0], coeffs[1], coeffs[2], coeffs[3]
                        ));
                    }
                    CalibrationMethod::RtdCallendarVanDusen { r0_ohm } => {
                        ui.horizontal(|ui| {
                            ui.label("R₀ (0°C Direnci):");
                            ui.add(egui::DragValue::new(r0_ohm).speed(1.0).suffix(" Ω"));
                        });
                        ui.label(
                            RichText::new("IEC 60751: PT100 = 100 Ω, PT1000 = 1000 Ω")
                                .small()
                                .color(TEXT_MUTED),
                        );
                    }
                }
                if let Some(m) = pending_method {
                    cal.method = m;
                }

                ui.separator();
                ui.label(
                    RichText::new("🛡 Sensör Çalışma Aralığı Emniyet Limitleri")
                        .strong()
                        .color(ACCENT_AMBER),
                );
                ui.checkbox(&mut cal.safety_enabled, "Emniyet Zarfı Aktif");
                ui.horizontal(|ui| {
                    ui.label("Alt Limit:");
                    ui.add(
                        egui::DragValue::new(&mut cal.operating_min)
                            .speed(0.5)
                            .suffix(cal.unit.symbol()),
                    );
                    ui.label("Üst Limit:");
                    ui.add(
                        egui::DragValue::new(&mut cal.operating_max)
                            .speed(0.5)
                            .suffix(cal.unit.symbol()),
                    );
                });
                ui.checkbox(
                    &mut cal.auto_stop_on_out_of_range,
                    "Aralık Dışına Çıkınca Sistemi Otomatik Durdur",
                );
                ui.checkbox(
                    &mut cal.auto_stop_on_wire_break,
                    "Kablo Kopukluğunda (4..20mA / RTD) Otomatik Durdur",
                );
            });
        });

        // Sağ: Canlı Kalibrasyon Eğrisi + Emniyet Limit Çizgileri
        cols[2].label(RichText::new("Canlı Kalibrasyon Eğrisi").strong());
        let (r_lo, r_hi) = cal.electrical.raw_range();
        let mut curve_pts = Vec::with_capacity(101);
        for k in 0..=100 {
            let r = r_lo + (r_hi - r_lo) * (k as f64 / 100.0);
            let (e, _) = cal.apply_raw_to_eng(r);
            curve_pts.push([r, e]);
        }
        Plot::new("calib_curve_plot")
            .height(cols[2].available_height().max(260.0))
            .legend(Legend::default())
            .x_axis_label(format!(
                "Elektriksel Sinyal ({})",
                cal.electrical.raw_unit_symbol()
            ))
            .y_axis_label(format!("Fiziksel Değer ({})", cal.unit.symbol()))
            .show(&mut cols[2], |plot_ui| {
                plot_ui.line(
                    Line::new("Kalibrasyon Eğrisi", PlotPoints::new(curve_pts))
                        .color(ACCENT_CYAN)
                        .width(2.2),
                );
                if cal.safety_enabled {
                    plot_ui.hline(
                        HLine::new("Üst Emniyet Limiti", cal.operating_max).color(ACCENT_RED),
                    );
                    plot_ui.hline(
                        HLine::new("Alt Emniyet Limiti", cal.operating_min).color(ACCENT_RED),
                    );
                }
                plot_ui.points(
                    Points::new(
                        "Canlı Çalışma Noktası",
                        PlotPoints::new(vec![[live_raw, live_eng]]),
                    )
                    .color(ACCENT_EMERALD)
                    .radius(6.0),
                );
            });
    });
}

fn show_controllers_safety_tab(
    ui: &mut Ui,
    controllers: &mut [ControllerConfig],
    devices: &[DeviceConfig],
) {
    ScrollArea::vertical().show(ui, |ui| {
        for c in controllers.iter_mut() {
            card_frame().show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut c.enabled, "");
                    ui.label(
                        RichText::new(format!(
                            "Kontrolcü #{}: {} ({})",
                            c.id,
                            c.name,
                            c.unit.symbol()
                        ))
                        .size(16.0)
                        .strong()
                        .color(ACCENT_CYAN),
                    );
                    ui.separator();
                    ui.label("Bağlı Cihaz:");
                    let cur_dev_label = devices
                        .iter()
                        .find(|d| d.device_index == c.device_index)
                        .map(|d| format!("#{} {}", d.device_index, d.name))
                        .unwrap_or_else(|| format!("Cihaz #{}", c.device_index));
                    egui::ComboBox::from_id_salt(("ctrl_dev_assign", c.id))
                        .selected_text(cur_dev_label)
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            for d in devices {
                                ui.selectable_value(
                                    &mut c.device_index,
                                    d.device_index,
                                    format!("#{} {} (Ch+{})", d.device_index, d.name, d.channel_offset),
                                );
                            }
                        });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.checkbox(
                            &mut c.safety.auto_stop_on_violation,
                            "İhlalde Sistemi Otomatik Durdur",
                        );
                        ui.checkbox(&mut c.safety.enabled, "Emniyet Aktif");
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Çalışma Alt:");
                    ui.add(
                        egui::DragValue::new(&mut c.safety.operating_min)
                            .speed(0.5)
                            .suffix(c.unit.symbol()),
                    );
                    ui.label("Çalışma Üst:");
                    ui.add(
                        egui::DragValue::new(&mut c.safety.operating_max)
                            .speed(0.5)
                            .suffix(c.unit.symbol()),
                    );
                    ui.separator();
                    ui.label("Azami Takip Hatası:");
                    ui.add(
                        egui::DragValue::new(&mut c.safety.max_following_error)
                            .range(0.1..=1000.0)
                            .speed(0.5)
                            .suffix(c.unit.symbol()),
                    );
                    ui.separator();
                    ui.label("Çıkış Min/Max:");
                    ui.add(
                        egui::DragValue::new(&mut c.safety.out_min)
                            .speed(0.1)
                            .suffix(" V"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut c.safety.out_max)
                            .speed(0.1)
                            .suffix(" V"),
                    );
                    ui.separator();
                    ui.label("Güvenli Duruş Çıkışı:");
                    ui.add(
                        egui::DragValue::new(&mut c.safety.safe_output)
                            .speed(0.1)
                            .suffix(" V"),
                    );
                });
            });
            ui.add_space(6.0);
        }
    });
}

pub fn save_channels_toml(dir: &Path, channels: &[ChannelCalibration]) -> Result<(), String> {
    let _ = std::fs::create_dir_all(dir);
    let txt = toml::to_string_pretty(&channels).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("channels.toml"), txt).map_err(|e| e.to_string())
}

pub fn save_controllers_toml(dir: &Path, ctrls: &[ControllerConfig]) -> Result<(), String> {
    let _ = std::fs::create_dir_all(dir);
    let txt = toml::to_string_pretty(&ctrls).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("controllers.toml"), txt).map_err(|e| e.to_string())
}
