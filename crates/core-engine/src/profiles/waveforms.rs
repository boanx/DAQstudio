use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Eğri veya profil değerlendirmesi sonucu (FF için türevler dahil).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ProfilePoint {
    pub value: f64,
    pub vel: f64,
    pub acc: f64,
    pub jerk: f64,
}

/// Standart parametrik dalga ve hareket profili türleri.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum WaveformKind {
    Step {
        start_val: f64,
        target_val: f64,
        step_time: f64,
    },
    Ramp {
        start_val: f64,
        end_val: f64,
        start_time: f64,
        duration: f64,
        repeat: bool,
    },
    Sine {
        offset: f64,
        amplitude: f64,
        freq_hz: f64,
        phase_deg: f64,
    },
    /// 7-Segment sarsıntı (jerk) sınırlı S-Curve profili.
    SCurve {
        start_val: f64,
        target_val: f64,
        max_vel: f64,
        max_acc: f64,
        max_jerk: f64,
        repeat_ping_pong: bool,
    },
}

impl Default for WaveformKind {
    fn default() -> Self {
        WaveformKind::SCurve {
            start_val: 0.0,
            target_val: 50.0,
            max_vel: 40.0,
            max_acc: 120.0,
            max_jerk: 600.0,
            repeat_ping_pong: true,
        }
    }
}

impl WaveformKind {
    pub fn eval(&self, u: f64) -> ProfilePoint {
        match *self {
            WaveformKind::Step {
                start_val,
                target_val,
                step_time,
            } => ProfilePoint {
                value: if u >= step_time { target_val } else { start_val },
                vel: 0.0,
                acc: 0.0,
                jerk: 0.0,
            },
            WaveformKind::Ramp {
                start_val,
                end_val,
                start_time,
                duration,
                repeat,
            } => {
                let dur = duration.max(1e-6);
                let dt = if repeat {
                    (u - start_time).rem_euclid(dur)
                } else {
                    (u - start_time).clamp(0.0, dur)
                };
                let slope = (end_val - start_val) / dur;
                let active = repeat || (u >= start_time && u <= start_time + dur);
                ProfilePoint {
                    value: start_val + slope * dt,
                    vel: if active { slope } else { 0.0 },
                    acc: 0.0,
                    jerk: 0.0,
                }
            }
            WaveformKind::Sine {
                offset,
                amplitude,
                freq_hz,
                phase_deg,
            } => {
                let omega = 2.0 * PI * freq_hz;
                let arg = omega * u + phase_deg.to_radians();
                let (s, c) = arg.sin_cos();
                ProfilePoint {
                    value: offset + amplitude * s,
                    vel: amplitude * omega * c,
                    acc: -amplitude * omega * omega * s,
                    jerk: -amplitude * omega * omega * omega * c,
                }
            }
            WaveformKind::SCurve {
                start_val,
                target_val,
                max_vel,
                max_acc,
                max_jerk,
                repeat_ping_pong,
            } => eval_scurve_7seg(
                start_val,
                target_val,
                max_vel,
                max_acc,
                max_jerk,
                repeat_ping_pong,
                u,
            ),
        }
    }
}

/// 7-Segment (jerk-sınırlı) S-Curve hareket profili.
/// Kapalı formda konum, hız, ivme ve jerk (sarsıntı) üretir.
pub fn eval_scurve_7seg(
    p0: f64,
    p1: f64,
    v_lim_in: f64,
    a_lim_in: f64,
    j_lim_in: f64,
    repeat_ping_pong: bool,
    t_in: f64,
) -> ProfilePoint {
    let dist_signed = p1 - p0;
    let dist = dist_signed.abs();
    if dist < 1e-12 {
        return ProfilePoint {
            value: p0,
            ..Default::default()
        };
    }
    let dir = dist_signed.signum();
    let j = j_lim_in.abs().max(1e-3);
    let mut a_max = a_lim_in.abs().max(1e-3);
    let mut v_max = v_lim_in.abs().max(1e-3);

    // İvme zamanını (t_j) ve sabit ivme zamanını (t_a) hesapla; kısa hareketlerde ölçekle.
    if v_max * j < a_max * a_max {
        a_max = (v_max * j).sqrt();
    }
    let mut t_j = a_max / j;
    let mut t_a = (v_max / a_max - t_j).max(0.0);
    let mut d_accel = 0.5 * v_max * (t_a + 2.0 * t_j);

    if 2.0 * d_accel > dist {
        // Sabit hız (cruise) yok -> üçgen veya tam S-eğrisi profili
        let half_d = 0.5 * dist;
        // Basit ve kesin: t_j <= (half_d / j)^(1/3)
        let tj_crit = (half_d / j).cbrt();
        if a_max / j > tj_crit {
            t_j = tj_crit;
            t_a = 0.0;
            a_max = j * t_j;
            v_max = a_max * t_j;
        } else {
            t_j = a_max / j;
            let disc = (t_j * t_j * a_max * a_max + 8.0 * a_max * half_d).max(0.0);
            t_a = ((-3.0 * t_j * a_max + disc.sqrt()) / (2.0 * a_max)).max(0.0);
            v_max = a_max * (t_a + t_j);
        }
        d_accel = half_d;
    }

    let d_cruise = (dist - 2.0 * d_accel).max(0.0);
    let t_v = d_cruise / v_max.max(1e-9);
    let total_t = 4.0 * t_j + 2.0 * t_a + t_v;

    let (t_local, sign_mult) = if repeat_ping_pong {
        let cycle_t = 2.0 * total_t;
        let phase = t_in.max(0.0) % cycle_t;
        if phase <= total_t {
            (phase, dir)
        } else {
            (cycle_t - phase, dir)
        }
    } else {
        (t_in.clamp(0.0, total_t), dir)
    };

    // İlerleme yönünde parçalı integral:
    let segs = [
        (t_j, j),   // 1: +jerk
        (t_a, 0.0), // 2: +a_max
        (t_j, -j),  // 3: -jerk -> v_max
        (t_v, 0.0), // 4: cruise
        (t_j, -j),  // 5: -jerk
        (t_a, 0.0), // 6: -a_max
        (t_j, j),   // 7: +jerk -> duruş
    ];

    let mut s = 0.0;
    let mut v = 0.0;
    let mut a = 0.0;
    let mut jerk_now = 0.0;
    let mut rem = t_local;

    for (dur, j_seg) in segs {
        if dur <= 0.0 {
            continue;
        }
        let dt = rem.min(dur);
        s += v * dt + 0.5 * a * dt * dt + (1.0 / 6.0) * j_seg * dt * dt * dt;
        v += a * dt + 0.5 * j_seg * dt * dt;
        a += j_seg * dt;
        jerk_now = j_seg;
        rem -= dt;
        if rem <= 1e-15 {
            break;
        }
    }

    let vel_sign = if repeat_ping_pong && ((t_in.max(0.0) % (2.0 * total_t)) > total_t) {
        -sign_mult
    } else {
        sign_mult
    };

    let pos = p0 + sign_mult * s;
    ProfilePoint {
        value: pos,
        vel: vel_sign * v,
        acc: sign_mult * a,
        jerk: vel_sign * jerk_now,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scurve_reaches_exact_target_smoothly() {
        let p = eval_scurve_7seg(0.0, 50.0, 40.0, 120.0, 600.0, false, 10.0);
        assert!((p.value - 50.0).abs() < 1e-4, "got {}", p.value);
        assert!(p.vel.abs() < 1e-4);
        assert!(p.acc.abs() < 1e-4);

        // Kısa hareket (cruise yok, t_a > 0): 0 -> 25 tam hedefe ulaşmalı
        let ps = eval_scurve_7seg(0.0, 25.0, 80.0, 250.0, 1200.0, false, 10.0);
        assert!((ps.value - 25.0).abs() < 1e-6, "short move got {}", ps.value);
        assert!(ps.vel.abs() < 1e-6);
        assert!(ps.acc.abs() < 1e-6);

        // Çok kısa hareket (t_a = 0, saf S-eğrisi): 0 -> 10 tam hedefe ulaşmalı
        let pj = eval_scurve_7seg(0.0, 10.0, 80.0, 250.0, 1200.0, false, 10.0);
        assert!((pj.value - 10.0).abs() < 1e-6, "tiny move got {}", pj.value);
        assert!(pj.vel.abs() < 1e-6);
        assert!(pj.acc.abs() < 1e-6);
    }

    #[test]
    fn sine_has_consistent_derivatives() {
        let w = WaveformKind::Sine {
            offset: 10.0,
            amplitude: 5.0,
            freq_hz: 1.0,
            phase_deg: 0.0,
        };
        let p0 = w.eval(0.0);
        assert!((p0.value - 10.0).abs() < 1e-9);
        assert!((p0.vel - (5.0 * 2.0 * PI)).abs() < 1e-9);
    }
}
