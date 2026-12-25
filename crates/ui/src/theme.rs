use egui::{Color32, Context, CornerRadius, Frame, Margin, Stroke, Visuals};

pub const BG_DARK: Color32 = Color32::from_rgb(13, 17, 23);
pub const BG_PANEL: Color32 = Color32::from_rgb(20, 26, 35);
pub const BG_CARD: Color32 = Color32::from_rgb(26, 34, 46);
pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(48, 59, 77);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(148, 163, 184);

pub const ACCENT_CYAN: Color32 = Color32::from_rgb(56, 189, 248);
pub const ACCENT_EMERALD: Color32 = Color32::from_rgb(52, 211, 153);
pub const ACCENT_AMBER: Color32 = Color32::from_rgb(251, 191, 36);
pub const ACCENT_RED: Color32 = Color32::from_rgb(248, 113, 113);
pub const ACCENT_CRIMSON_BG: Color32 = Color32::from_rgb(76, 16, 22);
pub const ACCENT_VIOLET: Color32 = Color32::from_rgb(192, 132, 252);

pub fn apply_industrial_theme(ctx: &Context) {
    let mut visuals = Visuals::dark();
    visuals.window_fill = BG_PANEL;
    visuals.panel_fill = BG_DARK;
    visuals.faint_bg_color = BG_PANEL;
    visuals.extreme_bg_color = Color32::from_rgb(10, 13, 18);
    visuals.widgets.noninteractive.bg_fill = BG_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.inactive.bg_fill = Color32::from_rgb(33, 43, 58);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER_SUBTLE);
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(45, 59, 79);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT_CYAN);
    visuals.widgets.active.bg_fill = Color32::from_rgb(30, 88, 128);
    visuals.selection.bg_fill = Color32::from_rgb(14, 116, 144);
    ctx.set_visuals(visuals);
}

pub fn card_frame() -> Frame {
    Frame::new()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
}

pub fn alert_frame() -> Frame {
    Frame::new()
        .fill(ACCENT_CRIMSON_BG)
        .stroke(Stroke::new(1.5, ACCENT_RED))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(10))
}

pub fn fmt_duration(sec: f64) -> String {
    let s = sec.max(0.0).round() as u64;
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let r = s % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{r:02}")
    } else {
        format!("{m:02}:{r:02}")
    }
}
