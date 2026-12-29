pub mod formula;
pub mod table;
pub mod waveforms;

pub use formula::{CompiledFormula, FormulaVars, IndepVar};
pub use table::{TableInterpMode, TableProfile, TableRepeatMode};
pub use waveforms::{eval_scurve_7seg, ProfilePoint, WaveformKind};

use crate::quantities::{MeasurementUnit, PhysicalQuantity, UnitSystem};
use serde::{Deserialize, Serialize};

/// İki eksenli kontrol senaryosunun çalışma alanı (eksen ilişkisi).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ScenarioDomainMode {
    /// Konum – Zaman: $x_{\text{hedef}} = f(t)$
    #[default]
    PositionTime,
    /// Kuvvet – Zaman: $F_{\text{hedef}} = f(t)$
    ForceTime,
    /// Konum – Kuvvet: $F(x)$, $x(F)$ veya senkron çift eksen + canlı X-Y histerezis grafiği
    PositionForce,
}

impl ScenarioDomainMode {
    pub const ALL: &'static [ScenarioDomainMode] = &[
        ScenarioDomainMode::PositionTime,
        ScenarioDomainMode::ForceTime,
        ScenarioDomainMode::PositionForce,
    ];

    pub fn display_name(&self) -> &'static str {
        match self {
            ScenarioDomainMode::PositionTime => "Konum - Zaman",
            ScenarioDomainMode::ForceTime => "Kuvvet - Zaman",
            ScenarioDomainMode::PositionForce => "Konum - Kuvvet",
        }
    }
}

/// Eksen modunda X/Y büyüklük, Metrik/Imperial birim ve kanal eşleştirme ayarları.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ScenarioAxisConfig {
    pub unit_system: UnitSystem,
    pub x_quantity: PhysicalQuantity,
    pub x_unit: MeasurementUnit,
    /// `None` = Zaman (t), `Some(ch)` = canlı sensör/kanal değeri
    pub x_channel: Option<usize>,
    pub y_quantity: PhysicalQuantity,
    pub y_unit: MeasurementUnit,
    pub y_channel: usize,
}

impl Default for ScenarioAxisConfig {
    fn default() -> Self {
        Self::from_domain_mode(ScenarioDomainMode::PositionTime, UnitSystem::Metric)
    }
}

impl ScenarioAxisConfig {
    pub fn from_domain_mode(mode: ScenarioDomainMode, sys: UnitSystem) -> Self {
        match mode {
            ScenarioDomainMode::PositionTime => Self {
                unit_system: sys,
                x_quantity: PhysicalQuantity::Time,
                x_unit: PhysicalQuantity::Time.default_unit_for(sys),
                x_channel: None,
                y_quantity: PhysicalQuantity::Position,
                y_unit: PhysicalQuantity::Position.default_unit_for(sys),
                y_channel: 0,
            },
            ScenarioDomainMode::ForceTime => Self {
                unit_system: sys,
                x_quantity: PhysicalQuantity::Time,
                x_unit: PhysicalQuantity::Time.default_unit_for(sys),
                x_channel: None,
                y_quantity: PhysicalQuantity::Force,
                y_unit: PhysicalQuantity::Force.default_unit_for(sys),
                y_channel: 1,
            },
            ScenarioDomainMode::PositionForce => Self {
                unit_system: sys,
                x_quantity: PhysicalQuantity::Position,
                x_unit: PhysicalQuantity::Position.default_unit_for(sys),
                x_channel: Some(0),
                y_quantity: PhysicalQuantity::Force,
                y_unit: PhysicalQuantity::Force.default_unit_for(sys),
                y_channel: 1,
            },
        }
    }

    /// Birim sistemini değiştirir ve mevcut X/Y birimlerini seçili sistemin varsayılanına günceller.
    pub fn switch_unit_system(&mut self, sys: UnitSystem) {
        self.unit_system = sys;
        if sys != UnitSystem::All {
            if !self.x_unit.matches_system(sys) {
                self.x_unit = self.x_quantity.default_unit_for(sys);
            }
            if !self.y_unit.matches_system(sys) {
                self.y_unit = self.y_quantity.default_unit_for(sys);
            }
        }
    }
}

/// Konum-Kuvvet modunda iki eksenin bağımlılık yönü.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum PositionForceSubMode {
    /// Eksen 1 konum profili izler; Eksen 2 kuvvet hedefi gerçek konumun fonksiyonudur: F = f(x_actual)
    #[default]
    ForceAsFnOfPosition,
    /// Eksen 2 kuvvet profili izler; Eksen 1 konum hedefi gerçek kuvvetin fonksiyonudur: x = f(F_actual)
    PositionAsFnOfForce,
    /// Her iki eksen bağımsız zaman profillerini eşzamanlı izler ve canlı X-Y (Konum-Kuvvet) eğrisi çizilir
    DualIndependentSync,
}

impl PositionForceSubMode {
    pub fn display_name(&self) -> &'static str {
        match self {
            PositionForceSubMode::ForceAsFnOfPosition => "Kuvvet = f(Konum)",
            PositionForceSubMode::PositionAsFnOfForce => "Konum = f(Kuvvet)",
            PositionForceSubMode::DualIndependentSync => "Çift Eksen Senkron (X-Y Eğrisi)",
        }
    }
}

/// Bir eksenin hedef eğrisinin kaynak türü.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum CurveSource {
    Waveform(WaveformKind),
    Table(TableProfile),
    Formula(String),
}

impl Default for CurveSource {
    fn default() -> Self {
        CurveSource::Waveform(WaveformKind::default())
    }
}

impl CurveSource {
    pub fn kind_name(&self) -> &'static str {
        match self {
            CurveSource::Waveform(_) => "Parametrik Dalga",
            CurveSource::Table(_) => "Tablo Eğrisi",
            CurveSource::Formula(_) => "Matematiksel Formül",
        }
    }
}

/// Tek bir kontrol ekseni için senaryo ayarları.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AxisScenarioConfig {
    pub label: String,
    pub enabled: bool,
    pub feedback_channel: usize,
    pub output_channel: usize,
    pub limit_min: f64,
    pub limit_max: f64,
    pub curve: CurveSource,
    #[serde(skip)]
    compiled_formula: Option<CompiledFormula>,
}

impl AxisScenarioConfig {
    pub fn rebuild_cache(&mut self) -> Result<(), String> {
        match &mut self.curve {
            CurveSource::Table(t) => {
                t.rebuild_cache();
                self.compiled_formula = None;
                Ok(())
            }
            CurveSource::Formula(expr) => {
                let compiled = CompiledFormula::compile(expr)?;
                self.compiled_formula = Some(compiled);
                Ok(())
            }
            CurveSource::Waveform(_) => {
                self.compiled_formula = None;
                Ok(())
            }
        }
    }

    #[inline]
    pub fn eval(&self, vars: FormulaVars, indep_val: f64, wrt: IndepVar) -> (ProfilePoint, u64) {
        let (mut pt, cyc) = match &self.curve {
            CurveSource::Waveform(w) => (w.eval(indep_val), 0),
            CurveSource::Table(t) => t.eval(indep_val),
            CurveSource::Formula(expr) => {
                if let Some(cf) = &self.compiled_formula {
                    (cf.eval_with_derivatives(vars, wrt), 0)
                } else if let Ok(cf) = CompiledFormula::compile(expr) {
                    (cf.eval_with_derivatives(vars, wrt), 0)
                } else {
                    (ProfilePoint::default(), 0)
                }
            }
        };
        if pt.value < self.limit_min {
            pt.value = self.limit_min;
            pt.vel = 0.0;
            pt.acc = 0.0;
        } else if pt.value > self.limit_max {
            pt.value = self.limit_max;
            pt.vel = 0.0;
            pt.acc = 0.0;
        }
        (pt, cyc)
    }
}

/// İki eksenli tam kontrol senaryosu (`Konum-Zaman`, `Kuvvet-Zaman`, `Konum-Kuvvet`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DualAxisScenario {
    pub name: String,
    pub description: String,
    pub domain_mode: ScenarioDomainMode,
    pub pos_force_submode: PositionForceSubMode,
    pub loop_hz: f64,
    /// `0.0` ise manuel durdurana kadar sürekli çalışır.
    pub duration_s: f64,
    pub axis1: AxisScenarioConfig,
    pub axis2: AxisScenarioConfig,
}

impl DualAxisScenario {
    pub fn rebuild_caches(&mut self) -> Result<(), String> {
        self.axis1.rebuild_cache()?;
        self.axis2.rebuild_cache()?;
        Ok(())
    }

    pub fn preset_position_time_scurve() -> Self {
        let mut s = Self {
            name: "Konum-Zaman (S-Curve Çevrim)".into(),
            description: "Eksen 1 üzerinde 0–50 mm arası jerk-sınırlı 7-segment S-Curve konum testi".into(),
            domain_mode: ScenarioDomainMode::PositionTime,
            pos_force_submode: PositionForceSubMode::DualIndependentSync,
            loop_hz: crate::DEFAULT_LOOP_HZ,
            duration_s: 0.0,
            axis1: AxisScenarioConfig {
                label: "Eksen 1 — Konum (mm)".into(),
                enabled: true,
                feedback_channel: 0,
                output_channel: 8,
                limit_min: -95.0,
                limit_max: 95.0,
                curve: CurveSource::Waveform(WaveformKind::SCurve {
                    start_val: 0.0,
                    target_val: 50.0,
                    max_vel: 40.0,
                    max_acc: 120.0,
                    max_jerk: 600.0,
                    repeat_ping_pong: true,
                }),
                compiled_formula: None,
            },
            axis2: AxisScenarioConfig {
                label: "Eksen 2 — Kuvvet (kN)".into(),
                enabled: false,
                feedback_channel: 1,
                output_channel: 9,
                limit_min: -48.0,
                limit_max: 48.0,
                curve: CurveSource::Waveform(WaveformKind::Step {
                    start_val: 0.0,
                    target_val: 0.0,
                    step_time: 0.0,
                }),
                compiled_formula: None,
            },
        };
        let _ = s.rebuild_caches();
        s
    }

    pub fn preset_force_time_formula() -> Self {
        let mut s = Self {
            name: "Kuvvet-Zaman (Sinüs + Harmonik Formül)".into(),
            description: "Matematiksel eğri formülüyle değişken genlikli yorulma kuvvet testi".into(),
            domain_mode: ScenarioDomainMode::ForceTime,
            pos_force_submode: PositionForceSubMode::DualIndependentSync,
            loop_hz: crate::DEFAULT_LOOP_HZ,
            duration_s: 0.0,
            axis1: AxisScenarioConfig {
                label: "Eksen 1 — Konum (mm)".into(),
                enabled: false,
                feedback_channel: 0,
                output_channel: 8,
                limit_min: -95.0,
                limit_max: 95.0,
                curve: CurveSource::Waveform(WaveformKind::Step {
                    start_val: 0.0,
                    target_val: 0.0,
                    step_time: 0.0,
                }),
                compiled_formula: None,
            },
            axis2: AxisScenarioConfig {
                label: "Eksen 2 — Kuvvet (kN)".into(),
                enabled: true,
                feedback_channel: 1,
                output_channel: 9,
                limit_min: -48.0,
                limit_max: 48.0,
                curve: CurveSource::Formula("15 + 12 * sin(2 * pi * 0.25 * t) + 3 * sin(2 * pi * 0.75 * t)".into()),
                compiled_formula: None,
            },
        };
        let _ = s.rebuild_caches();
        s
    }

    pub fn preset_position_force_table() -> Self {
        let mut force_table = TableProfile::new(
            vec![
                (0.0, 0.0),
                (10.0, 8.0),
                (25.0, 22.0),
                (40.0, 31.0),
                (55.0, 35.0),
            ],
            TableInterpMode::MonotoneCubicPchip,
            TableRepeatMode::OnceHoldLast,
        );
        force_table.rebuild_cache();

        let mut s = Self {
            name: "Konum-Kuvvet (Tablo F = f(x))".into(),
            description: "Eksen 1 konumu taranırken Eksen 2 kuvvet hedefi (kN) ölçülen konum tablosundan hesaplanır".into(),
            domain_mode: ScenarioDomainMode::PositionForce,
            pos_force_submode: PositionForceSubMode::ForceAsFnOfPosition,
            loop_hz: crate::DEFAULT_LOOP_HZ,
            duration_s: 0.0,
            axis1: AxisScenarioConfig {
                label: "Eksen 1 — Konum (mm)".into(),
                enabled: true,
                feedback_channel: 0,
                output_channel: 8,
                limit_min: -95.0,
                limit_max: 95.0,
                curve: CurveSource::Formula("25 + 22 * sin(2 * pi * 0.15 * t)".into()),
                compiled_formula: None,
            },
            axis2: AxisScenarioConfig {
                label: "Eksen 2 — Kuvvet (kN)".into(),
                enabled: true,
                feedback_channel: 1,
                output_channel: 9,
                limit_min: -48.0,
                limit_max: 48.0,
                curve: CurveSource::Table(force_table),
                compiled_formula: None,
            },
        };
        let _ = s.rebuild_caches();
        s
    }

    pub fn default_presets() -> Vec<Self> {
        vec![
            Self::preset_position_time_scurve(),
            Self::preset_force_time_formula(),
            Self::preset_position_force_table(),
        ]
    }
}
