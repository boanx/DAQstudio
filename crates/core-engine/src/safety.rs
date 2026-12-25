use serde::{Deserialize, Serialize};

/// Her bir kontrolcüye (Silindir A, Vana B, Silindir C vb.) ait emniyet çalışma aralığı limitleri.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct ControllerSafetyLimits {
    pub enabled: bool,
    pub operating_min: f64,
    pub operating_max: f64,
    pub max_following_error: f64,
    pub out_min: f64,
    pub out_max: f64,
    pub safe_output: f64,
    pub auto_stop_on_violation: bool,
}

impl ControllerSafetyLimits {
    pub fn new(operating_min: f64, operating_max: f64, max_following_error: f64, out_min: f64, out_max: f64) -> Self {
        Self {
            enabled: true,
            operating_min,
            operating_max,
            max_following_error,
            out_min,
            out_max,
            safe_output: 0.0,
            auto_stop_on_violation: true,
        }
    }
}

impl Default for ControllerSafetyLimits {
    fn default() -> Self {
        Self::new(-96.0, 96.0, 120.0, -10.0, 10.0)
    }
}

/// Otomatik emniyet duruşu veya E-Stop kök neden kodu.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SafetyTripReason {
    #[default]
    None = 0,
    SensorUnderMin = 1,
    SensorOverMax = 2,
    SensorWireBreak = 3,
    ControllerUnderMin = 4,
    ControllerOverMax = 5,
    ControllerFollowingError = 6,
    StageTimeout = 7,
    ManualEStop = 8,
}

impl SafetyTripReason {
    pub fn from_code(code: u8) -> Self {
        match code {
            0 => SafetyTripReason::None,
            1 => SafetyTripReason::SensorUnderMin,
            2 => SafetyTripReason::SensorOverMax,
            3 => SafetyTripReason::SensorWireBreak,
            4 => SafetyTripReason::ControllerUnderMin,
            5 => SafetyTripReason::ControllerOverMax,
            6 => SafetyTripReason::ControllerFollowingError,
            7 => SafetyTripReason::StageTimeout,
            _ => SafetyTripReason::ManualEStop,
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            SafetyTripReason::None => "Normal",
            SafetyTripReason::SensorUnderMin => "Sensör Alt Limit İhlali",
            SafetyTripReason::SensorOverMax => "Sensör Üst Limit İhlali",
            SafetyTripReason::SensorWireBreak => "Sensör Kablosu Kopuk",
            SafetyTripReason::ControllerUnderMin => "Kontrolcü Alt Limit İhlali",
            SafetyTripReason::ControllerOverMax => "Kontrolcü Üst Limit İhlali",
            SafetyTripReason::ControllerFollowingError => "Azami Takip Hatası Aşıldı",
            SafetyTripReason::StageTimeout => "Kaskat Adım Zaman Aşımı",
            SafetyTripReason::ManualEStop => "Manuel Acil Durdurma (E-STOP)",
        }
    }
}

/// İlk hata kök neden mandalı (First-Out Trip Latch).
/// Sistemi durduran ilk ihlali, sonraki yan etkilerle ezilmeden saklar.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default)]
pub struct FirstOutTripRecord {
    pub tripped: bool,
    pub reason: SafetyTripReason,
    pub source_index: usize,
    pub is_controller: bool,
    pub measured_value: f64,
    pub limit_min: f64,
    pub limit_max: f64,
    pub stage_index: usize,
    pub loop_index: u64,
    pub elapsed_s: f64,
}

impl FirstOutTripRecord {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn describe(&self, source_name: &str, unit_sym: &str) -> String {
        if !self.tripped || self.reason == SafetyTripReason::None {
            return "Normal".into();
        }
        let ctx = format!(
            "[Loop #{}, Adım #{}, t={:.2}s]",
            self.loop_index + 1,
            self.stage_index + 1,
            self.elapsed_s
        );
        match self.reason {
            SafetyTripReason::SensorUnderMin => format!(
                "OTOMATİK EMNİYET DURUŞU: {} ({:.2} {}) çalışma alt limitinin ({:.2} {}) altına düştü {}",
                source_name, self.measured_value, unit_sym, self.limit_min, unit_sym, ctx
            ),
            SafetyTripReason::SensorOverMax => format!(
                "OTOMATİK EMNİYET DURUŞU: {} ({:.2} {}) çalışma üst limitini ({:.2} {}) aştı {}",
                source_name, self.measured_value, unit_sym, self.limit_max, unit_sym, ctx
            ),
            SafetyTripReason::SensorWireBreak => format!(
                "OTOMATİK EMNİYET DURUŞU: {} sensöründe kablo kopukluğu algılandı (ham={:.3}) {}",
                source_name, self.measured_value, ctx
            ),
            SafetyTripReason::ControllerUnderMin => format!(
                "OTOMATİK EMNİYET DURUŞU: {} kontrolcüsü ({:.2} {}) alt limitin ({:.2} {}) altına indi {}",
                source_name, self.measured_value, unit_sym, self.limit_min, unit_sym, ctx
            ),
            SafetyTripReason::ControllerOverMax => format!(
                "OTOMATİK EMNİYET DURUŞU: {} kontrolcüsü ({:.2} {}) üst limiti ({:.2} {}) aştı {}",
                source_name, self.measured_value, unit_sym, self.limit_max, unit_sym, ctx
            ),
            SafetyTripReason::ControllerFollowingError => format!(
                "OTOMATİK EMNİYET DURUŞU: {} takip hatası ({:.2} {}) izin verilen limiti ({:.2} {}) aştı {}",
                source_name, self.measured_value.abs(), unit_sym, self.limit_max, unit_sym, ctx
            ),
            SafetyTripReason::StageTimeout => format!(
                "OTOMATİK EMNİYET DURUŞU: Adım #{} zaman aşımı süresini ({:.1} s) doldurdu {}",
                self.stage_index + 1,
                self.limit_max,
                ctx
            ),
            SafetyTripReason::ManualEStop => format!(
                "ACİL DURDURMA (E-STOP) AKTİF — tüm çıkışlar güvenli konuma çekildi {ctx}"
            ),
            SafetyTripReason::None => "Normal".into(),
        }
    }
}

/// Genel geriye uyumluluk için eski politika özeti.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SafetyPolicy {
    pub stale_timeout_ms: u64,
    pub trip_on_stage_timeout: bool,
}

impl Default for SafetyPolicy {
    fn default() -> Self {
        Self {
            stale_timeout_ms: 500,
            trip_on_stage_timeout: true,
        }
    }
}
