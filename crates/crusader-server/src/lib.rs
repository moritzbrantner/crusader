//! Crusader battles over the network, on the owner's game-server: the host runs the battle and
//! sends everyone its state; players send their input.
//!
//! - [`host`]: the battle as a game-server match ([`host::BattleHost`]), people taking soldiers
//!   from the bots, a rotation of fields.
//! - [`serve`]: serving it over WebTransport with the query responder, as a dedicated server
//!   (`crusader-server`) or from the game for the local network ([`serve::LocalServer`]).
//! - [`settings`]: what the dedicated server reads from its environment.
//! - [`query`]: the UDP query that finds servers on the local network and asks known servers
//!   what they are playing.
//! - [`client`]: the connection a game client keeps to a hosted battle.
//!
//! The wire format of inputs and snapshots is [`crusader_sim::wire`].

pub mod client;
pub mod host;
pub mod query;
pub mod serve;
pub mod settings;
