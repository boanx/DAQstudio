use crate::calibration::PchipCurve;
use crate::profiles::ProfilePoint;
use serde::{Deserialize, Serialize};

/// Tablo eğrisinde noktalar arası enterpolasyon yöntemi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TableInterpMode {
    StepHold,
    #[default]
    Linear,
    MonotoneCubicPchip,
}

impl TableInterpMode {
    pub fn display_name(&self) -> &'static str {
        match self {
            TableInterpMode::StepHold => "Adım Tutma (Step)",
            TableInterpMode::Linear => "Doğrusal (Linear)",
            TableInterpMode::MonotoneCubicPchip => "Yumuşak Kübik (PCHIP)",
        }
    }
}

/// Tablo bağımsız değişken (ör. zaman) sınırını aştığında tekrar davranışı.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum TableRepeatMode {
    OnceHoldLast,
    #[default]
    Loop,
    PingPong,
}

impl TableRepeatMode {
    pub fn display_name(&self) -> &'static str {
        match self {
            TableRepeatMode::OnceHoldLast => "Tek Sefer (Son Değeri Tut)",
            TableRepeatMode::Loop => "Periyodik Döngü (Loop)",
            TableRepeatMode::PingPong => "Git-Gel (Ping-Pong)",
        }
    }
}

/// Tablo tabanlı kontrol profili: `(bağımsız_değişken, hedef_değer)`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TableProfile {
    pub points: Vec<(f64, f64)>,
    pub interp: TableInterpMode,
    pub repeat: TableRepeatMode,
    #[serde(skip)]
    cached_curve: Option<PchipCurve>,
}

impl Default for TableProfile {
    fn default() -> Self {
        let mut t = Self {
            points: vec![
                (0.0, 0.0),
                (1.0, 25.0),
                (2.0, 50.0),
                (3.0, 50.0),
                (4.0, 0.0),
            ],
            interp: TableInterpMode::MonotoneCubicPchip,
            repeat: TableRepeatMode::Loop,
            cached_curve: None,
        };
        t.rebuild_cache();
        t
    }
}

impl TableProfile {
    pub fn new(points: Vec<(f64, f64)>, interp: TableInterpMode, repeat: TableRepeatMode) -> Self {
        let mut s = Self {
            points,
            interp,
            repeat,
            cached_curve: None,
        };
        s.rebuild_cache();
        s
    }

    pub fn rebuild_cache(&mut self) {
        self.cached_curve = Some(PchipCurve::from_points(self.points.clone()));
    }

    /// CSV/TSV metnini (`x,y` veya `x;y` veya `x\ty` — virgüllü ondalık desteğiyle) tabloya ayrıştırır.
    pub fn parse_csv(&mut self, text: &str) -> Result<usize, String> {
        let mut parsed = Vec::new();
        for (line_no, raw_line) in text.lines().enumerate() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let sep = if line.contains(';') {
                ';'
            } else if line.contains('\t') {
                '\t'
            } else if line.contains(',') {
                ','
            } else {
                ' '
            };
            let parts: Vec<&str> = line
                .split(sep)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();
            if parts.len() < 2 {
                // Başlık satırını atla
                if line_no == 0 && parts.iter().any(|p| p.chars().any(|c| c.is_alphabetic())) {
                    continue;
                }
                return Err(format!("Satır {}: En az 2 sütun (X, Y) gereklidir.", line_no + 1));
            }
            let x_str = if sep == ';' || sep == '\t' {
                parts[0].replace(',', ".")
            } else {
                parts[0].to_string()
            };
            let y_str = if sep == ';' || sep == '\t' {
                parts[1].replace(',', ".")
            } else {
                parts[1].to_string()
            };
            let x = x_str.parse::<f64>().map_err(|_| {
                if line_no == 0 {
                    return "HEADER".to_string();
                }
                format!("Satır {}: Geçersiz X sayısı '{}'", line_no + 1, parts[0])
            });
            let y = y_str.parse::<f64>().map_err(|_| {
                if line_no == 0 {
                    return "HEADER".to_string();
                }
                format!("Satır {}: Geçersiz Y sayısı '{}'", line_no + 1, parts[1])
            });
            match (x, y) {
                (Ok(xv), Ok(yv)) if xv.is_finite() && yv.is_finite() => parsed.push((xv, yv)),
                (Err(e), _) | (_, Err(e)) if e == "HEADER" && line_no == 0 => continue,
                (Err(e), _) | (_, Err(e)) => return Err(e),
                _ => return Err(format!("Satır {}: Sonlu olmayan sayı.", line_no + 1)),
            }
        }
        if parsed.len() < 2 {
            return Err("Tablo için en az 2 geçerli (X, Y) satırı gereklidir.".into());
        }
        self.points = parsed;
        self.rebuild_cache();
        Ok(self.points.len())
    }

    /// Bağımsız değişken `u` (zaman, konum veya kuvvet) için `(ProfilePoint, cycle_count)` hesaplar.
    /// Ön bellek (`rebuild_cache`) derlenmişse **sıfır bellek tahsisatı** ile çalışır.
    #[inline]
    pub fn eval(&self, u: f64) -> (ProfilePoint, u64) {
        let Some(curve) = &self.cached_curve else {
            let tmp = PchipCurve::from_points(self.points.clone());
            return self.eval_with_curve(&tmp, u);
        };
        self.eval_with_curve(curve, u)
    }

    #[inline]
    fn eval_with_curve(&self, curve: &PchipCurve, u: f64) -> (ProfilePoint, u64) {
        if curve.is_empty() {
            return (ProfilePoint::default(), 0);
        }
        let (x_min, x_max) = curve.domain();
        let span = x_max - x_min;
        if span <= 1e-12 {
            return (
                ProfilePoint {
                    value: curve.ys[0],
                    ..Default::default()
                },
                0,
            );
        }

        let (x_eval, dir_sign, cycle) = match self.repeat {
            TableRepeatMode::OnceHoldLast => (u.clamp(x_min, x_max), 1.0, 0),
            TableRepeatMode::Loop => {
                let shifted = (u - x_min).max(0.0);
                let cyc = (shifted / span).floor() as u64;
                let rem = shifted % span;
                (x_min + rem, 1.0, cyc)
            }
            TableRepeatMode::PingPong => {
                let shifted = (u - x_min).max(0.0);
                let period = 2.0 * span;
                let cyc = (shifted / period).floor() as u64;
                let rem = shifted % period;
                if rem <= span {
                    (x_min + rem, 1.0, cyc)
                } else {
                    (x_max - (rem - span), -1.0, cyc)
                }
            }
        };

        let pt = match self.interp {
            TableInterpMode::StepHold => ProfilePoint {
                value: curve.eval_step(x_eval),
                vel: 0.0,
                acc: 0.0,
                jerk: 0.0,
            },
            TableInterpMode::Linear => {
                let (v, dv) = curve.eval_linear(x_eval, false);
                ProfilePoint {
                    value: v,
                    vel: dv * dir_sign,
                    acc: 0.0,
                    jerk: 0.0,
                }
            }
            TableInterpMode::MonotoneCubicPchip => {
                let (v, dv, d2v) = curve.eval_pchip_deriv(x_eval, false);
                ProfilePoint {
                    value: v,
                    vel: dv * dir_sign,
                    acc: d2v,
                    jerk: 0.0,
                }
            }
        };

        (pt, cycle)
    }

    pub fn domain(&self) -> (f64, f64) {
        if let Some(c) = &self.cached_curve {
            c.domain()
        } else {
            PchipCurve::from_points(self.points.clone()).domain()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_csv_parse_and_eval_modes() {
        let mut t = TableProfile::default();
        let n = t.parse_csv("zaman;deger\n0;0\n2;10,5\n4;0\n").unwrap();
        assert_eq!(n, 3);
        t.interp = TableInterpMode::Linear;
        t.repeat = TableRepeatMode::Loop;
        let (p, cyc) = t.eval(5.0);
        assert_eq!(cyc, 1);
        assert!((p.value - 5.25).abs() < 1e-6);
    }

    #[test]
    fn table_ping_pong_reverses_velocity() {
        let t = TableProfile::new(
            vec![(0.0, 0.0), (2.0, 20.0)],
            TableInterpMode::Linear,
            TableRepeatMode::PingPong,
        );
        let (p_fwd, _) = t.eval(1.0);
        let (p_rev, _) = t.eval(3.0);
        assert!((p_fwd.value - 10.0).abs() < 1e-6);
        assert!((p_rev.value - 10.0).abs() < 1e-6);
        assert!((p_fwd.vel - 10.0).abs() < 1e-6);
        assert!((p_rev.vel + 10.0).abs() < 1e-6);
    }
}
