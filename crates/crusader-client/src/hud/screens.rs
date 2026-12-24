//! The screens over a battle: deployment after a death, the scores, pause and the end.

use std::cmp::Reverse;

use glam::Vec2;
use render_engine::world::World;

use crusader_sim::Team;
use crusader_sim::battle::team_index;
use crusader_sim::soldier::*;

use super::*;
use crate::assets::Assets;
use crate::session::Session;
use crate::sound::Cue;
use crate::ui::{Align, Font, Ui, rgba};

pub(super) fn draw_deploy(
    s: &mut Session,
    assets: &mut Assets,
    world: &mut World,
    ui: &mut Ui,
    size: Vec2,
) {
    let k = ui.scale;
    ui.quads.clear();
    ui.rect(Vec2::ZERO, size, rgba(8, 6, 4, 0.68));
    // A change of side over the network gives another soldier, of the other side's classes.
    let side = s.battle.player().role.team;
    if !classes(side).contains(&s.class_choice) {
        s.class_choice = classes(side)[0];
    }
    if s.remote.is_some() {
        let bw = Vec2::new(260.0 * k, 40.0 * k);
        let other = side.enemy();
        if ui.button(
            world,
            &mut assets.fonts,
            Vec2::new(size.x / 2.0 - bw.x / 2.0, 168.0 * k),
            bw,
            &format!("Fight for the {} instead", other.name()),
            false,
            15.0 * k,
        ) && let Some(r) = &mut s.remote
        {
            r.request_side(other);
        }
    }
    let b = &s.battle;
    let me = b.player();
    let team = me.role.team;
    crate::lobby::roster(ui, world, &mut assets.fonts, s);
    let title = if me.record.deaths == 0 {
        b.spec.name
    } else {
        "You have fallen"
    };
    ui.shadowed(
        world,
        &mut assets.fonts,
        Vec2::new(size.x / 2.0, 120.0 * k),
        40.0 * k,
        Font::Title,
        rgba(245, 225, 180, 1.0),
        Align::Center,
        title,
    );
    let tickets = b.tickets[team_index(team)];
    ui.shadowed(
        world,
        &mut assets.fonts,
        Vec2::new(size.x / 2.0, 155.0 * k),
        17.0 * k,
        Font::Regular,
        rgba(220, 205, 175, 1.0),
        Align::Center,
        &format!("{} reinforcements remain to the {}", tickets, team.name()),
    );
    // Classes.
    let card = Vec2::new(300.0 * k, 82.0 * k);
    let x = size.x / 2.0 - 640.0 * k;
    let mut y = 210.0 * k;
    for (i, class) in classes(team).iter().copied().enumerate() {
        let info = class_info(class);
        let pos = Vec2::new(x, y);
        let selected = s.class_choice == class;
        let hover = ui.hovered(pos, card);
        ui.panel(
            pos,
            card,
            if selected {
                rgba(120, 30, 22, 0.9)
            } else if hover {
                rgba(60, 48, 34, 0.9)
            } else {
                rgba(24, 20, 16, 0.85)
            },
            6.0 * k,
        );
        ui.frame(
            pos,
            card,
            1.5,
            if selected {
                rgba(230, 190, 110, 1.0)
            } else {
                rgba(140, 110, 70, 0.6)
            },
        );
        ui.text(
            world,
            &mut assets.fonts,
            pos + Vec2::new(16.0 * k, 32.0 * k),
            22.0 * k,
            Font::Bold,
            rgba(250, 238, 210, 1.0),
            Align::Left,
            &format!("{}  {}", i + 1, info.name),
        );
        ui.paragraph(
            world,
            &mut assets.fonts,
            pos + Vec2::new(16.0 * k, 53.0 * k),
            card.x - 30.0 * k,
            13.0 * k,
            Font::Regular,
            rgba(215, 200, 170, 1.0),
            info.role,
        );
        if hover && ui.clicked {
            s.class_choice = class;
            s.cues.push(Cue::Click);
        }
        y += card.y + 12.0 * k;
    }
    // Where to deploy: the map with the spawn points.
    let ms = 520.0 * k;
    let mp = Vec2::new(size.x / 2.0 - 300.0 * k, 222.0 * k);
    draw_map(s, assets, world, ui, mp, ms, false);
    let b = &s.battle;
    let half = b.spec.play_half;
    let mut options = b.spawn_options(team);
    if s.class_choice.mounted() {
        s.spawn_choice = b.points.len();
        options.retain(|(index, _, _)| *index == s.spawn_choice);
    }
    for (index, at, name) in options {
        let c = mp + (Vec2::new(at.x, at.z) / half * 0.5 + Vec2::splat(0.5)) * ms;
        let r = 16.0 * k;
        let selected = s.spawn_choice == index;
        let hover = ui.hovered(c - Vec2::splat(r), Vec2::splat(r * 2.0));
        ui.frame(
            c - Vec2::splat(r),
            Vec2::splat(r * 2.0),
            if selected { 3.0 * k } else { 1.5 * k },
            if selected {
                rgba(255, 230, 130, 1.0)
            } else {
                rgba(255, 255, 255, if hover { 0.9 } else { 0.5 })
            },
        );
        if selected || hover {
            ui.shadowed(
                world,
                &mut assets.fonts,
                c + Vec2::new(0.0, -r - 6.0 * k),
                14.0 * k,
                Font::Bold,
                rgba(255, 240, 200, 1.0),
                Align::Center,
                name,
            );
        }
        if hover && ui.clicked {
            s.spawn_choice = index;
            s.cues.push(Cue::Click);
        }
    }
    if !s
        .battle
        .spawn_options(team)
        .iter()
        .any(|o| o.0 == s.spawn_choice)
    {
        s.spawn_choice = s.battle.points.len();
    }
    // Deploy.
    let ready = s.death_t > 3.0 || me_deaths(s) == 0;
    let label = if ready {
        "Deploy  (Space)".to_string()
    } else {
        format!("Deploy in {:.0}", (3.0 - s.death_t).max(0.0).ceil())
    };
    let bp = Vec2::new(size.x / 2.0 + 260.0 * k, 222.0 * k + ms + 20.0 * k);
    if ui.button(
        world,
        &mut assets.fonts,
        bp - Vec2::new(260.0 * k, 0.0),
        Vec2::new(260.0 * k, 52.0 * k),
        &label,
        ready,
        20.0 * k,
    ) && ready
    {
        let (class, choice) = (s.class_choice, s.spawn_choice);
        crate::session::request_spawn(s, class, choice);
    }
    let controls=assets.bindings.hints("{forward} {left} {back} {right} move   ·   {sprint} sprint   ·   {jump} jump   ·   {attack} attack   ·   {guard} guard   ·   {kick} kick   ·   {switch} weapon   ·   {map} map   ·   {view} camera   ·   {scores} scores   ·   Esc pause");
    ui.paragraph(
        world,
        &mut assets.fonts,
        Vec2::new(size.x / 2.0 - 640.0 * k, size.y - 70.0 * k),
        1280.0 * k,
        14.0 * k,
        Font::Regular,
        rgba(220, 205, 175, 0.9),
        &controls,
    );
}

fn me_deaths(s: &Session) -> u32 {
    s.battle.player().record.deaths
}

pub(super) fn draw_scores(
    s: &Session,
    fonts: &mut crate::ui::Fonts,
    world: &mut World,
    ui: &mut Ui,
    size: Vec2,
) {
    let k = ui.scale;
    let w = 900.0 * k;
    let pos = Vec2::new(size.x / 2.0 - w / 2.0, 140.0 * k);
    ui.panel(pos, Vec2::new(w, 640.0 * k), rgba(10, 8, 6, 0.82), 8.0 * k);
    for (t, team) in [Team::Crusaders, Team::Saracens].into_iter().enumerate() {
        let x = pos.x + 24.0 * k + t as f32 * w / 2.0;
        let st = s.battle.stats[t];
        ui.text(
            world,
            fonts,
            Vec2::new(x, pos.y + 36.0 * k),
            22.0 * k,
            Font::Bold,
            team_rgba(Some(team), 1.0),
            Align::Left,
            team.name(),
        );
        ui.text(
            world,
            fonts,
            Vec2::new(x + 400.0 * k, pos.y + 36.0 * k),
            14.0 * k,
            Font::Regular,
            rgba(220, 205, 175, 1.0),
            Align::Right,
            &format!("{} slain · {} banners taken", st.kills, st.captures),
        );
        let mut list: Vec<_> = s
            .battle
            .soldiers
            .iter()
            .filter(|o| o.role.team == team)
            .collect();
        list.sort_by_key(|o| (Reverse(o.record.kills), o.record.deaths));
        for (i, o) in list.iter().take(20).enumerate() {
            let y = pos.y + 70.0 * k + i as f32 * 27.0 * k;
            let col = if o.role.is_player {
                rgba(255, 225, 120, 1.0)
            } else if o.vitals.alive {
                rgba(235, 225, 200, 1.0)
            } else {
                rgba(150, 140, 125, 1.0)
            };
            ui.text(
                world,
                fonts,
                Vec2::new(x, y),
                14.0 * k,
                Font::Regular,
                col,
                Align::Left,
                &format!("{}  ({})", o.persona.name, o.info().name),
            );
            ui.text(
                world,
                fonts,
                Vec2::new(x + 400.0 * k, y),
                14.0 * k,
                Font::Bold,
                col,
                Align::Right,
                &format!("{} / {}", o.record.kills, o.record.deaths),
            );
        }
    }
}

pub(super) fn draw_pause(
    s: &mut Session,
    fonts: &mut crate::ui::Fonts,
    world: &mut World,
    ui: &mut Ui,
    size: Vec2,
) {
    let k = ui.scale;
    ui.rect(Vec2::ZERO, size, rgba(6, 4, 2, 0.6));
    if s.options_open {
        let w = 760.0 * k;
        let origin = Vec2::new(size.x / 2.0 - w / 2.0, size.y / 2.0 - 380.0 * k);
        let bottom = crate::menu::options_panel(ui, world, fonts, &mut s.options, origin);
        let bw = Vec2::new(220.0 * k, 50.0 * k);
        if ui.button(
            world,
            fonts,
            Vec2::new(size.x / 2.0 - bw.x / 2.0, bottom + 20.0 * k),
            bw,
            "Back",
            false,
            19.0 * k,
        ) {
            s.options_open = false;
        }
        return;
    }
    ui.shadowed(
        world,
        fonts,
        Vec2::new(size.x / 2.0, size.y / 2.0 - 120.0 * k),
        48.0 * k,
        Font::Title,
        rgba(245, 225, 180, 1.0),
        Align::Center,
        "Paused",
    );
    let bw = Vec2::new(300.0 * k, 52.0 * k);
    let x = size.x / 2.0 - bw.x / 2.0;
    if ui.button(
        world,
        fonts,
        Vec2::new(x, size.y / 2.0 - 60.0 * k),
        bw,
        "Resume",
        false,
        20.0 * k,
    ) {
        s.paused = false;
    }
    if ui.button(
        world,
        fonts,
        Vec2::new(x, size.y / 2.0 + 10.0 * k),
        bw,
        "Leave the field",
        false,
        20.0 * k,
    ) {
        s.leave_requested = true;
    }
    if ui.button(
        world,
        fonts,
        Vec2::new(x, size.y / 2.0 + 80.0 * k),
        bw,
        "Options",
        false,
        20.0 * k,
    ) {
        s.options_open = true;
    }
}

pub(super) fn draw_end(
    s: &mut Session,
    fonts: &mut crate::ui::Fonts,
    world: &mut World,
    ui: &mut Ui,
    size: Vec2,
) {
    let k = ui.scale;
    let Some(winner) = s.battle.winner else {
        return;
    };
    let a = (s.ended_t / 1.5).min(1.0);
    ui.rect(Vec2::ZERO, size, rgba(6, 4, 2, 0.55 * a));
    let me = s.battle.player();
    let (title, col) = if winner == me.role.team {
        ("Victory", rgba(250, 215, 120, a))
    } else {
        ("Defeat", rgba(220, 80, 60, a))
    };
    ui.shadowed(
        world,
        fonts,
        Vec2::new(size.x / 2.0, size.y / 2.0 - 90.0 * k),
        84.0 * k,
        Font::Title,
        col,
        Align::Center,
        title,
    );
    let line = format!(
        "The {} hold the field of {}.",
        winner.name(),
        s.battle.spec.name
    );
    ui.shadowed(
        world,
        fonts,
        Vec2::new(size.x / 2.0, size.y / 2.0 - 30.0 * k),
        22.0 * k,
        Font::Regular,
        rgba(235, 220, 190, a),
        Align::Center,
        &line,
    );
    let mine = format!(
        "{}   ·   {} kills   ·   {} captures   ·   {} deaths",
        me.command().title,
        me.record.kills,
        me.record.captures,
        me.record.deaths
    );
    ui.shadowed(
        world,
        fonts,
        Vec2::new(size.x / 2.0, size.y / 2.0 + 6.0 * k),
        18.0 * k,
        Font::Regular,
        rgba(220, 205, 175, a),
        Align::Center,
        &mine,
    );
    // In the campaign: what this battle means for the war.
    let mut button_y = size.y / 2.0 + 50.0 * k;
    if s.remote.is_some() {
        let left = (crusader_server::host::INTERMISSION - s.ended_t).max(0.0);
        ui.shadowed(
            world,
            fonts,
            Vec2::new(size.x / 2.0, size.y / 2.0 + 40.0 * k),
            20.0 * k,
            Font::Bold,
            rgba(240, 210, 130, a),
            Align::Center,
            &format!("The next field in {left:.0} s"),
        );
        button_y += 36.0 * k;
    }
    if let Some(index) = s.campaign {
        let won = winner == me.role.team;
        let line = match (won, crate::campaign::BATTLES.get(index + 1)) {
            (true, Some(next)) => format!(
                "The campaign marches on to {}.",
                crusader_sim::maps::spec(next.map).name
            ),
            (true, None) => "The war is won.".to_string(),
            (false, _) => "The campaign waits: this field must be fought again.".to_string(),
        };
        ui.shadowed(
            world,
            fonts,
            Vec2::new(size.x / 2.0, size.y / 2.0 + 40.0 * k),
            20.0 * k,
            Font::Bold,
            if won {
                rgba(240, 210, 130, a)
            } else {
                rgba(230, 150, 120, a)
            },
            Align::Center,
            &line,
        );
        button_y += 36.0 * k;
    }
    if s.ended_t > 2.0 {
        let bw = Vec2::new(320.0 * k, 52.0 * k);
        if ui.button(
            world,
            fonts,
            Vec2::new(size.x / 2.0 - bw.x / 2.0, button_y),
            bw,
            if s.remote.is_some() {
                "Leave the battle  (Enter)"
            } else {
                "Return to camp  (Enter)"
            },
            false,
            20.0 * k,
        ) {
            s.leave_requested = true;
        }
    }
}
