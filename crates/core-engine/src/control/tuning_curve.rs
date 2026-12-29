use crate::profiles::{
    eval_scurve_7seg, CompiledFormula, CurveSource, FormulaVars, IndepVar, ProfilePoint,
    TableInterpMode, TableProfile, TableRepeatMode, WaveformKind,
};
use serde::{Deserialize, Serialize};

/// PID Tuning "Komuta Git" hareket tipi.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum TuningMoveKind {
    InstantStep,
    LinearRamp {
        duration_s: f64,
    },
    SCurve {
        max_vel: f64,
        max_acc: f64,
        max_jerk: f64,
    },
}

impl Default for TuningMoveKind {
    fn default() -> Self {
        TuningMoveKind::SCurve {
            max_vel: 50.0,
            max_acc: 150.0,
            max_jerk: 800.0,
        }
    }
}

impl TuningMoveKind {
    pub fn display_name(&self) -> &'static str {
        match self {
            TuningMoveKind::InstantStep => "Anlık Step",
            TuningMoveKind::LinearRamp { .. } => "Doğrusal Rampa",
            TuningMoveKind::SCurve { .. } => "7-Segment S-Curve",
        }
    }
}

/// PID Tuning ekranında oluşturulup kaydedilebilen ve tek tıkla koşulabilen hazır test eğrisi.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TuningCurvePreset {
    pub name: String,
    pub description: String,
    pub curve: CurveSource,
    pub duration_s: f64,
    pub repeat: bool,
    #[serde(skip)]
    compiled_formula: Option<CompiledFormula>,
}

impl Default for TuningCurvePreset {
    fn default() -> Self {
        let mut p = Self {
            name: "Yeni Tuning Eğrisi".into(),
            description: String::new(),
            curve: CurveSource::Waveform(WaveformKind::Sine {
                offset: 15.0,
                amplitude: 15.0,
                freq_hz: 0.5,
                phase_deg: -90.0,
            }),
            duration_s: 4.0,
            repeat: true,
            compiled_formula: None,
        };
        let _ = p.rebuild_cache();
        p
    }
}

impl TuningCurvePreset {
    pub fn rebuild_cache(&mut self) -> Result<(), String> {
        match &mut self.curve {
            CurveSource::Formula(expr) => {
                let cf = CompiledFormula::compile(expr)?;
                self.compiled_formula = Some(cf);
                Ok(())
            }
            CurveSource::Table(tbl) => {
                tbl.rebuild_cache();
                self.compiled_formula = None;
                Ok(())
            }
            CurveSource::Waveform(_) => {
                self.compiled_formula = None;
                Ok(())
            }
        }
    }

    /// Gerçek zamanlı döngüde sıfır heap tahsisatıyla (ön-derlemeli önbellekle) profil üretir.
    #[inline]
    pub fn eval(&self, elapsed_s: f64) -> ProfilePoint {
        let t = if self.duration_s > 0.0 {
            if self.repeat {
                elapsed_s.rem_euclid(self.duration_s)
            } else {
                elapsed_s.clamp(0.0, self.duration_s)
            }
        } else {
            elapsed_s.max(0.0)
        };

        match &self.curve {
            CurveSource::Waveform(w) => w.eval(t),
            CurveSource::Table(tbl) => tbl.eval(t).0,
            CurveSource::Formula(expr) => {
                let vars = FormulaVars {
                    t,
                    x: 0.0,
                    f: 0.0,
                    cycle: if self.duration_s > 0.0 {
                        (elapsed_s / self.duration_s).floor()
                    } else {
                        0.0
                    },
                };
                if let Some(cf) = &self.compiled_formula {
                    cf.eval_with_derivatives(vars, IndepVar::Time)
                } else if let Ok(cf) = CompiledFormula::compile(expr) {
                    cf.eval_with_derivatives(vars, IndepVar::Time)
                } else {
                    ProfilePoint::default()
                }
            }
        }
    }

    /// Bir başlangıç değerinden hedefe `TuningMoveKind` ile profil değerlendirir.
    #[inline]
    pub fn eval_goto(start_val: f64, target: f64, move_kind: TuningMoveKind, elapsed_s: f64) -> ProfilePoint {
        let t = elapsed_s.max(0.0);
        match move_kind {
            TuningMoveKind::InstantStep => ProfilePoint {
                value: target,
                vel: 0.0,
                acc: 0.0,
                jerk: 0.0,
            },
            TuningMoveKind::LinearRamp { duration_s } => {
                let dur = duration_s.max(1e-4);
                let frac = (t / dur).clamp(0.0, 1.0);
                let vel = if t < dur { (target - start_val) / dur } else { 0.0 };
                ProfilePoint {
                    value: start_val + (target - start_val) * frac,
                    vel,
                    acc: 0.0,
                    jerk: 0.0,
                }
            }
            TuningMoveKind::SCurve {
                max_vel,
                max_acc,
                max_jerk,
            } => eval_scurve_7seg(start_val, target, max_vel, max_acc, max_jerk, false, t),
        }
    }

    /// 5 hazır endüstriyel PID Tuning eğrisi.
    pub fn default_presets() -> Vec<Self> {
        let stair_tbl = TableProfile::new(
            vec![
                (0.0, 0.0),
                (1.0, 10.0),
                (2.0, 20.0),
                (3.0, 30.0),
                (4.0, 15.0),
                (5.0, 0.0),
            ],
            TableInterpMode::StepHold,
            TableRepeatMode::Loop,
        );

        let mut list = vec![
            Self {
                name: "Adım Yanıtı (0 → 30)".into(),
                description: "Kp/Ki/Kd yükselme zamanı ve aşım (overshoot) testi için klasik adım darbesi.".into(),
                curve: CurveSource::Waveform(WaveformKind::Step {
                    start_val: 0.0,
                    target_val: 30.0,
                    step_time: 0.5,
                }),
                duration_s: 4.0,
                repeat: true,
                compiled_formula: None,
            },
            Self {
                name: "S-Curve Git-Gel (0 ↔ 40, FF Testi)".into(),
                description: "Velocity / Acceleration Feed-Forward ve yönlü kazanç ayarı için jerk-sınırlı hareket.".into(),
                curve: CurveSource::Waveform(WaveformKind::SCurve {
                    start_val: 0.0,
                    target_val: 40.0,
                    max_vel: 50.0,
                    max_acc: 150.0,
                    max_jerk: 800.0,
                    repeat_ping_pong: true,
                }),
                duration_s: 0.0,
                repeat: false,
                compiled_formula: None,
            },
            Self {
                name: "Sinüs Tarama (0.5 Hz, ±20)".into(),
                description: "Faz gecikmesi ve dinamik takip hatası analizi için pürüzsüz sinüs profili.".into(),
                curve: CurveSource::Waveform(WaveformKind::Sine {
                    offset: 20.0,
                    amplitude: 20.0,
                    freq_hz: 0.5,
                    phase_deg: -90.0,
                }),
                duration_s: 4.0,
                repeat: true,
                compiled_formula: None,
            },
            Self {
                name: "Çok Kademeli Merdiven Tablosu".into(),
                description: "Farklı stroke noktalarında ölü bölge (deadband) ve sürtünme testi.".into(),
                curve: CurveSource::Table(stair_tbl),
                duration_s: 5.0,
                repeat: true,
                compiled_formula: None,
            },
            Self {
                name: "Frekans Süpürme (Chirp Formül)".into(),
                description: "0.2 Hz → 2.0 Hz arası artan frekanslı rezonans ve çıkış filtresi (Biquad) testi.".into(),
                curve: CurveSource::Formula(
                    "20 + 15 * sin(2 * pi * (0.2 + 0.18 * t) * t)".into(),
                ),
                duration_s: 6.0,
                repeat: true,
                compiled_formula: None,
            },
        ];
        for p in &mut list {
            let _ = p.rebuild_cache();
        }
        list
    }
}
