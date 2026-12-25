use crate::types::PortValueType;
use core_engine::{AxisTuningParams, TableProfile, WaveformKind};
use serde::{Deserialize, Serialize};

/// Kodsuz blok diyagramında kullanılabilen tüm blok tipleri.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum NodeBlockKind {
    HardwareInput {
        channel_id: usize,
        label: String,
    },
    HardwareOutput {
        channel_id: usize,
        label: String,
    },
    Waveform {
        kind: WaveformKind,
    },
    TableCurve {
        table: TableProfile,
        use_external_x: bool,
    },
    MathFormula {
        expression: String,
    },
    CascadeTrigger {
        threshold: f64,
        tolerance: f64,
        dwell_ms: f64,
    },
    PidFf {
        tuning: AxisTuningParams,
    },
    ScaleOffset {
        gain: f64,
        offset: f64,
    },
    Comparator {
        threshold: f64,
        greater_than: bool,
    },
    SafetyLimit {
        min_val: f64,
        max_val: f64,
        auto_stop: bool,
    },
    LoggerGate {
        tag: String,
    },
}

impl NodeBlockKind {
    pub fn title(&self) -> String {
        match self {
            NodeBlockKind::HardwareInput { label, channel_id } => {
                format!("Giriş [Ch{channel_id}] {label}")
            }
            NodeBlockKind::HardwareOutput { label, channel_id } => {
                format!("Çıkış [Ch{channel_id}] {label}")
            }
            NodeBlockKind::Waveform { .. } => "Sinyal Üreteci".into(),
            NodeBlockKind::TableCurve { .. } => "Tablo Eğrisi".into(),
            NodeBlockKind::MathFormula { .. } => "Matematiksel Formül".into(),
            NodeBlockKind::CascadeTrigger { .. } => "Kaskat Tetikleyici".into(),
            NodeBlockKind::PidFf { .. } => "PID + Feed-Forward".into(),
            NodeBlockKind::ScaleOffset { .. } => "Ölçek / Ofset".into(),
            NodeBlockKind::Comparator { .. } => "Karşılaştırıcı".into(),
            NodeBlockKind::SafetyLimit { .. } => "Emniyet Limiti".into(),
            NodeBlockKind::LoggerGate { tag } => format!("Kayıt Kapısı ({tag})"),
        }
    }

    pub fn input_ports(&self) -> &'static [(&'static str, PortValueType)] {
        match self {
            NodeBlockKind::HardwareInput { .. } => &[],
            NodeBlockKind::HardwareOutput { .. } => &[("Komut", PortValueType::Command)],
            NodeBlockKind::Waveform { .. } => &[],
            NodeBlockKind::TableCurve { .. } => &[("X Giriş", PortValueType::Analog)],
            NodeBlockKind::MathFormula { .. } => &[
                ("x (Konum)", PortValueType::Feedback),
                ("f (Kuvvet)", PortValueType::Feedback),
            ],
            NodeBlockKind::CascadeTrigger { .. } => &[
                ("İzlenen", PortValueType::Feedback),
                ("Aktif Komut", PortValueType::Command),
            ],
            NodeBlockKind::PidFf { .. } => &[
                ("Hedef", PortValueType::Command),
                ("Geri Besleme", PortValueType::Feedback),
            ],
            NodeBlockKind::ScaleOffset { .. } => &[("Giriş", PortValueType::Analog)],
            NodeBlockKind::Comparator { .. } => &[("Değer", PortValueType::Analog)],
            NodeBlockKind::SafetyLimit { .. } => &[("Değer", PortValueType::Analog)],
            NodeBlockKind::LoggerGate { .. } => &[("Tetik", PortValueType::Trigger)],
        }
    }

    pub fn output_ports(&self) -> &'static [(&'static str, PortValueType)] {
        match self {
            NodeBlockKind::HardwareInput { .. } => &[("Değer", PortValueType::Feedback)],
            NodeBlockKind::HardwareOutput { .. } => &[],
            NodeBlockKind::Waveform { .. } => &[("Hedef", PortValueType::Command)],
            NodeBlockKind::TableCurve { .. } => &[("Y Hedef", PortValueType::Command)],
            NodeBlockKind::MathFormula { .. } => &[("Sonuç", PortValueType::Command)],
            NodeBlockKind::CascadeTrigger { .. } => &[
                ("Tetik", PortValueType::Trigger),
                ("Kapılı Komut", PortValueType::Command),
            ],
            NodeBlockKind::PidFf { .. } => &[
                ("Çıkış", PortValueType::Command),
                ("Hata", PortValueType::Analog),
            ],
            NodeBlockKind::ScaleOffset { .. } => &[("Çıkış", PortValueType::Analog)],
            NodeBlockKind::Comparator { .. } => &[("Tetik", PortValueType::Trigger)],
            NodeBlockKind::SafetyLimit { .. } => &[
                ("Güvenli Değer", PortValueType::Analog),
                ("Alarm", PortValueType::Trigger),
            ],
            NodeBlockKind::LoggerGate { .. } => &[],
        }
    }
}
