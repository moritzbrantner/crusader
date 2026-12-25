//! The battle on the wire, for networked play over game-server: what a player sends
//! ([`Input`], one per network tick) and what the host sends back (a snapshot of the battle,
//! [`encode_snapshot`] / [`apply_snapshot`]).
//!
//! The host runs the battle; clients build the same battlefield from the [`MatchInfo`] in every
//! snapshot (map, army size, seed: terrain and layout are generated from them) and overwrite
//! the moving state from each snapshot. A network tick is [`BATTLE_TICKS_PER_NET_TICK`] battle
//! ticks, so snapshots go out at [`NET_TICK_HZ`]; the events of those battle ticks travel with
//! it for the clients' effects and sounds. Names, looks and the fallen go out in every
//! [`SLOW_EVERY`]th snapshot only.
//!
//! Presses (kick, change of arms, orders) are counters that the host compares with the last it
//! saw, so a lost datagram delays a press instead of losing it. Everything is little-endian;
//! [`WIRE_VERSION`] leads every message.

use glam::{Vec2, Vec3};

use crate::army::Record;
use crate::battle::{Corpse, Event, KillEntry, Projectile, TeamStats, team_index};
use crate::maps::MapId;
use crate::soldier::{
    Action, AttackDir, BodyPart, Class, Controls, DamageType, Mount, Side, Wield, class_info,
};
use crate::{Battle, BattleConfig, Team};

pub const WIRE_VERSION: u8 = 6;
/// Battle ticks (60 Hz) per network tick.
pub const BATTLE_TICKS_PER_NET_TICK: u32 = 3;
/// Snapshots and inputs per second.
pub const NET_TICK_HZ: u16 = 20;
/// Every this many snapshots carry the roster (names, looks) and the fallen.
pub const SLOW_EVERY: u64 = 10;
/// The longest player name.
pub const MAX_NAME: usize = 24;
/// The fallen sent in a slow snapshot (the newest).
const MAX_CORPSES_SENT: usize = 96;

/// Every class, in wire order.
pub const CLASSES: [Class; 11] = [
    Class::Knight,
    Class::Sergeant,
    Class::Crossbowman,
    Class::Hospitaller,
    Class::Templar,
    Class::Mamluk,
    Class::Spearman,
    Class::Archer,
    Class::Ghulam,
    Class::HorseArcher,
    Class::CamelArcher,
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WireError {
    Version(u8),
    Short,
    Bad(&'static str),
}

impl std::fmt::Display for WireError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WireError::Version(v) => write!(f, "wire version {v}, expected {WIRE_VERSION}"),
            WireError::Short => f.write_str("message too short"),
            WireError::Bad(what) => write!(f, "malformed {what}"),
        }
    }
}

impl std::error::Error for WireError {}

#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i16(&mut self, v: i16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn vec3(&mut self, v: Vec3) {
        self.f32(v.x);
        self.f32(v.y);
        self.f32(v.z);
    }
    /// A small vector in hundredths, saturated.
    fn vec3_small(&mut self, v: Vec3) {
        for c in [v.x, v.y, v.z] {
            self.i16((c * 100.0).clamp(-32767.0, 32767.0) as i16);
        }
    }
    fn str(&mut self, s: &str) {
        let bytes = s.as_bytes();
        let n = bytes.len().min(255);
        // Cut at a character boundary.
        let n = (0..=n).rev().find(|&k| s.is_char_boundary(k)).unwrap_or(0);
        self.u8(n as u8);
        self.0.extend_from_slice(&bytes[..n]);
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], WireError> {
        let end = self.at.checked_add(n).ok_or(WireError::Short)?;
        let s = self.bytes.get(self.at..end).ok_or(WireError::Short)?;
        self.at = end;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, WireError> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, WireError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn i16(&mut self) -> Result<i16, WireError> {
        Ok(i16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, WireError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn i32(&mut self) -> Result<i32, WireError> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64, WireError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn f32(&mut self) -> Result<f32, WireError> {
        let v = f32::from_le_bytes(self.take(4)?.try_into().unwrap());
        if v.is_finite() {
            Ok(v)
        } else {
            Err(WireError::Bad("number"))
        }
    }
    fn vec3(&mut self) -> Result<Vec3, WireError> {
        Ok(Vec3::new(self.f32()?, self.f32()?, self.f32()?))
    }
    fn vec3_small(&mut self) -> Result<Vec3, WireError> {
        Ok(Vec3::new(
            self.i16()? as f32 / 100.0,
            self.i16()? as f32 / 100.0,
            self.i16()? as f32 / 100.0,
        ))
    }
    fn str(&mut self) -> Result<&'a str, WireError> {
        let n = self.u8()? as usize;
        std::str::from_utf8(self.take(n)?).map_err(|_| WireError::Bad("text"))
    }
    fn version(&mut self) -> Result<(), WireError> {
        match self.u8()? {
            WIRE_VERSION => Ok(()),
            v => Err(WireError::Version(v)),
        }
    }
}

fn class_code(c: Class) -> u8 {
    CLASSES.iter().position(|k| *k == c).unwrap_or(0) as u8
}

fn class_of(code: u8) -> Result<Class, WireError> {
    CLASSES
        .get(code as usize)
        .copied()
        .ok_or(WireError::Bad("class"))
}

/// The codes of the stabs, among those of the sides a slash comes from.
const LOW_STAB: u8 = 255;
const HIGH_STAB: u8 = 254;

fn dir_code(d: AttackDir) -> u8 {
    match d {
        AttackDir::Slash(side) => side.step(),
        AttackDir::Stab { high: false } => LOW_STAB,
        AttackDir::Stab { high: true } => HIGH_STAB,
    }
}

fn dir_of(code: u8) -> Result<AttackDir, WireError> {
    match code {
        LOW_STAB => Ok(AttackDir::Stab { high: false }),
        HIGH_STAB => Ok(AttackDir::Stab { high: true }),
        _ => side_of(code).map(AttackDir::Slash),
    }
}

fn side_of(code: u8) -> Result<Side, WireError> {
    Side::of_step(code).ok_or(WireError::Bad("direction"))
}

fn team_code(t: Option<Team>) -> u8 {
    match t {
        None => 0,
        Some(Team::Crusaders) => 1,
        Some(Team::Saracens) => 2,
    }
}

fn team_of(code: u8) -> Result<Option<Team>, WireError> {
    match code {
        0 => Ok(None),
        1 => Ok(Some(Team::Crusaders)),
        2 => Ok(Some(Team::Saracens)),
        _ => Err(WireError::Bad("team")),
    }
}

fn map_code(m: MapId) -> u8 {
    MapId::ALL.iter().position(|k| *k == m).unwrap_or(0) as u8
}

/// A weapon's name from the wire, as the `&'static str` a [`KillEntry`] holds: each distinct
/// name is kept once.
fn intern(s: &str) -> &'static str {
    use std::sync::Mutex;
    static NAMES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(n) = names.iter().find(|n| **n == s) {
        return n;
    }
    if names.len() >= 256 {
        return "arms";
    }
    let leaked: &'static str = Box::leak(s.to_string().into_boxed_str());
    names.push(leaked);
    leaked
}

// ---------------------------------------------------------------------------------------------
// Input.

/// An order a player gives the men around them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderKind {
    FollowMe,
    Hold,
    Charge,
    FireEngine,
}

/// One network tick of a player's input.
#[derive(Clone, Debug, Default)]
pub struct Input {
    pub controls: Controls,
    /// Counters bumped by each press; the host acts when they change.
    pub kicks: u8,
    pub switches: u8,
    /// The latest order and its counter.
    pub order: Option<(u8, OrderKind)>,
    /// While dead: deploy as this class at this spawn option (see `Battle::spawn_options`).
    pub spawn: Option<(Class, u8)>,
    /// The side the player wants to fight for (honoured while they are dead).
    pub team: Option<Team>,
    pub name: String,
}

pub fn encode_input(i: &Input) -> Vec<u8> {
    let mut w = Writer::default();
    w.u8(WIRE_VERSION);
    let c = &i.controls;
    w.f32(c.yaw);
    w.f32(c.pitch);
    w.u8((c.movement.x.clamp(-1.0, 1.0) * 127.0) as i8 as u8);
    w.u8((c.movement.y.clamp(-1.0, 1.0) * 127.0) as i8 as u8);
    let flags = (c.sprint as u8)
        | (c.jump as u8) << 1
        | (c.attack as u8) << 2
        | (c.block as u8) << 3
        | (c.attack_dir.is_some() as u8) << 4
        | (c.block_dir.is_some() as u8) << 5;
    w.u8(flags);
    w.u8(c.attack_dir.map(dir_code).unwrap_or(0));
    w.u8(c.block_dir.map(Side::step).unwrap_or(0));
    w.u8(i.kicks);
    w.u8(i.switches);
    match i.order {
        Some((n, kind)) => {
            w.u8(n);
            w.u8(match kind {
                OrderKind::FollowMe => 1,
                OrderKind::Hold => 2,
                OrderKind::Charge => 3,
                OrderKind::FireEngine => 4,
            });
        }
        None => {
            w.u8(0);
            w.u8(0);
        }
    }
    match i.spawn {
        Some((class, choice)) => {
            w.u8(class_code(class));
            w.u8(choice);
        }
        None => {
            w.u8(0xFF);
            w.u8(0);
        }
    }
    w.u8(team_code(i.team));
    let name: String = i.name.chars().take(MAX_NAME).collect();
    w.str(&name);
    w.0
}

pub fn decode_input(bytes: &[u8]) -> Result<Input, WireError> {
    let mut r = Reader::new(bytes);
    r.version()?;
    let yaw = r.f32()?;
    let pitch = r.f32()?;
    let mx = r.u8()? as i8 as f32 / 127.0;
    let my = r.u8()? as i8 as f32 / 127.0;
    let flags = r.u8()?;
    let attack_dir = r.u8()?;
    let block_dir = r.u8()?;
    let controls = Controls {
        yaw,
        pitch: pitch.clamp(-1.5, 1.5),
        movement: Vec2::new(mx, my).clamp_length_max(1.0),
        sprint: flags & 1 != 0,
        jump: flags & 2 != 0,
        attack: flags & 4 != 0,
        block: flags & 8 != 0,
        attack_dir: if flags & 16 != 0 {
            Some(dir_of(attack_dir)?)
        } else {
            None
        },
        block_dir: if flags & 32 != 0 {
            Some(side_of(block_dir)?)
        } else {
            None
        },
        kick: false,
        switch_weapon: false,
    };
    let kicks = r.u8()?;
    let switches = r.u8()?;
    let order_n = r.u8()?;
    let order = match r.u8()? {
        0 => None,
        1 => Some((order_n, OrderKind::FollowMe)),
        2 => Some((order_n, OrderKind::Hold)),
        3 => Some((order_n, OrderKind::Charge)),
        4 => Some((order_n, OrderKind::FireEngine)),
        _ => return Err(WireError::Bad("order")),
    };
    let class = r.u8()?;
    let choice = r.u8()?;
    let spawn = if class == 0xFF {
        None
    } else {
        Some((class_of(class)?, choice))
    };
    let team = team_of(r.u8()?)?;
    let name: String = r.str()?.chars().take(MAX_NAME).collect();
    Ok(Input {
        controls,
        kicks,
        switches,
        order,
        spawn,
        team,
        name,
    })
}

// ---------------------------------------------------------------------------------------------
// Snapshot.

/// What a client needs to build the same battlefield as the host.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MatchInfo {
    pub map: MapId,
    pub army_size: u16,
    pub seed: u64,
}

impl MatchInfo {
    pub fn of(b: &Battle) -> Self {
        Self {
            map: b.config.map,
            army_size: b.config.army_size as u16,
            seed: b.config.seed,
        }
    }

    /// The battle a client builds to mirror the host's.
    pub fn config(&self) -> BattleConfig {
        BattleConfig {
            map: self.map,
            army_size: self.army_size as usize,
            player_team: Team::Crusaders,
            difficulty: 0.5,
            seed: self.seed,
        }
    }
}

/// A person in the match: game-server's player id and the soldier they drive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Human {
    pub player_id: u32,
    pub soldier: u16,
}

/// What a snapshot told besides the battle's state.
#[derive(Clone, Debug, PartialEq)]
pub struct Applied {
    pub tick: u64,
    pub humans: Vec<Human>,
    /// The events of the battle ticks since the previous snapshot.
    pub events: Vec<Event>,
}

/// The network tick and match of a snapshot, without applying it.
pub fn peek(bytes: &[u8]) -> Result<(u64, MatchInfo), WireError> {
    let mut r = Reader::new(bytes);
    r.version()?;
    let tick = r.u64()?;
    let _slow = r.u8()?;
    let map = *MapId::ALL
        .get(r.u8()? as usize)
        .ok_or(WireError::Bad("map"))?;
    let army_size = r.u16()?;
    let seed = r.u64()?;
    Ok((
        tick,
        MatchInfo {
            map,
            army_size,
            seed,
        },
    ))
}

fn put_action(w: &mut Writer, a: &Action) {
    // kind, direction, t, duration (both in milliseconds), flag
    let ms = |t: f32| (t * 1000.0).clamp(0.0, 65535.0) as u16;
    let (kind, dir, t, dur, flag) = match *a {
        Action::Idle => (0, 0, 0.0, 0.0, false),
        Action::Ready { dir, t } => (1, dir_code(dir), t, 0.0, false),
        // Only the host leads a blow round; how far is his to know.
        Action::Swing { dir, t, charge, .. } => (2, dir_code(dir), t, charge, false),
        Action::Recover {
            t,
            dur,
            dir,
            bounced,
        } => (3, dir_code(dir), t, dur, bounced),
        Action::Block { dir, t } => (4, dir.step(), t, 0.0, false),
        Action::Stagger { t, dur } => (5, 0, t, dur, false),
        Action::Kick { t, done } => (6, 0, t, 0.0, done),
        Action::Aim { t } => (7, 0, t, 0.0, false),
        Action::Reload { t, dur } => (8, 0, t, dur, false),
        Action::Switch { t } => (9, 0, t, 0.0, false),
        Action::Down { t } => (10, 0, t, 0.0, false),
    };
    w.u8(kind);
    w.u8(dir);
    w.u16(ms(t));
    w.u16(ms(dur));
    w.u8(flag as u8);
}

fn get_action(r: &mut Reader) -> Result<Action, WireError> {
    let kind = r.u8()?;
    let dir = r.u8()?;
    let t = r.u16()? as f32 / 1000.0;
    let dur = r.u16()? as f32 / 1000.0;
    let flag = r.u8()? != 0;
    Ok(match kind {
        0 => Action::Idle,
        1 => Action::Ready {
            dir: dir_of(dir)?,
            t,
        },
        2 => Action::Swing {
            dir: dir_of(dir)?,
            t,
            charge: dur,
            led: 0,
        },
        3 => Action::Recover {
            t,
            dur,
            dir: dir_of(dir)?,
            bounced: flag,
        },
        4 => Action::Block {
            dir: side_of(dir)?,
            t,
        },
        5 => Action::Stagger { t, dur },
        6 => Action::Kick { t, done: flag },
        7 => Action::Aim { t },
        8 => Action::Reload { t, dur },
        9 => Action::Switch { t },
        10 => Action::Down { t },
        _ => return Err(WireError::Bad("action")),
    })
}

fn part_code(p: BodyPart) -> u8 {
    match p {
        BodyPart::Head => 0,
        BodyPart::Body => 1,
        BodyPart::Legs => 2,
        BodyPart::Horse => 3,
    }
}

fn part_of(c: u8) -> Result<BodyPart, WireError> {
    Ok(match c {
        0 => BodyPart::Head,
        1 => BodyPart::Body,
        2 => BodyPart::Legs,
        3 => BodyPart::Horse,
        _ => return Err(WireError::Bad("body part")),
    })
}

fn kind_code(k: DamageType) -> u8 {
    match k {
        DamageType::Cut => 0,
        DamageType::Pierce => 1,
        DamageType::Blunt => 2,
    }
}

fn kind_of(c: u8) -> Result<DamageType, WireError> {
    Ok(match c {
        0 => DamageType::Cut,
        1 => DamageType::Pierce,
        2 => DamageType::Blunt,
        _ => return Err(WireError::Bad("damage type")),
    })
}

fn put_event(w: &mut Writer, e: &Event) {
    let idx = |w: &mut Writer, i: usize| w.u16(i as u16);
    let opt = |w: &mut Writer, i: Option<usize>| w.u16(i.map(|i| i as u16).unwrap_or(u16::MAX));
    match *e {
        Event::Swing {
            soldier,
            pos,
            heavy,
        } => {
            w.u8(0);
            idx(w, soldier);
            w.vec3(pos);
            w.u8(heavy as u8);
        }
        Event::Hit {
            attacker,
            victim,
            pos,
            damage,
            part,
            kind,
            ranged,
        } => {
            w.u8(1);
            idx(w, attacker);
            idx(w, victim);
            w.vec3(pos);
            w.f32(damage);
            w.u8(part_code(part));
            w.u8(kind_code(kind));
            w.u8(ranged as u8);
        }
        Event::Blocked {
            attacker,
            defender,
            pos,
            shield,
            parry,
            broken,
        } => {
            w.u8(2);
            idx(w, attacker);
            idx(w, defender);
            w.vec3(pos);
            w.u8(shield as u8);
            w.u8(parry as u8);
            w.u8(broken as u8);
        }
        Event::Clang { soldier, pos } => {
            w.u8(3);
            idx(w, soldier);
            w.vec3(pos);
        }
        Event::Kick {
            attacker,
            victim,
            pos,
        } => {
            w.u8(4);
            idx(w, attacker);
            idx(w, victim);
            w.vec3(pos);
        }
        Event::Shot { soldier, pos, bolt } => {
            w.u8(5);
            idx(w, soldier);
            w.vec3(pos);
            w.u8(bolt as u8);
        }
        Event::MissileStuck {
            pos,
            on_shield,
            soldier,
        } => {
            w.u8(6);
            w.vec3(pos);
            w.u8(on_shield as u8);
            opt(w, soldier);
        }
        Event::Death {
            victim,
            killer,
            pos,
        } => {
            w.u8(7);
            idx(w, victim);
            opt(w, killer);
            w.vec3(pos);
        }
        Event::Spawn { soldier } => {
            w.u8(8);
            idx(w, soldier);
        }
        Event::Captured { point, team } => {
            w.u8(9);
            w.u8(point as u8);
            w.u8(team_code(team));
        }
        Event::Wave { team } => {
            w.u8(10);
            w.u8(team_code(Some(team)));
        }
        Event::Victory { team } => {
            w.u8(11);
            w.u8(team_code(Some(team)));
        }
        Event::Jump { soldier } => {
            w.u8(12);
            idx(w, soldier);
        }
        Event::Dismounted { soldier, pos } => {
            w.u8(13);
            idx(w, soldier);
            w.vec3(pos);
        }
        Event::StoneImpact { pos } => {
            w.u8(15);
            w.vec3(pos);
        }
        Event::ShieldBroken { soldier, pos } => {
            w.u8(14);
            idx(w, soldier);
            w.vec3(pos);
        }
    }
}

fn get_event(r: &mut Reader, n: usize, points: usize) -> Result<Event, WireError> {
    let idx = |r: &mut Reader| -> Result<usize, WireError> {
        let i = r.u16()? as usize;
        if i < n {
            Ok(i)
        } else {
            Err(WireError::Bad("soldier index"))
        }
    };
    let opt = |r: &mut Reader| -> Result<Option<usize>, WireError> {
        match r.u16()? {
            u16::MAX => Ok(None),
            i if (i as usize) < n => Ok(Some(i as usize)),
            _ => Err(WireError::Bad("soldier index")),
        }
    };
    let some_team = |r: &mut Reader| team_of(r.u8()?)?.ok_or(WireError::Bad("team"));
    Ok(match r.u8()? {
        0 => Event::Swing {
            soldier: idx(r)?,
            pos: r.vec3()?,
            heavy: r.u8()? != 0,
        },
        1 => Event::Hit {
            attacker: idx(r)?,
            victim: idx(r)?,
            pos: r.vec3()?,
            damage: r.f32()?,
            part: part_of(r.u8()?)?,
            kind: kind_of(r.u8()?)?,
            ranged: r.u8()? != 0,
        },
        2 => Event::Blocked {
            attacker: idx(r)?,
            defender: idx(r)?,
            pos: r.vec3()?,
            shield: r.u8()? != 0,
            parry: r.u8()? != 0,
            broken: r.u8()? != 0,
        },
        3 => Event::Clang {
            soldier: idx(r)?,
            pos: r.vec3()?,
        },
        4 => Event::Kick {
            attacker: idx(r)?,
            victim: idx(r)?,
            pos: r.vec3()?,
        },
        5 => Event::Shot {
            soldier: idx(r)?,
            pos: r.vec3()?,
            bolt: r.u8()? != 0,
        },
        6 => Event::MissileStuck {
            pos: r.vec3()?,
            on_shield: r.u8()? != 0,
            soldier: opt(r)?,
        },
        7 => Event::Death {
            victim: idx(r)?,
            killer: opt(r)?,
            pos: r.vec3()?,
        },
        8 => Event::Spawn { soldier: idx(r)? },
        9 => {
            let point = r.u8()? as usize;
            if point >= points {
                return Err(WireError::Bad("banner"));
            }
            Event::Captured {
                point,
                team: team_of(r.u8()?)?,
            }
        }
        10 => Event::Wave {
            team: some_team(r)?,
        },
        11 => Event::Victory {
            team: some_team(r)?,
        },
        12 => Event::Jump { soldier: idx(r)? },
        13 => Event::Dismounted {
            soldier: idx(r)?,
            pos: r.vec3()?,
        },
        15 => Event::StoneImpact { pos: r.vec3()? },
        14 => Event::ShieldBroken {
            soldier: idx(r)?,
            pos: r.vec3()?,
        },
        _ => return Err(WireError::Bad("event")),
    })
}

/// The battle as the host sends it at network tick `tick`, with the people in it and the
/// events since the last snapshot.
pub fn encode_snapshot(b: &Battle, tick: u64, humans: &[Human], events: &[Event]) -> Vec<u8> {
    let slow = tick.is_multiple_of(SLOW_EVERY);
    let mut w = Writer::default();
    w.u8(WIRE_VERSION);
    w.u64(tick);
    w.u8(slow as u8);
    let info = MatchInfo::of(b);
    w.u8(map_code(info.map));
    w.u16(info.army_size);
    w.u64(info.seed);
    w.u8(b.hour as u8);
    w.f32(b.time);
    for t in 0..2 {
        w.i32(b.tickets[t]);
        w.i32(b.start_tickets[t]);
        w.f32(b.next_wave[t]);
        w.u32(b.stats[t].kills);
        w.u32(b.stats[t].deaths);
        w.u32(b.stats[t].captures);
    }
    w.u8(team_code(b.winner));
    w.u8(b.points.len() as u8);
    for p in &b.points {
        w.u8(team_code(p.owner));
        w.i16((p.progress.clamp(-1.0, 1.0) * 32767.0) as i16);
        w.u8(p.counts[0].min(255) as u8);
        w.u8(p.counts[1].min(255) as u8);
    }
    w.u8(humans.len().min(255) as u8);
    for h in humans.iter().take(255) {
        w.u32(h.player_id);
        w.u16(h.soldier);
    }
    w.u16(b.soldiers.len() as u16);
    for s in &b.soldiers {
        use crate::ai::Order;
        let (motion, vitals) = (s.motion, s.vitals);
        let order = match s.brain.order {
            None => 0,
            Some(Order::FollowMe) => 1,
            Some(Order::Hold(_)) => 2,
            Some(Order::Charge) => 3,
        };
        let flags = (vitals.alive as u8)
            | (s.saddle.mount.is_some() as u8) << 1
            | (motion.grounded as u8) << 2
            | (s.role.is_player as u8) << 3
            | ((s.hands.wield == Wield::Ranged) as u8) << 4
            | (s.quiver.loaded as u8) << 5
            | order << 6;
        w.u8(flags);
        w.u8(class_code(s.role.class));
        w.u16(s.record.kills.min(65535) as u16);
        w.u16(s.record.deaths.min(65535) as u16);
        if s.role.is_player {
            w.u16(s.record.captures);
        }
        if order != 0 {
            w.u16(s.brain.leader as u16);
            if let Some(Order::Hold(at)) = s.brain.order {
                w.f32(at.x);
                w.f32(at.y);
            }
        }
        if !vitals.alive {
            continue;
        }
        w.vec3(motion.pos);
        w.vec3_small(motion.vel);
        w.f32(motion.yaw);
        w.i16((motion.pitch.clamp(-3.2, 3.2) * 10000.0) as i16);
        w.u16((vitals.health.max(0.0) * 10.0).min(65535.0) as u16);
        put_action(&mut w, &s.hands.action);
        w.u8(s.quiver.ammo.min(255) as u8);
        w.u16((motion.gait.fract() * 65535.0) as u16);
        w.u8((vitals.hurt_t * 20.0).clamp(0.0, 255.0) as u8);
        w.u16(vitals.shield_hp.clamp(0.0, 65535.0) as u16);
        w.u8((s.hands.breath.clamp(0.0, 1.0) * 255.0) as u8);
        w.u8((s.hands.riposte * 100.0).clamp(0.0, 255.0) as u8);
        if let Some(m) = s.saddle.mount {
            w.f32(m.heading);
            w.i16((m.speed * 100.0).clamp(-32767.0, 32767.0) as i16);
            w.u16(m.health.clamp(0.0, 65535.0) as u16);
            w.u16((m.gait.fract() * 65535.0) as u16);
        }
    }
    w.f32(b.battery.as_ref().map_or(0., |battery| battery.ready));
    w.u8(b.stone.is_some() as u8);
    if let Some(stone) = b.stone {
        w.vec3(stone.from);
        w.vec3(stone.target);
        w.f32(stone.launched);
        w.u8(stone.heavy as u8);
    }
    w.u16(b.projectiles.len().min(1024) as u16);
    for p in b.projectiles.iter().take(1024) {
        w.vec3(p.pos);
        w.vec3(p.vel);
        w.u16(p.owner as u16);
        w.u8(p.bolt as u8);
        w.f32(p.age);
    }
    let feed: Vec<&KillEntry> = b.kill_feed.iter().rev().take(6).collect();
    w.u8(feed.len() as u8);
    for e in feed.into_iter().rev() {
        match &e.killer {
            Some((name, team)) => {
                w.u8(team_code(Some(*team)));
                w.str(name);
            }
            None => w.u8(0),
        }
        w.u8(team_code(Some(e.victim.1)));
        w.str(&e.victim.0);
        w.str(e.weapon);
        w.u8(e.headshot as u8);
        w.f32(e.time);
    }
    w.u16(events.len().min(4096) as u16);
    for e in events.iter().take(4096) {
        put_event(&mut w, e);
    }
    if slow {
        for s in &b.soldiers {
            w.str(&s.persona.name);
            w.u32(s.persona.look);
        }
        let start = b.corpses.len().saturating_sub(MAX_CORPSES_SENT);
        w.u16((b.corpses.len() - start) as u16);
        for c in &b.corpses[start..] {
            w.u8(team_code(Some(c.team)));
            w.u8(class_code(c.class));
            w.u32(c.look);
            w.vec3(c.pos);
            w.f32(c.yaw);
            w.vec3_small(c.fall);
            w.f32(c.died_at);
            w.u8(c.horse as u8);
        }
    }
    w.0
}

/// Overwrites `b`'s moving state with a snapshot from the host. `b` must have been built from
/// the snapshot's [`MatchInfo`] (see [`peek`]); `me` is the local person's game-server player
/// id, whose soldier becomes `b.player`.
pub fn apply_snapshot(b: &mut Battle, bytes: &[u8], me: Option<u32>) -> Result<Applied, WireError> {
    let mut r = Reader::new(bytes);
    r.version()?;
    let tick = r.u64()?;
    let slow = r.u8()? != 0;
    let map = *MapId::ALL
        .get(r.u8()? as usize)
        .ok_or(WireError::Bad("map"))?;
    let army_size = r.u16()?;
    let seed = r.u64()?;
    if map != b.config.map || army_size as usize != b.config.army_size || seed != b.config.seed {
        return Err(WireError::Bad("match (another battle)"));
    }
    b.hour = *crate::maps::Hour::ALL
        .get(r.u8()? as usize)
        .ok_or(WireError::Bad("hour"))?;
    b.time = r.f32()?;
    for t in 0..2 {
        b.tickets[t] = r.i32()?;
        b.start_tickets[t] = r.i32()?;
        b.next_wave[t] = r.f32()?;
        b.stats[t] = TeamStats {
            kills: r.u32()?,
            deaths: r.u32()?,
            captures: r.u32()?,
        };
    }
    b.winner = team_of(r.u8()?)?;
    let np = r.u8()? as usize;
    if np != b.points.len() {
        return Err(WireError::Bad("banner count"));
    }
    for p in &mut b.points {
        p.owner = team_of(r.u8()?)?;
        p.progress = r.i16()? as f32 / 32767.0;
        p.counts = [r.u8()? as u32, r.u8()? as u32];
    }
    let nh = r.u8()? as usize;
    let mut humans = Vec::with_capacity(nh);
    for _ in 0..nh {
        humans.push(Human {
            player_id: r.u32()?,
            soldier: r.u16()?,
        });
    }
    let n = r.u16()? as usize;
    if n != b.soldiers.len() {
        return Err(WireError::Bad("soldier count"));
    }
    if let Some(h) = me.and_then(|me| humans.iter().find(|h| h.player_id == me))
        && (h.soldier as usize) < n
    {
        b.player = h.soldier as usize;
    }
    for mut s in &mut b.soldiers {
        use crate::ai::Order;
        let flags = r.u8()?;
        let class = class_of(r.u8()?)?;
        let kills = r.u16()? as u32;
        let deaths = r.u16()? as u32;
        if class_info(class).team != s.role.team {
            return Err(WireError::Bad("class of the other side"));
        }
        s.role.class = class;
        s.role.is_player = flags & 8 != 0;
        *s.record = Record {
            kills,
            deaths,
            captures: if s.role.is_player { r.u16()? } else { 0 },
        };
        let order = flags >> 6;
        if order != 0 {
            s.brain.leader = r.u16()? as usize;
            if s.brain.leader >= n {
                return Err(WireError::Bad("order leader"));
            }
        }
        s.brain.order = match order {
            1 => Some(Order::FollowMe),
            2 => Some(Order::Hold(Vec2::new(r.f32()?, r.f32()?))),
            3 => Some(Order::Charge),
            _ => None,
        };
        s.vitals.alive = flags & 1 != 0;
        if !s.vitals.alive {
            s.saddle.mount = None;
            continue;
        }
        let pos = r.vec3()?;
        let vel = r.vec3_small()?;
        let yaw = r.f32()?;
        let m = &mut *s.motion;
        let seen = s.vitals.age > 0.0;
        m.prev_pos = if seen { m.pos } else { pos };
        m.prev_yaw = if seen { m.yaw } else { yaw };
        // Teleports (deploying) are not interpolated.
        if (m.prev_pos - pos).length() > 6.0 {
            m.prev_pos = pos;
            m.prev_yaw = yaw;
        }
        m.pos = pos;
        m.vel = vel;
        m.yaw = yaw;
        m.grounded = flags & 4 != 0;
        m.pitch = r.i16()? as f32 / 10000.0;
        s.vitals.age = s.vitals.age.max(0.001);
        s.vitals.health = r.u16()? as f32 / 10.0;
        s.hands.action = get_action(&mut r)?;
        s.quiver.ammo = r.u8()? as u32;
        m.gait = advance_phase(m.gait, r.u16()? as f32 / 65535.0);
        s.vitals.hurt_t = r.u8()? as f32 / 20.0;
        s.vitals.shield_hp = r.u16()? as f32;
        s.hands.breath = f32::from(r.u8()?) / 255.0;
        s.hands.riposte = f32::from(r.u8()?) / 100.0;
        s.hands.wield = if flags & 16 != 0 {
            Wield::Ranged
        } else {
            Wield::Melee
        };
        s.quiver.loaded = flags & 32 != 0;
        s.saddle.mount = if flags & 2 != 0 {
            let heading = r.f32()?;
            let speed = r.i16()? as f32 / 100.0;
            let health = r.u16()? as f32;
            let gait = r.u16()? as f32 / 65535.0;
            let old = s.saddle.mount.map(|m| (m.gait, m.trample_t));
            let (before, trample_t) = old.unwrap_or((0.0, 0.0));
            Some(Mount {
                health,
                heading,
                speed,
                trample_t,
                gait: advance_phase(before, gait),
            })
        } else {
            None
        };
    }
    let ready = r.f32()?;
    if let Some(battery) = &mut b.battery {
        battery.ready = ready;
    }
    b.stone = if r.u8()? != 0 {
        Some(crate::siege::Stone {
            from: r.vec3()?,
            target: r.vec3()?,
            launched: r.f32()?,
            heavy: r.u8()? != 0,
        })
    } else {
        None
    };
    let nproj = r.u16()? as usize;
    b.projectiles.clear();
    for _ in 0..nproj {
        let pos = r.vec3()?;
        let vel = r.vec3()?;
        let owner = r.u16()? as usize;
        if owner >= n {
            return Err(WireError::Bad("missile owner"));
        }
        let bolt = r.u8()? != 0;
        let age = r.f32()?;
        b.projectiles.push(Projectile {
            pos,
            vel,
            owner,
            team: b.soldiers.at(owner).role.team,
            damage: 0.0,
            launch_speed: vel.length(),
            bolt,
            age,
        });
    }
    let nfeed = r.u8()? as usize;
    let mut feed = Vec::with_capacity(nfeed);
    let local_name = b.player().persona.name.clone();
    for _ in 0..nfeed {
        let killer = match team_of(r.u8()?)? {
            Some(team) => Some((r.str()?.to_string(), team)),
            None => None,
        };
        let vteam = team_of(r.u8()?)?.ok_or(WireError::Bad("team"))?;
        let victim = (r.str()?.to_string(), vteam);
        let weapon = intern(r.str()?);
        let headshot = r.u8()? != 0;
        let time = r.f32()?;
        feed.push(KillEntry {
            by_player: killer.as_ref().is_some_and(|k| k.0 == local_name),
            of_player: victim.0 == local_name,
            killer,
            victim,
            weapon,
            headshot,
            time,
        });
    }
    b.kill_feed = feed;
    let nev = r.u16()? as usize;
    let mut events = Vec::with_capacity(nev);
    for _ in 0..nev {
        events.push(get_event(&mut r, n, np)?);
    }
    if slow {
        for mut s in &mut b.soldiers {
            let name = r.str()?;
            if s.persona.name != name {
                s.persona.name = name.to_string();
            }
            s.persona.look = r.u32()?;
        }
        let nc = r.u16()? as usize;
        let mut corpses = Vec::with_capacity(nc);
        for _ in 0..nc {
            let team = team_of(r.u8()?)?.ok_or(WireError::Bad("team"))?;
            corpses.push(Corpse {
                team,
                class: class_of(r.u8()?)?,
                look: r.u32()?,
                pos: r.vec3()?,
                yaw: r.f32()?,
                fall: r.vec3_small()?,
                died_at: r.f32()?,
                horse: r.u8()? != 0,
            });
        }
        b.corpses = corpses;
    }
    if r.at != bytes.len() {
        return Err(WireError::Bad("snapshot (trailing bytes)"));
    }
    Ok(Applied {
        tick,
        humans,
        events,
    })
}

/// A gait phase (in cycles) moved on to the fraction `fract` the host sent, always forward.
fn advance_phase(phase: f32, fract: f32) -> f32 {
    let phase = if phase.is_finite() {
        phase % 1024.0
    } else {
        0.0
    };
    phase + (fract - phase.rem_euclid(1.0)).rem_euclid(1.0)
}

/// The index of `team` in arrays of two, re-exported for wire users.
pub fn side(team: Team) -> usize {
    team_index(team)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::soldier::Controls;

    #[test]
    fn inputs_survive_the_wire() {
        let input = Input {
            controls: Controls {
                yaw: 1.25,
                pitch: -0.3,
                movement: Vec2::new(0.0, 1.0),
                sprint: true,
                attack: true,
                attack_dir: Some(AttackDir::Slash(Side::from_degrees(217.5))),
                block_dir: Some(Side::LEFT),
                ..Controls::default()
            },
            kicks: 7,
            switches: 250,
            order: Some((3, OrderKind::Hold)),
            spawn: Some((Class::Ghulam, 2)),
            team: Some(Team::Saracens),
            name: "Usama ibn Munqidh".into(),
        };
        let back = decode_input(&encode_input(&input)).unwrap();
        assert_eq!(back.controls.yaw, 1.25);
        assert!((back.controls.movement.y - 1.0).abs() < 0.01);
        assert_eq!(back.controls.attack_dir, input.controls.attack_dir);
        assert_eq!(back.controls.block_dir, Some(Side::LEFT));
        assert!(back.controls.sprint && back.controls.attack && !back.controls.block);
        assert_eq!(
            (back.kicks, back.switches, back.order),
            (7, 250, input.order)
        );
        assert_eq!(back.spawn, input.spawn);
        assert_eq!(back.team, input.team);
        assert_eq!(back.name, input.name);
        assert!(decode_input(&[9, 1, 2]).is_err());
        assert!(decode_input(&encode_input(&input)[..10]).is_err());
    }

    #[test]
    fn parry_feedback_survives_the_network() {
        let mut b = Battle::new(BattleConfig::default());
        let parry = Event::Blocked {
            attacker: 1,
            defender: 0,
            pos: Vec3::ZERO,
            shield: false,
            parry: true,
            broken: false,
        };
        let bytes = encode_snapshot(&b, 1, &[], &[parry]);
        let applied = apply_snapshot(&mut b, &bytes, None).unwrap();
        assert!(matches!(
            applied.events.as_slice(),
            [Event::Blocked {
                shield: false,
                parry: true,
                ..
            }]
        ));
    }

    /// A client's mirror of a battle, fed only snapshots, matches the host's.
    #[test]
    fn a_mirror_follows_the_host() {
        let config = BattleConfig {
            map: MapId::Arsuf,
            army_size: 12,
            seed: 41,
            ..BattleConfig::default()
        };
        let mut host = Battle::new(config);
        host.autopilot = true;
        let info = MatchInfo::of(&host);
        let mut mirror = Battle::new(info.config());
        let humans = [Human {
            player_id: 5,
            soldier: 3,
        }];
        let mut events = Vec::new();
        let mut seen_events = 0;
        for tick in 1..=200u64 {
            for _ in 0..BATTLE_TICKS_PER_NET_TICK {
                host.tick();
                events.append(&mut host.events);
            }
            let bytes = encode_snapshot(&host, tick, &humans, &events);
            assert_eq!(peek(&bytes).unwrap(), (tick, info));
            let applied = apply_snapshot(&mut mirror, &bytes, Some(5)).unwrap();
            assert_eq!(applied.events.len(), events.len());
            seen_events += applied.events.len();
            events.clear();
        }
        assert!(seen_events > 0);
        assert_eq!(mirror.player, 3);
        assert_eq!(mirror.tickets, host.tickets);
        for (a, b) in mirror.soldiers.iter().zip(&host.soldiers) {
            assert_eq!(a.vitals.alive, b.vitals.alive);
            assert_eq!(a.role.class, b.role.class);
            if a.vitals.alive {
                assert!((a.motion.pos - b.motion.pos).length() < 1e-4);
            }
        }
        for (a, b) in mirror.points.iter().zip(&host.points) {
            assert_eq!(a.owner, b.owner);
        }
        // Tick 200 is slow: names and the fallen came along.
        let name = |b: &Battle| b.soldiers.at(0).persona.name.clone();
        assert_eq!(name(&mirror), name(&host));
        assert_eq!(
            mirror.corpses.len(),
            host.corpses.len().min(MAX_CORPSES_SENT)
        );
        // Another battle's snapshot is refused.
        let other = Battle::new(BattleConfig { seed: 42, ..config });
        assert!(apply_snapshot(&mut mirror, &encode_snapshot(&other, 1, &[], &[]), None).is_err());
    }
}

#[test]
fn new_mounts_and_siege_fire_reach_the_mirror() {
    let mut b = Battle::new(BattleConfig {
        map: MapId::Beirut,
        ..Default::default()
    });
    let i = b
        .soldiers
        .iter()
        .position(|s| s.role.class == Class::CamelArcher)
        .unwrap();
    let stone = crate::siege::Stone {
        from: Vec3::Y,
        target: Vec3::X,
        launched: 0.,
        heavy: true,
    };
    b.stone = Some(stone);
    let bytes = encode_snapshot(&b, 1, &[], &[Event::StoneImpact { pos: Vec3::ZERO }]);
    b.stone = None;
    b.soldiers.at_mut(i).role.class = Class::Archer;
    let applied = apply_snapshot(&mut b, &bytes, None).unwrap();
    assert_eq!(b.stone, Some(stone));
    assert_eq!(b.soldiers.at(i).role.class, Class::CamelArcher);
    assert_eq!(
        b.soldiers.at(i).saddle.mount.unwrap().health,
        Class::CamelArcher.mount_health()
    );
    assert!(matches!(
        applied.events.as_slice(),
        [Event::StoneImpact { .. }]
    ));
}

#[test]
fn command_and_light_reach_late_joiners_and_orders_clear() {
    use crate::ai::Order;
    use crate::maps::Hour;
    let mut host = Battle::new(BattleConfig::default());
    let mut mirror = Battle::new(host.config);
    host.hour = Hour::Cycle;
    host.time = 950.;
    host.soldiers.at_mut(host.player).record.captures = 3;
    host.soldiers.at_mut(1).vitals.alive = true;
    host.soldiers.at_mut(1).brain.leader = host.player;
    for order in [
        Some(Order::Hold(Vec2::new(1., -8.))),
        Some(Order::Charge),
        Some(Order::FollowMe),
        None,
    ] {
        host.soldiers.at_mut(1).brain.order = order;
        let bytes = encode_snapshot(&host, 1, &[], &[]);
        apply_snapshot(&mut mirror, &bytes, None).unwrap();
        assert_eq!(mirror.hour, Hour::Cycle);
        assert_eq!(mirror.time, host.time);
        assert_eq!(mirror.player().command().capacity, 20);
        assert_eq!(mirror.following(), order.map(|o| (o, 1)));
    }
}
