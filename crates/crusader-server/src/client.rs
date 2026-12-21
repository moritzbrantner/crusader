//! A game client's connection to a hosted battle: WebTransport (wtransport) through
//! game-server's frames, on a thread of its own with a single-threaded tokio runtime. The game
//! sends one [`crusader_sim::wire::Input`] per network tick and polls for the welcome,
//! snapshots (whole, reassembled from fragments) and the end of the session.
//!
//! A session that is lost (not closed by either side) is resumed at game-server's reconnect
//! route with the token from the last welcome, retrying until the welcome's grace runs out; the
//! host gives back the same seat.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use game_server::{
    BrowserRoutePrefix, MatchId, ReconnectToken, SnapshotReassembler, WELCOME_BYTES, Welcome,
};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::time::Instant;
use wtransport::error::ConnectionError;
use wtransport::tls::Sha256Digest;
use wtransport::{ClientConfig, Endpoint};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(8);
/// No snapshot for this long loses the session.
const SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(5);
/// Between reconnect attempts.
const RETRY_INTERVAL: Duration = Duration::from_millis(500);

/// Which certificate to accept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trust {
    /// A CA-signed certificate, checked against the system's roots.
    System,
    /// A self-signed certificate with this SHA-256 (from the server's query answer).
    Pinned([u8; 32]),
}

/// What the connection reports to the game.
#[derive(Debug)]
pub enum NetEvent {
    /// Admitted (or readmitted after a loss) as `player_id`.
    Welcome { player_id: u32 },
    /// A whole snapshot payload ([`crusader_sim::wire::apply_snapshot`]).
    Snapshot(Vec<u8>),
    /// The session was lost and is being resumed, and why it was lost.
    Reconnecting(String),
    /// The session ended (or never started), and why.
    Closed(String),
}

pub struct Connection {
    outgoing: UnboundedSender<Vec<u8>>,
    incoming: Receiver<NetEvent>,
    sequence: u32,
}

impl Connection {
    /// Starts connecting to `url` (`https://host:port/crusader/matches/<id>`).
    pub fn open(url: String, trust: Trust) -> Self {
        let (outgoing, commands) = unbounded_channel();
        let (events, incoming) = channel();
        std::thread::Builder::new()
            .name("crusader-net".into())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime,
                    Err(error) => {
                        let _ = events.send(NetEvent::Closed(error.to_string()));
                        return;
                    }
                };
                if let Some(reason) = runtime.block_on(run(&url, trust, commands, &events)) {
                    let _ = events.send(NetEvent::Closed(reason));
                }
            })
            .expect("a network thread");
        Self {
            outgoing,
            incoming,
            sequence: 0,
        }
    }

    /// Sends one input ([`crusader_sim::wire::encode_input`]).
    pub fn send(&mut self, payload: &[u8]) {
        self.sequence = self.sequence.wrapping_add(1).max(1);
        if let Ok(frame) = game_server::encode_command(self.sequence, payload) {
            let _ = self.outgoing.send(frame);
        }
    }

    /// Everything that arrived since the last poll.
    pub fn poll(&self) -> Vec<NetEvent> {
        self.incoming.try_iter().collect()
    }
}

/// How long after a loss the host keeps the seat, from `welcome`.
fn grace(welcome: &Welcome) -> Duration {
    let ticks = welcome.reconnect_grace_ticks.min(u64::from(u32::MAX));
    Duration::from_secs(ticks) / u32::from(welcome.tick_hz.max(1))
}

/// The reconnect URL for the match at `url` with the token from `welcome`.
fn reconnect_url(url: &str, welcome: &Welcome) -> Option<String> {
    let path_start = url.find("://").map_or(0, |scheme| scheme + 3);
    let path_start = path_start + url[path_start..].find('/')?;
    let (origin, path) = url.split_at(path_start);
    let (prefix, id) = path.trim_end_matches('/').rsplit_once("/matches/")?;
    let prefix = BrowserRoutePrefix::new(prefix).ok()?;
    let id = MatchId::new(id.to_owned()).ok()?;
    let token = ReconnectToken(welcome.reconnect_token);
    Some(format!("{origin}{}", prefix.reconnect_path(&id, token)))
}

enum End {
    Dropped,
    Closed(String),
    Lost(String),
}

async fn run(
    url: &str,
    trust: Trust,
    mut commands: UnboundedReceiver<Vec<u8>>,
    events: &Sender<NetEvent>,
) -> Option<String> {
    let mut welcome = None;
    let mut reason = match session(url, trust, &mut commands, events, &mut welcome).await {
        End::Dropped => return None,
        End::Closed(reason) => return Some(reason),
        End::Lost(reason) => reason,
    };
    'resume: loop {
        let last = welcome?;
        let resume = reconnect_url(url, &last)?;
        let deadline = Instant::now() + grace(&last);
        let _ = events.send(NetEvent::Reconnecting(reason.clone()));
        while Instant::now() < deadline {
            while commands.try_recv().is_ok() {}
            match session(&resume, trust, &mut commands, events, &mut welcome).await {
                End::Dropped => return None,
                _ if welcome == Some(last) => tokio::time::sleep(RETRY_INTERVAL).await,
                End::Lost(lost) => {
                    reason = lost;
                    continue 'resume;
                }
                End::Closed(closed) => return Some(closed),
            }
        }
        return Some(format!("{reason}; reconnecting timed out"));
    }
}

const fn closed_on_purpose(error: &ConnectionError) -> bool {
    matches!(
        error,
        ConnectionError::ApplicationClosed(_) | ConnectionError::LocallyClosed
    )
}

async fn session(
    url: &str,
    trust: Trust,
    commands: &mut UnboundedReceiver<Vec<u8>>,
    events: &Sender<NetEvent>,
    welcome: &mut Option<Welcome>,
) -> End {
    let text = |error: &dyn std::fmt::Display| error.to_string();
    let connected = tokio::time::timeout(CONNECT_TIMEOUT, async {
        let builder = ClientConfig::builder().with_bind_default();
        let config = match trust {
            Trust::Pinned(hash) => {
                builder.with_server_certificate_hashes([Sha256Digest::new(hash)])
            }
            Trust::System => builder.with_native_certs(),
        }
        .keep_alive_interval(Some(Duration::from_secs(1)))
        .build();
        let endpoint = Endpoint::client(config).map_err(|e| text(&e))?;
        let connection = endpoint.connect(url).await.map_err(|e| text(&e))?;
        let mut stream = connection.accept_uni().await.map_err(|e| text(&e))?;
        let mut bytes = [0; WELCOME_BYTES];
        stream.read_exact(&mut bytes).await.map_err(|e| text(&e))?;
        let welcome = game_server::decode_welcome(&bytes).map_err(|e| text(&e))?;
        Ok::<_, String>((endpoint, connection, welcome))
    })
    .await;
    let (endpoint, connection, admitted) = match connected {
        Ok(Ok(connected)) => connected,
        Ok(Err(reason)) => return End::Closed(reason),
        Err(_) => return End::Closed("connecting timed out".to_owned()),
    };
    if admitted.tick_hz != crusader_sim::wire::NET_TICK_HZ {
        return End::Closed("the server runs another version of the game".to_owned());
    }
    *welcome = Some(admitted);
    if events
        .send(NetEvent::Welcome {
            player_id: admitted.player_id,
        })
        .is_err()
    {
        return End::Dropped;
    }
    let mut reassembler = SnapshotReassembler::new();
    loop {
        tokio::select! {
            datagram = tokio::time::timeout(SNAPSHOT_TIMEOUT, connection.receive_datagram()) => {
                let datagram = match datagram {
                    Err(_) => return End::Lost("the server went quiet".to_owned()),
                    Ok(Err(error)) if closed_on_purpose(&error) => return End::Closed(text(&error)),
                    Ok(Err(error)) => return End::Lost(text(&error)),
                    Ok(Ok(datagram)) => datagram,
                };
                let frame = match reassembler.accept(&datagram) {
                    Ok(frame) => frame,
                    Err(error) => return End::Closed(text(&error)),
                };
                if let Some(frame) = frame
                    && events.send(NetEvent::Snapshot(frame.payload)).is_err()
                {
                    return End::Dropped;
                }
            }
            command = commands.recv() => match command {
                None => {
                    connection.close(wtransport::VarInt::from_u32(0), b"left the battle");
                    let _ = tokio::time::timeout(Duration::from_millis(500), endpoint.wait_idle()).await;
                    return End::Dropped;
                }
                Some(frame) => {
                    let _ = connection.send_datagram(frame);
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_server::RECONNECT_TOKEN_BYTES;

    #[test]
    fn reconnects_at_the_match_reconnect_route() {
        let welcome = Welcome {
            player_id: 3,
            tick_hz: 20,
            max_players: 6,
            current_tick: 0,
            connection_epoch: 1,
            reconnect_token: [0xab; RECONNECT_TOKEN_BYTES],
            reconnect_grace_ticks: 600,
        };
        assert_eq!(
            reconnect_url("https://10.0.0.2:4433/crusader/matches/battle", &welcome).unwrap(),
            format!(
                "https://10.0.0.2:4433/crusader/matches/battle/reconnect/{}",
                "ab".repeat(RECONNECT_TOKEN_BYTES)
            )
        );
        assert_eq!(grace(&welcome), Duration::from_secs(30));
    }
}
