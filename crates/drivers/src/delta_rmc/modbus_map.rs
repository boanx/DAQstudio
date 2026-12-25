use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

/// Delta RMC için %100 saf Rust Modbus TCP (Port 502) yedek istemcisi (FC03 / FC16).
/// RMC 32-bit `REAL` kayıtları iki ardışık 16-bit holding register olarak eşlenir.
pub struct RmcModbusClient {
    stream: TcpStream,
    tx_id: u16,
    unit_id: u8,
}

impl RmcModbusClient {
    pub fn connect(addr: &str, unit_id: u8, timeout: Duration) -> io::Result<Self> {
        let sa: SocketAddr = addr
            .parse()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let stream = TcpStream::connect_timeout(&sa, timeout)?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(timeout))?;
        stream.set_write_timeout(Some(timeout))?;
        Ok(Self {
            stream,
            tx_id: 1,
            unit_id,
        })
    }

    pub fn read_holding_f32(&mut self, start_reg_0based: u16, count_f32: u16) -> io::Result<Vec<f32>> {
        let tx = self.tx_id;
        self.tx_id = self.tx_id.wrapping_add(1);
        let word_count = count_f32.saturating_mul(2);
        let mut req = [0u8; 12];
        req[0..2].copy_from_slice(&tx.to_be_bytes());
        req[2..4].copy_from_slice(&0u16.to_be_bytes()); // Protocol ID = 0
        req[4..6].copy_from_slice(&6u16.to_be_bytes()); // Length
        req[6] = self.unit_id;
        req[7] = 0x03; // FC03 Read Holding Registers
        req[8..10].copy_from_slice(&start_reg_0based.to_be_bytes());
        req[10..12].copy_from_slice(&word_count.to_be_bytes());
        self.stream.write_all(&req)?;

        let mut hdr = [0u8; 7];
        self.stream.read_exact(&mut hdr)?;
        let len = u16::from_be_bytes([hdr[4], hdr[5]]) as usize;
        if len < 3 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Kısa Modbus yanıtı"));
        }
        let mut body = vec![0u8; len - 1];
        self.stream.read_exact(&mut body)?;
        if body[0] != 0x03 {
            return Err(io::Error::new(
                io::ErrorKind::Other,
                format!("Modbus istisna kodu: fc=0x{:02X}", body[0]),
            ));
        }
        let data = &body[2..];
        let mut out = Vec::with_capacity(data.len() / 4);
        for chunk in data.chunks_exact(4) {
            out.push(f32::from_be_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
        }
        Ok(out)
    }

    pub fn write_holding_f32(&mut self, start_reg_0based: u16, vals: &[f32]) -> io::Result<()> {
        let tx = self.tx_id;
        self.tx_id = self.tx_id.wrapping_add(1);
        let word_count = (vals.len() * 2) as u16;
        let byte_count = (vals.len() * 4) as u8;
        let len = (7 + byte_count as usize) as u16;
        let mut req = Vec::with_capacity(6 + len as usize);
        req.extend_from_slice(&tx.to_be_bytes());
        req.extend_from_slice(&0u16.to_be_bytes());
        req.extend_from_slice(&len.to_be_bytes());
        req.push(self.unit_id);
        req.push(0x10); // FC16 Write Multiple Registers
        req.extend_from_slice(&start_reg_0based.to_be_bytes());
        req.extend_from_slice(&word_count.to_be_bytes());
        req.push(byte_count);
        for &v in vals {
            req.extend_from_slice(&v.to_be_bytes());
        }
        self.stream.write_all(&req)?;

        let mut resp = [0u8; 12];
        self.stream.read_exact(&mut resp)?;
        if resp[7] != 0x10 {
            return Err(io::Error::new(
                io::ErrorKind::Other,
                format!("Modbus yazma hatası: fc=0x{:02X}", resp[7]),
            ));
        }
        Ok(())
    }
}
