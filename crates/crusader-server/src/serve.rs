//! Serving a battle: game-server's WebTransport host for the match, and the query responder
//! beside it. [`serve`] runs on a tokio runtime (the dedicated server's); [`LocalServer`] runs
//! the same on a thread of its own, for a game hosted on the local network from the client.

use std::error::Error;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::time::Duration;

use game_server::{
    BrowserRoutePrefix, LiveMatchHost, MatchHost, MatchHostServer, MatchHostWebTransportConfig,
    MatchId, MatchRuntime,
};
use tokio::sync::mpsc;

use crate::host::{BattleHost, Rules};
use crate::query::{self, ServerInfo};

/// Matches are served at `<ROUTE_PREFIX>/matches/<id>`.
pub const ROUTE_PREFIX: &str = "/crusader";
/// The one match a server hosts.
pub const MATCH_ID: &str = "battle";
/// How long a lost player's seat is kept, in network ticks (30 s).
pub const RECONNECT_GRACE_TICKS: u64 = 30 * crusader_sim::wire::NET_TICK_HZ as u64;

pub type BoxError = Box<dyn Error + Send + Sync>;

/// Where the server's TLS identity comes from.
#[derive(Clone, Debug)]
pub enum Identity {
    /// A certificate (CA-signed, for a public server) and its key, as PEM files.
    Files { certificate: PathBuf, key: PathBuf },
    /// A fresh self-signed certificate written to this directory; clients pin its hash, which
    /// the query answer publishes (local networks, quick dedicated servers).
    SelfSigned { dir: PathBuf },
}

#[derive(Clone, Debug)]
pub struct ServerConfig {
    pub name: String,
    /// The WebTransport (UDP) port; queries are answered on the next port.
    pub port: u16,
    pub bind_ip: Option<IpAddr>,
    pub rules: Rules,
    pub identity: Identity,
}

impl ServerConfig {
    pub fn query_port(&self) -> u16 {
        self.port.wrapping_add(1)
    }

    pub fn path() -> String {
        format!("{ROUTE_PREFIX}/matches/{MATCH_ID}")
    }
}

/// A prepared identity: its PEM files and, when self-signed, the hash to pin.
struct Prepared {
    certificate: PathBuf,
    key: PathBuf,
    hash: Option<[u8; 32]>,
}

async fn prepare(identity: &Identity) -> Result<Prepared, BoxError> {
    match identity {
        Identity::Files { certificate, key } => Ok(Prepared {
            certificate: certificate.clone(),
            key: key.clone(),
            hash: None,
        }),
        Identity::SelfSigned { dir } => {
            std::fs::create_dir_all(dir)?;
            let identity = wtransport::Identity::self_signed(["localhost", "127.0.0.1", "::1"])?;
            let certificate = dir.join("cert.pem");
            let key = dir.join("key.pem");
            identity
                .certificate_chain()
                .store_pemfile(&certificate)
                .await?;
            identity.private_key().store_secret_pemfile(&key).await?;
            let hash = *identity.certificate_chain().as_slice()[0].hash().as_ref();
            Ok(Prepared {
                certificate,
                key,
                hash: Some(hash),
            })
        }
    }
}

/// What a running server tells whoever started it.
#[derive(Clone, Debug)]
pub struct Ready {
    pub port: u16,
    pub certificate_hash: Option<[u8; 32]>,
}

/// Serves `config` until `shutdown` receives (or closes); `ready` hears once it listens.
pub async fn serve(
    config: ServerConfig,
    shutdown: mpsc::Receiver<()>,
    ready: Option<std::sync::mpsc::Sender<Result<Ready, String>>>,
) -> Result<(), BoxError> {
    let started = async {
        let prepared = prepare(&config.identity).await?;
        let simulation = BattleHost::new(config.rules.clone())?;
        let mut host = MatchHost::new(1)?;
        let id = MatchId::new(MATCH_ID.to_string())?;
        host.insert(
            id.clone(),
            MatchRuntime::new(simulation, RECONNECT_GRACE_TICKS),
        )
        .map_err(|failure| failure.into_parts().0)?;
        let host = LiveMatchHost::new(host);
        let bind = config.bind_ip.unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
        let socket =
            tokio::net::UdpSocket::bind(SocketAddr::new(bind, config.query_port())).await?;
        socket.set_broadcast(true)?;
        Ok::<_, BoxError>((prepared, host, id, socket))
    }
    .await;
    let (prepared, host, id, socket) = match started {
        Ok(s) => s,
        Err(e) => {
            if let Some(ready) = &ready {
                let _ = ready.send(Err(e.to_string()));
            }
            return Err(e);
        }
    };
    let answers = tokio::spawn(answer_queries(
        socket,
        host.clone(),
        id,
        config.clone(),
        prepared.hash,
    ));
    let transport = MatchHostWebTransportConfig {
        port: config.port,
        bind_ip: config.bind_ip,
        certificate_pem: prepared.certificate,
        private_key_pem: prepared.key,
        route_prefix: BrowserRoutePrefix::new(ROUTE_PREFIX.to_string())?,
        allowed_origins: None,
        drain_grace: Duration::from_millis(500),
    };
    if let Some(ready) = ready {
        let _ = ready.send(Ok(Ready {
            port: config.port,
            certificate_hash: prepared.hash,
        }));
    }
    let served = MatchHostServer::new(host, transport)
        .shutdown(shutdown)
        .serve()
        .await;
    answers.abort();
    served?;
    Ok(())
}

async fn answer_queries(
    socket: tokio::net::UdpSocket,
    host: LiveMatchHost<BattleHost>,
    id: MatchId,
    config: ServerConfig,
    hash: Option<[u8; 32]>,
) {
    let mut buf = [0u8; 512];
    loop {
        let Ok((n, from)) = socket.recv_from(&mut buf).await else {
            continue;
        };
        if !query::is_request(&buf[..n]) {
            continue;
        }
        let Ok((map, people, max_people)) = host
            .inspect(&id, |runtime| {
                let sim = runtime.simulation();
                (
                    sim.battle().config.map,
                    sim.people() as u16,
                    game_server::GameSimulation::max_players(sim) as u16,
                )
            })
            .await
        else {
            continue;
        };
        let info = ServerInfo {
            name: config.name.clone(),
            map,
            people,
            max_people,
            army_size: config.rules.army_size as u16,
            port: config.port,
            path: ServerConfig::path(),
            certificate_hash: hash,
            version: crusader_sim::wire::WIRE_VERSION,
        };
        let _ = socket.send_to(&query::encode_answer(&info), from).await;
    }
}

/// A server running on a thread of its own (a game hosted from the client).
pub struct LocalServer {
    stop: Option<mpsc::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
    pub ready: Ready,
}

impl LocalServer {
    /// Starts serving `config`; returns once it listens, or why it could not.
    pub fn start(config: ServerConfig) -> Result<Self, String> {
        let (stop, shutdown) = mpsc::channel(1);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("crusader-host".into())
            .spawn(move || {
                let runtime = match tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                {
                    Ok(r) => r,
                    Err(e) => {
                        let _ = ready_tx.send(Err(e.to_string()));
                        return;
                    }
                };
                if let Err(e) = runtime.block_on(serve(config, shutdown, Some(ready_tx))) {
                    eprintln!("crusader: the hosted game stopped: {e}");
                }
            })
            .map_err(|e| e.to_string())?;
        let ready = ready_rx
            .recv_timeout(Duration::from_secs(15))
            .map_err(|_| "the server did not start".to_string())??;
        // A listener that fails to bind ends `serve` at once: give it a moment to show.
        std::thread::sleep(Duration::from_millis(150));
        if thread.is_finished() {
            return Err(format!(
                "the game port {} could not be opened (in use?)",
                ready.port
            ));
        }
        Ok(Self {
            stop: Some(stop),
            thread: Some(thread),
            ready,
        })
    }

    /// The URL this machine joins its own game at.
    pub fn local_url(&self) -> String {
        format!(
            "https://127.0.0.1:{}{}",
            self.ready.port,
            ServerConfig::path()
        )
    }
}

impl Drop for LocalServer {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.try_send(());
        }
        if let Some(thread) = self.thread.take() {
            // The host drains for half a second; do not hang the game if it does not.
            let deadline = std::time::Instant::now() + Duration::from_secs(3);
            while !thread.is_finished() && std::time::Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
            if thread.is_finished() {
                let _ = thread.join();
            }
        }
    }
}
