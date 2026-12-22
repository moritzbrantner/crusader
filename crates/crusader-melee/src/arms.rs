//! What the fighters hold.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kit {
    pub name: &'static str,
    /// From the hand to the point, metres.
    pub blade: f32,
    /// Where the edge or head begins, as a fraction of `blade`: closer in is only haft.
    pub edge_from: f32,
    /// Heft: hits and pushes harder.
    pub weight: f32,
    /// Fastest swing, radians a second.
    pub swing: f32,
    /// How quickly the blade is brought to a new line, radians a second.
    pub ready: f32,
    pub cut: f32,
    pub thrust: f32,
    pub two_handed: bool,
    /// How much harder than a sword it is on a shield.
    pub splits: f32,
    /// Radius of the shield, if any.
    pub shield: Option<f32>,
}

const SWORD: Kit = Kit {
    name: "Sword",
    blade: 0.86,
    edge_from: 0.12,
    weight: 1.0,
    swing: 10.6,
    ready: 11.0,
    cut: 34.0,
    thrust: 32.0,
    two_handed: false,
    splits: 1.0,
    shield: None,
};

pub const KITS: [Kit; 5] = [
    SWORD,
    Kit {
        name: "Sword and shield",
        blade: 0.82,
        weight: 0.95,
        swing: 10.0,
        ready: 10.0,
        cut: 30.0,
        thrust: 27.0,
        shield: Some(0.33),
        ..SWORD
    },
    Kit {
        name: "Great sword",
        blade: 1.12,
        edge_from: 0.15,
        weight: 1.6,
        swing: 8.8,
        ready: 8.0,
        cut: 48.0,
        thrust: 40.0,
        two_handed: true,
        splits: 1.3,
        shield: None,
    },
    Kit {
        name: "Axe",
        blade: 0.92,
        edge_from: 0.66,
        weight: 1.55,
        swing: 9.3,
        ready: 8.2,
        cut: 60.0,
        thrust: 16.0,
        two_handed: true,
        splits: 1.9,
        shield: None,
    },
    Kit {
        name: "Spear",
        blade: 1.55,
        edge_from: 0.8,
        weight: 1.35,
        swing: 7.4,
        ready: 7.0,
        cut: 16.0,
        thrust: 33.0,
        two_handed: true,
        splits: 0.9,
        shield: None,
    },
];
