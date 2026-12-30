//! PepeLand live SLP status ping (direct in-process Rust `slp::slp_ping`)
//! and lightweight Minecraft Login-Start pass probe.

use crate::auth::AuthAccount;
use crate::lang;
use crate::slp;
use serde_json::Value;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

pub const SERVER_HOST: &str = "ru.play.pepeland.net";
pub const SERVER_PORT: u16 = 25565;

#[derive(Debug, Clone, Default)]
pub struct ServerPingResult {
    pub online: bool,
    pub players_online: i32,
    pub players_max: i32,
    pub ping_ms: i32,
    pub version_name: String,
    pub motd: String,
    pub error: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassState {
    Unknown,
    NotLoggedIn,
    NoLicense,
    ServerOffline,
    LicenseVerifiedCheckCabinet,
    RejectedByServer,
}

#[derive(Debug, Clone)]
pub struct PassCheckResult {
    pub state: PassState,
    pub title: String,
    pub detail: String,
}

pub fn ping_server() -> ServerPingResult {
    ping_host(SERVER_HOST, SERVER_PORT, 4500)
}

pub fn ping_host(host: &str, port: u16, timeout_ms: u32) -> ServerPingResult {
    let mut res = ServerPingResult::default();
    match slp::slp_ping(host, port, timeout_ms, -1) {
        Ok(raw) => {
            res.online = true;
            res.ping_ms = raw.ping_ms;
            if let Ok(json_str) = String::from_utf8(raw.json_bytes) {
                if let Ok(v) = serde_json::from_str::<Value>(&json_str) {
                    if let Some(pl) = v.get("players") {
                        res.players_online = pl.get("online").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                        res.players_max = pl.get("max").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                    }
                    if let Some(ver) = v.get("version") {
                        res.version_name = ver.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    }
                    if let Some(desc) = v.get("description") {
                        res.motd = extract_mc_text(desc);
                    }
                }
            }
        }
        Err(-2) => {
            res.error = lang::t("Не удалось разрешить адрес сервера", "Failed to resolve server host").into();
        }
        Err(-3) => {
            res.error = lang::t("Таймаут подключения", "Connection timeout").into();
        }
        Err(code) => {
            res.error = format!("{} ({})", lang::t("Ошибка подключения SLP", "SLP connection error"), code);
        }
    }
    res
}

pub fn verify_pass(account: Option<&AuthAccount>, ping: Option<&ServerPingResult>) -> PassCheckResult {
    let acc = match account {
        Some(a) if !a.username.is_empty() => a,
        _ => {
            return PassCheckResult {
                state: PassState::NotLoggedIn,
                title: lang::t("Нужен вход Microsoft", "Microsoft login required").into(),
                detail: lang::t(
                    "PepeLand принимает только лицензионные аккаунты Java Edition.",
                    "PepeLand requires a licensed Minecraft Java account.",
                )
                .into(),
            };
        }
    };
    if !acc.has_java_license {
        return PassCheckResult {
            state: PassState::NoLicense,
            title: lang::t("Нет лицензии Java Edition", "No Java Edition license").into(),
            detail: lang::t(
                "Для проходки нужна официальная лицензия Minecraft: Java Edition.",
                "An official Minecraft: Java Edition license is required.",
            )
            .into(),
        };
    }
    let fresh_ping;
    let p = match ping {
        Some(x) if x.online => x,
        _ => {
            fresh_ping = ping_server();
            if fresh_ping.online {
                &fresh_ping
            } else {
                return PassCheckResult {
                    state: PassState::ServerOffline,
                    title: lang::t("Сервер недоступен", "Server unreachable").into(),
                    detail: lang::t(
                        "Не удалось пингануть ru.play.pepeland.net.",
                        "Could not reach ru.play.pepeland.net.",
                    )
                    .into(),
                };
            }
        }
    };

    if let Some(kick) = probe_login_start(&acc.username, &acc.uuid) {
        let lower = kick.to_lowercase();
        if lower.contains("whitelist")
            || lower.contains("проход")
            || lower.contains("доступ")
            || lower.contains("not allowed")
        {
            return PassCheckResult {
                state: PassState::RejectedByServer,
                title: lang::t("Проходка не найдена", "Pass not found").into(),
                detail: kick,
            };
        }
    }

    PassCheckResult {
        state: PassState::LicenseVerifiedCheckCabinet,
        title: lang::t("Лицензия подтверждена", "License verified").into(),
        detail: if lang::is_ru() {
            format!(
                "Аккаунт {} с лицензией Java. Сервер онлайн ({} чел.). Точный статус проходки проверь в кабинете pepeland.net.",
                acc.username, p.players_online
            )
        } else {
            format!(
                "Java license verified for {}. Server online ({}). Confirm season pass in pepeland.net cabinet.",
                acc.username, p.players_online
            )
        },
    }
}

fn probe_login_start(username: &str, uuid_str: &str) -> Option<String> {
    let addr = (SERVER_HOST, SERVER_PORT).to_socket_addrs().ok()?.next()?;
    let timeout = Duration::from_millis(2500);
    let mut stream = TcpStream::connect_timeout(&addr, timeout).ok()?;
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    // Handshake nextState = 2 (login)
    let mut hs = Vec::new();
    write_varint(&mut hs, 0x00);
    write_varint(&mut hs, 775);
    write_string(&mut hs, SERVER_HOST);
    hs.push(((SERVER_PORT >> 8) & 0xFF) as u8);
    hs.push((SERVER_PORT & 0xFF) as u8);
    write_varint(&mut hs, 2);
    send_packet(&mut stream, &hs).ok()?;

    // Login Start (0x00): username + 16-byte big-endian UUID
    let mut ls = Vec::new();
    write_varint(&mut ls, 0x00);
    write_string(&mut ls, username);
    ls.extend_from_slice(&parse_uuid_bytes(uuid_str));
    send_packet(&mut stream, &ls).ok()?;

    let len = read_varint(&mut stream).ok()?;
    let pkt_id = read_varint(&mut stream).ok()?;
    if len > 0 && pkt_id == 0x00 {
        let reason_json = read_string(&mut stream).ok()?;
        let v: Value = serde_json::from_str(&reason_json).unwrap_or(Value::String(reason_json));
        return Some(extract_mc_text(&v));
    }
    None
}

fn parse_uuid_bytes(s: &str) -> [u8; 16] {
    let clean: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    let mut out = [0u8; 16];
    if clean.len() == 32 {
        for i in 0..16 {
            if let Ok(b) = u8::from_str_radix(&clean[i * 2..i * 2 + 2], 16) {
                out[i] = b;
            }
        }
    }
    out
}

pub fn extract_mc_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Object(map) => {
            let mut out = String::new();
            if let Some(t) = map.get("text").and_then(|x| x.as_str()) {
                out.push_str(t);
            }
            if let Some(extra) = map.get("extra").and_then(|x| x.as_array()) {
                for item in extra {
                    out.push_str(&extract_mc_text(item));
                }
            }
            if out.is_empty() {
                if let Some(tr) = map.get("translate").and_then(|x| x.as_str()) {
                    out.push_str(tr);
                }
            }
            out
        }
        Value::Array(arr) => {
            let mut out = String::new();
            for item in arr {
                out.push_str(&extract_mc_text(item));
            }
            out
        }
        _ => String::new(),
    }
}

fn write_varint(buf: &mut Vec<u8>, value: i32) {
    let mut v = value as u32;
    loop {
        if (v & !0x7F) == 0 {
            buf.push(v as u8);
            return;
        }
        buf.push(((v & 0x7F) | 0x80) as u8);
        v >>= 7;
    }
}

fn write_string(buf: &mut Vec<u8>, s: &str) {
    write_varint(buf, s.len() as i32);
    buf.extend_from_slice(s.as_bytes());
}

fn send_packet(stream: &mut TcpStream, payload: &[u8]) -> std::io::Result<()> {
    let mut full = Vec::with_capacity(payload.len() + 5);
    write_varint(&mut full, payload.len() as i32);
    full.extend_from_slice(payload);
    stream.write_all(&full)?;
    stream.flush()
}

fn read_varint(stream: &mut TcpStream) -> std::io::Result<i32> {
    let mut num_read = 0;
    let mut result = 0i32;
    loop {
        let mut b = [0u8; 1];
        stream.read_exact(&mut b)?;
        result |= ((b[0] & 0x7F) as i32) << (7 * num_read);
        num_read += 1;
        if num_read > 5 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "VarInt too big"));
        }
        if (b[0] & 0x80) == 0 {
            return Ok(result);
        }
    }
}

fn read_string(stream: &mut TcpStream) -> std::io::Result<String> {
    let len = read_varint(stream)?;
    if !(0..=1_048_576).contains(&len) {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "Invalid SLP string len"));
    }
    let mut buf = vec![0u8; len as usize];
    stream.read_exact(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}
