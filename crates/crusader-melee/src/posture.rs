//! How a fighter stands: from what he does to where his body is, what he holds, and what of him
//! a blade can bite.

use crate::arms::Grip;
use crate::body::{self, Intent, Play};
use crate::fighter::{LIES, RISES};
use crate::solid::Board;
use crate::strokes::{ELBOW, LONG_LUNGE, LUNGE, STAB};
use crate::{Act, Fighter, Horse, Zone, puppet, rig, rotate_toward, smooth};
use glam::Vec3;

impl Fighter {
    /// With the bow in hand the body is posed as an archer's.
    fn pose_bow(&mut self, dt: f32) {
        use puppet::{Cue, Hold, Show};
        let Some(bow) = self.kit.shoots else { return };
        let cue = Cue {
            pos: self.pos,
            vel: self.vel,
            yaw: self.yaw,
            pitch: self.pitch,
            grounded: true,
            hold: Hold::One,
            length: self.kit.blade,
            butt: self.kit.butt,
            across: self.kit.across,
            shield: None,
            ranged: Some(bow.crossbow),
            loaded: self.loaded,
            mount: self.steed().map(|h| (h.heading, h.speed, h.gait)),
            drill: None,
            show: match self.act {
                Act::Draw { .. } => Show::Aim { draw: self.drawn() },
                Act::Load { t, dur } => Show::Reload { u: t / dur },
                Act::Stagger { t, dur } => Show::Stagger { u: t / dur },
                Act::Kick { t, .. } => Show::Kick { u: t / 0.52 },
                Act::Dead { t, fall } => Show::Dead { t, fall },
                _ => Show::Idle,
            },
        };
        // The same body all along: only who moves its arms changes.
        std::mem::swap(&mut self.body, &mut self.puppet.body);
        self.bow_held = self.puppet.stand(&cue, dt);
        std::mem::swap(&mut self.body, &mut self.puppet.body);
    }

    /// The bow in hand, for drawing it.
    pub fn bow(&self) -> Option<rig::HeldBow> {
        self.bow_held.bow.filter(|_| self.bow_out)
    }

    fn seat(&self) -> Option<body::Seat> {
        self.steed()
            .map(|h| rig::seat(puppet::SADDLE, h.heading, h.speed, h.gait))
    }

    pub(crate) fn pose(&mut self, dt: f32) {
        let thrown = matches!(self.act, Act::Thrown { .. });
        if self.bow_out && !thrown {
            self.pose_bow(dt);
            return;
        }
        if thrown {
            // Up again he will stand at ease.
            (self.hand, self.blade) = self.rest_pose();
        }
        if !self.rides() && !thrown {
            let j = &self.body.joints;
            let at = if self.kit.two_handed() {
                (j.shoulder[0] + j.shoulder[1]) * 0.5
            } else {
                j.shoulder[0]
            };
            let local = self.turn().inverse() * (at - self.base());
            let mid = self.socket() - self.reel;
            let off = ((local - mid) * 0.5).clamp_length_max(0.12);
            self.reel += (off - self.reel) * (1.0 - (-20.0 * dt).exp());
        }
        let hold = self.hand;
        let mut slide = None;
        let free = self.kit.shield.is_none() && !self.kit.two_handed();
        let left = if self.kit.shield.is_some() {
            self.shield
        } else if self.kit.two_handed() {
            let gap = match self.kit.grip {
                Grip::Pole => -0.5,
                // As far down the haft as there is haft to hold.
                _ => (self.kit.butt * 0.75).clamp(0.2, 0.24),
            };
            // The leading hand lets the shaft run through it, the other is held by the pommel.
            slide = Some(if gap < 0.0 {
                (0.36, 0.3)
            } else {
                ((self.kit.butt - gap - 0.04).max(0.0), gap - 0.12)
            });
            hold - self.blade * gap
        } else {
            // The reins, or before his ribs.
            if self.rides() {
                Vec3::new(-0.06, 1.12, -0.3)
            } else {
                Vec3::new(-0.24, 1.14, -0.24)
            }
        };
        let mut lean = (0.0, 0.0);
        let mut sink = 0.0;
        let mut shift = 0.0;
        let mut kick = 0.0;
        let mut ready = 0.45;
        let mut play = Play::Stand;
        let mut firm = 1.0;
        let blow = |thrust: bool, stage: f32| Play::Blow {
            stroke: if thrust { STAB + self.stab } else { self.kind },
            stage,
        };
        // The elbow of a slash, while he makes it.
        let elbow = match self.act {
            Act::Wind { thrust: false, .. } => Some((self.fist(0.0).1, ELBOW)),
            Act::Wind { thrust: true, .. } => Some((self.thrust(0.0).2, ELBOW)),
            Act::Cut(c) if c.thrust => Some((self.thrust(c.swept).2, ELBOW)),
            Act::Cut(c) => Some((
                self.fist(self.kit.way.stage(c.swept - c.front, c.front)).1,
                ELBOW,
            )),
            _ => None,
        };
        match self.act {
            Act::Wind { thrust, .. } => play = blow(thrust, 1.0),
            Act::Cut(c) => {
                let stage = if c.thrust {
                    shift = LONG_LUNGE * smooth(c.swept);
                    1.0 + c.swept + ((c.t - 0.16) * 6.0).clamp(0.0, 1.0)
                } else if c.swept < c.front {
                    1.0 + c.swept / c.front
                } else {
                    firm = 1.0 - 0.75 * smooth((c.swept - c.front) / 0.5);
                    2.0 + (c.swept - c.front) / self.kit.way.through
                };
                if !c.thrust {
                    shift = LUNGE * smooth(stage - 1.0);
                }
                play = blow(c.thrust, stage);
            }
            Act::Recover { t, dur, .. } => {
                // The body comes back slower than the hands are free.
                if let Some(thrust) = self.struck_out {
                    play = blow(thrust, 3.0 + 0.6 * (t / dur).min(1.0));
                }
            }
            Act::Guard { .. } => ready = 0.9,
            Act::Stagger { t, dur } => {
                lean = (0.0, -0.28 * (1.0 - t / dur));
                sink = 0.04;
            }
            Act::Kick { t, .. } => {
                kick = (t / 0.52).min(1.0);
                lean = (0.0, -0.2);
            }
            Act::Couch { .. } => lean = (0.04, 0.24),
            _ => {}
        }
        let lying = matches!(self.act, Act::Thrown { t } if t < LIES);
        let rising = match self.act {
            Act::Thrown { t } => Some(((t - LIES) / RISES).clamp(0.0, 1.0)),
            _ => None,
        };
        let fallen = !self.alive() || lying;
        // Hands with nothing to do swing with the stride.
        let easy = if matches!(self.act, Act::Ready) {
            1.0
        } else {
            0.0
        };
        let sway = if free {
            [0.6 * easy, 0.0]
        } else if self.kit.shield.is_some() {
            [0.55 * easy, 0.5]
        } else {
            [0.45 * easy; 2]
        };
        // The edge leads the cut and otherwise looks at the foe.
        let lead = match self.act {
            Act::Cut(c) if !c.thrust => c.axis.cross(self.blade),
            Act::Wind { thrust: false, .. } => self
                .blade
                .cross(self.tilt() * Vec3::NEG_Z)
                .cross(self.blade),
            _ => Vec3::new(0.0, -0.35, -1.0),
        };
        let lead = (lead - self.blade * lead.dot(self.blade)).normalize_or(self.edge);
        self.edge = rotate_toward(self.edge, lead, 22.0 * dt);
        let off = if self.kit.shield.is_some() {
            Some(Board::thumb(self.facing()))
        } else if self.kit.two_handed() {
            Some(self.blade)
        } else {
            self.rides().then(|| Vec3::new(0.5, 0.6, -0.3).normalize())
        };
        let up = self.base() - self.pos;
        let intent = Intent {
            pos: self.pos,
            vel: self.vel,
            yaw: self.yaw,
            pitch: self.pitch,
            hands: [hold + up, left + up],
            holds: [Some(self.blade), off],
            edge: Some(self.edge),
            elbow,
            plan: None,
            stopped: false,
            soft: false,
            slide,
            firm,
            length: self.kit.blade,
            butt: self.kit.butt,
            across: self.kit.across,
            board: self.board().map(|b| (b, self.facing())),
            twist: 0.0,
            sink,
            lean,
            kick,
            shift,
            fallen,
            ground: 0.0,
            air: None,
            sway,
            loose: [
                false,
                free && !self.rides() && !matches!(self.act, Act::Guard { .. }),
            ],
            play,
            ready,
            rising,
            seat: self.seat(),
        };
        self.body.update(&intent, dt);
        self.posed = true;
        if thrown {
            // The weapon stays in his fist and out of the ground, and he where he fell.
            let (j, f) = (&self.body.joints, &self.body.frames);
            let mut blade = f.grip[0];
            let room = 0.03 - j.hand[0].y;
            blade.y = blade.y.max(room / self.kit.blade);
            let back = self.turn().inverse();
            self.blade = (back * blade).normalize_or(Vec3::NEG_Z);
            self.hand = back * (j.hand[0] - self.pos);
            self.shield = back * (j.hand[1] - self.pos);
            if lying {
                self.pos = j.pelvis.with_y(0.0);
                self.vel = Vec3::ZERO;
            }
        }
        if !fallen {
            self.body.held = self.held();
        }
    }

    /// Lets his clothes follow him, `dt` since the last time. Only drawing needs it.
    pub fn dress(&mut self, dt: f32) {
        self.cloth.update(&self.body, self.seat(), 0.0, dt);
    }

    /// The figure's joints, as [`rig::palette`], in the world.
    pub fn palette(&self) -> Vec<glam::Mat4> {
        let held = match self.body.dropped() {
            Some(held) => held,
            None if self.bow_out && !matches!(self.act, Act::Thrown { .. }) => self.bow_held,
            None => self.held(),
        };
        rig::palette(&self.body, &held, &self.cloth, Vec3::ZERO)
    }

    /// Blade and shield as he holds them.
    fn held(&self) -> rig::Held {
        let (j, t) = (&self.body.joints, self.turn());
        rig::Held {
            dropped: false,
            weapon: Some(if matches!(self.act, Act::Thrown { .. }) {
                (j.hand[0], t * self.blade, t * self.edge)
            } else {
                (j.hand[0], self.body.point[0], self.body.edge)
            }),
            shield: self.kit.shield.map(|_| match self.act {
                // Strapped to the arm of a man who lies or rises.
                Act::Thrown { .. } => {
                    let q = self.body.frames.trunk;
                    (j.hand[1], q * Vec3::new(-0.45, 0.0, -0.9), q * Vec3::Y)
                }
                _ => self.body.board(),
            }),
            bow: None,
        }
    }

    /// Everything of him and his horse a blade can bite.
    pub fn targets(&self) -> impl Iterator<Item = (Zone, Vec3, Vec3, f32)> {
        let horse = self.steed().map(Horse::volumes);
        self.volumes().into_iter().chain(
            horse
                .into_iter()
                .flatten()
                .map(|(a, b, r)| (Zone::Horse, a, b, r)),
        )
    }

    /// (zone, from, to, radius) of his own body.
    pub fn volumes(&self) -> [(Zone, Vec3, Vec3, f32); 10] {
        let j = &self.body.joints;
        [
            (
                Zone::Head,
                j.neck + (j.head - j.neck) * 0.6,
                j.head + Vec3::Y * 0.05,
                0.115,
            ),
            (Zone::Trunk, j.pelvis, j.neck - Vec3::Y * 0.07, 0.165),
            (Zone::Arm, j.shoulder[0], j.elbow[0], 0.055),
            (Zone::Arm, j.shoulder[1], j.elbow[1], 0.055),
            (Zone::Arm, j.elbow[0], j.hand[0], 0.05),
            (Zone::Arm, j.elbow[1], j.hand[1], 0.05),
            (Zone::Leg, j.hip[0], j.knee[0], 0.085),
            (Zone::Leg, j.hip[1], j.knee[1], 0.085),
            (Zone::Leg, j.knee[0], j.foot[0], 0.07),
            (Zone::Leg, j.knee[1], j.foot[1], 0.07),
        ]
    }
}
