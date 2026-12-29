use crate::theme::*;
use core_engine::{
    DeviceConfig, DriverCapabilityReport, DriverState, ProcessImage, VendorKind, MAX_DEVICES,
};
use drivers::MultiConnectionManager;
use egui::{Button, Color32, RichText, ScrollArea, Ui};
use std::path::Path;
use std::sync::Arc;

pub struct AdminHwViewState {
    pub new_vendor: VendorKind,
}

impl Default for AdminHwViewState {
    fn default() -> Self {
        Self {
            new_vendor: VendorKind::DeltaRmc,
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn show_admin_hw_view(
    ui: &mut Ui,
    state: &mut AdminHwViewState,
    reports: &[DriverCapabilityReport],
    devices: &mut Vec<DeviceConfig>,
    conn_mgr: &mut MultiConnectionManager,
    shared_hw_image: &Arc<ProcessImage>,
    config_dir: &Path,
    status_msg: &mut String,
) {
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new("Çoklu Kontrolcü Bağlantı Yöneticisi ve IP / Kanal Eşleştirme Matrisi")
                .size(16.0)
                .strong()
                .color(ACCENT_CYAN),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format!(
                    "Aktif Bağlantı: {} / {} (Maks {MAX_DEVICES})",
                    conn_mgr.active_count(),
                    devices.len()
                ))
                .strong()
                .color(if conn_mgr.active_count() > 0 {
                    ACCENT_EMERALD
                } else {
                    TEXT_MUTED
                }),
            );
        });
    });
    ui.label(
        RichText::new("Tüm PLC/Motion sürücüleri %100 saf Rust ağ protokolleridir. Her kontrolcü izole I/O thread'inde ve çakışmayan channel_offset aralığında eşzamanlı çalışır. NI-DAQmx yalnızca çalışma zamanında dinamik (libloading) yüklenir; sürücü yoksa uygulama çökmez.")
            .small()
            .color(TEXT_MUTED),
    );
    ui.separator();

    // Genel bağlantı ve cihaz ekleme çubuğu
    card_frame().show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Yeni Kontrolcü:").strong());
            egui::ComboBox::from_id_salt("hw_new_vendor")
                .selected_text(state.new_vendor.display_name())
                .width(260.0)
                .show_ui(ui, |ui| {
                    for v in [
                        VendorKind::DeltaRmc,
                        VendorKind::SiemensS7,
                        VendorKind::BeckhoffAds,
                        VendorKind::NiDaqMx,
                        VendorKind::Mock,
                    ] {
                        ui.selectable_value(&mut state.new_vendor, v, v.display_name());
                    }
                });

            if ui.button("➕ Yeni Kontrolcü Ekle").clicked() {
                if devices.len() >= MAX_DEVICES {
                    *status_msg = format!("Azami cihaz limiti ({MAX_DEVICES}) doldu.");
                } else {
                    let next_idx = (0..MAX_DEVICES)
                        .find(|i| !devices.iter().any(|d| d.device_index == *i))
                        .unwrap_or(devices.len());
                    let next_offset = devices
                        .iter()
                        .map(|d| d.channel_offset.saturating_add(8))
                        .max()
                        .unwrap_or(0)
                        .min(56);
                    let mut cfg = DeviceConfig::new_for_vendor(next_idx, state.new_vendor, next_offset);
                    cfg.enabled = true;
                    *status_msg = format!(
                        "{} eklendi (idx={next_idx}, kanal ofset={next_offset}).",
                        cfg.name
                    );
                    devices.push(cfg);
                }
            }

            ui.separator();
            if ui
                .add(
                    Button::new(
                        RichText::new("⚡ Etkin Olanların Tümünü Bağla")
                            .color(Color32::BLACK)
                            .strong(),
                    )
                    .fill(ACCENT_EMERALD),
                )
                .clicked()
            {
                let results = conn_mgr.connect_all_enabled(devices, Arc::clone(shared_hw_image));
                let ok_cnt = results.iter().filter(|(_, r)| r.is_ok()).count();
                let err_cnt = results.len() - ok_cnt;
                *status_msg = if err_cnt == 0 {
                    format!("{ok_cnt} kontrolcüye eşzamanlı bağlantı başlatıldı.")
                } else {
                    let first_err = results
                        .iter()
                        .find_map(|(idx, r)| r.as_ref().err().map(|e| format!("#{idx}: {e}")))
                        .unwrap_or_default();
                    format!("{ok_cnt} bağlı, {err_cnt} hata ({first_err}).")
                };
            }

            if ui.button("⏹ Tüm Bağlantıları Kes").clicked() {
                conn_mgr.disconnect_all();
                *status_msg = "Tüm donanım bağlantıları güvenli şekilde kesildi.".into();
            }

            if ui.button("💾 Cihaz Listesini Kaydet (devices.toml)").clicked() {
                match save_devices_toml(config_dir, devices) {
                    Ok(()) => {
                        *status_msg = format!(
                            "Cihaz listesi kaydedildi: {}",
                            config_dir.join("devices.toml").display()
                        );
                    }
                    Err(e) => *status_msg = format!("Cihaz kayıt hatası: {e}"),
                }
            }
        });
    });

    ui.add_space(6.0);

    ScrollArea::vertical().show(ui, |ui| {
        ui.collapsing("Sürücü Yetenek ve Sistem Kütüphane Raporu", |ui| {
            for r in reports {
                let (badge_col, badge_txt) = match r.state {
                    DriverState::Running => (ACCENT_EMERALD, "AKTİF"),
                    DriverState::DriverLibraryMissing => (ACCENT_AMBER, "DLL/SO YOK (GÜVENLİ MOD)"),
                    _ => (ACCENT_CYAN, "HAZIR"),
                };
                card_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(r.vendor.display_name())
                                .strong()
                                .color(Color32::WHITE),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(badge_txt).strong().color(badge_col));
                        });
                    });
                    ui.label(
                        RichText::new(format!("Protokol: {}", r.protocol_summary))
                            .small()
                            .color(ACCENT_CYAN),
                    );
                    ui.label(RichText::new(&r.message).small().color(TEXT_MUTED));
                });
                ui.add_space(3.0);
            }
        });

        ui.separator();
        ui.label(RichText::new("Yapılandırılmış Kontrolcüler ve Canlı Bağlantı Durumu").strong());

        let mut remove_idx: Option<usize> = None;
        for (vec_i, d) in devices.iter_mut().enumerate() {
            let rt = conn_mgr.device_runtime_status(d.device_index, shared_hw_image);
            let (st_col, st_lbl) = match rt.state {
                DriverState::Running => (ACCENT_EMERALD, "BAĞLI / ÇALIŞIYOR"),
                DriverState::Connecting => (ACCENT_AMBER, "BAĞLANIYOR..."),
                DriverState::Degraded => (ACCENT_AMBER, "BOZULMUŞ"),
                DriverState::DriverLibraryMissing => (ACCENT_AMBER, "SÜRÜCÜ DLL YOK"),
                DriverState::Faulted => (ACCENT_RED, "HATA"),
                DriverState::Disconnected => (
                    if rt.worker_active {
                        ACCENT_AMBER
                    } else {
                        TEXT_MUTED
                    },
                    if rt.worker_active {
                        "BEKLEMEDE"
                    } else {
                        "BAĞLI DEĞİL"
                    },
                ),
            };

            card_frame().show(ui, |ui| {
                // Üst satır: Etkin, İsim, Canlı Durum & İşlem Butonları
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut d.enabled, "");
                    ui.label(
                        RichText::new(format!("#{}", d.device_index))
                            .strong()
                            .color(ACCENT_CYAN),
                    );
                    ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(240.0));
                    ui.label(RichText::new(format!("● {st_lbl}")).strong().color(st_col));
                    ui.separator();
                    ui.label(
                        RichText::new(format!(
                            "RTT: {} µs  |  HB: {}  |  Hata: {}",
                            rt.rtt_us, rt.heartbeat_tick, rt.error_count
                        ))
                        .small()
                        .color(TEXT_MUTED),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("🗑 Sil").clicked() {
                            conn_mgr.disconnect_device(d.device_index);
                            remove_idx = Some(vec_i);
                        }
                        if rt.worker_active {
                            if ui.small_button("⏹ Kes").clicked() {
                                conn_mgr.disconnect_device(d.device_index);
                                *status_msg = format!("{} bağlantısı kesildi.", d.name);
                            }
                        } else if ui
                            .add(
                                Button::new(RichText::new("🔌 Bağlan").color(Color32::BLACK))
                                    .fill(ACCENT_CYAN),
                            )
                            .clicked()
                        {
                            match conn_mgr.connect_device(d.clone(), Arc::clone(shared_hw_image)) {
                                Ok(()) => {
                                    *status_msg =
                                        format!("{} (#{}) bağlantısı başlatıldı.", d.name, d.device_index);
                                }
                                Err(e) => {
                                    *status_msg =
                                        format!("{} bağlantı hatası: {e}", d.name);
                                }
                            }
                        }
                    });
                });

                // Alt satır: Ağ, Kanal Ofseti ve Tarama Hızı ayarları
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(d.vendor.display_name())
                            .small()
                            .color(ACCENT_AMBER),
                    );
                    ui.separator();
                    ui.label("Kanal Ofset:");
                    ui.add(
                        egui::DragValue::new(&mut d.channel_offset)
                            .range(0..=56)
                            .speed(1.0)
                            .prefix("Ch+"),
                    );
                    ui.label("Poll (Hz):");
                    ui.add(
                        egui::DragValue::new(&mut d.poll_hz)
                            .range(1.0..=5000.0)
                            .speed(5.0)
                            .suffix(" Hz"),
                    );
                    ui.separator();
                    match d.vendor {
                        VendorKind::Mock => {
                            ui.label("Dahili 3-Aktüatör Fiziksel Simülatör (A/B/C)");
                        }
                        VendorKind::DeltaRmc => {
                            ui.label("IP:");
                            ui.add(egui::TextEdit::singleline(&mut d.host).desired_width(120.0));
                            ui.label("Port:");
                            ui.add(egui::DragValue::new(&mut d.port));
                            ui.checkbox(&mut d.use_udp, "UDP (1324)");
                        }
                        VendorKind::SiemensS7 => {
                            ui.label("IP:");
                            ui.add(egui::TextEdit::singleline(&mut d.host).desired_width(120.0));
                            ui.label("Port:");
                            ui.add(egui::DragValue::new(&mut d.port));
                            ui.label("Rack:");
                            ui.add(egui::DragValue::new(&mut d.rack));
                            ui.label("Slot:");
                            ui.add(egui::DragValue::new(&mut d.slot));
                        }
                        VendorKind::BeckhoffAds => {
                            ui.label("Router IP:");
                            ui.add(egui::TextEdit::singleline(&mut d.host).desired_width(120.0));
                            ui.label("AMS NetID:");
                            ui.add(
                                egui::TextEdit::singleline(&mut d.ams_net_id).desired_width(130.0),
                            );
                            ui.label("Port:");
                            ui.add(egui::DragValue::new(&mut d.port));
                        }
                        VendorKind::NiDaqMx => {
                            ui.label("Cihaz:");
                            ui.add(
                                egui::TextEdit::singleline(&mut d.ni_device_name)
                                    .desired_width(120.0),
                            );
                            ui.label(
                                RichText::new("(Dinamik nicaiu.dll)")
                                    .small()
                                    .color(ACCENT_AMBER),
                            );
                        }
                    }
                });
            });
            ui.add_space(4.0);
        }

        if let Some(rm) = remove_idx {
            let removed = devices.remove(rm);
            *status_msg = format!("{} listeden silindi.", removed.name);
        }
    });
}

pub fn save_devices_toml(dir: &Path, devices: &[DeviceConfig]) -> Result<(), String> {
    let _ = std::fs::create_dir_all(dir);
    let txt = toml::to_string_pretty(&devices).map_err(|e| e.to_string())?;
    std::fs::write(dir.join("devices.toml"), txt).map_err(|e| e.to_string())
}

pub fn load_devices_toml(dir: &Path) -> Option<Vec<DeviceConfig>> {
    let path = dir.join("devices.toml");
    let txt = std::fs::read_to_string(path).ok()?;
    toml::from_str::<Vec<DeviceConfig>>(&txt).ok().filter(|v| !v.is_empty())
}
