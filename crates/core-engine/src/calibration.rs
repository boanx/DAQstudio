use crate::quantities::{ElectricalPreset, MeasurementUnit, PhysicalQuantity};
use serde::{Deserialize, Serialize};

/// Sensör sağlık / arıza durumu.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum SensorFault {
    #[default]
    None = 0,
    WireBreak = 1,
    OverRange = 2,
    UnderRange = 3,
    HardwareOffline = 4,
}

impl SensorFault {
    pub fn from_code(code: u8) -> Self {
        match code {
            0 => SensorFault::None,
            1 => SensorFault::WireBreak,
            2 => SensorFault::OverRange,
            3 => SensorFault::UnderRange,
            _ => SensorFault::HardwareOffline,
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            SensorFault::None => "OK",
            SensorFault::WireBreak => "Kablo Kopuk",
            SensorFault::OverRange => "Üst Aralık",
            SensorFault::UnderRange => "Alt Aralık",
            SensorFault::HardwareOffline => "Çevrimdışı",
        }
    }
}

/// Fritsch-Carlson monoton kübik (PCHIP) eğri değerlendiricisi.
/// Aşım (overshoot) üretmeyen pürüzsüz interpolasyon sağlar ve ön hesaplama sonrası tahsisatsız çalışır.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PchipCurve {
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
    pub tangents: Vec<f64>,
}

impl PchipCurve {
    pub fn from_points(mut points: Vec<(f64, f64)>) -> Self {
        points.retain(|(x, y)| x.is_finite() && y.is_finite());
        points.sort_by(|a, b| a.0.total_cmp(&b.0));

        // Tekrarlayan X koordinatlarını temizle (son değeri koru).
        let mut dedup: Vec<(f64, f64)> = Vec::with_capacity(points.len());
        for (x, y) in points {
            if let Some(last) = dedup.last_mut() {
                if (x - last.0).abs() < 1e-12 {
                    last.1 = y;
                    continue;
                }
            }
            dedup.push((x, y));
        }

        let n = dedup.len();
        let xs: Vec<f64> = dedup.iter().map(|p| p.0).collect();
        let ys: Vec<f64> = dedup.iter().map(|p| p.1).collect();
        let mut tangents = vec![0.0; n];

        if n == 2 {
            let slope = (ys[1] - ys[0]) / (xs[1] - xs[0]);
            tangents[0] = slope;
            tangents[1] = slope;
        } else if n >= 3 {
            let mut h = Vec::with_capacity(n - 1);
            let mut d = Vec::with_capacity(n - 1);
            for i in 0..(n - 1) {
                let hi = xs[i + 1] - xs[i];
                h.push(hi);
                d.push((ys[i + 1] - ys[i]) / hi);
            }

            // İç düğüm noktaları için ağırlıklı harmonik ortalama (Fritsch-Carlson)
            for i in 1..(n - 1) {
                if d[i - 1] * d[i] > 0.0 {
                    let w1 = 2.0 * h[i] + h[i - 1];
                    let w2 = h[i] + 2.0 * h[i - 1];
                    tangents[i] = (w1 + w2) / (w1 / d[i - 1] + w2 / d[i]);
                } else {
                    tangents[i] = 0.0;
                }
            }

            // Uç noktalar için tek taraflı 3-nokta şekil korumalı eğim
            tangents[0] = edge_slope(h[0], h[1], d[0], d[1]);
            tangents[n - 1] = edge_slope(h[n - 2], h[n - 3], d[n - 2], d[n - 3]);
        }

        Self { xs, ys, tangents }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.xs.is_empty()
    }

    #[inline]
    pub fn domain(&self) -> (f64, f64) {
        if self.xs.is_empty() {
            (0.0, 0.0)
        } else {
            (self.xs[0], *self.xs.last().unwrap())
        }
    }

    /// `(değer, dy/dx, d²y/dx²)` döndürür. Aralık dışında uç eğim veya sabit uç tutma uygular.
    #[inline]
    pub fn eval_pchip_deriv(&self, x: f64, extrapolate: bool) -> (f64, f64, f64) {
        let n = self.xs.len();
        if n == 0 {
            return (0.0, 0.0, 0.0);
        }
        if n == 1 {
            return (self.ys[0], 0.0, 0.0);
        }
        if x <= self.xs[0] {
            if extrapolate {
                let dx = x - self.xs[0];
                return (self.ys[0] + self.tangents[0] * dx, self.tangents[0], 0.0);
            }
            return (self.ys[0], 0.0, 0.0);
        }
        if x >= self.xs[n - 1] {
            if extrapolate {
                let dx = x - self.xs[n - 1];
                return (
                    self.ys[n - 1] + self.tangents[n - 1] * dx,
                    self.tangents[n - 1],
                    0.0,
                );
            }
            return (self.ys[n - 1], 0.0, 0.0);
        }

        let idx = self.find_segment(x);
        let h = self.xs[idx + 1] - self.xs[idx];
        let t = (x - self.xs[idx]) / h;
        let t2 = t * t;
        let t3 = t2 * t;

        let y0 = self.ys[idx];
        let y1 = self.ys[idx + 1];
        let m0 = self.tangents[idx];
        let m1 = self.tangents[idx + 1];

        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = t3 - 2.0 * t2 + t;
        let h01 = -2.0 * t3 + 3.0 * t2;
        let h11 = t3 - t2;
        let val = h00 * y0 + h10 * h * m0 + h01 * y1 + h11 * h * m1;

        let dh00 = 6.0 * t2 - 6.0 * t;
        let dh10 = 3.0 * t2 - 4.0 * t + 1.0;
        let dh01 = -6.0 * t2 + 6.0 * t;
        let dh11 = 3.0 * t2 - 2.0 * t;
        let dy_dx = (dh00 * y0 + dh01 * y1) / h + dh10 * m0 + dh11 * m1;

        let d2h00 = 12.0 * t - 6.0;
        let d2h10 = 6.0 * t - 4.0;
        let d2h01 = -12.0 * t + 6.0;
        let d2h11 = 6.0 * t - 2.0;
        let d2y_dx2 = (d2h00 * y0 + d2h01 * y1) / (h * h) + (d2h10 * m0 + d2h11 * m1) / h;

        (val, dy_dx, d2y_dx2)
    }

    #[inline]
    pub fn eval_linear(&self, x: f64, extrapolate: bool) -> (f64, f64) {
        let n = self.xs.len();
        if n == 0 {
            return (0.0, 0.0);
        }
        if n == 1 {
            return (self.ys[0], 0.0);
        }
        if x <= self.xs[0] {
            if extrapolate {
                let s = (self.ys[1] - self.ys[0]) / (self.xs[1] - self.xs[0]);
                return (self.ys[0] + s * (x - self.xs[0]), s);
            }
            return (self.ys[0], 0.0);
        }
        if x >= self.xs[n - 1] {
            if extrapolate {
                let s = (self.ys[n - 1] - self.ys[n - 2]) / (self.xs[n - 1] - self.xs[n - 2]);
                return (self.ys[n - 1] + s * (x - self.xs[n - 1]), s);
            }
            return (self.ys[n - 1], 0.0);
        }
        let idx = self.find_segment(x);
        let h = self.xs[idx + 1] - self.xs[idx];
        let slope = (self.ys[idx + 1] - self.ys[idx]) / h;
        let val = self.ys[idx] + slope * (x - self.xs[idx]);
        (val, slope)
    }

    #[inline]
    pub fn eval_step(&self, x: f64) -> f64 {
        let n = self.xs.len();
        if n == 0 {
            return 0.0;
        }
        if x <= self.xs[0] {
            return self.ys[0];
        }
        if x >= self.xs[n - 1] {
            return self.ys[n - 1];
        }
        let idx = self.find_segment(x);
        self.ys[idx]
    }

    #[inline]
    fn find_segment(&self, x: f64) -> usize {
        let mut lo = 0usize;
        let mut hi = self.xs.len() - 1;
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            if self.xs[mid] <= x {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo
    }
}

fn edge_slope(h0: f64, h1: f64, d0: f64, d1: f64) -> f64 {
    let mut m = ((2.0 * h0 + h1) * d0 - h0 * d1) / (h0 + h1);
    if m.signum() != d0.signum() {
        m = 0.0;
    } else if d0.signum() != d1.signum() && m.abs() > (3.0 * d0).abs() {
        m = 3.0 * d0;
    }
    m
}

/// Elektriksel ham değer -> Fiziksel mühendislik birimi kalibrasyon yöntemi.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum CalibrationMethod {
    TwoPointLinear {
        raw_1: f64,
        phys_1: f64,
        raw_2: f64,
        phys_2: f64,
    },
    MultiPointTable {
        points: Vec<(f64, f64)>,
        use_cubic_pchip: bool,
    },
    Polynomial {
        /// $c_0 + c_1 x + c_2 x^2 + c_3 x^3$
        coeffs: [f64; 4],
        degree: u8,
        r_squared: f64,
    },
    /// IEC 60751 Platin RTD (PT100 / PT1000) Callendar-Van Dusen denklemi.
    RtdCallendarVanDusen {
        r0_ohm: f64,
    },
}

impl CalibrationMethod {
    pub fn display_name(&self) -> &'static str {
        match self {
            CalibrationMethod::TwoPointLinear { .. } => "2-Noktalı Doğrusal",
            CalibrationMethod::MultiPointTable { .. } => "Çok Noktalı Tablo",
            CalibrationMethod::Polynomial { .. } => "Polinom Eğri Uydurma",
            CalibrationMethod::RtdCallendarVanDusen { .. } => "RTD Callendar-Van Dusen (IEC 60751)",
        }
    }

    /// Ham elektriksel sinyali (V / mA / Ω) kalibre edilmiş fiziksel değere çevirir.
    pub fn eval_raw_to_eng(&self, raw: f64, target_unit: MeasurementUnit) -> f64 {
        match self {
            CalibrationMethod::TwoPointLinear {
                raw_1,
                phys_1,
                raw_2,
                phys_2,
            } => {
                let denom = raw_2 - raw_1;
                if denom.abs() < 1e-12 {
                    *phys_1
                } else {
                    phys_1 + (raw - raw_1) * (phys_2 - phys_1) / denom
                }
            }
            CalibrationMethod::MultiPointTable {
                points,
                use_cubic_pchip,
            } => {
                let curve = PchipCurve::from_points(points.clone());
                if *use_cubic_pchip {
                    curve.eval_pchip_deriv(raw, true).0
                } else {
                    curve.eval_linear(raw, true).0
                }
            }
            CalibrationMethod::Polynomial { coeffs, degree, .. } => {
                let mut acc = 0.0;
                let max_d = (*degree as usize).min(3);
                for d in (0..=max_d).rev() {
                    acc = acc * raw + coeffs[d];
                }
                acc
            }
            CalibrationMethod::RtdCallendarVanDusen { r0_ohm } => {
                let temp_c = pt_resistance_to_celsius(raw, *r0_ohm);
                MeasurementUnit::convert_value(temp_c, MeasurementUnit::Celsius, target_unit)
            }
        }
    }

    /// Ters dönüşüm (Analog Çıkış komutları veya simülatör sensör modeli için).
    pub fn eval_eng_to_raw(&self, eng: f64, source_unit: MeasurementUnit) -> f64 {
        match self {
            CalibrationMethod::TwoPointLinear {
                raw_1,
                phys_1,
                raw_2,
                phys_2,
            } => {
                let denom = phys_2 - phys_1;
                if denom.abs() < 1e-12 {
                    *raw_1
                } else {
                    raw_1 + (eng - phys_1) * (raw_2 - raw_1) / denom
                }
            }
            CalibrationMethod::MultiPointTable {
                points,
                use_cubic_pchip,
            } => {
                let inv: Vec<(f64, f64)> = points.iter().map(|(r, p)| (*p, *r)).collect();
                let curve = PchipCurve::from_points(inv);
                if *use_cubic_pchip {
                    curve.eval_pchip_deriv(eng, true).0
                } else {
                    curve.eval_linear(eng, true).0
                }
            }
            CalibrationMethod::Polynomial { .. } => {
                // Basit sekant/ikili yaklaşım
                let mut lo = -1000.0;
                let mut hi = 1000.0;
                for _ in 0..32 {
                    let mid = 0.5 * (lo + hi);
                    if self.eval_raw_to_eng(mid, source_unit) < eng {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                0.5 * (lo + hi)
            }
            CalibrationMethod::RtdCallendarVanDusen { r0_ohm } => {
                let temp_c = MeasurementUnit::convert_value(eng, source_unit, MeasurementUnit::Celsius);
                celsius_to_pt_resistance(temp_c, *r0_ohm)
            }
        }
    }
}

/// IEC 60751 sabitleri (Platin RTD: PT100 / PT1000).
const CVD_A: f64 = 3.9083e-3;
const CVD_B: f64 = -5.775e-7;
const CVD_C: f64 = -4.183e-12;

/// Platin RTD direncini (Ω) sıcaklığa (°C) çevirir.
pub fn pt_resistance_to_celsius(r_ohm: f64, r0_ohm: f64) -> f64 {
    if r0_ohm <= 0.0 || !r_ohm.is_finite() {
        return 0.0;
    }
    let ratio = r_ohm / r0_ohm;
    if ratio >= 1.0 {
        // R(T) = R0 * (1 + A*T + B*T^2) => analitik kök
        let disc = CVD_A * CVD_A - 4.0 * CVD_B * (1.0 - ratio);
        if disc < 0.0 {
            return 0.0;
        }
        (-CVD_A + disc.sqrt()) / (2.0 * CVD_B)
    } else {
        // T < 0 °C: R(T) = R0 * (1 + A*T + B*T^2 + C*(T - 100)*T^3), Newton-Raphson
        let mut t = (ratio - 1.0) / CVD_A;
        for _ in 0..6 {
            let f = 1.0 + CVD_A * t + CVD_B * t * t + CVD_C * (t - 100.0) * t * t * t - ratio;
            let df = CVD_A + 2.0 * CVD_B * t + CVD_C * (4.0 * t * t * t - 300.0 * t * t);
            if df.abs() < 1e-12 {
                break;
            }
            t -= f / df;
        }
        t
    }
}

/// Sıcaklığı (°C) IEC 60751 Platin RTD direncine (Ω) çevirir.
pub fn celsius_to_pt_resistance(t_c: f64, r0_ohm: f64) -> f64 {
    if t_c >= 0.0 {
        r0_ohm * (1.0 + CVD_A * t_c + CVD_B * t_c * t_c)
    } else {
        r0_ohm * (1.0 + CVD_A * t_c + CVD_B * t_c * t_c + CVD_C * (t_c - 100.0) * t_c * t_c * t_c)
    }
}

/// En küçük kareler (Least-Squares) polinom uydurma (derece 1..=3).
/// Dönüş: `([c0, c1, c2, c3], R^2)`.
pub fn fit_least_squares(points: &[(f64, f64)], degree: usize) -> Result<([f64; 4], f64), String> {
    let deg = degree.clamp(1, 3);
    let m = deg + 1;
    let n = points.len();
    if n < m {
        return Err(format!(
            "{deg}. derece polinom için en az {m} kalibrasyon noktası gereklidir (mevcut: {n})."
        ));
    }

    // Normal denklemler: (X^T X) * c = X^T y
    let mut a = [[0.0f64; 4]; 4];
    let mut b = [0.0f64; 4];
    for &(x, y) in points {
        let mut xp = [1.0f64; 7];
        for k in 1..=(2 * deg) {
            xp[k] = xp[k - 1] * x;
        }
        for i in 0..m {
            for j in 0..m {
                a[i][j] += xp[i + j];
            }
            b[i] += xp[i] * y;
        }
    }

    // Kısmi pivotlu Gauss eliminasyonu
    for k in 0..m {
        let mut max_row = k;
        let mut max_val = a[k][k].abs();
        for i in (k + 1)..m {
            if a[i][k].abs() > max_val {
                max_val = a[i][k].abs();
                max_row = i;
            }
        }
        if max_val < 1e-14 {
            return Err("Kalibrasyon noktaları tekil (aynı X değerleri) olduğu için polinom uydurulamadı.".into());
        }
        if max_row != k {
            a.swap(k, max_row);
            b.swap(k, max_row);
        }
        for i in (k + 1)..m {
            let factor = a[i][k] / a[k][k];
            for j in k..m {
                a[i][j] -= factor * a[k][j];
            }
            b[i] -= factor * b[k];
        }
    }

    let mut coeffs = [0.0f64; 4];
    for i in (0..m).rev() {
        let mut sum = b[i];
        for j in (i + 1)..m {
            sum -= a[i][j] * coeffs[j];
        }
        coeffs[i] = sum / a[i][i];
    }

    // R^2 hesabı
    let mean_y = points.iter().map(|p| p.1).sum::<f64>() / (n as f64);
    let mut ss_res = 0.0;
    let mut ss_tot = 0.0;
    for &(x, y) in points {
        let mut y_hat = 0.0;
        for d in (0..=deg).rev() {
            y_hat = y_hat * x + coeffs[d];
        }
        let err = y - y_hat;
        ss_res += err * err;
        let dy = y - mean_y;
        ss_tot += dy * dy;
    }
    let r2 = if ss_tot < 1e-15 {
        1.0
    } else {
        (1.0 - ss_res / ss_tot).clamp(0.0, 1.0)
    };

    Ok((coeffs, r2))
}

/// Bir kanalın tam elektriksel -> fiziksel kalibrasyon profili ve emniyet çalışma aralığı.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelCalibration {
    pub channel_id: usize,
    pub name: String,
    pub source_label: String,
    pub quantity: PhysicalQuantity,
    pub unit: MeasurementUnit,
    pub electrical: ElectricalPreset,
    pub method: CalibrationMethod,
    pub tare_offset: f64,
    pub is_output: bool,
    pub safety_enabled: bool,
    pub operating_min: f64,
    pub operating_max: f64,
    pub warn_margin_pct: f64,
    pub auto_stop_on_out_of_range: bool,
    pub auto_stop_on_wire_break: bool,
    /// Runtime için ön hesaplanmış PCHIP eğrisi (MultiPointTable modunda 25 kHz sıfır tahsisat).
    #[serde(skip)]
    cached_pchip: Option<PchipCurve>,
}

impl ChannelCalibration {
    pub fn new_linear(
        channel_id: usize,
        name: impl Into<String>,
        source_label: impl Into<String>,
        quantity: PhysicalQuantity,
        unit: MeasurementUnit,
        electrical: ElectricalPreset,
        phys_min: f64,
        phys_max: f64,
        is_output: bool,
    ) -> Self {
        let (raw_min, raw_max) = electrical.raw_range();
        let span = (phys_max - phys_min).abs().max(1.0);
        Self {
            channel_id,
            name: name.into(),
            source_label: source_label.into(),
            quantity,
            unit,
            electrical,
            method: CalibrationMethod::TwoPointLinear {
                raw_1: raw_min,
                phys_1: phys_min,
                raw_2: raw_max,
                phys_2: phys_max,
            },
            tare_offset: 0.0,
            is_output,
            safety_enabled: !is_output,
            operating_min: phys_min - 0.05 * span,
            operating_max: phys_max + 0.05 * span,
            warn_margin_pct: 10.0,
            auto_stop_on_out_of_range: !is_output,
            auto_stop_on_wire_break: !is_output,
            cached_pchip: None,
        }
    }

    pub fn with_safety_limits(mut self, min_lim: f64, max_lim: f64, auto_stop: bool) -> Self {
        self.safety_enabled = true;
        self.operating_min = min_lim;
        self.operating_max = max_lim;
        self.auto_stop_on_out_of_range = auto_stop;
        self
    }

    pub fn new_rtd(
        channel_id: usize,
        name: impl Into<String>,
        source_label: impl Into<String>,
        unit: MeasurementUnit,
        pt1000: bool,
    ) -> Self {
        let electrical = if pt1000 {
            ElectricalPreset::RtdPt1000
        } else {
            ElectricalPreset::RtdPt100
        };
        let r0_ohm = if pt1000 { 1000.0 } else { 100.0 };
        Self {
            channel_id,
            name: name.into(),
            source_label: source_label.into(),
            quantity: PhysicalQuantity::Temperature,
            unit,
            electrical,
            method: CalibrationMethod::RtdCallendarVanDusen { r0_ohm },
            tare_offset: 0.0,
            is_output: false,
            safety_enabled: true,
            operating_min: 0.0,
            operating_max: 80.0,
            warn_margin_pct: 10.0,
            auto_stop_on_out_of_range: true,
            auto_stop_on_wire_break: true,
            cached_pchip: None,
        }
    }

    /// Çok noktalı tablo önbelleğini derler (RT döngüden önce çağrılır).
    pub fn rebuild_cache(&mut self) {
        self.cached_pchip = match &self.method {
            CalibrationMethod::MultiPointTable { points, .. } => {
                Some(PchipCurve::from_points(points.clone()))
            }
            _ => None,
        };
    }

    /// Ham elektriksel değeri (V, mA, Ω) sensör arıza ve çalışma aralığı kontrolüyle fiziksel birime çevirir.
    #[inline]
    pub fn apply_raw_to_eng(&self, raw: f64) -> (f64, SensorFault) {
        let mut fault = SensorFault::None;
        let (wb_lo, wb_hi) = self.electrical.wire_break_thresholds();
        if let Some(lo) = wb_lo {
            if raw < lo {
                fault = SensorFault::WireBreak;
            }
        }
        if let Some(hi) = wb_hi {
            if raw > hi {
                fault = SensorFault::WireBreak;
            }
        }

        let eng_no_tare = match (&self.method, &self.cached_pchip) {
            (CalibrationMethod::MultiPointTable { use_cubic_pchip, .. }, Some(curve)) => {
                if *use_cubic_pchip {
                    curve.eval_pchip_deriv(raw, true).0
                } else {
                    curve.eval_linear(raw, true).0
                }
            }
            _ => self.method.eval_raw_to_eng(raw, self.unit),
        };

        let eng = eng_no_tare - self.tare_offset;

        if fault == SensorFault::None && self.safety_enabled {
            if eng > self.operating_max {
                fault = SensorFault::OverRange;
            } else if eng < self.operating_min {
                fault = SensorFault::UnderRange;
            }
        }

        (eng, fault)
    }

    /// Değerin emniyet ön-uyarı bölgesinde olup olmadığını döndürür.
    #[inline]
    pub fn is_near_limit(&self, eng: f64) -> bool {
        if !self.safety_enabled {
            return false;
        }
        let span = (self.operating_max - self.operating_min).max(1e-6);
        let margin = span * (self.warn_margin_pct.clamp(0.0, 45.0) * 0.01);
        eng <= self.operating_min + margin || eng >= self.operating_max - margin
    }

    /// Fiziksel hedef değeri ham elektriksel sinyale (V/mA/Ω) geri çevirir.
    #[inline]
    pub fn apply_eng_to_raw(&self, eng: f64) -> f64 {
        self.method.eval_eng_to_raw(eng + self.tare_offset, self.unit)
    }

    /// Mevcut canlı ham okumayı sıfır (`0.0`) yapacak Tare ofsetini ayarlar.
    pub fn tare_at_raw(&mut self, current_raw: f64) {
        self.tare_offset = self.method.eval_raw_to_eng(current_raw, self.unit);
    }

    pub fn clear_tare(&mut self) {
        self.tare_offset = 0.0;
    }

    /// Varsayılan DAQstudio 3-aktüatörlü endüstriyel test tezgahı kanal setini (8 AI + 3 AO) oluşturur.
    pub fn default_channel_set() -> Vec<Self> {
        let mut chs = vec![
            Self::new_linear(
                0,
                "Silindir A Konum (LVDT)",
                "Mock/AI0 (±10 V)",
                PhysicalQuantity::Position,
                MeasurementUnit::Mm,
                ElectricalPreset::VoltagePm10V,
                -100.0,
                100.0,
                false,
            )
            .with_safety_limits(-96.0, 96.0, true),
            Self::new_linear(
                1,
                "Silindir C Kuvvet (Load Cell)",
                "Mock/AI1 (4..20 mA)",
                PhysicalQuantity::Force,
                MeasurementUnit::KiloNewton,
                ElectricalPreset::Current4To20mA,
                -50.0,
                50.0,
                false,
            )
            .with_safety_limits(-48.0, 48.0, true),
            Self::new_linear(
                2,
                "Vana B Akış / Debi",
                "Mock/AI2 (0..10 V)",
                PhysicalQuantity::Flow,
                MeasurementUnit::LPerMin,
                ElectricalPreset::Voltage0To10V,
                0.0,
                80.0,
                false,
            )
            .with_safety_limits(-2.0, 76.0, true),
            Self::new_linear(
                3,
                "Hat Basıncı",
                "Mock/AI3 (4..20 mA)",
                PhysicalQuantity::Pressure,
                MeasurementUnit::Bar,
                ElectricalPreset::Current4To20mA,
                0.0,
                250.0,
                false,
            )
            .with_safety_limits(5.0, 240.0, true),
            Self::new_rtd(
                4,
                "Hidrolik Yağ Sıcaklığı",
                "Mock/AI4 (PT100 Ω)",
                MeasurementUnit::Celsius,
                false,
            )
            .with_safety_limits(0.0, 80.0, true),
            Self::new_linear(
                5,
                "Servo Valf Akımı",
                "Mock/AI5 (±20 mA)",
                PhysicalQuantity::Current,
                MeasurementUnit::MilliAmpere,
                ElectricalPreset::CurrentPm20mA,
                -20.0,
                20.0,
                false,
            )
            .with_safety_limits(-19.5, 19.5, true),
            Self::new_linear(
                6,
                "Besleme Voltajı",
                "Mock/AI6 (0..10 V)",
                PhysicalQuantity::Voltage,
                MeasurementUnit::Volt,
                ElectricalPreset::Voltage0To10V,
                0.0,
                30.0,
                false,
            )
            .with_safety_limits(18.0, 28.0, true),
            Self::new_linear(
                7,
                "RTD Ham Direnç",
                "Mock/AI7 (PT100 Ω)",
                PhysicalQuantity::Resistance,
                MeasurementUnit::Ohm,
                ElectricalPreset::RtdPt100,
                80.0,
                200.0,
                false,
            )
            .with_safety_limits(85.0, 185.0, true),
            Self::new_linear(
                8,
                "AO0 — Silindir A Valf Çıkışı",
                "Mock/AO0 (±10 V)",
                PhysicalQuantity::Voltage,
                MeasurementUnit::Volt,
                ElectricalPreset::VoltagePm10V,
                -10.0,
                10.0,
                true,
            ),
            Self::new_linear(
                9,
                "AO1 — Vana B Akış Komut Çıkışı",
                "Mock/AO1 (0..10 V)",
                PhysicalQuantity::Voltage,
                MeasurementUnit::Volt,
                ElectricalPreset::Voltage0To10V,
                0.0,
                10.0,
                true,
            ),
            Self::new_linear(
                10,
                "AO2 — Silindir C Kuvvet Çıkışı",
                "Mock/AO2 (±10 V)",
                PhysicalQuantity::Voltage,
                MeasurementUnit::Volt,
                ElectricalPreset::VoltagePm10V,
                -10.0,
                10.0,
                true,
            ),
        ];
        for c in &mut chs {
            c.rebuild_cache();
        }
        chs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_4_20ma_wire_break_and_scaling() {
        let ch = ChannelCalibration::new_linear(
            0,
            "Basınç",
            "Test",
            PhysicalQuantity::Pressure,
            MeasurementUnit::Bar,
            ElectricalPreset::Current4To20mA,
            0.0,
            250.0,
            false,
        );
        let (v12, f12) = ch.apply_raw_to_eng(12.0);
        assert!((v12 - 125.0).abs() < 1e-6);
        assert_eq!(f12, SensorFault::None);

        let (_, f_low) = ch.apply_raw_to_eng(2.1);
        assert_eq!(f_low, SensorFault::WireBreak);
    }

    #[test]
    fn pt100_callendar_van_dusen_accuracy() {
        let t0 = pt_resistance_to_celsius(100.0, 100.0);
        assert!(t0.abs() < 1e-4, "Expected 0°C got {t0}");

        let t100 = pt_resistance_to_celsius(138.5055, 100.0);
        assert!((t100 - 100.0).abs() < 0.05, "Expected 100°C got {t100}");

        let tm40 = pt_resistance_to_celsius(celsius_to_pt_resistance(-40.0, 100.0), 100.0);
        assert!((tm40 - (-40.0)).abs() < 1e-3, "Expected -40°C got {tm40}");

        let ch = ChannelCalibration::new_rtd(0, "Yağ", "AI4", MeasurementUnit::Celsius, false);
        let (t_deg, fault) = ch.apply_raw_to_eng(109.735);
        assert!((t_deg - 25.0).abs() < 0.1);
        assert_eq!(fault, SensorFault::None);
    }

    #[test]
    fn least_squares_polynomial_fit() {
        let pts: Vec<(f64, f64)> = (0..=10)
            .map(|i| {
                let x = i as f64;
                (x, 2.0 + 3.0 * x - 0.5 * x * x)
            })
            .collect();
        let (c, r2) = fit_least_squares(&pts, 2).unwrap();
        assert!((c[0] - 2.0).abs() < 1e-8);
        assert!((c[1] - 3.0).abs() < 1e-8);
        assert!((c[2] - (-0.5)).abs() < 1e-8);
        assert!((r2 - 1.0).abs() < 1e-9);
    }

    #[test]
    fn pchip_no_overshoot() {
        let curve = PchipCurve::from_points(vec![(0.0, 0.0), (1.0, 10.0), (2.0, 10.0), (3.0, 0.0)]);
        for i in 0..=300 {
            let x = i as f64 * 0.01;
            let (y, _, _) = curve.eval_pchip_deriv(x, false);
            assert!(y >= -1e-6 && y <= 10.0001, "Overshoot at x={x}: y={y}");
        }
    }
}
