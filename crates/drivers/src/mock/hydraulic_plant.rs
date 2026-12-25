use core_engine::{
    celsius_to_pt_resistance, ChannelCalibration, PlantStepBackend, SensorFault, UI_CHANNEL_COUNT,
};

/// 3-Aktüatörlü bağlı servo-hidrolik ve çoklu sensör fiziksel tesis simülatörü:
/// - `ao_volts[0]` (±10 V) -> **Silindir A (Konum, mm)** -> AI0 (±10 V)
/// - `ao_volts[1]` (0..10 V) -> **Oransal Vana B (Akış / Debi, L/min)** -> AI2 (0..10 V)
/// - `ao_volts[2]` (±10 V) -> **Silindir C (Kuvvet, kN)** -> AI1 (4..20 mA)
/// + AI3 Hat Basıncı (bar, 4..20 mA), AI4 Yağ Sıcaklığı (°C, PT100 Ω), AI5 Valf Akımı (mA),
///   AI6 Besleme Voltajı (V), AI7 RTD Ham Direnç (Ω).
#[derive(Debug, Clone)]
pub struct CoupledHydraulicPlant {
    pub pos_a_mm: f64,
    pub vel_a_mm_s: f64,
    pub flow_b_lpm: f64,
    pub force_c_kn: f64,
    pub force_c_rate: f64,
    pub oil_temp_c: f64,
    pub pressure_bar: f64,
    pub valve_current_ma: f64,
    pub supply_v: f64,
    rng_state: u64,
    pub piston_area_cm2: f64,
    pub valve_deadband_v: f64,
}

impl Default for CoupledHydraulicPlant {
    fn default() -> Self {
        Self::new()
    }
}

impl CoupledHydraulicPlant {
    pub fn new() -> Self {
        Self {
            pos_a_mm: 0.0,
            vel_a_mm_s: 0.0,
            flow_b_lpm: 0.0,
            force_c_kn: 0.0,
            force_c_rate: 0.0,
            oil_temp_c: 28.5,
            pressure_bar: 182.0,
            valve_current_ma: 0.0,
            supply_v: 24.02,
            rng_state: 0xDEAD_BEEF_CAFE_BABE,
            piston_area_cm2: 12.5,
            valve_deadband_v: 0.12,
        }
    }

    #[inline]
    fn next_noise(&mut self, amplitude: f64) -> f64 {
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        let norm = ((x.wrapping_mul(0x2545_F491_4F6C_DD1D)) >> 11) as f64 / ((1u64 << 53) as f64);
        (norm * 2.0 - 1.0) * amplitude
    }
}

impl PlantStepBackend for CoupledHydraulicPlant {
    fn reset(&mut self) {
        self.pos_a_mm = 0.0;
        self.vel_a_mm_s = 0.0;
        self.flow_b_lpm = 0.0;
        self.force_c_kn = 0.0;
        self.force_c_rate = 0.0;
        self.valve_current_ma = 0.0;
    }

    fn step_plant(
        &mut self,
        ao_volts: &[f64; 3],
        dt_s: f64,
        estopped: bool,
        calibrations: &[ChannelCalibration],
        raw_out: &mut [f64; UI_CHANNEL_COUNT],
        eng_out: &mut [f64; UI_CHANNEL_COUNT],
        faults_out: &mut [SensorFault; UI_CHANNEL_COUNT],
    ) {
        let u_a = if estopped { 0.0 } else { ao_volts[0].clamp(-10.0, 10.0) };
        let u_b = if estopped { 0.0 } else { ao_volts[1].clamp(0.0, 10.0) };
        let u_c = if estopped { 0.0 } else { ao_volts[2].clamp(-10.0, 10.0) };

        let max_sub_dt = 0.002;
        let sub_steps = ((dt_s / max_sub_dt).ceil() as usize).clamp(1, 250);
        let h = (dt_s / (sub_steps as f64)).min(0.01);

        let spool_a = if u_a.abs() < self.valve_deadband_v {
            0.0
        } else {
            u_a - u_a.signum() * self.valve_deadband_v
        };
        let spool_c = if u_c.abs() < (self.valve_deadband_v * 0.6) {
            0.0
        } else {
            u_c - u_c.signum() * (self.valve_deadband_v * 0.6)
        };

        let wn_a = 24.0;
        let k_vel_a = 18.0; // mm/s per V
        let tau_valve_b = 0.045; // 45 ms oransal vana tepkisi
        let wn_c = 22.0;
        let k_force_rate_c = 15.0; // kN/s per V

        for _ in 0..sub_steps {
            // Silindir A (Konum)
            let v_target = spool_a * k_vel_a;
            let acc_a = wn_a * (v_target - self.vel_a_mm_s) - 0.35 * self.vel_a_mm_s;
            self.vel_a_mm_s += acc_a * h;
            self.pos_a_mm = (self.pos_a_mm + self.vel_a_mm_s * h).clamp(-100.0, 100.0);
            if self.pos_a_mm.abs() >= 99.99 {
                self.vel_a_mm_s = 0.0;
            }

            // Oransal Vana B (Akış / Debi: 0..10 V -> 0..80 L/min)
            let valve_target_lpm = u_b * 8.0;
            self.flow_b_lpm += (valve_target_lpm - self.flow_b_lpm) * (h / tau_valve_b).clamp(0.0, 1.0);

            // Silindir C (Kuvvet)
            let fr_target = spool_c * k_force_rate_c;
            let acc_c = wn_c * (fr_target - self.force_c_rate) - 0.4 * self.force_c_rate;
            self.force_c_rate += acc_c * h;
            self.force_c_kn = (self.force_c_kn + self.force_c_rate * h).clamp(-49.5, 49.5);
        }

        // Silindir A hareketinin küçük akış katkısı ve toplam hat basıncı
        let total_flow_lpm = (self.flow_b_lpm
            + (self.piston_area_cm2 * 1e-4) * (self.vel_a_mm_s.abs() * 1e-3) * 60_000.0 * 0.15)
            .clamp(0.0, 80.0);
        let p_target = (182.0 - 0.28 * total_flow_lpm + 0.55 * self.force_c_kn.abs()).clamp(45.0, 238.0);
        self.pressure_bar += (p_target - self.pressure_bar) * (dt_s * 6.0).clamp(0.0, 1.0);

        let work_heat = 0.0004 * total_flow_lpm * dt_s;
        self.oil_temp_c += work_heat - (self.oil_temp_c - 31.0) * (dt_s * 0.002);
        self.valve_current_ma = (u_a * 1.9).clamp(-19.4, 19.4);
        self.supply_v = 24.02 - 0.005 * self.valve_current_ma.abs();

        let phys_vals = [
            self.pos_a_mm + self.next_noise(0.015),
            self.force_c_kn + self.next_noise(0.012),
            total_flow_lpm + self.next_noise(0.04),
            self.pressure_bar + self.next_noise(0.08),
            self.oil_temp_c + self.next_noise(0.02),
            self.valve_current_ma + self.next_noise(0.01),
            self.supply_v + self.next_noise(0.005),
            celsius_to_pt_resistance(self.oil_temp_c, 100.0) + self.next_noise(0.005),
        ];

        for i in 0..8 {
            if let Some(cal) = calibrations.get(i) {
                let raw = cal.apply_eng_to_raw(phys_vals[i]);
                let (eng, fault) = cal.apply_raw_to_eng(raw);
                raw_out[i] = raw;
                eng_out[i] = eng;
                faults_out[i] = fault;
            } else {
                raw_out[i] = phys_vals[i];
                eng_out[i] = phys_vals[i];
                faults_out[i] = SensorFault::None;
            }
        }
        for k in 0..3 {
            raw_out[8 + k] = ao_volts[k];
            eng_out[8 + k] = ao_volts[k];
            faults_out[8 + k] = SensorFault::None;
        }
        raw_out[11] = 0.0;
        eng_out[11] = 0.0;
        faults_out[11] = SensorFault::None;
    }
}
