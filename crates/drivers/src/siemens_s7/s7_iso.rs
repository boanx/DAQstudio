use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;
use thiserror::Error;

pub const S7_DEFAULT_PORT: u16 = 102;

#[derive(Debug, Error)]
pub enum S7Error {
    #[error("G/Ç hatası: {0}")]
    Io(#[from] io::Error),
    #[error("Geçersiz TPKT / COTP çerçevesi")]
    BadFrame,
    #[error("S7 bağlantı reddedildi: sınıf=0x{class:02X}, kod=0x{code:02X}")]
    ProtocolError { class: u8, code: u8 },
    #[error("S7 okuma/yazma dönüş kodu hatası: 0x{0:02X}")]
    ItemError(u8),
}

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum S7Area {
    Inputs = 0x81,
    Outputs = 0x82,
    Merkers = 0x83,
    DataBlock = 0x84,
}

/// %100 saf Rust Siemens S7 ISO-on-TCP (RFC 1006, Port 102) istemcisi.
/// Harici `snap7.dll` veya C kütüphanesi GEREKTİRMEZ.
pub struct S7IsoClient {
    stream: TcpStream,
    pdu_ref: u16,
    pub max_pdu_size: u16,
}

impl S7IsoClient {
    pub fn connect(addr: &str, rack: u8, slot: u8, timeout: Duration) -> Result<Self, S7Error> {
        let sa: SocketAddr = addr
            .parse()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let stream = TcpStream::connect_timeout(&sa, timeout)?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(timeout))?;
        stream.set_write_timeout(Some(timeout))?;
        let mut client = Self {
            stream,
            pdu_ref: 1,
            max_pdu_size: 480,
        };
        client.cotp_connect(rack, slot)?;
        client.s7_setup_comm(480)?;
        Ok(client)
    }

    fn send_tpkt(&mut self, payload: &[u8]) -> Result<(), S7Error> {
        let total = (4 + payload.len()) as u16;
        let mut pkt = Vec::with_capacity(total as usize);
        pkt.extend_from_slice(&[0x03, 0x00]);
        pkt.extend_from_slice(&total.to_be_bytes());
        pkt.extend_from_slice(payload);
        self.stream.write_all(&pkt)?;
        Ok(())
    }

    fn recv_tpkt(&mut self) -> Result<Vec<u8>, S7Error> {
        let mut hdr = [0u8; 4];
        self.stream.read_exact(&mut hdr)?;
        if hdr[0] != 0x03 || hdr[1] != 0x00 {
            return Err(S7Error::BadFrame);
        }
        let total = u16::from_be_bytes([hdr[2], hdr[3]]) as usize;
        if total < 7 {
            return Err(S7Error::BadFrame);
        }
        let mut body = vec![0u8; total - 4];
        self.stream.read_exact(&mut body)?;
        Ok(body)
    }

    fn cotp_connect(&mut self, rack: u8, slot: u8) -> Result<(), S7Error> {
        let dst_tsap: u16 = 0x0100 | ((rack as u16) << 5) | (slot as u16);
        let cr = [
            17u8, // COTP header len
            0xE0, // CR Connect Request
            0x00,
            0x00, // DST ref
            0x00,
            0x01, // SRC ref
            0x00, // Class 0
            0xC0,
            0x01,
            0x0A, // TPDU size 1024
            0xC1,
            0x02,
            0x01,
            0x00, // SRC TSAP
            0xC2,
            0x02,
            (dst_tsap >> 8) as u8,
            (dst_tsap & 0xFF) as u8, // DST TSAP (Rack/Slot)
        ];
        self.send_tpkt(&cr)?;
        let resp = self.recv_tpkt()?;
        if resp.len() < 2 || resp[1] != 0xD0 {
            return Err(S7Error::BadFrame);
        }
        Ok(())
    }

    fn s7_setup_comm(&mut self, pdu_len: u16) -> Result<(), S7Error> {
        let pdu_ref = self.next_ref();
        let mut msg = vec![
            0x02, 0xF0, 0x80, // COTP DT
            0x32, // S7 Protocol ID
            0x01, // Job
            0x00, 0x00, // Redundancy ID
        ];
        msg.extend_from_slice(&pdu_ref.to_be_bytes());
        msg.extend_from_slice(&8u16.to_be_bytes()); // param len
        msg.extend_from_slice(&0u16.to_be_bytes()); // data len
        msg.extend_from_slice(&[0xF0, 0x00, 0x00, 0x01, 0x00, 0x01]);
        msg.extend_from_slice(&pdu_len.to_be_bytes());
        self.send_tpkt(&msg)?;

        let resp = self.recv_tpkt()?;
        if resp.len() < 23 || resp[3] != 0x32 {
            return Err(S7Error::BadFrame);
        }
        let err_class = resp[13];
        let err_code = resp[14];
        if err_class != 0 || err_code != 0 {
            return Err(S7Error::ProtocolError {
                class: err_class,
                code: err_code,
            });
        }
        self.max_pdu_size = u16::from_be_bytes([resp[21], resp[22]]).max(240);
        Ok(())
    }

    fn next_ref(&mut self) -> u16 {
        let r = self.pdu_ref;
        self.pdu_ref = self.pdu_ref.wrapping_add(1);
        r
    }

    /// Belirtilen S7 bellek alanından (`DB`, `I`, `Q`, `M`) ardışık bayt bloğu okur.
    pub fn read_bytes(
        &mut self,
        area: S7Area,
        db_number: u16,
        start_byte: u32,
        len: u16,
    ) -> Result<Vec<u8>, S7Error> {
        let pdu_ref = self.next_ref();
        let bit_addr = start_byte * 8;
        let mut msg = vec![
            0x02, 0xF0, 0x80, // COTP DT
            0x32, 0x01, 0x00, 0x00,
        ];
        msg.extend_from_slice(&pdu_ref.to_be_bytes());
        msg.extend_from_slice(&14u16.to_be_bytes()); // param len
        msg.extend_from_slice(&0u16.to_be_bytes()); // data len
        msg.push(0x04); // Read Var
        msg.push(0x01); // 1 item
        msg.extend_from_slice(&[0x12, 0x0A, 0x10, 0x02]); // Byte transport
        msg.extend_from_slice(&len.to_be_bytes());
        msg.extend_from_slice(&db_number.to_be_bytes());
        msg.push(area as u8);
        msg.push(((bit_addr >> 16) & 0xFF) as u8);
        msg.push(((bit_addr >> 8) & 0xFF) as u8);
        msg.push((bit_addr & 0xFF) as u8);
        self.send_tpkt(&msg)?;

        let resp = self.recv_tpkt()?;
        if resp.len() < 18 || resp[3] != 0x32 {
            return Err(S7Error::BadFrame);
        }
        let err_class = resp[13];
        let err_code = resp[14];
        if err_class != 0 || err_code != 0 {
            return Err(S7Error::ProtocolError {
                class: err_class,
                code: err_code,
            });
        }
        let data_off = 17; // 3(COTP) + 12(S7 AckData hdr) + 2(fn+count)
        let rc = resp[data_off];
        if rc != 0xFF {
            return Err(S7Error::ItemError(rc));
        }
        let bit_len = u16::from_be_bytes([resp[data_off + 2], resp[data_off + 3]]) as usize;
        let byte_len = bit_len / 8;
        if resp.len() < data_off + 4 + byte_len {
            return Err(S7Error::BadFrame);
        }
        Ok(resp[data_off + 4..data_off + 4 + byte_len].to_vec())
    }

    /// Belirtilen S7 bellek alanına ardışık bayt bloğu yazar.
    pub fn write_bytes(
        &mut self,
        area: S7Area,
        db_number: u16,
        start_byte: u32,
        data: &[u8],
    ) -> Result<(), S7Error> {
        let pdu_ref = self.next_ref();
        let bit_addr = start_byte * 8;
        let data_len = (4 + data.len()) as u16;
        let bit_len = (data.len() * 8) as u16;
        let mut msg = vec![0x02, 0xF0, 0x80, 0x32, 0x01, 0x00, 0x00];
        msg.extend_from_slice(&pdu_ref.to_be_bytes());
        msg.extend_from_slice(&14u16.to_be_bytes());
        msg.extend_from_slice(&data_len.to_be_bytes());
        msg.push(0x05); // Write Var
        msg.push(0x01); // 1 item
        msg.extend_from_slice(&[0x12, 0x0A, 0x10, 0x02]);
        msg.extend_from_slice(&(data.len() as u16).to_be_bytes());
        msg.extend_from_slice(&db_number.to_be_bytes());
        msg.push(area as u8);
        msg.push(((bit_addr >> 16) & 0xFF) as u8);
        msg.push(((bit_addr >> 8) & 0xFF) as u8);
        msg.push((bit_addr & 0xFF) as u8);
        msg.extend_from_slice(&[0x00, 0x04]); // Return OK, transport size byte/word
        msg.extend_from_slice(&bit_len.to_be_bytes());
        msg.extend_from_slice(data);
        self.send_tpkt(&msg)?;

        let resp = self.recv_tpkt()?;
        if resp.len() < 18 || resp[3] != 0x32 {
            return Err(S7Error::BadFrame);
        }
        let rc = resp[17];
        if rc != 0xFF {
            return Err(S7Error::ItemError(rc));
        }
        Ok(())
    }

    pub fn read_db_f32(&mut self, db: u16, offset: u32) -> Result<f32, S7Error> {
        let b = self.read_bytes(S7Area::DataBlock, db, offset, 4)?;
        Ok(f32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn write_db_f32(&mut self, db: u16, offset: u32, val: f32) -> Result<(), S7Error> {
        self.write_bytes(S7Area::DataBlock, db, offset, &val.to_be_bytes())
    }
}

/// Otomatik testler için yerel saf Rust S7Comm ISO-on-TCP simülatörü.
pub struct MockS7Server {
    pub addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl MockS7Server {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let shutdown = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&shutdown);

        let handle = thread::spawn(move || {
            let mut db1 = vec![0u8; 256];
            db1[0..4].copy_from_slice(&23.75f32.to_be_bytes());

            while !stop.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        // Windows Winsock2 accepts inherit nonblocking=true from the listener.
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_nodelay(true);
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
                        while !stop.load(Ordering::Acquire) {
                            let mut hdr = [0u8; 4];
                            match stream.read(&mut hdr[0..1]) {
                                Ok(0) => break,
                                Ok(_) => {}
                                Err(e)
                                    if e.kind() == io::ErrorKind::WouldBlock
                                        || e.kind() == io::ErrorKind::TimedOut =>
                                {
                                    continue;
                                }
                                Err(_) => break,
                            }
                            if stream.read_exact(&mut hdr[1..4]).is_err() {
                                break;
                            }
                            let len = u16::from_be_bytes([hdr[2], hdr[3]]) as usize;
                            if len < 5 {
                                break;
                            }
                            let mut body = vec![0u8; len - 4];
                            if stream.read_exact(&mut body).is_err() {
                                break;
                            }
                            if body[1] == 0xE0 {
                                // COTP CR -> CC (18 bytes after 4-byte TPKT = 22 total)
                                let cc = [
                                    0x03, 0x00, 0x00, 0x16, 17, 0xD0, 0x00, 0x01, 0x00, 0x01, 0x00,
                                    0xC0, 0x01, 0x0A, 0xC1, 0x02, 0x01, 0x00, 0xC2, 0x02, 0x01,
                                    0x01,
                                ];
                                let _ = stream.write_all(&cc);
                            } else if body.len() >= 14 && body[3] == 0x32 {
                                let pdu_ref = [body[7], body[8]];
                                let fn_code = body[13];
                                let mut resp = Vec::new();
                                if fn_code == 0xF0 {
                                    // Setup Comm Ack_Data
                                    resp.extend_from_slice(&[
                                        0x02, 0xF0, 0x80, 0x32, 0x03, 0x00, 0x00, pdu_ref[0],
                                        pdu_ref[1], 0x00, 0x08, 0x00, 0x00, 0x00, 0x00, 0xF0,
                                        0x00, 0x00, 0x01, 0x00, 0x01, 0x01, 0xE0,
                                    ]);
                                } else if fn_code == 0x04 && body.len() >= 27 {
                                    // ReadVar
                                    let count = u16::from_be_bytes([body[19], body[20]]) as usize;
                                    let bit_addr = ((body[24] as usize) << 16)
                                        | ((body[25] as usize) << 8)
                                        | (body[26] as usize);
                                    let byte_off = bit_addr / 8;
                                    let slice = &db1[byte_off..(byte_off + count).min(db1.len())];
                                    let dlen = (4 + slice.len()) as u16;
                                    resp.extend_from_slice(&[
                                        0x02, 0xF0, 0x80, 0x32, 0x03, 0x00, 0x00, pdu_ref[0],
                                        pdu_ref[1], 0x00, 0x02,
                                    ]);
                                    resp.extend_from_slice(&dlen.to_be_bytes());
                                    resp.extend_from_slice(&[0x00, 0x00, 0x04, 0x01, 0xFF, 0x04]);
                                    resp.extend_from_slice(&((slice.len() * 8) as u16).to_be_bytes());
                                    resp.extend_from_slice(slice);
                                } else if fn_code == 0x05 && body.len() >= 31 {
                                    // WriteVar
                                    let count = u16::from_be_bytes([body[19], body[20]]) as usize;
                                    let bit_addr = ((body[24] as usize) << 16)
                                        | ((body[25] as usize) << 8)
                                        | (body[26] as usize);
                                    let byte_off = bit_addr / 8;
                                    let payload = &body[31..(31 + count).min(body.len())];
                                    if byte_off + payload.len() <= db1.len() {
                                        db1[byte_off..byte_off + payload.len()]
                                            .copy_from_slice(payload);
                                    }
                                    resp.extend_from_slice(&[
                                        0x02, 0xF0, 0x80, 0x32, 0x03, 0x00, 0x00, pdu_ref[0],
                                        pdu_ref[1], 0x00, 0x02, 0x00, 0x01, 0x00, 0x00, 0x05,
                                        0x01, 0xFF,
                                    ]);
                                }
                                if !resp.is_empty() {
                                    let total = (4 + resp.len()) as u16;
                                    let mut pkt = Vec::with_capacity(total as usize);
                                    pkt.extend_from_slice(&[0x03, 0x00]);
                                    pkt.extend_from_slice(&total.to_be_bytes());
                                    pkt.extend_from_slice(&resp);
                                    let _ = stream.write_all(&pkt);
                                }
                            }
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });

        Self {
            addr,
            shutdown,
            handle: Some(handle),
        }
    }
}

impl Drop for MockS7Server {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s7_iso_on_tcp_loopback_db_read_write() {
        let srv = MockS7Server::start();
        let mut client =
            S7IsoClient::connect(&srv.addr.to_string(), 0, 1, Duration::from_secs(2)).unwrap();

        let v0 = client.read_db_f32(1, 0).unwrap();
        assert!((v0 - 23.75).abs() < 1e-6);

        client.write_db_f32(1, 4, 88.125).unwrap();
        let v1 = client.read_db_f32(1, 4).unwrap();
        assert!((v1 - 88.125).abs() < 1e-6);
    }
}
