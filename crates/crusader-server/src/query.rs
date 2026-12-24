//! The server query: one UDP datagram asks a server what it is playing, one answers. Clients use
//! it to find games on the local network (a broadcast to [`QUERY_PORT`]) and to show the
//! servers they know online, with their battle, people and ping, before joining over
//! WebTransport.
//!
//! A request is padded to [`REQUEST_BYTES`], longer than any answer, so the query can never be
//! used to amplify traffic toward a forged sender. A self-signed server publishes its
//! certificate's SHA-256 in the answer: clients on a LAN pin it rather than trusting a CA.

use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use crusader_sim::maps::MapId;
#[cfg(test)]
use crusader_sim::wire::WIRE_VERSION;

/// Where servers serve WebTransport unless told otherwise.
pub const GAME_PORT: u16 = 4433;
/// Where servers listen for queries unless told otherwise: the port after the game's.
pub const QUERY_PORT: u16 = GAME_PORT + 1;
/// Every request is exactly this long.
pub const REQUEST_BYTES: usize = 160;
const ASK: &[u8; 6] = b"CRSD?\x01";
const ANSWER: &[u8; 6] = b"CRSD!\x01";
const MAX_TEXT: usize = 40;

/// What a server says about itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerInfo {
    pub name: String,
    pub map: MapId,
    pub people: u16,
    pub max_people: u16,
    pub army_size: u16,
    /// The WebTransport port and the match's path (`/crusader/matches/<id>`).
    pub port: u16,
    pub path: String,
    /// The SHA-256 of a self-signed certificate to pin; `None` when it is CA-signed.
    pub certificate_hash: Option<[u8; 32]>,
    /// The wire version it speaks ([`WIRE_VERSION`]).
    pub version: u8,
}

/// A server that answered, where from and how quickly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub addr: SocketAddr,
    pub info: ServerInfo,
    pub ping: Duration,
}

impl Found {
    /// The URL to join it at.
    pub fn url(&self) -> String {
        let host = match self.addr.ip() {
            std::net::IpAddr::V6(ip) => format!("[{ip}]"),
            ip => ip.to_string(),
        };
        format!("https://{host}:{}{}", self.info.port, self.info.path)
    }
}

pub fn request() -> Vec<u8> {
    let mut r = vec![0u8; REQUEST_BYTES];
    r[..ASK.len()].copy_from_slice(ASK);
    r
}

pub fn is_request(bytes: &[u8]) -> bool {
    bytes.len() == REQUEST_BYTES && bytes.starts_with(ASK)
}

fn put_text(out: &mut Vec<u8>, s: &str) {
    let mut n = s.len().min(MAX_TEXT);
    while !s.is_char_boundary(n) {
        n -= 1;
    }
    out.push(n as u8);
    out.extend_from_slice(&s.as_bytes()[..n]);
}

pub fn encode_answer(info: &ServerInfo) -> Vec<u8> {
    let mut out = Vec::with_capacity(128);
    out.extend_from_slice(ANSWER);
    out.push(info.version);
    put_text(&mut out, &info.name);
    out.push(MapId::ALL.iter().position(|m| *m == info.map).unwrap_or(0) as u8);
    out.extend_from_slice(&info.people.to_le_bytes());
    out.extend_from_slice(&info.max_people.to_le_bytes());
    out.extend_from_slice(&info.army_size.to_le_bytes());
    out.extend_from_slice(&info.port.to_le_bytes());
    put_text(&mut out, &info.path);
    match info.certificate_hash {
        Some(hash) => {
            out.push(1);
            out.extend_from_slice(&hash);
        }
        None => out.push(0),
    }
    debug_assert!(out.len() < REQUEST_BYTES);
    out
}

pub fn decode_answer(bytes: &[u8]) -> Option<ServerInfo> {
    let rest = bytes.strip_prefix(ANSWER)?;
    let mut at = 0;
    let mut take = |n: usize| -> Option<&[u8]> {
        let s = rest.get(at..at + n)?;
        at += n;
        Some(s)
    };
    let version = take(1)?[0];
    let n = take(1)?[0] as usize;
    let name = std::str::from_utf8(take(n)?).ok()?.to_string();
    let map = *MapId::ALL.get(take(1)?[0] as usize)?;
    let u16_ = |b: &[u8]| u16::from_le_bytes([b[0], b[1]]);
    let people = u16_(take(2)?);
    let max_people = u16_(take(2)?);
    let army_size = u16_(take(2)?);
    let port = u16_(take(2)?);
    let n = take(1)?[0] as usize;
    let path = std::str::from_utf8(take(n)?).ok()?.to_string();
    let certificate_hash = match take(1)?[0] {
        0 => None,
        1 => Some(take(32)?.try_into().ok()?),
        _ => return None,
    };
    if !path.starts_with('/') {
        return None;
    }
    Some(ServerInfo {
        name,
        map,
        people,
        max_people,
        army_size,
        port,
        path,
        certificate_hash,
        version,
    })
}

/// Asks every address in `targets` (broadcast addresses included) and gathers the answers that
/// arrive within `wait`, one per server.
pub fn ask(targets: &[SocketAddr], wait: Duration) -> std::io::Result<Vec<Found>> {
    let socket = UdpSocket::bind(("0.0.0.0", 0))?;
    socket.set_broadcast(true)?;
    let sent = Instant::now();
    let request = request();
    for t in targets {
        // An unreachable target (no route, no IPv6) does not stop the others.
        let _ = socket.send_to(&request, t);
    }
    let mut found: Vec<Found> = Vec::new();
    let mut buf = [0u8; 512];
    loop {
        let left = wait.saturating_sub(sent.elapsed());
        if left.is_zero() {
            break;
        }
        socket.set_read_timeout(Some(left))?;
        match socket.recv_from(&mut buf) {
            Ok((n, from)) => {
                // One server heard twice (through the broadcast and at loopback, say) is listed
                // once, at the address that answered first.
                if let Some(info) = decode_answer(&buf[..n])
                    && !found.iter().any(|f| f.info == info)
                {
                    found.push(Found {
                        addr: from,
                        info,
                        ping: sent.elapsed(),
                    });
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                break;
            }
            // Windows reports a refused earlier send here; keep listening.
            Err(_) => continue,
        }
    }
    found.sort_by_key(|f| f.ping);
    Ok(found)
}

/// The local network's broadcast and this machine, at the query port.
pub fn lan_targets() -> Vec<SocketAddr> {
    vec![
        SocketAddr::from(([255, 255, 255, 255], QUERY_PORT)),
        SocketAddr::from(([127, 0, 0, 1], QUERY_PORT)),
    ]
}

/// `host[:port]` as a query target. The port is the game's (WebTransport) port and its server
/// answers queries on the next one; no port means the defaults ([`GAME_PORT`], [`QUERY_PORT`]).
pub fn target_of(address: &str) -> Option<SocketAddr> {
    use std::net::ToSocketAddrs;
    let address = address.trim();
    if address.is_empty() {
        return None;
    }
    let with_port = if address
        .rsplit_once(':')
        .is_some_and(|(h, p)| p.parse::<u16>().is_ok() && (!h.contains(':') || h.ends_with(']')))
    {
        let (h, p) = address.rsplit_once(':')?;
        let p: u16 = p.parse().ok()?;
        format!("{h}:{}", p.checked_add(1)?)
    } else {
        format!("{address}:{QUERY_PORT}")
    };
    with_port.to_socket_addrs().ok()?.next()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info() -> ServerInfo {
        ServerInfo {
            name: "Outremer — Krak des Chevaliers".into(),
            map: MapId::Kerak,
            people: 3,
            max_people: 64,
            army_size: 40,
            port: 4433,
            path: "/crusader/matches/battle".into(),
            certificate_hash: Some([7; 32]),
            version: WIRE_VERSION,
        }
    }

    #[test]
    fn answers_round_trip_and_never_outgrow_the_request() {
        let mut long = info();
        long.name = "x".repeat(300);
        long.path = format!("/{}", "y".repeat(300));
        for i in [info(), long] {
            let bytes = encode_answer(&i);
            assert!(bytes.len() < REQUEST_BYTES, "{} bytes", bytes.len());
            let back = decode_answer(&bytes).unwrap();
            assert_eq!(back.map, i.map);
            assert_eq!(back.certificate_hash, i.certificate_hash);
            assert!(back.name.len() <= MAX_TEXT);
        }
        assert_eq!(decode_answer(&encode_answer(&info())).unwrap(), info());
        assert!(decode_answer(b"CRSD!\x01").is_none());
        assert!(is_request(&request()));
        assert!(!is_request(&request()[..20]));
    }

    #[test]
    fn addresses_become_query_targets() {
        assert_eq!(
            target_of("127.0.0.1").unwrap(),
            SocketAddr::from(([127, 0, 0, 1], QUERY_PORT))
        );
        assert_eq!(
            target_of("127.0.0.1:4433").unwrap(),
            SocketAddr::from(([127, 0, 0, 1], QUERY_PORT))
        );
        assert_eq!(
            target_of("127.0.0.1:5000").unwrap(),
            SocketAddr::from(([127, 0, 0, 1], 5001))
        );
        assert!(target_of("").is_none());
    }
}
