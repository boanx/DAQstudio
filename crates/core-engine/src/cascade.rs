use crate::control::AxisTuningParams;
use crate::profiles::{
    eval_scurve_7seg, CompiledFormula, CurveSource, FormulaVars, IndepVar, ProfilePoint,
    ScenarioAxisConfig, ScenarioDomainMode, TableInterpMode, TableProfile, TableRepeatMode,
    WaveformKind,
};
use crate::quantities::{MeasurementUnit, PhysicalQuantity, UnitSystem};
use crate::safety::ControllerSafetyLimits;
use serde::{Deserialize, Serialize};

pub const MAX_CONTROLLERS: usize = 8;
pub const MAX_STAGE_CONDITIONS: usize = 8;

/// Sistemdeki bağımsız kontrolcü tanımı (Silindir A, Vana B, Silindir C, vb.).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControllerConfig {
    pub id: usize,
    pub name: String,
    pub enabled: bool,
    /// Bağlı donanım cihazı indeksi (`DeviceConfig::device_index`).
    #[serde(default)]
    pub device_index: usize,
    pub quantity: PhysicalQuantity,
    pub unit: MeasurementUnit,
    pub feedback_channel: usize,
    pub output_channel: usize,
    pub closed_loop: bool,
    pub open_loop_scale: f64,
    pub tuning: AxisTuningParams,
    pub safety: ControllerSafetyLimits,
}

impl ControllerConfig {
    /// Varsayılan 3-aktüatörlü kaskat tezgah yapılandırması:
    /// - Kontrolcü 0: Silindir A (Konum, mm)
    /// - Kontrolcü 1: Vana B (Akış / Debi, L/min)
    /// - Kontrolcü 2: Silindir C (Kuvvet, kN)
    pub fn default_three_controllers() -> Vec<Self> {
        vec![
            Self {
                id: 0,
                name: "Silindir A (Konum)".into(),
                enabled: true,
                device_index: 0,
                quantity: PhysicalQuantity::Position,
                unit: MeasurementUnit::Mm,
                feedback_channel: 0,
                output_channel: 8,
                closed_loop: true,
                open_loop_scale: 0.1,
                tuning: AxisTuningParams {
                    kp: 0.42,
                    ki: 0.14,
                    kd: 0.018,
                    vel_ff: 0.065,
                    acc_ff: 0.001,
                    deadband_pos: 0.12,
                    deadband_neg: 0.12,
                    output_filter_hz: 40.0,
                    out_min: -10.0,
                    out_max: 10.0,
                    ..AxisTuningParams::default_position_axis()
                },
                safety: ControllerSafetyLimits::new(-96.0, 96.0, 120.0, -10.0, 10.0),
            },
            Self {
                id: 1,
                name: "Vana B (Akış)".into(),
                enabled: true,
                device_index: 0,
                quantity: PhysicalQuantity::Flow,
                unit: MeasurementUnit::LPerMin,
                feedback_channel: 2,
                output_channel: 9,
                closed_loop: true,
                open_loop_scale: 0.125, // 80 L/min -> 10 V
                tuning: AxisTuningParams {
                    kp: 0.18,
                    ki: 1.8,
                    kd: 0.0,
                    integral_limit: 9.5,
                    vel_ff: 0.11,
                    acc_ff: 0.0,
                    deadband_pos: 0.0,
                    deadband_neg: 0.0,
                    output_filter_hz: 30.0,
                    out_min: 0.0,
                    out_max: 10.0,
                    max_vel: 100.0,
                    max_acc: 300.0,
                    max_jerk: 1000.0,
                    ..AxisTuningParams::default_force_axis()
                },
                safety: ControllerSafetyLimits::new(-2.0, 76.0, 85.0, 0.0, 10.0),
            },
            Self {
                id: 2,
                name: "Silindir C (Kuvvet)".into(),
                enabled: true,
                device_index: 0,
                quantity: PhysicalQuantity::Force,
                unit: MeasurementUnit::KiloNewton,
                feedback_channel: 1,
                output_channel: 10,
                closed_loop: true,
                open_loop_scale: 0.2,
                tuning: AxisTuningParams {
                    kp: 0.48,
                    ki: 0.22,
                    kd: 0.008,
                    integral_limit: 6.0,
                    vel_ff: 0.05,
                    acc_ff: 0.0,
                    deadband_pos: 0.08,
                    deadband_neg: 0.08,
                    output_filter_hz: 35.0,
                    out_min: -10.0,
                    out_max: 10.0,
                    ..AxisTuningParams::default_force_axis()
                },
                safety: ControllerSafetyLimits::new(-48.0, 48.0, 70.0, -10.0, 10.0),
            },
        ]
    }
}

/// Eğri / formül tabanlı eylemde bağımsız değişken seçimi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ActionIndepVar {
    #[default]
    StageTime,
    TotalTime,
    /// Başka bir sensör/kanalın gerçek ölçüm değeri (ör. `Konum-Kuvvet`: F = f(Konum_A)).
    ChannelValue(usize),
}

impl ActionIndepVar {
    pub fn display_name(&self) -> String {
        match self {
            ActionIndepVar::StageTime => "Adım Zamanı (t_stage)".into(),
            ActionIndepVar::TotalTime => "Toplam Süre (t_total)".into(),
            ActionIndepVar::ChannelValue(ch) => format!("Kanal #{ch} Gerçek Ölçümü"),
        }
    }
}

/// Bir kaskat adımında kontrolcüye atanabilecek eylem.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum StageAction {
    /// Adıma girildiği andaki mevcut değeri koru.
    HoldCurrent,
    /// Anında sabit hedefe git.
    ConstantTarget(f64),
    /// Mevcut değerden hedefe doğrusal rampa ile git.
    RampTo { target: f64, duration_s: f64 },
    /// Mevcut değerden hedefe 7-segment S-Curve ile git.
    SCurveTo {
        target: f64,
        max_vel: f64,
        max_acc: f64,
        max_jerk: f64,
    },
    /// Parametrik dalga, nokta tablosu veya matematiksel formül eğrisi izle.
    FollowCurve {
        curve: CurveSource,
        indep: ActionIndepVar,
    },
    /// Güvenli boşta çıkışa (safe_output) çek.
    SafeIdle,
}

impl StageAction {
    pub fn kind_name(&self) -> &'static str {
        match self {
            StageAction::HoldCurrent => "Mevcut Değeri Tut",
            StageAction::ConstantTarget(_) => "Sabit Hedef",
            StageAction::RampTo { .. } => "Rampa",
            StageAction::SCurveTo { .. } => "S-Curve",
            StageAction::FollowCurve { curve, .. } => curve.kind_name(),
            StageAction::SafeIdle => "Güvenli Boşta (Safe Idle)",
        }
    }
}

/// Sensör karşılaştırma operatörü.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum CompareOp {
    GreaterOrEqual,
    LessOrEqual,
    InTolerance { tolerance: f64 },
}

impl CompareOp {
    pub fn display_name(&self) -> &'static str {
        match self {
            CompareOp::GreaterOrEqual => ">=",
            CompareOp::LessOrEqual => "<=",
            CompareOp::InTolerance { .. } => "Hedef ± Tol",
        }
    }
}

/// Bir sonraki kaskat adımına geçiş koşulu.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum TransitionCondition {
    ControllerTargetReached {
        controller_id: usize,
        target: f64,
        tolerance: f64,
        dwell_ms: f64,
    },
    SensorCondition {
        channel_id: usize,
        op: CompareOp,
        target: f64,
        dwell_ms: f64,
    },
    StageDuration {
        seconds: f64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum LogicCombine {
    #[default]
    AllAnd,
    AnyOr,
}

impl LogicCombine {
    pub fn display_name(&self) -> &'static str {
        match self {
            LogicCombine::AllAnd => "TÜMÜ SAĞLANINCA (VE / AND)",
            LogicCombine::AnyOr => "HERHANGİ BİRİ (VEYA / OR)",
        }
    }
}

/// Kaskat koşul değerlendirmesi sonucu atlanacak hedef.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum StageJumpTarget {
    #[default]
    NextStage,
    StageIndex(usize),
    FinishLoop,
    StopTest,
    SafetyTrip,
}

impl StageJumpTarget {
    pub fn display_name(&self) -> String {
        match self {
            StageJumpTarget::NextStage => "Sonraki Adım".into(),
            StageJumpTarget::StageIndex(i) => format!("Adım #{}", i + 1),
            StageJumpTarget::FinishLoop => "Loop'u Tamamla".into(),
            StageJumpTarget::StopTest => "Testi Durdur".into(),
            StageJumpTarget::SafetyTrip => "Emniyet Duruşu".into(),
        }
    }
}

/// Koşul sağlanmadığında ("Değilse / ELSE") nasıl davranılacağını belirler.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum ElseBranchMode {
    #[default]
    Disabled,
    /// Koşulu hemen değerlendir: sağlanıyorsa `on_true`, sağlanmıyorsa `on_false` hedefine atla.
    ImmediateCheck,
    /// `check_after_s` süresine kadar koşul sağlanırsa `on_true`; süre dolduğunda sağlanmadıysa `on_false` hedefine atla.
    AfterDuration { check_after_s: f64 },
    /// `timeout_s` dolduğunda koşul sağlanmadıysa emniyet duruşu yerine `on_false` hedefine atla.
    OnTimeout,
}

impl ElseBranchMode {
    pub fn display_name(&self) -> &'static str {
        match self {
            ElseBranchMode::Disabled => "Kapalı (Klasik)",
            ElseBranchMode::ImmediateCheck => "Anlık Kontrol (IF / ELSE)",
            ElseBranchMode::AfterDuration { .. } => "Süre Dolunca (s)",
            ElseBranchMode::OnTimeout => "Zaman Aşımında (Timeout)",
        }
    }
}

/// Bir kaskat adımı: paralel kontrolcü eylemleri ve koşullu geçiş / dallanma kuralları.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CascadeStage {
    pub name: String,
    /// `(controller_id, action)` çiftleri; adıma girildiği anda **eşzamanlı** etkinleşir.
    pub actions: Vec<(usize, StageAction)>,
    pub combine: LogicCombine,
    pub conditions: Vec<TransitionCondition>,
    /// Opsiyonel adım zaman aşımı emniyeti (saniye).
    pub timeout_s: Option<f64>,
    /// `% Tamamlanma` çubuğu için tahmini adım süresi (saniye).
    pub nominal_duration_s: f64,
    /// Koşul sağlandığında ("EĞER doğruysa") gidilecek hedef.
    #[serde(default)]
    pub on_true: StageJumpTarget,
    /// Koşul sağlanmadığında ("DEĞİLSE") gidilecek hedef.
    #[serde(default)]
    pub on_false: StageJumpTarget,
    /// "DEĞİLSE" dalının değerlendirme modu.
    #[serde(default)]
    pub else_mode: ElseBranchMode,
    /// Formül önbellekleri (RT'de sıfır heap tahsisatı).
    #[serde(skip)]
    compiled_formulas: Vec<Option<CompiledFormula>>,
}

impl CascadeStage {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            actions: Vec::new(),
            combine: LogicCombine::AllAnd,
            conditions: Vec::new(),
            timeout_s: Some(15.0),
            nominal_duration_s: 2.0,
            on_true: StageJumpTarget::NextStage,
            on_false: StageJumpTarget::NextStage,
            else_mode: ElseBranchMode::Disabled,
            compiled_formulas: Vec::new(),
        }
    }

    /// "Eğer böyle olursa şu adıma, olmazsa bu adıma git" hazır koşullu dallanma adımı.
    pub fn new_conditional_branch(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            actions: vec![(0, StageAction::HoldCurrent)],
            combine: LogicCombine::AllAnd,
            conditions: vec![TransitionCondition::SensorCondition {
                channel_id: 1,
                op: CompareOp::GreaterOrEqual,
                target: 15.0,
                dwell_ms: 50.0,
            }],
            timeout_s: Some(10.0),
            nominal_duration_s: 1.0,
            on_true: StageJumpTarget::NextStage,
            on_false: StageJumpTarget::StageIndex(0),
            else_mode: ElseBranchMode::AfterDuration { check_after_s: 1.0 },
            compiled_formulas: Vec::new(),
        }
    }

    pub fn rebuild_caches(&mut self) -> Result<(), String> {
        self.compiled_formulas.clear();
        self.compiled_formulas.reserve(self.actions.len());
        for (_, action) in &mut self.actions {
            match action {
                StageAction::FollowCurve { curve, .. } => match curve {
                    CurveSource::Formula(expr) => {
                        let cf = CompiledFormula::compile(expr)?;
                        self.compiled_formulas.push(Some(cf));
                    }
                    CurveSource::Table(tbl) => {
                        tbl.rebuild_cache();
                        self.compiled_formulas.push(None);
                    }
                    CurveSource::Waveform(_) => self.compiled_formulas.push(None),
                },
                _ => self.compiled_formulas.push(None),
            }
        }
        Ok(())
    }

    pub fn formula_at(&self, action_idx: usize) -> Option<&CompiledFormula> {
        self.compiled_formulas
            .get(action_idx)
            .and_then(|o| o.as_ref())
    }
}

/// Senaryo döngü (loop) modu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScenarioLoopMode {
    SingleRun,
    FiniteLoops { count: u64 },
    InfiniteLoop,
}

impl Default for ScenarioLoopMode {
    fn default() -> Self {
        ScenarioLoopMode::FiniteLoops { count: 5 }
    }
}

impl ScenarioLoopMode {
    pub fn target_loops_u64(&self) -> u64 {
        match self {
            ScenarioLoopMode::SingleRun => 1,
            ScenarioLoopMode::FiniteLoops { count } => (*count).max(1),
            ScenarioLoopMode::InfiniteLoop => 0,
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            ScenarioLoopMode::SingleRun => "Tek Sefer (1 Loop)",
            ScenarioLoopMode::FiniteLoops { .. } => "Belirli Loop Sayısı (N)",
            ScenarioLoopMode::InfiniteLoop => "Süresiz Loop",
        }
    }
}

/// Native çoklu-aktüatör kaskat senaryosu.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CascadeScenario {
    pub name: String,
    pub description: String,
    pub domain_badge: ScenarioDomainMode,
    #[serde(default)]
    pub axis_config: ScenarioAxisConfig,
    pub loop_mode: ScenarioLoopMode,
    pub loop_hz: f64,
    pub stages: Vec<CascadeStage>,
}

impl CascadeScenario {
    pub fn rebuild_caches(&mut self) -> Result<(), String> {
        for s in &mut self.stages {
            s.rebuild_caches()?;
        }
        Ok(())
    }

    /// Kullanıcının örnek verdiği senaryo:
    /// Adım 1: Silindir A x=40 mm konumuna gider (B ve C kapalı/sıfır).
    /// Adım 2: Silindir A 40 mm'de tutarken aynı anda Vana B y=32 L/min akışa, Silindir C z=18.5 kN kuvvete ayarlanır.
    /// Adım 3: Yük/akış boşaltılır ve Silindir A 0 mm konumuna döner.
    pub fn preset_cascade_a_then_bc() -> Self {
        let mut s1 = CascadeStage::new("Adım 1: Silindir A Hedef Konuma Git");
        s1.actions = vec![
            (
                0,
                StageAction::SCurveTo {
                    target: 40.0,
                    max_vel: 50.0,
                    max_acc: 150.0,
                    max_jerk: 800.0,
                },
            ),
            (1, StageAction::ConstantTarget(0.0)),
            (2, StageAction::ConstantTarget(0.0)),
        ];
        s1.combine = LogicCombine::AllAnd;
        s1.conditions = vec![TransitionCondition::ControllerTargetReached {
            controller_id: 0,
            target: 40.0,
            tolerance: 1.0,
            dwell_ms: 80.0,
        }];
        s1.timeout_s = Some(10.0);
        s1.nominal_duration_s = 1.6;

        let mut s2 = CascadeStage::new("Adım 2: Eşzamanlı Vana B Akış & Silindir C Kuvvet");
        s2.actions = vec![
            (0, StageAction::HoldCurrent),
            (
                1,
                StageAction::RampTo {
                    target: 32.0,
                    duration_s: 0.4,
                },
            ),
            (
                2,
                StageAction::RampTo {
                    target: 18.5,
                    duration_s: 0.4,
                },
            ),
        ];
        s2.combine = LogicCombine::AllAnd;
        s2.conditions = vec![
            TransitionCondition::ControllerTargetReached {
                controller_id: 1,
                target: 32.0,
                tolerance: 1.8,
                dwell_ms: 100.0,
            },
            TransitionCondition::ControllerTargetReached {
                controller_id: 2,
                target: 18.5,
                tolerance: 1.2,
                dwell_ms: 100.0,
            },
            TransitionCondition::StageDuration { seconds: 1.2 },
        ];
        s2.timeout_s = Some(10.0);
        s2.nominal_duration_s = 1.4;

        let mut s3 = CascadeStage::new("Adım 3: Boşaltma ve Başlangıca Dönüş");
        s3.actions = vec![
            (
                1,
                StageAction::RampTo {
                    target: 0.0,
                    duration_s: 0.3,
                },
            ),
            (
                2,
                StageAction::RampTo {
                    target: 0.0,
                    duration_s: 0.3,
                },
            ),
            (
                0,
                StageAction::SCurveTo {
                    target: 0.0,
                    max_vel: 50.0,
                    max_acc: 150.0,
                    max_jerk: 800.0,
                },
            ),
        ];
        s3.combine = LogicCombine::AllAnd;
        s3.conditions = vec![TransitionCondition::ControllerTargetReached {
            controller_id: 0,
            target: 0.0,
            tolerance: 1.0,
            dwell_ms: 80.0,
        }];
        s3.timeout_s = Some(10.0);
        s3.nominal_duration_s = 1.6;

        let mut sc = Self {
            name: "Kaskat: Silindir A -> Vana B Akış & Silindir C Kuvvet".into(),
            description: "A silindiri 40 mm konumuna ulaştığında aynı anda B vanası 32 L/min akışa ve C silindiri 18.5 kN kuvvete ayarlanır.".into(),
            domain_badge: ScenarioDomainMode::PositionForce,
            axis_config: ScenarioAxisConfig::from_domain_mode(ScenarioDomainMode::PositionForce, UnitSystem::Metric),
            loop_mode: ScenarioLoopMode::FiniteLoops { count: 5 },
            loop_hz: crate::DEFAULT_LOOP_HZ,
            stages: vec![s1, s2, s3],
        };
        let _ = sc.rebuild_caches();
        sc
    }

    pub fn preset_position_time_scurve() -> Self {
        let mut s1 = CascadeStage::new("İleri Hareket (0 -> 50 mm)");
        s1.actions = vec![
            (
                0,
                StageAction::SCurveTo {
                    target: 50.0,
                    max_vel: 45.0,
                    max_acc: 140.0,
                    max_jerk: 700.0,
                },
            ),
            (1, StageAction::SafeIdle),
            (2, StageAction::SafeIdle),
        ];
        s1.conditions = vec![TransitionCondition::ControllerTargetReached {
            controller_id: 0,
            target: 50.0,
            tolerance: 1.0,
            dwell_ms: 60.0,
        }];
        s1.nominal_duration_s = 1.8;

        let mut s2 = CascadeStage::new("Geri Dönüş (50 -> 0 mm)");
        s2.actions = vec![(
            0,
            StageAction::SCurveTo {
                target: 0.0,
                max_vel: 45.0,
                max_acc: 140.0,
                max_jerk: 700.0,
            },
        )];
        s2.conditions = vec![TransitionCondition::ControllerTargetReached {
            controller_id: 0,
            target: 0.0,
            tolerance: 1.0,
            dwell_ms: 60.0,
        }];
        s2.nominal_duration_s = 1.8;

        let mut sc = Self {
            name: "Konum-Zaman (S-Curve Çevrim - 10 Loop)".into(),
            description: "Silindir A üzerinde jerk-sınırlı 7-segment S-Curve konum-zaman yorulma testi.".into(),
            domain_badge: ScenarioDomainMode::PositionTime,
            axis_config: ScenarioAxisConfig::from_domain_mode(ScenarioDomainMode::PositionTime, UnitSystem::Metric),
            loop_mode: ScenarioLoopMode::FiniteLoops { count: 10 },
            loop_hz: crate::DEFAULT_LOOP_HZ,
            stages: vec![s1, s2],
        };
        let _ = sc.rebuild_caches();
        sc
    }

    pub fn preset_force_time_formula() -> Self {
        let mut s1 = CascadeStage::new("Harmonik Kuvvet Profili");
        s1.actions = vec![
            (0, StageAction::SafeIdle),
            (1, StageAction::SafeIdle),
            (
                2,
                StageAction::FollowCurve {
                    curve: CurveSource::Formula(
                        "12 + 10 * sin(2 * pi * 0.5 * t) + 2.5 * sin(2 * pi * 1.0 * t)".into(),
                    ),
                    indep: ActionIndepVar::StageTime,
                },
            ),
        ];
        s1.conditions = vec![TransitionCondition::StageDuration { seconds: 4.0 }];
        s1.nominal_duration_s = 4.0;

        let mut sc = Self {
            name: "Kuvvet-Zaman (Matematiksel Formül - 5 Loop)".into(),
            description: "Silindir C üzerinde saf Rust matematiksel eğri formülüyle harmonik kuvvet testi.".into(),
            domain_badge: ScenarioDomainMode::ForceTime,
            axis_config: ScenarioAxisConfig::from_domain_mode(ScenarioDomainMode::ForceTime, UnitSystem::Metric),
            loop_mode: ScenarioLoopMode::FiniteLoops { count: 5 },
            loop_hz: crate::DEFAULT_LOOP_HZ,
            stages: vec![s1],
        };
        let _ = sc.rebuild_caches();
        sc
    }

    pub fn preset_position_force_table() -> Self {
        let mut force_table = TableProfile::new(
            vec![
                (0.0, 0.0),
                (10.0, 7.5),
                (25.0, 21.0),
                (40.0, 29.0),
                (50.0, 32.0),
            ],
            TableInterpMode::MonotoneCubicPchip,
            TableRepeatMode::OnceHoldLast,
        );
        force_table.rebuild_cache();

        let mut s1 = CascadeStage::new("Konum Tarama + F = Tablo(Konum_A)");
        s1.actions = vec![
            (
                0,
                StageAction::FollowCurve {
                    curve: CurveSource::Waveform(WaveformKind::Sine {
                        offset: 25.0,
                        amplitude: 23.0,
                        freq_hz: 0.25,
                        phase_deg: -90.0,
                    }),
                    indep: ActionIndepVar::StageTime,
                },
            ),
            (1, StageAction::SafeIdle),
            (
                2,
                StageAction::FollowCurve {
                    curve: CurveSource::Table(force_table),
                    indep: ActionIndepVar::ChannelValue(0),
                },
            ),
        ];
        s1.conditions = vec![TransitionCondition::StageDuration { seconds: 4.0 }];
        s1.nominal_duration_s = 4.0;

        let mut sc = Self {
            name: "Konum-Kuvvet (Tablo F = f(x) - 3 Loop)".into(),
            description: "Silindir A konum taraması yaparken Silindir C kuvvet hedefi PCHIP tablo eğrisinden okunur.".into(),
            domain_badge: ScenarioDomainMode::PositionForce,
            axis_config: ScenarioAxisConfig::from_domain_mode(ScenarioDomainMode::PositionForce, UnitSystem::Metric),
            loop_mode: ScenarioLoopMode::FiniteLoops { count: 3 },
            loop_hz: crate::DEFAULT_LOOP_HZ,
            stages: vec![s1],
        };
        let _ = sc.rebuild_caches();
        sc
    }

    pub fn default_presets() -> Vec<Self> {
        vec![
            Self::preset_cascade_a_then_bc(),
            Self::preset_position_time_scurve(),
            Self::preset_force_time_formula(),
            Self::preset_position_force_table(),
        ]
    }
}

/// Bir kaskat yürütme adımının çıktısı.
#[derive(Debug, Clone, Copy)]
pub struct CascadeStepResult {
    pub targets: [ProfilePoint; MAX_CONTROLLERS],
    pub active_mask: [bool; MAX_CONTROLLERS],
    pub safe_idle_mask: [bool; MAX_CONTROLLERS],
    pub active_stage_idx: usize,
    pub total_stages: usize,
    pub completed_loops: u64,
    pub target_loops: u64,
    pub completion_pct: f64,
    pub eta_remaining_s: f64,
    pub finished: bool,
    pub stage_timed_out: bool,
    pub timeout_limit_s: f64,
    pub stage_changed: bool,
}

/// Sıfır bellek tahsisatlı kaskat durum makinesi ve `% Tamamlanma` + `ETA` hesaplayıcısı.
#[derive(Debug, Clone)]
pub struct CascadeExecutor {
    pub active_stage: usize,
    pub stage_elapsed_s: f64,
    pub loop_elapsed_s: f64,
    pub completed_loops: u64,
    pub ema_loop_duration_s: f64,
    pub finished: bool,
    condition_dwell_s: [f64; MAX_STAGE_CONDITIONS],
    stage_entry_targets: [f64; MAX_CONTROLLERS],
    stage_entry_actuals: [f64; MAX_CONTROLLERS],
    last_targets: [f64; MAX_CONTROLLERS],
    entered_current_stage: bool,
}

impl Default for CascadeExecutor {
    fn default() -> Self {
        Self::new()
    }
}

impl CascadeExecutor {
    pub fn new() -> Self {
        Self {
            active_stage: 0,
            stage_elapsed_s: 0.0,
            loop_elapsed_s: 0.0,
            completed_loops: 0,
            ema_loop_duration_s: 0.0,
            finished: false,
            condition_dwell_s: [0.0; MAX_STAGE_CONDITIONS],
            stage_entry_targets: [0.0; MAX_CONTROLLERS],
            stage_entry_actuals: [0.0; MAX_CONTROLLERS],
            last_targets: [0.0; MAX_CONTROLLERS],
            entered_current_stage: false,
        }
    }

    pub fn reset(&mut self, initial_actuals: &[f64; MAX_CONTROLLERS]) {
        self.active_stage = 0;
        self.stage_elapsed_s = 0.0;
        self.loop_elapsed_s = 0.0;
        self.completed_loops = 0;
        self.ema_loop_duration_s = 0.0;
        self.finished = false;
        self.condition_dwell_s = [0.0; MAX_STAGE_CONDITIONS];
        self.stage_entry_targets = *initial_actuals;
        self.stage_entry_actuals = *initial_actuals;
        self.last_targets = *initial_actuals;
        self.entered_current_stage = true;
    }

    /// Tek kontrol çevrimi yürütür (tahsisatsız).
    pub fn step(
        &mut self,
        scenario: &CascadeScenario,
        controllers: &[ControllerConfig],
        channel_eng: &[f64; 12],
        total_elapsed_s: f64,
        dt_s: f64,
    ) -> CascadeStepResult {
        let total_stages = scenario.stages.len();
        let target_loops = scenario.loop_mode.target_loops_u64();

        if total_stages == 0 || self.finished {
            return CascadeStepResult {
                targets: [ProfilePoint::default(); MAX_CONTROLLERS],
                active_mask: [false; MAX_CONTROLLERS],
                safe_idle_mask: [true; MAX_CONTROLLERS],
                active_stage_idx: total_stages.saturating_sub(1),
                total_stages,
                completed_loops: self.completed_loops,
                target_loops,
                completion_pct: if self.finished { 100.0 } else { 0.0 },
                eta_remaining_s: 0.0,
                finished: self.finished,
                stage_timed_out: false,
                timeout_limit_s: 0.0,
                stage_changed: false,
            };
        }

        if self.active_stage >= total_stages {
            self.active_stage = 0;
        }

        let mut actuals = [0.0f64; MAX_CONTROLLERS];
        for c in controllers {
            if c.id < MAX_CONTROLLERS && c.feedback_channel < channel_eng.len() {
                actuals[c.id] = channel_eng[c.feedback_channel];
            }
        }

        let mut stage_changed = false;
        if !self.entered_current_stage {
            self.stage_entry_actuals = actuals;
            self.stage_entry_targets = self.last_targets;
            self.condition_dwell_s = [0.0; MAX_STAGE_CONDITIONS];
            self.stage_elapsed_s = 0.0;
            self.entered_current_stage = true;
            stage_changed = true;
        }

        let stage = &scenario.stages[self.active_stage];
        let mut targets = [ProfilePoint::default(); MAX_CONTROLLERS];
        let mut active_mask = [false; MAX_CONTROLLERS];
        let mut safe_idle_mask = [false; MAX_CONTROLLERS];

        // Varsayılan: bu adımda eylemi belirtilmeyen kontrolcü önceki hedefini korur
        for id in 0..MAX_CONTROLLERS {
            targets[id].value = self.last_targets[id];
        }

        let vars = FormulaVars {
            t: self.stage_elapsed_s,
            x: actuals[0],
            f: actuals[2],
            cycle: self.completed_loops as f64,
        };

        for (action_idx, &(ctrl_id, ref action)) in stage.actions.iter().enumerate() {
            if ctrl_id >= MAX_CONTROLLERS {
                continue;
            }
            active_mask[ctrl_id] = true;
            let entry_val = self.stage_entry_actuals[ctrl_id];
            match action {
                StageAction::HoldCurrent => {
                    targets[ctrl_id] = ProfilePoint {
                        value: self.stage_entry_targets[ctrl_id],
                        ..Default::default()
                    };
                }
                StageAction::ConstantTarget(v) => {
                    targets[ctrl_id] = ProfilePoint {
                        value: *v,
                        ..Default::default()
                    };
                }
                StageAction::RampTo { target, duration_s } => {
                    let dur = duration_s.max(1e-4);
                    let frac = (self.stage_elapsed_s / dur).clamp(0.0, 1.0);
                    let val = entry_val + (target - entry_val) * frac;
                    let vel = if self.stage_elapsed_s < dur {
                        (target - entry_val) / dur
                    } else {
                        0.0
                    };
                    targets[ctrl_id] = ProfilePoint {
                        value: val,
                        vel,
                        acc: 0.0,
                        jerk: 0.0,
                    };
                }
                StageAction::SCurveTo {
                    target,
                    max_vel,
                    max_acc,
                    max_jerk,
                } => {
                    targets[ctrl_id] = eval_scurve_7seg(
                        entry_val,
                        *target,
                        *max_vel,
                        *max_acc,
                        *max_jerk,
                        false,
                        self.stage_elapsed_s,
                    );
                }
                StageAction::FollowCurve { curve, indep } => {
                    let (u, wrt) = match *indep {
                        ActionIndepVar::StageTime => (self.stage_elapsed_s, IndepVar::Time),
                        ActionIndepVar::TotalTime => (total_elapsed_s, IndepVar::Time),
                        ActionIndepVar::ChannelValue(ch) => {
                            let val = channel_eng.get(ch).copied().unwrap_or(0.0);
                            (val, if ch == 1 { IndepVar::Force } else { IndepVar::Position })
                        }
                    };
                    let mut v_local = vars;
                    if *indep == ActionIndepVar::TotalTime {
                        v_local.t = total_elapsed_s;
                    }
                    targets[ctrl_id] = match curve {
                        CurveSource::Waveform(w) => w.eval(u),
                        CurveSource::Table(t) => t.eval(u).0,
                        CurveSource::Formula(expr) => {
                            if let Some(cf) = stage.formula_at(action_idx) {
                                cf.eval_with_derivatives(v_local, wrt)
                            } else if let Ok(cf) = CompiledFormula::compile(expr) {
                                cf.eval_with_derivatives(v_local, wrt)
                            } else {
                                ProfilePoint::default()
                            }
                        }
                    };
                }
                StageAction::SafeIdle => {
                    safe_idle_mask[ctrl_id] = true;
                    targets[ctrl_id] = ProfilePoint::default();
                }
            }
            self.last_targets[ctrl_id] = targets[ctrl_id].value;
        }

        // Adım süresi ilerlet
        self.stage_elapsed_s += dt_s;
        self.loop_elapsed_s += dt_s;

        // Adım içi yaklaşma (% progress) ve geçiş koşulu kontrolü
        let mut stage_timed_out = false;
        let mut timeout_limit_s = 0.0;
        if let Some(to) = stage.timeout_s {
            if to > 0.0 && self.stage_elapsed_s >= to {
                stage_timed_out = true;
                timeout_limit_s = to;
            }
        }

        let mut satisfied_count = 0usize;
        let cond_count = stage.conditions.len().min(MAX_STAGE_CONDITIONS);
        let mut progress_sum = 0.0f64;
        let mut progress_terms = 0usize;

        for (i, cond) in stage.conditions.iter().take(MAX_STAGE_CONDITIONS).enumerate() {
            let (raw_ok, dwell_req_s, sub_prog) = match *cond {
                TransitionCondition::ControllerTargetReached {
                    controller_id,
                    target,
                    tolerance,
                    dwell_ms,
                } => {
                    let cur = if controller_id < MAX_CONTROLLERS {
                        actuals[controller_id]
                    } else {
                        0.0
                    };
                    let start = if controller_id < MAX_CONTROLLERS {
                        self.stage_entry_actuals[controller_id]
                    } else {
                        0.0
                    };
                    let err = (cur - target).abs();
                    let denom = (target - start).abs();
                    let p = if err <= tolerance.max(1e-6) {
                        1.0
                    } else if denom > 1e-4 {
                        (1.0 - err / denom).clamp(0.0, 0.99)
                    } else {
                        0.0
                    };
                    (err <= tolerance.max(1e-6), dwell_ms.max(0.0) * 1e-3, p)
                }
                TransitionCondition::SensorCondition {
                    channel_id,
                    op,
                    target,
                    dwell_ms,
                } => {
                    let cur = channel_eng.get(channel_id).copied().unwrap_or(0.0);
                    let ok = match op {
                        CompareOp::GreaterOrEqual => cur >= target,
                        CompareOp::LessOrEqual => cur <= target,
                        CompareOp::InTolerance { tolerance } => (cur - target).abs() <= tolerance.abs(),
                    };
                    (ok, dwell_ms.max(0.0) * 1e-3, if ok { 1.0 } else { 0.0 })
                }
                TransitionCondition::StageDuration { seconds } => {
                    let req = seconds.max(1e-4);
                    let p = (self.stage_elapsed_s / req).clamp(0.0, 1.0);
                    (self.stage_elapsed_s >= req, 0.0, p)
                }
            };

            if raw_ok {
                self.condition_dwell_s[i] += dt_s;
            } else {
                self.condition_dwell_s[i] = 0.0;
            }
            if raw_ok && self.condition_dwell_s[i] >= dwell_req_s {
                satisfied_count += 1;
            }
            progress_sum += sub_prog;
            progress_terms += 1;
        }

        let stage_progress = if progress_terms > 0 {
            (progress_sum / (progress_terms as f64)).clamp(0.0, 0.995)
        } else {
            let nom = stage.nominal_duration_s.max(0.1);
            (self.stage_elapsed_s / nom).clamp(0.0, 0.995)
        };

        let should_advance = if cond_count == 0 {
            self.stage_elapsed_s >= stage.nominal_duration_s.max(0.1)
        } else {
            match stage.combine {
                LogicCombine::AllAnd => satisfied_count == cond_count,
                LogicCombine::AnyOr => satisfied_count > 0,
            }
        };

        if should_advance {
            self.apply_jump_target(stage.on_true, total_stages, target_loops, &mut stage_timed_out);
        } else {
            let trigger_else = match stage.else_mode {
                ElseBranchMode::Disabled => false,
                ElseBranchMode::ImmediateCheck => true,
                ElseBranchMode::AfterDuration { check_after_s } => {
                    self.stage_elapsed_s >= check_after_s.max(0.0)
                }
                ElseBranchMode::OnTimeout => stage_timed_out,
            };
            if trigger_else {
                if stage.on_false != StageJumpTarget::SafetyTrip {
                    stage_timed_out = false;
                }
                self.apply_jump_target(
                    stage.on_false,
                    total_stages,
                    target_loops,
                    &mut stage_timed_out,
                );
            }
        }

        // Kesintisiz `% Tamamlanma` ve `ETA` hesabı
        let loop_fraction = if self.finished {
            1.0
        } else {
            ((self.active_stage as f64) + stage_progress) / (total_stages as f64)
        };
        let completion_pct = if self.finished {
            100.0
        } else if target_loops > 0 {
            (((self.completed_loops as f64) + loop_fraction) / (target_loops as f64) * 100.0)
                .clamp(0.0, 99.99)
        } else {
            (loop_fraction * 100.0).clamp(0.0, 100.0)
        };

        let est_loop_dur = if self.ema_loop_duration_s > 0.0 {
            self.ema_loop_duration_s
        } else {
            scenario
                .stages
                .iter()
                .map(|s| s.nominal_duration_s.max(0.1))
                .sum::<f64>()
        };
        let eta_remaining_s = if self.finished || target_loops == 0 {
            0.0
        } else {
            let rem_loops = (target_loops.saturating_sub(self.completed_loops)) as f64 - loop_fraction;
            (rem_loops.max(0.0) * est_loop_dur).max(0.0)
        };

        CascadeStepResult {
            targets,
            active_mask,
            safe_idle_mask,
            active_stage_idx: self.active_stage,
            total_stages,
            completed_loops: self.completed_loops,
            target_loops,
            completion_pct,
            eta_remaining_s,
            finished: self.finished,
            stage_timed_out,
            timeout_limit_s,
            stage_changed,
        }
    }

    fn apply_jump_target(
        &mut self,
        target: StageJumpTarget,
        total_stages: usize,
        target_loops: u64,
        stage_timed_out: &mut bool,
    ) {
        match target {
            StageJumpTarget::NextStage => {
                if self.active_stage + 1 < total_stages {
                    self.active_stage += 1;
                    self.entered_current_stage = false;
                } else {
                    self.complete_loop(target_loops);
                }
            }
            StageJumpTarget::StageIndex(idx) => {
                self.active_stage = idx.min(total_stages.saturating_sub(1));
                self.entered_current_stage = false;
            }
            StageJumpTarget::FinishLoop => {
                self.complete_loop(target_loops);
            }
            StageJumpTarget::StopTest => {
                self.finished = true;
            }
            StageJumpTarget::SafetyTrip => {
                *stage_timed_out = true;
            }
        }
    }

    fn complete_loop(&mut self, target_loops: u64) {
        self.completed_loops += 1;
        if self.ema_loop_duration_s <= 1e-6 {
            self.ema_loop_duration_s = self.loop_elapsed_s.max(0.05);
        } else {
            self.ema_loop_duration_s =
                0.75 * self.ema_loop_duration_s + 0.25 * self.loop_elapsed_s.max(0.05);
        }
        self.loop_elapsed_s = 0.0;
        self.active_stage = 0;
        self.entered_current_stage = false;
        if target_loops > 0 && self.completed_loops >= target_loops {
            self.finished = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cascade_a_triggers_simultaneous_b_and_c_and_completes_finite_loops() {
        let mut sc = CascadeScenario::preset_cascade_a_then_bc();
        sc.loop_mode = ScenarioLoopMode::FiniteLoops { count: 2 };
        let ctrls = ControllerConfig::default_three_controllers();
        let mut exec = CascadeExecutor::new();
        let mut ch = [0.0f64; 12];
        exec.reset(&[0.0; MAX_CONTROLLERS]);

        // Adım 1 başlangıcında: Silindir A hedefe gider, Vana B ve Silindir C = 0
        let r0 = exec.step(&sc, &ctrls, &ch, 0.0, 0.02);
        assert_eq!(r0.active_stage_idx, 0);
        assert_eq!(r0.targets[1].value, 0.0);
        assert_eq!(r0.targets[2].value, 0.0);

        // Silindir A 40.0 mm konumuna ulaştığında ve dwell tamamlandığında Adım 2'ye geçmeli
        ch[0] = 40.0;
        let mut reached_stage2 = false;
        let mut saw_simultaneous_bc = false;
        for k in 1..200 {
            let r = exec.step(&sc, &ctrls, &ch, k as f64 * 0.02, 0.02);
            if r.active_stage_idx == 1 {
                reached_stage2 = true;
                if r.targets[1].value > 1.0 && r.targets[2].value > 1.0 {
                    saw_simultaneous_bc = true;
                    break;
                }
            }
        }
        assert!(reached_stage2, "Silindir A 40 mm'ye varınca Adım 2 başlamalıydı");
        assert!(saw_simultaneous_bc, "Adım 2'de Vana B ve Silindir C aynı anda çalışmalıydı");
    }

    #[test]
    fn cascade_conditional_branch_immediate_true_and_false_jumps() {
        let mut branch = CascadeStage::new_conditional_branch("Karar");
        branch.conditions = vec![TransitionCondition::SensorCondition {
            channel_id: 1,
            op: CompareOp::GreaterOrEqual,
            target: 20.0,
            dwell_ms: 0.0,
        }];
        branch.else_mode = ElseBranchMode::ImmediateCheck;
        branch.on_true = StageJumpTarget::StageIndex(2);
        branch.on_false = StageJumpTarget::StageIndex(3);

        let sc = CascadeScenario {
            name: "Branch Immediate".into(),
            description: String::new(),
            domain_badge: ScenarioDomainMode::ForceTime,
            axis_config: ScenarioAxisConfig::default(),
            loop_mode: ScenarioLoopMode::SingleRun,
            loop_hz: 20.0,
            stages: vec![
                branch,
                CascadeStage::new("S1"),
                CascadeStage::new("S2_TRUE"),
                CascadeStage::new("S3_FALSE"),
            ],
        };
        let ctrls = ControllerConfig::default_three_controllers();

        // Koşul doğru -> Adım #3 (indeks 2)
        let mut exec = CascadeExecutor::new();
        exec.reset(&[0.0; MAX_CONTROLLERS]);
        let mut ch = [0.0f64; 12];
        ch[1] = 25.0;
        let r_true = exec.step(&sc, &ctrls, &ch, 0.0, 0.05);
        assert_eq!(r_true.active_stage_idx, 2);

        // Koşul yanlış -> Adım #4 (indeks 3)
        let mut exec2 = CascadeExecutor::new();
        exec2.reset(&[0.0; MAX_CONTROLLERS]);
        ch[1] = 5.0;
        let r_false = exec2.step(&sc, &ctrls, &ch, 0.0, 0.05);
        assert_eq!(r_false.active_stage_idx, 3);
    }

    #[test]
    fn cascade_conditional_branch_after_duration_else_retry_and_stop() {
        let mut s0 = CascadeStage::new_conditional_branch("Basınç Kontrol");
        s0.conditions = vec![TransitionCondition::SensorCondition {
            channel_id: 3,
            op: CompareOp::GreaterOrEqual,
            target: 100.0,
            dwell_ms: 0.0,
        }];
        s0.else_mode = ElseBranchMode::AfterDuration { check_after_s: 0.5 };
        s0.on_true = StageJumpTarget::StageIndex(1);
        s0.on_false = StageJumpTarget::StageIndex(2);

        let sc = CascadeScenario {
            name: "Branch AfterDuration".into(),
            description: String::new(),
            domain_badge: ScenarioDomainMode::PositionForce,
            axis_config: ScenarioAxisConfig::default(),
            loop_mode: ScenarioLoopMode::SingleRun,
            loop_hz: 20.0,
            stages: vec![s0, CascadeStage::new("OK"), CascadeStage::new("FAIL")],
        };
        let ctrls = ControllerConfig::default_three_controllers();
        let mut exec = CascadeExecutor::new();
        exec.reset(&[0.0; MAX_CONTROLLERS]);
        let ch = [0.0f64; 12];

        // 0.5s dolmadan önce hala 0. adımda beklemeli
        for _ in 0..8 {
            let r = exec.step(&sc, &ctrls, &ch, 0.0, 0.05);
            assert_eq!(r.active_stage_idx, 0);
        }
        // 0.5s dolunca FAIL (indeks 2) dalına atlamalı
        let mut jumped_fail = false;
        for _ in 0..4 {
            let r = exec.step(&sc, &ctrls, &ch, 0.0, 0.05);
            if r.active_stage_idx == 2 {
                jumped_fail = true;
                break;
            }
        }
        assert!(jumped_fail, "Süre dolunca on_false hedefine atlanmalıydı");
    }

    #[test]
    fn cascade_conditional_branch_on_timeout_avoids_trip() {
        let mut s0 = CascadeStage::new("Timeout Yönlendirme");
        s0.conditions = vec![TransitionCondition::SensorCondition {
            channel_id: 1,
            op: CompareOp::GreaterOrEqual,
            target: 999.0,
            dwell_ms: 0.0,
        }];
        s0.timeout_s = Some(0.2);
        s0.else_mode = ElseBranchMode::OnTimeout;
        s0.on_false = StageJumpTarget::StopTest;

        let sc = CascadeScenario {
            name: "OnTimeout Stop".into(),
            description: String::new(),
            domain_badge: ScenarioDomainMode::ForceTime,
            axis_config: ScenarioAxisConfig::default(),
            loop_mode: ScenarioLoopMode::SingleRun,
            loop_hz: 20.0,
            stages: vec![s0],
        };
        let ctrls = ControllerConfig::default_three_controllers();
        let mut exec = CascadeExecutor::new();
        exec.reset(&[0.0; MAX_CONTROLLERS]);
        let ch = [0.0f64; 12];

        let mut last = exec.step(&sc, &ctrls, &ch, 0.0, 0.05);
        for _ in 0..6 {
            last = exec.step(&sc, &ctrls, &ch, 0.0, 0.05);
            if last.finished {
                break;
            }
        }
        assert!(last.finished, "OnTimeout StopTest ile temiz bitmeliydi");
        assert!(!last.stage_timed_out, "Emniyet duruşu tetiklenmemeliydi");
    }
}
