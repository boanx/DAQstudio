use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;
use thiserror::Error;

pub const DMCP_DEFAULT_PORT: u16 = 1324;
pub const DMCP_MAGIC: [u8; 2] = [0x00, 0x02];
pub const DMCP_FC_READ_REQ: u8 = 0x14;
pub const DMCP_FC_WRITE_REQ: u8 = 0x15;
pub const DMCP_FC_READ_OK: u8 = 0x94;
pub const DMCP_FC_READ_ERR: u8 = 0x54;
pub const DMCP_FC_WRITE_OK: u8 = 0x95;
pub const DMCP_FC_WRITE_ERR: u8 = 0x55;
pub const DMCP_MAX_REGISTERS: usize = 1024;

#[derive(Debug, Error)]
pub enum DmcpError {
    #[error("G/Ç hatası: {0}")]
    Io(#[from] io::Error),
    #[error("Geçersiz kayıt sayısı: {0} (maks. 1024)")]
    TooManyRegisters(usize),
    #[error("Geçersiz DMCP yanıt başlığı")]
    BadHeader,
    #[error("DMCP işlem ID uyuşmazlığı: beklenen {expected}, gelen {actual}")]
    TransactionMismatch { expected: u16, actual: u16 },
    #[error("DMCP cihaz hata kodu: fc=0x{fc:02X}, code=0x{code:02X}")]
    DeviceError { fc: u8, code: u8 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DmcpByteOrder {
    #[default]
    LsbFirst = 0x00,
    MsbFirst = 0x01,
}

/// DMCP Okuma İsteği (`0x14`, toplam 14 byte) kodlar.
pub fn encode_read_request(
    tx_id: u16,
    byte_order: DmcpByteOrder,
    file: u16,
    element: u16,
    count: u16,
) -> Result<[u8; 14], DmcpError> {
    if count as usize > DMCP_MAX_REGISTERS {
        return Err(DmcpError::TooManyRegisters(count as usize));
    }
    let mut buf = [0u8; 14];
    buf[0..2].copy_from_slice(&0x000Cu16.to_le_bytes()); // Packet length (excluding 2-byte len)
    buf[2..4].copy_from_slice(&DMCP_MAGIC);
    buf[4..6].copy_from_slice(&tx_id.to_le_bytes());
    buf[6] = DMCP_FC_READ_REQ;
    buf[7] = byte_order as u8;
    match byte_order {
        DmcpByteOrder::LsbFirst => {
            buf[8..10].copy_from_slice(&file.to_le_bytes());
            buf[10..12].copy_from_slice(&element.to_le_bytes());
            buf[12..14].copy_from_slice(&count.to_le_bytes());
        }
        DmcpByteOrder::MsbFirst => {
            buf[8..10].copy_from_slice(&file.to_be_bytes());
            buf[10..12].copy_from_slice(&element.to_be_bytes());
            buf[12..14].copy_from_slice(&count.to_be_bytes());
        }
    }
    Ok(buf)
}

/// DMCP Yazma İsteği (`0x15`, `16 + 4*N` byte) kodlar.
pub fn encode_write_request(
    tx_id: u16,
    byte_order: DmcpByteOrder,
    file: u16,
    element: u16,
    values: &[u32],
) -> Result<Vec<u8>, DmcpError> {
    if values.len() > DMCP_MAX_REGISTERS {
        return Err(DmcpError::TooManyRegisters(values.len()));
    }
    let payload_len = (14 + values.len() * 4) as u16;
    let mut buf = Vec::with_capacity(2 + payload_len as usize);
    buf.extend_from_slice(&payload_len.to_le_bytes());
    buf.extend_from_slice(&DMCP_MAGIC);
    buf.extend_from_slice(&tx_id.to_le_bytes());
    buf.push(DMCP_FC_WRITE_REQ);
    buf.push(byte_order as u8);
    let count = values.len() as u16;
    match byte_order {
        DmcpByteOrder::LsbFirst => {
            buf.extend_from_slice(&file.to_le_bytes());
            buf.extend_from_slice(&element.to_le_bytes());
            buf.extend_from_slice(&count.to_le_bytes());
        }
        DmcpByteOrder::MsbFirst => {
            buf.extend_from_slice(&file.to_be_bytes());
            buf.extend_from_slice(&element.to_be_bytes());
            buf.extend_from_slice(&count.to_be_bytes());
        }
    }
    buf.extend_from_slice(&[0x00, 0x00]); // Reserved
    for &v in values {
        match byte_order {
            DmcpByteOrder::LsbFirst => buf.extend_from_slice(&v.to_le_bytes()),
            DmcpByteOrder::MsbFirst => buf.extend_from_slice(&v.to_be_bytes()),
        }
    }
    Ok(buf)
}

/// DMCP Okuma Yanıtını (`0x94`) ayrıştırır.
pub fn decode_read_response(
    packet: &[u8],
    expected_tx: u16,
    byte_order: DmcpByteOrder,
) -> Result<Vec<u32>, DmcpError> {
    if packet.len() < 8 {
        return Err(DmcpError::BadHeader);
    }
    if packet[2..4] != DMCP_MAGIC {
        return Err(DmcpError::BadHeader);
    }
    let actual_tx = u16::from_le_bytes([packet[4], packet[5]]);
    if actual_tx != expected_tx {
        return Err(DmcpError::TransactionMismatch {
            expected: expected_tx,
            actual: actual_tx,
        });
    }
    let fc = packet[6];
    let code = packet[7];
    if fc == DMCP_FC_READ_ERR || code != 0x00 {
        return Err(DmcpError::DeviceError { fc, code });
    }
    if fc != DMCP_FC_READ_OK {
        return Err(DmcpError::BadHeader);
    }
    let data = &packet[8..];
    if data.len() % 4 != 0 {
        return Err(DmcpError::BadHeader);
    }
    let count = data.len() / 4;
    let mut out = Vec::with_capacity(count);
    for chunk in data.chunks_exact(4) {
        let bytes = [chunk[0], chunk[1], chunk[2], chunk[3]];
        let val = match byte_order {
            DmcpByteOrder::LsbFirst => u32::from_le_bytes(bytes),
            DmcpByteOrder::MsbFirst => u32::from_be_bytes(bytes),
        };
        out.push(val);
    }
    Ok(out)
}

/// DMCP Yazma Yanıtını (`0x95`) doğrular.
pub fn decode_write_response(packet: &[u8], expected_tx: u16) -> Result<(), DmcpError> {
    if packet.len() < 8 || packet[2..4] != DMCP_MAGIC {
        return Err(DmcpError::BadHeader);
    }
    let actual_tx = u16::from_le_bytes([packet[4], packet[5]]);
    if actual_tx != expected_tx {
        return Err(DmcpError::TransactionMismatch {
            expected: expected_tx,
            actual: actual_tx,
        });
    }
    let fc = packet[6];
    let code = packet[7];
    if fc == DMCP_FC_WRITE_ERR || code != 0x00 {
        return Err(DmcpError::DeviceError { fc, code });
    }
    if fc != DMCP_FC_WRITE_OK {
        return Err(DmcpError::BadHeader);
    }
    Ok(())
}

/// %100 saf Rust Delta Motion DMCP (TCP/UDP Port 1324) istemcisi.
pub enum DmcpTransport {
    Tcp(TcpStream),
    Udp { socket: UdpSocket, peer: SocketAddr },
}

pub struct DmcpClient {
    transport: DmcpTransport,
    tx_counter: u16,
    byte_order: DmcpByteOrder,
}

impl DmcpClient {
    pub fn connect_tcp(addr: &str, timeout: Duration) -> Result<Self, DmcpError> {
        let sock_addr: SocketAddr = addr
            .parse()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let stream = TcpStream::connect_timeout(&sock_addr, timeout)?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(timeout))?;
        stream.set_write_timeout(Some(timeout))?;
        Ok(Self {
            transport: DmcpTransport::Tcp(stream),
            tx_counter: 1,
            byte_order: DmcpByteOrder::LsbFirst,
        })
    }

    pub fn connect_udp(addr: &str, timeout: Duration) -> Result<Self, DmcpError> {
        let peer: SocketAddr = addr
            .parse()
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let socket = UdpSocket::bind("0.0.0.0:0")?;
        socket.set_read_timeout(Some(timeout))?;
        socket.set_write_timeout(Some(timeout))?;
        Ok(Self {
            transport: DmcpTransport::Udp { socket, peer },
            tx_counter: 1,
            byte_order: DmcpByteOrder::LsbFirst,
        })
    }

    fn exchange(&mut self, request: &[u8]) -> Result<Vec<u8>, DmcpError> {
        match &mut self.transport {
            DmcpTransport::Tcp(stream) => {
                stream.write_all(request)?;
                let mut len_buf = [0u8; 2];
                stream.read_exact(&mut len_buf)?;
                let body_len = u16::from_le_bytes(len_buf) as usize;
                if body_len < 6 || body_len > 4110 {
                    return Err(DmcpError::BadHeader);
                }
                let mut full = Vec::with_capacity(2 + body_len);
                full.extend_from_slice(&len_buf);
                full.resize(2 + body_len, 0);
                stream.read_exact(&mut full[2..])?;
                Ok(full)
            }
            DmcpTransport::Udp { socket, peer } => {
                socket.send_to(request, *peer)?;
                let mut buf = [0u8; 4200];
                let (n, _) = socket.recv_from(&mut buf)?;
                Ok(buf[..n].to_vec())
            }
        }
    }

    pub fn read_registers_u32(
        &mut self,
        file: u16,
        element: u16,
        count: u16,
    ) -> Result<Vec<u32>, DmcpError> {
        let tx = self.tx_counter;
        self.tx_counter = self.tx_counter.wrapping_add(1);
        let req = encode_read_request(tx, self.byte_order, file, element, count)?;
        let resp = self.exchange(&req)?;
        decode_read_response(&resp, tx, self.byte_order)
    }

    pub fn read_registers_f32(
        &mut self,
        file: u16,
        element: u16,
        count: u16,
    ) -> Result<Vec<f32>, DmcpError> {
        Ok(self
            .read_registers_u32(file, element, count)?
            .into_iter()
            .map(f32::from_bits)
            .collect())
    }

    pub fn write_registers_u32(
        &mut self,
        file: u16,
        element: u16,
        values: &[u32],
    ) -> Result<(), DmcpError> {
        let tx = self.tx_counter;
        self.tx_counter = self.tx_counter.wrapping_add(1);
        let req = encode_write_request(tx, self.byte_order, file, element, values)?;
        let resp = self.exchange(&req)?;
        decode_write_response(&resp, tx)
    }

    pub fn write_registers_f32(
        &mut self,
        file: u16,
        element: u16,
        values: &[f32],
    ) -> Result<(), DmcpError> {
        let raw: Vec<u32> = values.iter().map(|v| v.to_bits()).collect();
        self.write_registers_u32(file, element, &raw)
    }
}

/// Birim ve entegrasyon testleri için yerel DMCP (RMC200) TCP loopback simülatör sunucusu.
pub struct MockDmcpServer {
    pub addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl MockDmcpServer {
    pub fn start_tcp() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        listener.set_nonblocking(true).unwrap();
        let shutdown = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&shutdown);

        let handle = thread::spawn(move || {
            let mut memory = std::collections::HashMap::<(u16, u16), u32>::new();
            // Varsayılan demo: %MD8.0 = 12.5 mm
            memory.insert((8, 0), 12.5f32.to_bits());
            while !stop.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        // Windows Winsock2 accepts inherit nonblocking=true from the listener.
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_nodelay(true);
                        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
                        while !stop.load(Ordering::Acquire) {
                            let mut len_buf = [0u8; 2];
                            match stream.read(&mut len_buf[0..1]) {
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
                            if stream.read_exact(&mut len_buf[1..2]).is_err() {
                                break;
                            }
                            let body_len = u16::from_le_bytes(len_buf) as usize;
                            let mut body = vec![0u8; body_len];
                            if stream.read_exact(&mut body).is_err() {
                                break;
                            }
                            if body.len() < 12 || body[0..2] != DMCP_MAGIC {
                                continue;
                            }
                            let tx = [body[2], body[3]];
                            let fc = body[4];
                            let order = body[5];
                            let read_u16 = |idx: usize| -> u16 {
                                let b = [body[idx], body[idx + 1]];
                                if order == 0 {
                                    u16::from_le_bytes(b)
                                } else {
                                    u16::from_be_bytes(b)
                                }
                            };
                            let file = read_u16(6);
                            let elem = read_u16(8);
                            let count = read_u16(10);

                            if fc == DMCP_FC_READ_REQ {
                                let resp_len = (6 + count as usize * 4) as u16;
                                let mut resp = Vec::with_capacity(2 + resp_len as usize);
                                resp.extend_from_slice(&resp_len.to_le_bytes());
                                resp.extend_from_slice(&DMCP_MAGIC);
                                resp.extend_from_slice(&tx);
                                resp.push(DMCP_FC_READ_OK);
                                resp.push(0x00);
                                for k in 0..count {
                                    let val = *memory.get(&(file, elem + k)).unwrap_or(&0);
                                    if order == 0 {
                                        resp.extend_from_slice(&val.to_le_bytes());
                                    } else {
                                        resp.extend_from_slice(&val.to_be_bytes());
                                    }
                                }
                                let _ = stream.write_all(&resp);
                            } else if fc == DMCP_FC_WRITE_REQ && body.len() >= 14 + count as usize * 4
                            {
                                for k in 0..count {
                                    let off = 14 + k as usize * 4;
                                    let b = [body[off], body[off + 1], body[off + 2], body[off + 3]];
                                    let val = if order == 0 {
                                        u32::from_le_bytes(b)
                                    } else {
                                        u32::from_be_bytes(b)
                                    };
                                    memory.insert((file, elem + k), val);
                                }
                                let mut resp = [0u8; 8];
                                resp[0..2].copy_from_slice(&6u16.to_le_bytes());
                                resp[2..4].copy_from_slice(&DMCP_MAGIC);
                                resp[4..6].copy_from_slice(&tx);
                                resp[6] = DMCP_FC_WRITE_OK;
                                resp[7] = 0x00;
                                let _ = stream.write_all(&resp);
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

impl Drop for MockDmcpServer {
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
    fn dmcp_tcp_loopback_read_write_f32() {
        let srv = MockDmcpServer::start_tcp();
        let mut client =
            DmcpClient::connect_tcp(&srv.addr.to_string(), Duration::from_secs(2)).unwrap();

        let initial = client.read_registers_f32(8, 0, 1).unwrap();
        assert!((initial[0] - 12.5).abs() < 1e-6);

        client
            .write_registers_f32(56, 0, &[42.25, -7.5, 100.0])
            .unwrap();
        let readback = client.read_registers_f32(56, 0, 3).unwrap();
        assert!((readback[0] - 42.25).abs() < 1e-6);
        assert!((readback[1] - (-7.5)).abs() < 1e-6);
        assert!((readback[2] - 100.0).abs() < 1e-6);
    }

    #[test]
    fn dmcp_encoding_matches_delta_spec_example() {
        let req = encode_write_request(0, DmcpByteOrder::LsbFirst, 0x38, 0, &[0x11223344]).unwrap();
        assert_eq!(
            req,
            vec![
                0x12, 0x00, 0x00, 0x02, 0x00, 0x00, 0x15, 0x00, 0x38, 0x00, 0x00, 0x00, 0x01,
                0x00, 0x00, 0x00, 0x44, 0x33, 0x22, 0x11
            ]
        );
    }
}
