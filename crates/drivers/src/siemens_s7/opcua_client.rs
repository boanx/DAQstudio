use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

/// Optimize edilmiş S7-1200/1500 DB erişimi için saf Rust OPC UA binary TCP (Port 4840) HEL/ACK sondası.
/// Harici OpenSSL veya C kütüphanesi GEREKTİRMEZ.
pub struct OpcUaHelloProbe {
    pub protocol_version: u32,
    pub receive_buffer_size: u32,
    pub send_buffer_size: u32,
}

pub fn probe_opcua_endpoint(addr: &str, endpoint_url: &str, timeout: Duration) -> io::Result<OpcUaHelloProbe> {
    let sa: SocketAddr = addr
        .parse()
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let mut stream = TcpStream::connect_timeout(&sa, timeout)?;
    stream.set_read_timeout(Some(timeout))?;
    stream.set_write_timeout(Some(timeout))?;

    // OPC UA Binary Transport "HEL" + ChunkType "F"
    let url_bytes = endpoint_url.as_bytes();
    let msg_size = (8 + 20 + 4 + url_bytes.len()) as u32;
    let mut hel = Vec::with_capacity(msg_size as usize);
    hel.extend_from_slice(b"HELF");
    hel.extend_from_slice(&msg_size.to_le_bytes());
    hel.extend_from_slice(&0u32.to_le_bytes()); // ProtocolVersion
    hel.extend_from_slice(&65535u32.to_le_bytes()); // ReceiveBufferSize
    hel.extend_from_slice(&65535u32.to_le_bytes()); // SendBufferSize
    hel.extend_from_slice(&0u32.to_le_bytes()); // MaxMessageSize
    hel.extend_from_slice(&0u32.to_le_bytes()); // MaxChunkCount
    hel.extend_from_slice(&(url_bytes.len() as u32).to_le_bytes());
    hel.extend_from_slice(url_bytes);
    stream.write_all(&hel)?;

    let mut ack = [0u8; 28];
    stream.read_exact(&mut ack)?;
    if &ack[0..3] != b"ACK" {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Geçersiz OPC UA ACK yanıtı"));
    }
    Ok(OpcUaHelloProbe {
        protocol_version: u32::from_le_bytes([ack[8], ack[9], ack[10], ack[11]]),
        receive_buffer_size: u32::from_le_bytes([ack[12], ack[13], ack[14], ack[15]]),
        send_buffer_size: u32::from_le_bytes([ack[16], ack[17], ack[18], ack[19]]),
    })
}
