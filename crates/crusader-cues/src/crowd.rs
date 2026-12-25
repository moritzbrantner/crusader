//! Who stands how about whom: what everyone's arms and weapons give way to, so that no one is
//! drawn with another man's spear in him.

use crusader_melee::body::Body;
use crusader_melee::puppet::{Cue, Hold, Show};
use crusader_melee::solid::{self, Solid};
use crusader_sim::Team;
use glam::Vec3;

/// How far one man's weapon and another's body still can meet, metres.
const NEAR: f32 = 2.8;

/// From how far off nobody sees any more whether arms give way to each other, metres.
pub const BESIDE: f32 = 25.0;

struct Man {
    who: usize,
    team: Team,
    at: Vec3,
    bulk: Vec<(&'static str, Solid)>,
}

/// Everyone as he stood in the last picture.
#[derive(Default)]
pub struct Crowd {
    was: Vec<Man>,
    now: Vec<Man>,
}

impl Crowd {
    /// A new picture begins.
    pub fn turn(&mut self) {
        std::mem::swap(&mut self.was, &mut self.now);
        self.now.clear();
    }

    /// Tells `body` of those about him, before he is posed. A blow goes to the foe it is meant for,
    /// and only gives way to friends.
    pub fn beset(&self, who: usize, team: Team, c: &Cue, body: &mut Body) {
        let strikes = matches!(c.show, Show::Strike(_) | Show::Couched { .. });
        let about = self.was.iter().filter(|m| {
            m.who != who
                && m.at.distance_squared(c.pos) < NEAR * NEAR
                && !(strikes && m.team != team)
        });
        body.beset(about.flat_map(|m| m.bulk.iter().copied()));
    }

    /// Takes in how he stands now that he is posed.
    pub fn stands(&mut self, who: usize, team: Team, c: &Cue, body: &Body) {
        if matches!(c.show, Show::Dead { .. } | Show::Down { .. }) {
            return;
        }
        let length = if c.ranged.is_none() { c.length } else { 0.0 };
        let both = c.hold == Hold::Two;
        let figure = solid::figure(body, length, c.butt, c.across, both, c.shield);
        // Blades and arms cross in passing; giving way to those as well, nobody would hold still.
        let mut bulk = figure.bulk();
        bulk.retain(|(name, _)| !matches!(*name, "arm" | "weapon"));
        self.now.push(Man {
            who,
            team,
            at: c.pos,
            bulk,
        });
    }
}
