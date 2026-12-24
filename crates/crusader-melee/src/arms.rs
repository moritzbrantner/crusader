//! What the fighters hold.

use crate::solid::Across;
use crate::strokes::Way;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    /// The right hand alone; a shield may fill the left.
    One,
    /// Both hands together behind the head or guard.
    Two,
    /// Levelled at the foe, the left hand leading when it is free.
    Pole,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kit {
    pub name: &'static str,
    pub grip: Grip,
    /// From the hand to the point, metres.
    pub blade: f32,
    /// What sticks out behind the hand and still stops a blow, metres.
    pub butt: f32,
    /// Its crossguard or head, as modelled in art/figures/dress.py.
    pub across: Across,
    /// Where the edge or head begins, as a fraction of `blade`: closer in is only haft.
    pub edge_from: f32,
    /// Heft: slower to wind up, hits and pushes harder.
    pub weight: f32,
    /// Fastest swing, radians a second.
    pub swing: f32,
    /// How quickly the blade is brought to a new line, radians a second.
    pub ready: f32,
    pub cut: f32,
    pub thrust: f32,
    /// How much harder than a sword it is on a shield.
    pub splits: f32,
    /// How much longer than a sword's its blows leave a man reeling.
    pub stuns: f32,
    /// How it goes through a slash.
    pub way: Way,
    /// Radius of the shield, if any.
    pub shield: Option<f32>,
    /// Laid under the arm at a gallop.
    pub lance: bool,
    /// What it shoots. The rest of the kit is then the blade drawn when the foe is close.
    pub shoots: Option<Bow>,
}

/// A bow or crossbow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bow {
    pub crossbow: bool,
    /// Seconds to a full draw, or to level and steady a crossbow.
    pub draw: f32,
    /// Seconds to nock the next arrow, or to span and load.
    pub reload: f32,
    /// Launch speed at full draw, metres a second.
    pub speed: f32,
    pub damage: f32,
    /// Standard deviation of the aim, radians.
    pub spread: f32,
    pub ammo: u32,
}

impl Kit {
    /// Nothing but a point: however it is held, it stabs.
    pub fn only_stabs(&self) -> bool {
        self.lance || self.grip == Grip::Pole
    }

    pub fn two_handed(&self) -> bool {
        self.shield.is_none() && self.grip != Grip::One
    }
}

const SWORD: Kit = Kit {
    name: "Sword",
    grip: Grip::One,
    blade: 0.86,
    butt: 0.0,
    across: Across::guard(0.066, 0.095),
    edge_from: 0.12,
    weight: 1.0,
    swing: 10.6,
    ready: 11.0,
    cut: 34.0,
    thrust: 32.0,
    splits: 1.0,
    stuns: 1.0,
    way: Way::SWORD,
    shield: None,
    lance: false,
    shoots: None,
};
const MACE: Kit = Kit {
    name: "Mace",
    way: Way::AXE,
    blade: 0.7,
    across: Across::head(0.64, 0.045, 0.045, 0.0),
    edge_from: 0.6,
    weight: 1.15,
    swing: 11.0,
    ready: 10.4,
    cut: 47.0,
    thrust: 10.0,
    splits: 1.4,
    stuns: 1.8,
    ..SWORD
};
const SHIELD: Option<f32> = Some(0.33);

pub const KITS: [Kit; 16] = [
    SWORD,
    Kit {
        name: "Sword and shield",
        blade: 0.82,
        weight: 0.95,
        swing: 10.0,
        ready: 10.0,
        cut: 30.0,
        thrust: 27.0,
        shield: SHIELD,
        ..SWORD
    },
    Kit {
        name: "Great sword",
        way: Way::GREAT_SWORD,
        grip: Grip::Two,
        blade: 1.12,
        across: Across::guard(0.066, 0.125),
        butt: 0.22,
        edge_from: 0.15,
        weight: 1.6,
        swing: 8.8,
        ready: 8.0,
        cut: 48.0,
        thrust: 40.0,
        splits: 1.3,
        ..SWORD
    },
    Kit {
        name: "Long axe",
        way: Way::GREAT_AXE,
        grip: Grip::Two,
        blade: 0.92,
        across: Across::head(0.83, 0.15, 0.02, 0.115),
        butt: 0.22,
        edge_from: 0.66,
        weight: 1.55,
        swing: 9.3,
        ready: 8.2,
        cut: 66.0,
        thrust: 16.0,
        splits: 1.9,
        ..SWORD
    },
    Kit {
        name: "Spear",
        grip: Grip::Pole,
        blade: 1.55,
        across: Across::NONE,
        butt: 0.5,
        edge_from: 0.8,
        weight: 1.35,
        swing: 7.4,
        ready: 7.0,
        cut: 16.0,
        thrust: 29.0,
        splits: 0.9,
        ..SWORD
    },
    Kit {
        name: "Dagger",
        way: Way::DAGGER,
        blade: 0.4,
        across: Across::guard(0.055, 0.042),
        edge_from: 0.1,
        weight: 0.45,
        swing: 13.0,
        ready: 14.0,
        cut: 15.0,
        thrust: 17.5,
        splits: 0.5,
        stuns: 0.8,
        ..SWORD
    },
    Kit {
        name: "Sabre",
        way: Way::SABRE,
        blade: 0.84,
        across: Across::guard(0.064, 0.062),
        weight: 0.88,
        swing: 11.6,
        ready: 11.8,
        cut: 35.0,
        thrust: 20.0,
        ..SWORD
    },
    MACE,
    Kit {
        name: "Mace and shield",
        cut: 48.0,
        swing: 10.2,
        ready: 9.6,
        shield: SHIELD,
        ..MACE
    },
    Kit {
        name: "Axe and shield",
        way: Way::AXE,
        blade: 0.7,
        across: Across::head(0.61, 0.15, 0.02, 0.115),
        edge_from: 0.58,
        weight: 1.15,
        swing: 10.2,
        ready: 9.6,
        cut: 50.0,
        thrust: 10.0,
        splits: 1.7,
        shield: SHIELD,
        ..SWORD
    },
    Kit {
        name: "Spear and shield",
        grip: Grip::Pole,
        blade: 1.25,
        across: Across::NONE,
        butt: 0.5,
        edge_from: 0.76,
        weight: 1.3,
        swing: 7.2,
        ready: 6.6,
        cut: 10.0,
        thrust: 18.0,
        splits: 0.8,
        shield: SHIELD,
        ..SWORD
    },
    Kit {
        name: "Glaive",
        way: Way::GLAIVE,
        grip: Grip::Two,
        blade: 1.35,
        across: Across::NONE,
        butt: 0.3,
        edge_from: 0.66,
        weight: 1.75,
        swing: 8.2,
        ready: 7.2,
        cut: 47.0,
        thrust: 32.0,
        splits: 1.3,
        ..SWORD
    },
    Kit {
        name: "Quarterstaff",
        way: Way::STAFF,
        grip: Grip::Two,
        blade: 1.15,
        across: Across::NONE,
        butt: 0.35,
        edge_from: 0.45,
        weight: 0.95,
        swing: 10.8,
        ready: 10.5,
        cut: 25.0,
        thrust: 20.0,
        splits: 0.8,
        stuns: 1.5,
        ..SWORD
    },
    Kit {
        name: "Bow",
        way: Way::DAGGER,
        blade: 0.4,
        across: Across::guard(0.055, 0.042),
        edge_from: 0.1,
        weight: 0.5,
        swing: 12.5,
        ready: 13.0,
        cut: 16.0,
        thrust: 18.0,
        splits: 0.5,
        shoots: Some(Bow {
            crossbow: false,
            draw: 0.85,
            reload: 0.95,
            speed: 48.0,
            damage: 26.0,
            spread: 0.016,
            ammo: 24,
        }),
        ..SWORD
    },
    Kit {
        name: "Crossbow",
        blade: 0.72,
        across: Across::guard(0.062, 0.06),
        cut: 29.0,
        thrust: 14.0,
        shoots: Some(Bow {
            crossbow: true,
            draw: 0.3,
            reload: 3.9,
            speed: 66.0,
            damage: 50.0,
            spread: 0.009,
            ammo: 12,
        }),
        ..SWORD
    },
    // A rider's. Out of the saddle he draws a sword instead.
    Kit {
        name: "Lance",
        grip: Grip::Pole,
        blade: 2.6,
        across: Across::NONE,
        butt: 0.55,
        edge_from: 0.88,
        weight: 1.6,
        swing: 5.5,
        ready: 5.5,
        cut: 8.0,
        thrust: 27.0,
        splits: 0.8,
        shield: SHIELD,
        lance: true,
        ..SWORD
    },
];
