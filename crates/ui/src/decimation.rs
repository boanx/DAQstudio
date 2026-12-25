use core_engine::TelemetryPoint;
use std::collections::VecDeque;

/// 60+ FPS canlı çizim için dairesel telemetri tamponu ve Min-Max zarf seyreltici.
pub struct TelemetryHistory {
    pub max_len: usize,
    pub points: VecDeque<TelemetryPoint>,
    pub latest: TelemetryPoint,
    pub ghost_trace: Vec<[f64; 2]>,
}

impl TelemetryHistory {
    pub fn new(max_len: usize) -> Self {
        Self {
            max_len,
            points: VecDeque::with_capacity(max_len.min(16_384)),
            latest: TelemetryPoint::default(),
            ghost_trace: Vec::new(),
        }
    }

    pub fn push(&mut self, pt: TelemetryPoint) {
        self.latest = pt;
        if self.points.len() >= self.max_len {
            self.points.pop_front();
        }
        self.points.push_back(pt);
    }

    pub fn clear(&mut self) {
        self.points.clear();
    }

    pub fn capture_ghost(&mut self, controller_id: usize) {
        let raw = self.extract_series(|p| [p.elapsed_s, p.ctrl_actuals[controller_id.min(3)]]);
        self.ghost_trace = decimate_minmax(&raw, 1_500);
    }

    pub fn extract_series<F>(&self, f: F) -> Vec<[f64; 2]>
    where
        F: Fn(&TelemetryPoint) -> [f64; 2],
    {
        self.points.iter().map(f).collect()
    }

    pub fn series_decimated<F>(&self, max_points: usize, f: F) -> Vec<[f64; 2]>
    where
        F: Fn(&TelemetryPoint) -> [f64; 2],
    {
        let n = self.points.len();
        if n <= max_points {
            return self.points.iter().map(f).collect();
        }
        let raw: Vec<[f64; 2]> = self.points.iter().map(f).collect();
        decimate_minmax(&raw, max_points)
    }

    /// X-Y grafiği (ör. Konum-Kuvvet histerezis eğrisi) için son `window` noktayı döndürür.
    pub fn xy_trajectory(&self, max_points: usize) -> Vec<[f64; 2]> {
        let n = self.points.len();
        let stride = (n / max_points.max(1)).max(1);
        self.points
            .iter()
            .enumerate()
            .filter(|(i, _)| i % stride == 0 || *i + 1 == n)
            .map(|(_, p)| [p.channels_eng[0], p.channels_eng[1]])
            .collect()
    }
}

/// Kısa süreli darbe/pik (spike) değerlerini kaybetmeden `egui_plot` köşe sayısını sınırlar.
/// Her kovadan `(min_y, max_y)` çiftini sırasına göre tutarak gerçekçi görsel zarf çizer.
pub fn decimate_minmax(points: &[[f64; 2]], max_points: usize) -> Vec<[f64; 2]> {
    let n = points.len();
    if n <= max_points || max_points < 4 {
        return points.to_vec();
    }
    let buckets = (max_points / 2).max(2);
    let bucket_size = n as f64 / buckets as f64;
    let mut out = Vec::with_capacity(buckets * 2);

    for b in 0..buckets {
        let start = (b as f64 * bucket_size) as usize;
        let end = (((b + 1) as f64 * bucket_size) as usize).min(n).max(start + 1);
        let slice = &points[start..end];
        let mut min_i = 0usize;
        let mut max_i = 0usize;
        let mut min_y = slice[0][1];
        let mut max_y = slice[0][1];
        for (i, p) in slice.iter().enumerate() {
            if p[1] < min_y {
                min_y = p[1];
                min_i = i;
            }
            if p[1] > max_y {
                max_y = p[1];
                max_i = i;
            }
        }
        if min_i <= max_i {
            out.push(slice[min_i]);
            if max_i != min_i {
                out.push(slice[max_i]);
            }
        } else {
            out.push(slice[max_i]);
            out.push(slice[min_i]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minmax_decimation_preserves_spikes_and_bounds_vertex_count() {
        let mut pts = Vec::new();
        for i in 0..20_000 {
            let y = if i == 12_345 { 999.0 } else { (i as f64 * 0.01).sin() };
            pts.push([i as f64, y]);
        }
        let d = decimate_minmax(&pts, 2_000);
        assert!(d.len() <= 2_000);
        assert!(d.iter().any(|p| p[1] == 999.0), "Spike korunmalıydı!");
    }
}
