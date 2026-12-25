use ads::{AmsAddr, AmsNetId, Client, Source, Timeouts};
use std::net::SocketAddr;
use std::str::FromStr;
use std::time::Duration;
use thiserror::Error;

pub const ADS_ROUTER_PORT: u16 = 48898;
pub const ADS_TC3_PLC_PORT: u16 = 851;

#[derive(Debug, Error)]
pub enum AdsDriverError {
    #[error("Geçersiz AMS NetID: {0}")]
    InvalidNetId(String),
    #[error("ADS hatası: {0}")]
    Ads(#[from] ads::Error),
    #[error("Adres hatası: {0}")]
    Addr(String),
}

/// %100 saf Rust Beckhoff TwinCAT ADS/AMS istemcisi (`ads` crate, sıfır `TcAdsDll.dll`).
pub struct BeckhoffAdsClient {
    client: Client,
    target_addr: AmsAddr,
}

impl BeckhoffAdsClient {
    pub fn connect(
        host: &str,
        router_port: u16,
        ams_net_id: &str,
        plc_port: u16,
        timeout: Duration,
    ) -> Result<Self, AdsDriverError> {
        let net_id = AmsNetId::from_str(ams_net_id)
            .map_err(|_| AdsDriverError::InvalidNetId(ams_net_id.to_string()))?;
        let sock_str = format!("{host}:{router_port}");
        let sock: SocketAddr = sock_str
            .parse()
            .map_err(|e| AdsDriverError::Addr(format!("{sock_str}: {e}")))?;
        let timeouts = Timeouts::new(timeout);
        let client = Client::new(sock, timeouts, Source::Auto)?;
        let target_addr = AmsAddr::new(net_id, plc_port);
        Ok(Self {
            client,
            target_addr,
        })
    }

    pub fn read_f32(&self, index_group: u32, index_offset: u32) -> Result<f32, AdsDriverError> {
        let dev = self.client.device(self.target_addr);
        let mut buf = [0u8; 4];
        dev.read_exact(index_group, index_offset, &mut buf)?;
        Ok(f32::from_le_bytes(buf))
    }

    pub fn write_f32(
        &self,
        index_group: u32,
        index_offset: u32,
        val: f32,
    ) -> Result<(), AdsDriverError> {
        let dev = self.client.device(self.target_addr);
        dev.write(index_group, index_offset, &val.to_le_bytes())?;
        Ok(())
    }

    pub fn read_symbol_f64(&self, symbol_name: &str) -> Result<f64, AdsDriverError> {
        let dev = self.client.device(self.target_addr);
        let sym = ads::symbol::Handle::new(dev, symbol_name)?;
        let mut buf = [0u8; 8];
        sym.read(&mut buf)?;
        Ok(f64::from_le_bytes(buf))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread;

    /// Gerçek TwinCAT veya TcAdsDll.dll olmadan `ads` crate'inin TCP AMS/ADS çerçevelemesini doğrular.
    #[test]
    fn ads_pure_rust_ams_tcp_loopback_read_write() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();

        let srv = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut value_bits = 19.5f32.to_le_bytes();

            for _ in 0..2 {
                let mut tcp_hdr = [0u8; 6];
                if stream.read_exact(&mut tcp_hdr).is_err() {
                    break;
                }
                let ams_len = u32::from_le_bytes([tcp_hdr[2], tcp_hdr[3], tcp_hdr[4], tcp_hdr[5]]) as usize;
                let mut ams = vec![0u8; ams_len];
                if stream.read_exact(&mut ams).is_err() {
                    break;
                }
                // AMS Header: 0..8 target, 8..16 source, 16..18 cmd, 18..20 state, 20..24 data_len, 24..28 err, 28..32 invoke_id
                let src = &ams[0..8];
                let dst = &ams[8..16];
                let cmd = u16::from_le_bytes([ams[16], ams[17]]);
                let invoke_id = &ams[28..32];

                let data = if cmd == 2 {
                    // ADS Read -> return 4 bytes value
                    let mut d = Vec::with_capacity(12);
                    d.extend_from_slice(&0u32.to_le_bytes()); // result OK
                    d.extend_from_slice(&4u32.to_le_bytes()); // length
                    d.extend_from_slice(&value_bits);
                    d
                } else if cmd == 3 && ams.len() >= 48 {
                    // ADS Write -> update value
                    value_bits.copy_from_slice(&ams[44..48]);
                    0u32.to_le_bytes().to_vec()
                } else {
                    0u32.to_le_bytes().to_vec()
                };

                let resp_ams_len = (32 + data.len()) as u32;
                let mut out = Vec::with_capacity(6 + resp_ams_len as usize);
                out.extend_from_slice(&0u16.to_le_bytes());
                out.extend_from_slice(&resp_ams_len.to_le_bytes());
                out.extend_from_slice(dst); // swap source/target
                out.extend_from_slice(src);
                out.extend_from_slice(&cmd.to_le_bytes());
                out.extend_from_slice(&0x0005u16.to_le_bytes()); // Response + ADS command
                out.extend_from_slice(&(data.len() as u32).to_le_bytes());
                out.extend_from_slice(&0u32.to_le_bytes()); // error code 0
                out.extend_from_slice(invoke_id);
                out.extend_from_slice(&data);
                let _ = stream.write_all(&out);
            }
        });

        let client = BeckhoffAdsClient::connect(
            "127.0.0.1",
            addr.port(),
            "192.168.0.30.1.1",
            ADS_TC3_PLC_PORT,
            Duration::from_secs(2),
        )
        .unwrap();

        let v0 = client.read_f32(0x4020, 0).unwrap();
        assert!((v0 - 19.5).abs() < 1e-6);

        client.write_f32(0x4020, 0, 77.25).unwrap();
        let _ = srv.join();
    }
}
