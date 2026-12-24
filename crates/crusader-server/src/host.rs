//! A crusader battle as a game-server match. People join by taking a soldier from a bot
//! ([`Battle::claim_human`]); each command is one network tick of their input
//! ([`crusader_sim::wire::decode_input`]); every network tick advances the battle
//! [`BATTLE_TICKS_PER_NET_TICK`] ticks and goes out to everyone as one shared snapshot. When a
//! battle is decided, the next field of the rotation is fought after a pause, and everyone keeps
//! their seat.

use std::collections::BTreeMap;

use game_server::{GameSimulation, PlayerId, SimulationError, SimulationSnapshot};

use crusader_sim::ai::Order;
use crusader_sim::battle::Event;
use crusader_sim::maps::MapId;
use crusader_sim::soldier::Controls;
use crusader_sim::wire::{
    BATTLE_TICKS_PER_NET_TICK, Human, Input, MAX_NAME, NET_TICK_HZ, OrderKind, decode_input,
    encode_snapshot,
};
use crusader_sim::{Battle, BattleConfig, Team};

/// Seconds between a battle's end and the next one.
pub const INTERMISSION: f32 = 15.0;
/// The most people one battle takes.
pub const MAX_PEOPLE: usize = 64;

/// How many soldiers an army may have in the field.
pub const ARMY_SIZES: std::ops::RangeInclusive<usize> = 2..=200;

/// Network ticks without a word from a person before their soldier lets go of the controls.
const SILENCE: u16 = NET_TICK_HZ;

/// How a hosted battle is set up.
#[derive(Clone, Debug, PartialEq)]
pub struct Rules {
    /// The fields fought in turn (at least one).
    pub maps: Vec<MapId>,
    /// Soldiers per army in the field, people and bots together.
    pub army_size: usize,
    /// How well the bots fight, 0..1.
    pub difficulty: f32,
    pub seed: u64,
    pub hour: crusader_sim::maps::Hour,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            maps: MapId::ALL.to_vec(),
            army_size: 40,
            difficulty: 0.4,
            seed: 1,
            hour: crusader_sim::maps::Hour::Cycle,
        }
    }
}

/// A person's seat in the battle.
#[derive(Clone, Debug)]
struct Seat {
    soldier: usize,
    name: String,
    /// The last press counters seen, and presses waiting for the next battle tick.
    kicks: Option<u8>,
    switches: Option<u8>,
    order: Option<u8>,
    kick: bool,
    switch: bool,
    /// Network ticks since anything was heard from them.
    silent: u16,
}

pub struct BattleHost {
    rules: Rules,
    /// Which of `rules.maps` is being fought.
    round: usize,
    battle: Battle,
    tick: u64,
    seats: BTreeMap<PlayerId, Seat>,
    /// The events of the last network tick, for its snapshot.
    events: Vec<Event>,
    ended_for: f32,
}

fn failed(message: impl Into<String>) -> SimulationError {
    SimulationError::new(message)
}

fn new_battle(rules: &Rules, round: usize) -> Battle {
    let map = rules.maps[round % rules.maps.len()];
    let mut b = Battle::new(BattleConfig {
        map,
        army_size: rules.army_size,
        player_team: Team::Crusaders,
        difficulty: rules.difficulty,
        seed: rules.seed.wrapping_add(round as u64 * 7919),
    });
    // Nobody sits at this end of the wire: the "player" soldier is a bot like the rest.
    b.hour = rules.hour;
    b.autopilot = true;
    b.soldiers.at_mut(b.player).seat.human = true;
    b.release_human(b.player);
    b
}

/// A name a person may bear: printable, trimmed, at most [`MAX_NAME`] characters.
fn clean_name(name: &str) -> Option<String> {
    let name: String = name
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect();
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

impl BattleHost {
    pub fn new(rules: Rules) -> Result<Self, SimulationError> {
        if rules.maps.is_empty() {
            return Err(failed("no field to fight on"));
        }
        if !ARMY_SIZES.contains(&rules.army_size) {
            return Err(failed(format!(
                "armies of {} to {} soldiers",
                ARMY_SIZES.start(),
                ARMY_SIZES.end()
            )));
        }
        let battle = new_battle(&rules, 0);
        Ok(Self {
            rules,
            round: 0,
            battle,
            tick: 0,
            seats: BTreeMap::new(),
            events: Vec::new(),
            ended_for: 0.0,
        })
    }

    pub fn battle(&self) -> &Battle {
        &self.battle
    }

    pub fn people(&self) -> usize {
        self.seats.len()
    }

    /// The side with fewer people (the Cross when even).
    fn lighter_side(&self) -> Team {
        let on = |t: Team| {
            self.seats
                .values()
                .filter(|s| self.battle.soldiers.at(s.soldier).role.team == t)
                .count()
        };
        if on(Team::Saracens) < on(Team::Crusaders) {
            Team::Saracens
        } else {
            Team::Crusaders
        }
    }

    fn humans(&self) -> Vec<Human> {
        self.seats
            .iter()
            .map(|(id, s)| Human {
                player_id: *id,
                soldier: s.soldier as u16,
            })
            .collect()
    }

    /// The next battle of the rotation, everyone seated again on the side they fought for.
    fn next_battle(&mut self) {
        let sides: Vec<(PlayerId, Team)> = self
            .seats
            .iter()
            .map(|(id, s)| (*id, self.battle.soldiers.at(s.soldier).role.team))
            .collect();
        self.round += 1;
        self.battle = new_battle(&self.rules, self.round);
        self.ended_for = 0.0;
        for (id, team) in sides {
            let soldier = self
                .battle
                .claim_human(team)
                .or_else(|| self.battle.claim_human(team.enemy()));
            match soldier {
                Some(soldier) => {
                    let seat = self.seats.get_mut(&id).expect("a seated person");
                    seat.soldier = soldier;
                    self.battle.soldiers.at_mut(soldier).persona.name = seat.name.clone();
                }
                None => {
                    self.seats.remove(&id);
                }
            }
        }
    }

    fn apply(&mut self, player_id: PlayerId, input: Input) -> Result<(), SimulationError> {
        let seat = self
            .seats
            .get(&player_id)
            .ok_or_else(|| failed("no seat"))?
            .clone();
        let mut soldier = seat.soldier;
        // A change of side while waiting to deploy.
        let now = self.battle.soldiers.at(soldier);
        let respawn_at = now.vitals.respawn_at;
        if let Some(team) = input.team
            && team != now.role.team
            && !now.vitals.alive
        {
            // With every soldier over there taken he stays who he is.
            if let Some(s) = self.battle.claim_human(team) {
                // The wait after a fall goes with the person.
                self.battle.soldiers.at_mut(s).vitals.respawn_at = respawn_at;
                self.battle.release_human(soldier);
                soldier = s;
            }
        }
        let seat = self.seats.get_mut(&player_id).expect("seated");
        seat.soldier = soldier;
        seat.silent = 0;
        if let Some(name) = clean_name(&input.name) {
            seat.name = name;
        }
        self.battle.soldiers.at_mut(soldier).persona.name = seat.name.clone();
        if seat.kicks.is_some_and(|k| k != input.kicks) {
            seat.kick = true;
        }
        if seat.switches.is_some_and(|k| k != input.switches) {
            seat.switch = true;
        }
        seat.kicks = Some(input.kicks);
        seat.switches = Some(input.switches);
        let order = match input.order {
            Some((n, kind)) if seat.order.is_some_and(|o| o != n) => Some(kind),
            _ => None,
        };
        seat.order = Some(input.order.map(|(n, _)| n).unwrap_or(0));
        self.battle.soldiers.at_mut(soldier).seat.controls = input.controls;
        if let Some(kind) = order {
            match kind {
                OrderKind::FireEngine => self.battle.fire_engine(soldier, input.controls.yaw),
                OrderKind::FollowMe => {
                    self.battle.order_by(soldier, Order::FollowMe);
                }
                OrderKind::Hold => {
                    self.battle.order_by(soldier, Order::Hold(glam::Vec2::ZERO));
                }
                OrderKind::Charge => {
                    self.battle.order_by(soldier, Order::Charge);
                }
            }
        }
        if let Some((class, choice)) = input.spawn {
            let s = self.battle.soldiers.at(soldier);
            // The same wait for everyone between falling and deploying again, and only the
            // classes of their own side.
            if !s.vitals.alive
                && crusader_sim::soldier::class_info(class).team == s.role.team
                && self.battle.time >= s.vitals.respawn_at - 2.0
            {
                self.battle.spawn_as(soldier, class, choice as usize);
            }
        }
        Ok(())
    }
}

impl GameSimulation for BattleHost {
    fn tick_hz(&self) -> u16 {
        NET_TICK_HZ
    }

    fn max_players(&self) -> usize {
        (self.rules.army_size * 2).min(MAX_PEOPLE)
    }

    fn current_tick(&self) -> u64 {
        self.tick
    }

    fn add_player(&mut self, player_id: PlayerId) -> Result<(), SimulationError> {
        if self.seats.contains_key(&player_id) {
            return Ok(());
        }
        let side = self.lighter_side();
        let soldier = self
            .battle
            .claim_human(side)
            .or_else(|| self.battle.claim_human(side.enemy()))
            .ok_or_else(|| failed("every soldier is taken"))?;
        let name = format!("Soldier {player_id}");
        self.battle.soldiers.at_mut(soldier).persona.name = name.clone();
        self.seats.insert(
            player_id,
            Seat {
                soldier,
                name,
                kicks: None,
                switches: None,
                order: None,
                kick: false,
                switch: false,
                silent: 0,
            },
        );
        Ok(())
    }

    fn remove_player(&mut self, player_id: PlayerId) -> bool {
        match self.seats.remove(&player_id) {
            Some(seat) => {
                self.battle.release_human(seat.soldier);
                true
            }
            None => false,
        }
    }

    fn apply_command(
        &mut self,
        player_id: PlayerId,
        _sequence: u32,
        payload: &[u8],
    ) -> Result<(), SimulationError> {
        let input = decode_input(payload).map_err(|e| failed(e.to_string()))?;
        self.apply(player_id, input)
    }

    fn advance_tick(&mut self) -> Result<(), SimulationError> {
        self.events.clear();
        for seat in self.seats.values_mut() {
            seat.silent = seat.silent.saturating_add(1);
            if seat.silent > SILENCE {
                // Out of touch he stands where he is, whatever keys were down last.
                let c = &mut self.battle.soldiers.at_mut(seat.soldier).seat.controls;
                *c = Controls {
                    yaw: c.yaw,
                    pitch: c.pitch,
                    ..Controls::default()
                };
            }
        }
        for k in 0..BATTLE_TICKS_PER_NET_TICK {
            for seat in self.seats.values_mut() {
                let c = &mut self.battle.soldiers.at_mut(seat.soldier).seat.controls;
                c.kick = k == 0 && std::mem::take(&mut seat.kick);
                c.switch_weapon = k == 0 && std::mem::take(&mut seat.switch);
            }
            self.battle.tick();
            self.events.append(&mut self.battle.events);
        }
        if self.battle.winner.is_some() {
            self.ended_for += BATTLE_TICKS_PER_NET_TICK as f32 * crusader_sim::battle::TICK;
            if self.ended_for >= INTERMISSION {
                self.next_battle();
            }
        }
        self.tick += 1;
        Ok(())
    }

    fn snapshot(&self) -> Result<SimulationSnapshot, SimulationError> {
        Ok(SimulationSnapshot::new(
            self.tick,
            encode_snapshot(&self.battle, self.tick, &self.humans(), &self.events),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crusader_sim::soldier::Class;
    use crusader_sim::wire::{apply_snapshot, encode_input, peek};
    use game_server::{MatchRuntime, RECONNECT_TOKEN_BYTES, ReconnectToken};

    fn small() -> Rules {
        Rules {
            maps: vec![MapId::Arsuf, MapId::Hattin],
            army_size: 10,
            difficulty: 0.4,
            seed: 3,
            ..Rules::default()
        }
    }

    #[test]
    fn the_host_checks_range_and_fires_once_for_a_repeated_engine_command() {
        let mut host = BattleHost::new(Rules {
            maps: vec![MapId::Acre],
            ..small()
        })
        .unwrap();
        host.add_player(9).unwrap();
        let i = host.seats[&9].soldier;
        let mut input = Input {
            spawn: Some((Class::Knight, 0)),
            ..Default::default()
        };
        host.apply_command(9, 1, &encode_input(&input)).unwrap();
        let engine = host
            .battle
            .layout
            .props
            .iter()
            .find(|p| p.kind == crusader_sim::layout::PropKind::Trebuchet)
            .unwrap()
            .pos;
        let delta = engine - host.battle.points[1].pos;
        input.controls.yaw = delta.x.atan2(delta.z);
        input.spawn = None;
        input.order = Some((1, OrderKind::FireEngine));
        host.battle.soldiers.at_mut(i).motion.pos = engine + glam::Vec3::X * 12.;
        host.apply_command(9, 2, &encode_input(&input)).unwrap();
        assert!(host.battle.stone.is_none());
        host.battle.soldiers.at_mut(i).motion.pos = engine;
        input.order = Some((2, OrderKind::FireEngine));
        let bytes = encode_input(&input);
        host.apply_command(9, 3, &bytes).unwrap();
        assert!(host.battle.stone.take().unwrap().heavy);
        host.battle.time += 20.;
        host.apply_command(9, 4, &bytes).unwrap();
        assert!(host.battle.stone.is_none());
    }

    #[test]
    fn two_people_join_deploy_and_are_mirrored() {
        let mut runtime = MatchRuntime::new(BattleHost::new(small()).unwrap(), 300);
        let a = runtime
            .admit(ReconnectToken([1; RECONNECT_TOKEN_BYTES]))
            .unwrap();
        let b = runtime
            .admit(ReconnectToken([2; RECONNECT_TOKEN_BYTES]))
            .unwrap();
        let mut sequence = 0;
        let mut send = |runtime: &mut MatchRuntime<BattleHost>,
                        who: &game_server::SessionLease,
                        input: &Input| {
            sequence += 1;
            runtime
                .submit_command(
                    who.player_id,
                    who.connection_epoch,
                    sequence,
                    &encode_input(input),
                )
                .unwrap();
        };
        let mut wants = Input {
            name: "Baldwin".into(),
            spawn: Some((Class::Knight, 0)),
            ..Input::default()
        };
        let saladin = Input {
            name: "Saladin".into(),
            spawn: Some((Class::Mamluk, 0)),
            ..Input::default()
        };
        for _ in 0..60 {
            send(&mut runtime, &a, &wants);
            send(&mut runtime, &b, &saladin);
            runtime.advance_tick().unwrap();
        }
        let snapshot = runtime.snapshot().unwrap();
        let (_, info) = peek(&snapshot.payload).unwrap();
        let mut mirror = Battle::new(info.config());
        let applied = apply_snapshot(&mut mirror, &snapshot.payload, Some(a.player_id)).unwrap();
        assert_eq!(applied.humans.len(), 2);
        let me = mirror.player();
        assert!(me.role.is_player && me.vitals.alive, "deployed");
        assert_eq!(me.role.team, Team::Crusaders);
        assert_eq!(me.role.class, Class::Knight);
        let theirs = applied
            .humans
            .iter()
            .find(|h| h.player_id == b.player_id)
            .unwrap();
        assert_eq!(
            mirror.soldiers.at(theirs.soldier as usize).role.team,
            Team::Saracens,
            "sides balance"
        );

        // Walking forward moves the soldier on the host.
        let on_host = |runtime: &MatchRuntime<BattleHost>| {
            let s = runtime.simulation().battle().soldiers.at(mirror.player);
            (s.motion.pos, s.persona.name.clone())
        };
        let (start, _) = on_host(&runtime);
        wants.controls = Controls {
            movement: glam::Vec2::Y,
            yaw: me.motion.yaw,
            ..Controls::default()
        };
        for _ in 0..40 {
            send(&mut runtime, &a, &wants);
            runtime.advance_tick().unwrap();
        }
        let (now, name) = on_host(&runtime);
        assert!(
            (now - start).length() > 3.0,
            "moved {:.1} m",
            (now - start).length()
        );
        assert_eq!(name, "Baldwin");

        assert!(runtime.disconnect(a.player_id, a.connection_epoch));
    }

    #[test]
    fn changing_sides_neither_shortens_the_wait_nor_leaves_a_namesake() {
        let mut host = BattleHost::new(small()).unwrap();
        host.add_player(9).unwrap();
        let mut input = Input {
            name: "Baldwin".into(),
            spawn: Some((Class::Knight, 0)),
            ..Input::default()
        };
        host.apply(9, input.clone()).unwrap();
        let fallen = host.seats[&9].soldier;
        let mut s = host.battle.soldiers.at_mut(fallen);
        assert!(s.vitals.alive, "nobody waits to begin");
        s.vitals.alive = false;
        s.record.deaths = 1;
        s.vitals.respawn_at = host.battle.time + 5.0;
        input.team = Some(Team::Saracens);
        input.spawn = Some((Class::Mamluk, 0));
        host.apply(9, input.clone()).unwrap();
        let soldier = host.seats[&9].soldier;
        let s = host.battle.soldiers.at(soldier);
        assert_eq!(s.role.team, Team::Saracens);
        assert!(!s.vitals.alive, "he still waits");
        let named = |h: &BattleHost| {
            let all = h.battle.soldiers.iter();
            all.filter(|s| s.persona.name == "Baldwin").count()
        };
        assert_eq!(named(&host), 1);
        host.battle.time += 3.1;
        host.apply(9, input).unwrap();
        assert!(host.battle.soldiers.at(soldier).vitals.alive);
        host.remove_player(9);
        assert_eq!(named(&host), 0);
    }

    #[test]
    fn a_full_side_leaves_a_person_the_soldier_he_has() {
        let mut host = BattleHost::new(small()).unwrap();
        host.add_player(9).unwrap();
        for mut s in &mut host.battle.soldiers {
            s.seat.human |= s.role.team == Team::Saracens;
        }
        let soldier = host.seats[&9].soldier;
        host.battle.soldiers.at_mut(soldier).record.deaths = 4;
        let input = Input {
            team: Some(Team::Saracens),
            ..Input::default()
        };
        host.apply(9, input).unwrap();
        assert_eq!(host.seats[&9].soldier, soldier);
        assert_eq!(host.battle.soldiers.at(soldier).record.deaths, 4);
    }

    #[test]
    fn a_person_who_drops_out_lets_go_of_the_controls() {
        let mut host = BattleHost::new(small()).unwrap();
        host.add_player(9).unwrap();
        let soldier = host.seats[&9].soldier;
        let input = Input {
            spawn: Some((Class::Knight, 0)),
            controls: Controls {
                movement: glam::Vec2::Y,
                yaw: 1.0,
                sprint: true,
                attack: true,
                ..Controls::default()
            },
            ..Input::default()
        };
        host.apply(9, input).unwrap();
        for _ in 0..NET_TICK_HZ {
            host.advance_tick().unwrap();
        }
        let controls = |h: &BattleHost| h.battle.soldiers.at(soldier).seat.controls;
        assert!(controls(&host).attack, "a short gap");
        for _ in 0..NET_TICK_HZ {
            host.advance_tick().unwrap();
        }
        let c = controls(&host);
        assert_eq!(
            (c.movement, c.sprint, c.attack),
            (glam::Vec2::ZERO, false, false)
        );
        assert_eq!(c.yaw, 1.0);
        assert_eq!(host.people(), 1, "the seat is kept");
    }

    #[test]
    fn every_soldier_of_a_hosted_battle_takes_the_field() {
        let mut host = BattleHost::new(small()).unwrap();
        let mut seen = vec![false; host.battle.soldiers.len()];
        for _ in 0..NET_TICK_HZ * 15 {
            host.advance_tick().unwrap();
            for (seen, s) in seen.iter_mut().zip(&host.battle.soldiers) {
                *seen |= s.vitals.alive;
            }
        }
        assert!(seen.iter().all(|s| *s), "{seen:?}");
        assert!(
            host.battle
                .soldiers
                .iter()
                .all(|s| !s.role.is_player && s.persona.name != "You")
        );
    }

    #[test]
    fn the_rotation_moves_on_after_a_decided_battle() {
        let mut host = BattleHost::new(small()).unwrap();
        host.add_player(9).unwrap();
        host.battle.tickets = [0, 50];
        let mut fields = vec![host.battle.config.map];
        for _ in 0..((INTERMISSION + 2.0) * NET_TICK_HZ as f32) as usize {
            host.advance_tick().unwrap();
            if *fields.last().unwrap() != host.battle.config.map {
                fields.push(host.battle.config.map);
            }
        }
        assert_eq!(fields, vec![MapId::Arsuf, MapId::Hattin]);
        assert_eq!(host.people(), 1, "the person keeps a seat");
        let soldier = host.seats[&9].soldier;
        assert!(host.battle.soldiers.at(soldier).seat.human);
        // Leaving hands the soldier back to a bot.
        assert!(host.remove_player(9));
        assert!(!host.battle.soldiers.at(soldier).seat.human);
        assert_eq!(host.people(), 0);
    }
}
