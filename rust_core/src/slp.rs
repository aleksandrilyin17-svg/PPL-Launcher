/// Native Rust Minecraft Server List Ping (SLP) protocol client with true Ping/Pong RTT.

use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

const MAX_SLP_STRING_BYTES: usize = 1024 * 1024; // 1 MB hard cap

fn write_varint(buf: &mut Vec<u8>, value: i32) {
    let mut v = value as u32;
    loop {
        if (v & !0x7Fu32) == 0 {
            buf.push(v as u8);
            return;
        }
        buf.push(((v & 0x7Fu32) | 0x80u32) as u8);
        v >>= 7;
    }
}

fn read_varint<R: Read>(r: &mut R) -> io::Result<i32> {
    let mut num_read = 0u32;
    let mut result = 0i32;
    let mut b = [0u8; 1];
    loop {
        r.read_exact(&mut b)?;
        let byte = b[0];
        let val = (byte & 0x7F) as i32;
        result |= val << (7 * num_read);
        num_read += 1;
        if num_read > 5 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "VarInt too big"));
        }
        if (byte & 0x80) == 0 {
            break;
        }
    }
    Ok(result)
}

fn write_mc_string(buf: &mut Vec<u8>, s: &str) {
    write_varint(buf, s.len() as i32);
    buf.extend_from_slice(s.as_bytes());
}

fn read_mc_string<R: Read>(r: &mut R) -> io::Result<Vec<u8>> {
    let len = read_varint(r)?;
    if len < 0 || (len as usize) > MAX_SLP_STRING_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid SLP string length",
        ));
    }
    let mut data = vec![0u8; len as usize];
    r.read_exact(&mut data)?;
    Ok(data)
}

fn send_packet<W: Write>(w: &mut W, payload: &[u8]) -> io::Result<()> {
    let mut frame = Vec::with_capacity(payload.len() + 5);
    write_varint(&mut frame, payload.len() as i32);
    frame.extend_from_slice(payload);
    w.write_all(&frame)?;
    w.flush()
}

pub struct SlpPingOutput {
    pub json_bytes: Vec<u8>,
    pub ping_ms: i32,
}

/// Executes Minecraft SLP Status + true Ping/Pong RTT measurement.
/// Error codes: -2 DNS failed, -3 connect failed/timeout, -4 IO/protocol error.
pub fn slp_ping(host: &str, port: u16, timeout_ms: u32, protocol_ver: i32) -> Result<SlpPingOutput, i32> {
    let timeout = Duration::from_millis(timeout_ms.clamp(500, 15000) as u64);
    let deadline = Instant::now() + timeout;

    let addrs: Vec<_> = (host, port)
        .to_socket_addrs()
        .map_err(|_| -2)?
        .collect();
    if addrs.is_empty() {
        return Err(-2);
    }

    let mut stream_opt: Option<TcpStream> = None;
    for addr in &addrs {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        let rem = deadline.saturating_duration_since(now);
        if let Ok(s) = TcpStream::connect_timeout(addr, rem) {
            stream_opt = Some(s);
            break;
        }
    }
    let mut stream = stream_opt.ok_or(-3)?;
    let _ = stream.set_nodelay(true);
    let rem = deadline.saturating_duration_since(Instant::now()).max(Duration::from_millis(300));
    let _ = stream.set_read_timeout(Some(rem));
    let _ = stream.set_write_timeout(Some(rem));

    // 1. Handshake (packet 0x00, nextState = 1 Status)
    let mut hs = Vec::with_capacity(host.len() + 16);
    write_varint(&mut hs, 0x00);
    write_varint(&mut hs, protocol_ver);
    write_mc_string(&mut hs, host);
    hs.push(((port >> 8) & 0xFF) as u8);
    hs.push((port & 0xFF) as u8);
    write_varint(&mut hs, 1);
    send_packet(&mut stream, &hs).map_err(|_| -4)?;

    // 2. Status Request (packet 0x00)
    let status_start = Instant::now();
    send_packet(&mut stream, &[0x00]).map_err(|_| -4)?;

    let pkt_len = read_varint(&mut stream).map_err(|_| -4)?;
    let pkt_id = read_varint(&mut stream).map_err(|_| -4)?;
    if pkt_len <= 0 || pkt_id != 0x00 {
        return Err(-4);
    }
    let json_bytes = read_mc_string(&mut stream).map_err(|_| -4)?;
    let status_ms = status_start.elapsed().as_millis().min(i32::MAX as u128) as i32;

    // 3. True SLP Ping/Pong RTT (packet 0x01 + 8-byte payload)
    // Falls back gracefully to status_ms if a proxy closes after status.
    let mut ping_ms = status_ms;
    let rem_ping = deadline.saturating_duration_since(Instant::now());
    if rem_ping >= Duration::from_millis(200) {
        let _ = stream.set_read_timeout(Some(rem_ping.min(Duration::from_millis(1500))));
        let token: i64 = 0x5050_4C32_3633_0001; // "PPL263.."
        let mut ping_pkt = Vec::with_capacity(9);
        ping_pkt.push(0x01);
        ping_pkt.extend_from_slice(&token.to_be_bytes());

        let rtt_start = Instant::now();
        if send_packet(&mut stream, &ping_pkt).is_ok() {
            if let (Ok(rlen), Ok(rid)) = (read_varint(&mut stream), read_varint(&mut stream)) {
                if rlen >= 9 && rid == 0x01 {
                    let mut pong = [0u8; 8];
                    if stream.read_exact(&mut pong).is_ok() {
                        ping_ms = rtt_start.elapsed().as_millis().min(i32::MAX as u128) as i32;
                    }
                }
            }
        }
    }

    Ok(SlpPingOutput { json_bytes, ping_ms })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varint_roundtrip() {
        for &v in &[0, 1, 127, 128, 255, 767, 775, 2097151, -1] {
            let mut buf = Vec::new();
            write_varint(&mut buf, v);
            let mut slice = &buf[..];
            assert_eq!(read_varint(&mut slice).unwrap(), v);
        }
    }
}
