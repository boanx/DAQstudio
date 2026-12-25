use crate::delta_rmc::dmcp::{DmcpClient, DmcpError, DMCP_MAX_REGISTERS};

/// RMC dahili Plot Upload Buffer (Static Plot Upload) blok okuyucusu.
/// Yüksek hızlı iç döngü (125 µs – 1 ms) geçiş tepkilerini kayıpsız çeker.
#[derive(Debug, Clone)]
pub struct RmcPlotBuffer {
    pub sample_period_s: f64,
    pub channels: Vec<Vec<f32>>,
}

pub fn upload_static_plot_channel(
    client: &mut DmcpClient,
    file: u16,
    total_samples: usize,
) -> Result<Vec<f32>, DmcpError> {
    let mut out = Vec::with_capacity(total_samples);
    let mut offset = 0usize;
    while offset < total_samples {
        let chunk = (total_samples - offset).min(DMCP_MAX_REGISTERS);
        let vals = client.read_registers_f32(file, offset as u16, chunk as u16)?;
        out.extend(vals);
        offset += chunk;
    }
    Ok(out)
}
