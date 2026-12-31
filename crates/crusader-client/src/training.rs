//! The tutorial: a sergeant's lessons in order on the training ground. Moving, closing with the
//! straw man, striking him from every side, kicking, blocking a sparring partner's blows and
//! beating him in a bout; then the bow (or crossbow) at range, riding at a gallop, a mounted
//! strike (the couched lance, or arrows from the saddle), and orders to a few men. Each lesson
//! watches the battle's events; the panel at the top says what is asked; N skips a lesson.

use glam::{Vec2, Vec3};
use render_engine::world::World;

use crusader_sim::battle::Event;
use crusader_sim::soldier::{Action, AttackDir, Class, GALLOP, Side, classes};
use crusader_sim::training::{Ground, keep, muster, place_dummy, rearm, wake_partner};
use crusader_sim::{Battle, Team};

use crate::ui::{Align, Font, Fonts, Ui, rgba};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lesson {
    Move,
    Approach,
    Strikes,
    Kick,
    Block,
    Spar,
    Bow,
    Ride,
    Mounted,
    Command,
    Done,
}

impl Lesson {
    pub const ORDER: [Lesson; 10] = [
        Lesson::Move,
        Lesson::Approach,
        Lesson::Strikes,
        Lesson::Kick,
        Lesson::Block,
        Lesson::Spar,
        Lesson::Bow,
        Lesson::Ride,
        Lesson::Mounted,
        Lesson::Command,
    ];

    fn next(self) -> Lesson {
        let i = Self::ORDER.iter().position(|l| *l == self);
        match i {
            Some(i) if i + 1 < Self::ORDER.len() => Self::ORDER[i + 1],
            _ => Lesson::Done,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Lesson::Move => "Find your feet",
            Lesson::Approach => "Close with the straw man",
            Lesson::Strikes => "Strike from every side",
            Lesson::Kick => "Kick",
            Lesson::Block => "Block",
            Lesson::Spar => "Spar",
            Lesson::Bow => "Shoot",
            Lesson::Ride => "Ride",
            Lesson::Mounted => "Strike from the saddle",
            Lesson::Command => "Command",
            Lesson::Done => "Training complete",
        }
    }

    fn text(self, team: Team) -> &'static str {
        match (self, team) {
            (Lesson::Move, _) => {
                "Walk with {forward} {left} {back} {right} and look with the mouse. Hold {sprint} to run, press {jump} to jump. Run a dozen paces and jump once."
            }
            (Lesson::Approach, _) => {
                "Step up to the straw man the gold marker shows, within a pace of him."
            }
            (Lesson::Strikes, _) => {
                "Hold {attack} and move the mouse to a side to draw the blow back there, any way round the circle, then release to strike. A quick click stabs. Land one from the left, the right and above, and a stab. Stand close."
            }
            (Lesson::Kick, _) => {
                "A kick breaks a turtling enemy's guard and staggers him. Press {kick} close to the straw man."
            }
            (Lesson::Block, _) => {
                "Your sparring partner attacks. Hold {guard} to block and move the mouse to where the red marker is: a shield covers a wide side, a weapon less. Block four blows."
            }
            (Lesson::Spar, _) => {
                "Match the red marker and raise your guard just before impact to parry. Strike back while he recovers. Defeat your partner."
            }
            (Lesson::Bow, Team::Crusaders) => {
                "A crossbow is in your hands ({switch} changes to your sidearm and back). Hold {attack} to level it, aim a little above the straw man, release to shoot; it reloads by itself. Hit him twice."
            }
            (Lesson::Bow, Team::Saracens) => {
                "A bow is in your hands ({switch} changes to your sidearm and back). Hold {attack} to draw, aim a little above the straw man, release to loose; an arm tires if you hold too long. Hit him twice."
            }
            (Lesson::Ride, _) => {
                "You are mounted. {forward} and {back} set the pace, {left} and {right} rein the horse round, {sprint} gallops; the mouse looks freely. Ride at a full gallop for a few heartbeats."
            }
            (Lesson::Mounted, Team::Crusaders) => {
                "Gallop at the straw man and hold {attack}: at speed your lance couches and strikes with all the horse's weight. Strike him."
            }
            (Lesson::Mounted, Team::Saracens) => {
                "Ride past the straw man and shoot from the saddle: hold {attack} to draw, release to loose. Hit him."
            }
            (Lesson::Command, _) => {
                "These men take your orders. Press {follow}: 'Follow me!' Then send them in with {charge}: 'Charge!' ({hold} holds them where you stand.)"
            }
            (Lesson::Done, _) => {
                "You are ready for the field. Take what you learned into a skirmish, the campaign, or a battle with others."
            }
        }
    }
}

pub const BLOCKS_NEEDED: u32 = 4;
/// Paces to run in the first lesson.
pub const RUN_PACES: f32 = 12.0;
pub const SHOTS_NEEDED: u32 = 2;
/// Seconds at a gallop in the riding lesson.
pub const GALLOP_SECONDS: f32 = 1.5;

/// The classes the lessons put the player in.
fn foot(team: Team) -> Class {
    classes(team)[0]
}

fn shooter(team: Team) -> Class {
    match team {
        Team::Crusaders => Class::Crossbowman,
        Team::Saracens => Class::Archer,
    }
}

fn rider(team: Team) -> Class {
    match team {
        Team::Crusaders => Class::Templar,
        Team::Saracens => Class::HorseArcher,
    }
}

pub struct Drill {
    pub ground: Ground,
    pub team: Team,
    pub lesson: Lesson,
    /// Paces run and whether a jump was made (first lesson).
    pub ran: f32,
    pub jumped: bool,
    /// Which of [`BLOWS`] have landed on the straw man.
    pub struck: [bool; 4],
    pub blocks: u32,
    pub shots: u32,
    pub galloped: f32,
    /// The men mustered for orders, and whether they have followed.
    pub men: Vec<usize>,
    pub followed: bool,
    /// Whether the current lesson's ground has been set up.
    set: bool,
    /// Seconds into the current lesson.
    pub t: f32,
    /// A lesson just finished, for a cue.
    pub advanced: bool,
}

impl Drill {
    pub fn new(ground: Ground, team: Team) -> Self {
        Self {
            ground,
            team,
            lesson: Lesson::Move,
            ran: 0.0,
            jumped: false,
            struck: [false; 4],
            blocks: 0,
            shots: 0,
            galloped: 0.0,
            men: Vec::new(),
            followed: false,
            set: false,
            t: 0.0,
            advanced: false,
        }
    }

    pub fn done(&self) -> bool {
        self.lesson == Lesson::Done
    }

    /// Takes in one of the battle's events.
    pub fn observe(&mut self, b: &Battle, e: &Event) {
        let p = b.player;
        let g = &self.ground;
        match (*e, self.lesson) {
            (Event::Jump { soldier }, Lesson::Move) if soldier == p => self.jumped = true,
            (
                Event::Hit {
                    attacker, victim, ..
                },
                Lesson::Strikes,
            ) if attacker == p && victim == g.dummy => {
                // A blow that lands is already recovering by the time its event is read.
                let dir = match b.soldiers.at(p).hands.action {
                    Action::Recover { dir, .. } => Some(dir),
                    a => a.attacking(),
                };
                if let Some(dir) = dir
                    && let Some(k) = BLOWS.iter().position(|(_, d)| like(*d, dir))
                {
                    self.struck[k] = true;
                }
            }
            (Event::Kick { attacker, .. }, Lesson::Kick) if attacker == p => self.finish(),
            (Event::Blocked { defender, .. }, Lesson::Block) if defender == p => {
                self.blocks += 1;
            }
            (Event::Death { victim, .. }, Lesson::Spar) if victim == g.partner => self.finish(),
            (
                Event::Hit {
                    attacker,
                    victim,
                    ranged: true,
                    ..
                },
                Lesson::Bow,
            ) if attacker == p && victim == g.dummy => {
                self.shots += 1;
                if self.shots >= SHOTS_NEEDED {
                    self.finish();
                }
            }
            (
                Event::Hit {
                    attacker, victim, ..
                },
                Lesson::Mounted,
            ) if attacker == p && victim == g.dummy && b.soldiers.at(p).saddle.mount.is_some() => {
                self.finish()
            }
            _ => {}
        }
    }

    fn finish(&mut self) {
        self.lesson = self.lesson.next();
        self.t = 0.0;
        self.set = false;
        self.advanced = true;
    }

    /// Moves on to the next lesson (N).
    pub fn skip(&mut self) {
        if !self.done() {
            self.finish();
        }
    }

    /// Sets the ground up for the current lesson, once.
    fn set_up(&mut self, b: &mut Battle) {
        self.set = true;
        let g = self.ground;
        match self.lesson {
            Lesson::Bow => {
                rearm(b, &g, shooter(self.team));
                place_dummy(b, &g, 14.0);
            }
            Lesson::Ride => {
                rearm(b, &g, rider(self.team));
                place_dummy(b, &g, 40.0);
            }
            Lesson::Mounted => place_dummy(b, &g, 30.0),
            Lesson::Command => {
                rearm(b, &g, foot(self.team));
                place_dummy(b, &g, 3.2);
                self.men = muster(b, &g, 4);
            }
            _ => {}
        }
    }

    /// After each tick: moves the lessons on and keeps the ground as the lesson needs it.
    pub fn update(&mut self, b: &mut Battle, dt: f32) {
        self.t += dt;
        if !self.set {
            self.set_up(b);
        }
        keep(b, &self.ground);
        let me = b.player();
        match self.lesson {
            Lesson::Move => {
                let speed = me.motion.vel.with_y(0.0).length();
                if me.controls.sprint && speed > 3.0 {
                    self.ran += speed * dt / 0.75;
                }
                if self.ran >= RUN_PACES && self.jumped {
                    self.finish();
                }
            }
            Lesson::Approach => {
                let d = b.soldiers.at(self.ground.dummy).motion.pos - me.motion.pos;
                if d.length() < 1.8 {
                    self.finish();
                }
            }
            Lesson::Strikes if self.struck.iter().all(|s| *s) => self.finish(),
            Lesson::Block => {
                if b.soldiers.at(self.ground.partner).role.dummy {
                    wake_partner(b, &self.ground);
                }
                // A partner, not a foe: he does not fall during this lesson.
                b.soldiers.at_mut(self.ground.partner).vitals.health = 100.0;
                if self.blocks >= BLOCKS_NEEDED {
                    self.finish();
                    // The bout starts with him fresh.
                    wake_partner(b, &self.ground);
                }
            }
            Lesson::Ride => {
                if me.saddle.mount.is_some_and(|m| m.speed >= GALLOP * 0.85) {
                    self.galloped += dt;
                }
                if self.galloped >= GALLOP_SECONDS {
                    self.finish();
                }
            }
            Lesson::Command => {
                let order = |b: &Battle, i: usize| b.soldiers.at(i).brain.order;
                use crusader_sim::ai::Order;
                if self
                    .men
                    .iter()
                    .any(|&i| order(b, i) == Some(Order::FollowMe))
                {
                    self.followed = true;
                }
                if self.followed && self.men.iter().any(|&i| order(b, i) == Some(Order::Charge)) {
                    self.finish();
                }
            }
            _ => {}
        }
    }

    /// The progress shown at the panel's top right, if the lesson counts something.
    fn progress(&self) -> Option<String> {
        match self.lesson {
            Lesson::Move => Some(format!(
                "Ran {:.0} of {RUN_PACES:.0} paces{}",
                self.ran.min(RUN_PACES),
                if self.jumped { " · jumped" } else { "" }
            )),
            Lesson::Block => Some(format!(
                "Blocked {} of {BLOCKS_NEEDED}",
                self.blocks.min(BLOCKS_NEEDED)
            )),
            Lesson::Bow => Some(format!("Hits {} of {SHOTS_NEEDED}", self.shots)),
            Lesson::Ride => Some(format!(
                "At the gallop {:.0} %",
                (self.galloped / GALLOP_SECONDS * 100.0).min(100.0)
            )),
            Lesson::Command => Some(
                if self.followed {
                    "They follow you"
                } else {
                    "Waiting for your order"
                }
                .to_string(),
            ),
            _ => None,
        }
    }

    /// The panel at the top of the screen; true when the player asks to leave.
    pub fn draw(
        &self,
        ui: &mut Ui,
        world: &mut World,
        fonts: &mut Fonts,
        size: Vec2,
        keys: &crate::bindings::Bindings,
    ) -> bool {
        let k = ui.scale;
        let w = 740.0 * k;
        let h = if self.done() { 190.0 } else { 168.0 } * k;
        let pos = Vec2::new(size.x / 2.0 - w / 2.0, 70.0 * k);
        ui.panel(pos, Vec2::new(w, h), rgba(14, 10, 7, 0.82), 6.0 * k);
        ui.frame(pos, Vec2::new(w, h), 1.5, rgba(200, 160, 90, 0.7));
        let step = Lesson::ORDER
            .iter()
            .position(|l| *l == self.lesson)
            .map(|i| {
                format!(
                    "Lesson {} of {} · {} skips it",
                    i + 1,
                    Lesson::ORDER.len(),
                    keys.name("skip")
                )
            })
            .unwrap_or_else(|| "The training ground".into());
        ui.text(
            world,
            fonts,
            pos + Vec2::new(20.0 * k, 30.0 * k),
            14.0 * k,
            Font::Regular,
            rgba(210, 185, 140, 1.0),
            Align::Left,
            &step,
        );
        ui.text(
            world,
            fonts,
            pos + Vec2::new(20.0 * k, 58.0 * k),
            24.0 * k,
            Font::Title,
            rgba(248, 228, 180, 1.0),
            Align::Left,
            self.lesson.title(),
        );
        ui.paragraph(
            world,
            fonts,
            pos + Vec2::new(20.0 * k, 86.0 * k),
            w - 40.0 * k,
            15.0 * k,
            Font::Regular,
            rgba(232, 218, 190, 1.0),
            &keys.hints(self.lesson.text(self.team)),
        );
        if self.lesson == Lesson::Strikes {
            // Each side: lit once it has landed.
            let mut x = pos.x + w - 20.0 * k;
            for ((name, _), done) in BLOWS.iter().zip(self.struck).rev() {
                ui.text(
                    world,
                    fonts,
                    Vec2::new(x, pos.y + 30.0 * k),
                    15.0 * k,
                    Font::Bold,
                    if done {
                        rgba(150, 220, 120, 1.0)
                    } else {
                        rgba(150, 135, 110, 0.9)
                    },
                    Align::Right,
                    name,
                );
                x -= ui.measure(fonts, Font::Bold, 15.0 * k, name) + 18.0 * k;
            }
        }
        if let Some(line) = self.progress() {
            ui.text(
                world,
                fonts,
                pos + Vec2::new(w - 20.0 * k, 30.0 * k),
                15.0 * k,
                Font::Bold,
                rgba(240, 210, 130, 1.0),
                Align::Right,
                &line,
            );
        }
        if self.done() {
            let bw = Vec2::new(300.0 * k, 46.0 * k);
            return ui.button(
                world,
                fonts,
                pos + Vec2::new(w / 2.0 - bw.x / 2.0, h - bw.y - 14.0 * k),
                bw,
                "Return to camp  (Enter)",
                true,
                18.0 * k,
            );
        }
        false
    }

    /// Where the HUD should point the player: the straw man, or the partner once he fights.
    pub fn target(&self, b: &Battle) -> Option<Vec3> {
        let i = match self.lesson {
            Lesson::Approach
            | Lesson::Strikes
            | Lesson::Kick
            | Lesson::Bow
            | Lesson::Ride
            | Lesson::Mounted => self.ground.dummy,
            Lesson::Block | Lesson::Spar => self.ground.partner,
            Lesson::Move | Lesson::Command | Lesson::Done => return None,
        };
        let s = b.soldiers.at(i);
        s.vitals.alive.then_some(s.motion.pos)
    }
}

/// The blows to learn.
const BLOWS: [(&str, AttackDir); 4] = [
    ("Left", AttackDir::Slash(Side::LEFT)),
    ("Right", AttackDir::Slash(Side::RIGHT)),
    ("Above", AttackDir::Slash(Side::ABOVE)),
    ("Stab", AttackDir::Stab { high: false }),
];

/// Whether a blow is one like `wanted`.
fn like(wanted: AttackDir, blow: AttackDir) -> bool {
    match (wanted, blow) {
        (AttackDir::Slash(a), AttackDir::Slash(b)) => a.apart(b) <= 45.0,
        (AttackDir::Stab { .. }, AttackDir::Stab { .. }) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crusader_sim::BattleConfig;
    use crusader_sim::soldier::Controls;

    /// Plays the whole tutorial through with scripted controls, as a player would.
    #[test]
    fn the_tutorial_can_be_completed() {
        for team in [Team::Crusaders, Team::Saracens] {
            let mut b = Battle::new(BattleConfig {
                army_size: 8,
                seed: 9,
                map: crusader_sim::maps::MapId::Montgisard,
                player_team: team,
                ..BattleConfig::default()
            });
            let ground = crusader_sim::training::prepare(&mut b, foot(team));
            let mut d = Drill::new(ground, team);
            let mut dir_k = 0;
            let mut seen = Vec::new();
            for tick in 0..60 * 400 {
                if d.done() {
                    break;
                }
                let me = b.player();
                let here = me.motion.pos;
                let target = d.target(&b).unwrap_or(here + ground.toward * 20.0);
                let to = target - here;
                let yaw = f32::atan2(-to.x, -to.z);
                let (_, dir) = BLOWS[dir_k % 4];
                let phase = tick % 70;
                let mut c = Controls {
                    yaw,
                    movement: if to.length() > 1.2 {
                        Vec2::Y
                    } else {
                        Vec2::ZERO
                    },
                    ..Controls::default()
                };
                match d.lesson {
                    Lesson::Move => {
                        c.movement = Vec2::Y;
                        c.sprint = true;
                        c.jump = tick % 90 == 0;
                    }
                    Lesson::Strikes | Lesson::Spar => {
                        c.attack = phase < 40;
                        c.attack_dir = Some(dir);
                        if phase == 69 {
                            dir_k += 1;
                        }
                    }
                    Lesson::Kick => c.kick = phase == 0,
                    Lesson::Block => {
                        let partner = b.soldiers.at(d.ground.partner);
                        c.block = true;
                        c.block_dir = partner
                            .hands
                            .action
                            .attacking()
                            .map(|a| a.guard())
                            .or(Some(Side::ABOVE));
                        c.movement = Vec2::ZERO;
                    }
                    Lesson::Bow | Lesson::Mounted => {
                        // Aim at the chest, a little high with the range; loose on release.
                        let chest = target + Vec3::Y * 1.2;
                        let from = me.fighter().eye();
                        let aim = chest - from;
                        let flat = aim.with_y(0.0).length();
                        c.pitch = (aim.y / flat).atan() + flat * 0.004;
                        c.movement = if d.lesson == Lesson::Mounted {
                            Vec2::Y
                        } else {
                            Vec2::ZERO
                        };
                        c.sprint = d.lesson == Lesson::Mounted;
                        c.attack = if d.lesson == Lesson::Mounted && team == Team::Crusaders {
                            true
                        } else {
                            phase < 55
                        };
                    }
                    Lesson::Ride => {
                        c.movement = Vec2::Y;
                        c.sprint = true;
                    }
                    Lesson::Command => {
                        // The keys F1 and F3, as the game sends them.
                        if tick % 60 == 0 {
                            b.order(crusader_sim::ai::Order::FollowMe);
                        }
                        if tick % 60 == 30 && d.followed {
                            b.order(crusader_sim::ai::Order::Charge);
                        }
                    }
                    Lesson::Approach | Lesson::Done => {}
                }
                b.player_controls = c;
                b.tick();
                for e in std::mem::take(&mut b.events) {
                    d.observe(&b, &e);
                }
                d.update(&mut b, crusader_sim::battle::TICK);
                if seen.last() != Some(&d.lesson) {
                    seen.push(d.lesson);
                }
            }
            let mut all = Lesson::ORDER.to_vec();
            all.push(Lesson::Done);
            assert_eq!(
                seen, all,
                "{team:?}: struck {:?}, blocks {}, shots {}, galloped {:.1}",
                d.struck, d.blocks, d.shots, d.galloped
            );
            assert!(b.player().vitals.alive);
        }
    }

    #[test]
    fn a_lesson_can_be_skipped() {
        let mut b = Battle::new(BattleConfig {
            army_size: 8,
            seed: 2,
            ..BattleConfig::default()
        });
        let ground = crusader_sim::training::prepare(&mut b, Class::Knight);
        let mut d = Drill::new(ground, Team::Crusaders);
        for _ in 0..Lesson::ORDER.len() {
            d.skip();
            d.update(&mut b, crusader_sim::battle::TICK);
        }
        assert!(d.done());
        // The ground was set up for every lesson on the way: the men were mustered.
        assert_eq!(d.men.len(), 4);
    }
}
