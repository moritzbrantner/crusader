//! Hosts drawn up in ranks: shields in front, other arms behind them, archers on the wings
//! where nobody of their own stands before them.

use crate::{Fighter, KITS, Mind, Mode, Ring, Tuning};
use glam::Vec3;
use std::f32::consts::PI;

/// The arms a host brings, its foot in the proportions listed and its archers apart.
pub struct Host {
    pub name: &'static str,
    foot: &'static [&'static str],
    archers: &'static str,
}

pub const HOSTS: [Host; 2] = [
    Host {
        name: "Crusaders",
        foot: &[
            "Sword and shield",
            "Spear and shield",
            "Sword and shield",
            "Great sword",
            "Spear and shield",
            "Mace and shield",
            "Sword and shield",
            "Spear",
        ],
        archers: "Crossbow",
    },
    Host {
        name: "Saracens",
        foot: &[
            "Sword and shield",
            "Spear and shield",
            "Sabre",
            "Sword and shield",
            "Long axe",
            "Spear and shield",
            "Axe and shield",
            "Glaive",
        ],
        archers: "Bow",
    },
];

pub fn kit_named(name: &str) -> usize {
    KITS.iter().position(|k| k.name == name).unwrap_or(0)
}

impl Host {
    /// Indices into [`KITS`] for `n` men, a share of them archers.
    pub fn arms(&self, n: usize, archers: f32) -> Vec<usize> {
        let shoot = (n as f32 * archers.clamp(0.0, 1.0)).round() as usize;
        (0..n)
            .map(|k| {
                if k < shoot {
                    kit_named(self.archers)
                } else {
                    kit_named(self.foot[(k - shoot) % self.foot.len()])
                }
            })
            .collect()
    }
}

/// How far each front rank stands from the middle, and half the field's width, for armies of
/// these sizes.
pub fn field(largest: usize, archers: bool) -> (f32, f32) {
    let start = if archers {
        15.0
    } else {
        5.0 + largest as f32 * 0.1
    };
    (start, start + 9.0 + (largest as f32).sqrt() * 2.0)
}

/// Draws up one side. The man at index 0 stands in the middle of his rank.
pub fn muster(kits: &[usize], team: usize, start: f32, skill: f32, seed: u32) -> Vec<Fighter> {
    let n = kits.len();
    let rank = |k: usize| {
        let kit = &KITS[kits[k]];
        if kit.shoots.is_some() {
            2
        } else {
            usize::from(kit.shield.is_none())
        }
    };
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&k| (rank(k), k));
    let foot = order.iter().filter(|&&k| rank(k) < 2).count();
    let wide = ((foot as f32 * 2.4).sqrt().ceil() as usize).clamp(1, 16);
    let mut place = vec![Vec3::ZERO; n];
    for (s, &k) in order.iter().enumerate() {
        // Out from the middle, left and right by turns.
        let turns = |s: usize| {
            if s % 2 == 1 {
                s.div_ceil(2) as f32
            } else {
                -(s as f32) / 2.0
            }
        };
        place[k] = if s < foot {
            Vec3::new(turns(s % wide) * 1.5, 0.0, start + (s / wide) as f32 * 1.8)
        } else {
            // Two deep, stepping out from the end of the front rank.
            let a = s - foot;
            let side = if a % 2 == 0 { 1.0 } else { -1.0 };
            let (file, deep) = (a / 4, a / 2 % 2);
            let out = wide as f32 * 0.75 + 1.6 + file as f32 * 1.6 + deep as f32 * 0.8;
            Vec3::new(side * out, 0.0, start + 0.5 + deep as f32 * 1.5)
        };
    }
    let (sign, yaw) = if team == 0 { (1.0, 0.0) } else { (-1.0, PI) };
    (0..n)
        .map(|k| {
            let at = place[k] * Vec3::new(1.0, 1.0, sign);
            let mind = Mind::new(Mode::Spars, skill, seed * 977 + (team * 101 + k) as u32 + 3);
            Fighter::new(KITS[kits[k]], team, at, yaw, mind)
        })
        .collect()
}

/// Two armies facing each other, fighting until one is gone.
pub fn battle(arms: [&[usize]; 2], skill: [f32; 2], seed: u32) -> Ring {
    let archers = arms
        .iter()
        .any(|a| a.iter().any(|&k| KITS[k].shoots.is_some()));
    let (start, half) = field(arms[0].len().max(arms[1].len()), archers);
    let mut men = muster(arms[0], 0, start, skill[0], seed);
    men.extend(muster(arms[1], 1, start, skill[1], seed + 31));
    let mut ring = Ring::new(men, Tuning::default());
    ring.revive = None;
    ring.half = half;
    ring
}
