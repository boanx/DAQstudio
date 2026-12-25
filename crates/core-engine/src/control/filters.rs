use std::f64::consts::PI;

/// 2. Derece Butterworth Alçak Geçiren Biquad IIR filtresi (Direct Form II Transposed).
/// Çıkış sinyali veya sensör gürültüsü yumuşatmak için sıfır-tahsisatlı çalışır.
#[derive(Debug, Clone, Copy, Default)]
pub struct BiquadFilter {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
    bypass: bool,
    last_cutoff_hz: f64,
    last_dt_s: f64,
}

impl BiquadFilter {
    pub fn new() -> Self {
        Self {
            b0: 1.0,
            bypass: true,
            ..Default::default()
        }
    }

    pub fn reset(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    /// Kesim frekansı (`cutoff_hz <= 0` veya Nyquist üstü ise bypass) ve örnekleme aralığına göre katsayı günceller.
    #[inline]
    pub fn configure(&mut self, cutoff_hz: f64, dt_s: f64) {
        if cutoff_hz <= 0.0 || dt_s <= 0.0 {
            self.bypass = true;
            return;
        }
        let fs = 1.0 / dt_s;
        if cutoff_hz >= 0.45 * fs {
            self.bypass = true;
            return;
        }
        if !self.bypass
            && (cutoff_hz - self.last_cutoff_hz).abs() < 1e-6
            && (dt_s - self.last_dt_s).abs() < 1e-7
        {
            return;
        }
        self.bypass = false;
        self.last_cutoff_hz = cutoff_hz;
        self.last_dt_s = dt_s;

        // Bilinear dönüşüm (Q = 1/sqrt(2) -> Butterworth)
        let k = (PI * cutoff_hz * dt_s).tan();
        let k2 = k * k;
        let q = std::f64::consts::FRAC_1_SQRT_2;
        let norm = 1.0 / (1.0 + k / q + k2);
        self.b0 = k2 * norm;
        self.b1 = 2.0 * self.b0;
        self.b2 = self.b0;
        self.a1 = 2.0 * (k2 - 1.0) * norm;
        self.a2 = (1.0 - k / q + k2) * norm;
    }

    #[inline]
    pub fn process(&mut self, input: f64, cutoff_hz: f64, dt_s: f64) -> f64 {
        self.configure(cutoff_hz, dt_s);
        if self.bypass || !input.is_finite() {
            return if input.is_finite() { input } else { 0.0 };
        }
        let out = self.b0 * input + self.z1;
        self.z1 = self.b1 * input - self.a1 * out + self.z2;
        self.z2 = self.b2 * input - self.a2 * out;
        if out.is_finite() { out } else { 0.0 }
    }
}

/// 1. Derece üstel alçak geçiren filtre (türev süzgeci için).
#[derive(Debug, Clone, Copy, Default)]
pub struct FirstOrderLpf {
    state: f64,
    initialized: bool,
}

impl FirstOrderLpf {
    pub fn reset(&mut self) {
        self.state = 0.0;
        self.initialized = false;
    }

    #[inline]
    pub fn process(&mut self, input: f64, cutoff_hz: f64, dt_s: f64) -> f64 {
        if !self.initialized || cutoff_hz <= 0.0 || dt_s <= 0.0 {
            self.state = input;
            self.initialized = true;
            return input;
        }
        let rc = 1.0 / (2.0 * PI * cutoff_hz);
        let alpha = (dt_s / (rc + dt_s)).clamp(0.0, 1.0);
        self.state += alpha * (input - self.state);
        self.state
    }
}
