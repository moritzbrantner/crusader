//! Every soldier of a battle, as entities of a `bevy_ecs` world.
//!
//! A soldier's state is split into components by who reads it together, so the tick's systems
//! query only what they need, and names, looks and kill counts stay out of their way.
//!
//! **Stable ids.** Both armies are enlisted once, when the battle is made; the fallen keep their
//! entity and come back in a later wave. A soldier's id is its place in that enlistment
//! (0, 1, 2 ..). It is the same on every machine and never passes to another soldier. Events,
//! missiles, brains and the wire all name soldiers by it.
//!
//! **Order.** The world is private to this module, and every walk over it follows the list of
//! entities by id, whatever order the ECS stores them in. So a system that touches other
//! soldiers, draws random numbers or raises events does so in ascending id on every run.

use std::iter::Flatten;

use bevy_ecs::component::Component;
use bevy_ecs::entity::{Entity, EntitySetIterator, UniqueEntityVec, unique_slice};
use bevy_ecs::query::{QueryData, QueryManyUniqueIter, QueryState};
use bevy_ecs::world::World;
use glam::Vec3;

use crate::Team;
use crate::ai::Brain;
use crate::soldier::{Action, Class, Controls, Mount, Side, Wield};
use crate::stride::Stride;

/// Who a soldier is: what others ask of it before anything else.
#[derive(Component, Clone, Copy, Debug)]
pub struct Role {
    pub id: u32,
    pub team: Team,
    pub class: Class,
    pub is_player: bool,
    /// A training dummy: no brain, it stands and holds whatever action it is given.
    pub dummy: bool,
}

/// Where a soldier is and how it moves.
#[derive(Component, Clone, Copy, Debug)]
pub struct Motion {
    /// Feet position.
    pub pos: Vec3,
    pub prev_pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub prev_yaw: f32,
    pub pitch: f32,
    pub grounded: bool,
    /// Ticks in a row that something the physics calls no ground has kept him from falling.
    pub held: u8,
    /// Gait phase in cycles, advanced by distance walked.
    pub gait: f32,
}

#[derive(Component, Clone, Copy, Debug)]
pub struct Vitals {
    pub alive: bool,
    pub health: f32,
    /// What is left of the shield; it splinters at zero.
    pub shield_hp: f32,
    /// Seconds since this soldier last took damage (for the client's flinch).
    pub hurt_t: f32,
    /// Seconds since spawning.
    pub age: f32,
    /// When a dead soldier may come back (battle time).
    pub respawn_at: f32,
}

/// What a soldier does with its weapons.
#[derive(Component, Clone, Copy, Debug)]
pub struct Hands {
    pub action: Action,
    pub wield: Wield,
    /// His breath, 0..1: blows and guards cost some, and it comes back while he spends none.
    pub breath: f32,
    /// Seconds since he last spent any.
    pub(crate) rested: f32,
    /// Seconds left in which he answers a parry with a quick blow.
    pub riposte: f32,
    /// Seconds for which his shield, driven aside by a blow, still follows slowly, and where it is.
    pub driven: f32,
    pub(crate) board: Side,
    /// The blade's world pose at the end of the previous tick.
    pub(crate) prev_blade: Option<(Vec3, Vec3)>,
}

impl Hands {
    /// Under this he is out of breath: slow, and his guard about to break.
    pub const TIRED: f32 = 0.15;

    pub(crate) fn fresh(wield: Wield) -> Self {
        Self {
            action: Action::Idle,
            wield,
            breath: 1.0,
            rested: 1.0,
            riposte: 0.0,
            driven: 0.0,
            board: Side::ABOVE,
            prev_blade: None,
        }
    }

    pub(crate) fn spend(&mut self, breath: f32) {
        self.breath = (self.breath - breath).max(0.0);
        self.rested = 0.0;
    }

    pub(crate) fn breathe(&mut self, dt: f32) {
        self.rested += dt;
        self.riposte = (self.riposte - dt).max(0.0);
        self.driven = (self.driven - dt).max(0.0);
        if self.rested > 0.55 {
            // Behind a raised guard it comes back slowly.
            let rate = match self.action {
                Action::Block { .. } => 0.09,
                _ => 0.26,
            };
            self.breath = (self.breath + rate * dt).min(1.0);
        }
    }
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Quiver {
    pub ammo: u32,
    pub loaded: bool,
}

/// The horse a mounted soldier rides, while it has one.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Saddle {
    pub mount: Option<Mount>,
}

/// Whether a person drives the soldier over the network: then its controls come from here, and
/// it deploys when the person asks ([`crate::Battle::spawn_as`]), not with the waves.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Seat {
    pub human: bool,
    pub controls: Controls,
}

/// Battle statistics.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Record {
    pub kills: u32,
    pub deaths: u32,
    pub captures: u16,
}

/// What only the client and the kill feed ask for.
#[derive(Component, Clone, Debug)]
pub struct Persona {
    pub name: String,
    /// Variation for looks (beard, colours).
    pub look: u32,
}

/// The components of a whole soldier, to read. See [`Soldier`].
#[derive(QueryData)]
#[query_data(derive(Clone, Copy, Debug))]
pub struct Read {
    pub role: &'static Role,
    pub motion: &'static Motion,
    pub vitals: &'static Vitals,
    pub hands: &'static Hands,
    pub quiver: &'static Quiver,
    pub saddle: &'static Saddle,
    /// The latest controls applied.
    pub controls: &'static Controls,
    pub seat: &'static Seat,
    pub record: &'static Record,
    pub persona: &'static Persona,
    pub brain: &'static Brain,
}

/// The components of a whole soldier, to change. See [`SoldierMut`].
#[derive(QueryData)]
#[query_data(mutable, derive(Debug))]
pub struct Write {
    pub role: &'static mut Role,
    pub motion: &'static mut Motion,
    pub vitals: &'static mut Vitals,
    pub hands: &'static mut Hands,
    pub quiver: &'static mut Quiver,
    pub saddle: &'static mut Saddle,
    pub controls: &'static mut Controls,
    pub seat: &'static mut Seat,
    pub record: &'static mut Record,
    pub persona: &'static mut Persona,
    pub brain: &'static mut Brain,
}

/// A soldier borrowed from the army.
pub type Soldier<'a> = ReadItem<'a, 'a>;
/// A soldier borrowed from the army for changing it.
pub type SoldierMut<'a> = WriteItem<'a, 'a>;

/// What a fight is made of. See [`Fighter`].
#[derive(QueryData)]
#[query_data(derive(Clone, Copy, Debug))]
pub struct Fight {
    pub role: &'static Role,
    pub motion: &'static Motion,
    pub vitals: &'static Vitals,
    pub hands: &'static Hands,
    pub saddle: &'static Saddle,
}

/// A soldier as its enemies meet it.
pub type Fighter<'a> = FightItem<'a, 'a>;

impl<'a> Soldier<'a> {
    pub fn fighter(self) -> Fighter<'a> {
        Fighter {
            role: self.role,
            motion: self.motion,
            vitals: self.vitals,
            hands: self.hands,
            saddle: self.saddle,
        }
    }
}

/// Where everyone stands.
#[derive(QueryData)]
#[query_data(derive(Clone, Copy, Debug))]
pub(crate) struct Stand {
    pub role: &'static Role,
    pub motion: &'static Motion,
    pub vitals: &'static Vitals,
}

/// What a decision changes.
#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct Mind {
    pub brain: &'static mut Brain,
    pub controls: &'static mut Controls,
}

/// What working the weapons takes.
#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct Arms {
    pub role: &'static Role,
    pub motion: &'static Motion,
    pub vitals: &'static Vitals,
    pub controls: &'static Controls,
    pub hands: &'static mut Hands,
    pub quiver: &'static mut Quiver,
}

/// What walking and riding take.
#[derive(QueryData)]
#[query_data(mutable)]
pub(crate) struct March {
    pub role: &'static Role,
    pub controls: &'static Controls,
    pub hands: &'static Hands,
    pub motion: &'static mut Motion,
    pub vitals: &'static mut Vitals,
    pub saddle: &'static mut Saddle,
    pub stride: &'static mut Stride,
}

pub struct Army {
    world: World,
    /// Every soldier's entity, by id.
    ids: UniqueEntityVec,
    read: QueryState<Read>,
    write: QueryState<Write>,
    // The tick's systems, each with only the components it works on: fetching a whole soldier
    // costs several times as much, hundreds of times a tick.
    fight: QueryState<Fight>,
    stand: QueryState<Stand>,
    aims: QueryState<(&'static Vitals, &'static Brain)>,
    mind: QueryState<Mind>,
    arms: QueryState<Arms>,
    march: QueryState<March>,
}

/// A soldier as it is enlisted: its id is its place in the list.
pub(crate) struct Recruit {
    pub team: Team,
    pub class: Class,
    pub persona: Persona,
    pub brain: Brain,
}

impl Army {
    pub(crate) fn enlist(recruits: Vec<Recruit>) -> Self {
        let mut world = World::new();
        let ids = world
            .spawn_batch(recruits.into_iter().zip(0..).map(|(r, id)| {
                (
                    Role {
                        id,
                        team: r.team,
                        class: r.class,
                        is_player: false,
                        dummy: false,
                    },
                    Motion {
                        pos: Vec3::ZERO,
                        prev_pos: Vec3::ZERO,
                        vel: Vec3::ZERO,
                        yaw: 0.0,
                        prev_yaw: 0.0,
                        pitch: 0.0,
                        grounded: true,
                        held: 0,
                        gait: 0.0,
                    },
                    Vitals {
                        alive: false,
                        health: 100.0,
                        shield_hp: 0.0,
                        hurt_t: 10.0,
                        age: 0.0,
                        respawn_at: 0.0,
                    },
                    Hands::fresh(Wield::Melee),
                    Quiver::default(),
                    Saddle::default(),
                    Stride::default(),
                    Controls::default(),
                    Seat::default(),
                    Record::default(),
                    r.persona,
                    r.brain,
                )
            }))
            .collect_set();
        Self {
            read: world.query(),
            write: world.query(),
            fight: world.query(),
            stand: world.query(),
            aims: world.query(),
            mind: world.query(),
            arms: world.query(),
            march: world.query(),
            world,
            ids,
        }
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// Soldier `id`, if there is one.
    pub fn get(&self, id: usize) -> Option<Soldier<'_>> {
        (id < self.ids.len()).then(|| self.at(id))
    }

    /// Soldier `id`, who must exist.
    pub fn at(&self, id: usize) -> Soldier<'_> {
        self.read
            .get_manual(&self.world, self.ids[id])
            .expect("a soldier of this battle")
    }

    /// Soldier `id`, who must exist, for changing it.
    pub fn at_mut(&mut self, id: usize) -> SoldierMut<'_> {
        self.write
            .get_mut(&mut self.world, self.ids[id])
            .expect("a soldier of this battle")
    }

    /// Every soldier, by ascending id.
    pub fn iter(&self) -> Iter<'_> {
        self.read
            .iter_many_unique_manual(&self.world, self.ids.as_slice())
            .flatten()
    }

    /// Every soldier, by ascending id.
    pub fn iter_mut(&mut self) -> IterMut<'_> {
        self.write
            .iter_many_unique_mut(&mut self.world, self.ids.as_slice())
            .flatten()
    }

    /// Soldier `id`, who must exist, as its enemies meet it.
    pub fn fighter(&self, id: usize) -> Fighter<'_> {
        self.fight
            .get_manual(&self.world, self.ids[id])
            .expect("a soldier of this battle")
    }

    /// Where everyone stands, by ascending id.
    pub(crate) fn stands(&self) -> ById<'_, Stand> {
        self.stand
            .iter_many_unique_manual(&self.world, self.ids.as_slice())
            .flatten()
    }

    /// Whom each living soldier with a target is after.
    pub(crate) fn targets(&self) -> impl Iterator<Item = usize> {
        self.aims
            .iter_many_unique_manual(&self.world, self.ids.as_slice())
            .flatten()
            .filter_map(|(vitals, brain)| brain.target.filter(|_| vitals.alive))
    }

    pub(crate) fn mind(&mut self, id: usize) -> MindItem<'_, '_> {
        self.mind
            .get_mut(&mut self.world, self.ids[id])
            .expect("a soldier of this battle")
    }

    pub(crate) fn arms(&mut self, id: usize) -> ArmsItem<'_, '_> {
        self.arms
            .get_mut(&mut self.world, self.ids[id])
            .expect("a soldier of this battle")
    }

    /// Everyone's feet, by ascending id.
    pub(crate) fn marchers(&mut self) -> ById<'_, March> {
        self.march
            .iter_many_unique_mut(&mut self.world, self.ids.as_slice())
            .flatten()
    }
}

// Flattened: an id's entity could be missing as far as the ECS knows, though here none ever is.
type ById<'a, Q> = Flatten<QueryManyUniqueIter<'a, 'a, Q, (), unique_slice::Iter<'a, Entity>>>;
pub type Iter<'a> = ById<'a, Read>;
pub type IterMut<'a> = ById<'a, Write>;

impl<'a> IntoIterator for &'a Army {
    type Item = Soldier<'a>;
    type IntoIter = Iter<'a>;

    fn into_iter(self) -> Iter<'a> {
        self.iter()
    }
}

impl<'a> IntoIterator for &'a mut Army {
    type Item = SoldierMut<'a>;
    type IntoIter = IterMut<'a>;

    fn into_iter(self) -> IterMut<'a> {
        self.iter_mut()
    }
}
