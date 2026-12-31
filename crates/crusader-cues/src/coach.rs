//! What the fight asks of a soldier: which foes endanger him, which stand open, and the one thing
//! to do next. It reads the battle and decides nothing in it; both screens draw their marks and
//! words from here, so they teach the same fight in a duel and in a conquest.

use crusader_sim::Battle;
use crusader_sim::army::Soldier;
use crusader_sim::soldier::*;
use glam::Vec3;

/// How far foes are marked at all, and how far beyond his own reach he reads what they do, metres.
const SIGHT: f32 = 22.0;
const FIGHT: f32 = 2.5;
/// The most marks at once: a press has more foes than anybody can heed.
const MOST: usize = 8;
/// From how far an archer's aim is worth a warning.
const BOWSHOT: f32 = 60.0;
/// A kick lands within 1.45 m; from here it is one step.
const KICK: f32 = 2.2;
/// Under this much breath a blow leaves too little for a guard.
const WINDED: f32 = 0.25;
/// Degrees by which a guard has to cover a blow before nothing more is asked: the blow may still move.
const SAFE: f32 = 20.0;
/// Calm advice stays this long, so that it can be read.
const HOLD: f32 = 0.9;

/// What a foe is doing, as far as it matters to the soldier who watches him.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Foe {
    /// Riding him down, or coming at him with a couched lance.
    Charges,
    /// A blow is coming: where the guard has to go, and whether it has to be up by now.
    Strikes {
        guard: Side,
        stab: bool,
        now: bool,
    },
    /// Drawing a bow on him.
    Aims,
    /// Unable to guard himself for a moment.
    Open,
    /// His guard is up on this side, as the watcher sees it, and so many degrees round from there.
    Guards {
        at: Side,
        covers: f32,
    },
    Stands,
}

impl Foe {
    pub fn danger(self) -> bool {
        matches!(self, Foe::Charges | Foe::Strikes { .. } | Foe::Aims)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub id: usize,
    pub foe: Foe,
    /// Whether the watcher's weapon reaches him.
    pub reach: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Left,
    Right,
    Behind,
}

/// The one thing to do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Advice {
    Dodge,
    Brace,
    Turn(Way),
    Guard(Side),
    Sidearm,
    Answer,
    Open,
    Release,
    Breathe,
    Kick,
    /// Strike from this side, where the foe does not guard.
    Around(Side),
    Strike,
    Close,
}

/// How an advice is meant, for its colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tone {
    Calm,
    Chance,
    Danger,
}

impl Advice {
    pub fn tone(self) -> Tone {
        match self {
            Advice::Dodge
            | Advice::Brace
            | Advice::Turn(_)
            | Advice::Guard(_)
            | Advice::Sidearm => Tone::Danger,
            Advice::Answer | Advice::Open | Advice::Release | Advice::Around(_) => Tone::Chance,
            _ => Tone::Calm,
        }
    }

    /// Which way to pull the weapon for it.
    pub fn pull(self) -> Option<Side> {
        match self {
            Advice::Guard(side) | Advice::Around(side) => Some(side),
            _ => None,
        }
    }

    /// In words, with the controls as `{action}` for each screen to name.
    pub fn text(self) -> String {
        match self {
            Advice::Dodge => "Rider  ·  Get out of the way".into(),
            Advice::Brace => "Rider  ·  Stand still, hold {guard}".into(),
            Advice::Turn(Way::Left) => "Blow from the left  ·  Turn".into(),
            Advice::Turn(Way::Right) => "Blow from the right  ·  Turn".into(),
            Advice::Turn(Way::Behind) => "Blow from behind  ·  Turn".into(),
            Advice::Guard(side) => format!("Guard {}  ·  {{guard}}", name(side)),
            Advice::Sidearm => "Draw your sidearm  ·  {switch}".into(),
            Advice::Answer => "Strike back  ·  {attack}".into(),
            Advice::Open => "He cannot guard  ·  {attack}".into(),
            Advice::Release => "Let go to strike".into(),
            Advice::Breathe => "Out of breath  ·  Step back".into(),
            Advice::Kick => "Step in, kick his guard  ·  {kick}".into(),
            Advice::Around(side) => format!("Open {}  ·  Strike there", name(side)),
            Advice::Strike => "In reach  ·  {attack}".into(),
            Advice::Close => "Step in".into(),
        }
    }
}

fn name(side: Side) -> &'static str {
    const NAMES: [&str; 8] = [
        "high",
        "high right",
        "right",
        "low right",
        "low",
        "low left",
        "left",
        "high left",
    ];
    NAMES[(side.degrees() / 45.0).round() as usize % 8]
}

/// Watches one soldier's fight from frame to frame.
#[derive(Clone, Debug, Default)]
pub struct Coach {
    pub marks: Vec<Mark>,
    pub advice: Option<Advice>,
    until: f32,
}

impl Coach {
    pub fn watch(&mut self, b: &Battle, i: usize) {
        self.marks = marks(b, i);
        let next = advise(b, i, &self.marks);
        let kind = |a: Option<Advice>| a.map(|a| std::mem::discriminant(&a));
        let tone = |a: Option<Advice>| a.map(Advice::tone);
        let changed = kind(next) != kind(self.advice);
        // What is held is held to be read; a danger that is over is not worth another word, and a
        // side to pull to cannot wait.
        let held = b.time < self.until
            && b.soldiers.at(i).vitals.alive
            && tone(self.advice) != Some(Tone::Danger)
            && next.and_then(Advice::pull).is_none()
            && tone(next) <= tone(self.advice);
        if changed && held {
            return;
        }
        if changed {
            self.until = b.time + HOLD;
        }
        self.advice = next;
    }
}

fn flat(v: Vec3) -> Vec3 {
    v.with_y(0.0)
}

/// The foes that matter to soldier `i`: those who endanger him first, then the nearest.
pub fn marks(b: &Battle, i: usize) -> Vec<Mark> {
    let me = b.soldiers.at(i);
    if !me.vitals.alive {
        return Vec::new();
    }
    let blows: Vec<_> = b.threats(i).collect();
    let mine = me.melee().reach();
    let mut found = Vec::new();
    for (id, o) in b.soldiers.iter().enumerate() {
        if !o.vitals.alive || o.role.team == me.role.team {
            continue;
        }
        let to = o.motion.pos - me.motion.pos;
        let far = to.length();
        let foe = if charges(o, me) {
            Foe::Charges
        } else if let Some((_, dir, near)) = blows.iter().find(|(k, ..)| *k == id) {
            Foe::Strikes {
                guard: dir.guard(),
                stab: dir.slash().is_none(),
                // A blow flies for a third of a second: the guard has to be up before it is let go.
                now: *near > 0.5,
            }
        } else if far < BOWSHOT && aims(o, me) {
            Foe::Aims
        } else if far > SIGHT {
            continue;
        } else if far > mine + FIGHT {
            Foe::Stands
        } else {
            stance(b, o, me)
        };
        let reach = me.hands.wield == Wield::Melee && far < mine + 0.25 && to.y.abs() < 1.4;
        found.push((far, Mark { id, foe, reach }));
    }
    found.sort_by(|(a, m), (b, n)| n.foe.danger().cmp(&m.foe.danger()).then(a.total_cmp(b)));
    found
        .into_iter()
        .filter(|(far, m)| *far < 4.0 || seen(b, me, b.soldiers.at(m.id)))
        .map(|(_, m)| m)
        .take(MOST)
        .collect()
}

/// No wall stands between the two.
fn seen(b: &Battle, me: Soldier<'_>, o: Soldier<'_>) -> bool {
    let (from, to) = (me.fighter().eye(), o.fighter().eye());
    b.physics.ray(from, to - from).is_none()
}

fn charges(o: Soldier<'_>, me: Soldier<'_>) -> bool {
    let Some(mount) = o.saddle.mount.filter(|m| m.speed > 4.0) else {
        return false;
    };
    let f = o.fighter();
    // Hooves are for men afoot, a lance for anybody.
    if me.saddle.mount.is_some() && !f.couched() {
        return false;
    }
    let to = me.motion.pos - o.motion.pos;
    let ahead = Vec3::new(-mount.heading.sin(), 0.0, -mount.heading.cos());
    let along = ahead.dot(to);
    (0.0..mount.speed * 1.6).contains(&along)
        && (flat(to) - ahead * along).length() < 1.8
        && to.y.abs() < 2.5
}

/// Whether the arrow he draws would pass by within a step.
fn aims(o: Soldier<'_>, me: Soldier<'_>) -> bool {
    let to = flat(me.motion.pos - o.motion.pos);
    let along = o.motion.forward().dot(to);
    matches!(o.hands.action, Action::Aim { .. })
        && along > 0.0
        && (to - o.motion.forward() * along).length() < 1.2
}

fn stance(b: &Battle, o: Soldier<'_>, me: Soldier<'_>) -> Foe {
    let to = flat(me.motion.pos - o.motion.pos).normalize_or_zero();
    // No guard reaches behind its bearer.
    let turned = o.motion.forward().dot(to) < 0.2;
    match o.hands.action {
        // Nothing swung at a standing man finds him there.
        a if a.lying() => Foe::Stands,
        Action::Stagger { t, dur } | Action::Recover { t, dur, .. } if dur - t > 0.2 => Foe::Open,
        Action::Kick { .. } | Action::Switch { .. } | Action::Down { .. } => Foe::Open,
        _ if turned || o.hands.wield == Wield::Ranged => Foe::Open,
        Action::Block { dir, .. } => Foe::Guards {
            at: dir.mirrored(),
            covers: b.rules.reaches(o.fighter().has_shield()),
        },
        _ => Foe::Stands,
    }
}

/// Whether a foe who stands so stops this blow.
fn stopped(foe: Foe, dir: AttackDir) -> bool {
    matches!(foe, Foe::Guards { at, covers } if dir.stopped_by(at.mirrored(), covers))
}

/// What soldier `i` had best do about `marks`.
pub fn advise(b: &Battle, i: usize, marks: &[Mark]) -> Option<Advice> {
    let me = b.soldiers.at(i);
    let (action, stats, f) = (me.hands.action, me.melee(), me.fighter());
    if !me.vitals.alive || matches!(action, Action::Down { .. } | Action::Stagger { .. }) {
        return None;
    }
    let ranged = me.hands.wield == Wield::Ranged;
    let afoot = me.saddle.mount.is_none();
    let to = |m: &Mark| flat(b.soldiers.at(m.id).motion.pos - me.motion.pos);
    let facing = |m: &Mark| me.motion.forward().dot(to(m).normalize_or_zero());

    if let Some(m) = marks.iter().find(|m| m.foe == Foe::Charges) {
        let spear = afoot && !ranged && me.info().melee == MeleeWeapon::Spear;
        return match spear && facing(m) > 0.7 {
            true if f.braced() => None,
            true => Some(Advice::Brace),
            false => Some(Advice::Dodge),
        };
    }

    // The blow that comes first, then whose arm is nearest.
    let blow = marks
        .iter()
        .filter_map(|m| match m.foe {
            Foe::Strikes { guard, now, .. } => Some((m, guard, now)),
            _ => None,
        })
        .min_by_key(|(_, _, now)| !now);
    let wound = matches!(action, Action::Ready { t, .. } if t >= stats.windup * 0.9);
    // A guard without breath breaks, so he has to get out of reach instead.
    let winded = me.hands.breath < WINDED * b.rules.breath.min(1.0);
    if let Some((m, guard, now)) = blow {
        if ranged {
            let drawing = matches!(action, Action::Switch { .. });
            return (!drawing).then_some(Advice::Sidearm);
        }
        // Too late for anything but his own blow.
        if matches!(action, Action::Swing { .. }) {
            return None;
        }
        if !wound {
            if facing(m) < 0.45 {
                let right = me.motion.right().dot(to(m));
                return Some(Advice::Turn(match facing(m) {
                    ..-0.7 => Way::Behind,
                    _ if right > 0.0 => Way::Right,
                    _ => Way::Left,
                }));
            }
            let held = matches!(action, Action::Block { dir, .. }
                if dir.apart(guard) <= b.rules.reaches(f.has_shield()) - SAFE);
            if winded && afoot && !now {
                return Some(Advice::Breathe);
            }
            return (!held).then_some(Advice::Guard(guard));
        }
    }
    let near = |m: &&Mark| to(m).length_squared();
    let foe = marks
        .iter()
        .filter(|m| facing(m) > 0.5)
        .min_by(|a, b| near(a).total_cmp(&near(b)))?;
    let far = to(foe).length();
    if ranged {
        let free = matches!(action, Action::Idle | Action::Reload { .. });
        return (free && far < 3.0).then_some(Advice::Sidearm);
    }
    if far > stats.reach() + FIGHT {
        return None;
    }
    // Where his guard is not, if any blow of this weapon comes there.
    let gap = match foe.foe {
        Foe::Guards { at, covers } => [at.degrees() + 180.0, 0.0, 180.0]
            .map(|d| stats.able(AttackDir::Slash(Side::from_degrees(d)), !afoot))
            .into_iter()
            .find(|dir| !dir.stopped_by(at.mirrored(), covers))
            .map(|dir| dir.guard().mirrored()),
        _ => None,
    };
    match action {
        // Into his guard, unless he pulls it round.
        Action::Ready { dir, .. } if gap.is_some() && stopped(foe.foe, dir) => {
            return gap.map(Advice::Around);
        }
        Action::Ready { t, .. } if t < stats.windup => return None,
        Action::Ready { .. } if foe.reach => return Some(Advice::Release),
        Action::Ready { .. } => return afoot.then_some(Advice::Close),
        Action::Idle | Action::Block { .. } => {}
        _ => return None,
    }
    if me.hands.riposte > 0.0 && foe.reach {
        return Some(Advice::Answer);
    }
    if foe.foe == Foe::Open && foe.reach {
        return Some(Advice::Open);
    }
    if winded {
        return Some(Advice::Breathe);
    }
    match foe.foe {
        Foe::Guards { .. } => match gap {
            Some(side) if foe.reach => Some(Advice::Around(side)),
            Some(_) => afoot.then_some(Advice::Close),
            None => (afoot && far < KICK).then_some(Advice::Kick),
        },
        _ if foe.reach => Some(Advice::Strike),
        _ => afoot.then_some(Advice::Close),
    }
}
