//! Playing over the network: a battle hosted elsewhere (a dedicated server online, or a game
//! hosted on the local network, perhaps by this very client) mirrored in a local [`Battle`].
//!
//! The session's battle is never ticked here. Every network tick the player's controls go to
//! the host as an [`Input`], and every snapshot from the host overwrites the mirror; its events
//! drive the same effects and sounds as a local battle. Soldiers are drawn between the last two
//! snapshots. The view turns at once (the camera is local); movement answers after a round
//! trip, as there is no prediction yet.

use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use crusader_server::client::{Connection, NetEvent, Trust};
use crusader_server::query::{self, Found};
use crusader_server::serve::LocalServer;
use crusader_sim::Battle;
use crusader_sim::ai::Order;
use crusader_sim::battle::Event;
use crusader_sim::soldier::{Class, Controls};
use crusader_sim::wire::{
    Input, MatchInfo, NET_TICK_HZ, OrderKind, apply_snapshot, encode_input, peek,
};

/// Seconds between snapshots.
pub const NET_INTERVAL: f32 = 1.0 / NET_TICK_HZ as f32;

/// The link to a hosted battle a networked session keeps.
pub struct Remote {
    conn: Connection,
    /// game-server's id for this player, from the welcome.
    pub me: Option<u32>,
    pub input: Input,
    /// Seconds since the last snapshot (for drawing between snapshots).
    pub since: f32,
    send_t: f32,
    /// Why the link is down, while it is being resumed.
    pub status: Option<String>,
    /// Why the session ended, once it has.
    pub closed: Option<String>,
    /// The game this client hosts, kept running while it plays.
    pub host: Option<LocalServer>,
    /// Where it is, for the HUD.
    pub address: String,
    /// A snapshot of another battle (the host moved on to the next field): the session must be
    /// rebuilt for it.
    pub next_battle: Option<Vec<u8>>,
}

impl Remote {
    pub fn new(
        conn: Connection,
        me: Option<u32>,
        name: &str,
        host: Option<LocalServer>,
        address: String,
    ) -> Self {
        Self {
            conn,
            me,
            input: Input {
                name: name.to_string(),
                ..Input::default()
            },
            since: 0.0,
            send_t: 0.0,
            status: None,
            closed: None,
            host,
            address,
            next_battle: None,
        }
    }

    /// Asks to deploy as `class` at spawn option `choice` (repeated until the host does).
    pub fn request_spawn(&mut self, class: Class, choice: usize) {
        self.input.spawn = Some((class, choice.min(255) as u8));
    }

    pub fn request_side(&mut self, team: crusader_sim::Team) {
        self.input.team = Some(team);
    }

    pub fn order(&mut self, order: Order) {
        let kind = match order {
            Order::FollowMe => OrderKind::FollowMe,
            Order::Hold(_) => OrderKind::Hold,
            Order::Charge => OrderKind::Charge,
        };
        self.command(kind);
    }

    pub fn command(&mut self, kind: OrderKind) {
        let n = self
            .input
            .order
            .map(|(n, _)| n)
            .unwrap_or(0)
            .wrapping_add(1);
        self.input.order = Some((n, kind));
        self.send_t = NET_INTERVAL;
    }

    /// One frame: this frame's controls out (every network tick, and at once for a press),
    /// snapshots in. Returns the events of the snapshots applied.
    pub fn frame(&mut self, battle: &mut Battle, controls: Controls, dt: f32) -> Vec<Event> {
        let mut c = controls;
        if c.kick {
            self.input.kicks = self.input.kicks.wrapping_add(1);
            self.send_t = NET_INTERVAL;
        }
        if c.switch_weapon {
            self.input.switches = self.input.switches.wrapping_add(1);
            self.send_t = NET_INTERVAL;
        }
        c.kick = false;
        c.switch_weapon = false;
        let previous = self.input.controls;
        if c.jump != previous.jump || c.attack != previous.attack || c.block != previous.block {
            self.send_t = NET_INTERVAL;
        }
        self.input.controls = c;
        // Deployed: stop asking.
        if battle.player().vitals.alive && battle.player().role.is_player {
            self.input.spawn = None;
        }
        self.send_t += dt;
        if self.send_t >= NET_INTERVAL {
            self.send_t = 0.0;
            self.conn.send(&encode_input(&self.input));
        }
        self.since += dt;
        let mut events = Vec::new();
        for e in self.conn.poll() {
            match e {
                NetEvent::Welcome { player_id } => {
                    self.me = Some(player_id);
                    self.status = None;
                }
                NetEvent::Snapshot(bytes) => {
                    match peek(&bytes) {
                        Ok((_, info)) if info != MatchInfo::of(battle) => {
                            self.next_battle = Some(bytes);
                            continue;
                        }
                        Err(e) => {
                            self.closed = Some(format!("the host sent something unreadable: {e}"));
                            continue;
                        }
                        Ok(_) => {}
                    }
                    match apply_snapshot(battle, &bytes, self.me) {
                        Ok(applied) => {
                            events.extend(applied.events);
                            self.since = 0.0;
                            self.status = None;
                        }
                        Err(e) => {
                            self.closed = Some(format!("the host sent something unreadable: {e}"))
                        }
                    }
                }
                NetEvent::Reconnecting(why) => self.status = Some(format!("Reconnecting ({why})")),
                NetEvent::Closed(why) => self.closed = Some(why),
            }
        }
        events
    }

    /// Where between the last two snapshots to draw, 0..1.
    pub fn alpha(&self) -> f32 {
        (self.since / NET_INTERVAL).clamp(0.0, 1.0)
    }
}

/// Connecting to a battle, before its first snapshot has come.
pub struct Joining {
    pub conn: Connection,
    pub me: Option<u32>,
    pub host: Option<LocalServer>,
    pub address: String,
    pub t: f32,
}

pub enum JoinStep {
    Waiting,
    /// The first snapshot: build the session from it.
    Ready(Vec<u8>),
    Failed(String),
}

impl Joining {
    pub fn start(url: String, trust: Trust, host: Option<LocalServer>, address: String) -> Self {
        Self {
            conn: Connection::open(url, trust),
            me: None,
            host,
            address,
            t: 0.0,
        }
    }

    pub fn step(&mut self, dt: f32, name: &str) -> JoinStep {
        self.t += dt;
        // Introduce ourselves so the host names our soldier before the first deploy.
        if self.me.is_some() {
            let input = Input {
                name: name.to_string(),
                ..Input::default()
            };
            self.conn.send(&encode_input(&input));
        }
        for e in self.conn.poll() {
            match e {
                NetEvent::Welcome { player_id } => self.me = Some(player_id),
                NetEvent::Snapshot(bytes) if self.me.is_some() => return JoinStep::Ready(bytes),
                NetEvent::Snapshot(_) => {}
                NetEvent::Reconnecting(_) => {}
                NetEvent::Closed(why) => return JoinStep::Failed(why),
            }
        }
        if self.t > 20.0 {
            return JoinStep::Failed("no answer from the host".into());
        }
        JoinStep::Waiting
    }

    /// Becomes the session's link.
    pub fn into_remote(self, name: &str) -> Remote {
        Remote::new(self.conn, self.me, name, self.host, self.address)
    }
}

/// How to trust a server that answered the query.
pub fn trust_of(found: &Found) -> Trust {
    match found.info.certificate_hash {
        Some(hash) => Trust::Pinned(hash),
        None => Trust::System,
    }
}

/// Asks servers in the background, so the menu never waits on the network.
pub struct Browser {
    pending: Option<Receiver<Vec<Found>>>,
    pub found: Vec<Found>,
    /// Seconds since the last answer came.
    pub age: f32,
    pub searched: bool,
}

impl Default for Browser {
    fn default() -> Self {
        Self {
            pending: None,
            found: Vec::new(),
            age: f32::INFINITY,
            searched: false,
        }
    }
}

impl Browser {
    /// Asks `targets` again if the last answers are older than `every` seconds.
    pub fn refresh(&mut self, targets: Vec<std::net::SocketAddr>, every: f32, dt: f32) {
        self.age += dt;
        if let Some(rx) = &self.pending
            && let Ok(found) = rx.try_recv()
        {
            self.found = found;
            self.pending = None;
            self.age = 0.0;
            self.searched = true;
        }
        if self.pending.is_none() && self.age > every && !targets.is_empty() {
            let (tx, rx) = channel();
            std::thread::spawn(move || {
                let found = query::ask(&targets, Duration::from_millis(900)).unwrap_or_default();
                let _ = tx.send(found);
            });
            self.pending = Some(rx);
        }
    }

    pub fn searching(&self) -> bool {
        self.pending.is_some()
    }
}
