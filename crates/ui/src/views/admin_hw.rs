use crate::theme::*;
use core_engine::{DeviceConfig, DriverCapabilityReport, DriverState, VendorKind};
use egui::{Color32, RichText, ScrollArea, Ui};

pub fn show_admin_hw_view(
    ui: &mut Ui,
    reports: &[DriverCapabilityReport],
    devices: &mut [DeviceConfig],
    status_msg: &mut String,
) {
    ui.label(
        RichText::new("Donanım Sürücüleri ve IP / Kanal Eşleştirme Matrisi")
            .size(16.0)
            .strong()
            .color(ACCENT_CYAN),
    );
    ui.label(
        RichText::new("Tüm PLC/Motion sürücüleri %100 saf Rust ağ protokolleridir. NI-DAQmx yalnızca çalışma zamanında dinamik (libloading) yüklenir; sürücü yoksa uygulama çökmez.")
            .small()
            .color(TEXT_MUTED),
    );
    ui.separator();

    ScrollArea::vertical().show(ui, |ui| {
        for r in reports {
            let (badge_col, badge_txt) = match r.state {
                DriverState::Running => (ACCENT_EMERALD, "AKTİF"),
                DriverState::DriverLibraryMissing => (ACCENT_AMBER, "DLL/SO YOK (GÜVENLİ MOD)"),
                _ => (ACCENT_CYAN, "HAZIR"),
            };
            card_frame().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(r.vendor.display_name()).strong().color(Color32::WHITE));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(badge_txt).strong().color(badge_col));
                    });
                });
                ui.label(RichText::new(format!("Protokol: {}", r.protocol_summary)).small().color(ACCENT_CYAN));
                ui.label(RichText::new(&r.message).small().color(TEXT_MUTED));
            });
            ui.add_space(4.0);
        }

        ui.separator();
        ui.label(RichText::new("Cihaz Bağlantı Yapılandırması").strong());
        for d in devices.iter_mut() {
            card_frame().show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut d.enabled, "");
                    ui.label(RichText::new(&d.name).strong());
                    ui.separator();
                    match d.vendor {
                        VendorKind::Mock => {
                            ui.label("Dahili 3-Aktüatör Fiziksel Simülatör (A/B/C)");
                        }
                        VendorKind::DeltaRmc => {
                            ui.label("IP:");
                            ui.text_edit_singleline(&mut d.host);
                            ui.label("Port:");
                            ui.add(egui::DragValue::new(&mut d.port));
                            ui.checkbox(&mut d.use_udp, "UDP (1324)");
                        }
                        VendorKind::SiemensS7 => {
                            ui.label("IP:");
                            ui.text_edit_singleline(&mut d.host);
                            ui.label("Port:");
                            ui.add(egui::DragValue::new(&mut d.port));
                            ui.label("Rack:");
                            ui.add(egui::DragValue::new(&mut d.rack));
                            ui.label("Slot:");
                            ui.add(egui::DragValue::new(&mut d.slot));
                        }
                        VendorKind::BeckhoffAds => {
                            ui.label("Router IP:");
                            ui.text_edit_singleline(&mut d.host);
                            ui.label("AMS NetID:");
                            ui.text_edit_singleline(&mut d.ams_net_id);
                            ui.label("Port:");
                            ui.add(egui::DragValue::new(&mut d.port));
                        }
                        VendorKind::NiDaqMx => {
                            ui.label("Cihaz:");
                            ui.text_edit_singleline(&mut d.ni_device_name);
                            ui.label(RichText::new("(Dinamik nicaiu.dll)").small().color(ACCENT_AMBER));
                        }
                    }
                    if ui.small_button("Kaydet").clicked() {
                        *status_msg = format!("{} bağlantı ayarları güncellendi.", d.name);
                    }
                });
            });
            ui.add_space(4.0);
        }
    });
}
