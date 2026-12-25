use crate::control::filters::{BiquadFilter, FirstOrderLpf};
use crate::profiles::ProfilePoint;
use serde::{Deserialize, Serialize};

/// Delta Motion RMCTools referanslı gelişmiş PID + Feed-Forward + Deadband + S-Curve ayar parametreleri.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct AxisTuningParams {
    pub kp: f64,
    pub ki: f64,
    pub kd: f64,
    pub integral_limit: f64,
    pub deriv_filter_hz: f64,
    pub vel_ff: f64,
    pub acc_ff: f64,
    pub jerk_ff: f64,
    /// Tek milli hidrolik silindirlerde geri yön alan oranı kompanzasyonu (A_retract / A_extend).
    pub directional_gain_retract: f64,
    pub output_filter_hz: f64,
    pub deadband_pos: f64,
    pub deadband_neg: f64,
    pub out_min: f64,
    pub out_max: f64,
    pub max_vel: f64,
    pub max_acc: f64,
    pub max_jerk: f64,
}

impl AxisTuningParams {
    pub fn default_position_axis() -> Self {
        Self {
            kp: 0.45,
            ki: 0.12,
            kd: 0.015,
            integral_limit: 4.0,
            deriv_filter_hz: 40.0,
            vel_ff: 0.08,
            acc_ff: 0.002,
            jerk_ff: 0.0,
            directional_gain_retract: 1.0,
            output_filter_hz: 50.0,
            deadband_pos: 0.12,
            deadband_neg: 0.12,
            out_min: -10.0,
            out_max: 10.0,
            max_vel: 80.0,
            max_acc: 200.0,
            max_jerk: 1000.0,
        }
    }

    pub fn default_force_axis() -> Self {
        Self {
            kp: 0.35,
            ki: 0.25,
            kd: 0.008,
            integral_limit: 5.0,
            deriv_filter_hz: 30.0,
            vel_ff: 0.04,
            acc_ff: 0.0,
            jerk_ff: 0.0,
            directional_gain_retract: 1.0,
            output_filter_hz: 35.0,
            deadband_pos: 0.05,
            deadband_neg: 0.05,
            out_min: -10.0,
            out_max: 10.0,
            max_vel: 50.0,
            max_acc: 150.0,
            max_jerk: 800.0,
        }
    }
}

impl Default for AxisTuningParams {
    fn default() -> Self {
        Self::default_position_axis()
    }
}

/// Bir kontrol adımı çıktısı ve tanılama bileşenleri.
#[derive(Debug, Clone, Copy, Default)]
pub struct ControlOutput {
    pub output: f64,
    pub following_error: f64,
    pub p_term: f64,
    pub i_term: f64,
    pub d_term: f64,
    pub ff_term: f64,
}

/// Gerçek zamanlı, sıfır-tahsisatlı PID + Feed-Forward + Deadband + Biquad denetleyici.
#[derive(Debug, Clone, Copy)]
pub struct PidFfController {
    pub params: AxisTuningParams,
    integral: f64,
    prev_actual: f64,
    initialized: bool,
    deriv_lpf: FirstOrderLpf,
    output_lpf: BiquadFilter,
}

impl PidFfController {
    pub fn new(params: AxisTuningParams) -> Self {
        Self {
            params,
            integral: 0.0,
            prev_actual: 0.0,
            initialized: false,
            deriv_lpf: FirstOrderLpf::default(),
            output_lpf: BiquadFilter::new(),
        }
    }

    pub fn reset(&mut self) {
        self.integral = 0.0;
        self.prev_actual = 0.0;
        self.initialized = false;
        self.deriv_lpf.reset();
        self.output_lpf.reset();
    }

    /// Kontrol modu veya kazanç değişimlerinde darbesiz geçiş (bumpless transfer) sağlar.
    pub fn bumpless_align(&mut self, current_output: f64, current_error: f64) {
        if self.params.ki.abs() > 1e-9 {
            let p_est = self.params.kp * current_error;
            self.integral = (current_output - p_est)
                .clamp(-self.params.integral_limit, self.params.integral_limit);
        }
    }

    /// Ölçülen gerçek `dt_s` ile tek kontrol adımı hesaplar.
    #[inline]
    pub fn step(&mut self, target: ProfilePoint, actual: f64, dt_s: f64) -> ControlOutput {
        let dt = dt_s.clamp(1e-6, 10.0);
        let error = target.value - actual;

        // Derivative-on-measurement (hedef adımlarında türev sıçramasını önler)
        let raw_deriv = if self.initialized {
            (actual - self.prev_actual) / dt
        } else {
            self.initialized = true;
            0.0
        };
        self.prev_actual = actual;
        let filt_deriv = self
            .deriv_lpf
            .process(raw_deriv, self.params.deriv_filter_hz, dt);

        let p_term = self.params.kp * error;
        let d_term = -self.params.kd * filt_deriv;
        let ff_term = self.params.vel_ff * target.vel
            + self.params.acc_ff * target.acc
            + self.params.jerk_ff * target.jerk;

        // Anti-windup: yalnızca çıkış doymamışken veya hata çıkışı geri çekerken entegre et
        let next_i = (self.integral + self.params.ki * error * dt)
            .clamp(-self.params.integral_limit, self.params.integral_limit);
        let pre_unsat = p_term + self.integral + d_term + ff_term;
        let saturated_hi = pre_unsat >= self.params.out_max && error > 0.0;
        let saturated_lo = pre_unsat <= self.params.out_min && error < 0.0;
        if !saturated_hi && !saturated_lo {
            self.integral = next_i;
        }
        let i_term = self.integral;

        let u_raw = p_term + i_term + d_term + ff_term;
        let u_filt = self
            .output_lpf
            .process(u_raw, self.params.output_filter_hz, dt);

        // Yönlü kazanç (tek milli hidrolik silindir kompanzasyonu)
        let u_dir = if u_filt < 0.0 {
            u_filt * self.params.directional_gain_retract
        } else {
            u_filt
        };

        // Valf ölü bölge (deadband) kompanzasyonu
        let u_db = if u_dir > 1e-4 {
            u_dir + self.params.deadband_pos
        } else if u_dir < -1e-4 {
            u_dir - self.params.deadband_neg
        } else {
            0.0
        };

        let output = u_db.clamp(self.params.out_min, self.params.out_max);
        ControlOutput {
            output: if output.is_finite() { output } else { 0.0 },
            following_error: error,
            p_term,
            i_term,
            d_term,
            ff_term,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pid_ff_converges_on_first_order_plant() {
        let mut ctrl = PidFfController::new(AxisTuningParams {
            kp: 1.8,
            ki: 1.2,
            kd: 0.02,
            vel_ff: 0.0,
            deadband_pos: 0.0,
            deadband_neg: 0.0,
            output_filter_hz: 0.0,
            ..AxisTuningParams::default_position_axis()
        });
        let mut x = 0.0;
        let dt = 0.01;
        let target = ProfilePoint {
            value: 5.0,
            ..Default::default()
        };
        for _ in 0..400 {
            let out = ctrl.step(target, x, dt);
            x += dt * (out.output - 0.5 * x) * 2.0;
        }
        assert!((x - 5.0).abs() < 0.1, "Plant did not converge: x={x}");
    }
}
