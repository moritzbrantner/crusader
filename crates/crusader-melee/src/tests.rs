use super::*;
use crate::fighter::{LIES, RISES};

fn duel(mode: Mode, gap: f32) -> Ring {
    let me = Fighter::new(
        KITS[0],
        0,
        Vec3::new(0.0, 0.0, gap * 0.5),
        0.0,
        Mind::new(Mode::Player, 0.0, 1),
    );
    let foe = Fighter::new(
        KITS[0],
        1,
        Vec3::new(0.0, 0.0, -gap * 0.5),
        std::f32::consts::PI,
        Mind::new(mode, 0.7, 2),
    );
    Ring::new(vec![me, foe], Tuning::default())
}

/// Winds up on `side`, lets go, and drags the mouse by `drag` a second across the swing.
fn blow(ring: &mut Ring, i: usize, side: Vec2, drag: Vec2) -> Vec<Event> {
    let mut path = vec![];
    for k in 0..130 {
        let f = &mut ring.fighters[i];
        let cutting = matches!(f.act, Act::Cut(_));
        f.controls = Controls {
            yaw: f.yaw,
            strike: k < 45,
            mouse: if k == 0 {
                side * 0.5
            } else if cutting {
                drag * TICK
            } else {
                Vec2::ZERO
            },
            ..Controls::default()
        };
        ring.tick();
        path.append(&mut ring.events);
    }
    path
}

fn guard(ring: &mut Ring, i: usize, side: Vec2, first: bool) {
    let f = &mut ring.fighters[i];
    f.controls = Controls {
        yaw: f.yaw,
        guard: true,
        mouse: if first { side * 0.8 } else { side * 0.1 },
        ..Controls::default()
    };
}

#[test]
fn cuts_land_from_every_side() {
    for k in 0..12 {
        let a = k as f32 / 12.0 * std::f32::consts::TAU;
        let mut ring = duel(Mode::Still, 1.25);
        let events = blow(&mut ring, 0, Vec2::from_angle(a), Vec2::ZERO);
        let hit = events.iter().find_map(|e| match e {
            Event::Hit { damage, speed, .. } => Some((*damage, *speed)),
            _ => None,
        });
        let (damage, speed) =
            hit.unwrap_or_else(|| panic!("a cut from {:.0}° misses", a.to_degrees()));
        // Some from below only find the forearm he holds before him, early in their arc.
        assert!(
            damage > 1.2,
            "from {:.0}°: {damage} at {speed} m/s",
            a.to_degrees()
        );
    }
}

/// A slash may come from anywhere round the circle: it goes off when it is let go, and the blade in
/// the hand keeps to the line.
#[test]
fn a_slash_goes_the_way_it_is_turned_all_round() {
    for name in ["Sword", "Mace and shield", "Great sword"] {
        let kit = KITS[army::kit_named(name)];
        for k in 0..24 {
            let mind = Mind::new(Mode::Player, 0.5, 1);
            let me = Fighter::new(kit, 0, Vec3::ZERO, 0.0, mind);
            let mut ring = Ring::new(vec![me], Tuning::default());
            let side = Vec2::from_angle(k as f32 / 24.0 * std::f32::consts::TAU);
            let (mut cut, mut late) = (0, 0.0);
            for t in 0..180 {
                ring.fighters[0].controls = Controls {
                    strike: t < 84,
                    mouse: side * 0.3,
                    ..Controls::default()
                };
                ring.tick();
                let f = &ring.fighters[0];
                if matches!(f.act, Act::Cut(c) if c.swept < c.front) {
                    cut += 1;
                    late += (f.turn() * f.blade).angle_between(f.body.point[0]);
                }
            }
            assert!(cut > 10, "{name} from {}°: no cut", k * 15);
            let late = late / cut as f32;
            // Two hands on one haft reach the ends of their wrists far to the left.
            let most = if kit.two_handed() { 0.52 } else { 0.25 };
            assert!(late < most, "{name} from {}°: {late:.2} late", k * 15);
        }
    }
}

/// The point's path through a swing from the right, as seen by the striker.
fn heights(drag: Vec2) -> Vec<f32> {
    let mut ring = duel(Mode::Still, 8.0);
    let mut out = vec![];
    for k in 0..130 {
        let f = &mut ring.fighters[0];
        let cutting = matches!(f.act, Act::Cut(_));
        f.controls = Controls {
            strike: k < 45,
            mouse: if k == 0 {
                Vec2::X * 0.5
            } else if cutting {
                drag * TICK
            } else {
                Vec2::ZERO
            },
            ..Controls::default()
        };
        ring.tick();
        if matches!(ring.fighters[0].act, Act::Cut(_)) {
            out.push(ring.fighters[0].arms[1].y);
        }
    }
    out
}

#[test]
fn the_mouse_bends_a_cut_up_or_down_and_drives_it() {
    let level = heights(Vec2::ZERO);
    let up = heights(Vec2::new(0.0, 5.0));
    let down = heights(Vec2::new(0.0, -5.0));
    let end = |v: &Vec<f32>| v[v.len() * 2 / 3];
    assert!(
        end(&up) > end(&level) + 0.15,
        "{} {}",
        end(&up),
        end(&level)
    );
    assert!(
        end(&down) < end(&level) - 0.15,
        "{} {}",
        end(&down),
        end(&level)
    );
    let driven = heights(Vec2::new(-8.0, 0.0));
    let dragged = heights(Vec2::new(6.0, 0.0));
    assert!(
        driven.len() < level.len(),
        "a blow pulled along lands sooner"
    );
    assert!(dragged.len() > level.len(), "a blow held back lands later");
}

fn against_guard(cut: Vec2, held: Vec2, raise_at: usize) -> Vec<Event> {
    let mut ring = duel(Mode::Player, 1.25);
    let mut events = vec![];
    for k in 0..110 {
        let f = &mut ring.fighters[0];
        f.controls = Controls {
            strike: k < 45,
            mouse: if k == 0 { cut * 0.5 } else { Vec2::ZERO },
            ..Controls::default()
        };
        if k >= raise_at {
            guard(&mut ring, 1, held, k == raise_at);
        }
        ring.tick();
        events.append(&mut ring.events);
    }
    events
}

#[test]
fn a_guard_stops_only_what_it_stands_in_the_way_of() {
    // A cut from the striker's right arrives on the defender's left.
    for (cut, right_guard, wrong_guard) in [
        (Vec2::X, Vec2::NEG_X, Vec2::X),
        (Vec2::NEG_X, Vec2::X, Vec2::NEG_X),
        (Vec2::Y, Vec2::Y, Vec2::X),
    ] {
        let good = against_guard(cut, right_guard, 0);
        assert!(
            good.iter()
                .any(|e| matches!(e, Event::Block { shield: false, .. })),
            "{cut}: {good:?}"
        );
        assert!(
            !good.iter().any(|e| matches!(e, Event::Hit { .. })),
            "{cut}: {good:?}"
        );
        let bad = against_guard(cut, wrong_guard, 0);
        assert!(
            bad.iter().any(|e| matches!(e, Event::Hit { .. })),
            "{cut}: {bad:?}"
        );
    }
}

#[test]
fn a_guard_raised_in_time_parries_and_opens_the_striker() {
    let events = against_guard(Vec2::X, Vec2::NEG_X, 57);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::Parry { by: 0, who: 1, .. })),
        "{events:?}"
    );
}

#[test]
fn sparring_partners_fight_a_varied_bout() {
    let mut ring = duel(Mode::Spars, 4.0);
    ring.fighters[0].mind.mode = Mode::Spars;
    ring.fighters[0].mind.skill = 0.7;
    let mut seen = [0; 5];
    for _ in 0..(120 * 120) {
        ring.tick();
        for e in ring.events.drain(..) {
            match e {
                Event::Hit { .. } => seen[0] += 1,
                Event::Block { .. } => seen[1] += 1,
                Event::Parry { .. } => seen[2] += 1,
                Event::Clash { .. } => seen[3] += 1,
                Event::Death { .. } => seen[4] += 1,
                _ => {}
            }
        }
        for f in &ring.fighters {
            assert!(f.hand.is_finite() && f.blade.is_finite() && f.body.joints.head.is_finite());
        }
    }
    println!("hits, blocks, parries, clashes, deaths in two minutes: {seen:?}");
    assert!(seen.iter().take(3).all(|&n| n > 3), "{seen:?}");
    assert!(seen[4] >= 2, "{seen:?}");
}

/// Holds the button for `ticks`; the foe guards toward `held` if given.
fn press(ticks: usize, held: Option<Vec2>, gap: f32) -> (Vec<Event>, bool) {
    let mut ring = duel(Mode::Player, gap);
    let (mut events, mut stabbed) = (vec![], false);
    for k in 0..200 {
        ring.fighters[0].controls = Controls {
            strike: k < ticks,
            ..Controls::default()
        };
        if let Some(side) = held {
            guard(&mut ring, 1, side, k == 0);
        }
        ring.tick();
        stabbed |= matches!(ring.fighters[0].act, Act::Cut(c) if c.thrust);
        events.append(&mut ring.events);
    }
    (events, stabbed)
}

fn wound(events: &[Event]) -> f32 {
    events
        .iter()
        .map(|e| match e {
            Event::Hit { damage, .. } => *damage,
            _ => 0.0,
        })
        .sum()
}

#[test]
fn a_tap_stabs_and_a_hold_slashes_harder_the_longer() {
    let (tap, stabbed) = press(6, None, 1.5);
    assert!(stabbed && wound(&tap) > 10.0, "{tap:?}");
    let (quick, stabbed) = press(45, None, 1.4);
    assert!(!stabbed && wound(&quick) > 10.0, "{quick:?}");
    let (full, _) = press(150, None, 1.4);
    assert!(full.iter().any(|e| matches!(e, Event::Charged { who: 0 })));
    assert!(
        wound(&full) > wound(&quick) * 1.25,
        "{} {}",
        wound(&full),
        wound(&quick)
    );
}

#[test]
fn a_guard_in_the_middle_stops_a_stab_and_one_at_the_side_does_not() {
    let (centre, _) = press(6, Some(Vec2::ZERO), 1.5);
    assert_eq!(wound(&centre), 0.0, "{centre:?}");
    assert!(
        centre
            .iter()
            .any(|e| matches!(e, Event::Block { .. } | Event::Parry { .. }))
    );
    for side in [Vec2::X, Vec2::NEG_X] {
        let (aside, _) = press(6, Some(side), 1.5);
        assert!(wound(&aside) > 10.0, "{side}: {aside:?}");
    }
}

#[test]
fn the_blade_goes_where_its_path_was_drawn() {
    let mut ring = duel(Mode::Still, 9.0);
    let mut drawn = vec![];
    let mut off = 0.0f32;
    for k in 0..130 {
        let f = &mut ring.fighters[0];
        f.controls = Controls {
            strike: k < 60,
            mouse: if k == 0 {
                Vec2::new(0.4, 0.3)
            } else {
                Vec2::ZERO
            },
            ..Controls::default()
        };
        ring.tick();
        let f = &ring.fighters[0];
        match f.act {
            Act::Wind { .. } => drawn = f.path(),
            // Past the crosshair the arm runs out as it likes.
            Act::Cut(c) if c.swept > 0.4 && c.swept < c.front + 0.5 => {
                let near = drawn
                    .windows(2)
                    .map(|w| nearest(w[0], w[1], f.arms[1], f.arms[1] + Vec3::Y * 1e-3).0);
                off = off.max(near.fold(f32::MAX, f32::min));
            }
            _ => {}
        }
    }
    assert!(
        !drawn.is_empty() && off < 0.1,
        "strays {off} m from the line shown"
    );
}

/// Mixed arms in two lines, or in a circle with everyone alone.
fn battle(n: usize, alone: bool, seed: u32) -> Ring {
    let fighters = (0..n)
        .map(|k| {
            let kit = KITS[(k * 5 + seed as usize) % KITS.len()];
            let a = k as f32 / n as f32 * std::f32::consts::TAU;
            let at = Vec3::new(a.sin(), 0.0, a.cos()) * 5.0;
            let team = if alone {
                k
            } else {
                usize::from(a > std::f32::consts::PI)
            };
            Fighter::new(
                kit,
                team,
                at,
                a,
                Mind::new(Mode::Spars, 0.6, k as u32 + seed * 7),
            )
        })
        .collect();
    let mut ring = Ring::new(fighters, Tuning::default());
    ring.revive = None;
    ring.half = 14.0;
    ring
}

#[test]
fn battles_of_every_weapon_end_with_one_side_standing() {
    for (n, alone, seed) in [
        (6, false, 1),
        (16, false, 2),
        (16, false, 3),
        (8, true, 4),
        (13, true, 5),
    ] {
        let mut ring = battle(n, alone, seed);
        let mut mobbed = 0;
        while ring.winner().is_none() && ring.time < 200.0 {
            ring.tick();
            ring.events.clear();
            for j in 0..n {
                let f = &ring.fighters[j];
                assert!(f.pos.is_finite() && f.pos.x.abs() <= 14.0 && f.pos.z.abs() <= 14.0);
                assert!(f.target.is_none_or(|t| ring.fighters[t].team != f.team));
                let at_once = ring
                    .fighters
                    .iter()
                    .filter(|a| a.alive() && a.target == Some(j))
                    .filter(|a| matches!(a.act, Act::Wind { .. } | Act::Cut(_)))
                    .count();
                mobbed += usize::from(at_once > 2);
            }
        }
        assert!(ring.winner().is_some(), "{n} fighters are still at it");
        let share = mobbed as f32 / (ring.time / TICK);
        assert!(
            share < 0.05,
            "more than two at one man for {share} of the fight"
        );
    }
}

#[test]
fn a_long_weapon_reaches_further_and_a_shield_covers_a_stab() {
    let reach = |name: &str| {
        let k = KITS.iter().position(|k| k.name == name).unwrap();
        KITS[k].blade
    };
    assert!(reach("Spear") > reach("Sword") && reach("Sword") > reach("Dagger"));
    for (k, kit) in KITS.iter().enumerate() {
        assert!(
            kit.edge_from < 0.9 && kit.cut + kit.thrust > 25.0,
            "{}",
            kit.name
        );
        assert_eq!(
            kit.shield.is_some(),
            kit.name.contains("shield") || kit.lance,
            "{k}"
        );
        assert!(kit.shield.is_none() || !kit.two_handed());
    }
}

/// An archer of side 0 with `men` (kit name, side, place), all but him standing still.
fn range(men: &[(&str, usize, Vec3)]) -> Ring {
    let mut fighters = vec![Fighter::new(
        KITS[army::kit_named("Bow")],
        0,
        Vec3::ZERO,
        0.0,
        Mind::new(Mode::Player, 0.0, 1),
    )];
    for (k, &(kit, team, at)) in men.iter().enumerate() {
        let yaw = if team == 0 { 0.0 } else { std::f32::consts::PI };
        let mind = Mind::new(Mode::Player, 0.0, 2 + k as u32);
        fighters.push(Fighter::new(
            KITS[army::kit_named(kit)],
            team,
            at,
            yaw,
            mind,
        ));
    }
    let mut ring = Ring::new(fighters, Tuning::default());
    ring.revive = None;
    ring.half = 40.0;
    ring
}

/// Draws fully and looses at `pitch`; the others keep `guard`.
fn volley(ring: &mut Ring, arrows: usize, pitch: f32, guard: bool) -> Vec<Event> {
    let mut events = vec![];
    for k in 0..arrows * 260 {
        for (i, f) in ring.fighters.iter_mut().enumerate() {
            f.controls = Controls {
                yaw: f.yaw,
                pitch: if i == 0 { pitch } else { 0.0 },
                strike: i == 0 && k % 260 < 120,
                guard: i > 0 && guard,
                ..Controls::default()
            };
        }
        ring.tick();
        events.append(&mut ring.events);
    }
    events
}

#[test]
fn an_arrow_goes_where_the_archer_looks_and_drops_on_the_way() {
    let mut ring = range(&[("Sword", 1, Vec3::new(0.0, 0.0, -20.0))]);
    let events = volley(&mut ring, 16, -0.02, false);
    let hits = events.iter().filter(|e| {
        matches!(
            e,
            Event::Hit {
                by: 0,
                who: 1,
                shot: true,
                ..
            }
        )
    });
    assert!(hits.count() >= 3, "{events:?}");
    let mut far = range(&[]);
    let events = volley(&mut far, 3, 0.3, false);
    let fell = events.iter().find_map(|e| match e {
        Event::Stuck { at, on: None, .. } => Some(at.length()),
        _ => None,
    });
    assert!(fell.is_some_and(|d| d > 60.0 && d < 180.0), "{fell:?}");
}

#[test]
fn a_shield_held_up_stops_arrows_and_bare_steel_does_not() {
    let at = Vec3::new(0.0, 0.0, -14.0);
    let stopped = |kit: &str| {
        let mut ring = range(&[(kit, 1, at)]);
        let events = volley(&mut ring, 6, -0.037, true);
        let in_shield = events
            .iter()
            .filter(|e| matches!(e, Event::Stuck { on: Some(1), .. }));
        (
            in_shield.count(),
            events
                .iter()
                .filter(|e| matches!(e, Event::Hit { .. }))
                .count(),
        )
    };
    let (shield, hurt) = stopped("Sword and shield");
    assert!(shield >= 4 && hurt <= 2, "{shield} stopped, {hurt} through");
    let (none, hurt) = stopped("Great sword");
    assert!(none == 0 && hurt >= 2, "{none} stopped, {hurt} hit");
}

#[test]
fn an_arrow_does_not_know_friend_from_foe() {
    let line = [
        ("Great sword", 0, Vec3::new(0.0, 0.0, -8.0)),
        ("Great sword", 1, Vec3::new(0.0, 0.0, -16.0)),
    ];
    let mut ring = range(&line);
    assert!(!ring.clear_shot(0, 2));
    let events = volley(&mut ring, 1, -0.03, false);
    assert!(
        events.iter().any(|e| matches!(
            e,
            Event::Hit {
                who: 1,
                shot: true,
                ..
            }
        )),
        "{events:?}"
    );
    let mut ring = range(&line);
    ring.tuning.friendly = 0.0;
    let events = volley(&mut ring, 1, -0.03, false);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::Hit { who: 1, .. })),
        "{events:?}"
    );
}

#[test]
fn armies_with_archers_shoot_close_and_settle_it() {
    let [cross, moon] = &army::HOSTS;
    let (a, b) = (cross.arms(24, 0.25, 0.0), moon.arms(24, 0.25, 0.0));
    assert_eq!(a.iter().filter(|m| KITS[m.kit].shoots.is_some()).count(), 6);
    let mut ring = army::battle([&a, &b], [0.6; 2], 9);
    let (mut shots, mut friends, mut blades) = (0, 0, 0);
    while ring.winner().is_none() && ring.time < 240.0 {
        ring.tick();
        for e in std::mem::take(&mut ring.events) {
            match e {
                Event::Shot { .. } => shots += 1,
                Event::Hit {
                    by,
                    who,
                    shot: true,
                    ..
                } => {
                    friends += usize::from(ring.fighters[by].team == ring.fighters[who].team);
                }
                Event::Hit { shot: false, .. } => blades += 1,
                _ => {}
            }
        }
    }
    assert!(ring.winner().is_some());
    assert!(shots > 40 && blades > 40, "{shots} shots, {blades} blows");
    assert!(
        friends * 6 < shots,
        "{friends} of {shots} arrows into their own men"
    );
}

#[test]
fn blows_land_on_the_last_man_of_a_great_host() {
    let still = |team: usize, at: Vec3, yaw: f32| {
        Fighter::new(KITS[0], team, at, yaw, Mind::new(Mode::Still, 0.0, 1))
    };
    let mut men = vec![still(0, Vec3::new(0.0, 0.0, 0.62), 0.0)];
    men[0].mind.mode = Mode::Player;
    men.extend((0..100).map(|k| still(1, Vec3::new(k as f32 - 50.0, 0.0, -30.0), 0.0)));
    men.push(still(1, Vec3::new(0.0, 0.0, -0.62), std::f32::consts::PI));
    let last = men.len() - 1;
    let mut ring = Ring::new(men, Tuning::default());
    ring.half = 60.0;
    let events = blow(&mut ring, 0, Vec2::X, Vec2::ZERO);
    let hits = events
        .iter()
        .filter(|e| matches!(e, Event::Hit { who, .. } if *who == last));
    assert_eq!(hits.count(), 1, "{events:?}");
}

/// A rider gallops at a man `kit` afoot, who holds `guard` or not; what happens in `seconds`.
fn charge(rider: &str, kit: &str, guard: bool, seconds: f32) -> (Ring, Vec<Event>) {
    let kit_of = |k: &str| KITS[army::kit_named(k)];
    let mind = || Mind::new(Mode::Player, 0.5, 1);
    let start = Vec3::new(-0.2, 0.0, 22.0);
    let knight = Fighter::new(kit_of(rider), 0, start, 0.0, mind()).mounted();
    let man = Fighter::new(kit_of(kit), 1, Vec3::ZERO, std::f32::consts::PI, mind());
    let mut ring = Ring::new(vec![knight, man], Tuning::default());
    ring.revive = None;
    ring.half = 40.0;
    ring.fighters[0].controls = Controls {
        movement: Vec2::Y,
        sprint: true,
        strike: rider == "Lance",
        pitch: -0.12,
        ..Controls::default()
    };
    ring.fighters[1].controls = Controls {
        yaw: std::f32::consts::PI,
        guard,
        ..Controls::default()
    };
    let mut events = vec![];
    for _ in 0..(seconds / TICK) as usize {
        ring.tick();
        events.append(&mut ring.events);
    }
    (ring, events)
}

#[test]
fn a_couched_lance_strikes_with_the_speed_of_the_charge() {
    let (ring, events) = charge("Lance", "Sword", false, 5.0);
    let home = events.iter().find_map(|e| match e {
        Event::Lance { by: 0, speed, .. } => Some(*speed),
        _ => None,
    });
    assert!(home.is_some_and(|v| v > 7.0), "{home:?} {events:?}");
    assert!(
        ring.fighters[1].health < 35.0,
        "{}",
        ring.fighters[1].health
    );
}

#[test]
fn a_spear_held_against_a_horse_stops_it_and_a_sword_does_not() {
    let (ring, events) = charge("Sabre", "Spear", true, 4.2);
    let braced = events.iter().any(|e| matches!(e, Event::Braced { .. }));
    let horse = ring.fighters[0].horse.unwrap();
    assert!(braced && horse.health < 110.0, "{horse:?} {events:?}");
    let (ring, events) = charge("Sabre", "Sword", true, 4.2);
    let down = events.iter().any(|e| matches!(e, Event::Trampled { .. }));
    assert!(down && ring.fighters[1].health < 80.0, "{events:?}");
    assert!(ring.fighters[0].horse.unwrap().health > 150.0);
}

#[test]
fn a_man_whose_horse_dies_fights_on_with_a_sword() {
    let (mut ring, _) = charge("Lance", "Sword", false, 1.0);
    let at = ring.fighters[0].pos + Vec3::Y;
    ring.wound(1, 0, at, Vec3::X * 5.0, 500.0, Zone::Horse, true, false);
    for _ in 0..(3.0 / TICK) as usize {
        ring.tick();
    }
    let f = &ring.fighters[0];
    assert!(f.alive() && !f.rides() && f.pos.y == 0.0, "{f:?}");
    assert_eq!(f.kit.name, "Sword and shield");
    assert!(f.horse.is_some_and(|h| h.down.is_some_and(|t| t > 2.0)));
}

#[test]
fn hosts_with_horsemen_fight_to_an_end() {
    let [cross, moon] = &army::HOSTS;
    let (a, b) = (cross.arms(16, 0.2, 0.3), moon.arms(16, 0.2, 0.3));
    let mut ring = army::battle([&a, &b], [0.6; 2], 4);
    assert_eq!(ring.fighters.iter().filter(|f| f.rides()).count(), 10);
    while ring.winner().is_none() && ring.time < 300.0 {
        ring.tick();
        for f in &ring.fighters {
            assert!(f.pos.is_finite() && f.pos.abs().max_element() <= ring.half + 0.01);
        }
    }
    assert!(ring.winner().is_some());
}

/// What stands in the way stops a blow, also when its bearer is not guarding.
#[test]
fn a_shield_carried_in_the_way_is_not_pierced() {
    let kit = |k: &str| KITS[army::kit_named(k)];
    let mut pierced = 0;
    for step in 0..9 {
        let mind = || Mind::new(Mode::Player, 0.5, 1);
        let x = -0.35 + 0.05 * step as f32;
        let me = Fighter::new(kit("Great sword"), 0, Vec3::new(x, 0.0, 0.95), 0.0, mind());
        let man = Fighter::new(
            kit("Sword and shield"),
            1,
            Vec3::new(0.0, 0.0, -0.95),
            std::f32::consts::PI,
            mind(),
        );
        let mut ring = Ring::new(vec![me, man], Tuning::default());
        for t in 0..150 {
            ring.fighters[0].controls.thrust = t < 60;
            ring.tick();
            let [hilt, tip, _] = ring.fighters[0].arms;
            let v = &ring.fighters[1];
            let through = v.covered(hilt, tip - (tip - hilt).normalize() * 0.16, 0.92);
            if through && matches!(ring.fighters[0].act, Act::Cut(_)) {
                pierced += 1;
            }
        }
    }
    assert_eq!(pierced, 0);
}

#[test]
fn a_rider_thrown_lies_and_gets_up() {
    let (mut ring, _) = charge("Sabre", "Sword", false, 1.6);
    let from = ring.fighters[0].pos;
    ring.wound(
        1,
        0,
        from + Vec3::Y,
        Vec3::X * 5.0,
        500.0,
        Zone::Horse,
        true,
        false,
    );
    let (mut low, mut last) = (9.0f32, ring.fighters[0].body.joints);
    for t in 0..(3.0 / TICK) as usize {
        ring.tick();
        let j = ring.fighters[0].body.joints;
        low = low.min(j.chest.y);
        for (a, b) in last.all().into_iter().zip(j.all()) {
            assert!(
                a.distance(b) < 0.16,
                "tick {t}: jumps {} {a} {b} {j:?}",
                a.distance(b)
            );
            assert!(b.is_finite() && b.y > -0.02, "tick {t}: {b}");
        }
        last = j;
    }
    let f = &ring.fighters[0];
    assert!(low < 0.35, "he never lay down: {low}");
    assert!(f.alive() && f.body.joints.head.y > 1.4 && matches!(f.act, Act::Ready));
    assert!(f.pos.distance(from) > 1.0, "{} from {from}", f.pos);
}

/// Strides, not shuffling: about three steps a second at a jog, and planted feet do not slide.
#[test]
fn feet_step_at_a_human_pace_and_do_not_slide() {
    for (forward, sprint, least, most) in [
        (0.4, false, 1.2, 2.6),
        (1.0, false, 2.4, 3.6),
        (1.0, true, 2.6, 4.2),
    ] {
        let man = Fighter::new(KITS[0], 0, Vec3::ZERO, 0.0, Mind::new(Mode::Player, 0.5, 1));
        let mut ring = Ring::new(vec![man], Tuning::default());
        ring.half = 90.0;
        ring.fighters[0].controls = Controls {
            movement: Vec2::new(0.0, forward),
            sprint,
            ..Controls::default()
        };
        for _ in 0..120 {
            ring.tick();
        }
        let begun = ring.fighters[0].body.steps;
        let (mut slid, mut last) = (0.0f32, ring.fighters[0].body.joints.toe);
        for _ in 0..360 {
            ring.tick();
            let toe = ring.fighters[0].body.joints.toe;
            for k in 0..2 {
                if toe[k].y < 0.012 && last[k].y < 0.012 {
                    slid = slid.max(toe[k].distance(last[k]) / TICK);
                }
            }
            last = toe;
        }
        let pace = (ring.fighters[0].body.steps - begun) as f32 / 3.0;
        assert!(
            (least..most).contains(&pace),
            "{forward} {sprint}: {pace} steps a second"
        );
        assert!(
            slid < 1.3,
            "{forward} {sprint}: a planted foot slides at {slid} m/s"
        );
    }
}

/// Whatever happens in a bout, no joint is anywhere else from one tick to the next.
#[test]
fn bodies_never_jump() {
    for (k, name) in ["Sword", "Sword and shield", "Spear", "Great sword"]
        .into_iter()
        .enumerate()
    {
        let man = |team: usize, z: f32, yaw: f32| {
            let mind = Mind::new(Mode::Spars, 0.6, (k * 5 + team) as u32 + 3);
            let kit = KITS[army::kit_named(name)];
            Fighter::new(kit, team, Vec3::new(0.0, 0.0, z), yaw, mind)
        };
        let men = vec![man(0, 1.4, 0.0), man(1, -1.4, std::f32::consts::PI)];
        let mut ring = Ring::new(men, Tuning::default());
        ring.revive = Some(0.1);
        let mut last: Option<body::Joints> = None;
        let (mut most, mut quick, mut all) = (0.0f32, 0, 0);
        for _ in 0..(20.0 / TICK) as usize {
            ring.tick();
            let f = &ring.fighters[0];
            if !f.alive() {
                last = None;
                continue;
            }
            let j = f.body.joints;
            if let Some(last) = last {
                for (a, b) in last.all().into_iter().zip(j.all()) {
                    let gone = a.distance(b) - f.vel.length() * TICK;
                    most = most.max(gone);
                    // Faster than seven metres a second beyond his own going.
                    quick += usize::from(gone > 0.06);
                    all += 1;
                }
            }
            last = Some(j);
        }
        let share = quick as f32 / all as f32;
        assert!(most < 0.32, "{name}: a joint jumps {most:.2} m in a tick");
        assert!(
            share < 0.01,
            "{name}: {:.1} % of moves are jerks",
            share * 100.0
        );
    }
}

/// No arm is ever where none could be, whatever it holds, and the blade still goes where the
/// rules send it.
#[test]
fn arms_stay_within_what_arms_can_do() {
    for (k, name) in ["Sword", "Great sword", "Spear", "Mace and shield"]
        .into_iter()
        .enumerate()
    {
        let man = |team: usize, z: f32, yaw: f32| {
            let mind = Mind::new(Mode::Spars, 0.6, (k * 7 + team) as u32 + 1);
            let kit = KITS[army::kit_named(name)];
            Fighter::new(kit, team, Vec3::new(0.0, 0.0, z), yaw, mind)
        };
        let men = vec![man(0, 1.4, 0.0), man(1, -1.4, std::f32::consts::PI)];
        let mut ring = Ring::new(men, Tuning::default());
        ring.revive = Some(0.1);
        let (mut off, mut all, mut through, mut alive) = (0.0, 0.0, 0.0, 0.0);
        for _ in 0..(20.0 / TICK) as usize {
            ring.tick();
            let f = &ring.fighters[0];
            if !f.alive() {
                continue;
            }
            let (j, w) = (&f.body.joints, &f.body.frames);
            let board = f.board();
            let (kit, both) = (f.kit, f.kit.two_handed());
            let figure = solid::figure(&f.body, kit.blade, kit.butt, kit.across, both, board);
            through += f32::from(figure.worst().is_some_and(|t| t.deep > 0.02));
            alive += 1.0;
            for (k, side) in [1.0, -1.0].into_iter().enumerate() {
                let at = [j.shoulder[k], j.elbow[k], j.wrist[k]];
                let arm = upper::Arm::read(side, w.trunk, j.chest, at, w.fingers[k], w.grip[k]);
                let wrung = arm.wrung(side);
                assert!(
                    wrung.iter().all(|x| *x < 0.06),
                    "{name}: arm {k} {wrung:?} {:?}",
                    f.act
                );
            }
            if f.busy() {
                off += f32::from((f.turn() * f.blade).angle_between(f.body.point[0]) > 0.5);
                all += 1.0;
            }
        }
        assert!(
            through / alive < 0.015,
            "{name}: his arms are in each other {:.3}",
            through / alive
        );
        // What is long and held in both hands trails while he changes from one thing to another.
        let most = if name == "Spear" { 0.2 } else { 0.1 };
        assert!(
            off / all < most,
            "{name}: the blade is astray {:.2}",
            off / all
        );
    }
}

#[test]
fn an_arrow_finds_either_shin() {
    for k in 0..2 {
        let mut ring = duel(Mode::Player, 4.0);
        for _ in 0..30 {
            ring.tick();
        }
        let j = ring.fighters[1].body.joints;
        let at = j.knee[k].lerp(j.foot[k], 0.5);
        // From outside, so that the other leg is not in the way.
        let out = (j.knee[k] - j.knee[1 - k]).with_y(0.0).normalize();
        ring.events.clear();
        ring.arrows.push(Arrow {
            pos: at + out * 0.5,
            vel: -out * 60.0,
            by: 0,
            team: 0,
            damage: 10.0,
            full: 60.0,
            crossbow: false,
            age: 0.0,
        });
        // As far as the leg and no further.
        ring.fly(0.55 / 60.0);
        let hit = ring.events.iter().any(|e| {
            matches!(
                e,
                Event::Hit {
                    who: 1,
                    zone: Zone::Leg,
                    ..
                }
            )
        });
        assert!(hit, "shin {k}: {:?}", ring.events);
    }
}

#[test]
fn a_blow_does_not_stand_a_fallen_man_up() {
    let fall = |hurts: &dyn Fn(&mut Ring)| {
        let mut ring = duel(Mode::Player, 1.0);
        ring.fighters[1].body.throw(Vec3::Y, Vec3::X);
        ring.fighters[1].act = Act::Thrown { t: 0.0 };
        for _ in 0..40 {
            ring.tick();
        }
        hurts(&mut ring);
        let lies = matches!(ring.fighters[1].act, Act::Thrown { .. });
        for _ in 0..((LIES + RISES) / TICK) as usize {
            ring.tick();
        }
        (lies, ring.fighters[1].act == Act::Ready)
    };
    let struck = fall(&|ring| {
        let at = ring.fighters[1].body.joints.chest;
        ring.wound(0, 1, at, Vec3::NEG_Z, 20.0, Zone::Trunk, true, false);
        assert!(ring.fighters[1].health < HEALTH);
    });
    let kicked = fall(&|ring| {
        ring.fighters[1].pos = ring.fighters[0].pos + ring.fighters[0].forward();
        ring.events.clear();
        ring.fighters[0].act = Act::Kick {
            t: 0.3,
            done: false,
        };
        ring.kick(0);
        assert!(matches!(ring.events[..], [Event::Kick { who: 1, .. }]));
    });
    assert_eq!((struck, kicked), ((true, true), (true, true)));
}
