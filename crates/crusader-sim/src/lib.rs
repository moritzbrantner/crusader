//! The simulation of a crusader battle, independent of drawing and input: generated
//! battlefields (terrain, settlements, vegetation), two armies of soldiers moved by
//! physics-engine, Mount & Blade style directional melee, archery and crossbows, banners to
//! capture and reinforcement tickets to bleed (Battlefront's conquest), and the soldiers'
//! minds.
//!
//! The client feeds the player's [`soldier::Controls`] into [`Battle::player_controls`], calls
//! [`Battle::tick`] at [`battle::TICK`] and draws the state and [`battle::Event`]s.

pub mod ai;
pub mod army;
pub mod battle;
pub mod layout;
pub mod maps;
pub mod march;
pub mod maths;
pub mod nav;
pub mod physics;
pub mod rng;
pub mod rules;
pub mod sandbox;
pub mod siege;
pub mod soldier;
pub mod stride;
pub mod terrain;
pub mod training;
pub mod wire;

pub use battle::{Battle, BattleConfig};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Team {
    Crusaders,
    Saracens,
}

impl Team {
    pub fn enemy(self) -> Team {
        match self {
            Team::Crusaders => Team::Saracens,
            Team::Saracens => Team::Crusaders,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Team::Crusaders => "Crusaders",
            Team::Saracens => "Saracens",
        }
    }
}
