//! The main menu: pick a battlefield, a side, the size of the armies and the enemy's mettle,
//! over an evening sky.

use glam::{Vec2, Vec3, Vec4};
use render_engine::scene::*;
use render_engine::world::World;
use winit::keyboard::KeyCode;

use crusader_sim::Team;
use crusader_sim::maps::{self, MapId};

use crate::game::{ARMY_SIZES, DIFFICULTIES, HOURS, Input, MenuState};
use crate::settings::{Options, Quality};
use crate::ui::{Align, Font, Fonts, Ui, rgba};

/// The menu's pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Main,
    /// A single battle on any field, for either side.
    Battle,
    Campaign,
    Options,
    /// Games on the local network, and hosting one.
    Lan,
    /// Servers on the internet.
    Online,
}

pub enum Action {
    /// The battle chosen on the battle page.
    Start,
    /// The campaign's next battle.
    Campaign,
    NewCampaign(Team),
    AbandonCampaign,
    Training,
    /// Host a game on the local network on the battle page's field, armies and enemy.
    HostLan,
    Join(crusader_server::query::Found),
    AddServer(String),
    RemoveServer(String),
    SetName(String),
    Quit,
}

/// What the menu shows but does not own.
pub struct Context {
    pub campaign: crate::settings::Campaign,
    pub trained: bool,
    /// Whether asset-tooling's soldiers, horses and houses were found.
    pub full_assets: bool,
    /// The player's name in networked battles.
    pub name: String,
    /// The servers kept in the online list.
    pub servers: Vec<String>,
    pub lan: Vec<crusader_server::query::Found>,
    pub online: Vec<crusader_server::query::Found>,
    pub searching: bool,
    /// Why the last networked game ended or failed, to show once.
    pub error: Option<String>,
}

pub const VERSION: &str = concat!("Crusader ", env!("CARGO_PKG_VERSION"));

fn side_name(team: Team) -> &'static str {
    match team {
        Team::Crusaders => "The Cross",
        Team::Saracens => "The Sultan",
    }
}

pub fn scene(time: f32, _size: Vec2) -> Scene {
    let a = time * 0.01;
    let eye = Vec3::new(0.0, 2.0, 0.0);
    let target = eye + Vec3::new(a.sin(), 0.12, -a.cos());
    Scene {
        camera: Camera {
            eye,
            target,
            fov_y: 60f32.to_radians(),
            near: 0.1,
            ev100: 11.5,
            shadow_filter: ShadowFilter::Gaussian,
            tonemapping: Tonemapping::AgX,
        },
        clear_color: Vec3::new(0.5, 0.4, 0.3),
        sun: Some(Sun {
            direction: -Vec3::new(0.2, 0.05, -1.0).normalize(),
            color: Vec3::ONE,
            illuminance: RAW_SUNLIGHT,
            shadows: None,
        }),
        moon: None,
        sky: Some(Sky::default()),
        point_lights: Vec::new(),
        spot_lights: Vec::new(),
        shadow_maps: ShadowMapSizes::default(),
        ambient: Ambient {
            color: Vec3::ONE,
            brightness: 0.0,
        },
        environment: None,
        fog: None,
        overlay: Vec::new(),
        time,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    ui: &mut Ui,
    world: &mut World,
    fonts: &mut Fonts,
    menu: &mut MenuState,
    options: &mut Options,
    ctx: &Context,
    input: &Input,
    preview: Option<render_engine::world::TextureId>,
) -> Option<Action> {
    let k = ui.scale;
    let size = ui.size;
    header(ui, world, fonts);
    if menu.page != Page::Main && input.hit(KeyCode::Escape) {
        menu.page = Page::Main;
    }
    let action = match menu.page {
        Page::Main => main_page(ui, world, fonts, menu, ctx, input),
        Page::Battle => battle_page(ui, world, fonts, menu, input, preview),
        Page::Campaign => campaign_page(ui, world, fonts, menu, ctx, input),
        Page::Lan => crate::lobby::lan_page(ui, world, fonts, menu, ctx, input),
        Page::Online => crate::lobby::online_page(ui, world, fonts, menu, ctx, input),
        Page::Options => {
            let w = 760.0 * k;
            let bottom = options_panel(
                ui,
                world,
                fonts,
                options,
                Vec2::new(size.x / 2.0 - w / 2.0, 230.0 * k),
            );
            if back(
                ui,
                world,
                fonts,
                Vec2::new(size.x / 2.0 - 110.0 * k, bottom + 24.0 * k),
            ) {
                menu.page = Page::Main;
            }
            None
        }
    };
    ui.shadowed(
        world,
        fonts,
        Vec2::new(size.x - 18.0 * k, size.y - 16.0 * k),
        13.0 * k,
        Font::Regular,
        rgba(210, 195, 165, 0.8),
        Align::Right,
        VERSION,
    );
    action
}

fn back(ui: &mut Ui, world: &mut World, fonts: &mut Fonts, at: Vec2) -> bool {
    let k = ui.scale;
    ui.button(
        world,
        fonts,
        at,
        Vec2::new(220.0 * k, 50.0 * k),
        "Back",
        false,
        19.0 * k,
    )
}

/// The title over every page.
fn header(ui: &mut Ui, world: &mut World, fonts: &mut Fonts) {
    let k = ui.scale;
    let size = ui.size;
    // A dark band behind the menu for legibility.
    ui.rect(Vec2::ZERO, size, rgba(10, 6, 4, 0.35));
    ui.rect(
        Vec2::new(0.0, 0.0),
        Vec2::new(size.x, 190.0 * k),
        rgba(8, 5, 3, 0.5),
    );
    ui.shadowed(
        world,
        fonts,
        Vec2::new(size.x / 2.0, 110.0 * k),
        92.0 * k,
        Font::Title,
        rgba(240, 214, 150, 1.0),
        Align::Center,
        "CRUSADER",
    );
    ui.shadowed(
        world,
        fonts,
        Vec2::new(size.x / 2.0, 152.0 * k),
        22.0 * k,
        Font::Regular,
        rgba(225, 205, 170, 1.0),
        Align::Center,
        "Battles of Outremer, 1177 – 1197",
    );
}

/// One battle on any field, for either side, at any hour.
fn battle_page(
    ui: &mut Ui,
    world: &mut World,
    fonts: &mut Fonts,
    menu: &mut MenuState,
    input: &Input,
    preview: Option<render_engine::world::TextureId>,
) -> Option<Action> {
    let k = ui.scale;
    let size = ui.size;
    // Battlefields.
    let left = size.x / 2.0 - 620.0 * k;
    let mut y = 230.0 * k;
    ui.shadowed(
        world,
        fonts,
        Vec2::new(left, y),
        20.0 * k,
        Font::Bold,
        rgba(235, 215, 170, 1.0),
        Align::Left,
        "The field",
    );
    y += 18.0 * k;
    for (i, id) in MapId::ALL.iter().enumerate() {
        let spec = maps::spec(*id);
        let pos = Vec2::new(left, y);
        let sz = Vec2::new(420.0 * k, 64.0 * k);
        let selected = menu.map == i;
        let hover = ui.hovered(pos, sz);
        ui.panel(
            pos,
            sz,
            if selected {
                rgba(120, 30, 22, 0.88)
            } else if hover {
                rgba(60, 46, 32, 0.88)
            } else {
                rgba(22, 18, 14, 0.8)
            },
            5.0 * k,
        );
        ui.frame(
            pos,
            sz,
            1.5,
            if selected {
                rgba(230, 190, 110, 1.0)
            } else {
                rgba(130, 100, 64, 0.6)
            },
        );
        ui.text(
            world,
            fonts,
            pos + Vec2::new(16.0 * k, 28.0 * k),
            21.0 * k,
            Font::Bold,
            rgba(250, 238, 210, 1.0),
            Align::Left,
            spec.name,
        );
        ui.text(
            world,
            fonts,
            pos + Vec2::new(16.0 * k, 50.0 * k),
            14.0 * k,
            Font::Regular,
            rgba(215, 195, 160, 1.0),
            Align::Left,
            spec.date,
        );
        if hover && ui.clicked {
            menu.map = i;
        }
        y += sz.y + 4.0 * k;
    }
    // The chosen field from above: its ground, banners and camps.
    if let Some(tex) = preview {
        let spec = maps::spec(MapId::ALL[menu.map]);
        let ms = 158.0 * k;
        let mp = Vec2::new(left + 131.0 * k, y + 8.0 * k);
        ui.panel(
            mp - Vec2::splat(4.0 * k),
            Vec2::splat(ms + 8.0 * k),
            rgba(10, 8, 6, 0.8),
            6.0 * k,
        );
        ui.image(mp, Vec2::splat(ms), tex, Vec4::ONE);
        let to_map = |p: Vec2| mp + (p / spec.play_half * 0.5 + Vec2::splat(0.5)) * ms;
        for (i, p) in spec.points.iter().enumerate() {
            let c = to_map(p.at);
            let r = 9.0 * k;
            let col = match p.owner {
                Some(Team::Crusaders) => rgba(196, 40, 32, 0.95),
                Some(Team::Saracens) => rgba(40, 150, 70, 0.95),
                None => rgba(200, 196, 180, 0.95),
            };
            ui.panel(c - Vec2::splat(r), Vec2::splat(r * 2.0), col, r);
            ui.text(
                world,
                fonts,
                c + Vec2::new(0.0, 4.0 * k),
                12.0 * k,
                Font::Bold,
                rgba(255, 250, 235, 1.0),
                Align::Center,
                &((b'A' + i as u8) as char).to_string(),
            );
        }
        for (t, base) in spec.bases.iter().enumerate() {
            let c = to_map(*base);
            let col = if t == 0 {
                rgba(196, 40, 32, 1.0)
            } else {
                rgba(40, 150, 70, 1.0)
            };
            ui.rect(c - Vec2::splat(6.0 * k), Vec2::splat(12.0 * k), col);
        }
    }

    // The chosen field's story.
    let spec = maps::spec(MapId::ALL[menu.map]);
    let rx = size.x / 2.0 - 160.0 * k;
    let ry = 248.0 * k;
    ui.panel(
        Vec2::new(rx, ry),
        Vec2::new(780.0 * k, 190.0 * k),
        rgba(16, 12, 9, 0.8),
        6.0 * k,
    );
    ui.text(
        world,
        fonts,
        Vec2::new(rx + 22.0 * k, ry + 42.0 * k),
        30.0 * k,
        Font::Title,
        rgba(245, 222, 170, 1.0),
        Align::Left,
        spec.name,
    );
    ui.text(
        world,
        fonts,
        Vec2::new(rx + 760.0 * k, ry + 42.0 * k),
        16.0 * k,
        Font::Regular,
        rgba(210, 190, 150, 1.0),
        Align::Right,
        spec.date,
    );
    ui.paragraph(
        world,
        fonts,
        Vec2::new(rx + 22.0 * k, ry + 82.0 * k),
        730.0 * k,
        17.0 * k,
        Font::Regular,
        rgba(230, 215, 185, 1.0),
        spec.blurb,
    );
    let banners: Vec<&str> = spec.points.iter().map(|p| p.name).collect();
    ui.paragraph(
        world,
        fonts,
        Vec2::new(rx + 22.0 * k, ry + 160.0 * k),
        730.0 * k,
        13.0 * k,
        Font::Regular,
        rgba(200, 180, 140, 1.0),
        &format!("Banners: {}", banners.join(" · ")),
    );

    // Options.
    let mut oy = ry + 230.0 * k;
    let row = |ui: &mut Ui, world: &mut World, fonts: &mut Fonts, label: &str, oy: f32| {
        ui.shadowed(
            world,
            fonts,
            Vec2::new(rx, oy + 33.0 * k),
            18.0 * k,
            Font::Bold,
            rgba(235, 215, 170, 1.0),
            Align::Left,
            label,
        );
    };
    row(ui, world, fonts, "Fight for", oy);
    for (i, team) in [Team::Crusaders, Team::Saracens].into_iter().enumerate() {
        let p = Vec2::new(rx + 200.0 * k + i as f32 * 200.0 * k, oy);
        let name = match team {
            Team::Crusaders => "The Cross",
            Team::Saracens => "The Sultan",
        };
        if ui.button(
            world,
            fonts,
            p,
            Vec2::new(186.0 * k, 48.0 * k),
            name,
            menu.team == team,
            18.0 * k,
        ) {
            menu.team = team;
        }
    }
    oy += 62.0 * k;
    row(ui, world, fonts, "Armies", oy);
    for (i, (n, name)) in ARMY_SIZES.iter().enumerate() {
        let p = Vec2::new(rx + 200.0 * k + i as f32 * 145.0 * k, oy);
        if ui.button(
            world,
            fonts,
            p,
            Vec2::new(135.0 * k, 48.0 * k),
            &format!("{name} ({})", n * 2),
            menu.size == i,
            14.0 * k,
        ) {
            menu.size = i;
        }
    }
    oy += 62.0 * k;
    row(ui, world, fonts, "The enemy", oy);
    for (i, (_, name)) in DIFFICULTIES.iter().enumerate() {
        let p = Vec2::new(rx + 200.0 * k + i as f32 * 190.0 * k, oy);
        if ui.button(
            world,
            fonts,
            p,
            Vec2::new(180.0 * k, 48.0 * k),
            name,
            menu.difficulty == i,
            16.0 * k,
        ) {
            menu.difficulty = i;
        }
    }
    oy += 62.0 * k;
    row(ui, world, fonts, "The hour", oy);
    for (i, name) in HOURS.iter().enumerate() {
        let p = Vec2::new(rx + 200.0 * k + i as f32 * 114.0 * k, oy);
        if ui.button(
            world,
            fonts,
            p,
            Vec2::new(106.0 * k, 48.0 * k),
            name,
            menu.hour == i,
            15.0 * k,
        ) {
            menu.hour = i;
        }
    }
    oy += 86.0 * k;
    let mut action = None;
    if ui.button(
        world,
        fonts,
        Vec2::new(rx + 200.0 * k, oy),
        Vec2::new(380.0 * k, 64.0 * k),
        "To battle!",
        true,
        26.0 * k,
    ) || input.hit(KeyCode::Enter)
    {
        action = Some(Action::Start);
    }
    if ui.button(
        world,
        fonts,
        Vec2::new(rx + 600.0 * k, oy),
        Vec2::new(180.0 * k, 64.0 * k),
        "Back",
        false,
        20.0 * k,
    ) {
        menu.page = Page::Main;
    }
    let help = "Mount & Blade style melee: move the mouse toward a side, then hold your attack button to wind a blow from that side and release to strike. Hold your guard button to block; without a shield, block toward the red marker. Take and hold the banners to bleed the enemy's reinforcements.";
    ui.paragraph(
        world,
        fonts,
        Vec2::new(left, size.y - 90.0 * k),
        1240.0 * k,
        15.0 * k,
        Font::Regular,
        rgba(225, 210, 180, 0.95),
        help,
    );
    let _ = Vec4::ONE;
    action
}

/// The first page: where to go.
fn main_page(
    ui: &mut Ui,
    world: &mut World,
    fonts: &mut Fonts,
    menu: &mut MenuState,
    ctx: &Context,
    input: &Input,
) -> Option<Action> {
    let k = ui.scale;
    let size = ui.size;
    let w = 460.0 * k;
    let h = 62.0 * k;
    let x = size.x / 2.0 - w / 2.0;
    let mut y = 222.0 * k;
    let c = &ctx.campaign;
    let campaign_line = match c.team {
        None => "Eight battles of the wars of Outremer, 1177 – 1197".to_string(),
        Some(_) if crate::campaign::finished(c) => "The war is won".to_string(),
        Some(team) => {
            let next = crusader_sim::maps::spec(crate::campaign::BATTLES[c.next].map);
            format!("{} · next: {}", side_name(team), next.name)
        }
    };
    let entries: [(&str, String, Option<Page>); 7] = [
        (
            "Tutorial",
            if ctx.trained {
                "Movement, blows, blocks, bow, horse and command".into()
            } else {
                "Start here: learn to fight, ride and command".into()
            },
            None,
        ),
        ("Campaign", campaign_line, Some(Page::Campaign)),
        (
            "Skirmish",
            "One battle against the bots: any field, side and hour".into(),
            Some(Page::Battle),
        ),
        (
            "Local network",
            "Host a battle or join one on this network".into(),
            Some(Page::Lan),
        ),
        (
            "Online",
            "Join a battle on a server".into(),
            Some(Page::Online),
        ),
        (
            "Options",
            "Controls, HUD, sound and graphics".into(),
            Some(Page::Options),
        ),
        ("Quit", String::new(), None),
    ];
    let mut action = None;
    for (i, (title, line, page)) in entries.iter().enumerate() {
        let pos = Vec2::new(x, y);
        let sz = Vec2::new(w, h);
        let hover = ui.hovered(pos, sz);
        let highlight = i == 0 && !ctx.trained;
        ui.panel(
            pos,
            sz,
            if hover {
                rgba(120, 30, 22, 0.9)
            } else {
                rgba(22, 18, 14, 0.84)
            },
            5.0 * k,
        );
        ui.frame(
            pos,
            sz,
            1.5,
            if hover || highlight {
                rgba(230, 190, 110, 1.0)
            } else {
                rgba(130, 100, 64, 0.6)
            },
        );
        let title_y = if line.is_empty() { 40.0 } else { 29.0 } * k;
        ui.text(
            world,
            fonts,
            pos + Vec2::new(22.0 * k, title_y),
            25.0 * k,
            Font::Title,
            rgba(250, 236, 205, 1.0),
            Align::Left,
            title,
        );
        if !line.is_empty() {
            ui.text(
                world,
                fonts,
                pos + Vec2::new(22.0 * k, 51.0 * k),
                14.0 * k,
                Font::Regular,
                rgba(215, 195, 160, 1.0),
                Align::Left,
                line,
            );
        }
        if hover && ui.clicked {
            match (i, page) {
                (_, Some(p)) => menu.page = *p,
                (0, None) => action = Some(Action::Training),
                _ => action = Some(Action::Quit),
            }
        }
        y += h + 12.0 * k;
    }
    let _ = input;
    if !ctx.full_assets {
        ui.paragraph(
            world,
            fonts,
            Vec2::new(size.x / 2.0 - 360.0 * k, y + 24.0 * k),
            720.0 * k,
            14.0 * k,
            Font::Regular,
            rgba(240, 190, 130, 1.0),
            "The soldiers, horses, trees and houses from asset-tooling were not found, so simple stand-ins are drawn and everyone fights on foot. Run scripts/fetch-humanoid.sh once (about 45 MB) and start again.",
        );
    }
    controls_help(ui, world, fonts);
    action
}

fn controls_help(ui: &mut Ui, world: &mut World, fonts: &mut Fonts) {
    let k = ui.scale;
    let size = ui.size;
    let help = "Choose Options to customise battle controls, aiming sensitivity and the HUD. Press Esc during battle to pause or change settings.";
    ui.paragraph(
        world,
        fonts,
        Vec2::new(size.x / 2.0 - 640.0 * k, size.y - 64.0 * k),
        1280.0 * k,
        14.0 * k,
        Font::Regular,
        rgba(225, 210, 180, 0.95),
        help,
    );
}

/// The campaign: the eight battles in order, and the next one's briefing.
fn campaign_page(
    ui: &mut Ui,
    world: &mut World,
    fonts: &mut Fonts,
    menu: &mut MenuState,
    ctx: &Context,
    input: &Input,
) -> Option<Action> {
    use crate::campaign::BATTLES;
    let k = ui.scale;
    let size = ui.size;
    let c = &ctx.campaign;
    let left = size.x / 2.0 - 620.0 * k;
    let mut y = 230.0 * k;
    ui.shadowed(
        world,
        fonts,
        Vec2::new(left, y),
        20.0 * k,
        Font::Bold,
        rgba(235, 215, 170, 1.0),
        Align::Left,
        "The wars of Outremer",
    );
    y += 18.0 * k;
    for (i, b) in BATTLES.iter().enumerate() {
        let spec = maps::spec(b.map);
        let pos = Vec2::new(left, y);
        let sz = Vec2::new(420.0 * k, 64.0 * k);
        let (status, col, fill) = match c.team {
            Some(_) if i < c.next => ("Won", rgba(150, 210, 120, 1.0), rgba(30, 40, 22, 0.84)),
            Some(_) if i == c.next => ("Next", rgba(250, 210, 120, 1.0), rgba(120, 30, 22, 0.88)),
            _ => ("", rgba(150, 140, 120, 1.0), rgba(22, 18, 14, 0.7)),
        };
        ui.panel(pos, sz, fill, 5.0 * k);
        ui.frame(pos, sz, 1.5, rgba(130, 100, 64, 0.6));
        let dim = c.team.is_some() && i > c.next;
        let a = if dim { 0.55 } else { 1.0 };
        ui.text(
            world,
            fonts,
            pos + Vec2::new(16.0 * k, 28.0 * k),
            21.0 * k,
            Font::Bold,
            rgba(250, 238, 210, a),
            Align::Left,
            spec.name,
        );
        ui.text(
            world,
            fonts,
            pos + Vec2::new(16.0 * k, 50.0 * k),
            14.0 * k,
            Font::Regular,
            rgba(215, 195, 160, a),
            Align::Left,
            spec.date,
        );
        ui.text(
            world,
            fonts,
            pos + Vec2::new(sz.x - 16.0 * k, 38.0 * k),
            16.0 * k,
            Font::Bold,
            col,
            Align::Right,
            status,
        );
        y += sz.y + 10.0 * k;
    }

    let rx = size.x / 2.0 - 160.0 * k;
    let ry = 248.0 * k;
    let pw = 780.0 * k;
    ui.panel(
        Vec2::new(rx, ry),
        Vec2::new(pw, 330.0 * k),
        rgba(16, 12, 9, 0.84),
        6.0 * k,
    );
    let mut action = None;
    let button_y = ry + 350.0 * k;
    let big = Vec2::new(340.0 * k, 60.0 * k);
    match c.team {
        None => {
            title(
                ui,
                world,
                fonts,
                Vec2::new(rx + 22.0 * k, ry + 46.0 * k),
                "Choose your side",
            );
            ui.paragraph(
                world,
                fonts,
                Vec2::new(rx + 22.0 * k, ry + 86.0 * k),
                pw - 44.0 * k,
                17.0 * k,
                Font::Regular,
                rgba(230, 215, 185, 1.0),
                "Fight the eight battles of the wars in Outremer in order, from the rout at Montgisard to the advance to Beirut. Win each to march on to the next; the hosts grow larger and the enemy more seasoned as the war goes on. Your progress is kept between sessions.",
            );
            for (i, team) in [Team::Crusaders, Team::Saracens].into_iter().enumerate() {
                if ui.button(
                    world,
                    fonts,
                    Vec2::new(rx + i as f32 * (big.x + 20.0 * k), button_y),
                    big,
                    &format!("Fight for {}", side_name(team)),
                    false,
                    20.0 * k,
                ) {
                    action = Some(Action::NewCampaign(team));
                }
            }
        }
        Some(team) if crate::campaign::finished(c) => {
            title(
                ui,
                world,
                fonts,
                Vec2::new(rx + 22.0 * k, ry + 46.0 * k),
                "The war is won",
            );
            let text = format!(
                "{} carried every field from Montgisard to Beirut. You slew {} men and fell {} times along the way.",
                side_name(team),
                c.kills,
                c.deaths
            );
            ui.paragraph(
                world,
                fonts,
                Vec2::new(rx + 22.0 * k, ry + 86.0 * k),
                pw - 44.0 * k,
                18.0 * k,
                Font::Regular,
                rgba(230, 215, 185, 1.0),
                &text,
            );
            if ui.button(
                world,
                fonts,
                Vec2::new(rx, button_y),
                big,
                "Begin anew",
                false,
                20.0 * k,
            ) {
                action = Some(Action::AbandonCampaign);
            }
        }
        Some(team) => {
            let b = &BATTLES[c.next];
            let spec = maps::spec(b.map);
            title(
                ui,
                world,
                fonts,
                Vec2::new(rx + 22.0 * k, ry + 46.0 * k),
                spec.name,
            );
            ui.text(
                world,
                fonts,
                Vec2::new(rx + pw - 20.0 * k, ry + 46.0 * k),
                16.0 * k,
                Font::Regular,
                rgba(210, 190, 150, 1.0),
                Align::Right,
                spec.date,
            );
            ui.paragraph(
                world,
                fonts,
                Vec2::new(rx + 22.0 * k, ry + 86.0 * k),
                pw - 44.0 * k,
                17.0 * k,
                Font::Regular,
                rgba(230, 215, 185, 1.0),
                b.briefing(team),
            );
            let facts = format!(
                "Battle {} of {} · {} men a side · {} · the hour: {}    —    so far {} slain, {} times fallen",
                c.next + 1,
                BATTLES.len(),
                b.army_size,
                if b.difficulty < 0.45 {
                    "green enemy"
                } else if b.difficulty < 0.65 {
                    "seasoned enemy"
                } else {
                    "veteran enemy"
                },
                HOURS[b.hour].to_lowercase(),
                c.kills,
                c.deaths
            );
            ui.paragraph(
                world,
                fonts,
                Vec2::new(rx + 22.0 * k, ry + 290.0 * k),
                pw - 44.0 * k,
                13.0 * k,
                Font::Regular,
                rgba(200, 180, 140, 1.0),
                &facts,
            );
            if ui.button(
                world,
                fonts,
                Vec2::new(rx, button_y),
                big,
                "March to battle",
                true,
                22.0 * k,
            ) || input.hit(KeyCode::Enter)
            {
                action = Some(Action::Campaign);
            }
            if ui.button(
                world,
                fonts,
                Vec2::new(rx + big.x + 20.0 * k, button_y),
                Vec2::new(220.0 * k, big.y),
                "Abandon campaign",
                false,
                16.0 * k,
            ) {
                action = Some(Action::AbandonCampaign);
            }
        }
    }
    if back(
        ui,
        world,
        fonts,
        Vec2::new(rx + pw - 220.0 * k, button_y + 5.0 * k),
    ) {
        menu.page = Page::Main;
    }
    action
}

fn title(ui: &mut Ui, world: &mut World, fonts: &mut Fonts, at: Vec2, text: &str) {
    let k = ui.scale;
    ui.text(
        world,
        fonts,
        at,
        30.0 * k,
        Font::Title,
        rgba(245, 222, 170, 1.0),
        Align::Left,
        text,
    );
}

/// The options, as rows of label, value and controls, from `origin` (top-left of a 760-wide
/// panel at scale 1). Returns the panel's bottom.
pub fn options_panel(
    ui: &mut Ui,
    world: &mut World,
    fonts: &mut Fonts,
    o: &mut Options,
    origin: Vec2,
) -> f32 {
    use crate::settings::{FOV_RANGE, SENSITIVITY_RANGE};
    let k = ui.scale;
    let w = 760.0 * k;
    let row_h = 58.0 * k;
    let rows = 10.0;
    let h = 70.0 * k + rows * row_h + 10.0 * k;
    ui.panel(origin, Vec2::new(w, h), rgba(16, 12, 9, 0.88), 6.0 * k);
    ui.frame(origin, Vec2::new(w, h), 1.5, rgba(150, 120, 80, 0.6));
    title(
        ui,
        world,
        fonts,
        origin + Vec2::new(24.0 * k, 44.0 * k),
        "Options",
    );
    if ui.button(
        world,
        fonts,
        origin + Vec2::new(495., 12.) * k,
        Vec2::new(235., 46.) * k,
        "Edit controls",
        false,
        18. * k,
    ) {
        ui.open_controls = true;
    }
    let mut y = origin.y + 70.0 * k;
    let label = |ui: &mut Ui, world: &mut World, fonts: &mut Fonts, y: f32, text: &str| {
        ui.text(
            world,
            fonts,
            Vec2::new(origin.x + 24.0 * k, y + 30.0 * k),
            18.0 * k,
            Font::Bold,
            rgba(235, 215, 170, 1.0),
            Align::Left,
            text,
        );
    };
    let small = Vec2::new(48.0 * k, 42.0 * k);
    let cx = origin.x + 300.0 * k;
    // A value between − and + buttons; returns −1, 0 or +1.
    let stepper = |ui: &mut Ui, world: &mut World, fonts: &mut Fonts, y: f32, value: &str| -> i32 {
        let mut step = 0;
        if ui.button(world, fonts, Vec2::new(cx, y), small, "–", false, 22.0 * k) {
            step = -1;
        }
        ui.text(
            world,
            fonts,
            Vec2::new(cx + small.x + 80.0 * k, y + 28.0 * k),
            18.0 * k,
            Font::Bold,
            rgba(250, 238, 210, 1.0),
            Align::Center,
            value,
        );
        if ui.button(
            world,
            fonts,
            Vec2::new(cx + small.x + 160.0 * k, y),
            small,
            "+",
            false,
            22.0 * k,
        ) {
            step = 1;
        }
        step
    };
    let percent = |v: f32| format!("{:.0} %", v * 100.0);

    label(ui, world, fonts, y, "Master volume");
    let s = stepper(ui, world, fonts, y, &percent(o.master_volume));
    o.master_volume = (o.master_volume + s as f32 * 0.1).clamp(0.0, 1.0);
    y += row_h;

    label(ui, world, fonts, y, "Effects volume");
    let s = stepper(ui, world, fonts, y, &percent(o.effects_volume));
    o.effects_volume = (o.effects_volume + s as f32 * 0.1).clamp(0.0, 1.0);
    y += row_h;

    label(ui, world, fonts, y, "Mouse sensitivity");
    let s = stepper(
        ui,
        world,
        fonts,
        y,
        &format!("{:.1}", o.sensitivity * 1000.0),
    );
    if s != 0 {
        o.sensitivity = (o.sensitivity * 1.15f32.powi(s))
            .clamp(SENSITIVITY_RANGE.0 as f32, SENSITIVITY_RANGE.1 as f32);
    }
    y += row_h;

    label(ui, world, fonts, y, "Invert mouse");
    for (i, (name, on)) in [("Off", false), ("On", true)].into_iter().enumerate() {
        if ui.button(
            world,
            fonts,
            Vec2::new(cx + i as f32 * 128.0 * k, y),
            Vec2::new(118.0 * k, 42.0 * k),
            name,
            o.invert_y == on,
            16.0 * k,
        ) {
            o.invert_y = on;
        }
    }
    y += row_h;

    label(ui, world, fonts, y, "Field of view");
    let s = stepper(ui, world, fonts, y, &format!("{:.0}°", o.fov));
    o.fov = (o.fov + s as f32 * 4.0).clamp(FOV_RANGE.0 as f32, FOV_RANGE.1 as f32);
    y += row_h;

    label(ui, world, fonts, y, "Graphics");
    for (i, q) in Quality::ALL.into_iter().enumerate() {
        if ui.button(
            world,
            fonts,
            Vec2::new(cx + i as f32 * 128.0 * k, y),
            Vec2::new(118.0 * k, 42.0 * k),
            q.name(),
            o.quality == q,
            16.0 * k,
        ) {
            o.quality = q;
        }
    }
    y += row_h;

    label(ui, world, fonts, y, "Frame counter");
    for (i, (name, on)) in [("Off", false), ("On", true)].into_iter().enumerate() {
        if ui.button(
            world,
            fonts,
            Vec2::new(cx + i as f32 * 128.0 * k, y),
            Vec2::new(118.0 * k, 42.0 * k),
            name,
            o.show_fps == on,
            16.0 * k,
        ) {
            o.show_fps = on;
        }
    }
    for (name, value, min, max) in [
        ("Aim sensitivity", &mut o.aim_scale, 25, 125),
        ("HUD scale", &mut o.hud_scale, 85, 120),
    ] {
        y += row_h;
        label(ui, world, fonts, y, name);
        *value = (*value + 5 * stepper(ui, world, fonts, y, &format!("{value} %"))).clamp(min, max);
    }
    y += row_h;
    label(ui, world, fonts, y, "Combat hints");
    for (i, (name, on)) in [("Off", false), ("On", true)].into_iter().enumerate() {
        if ui.button(
            world,
            fonts,
            Vec2::new(cx + i as f32 * 128.0 * k, y),
            Vec2::new(118.0 * k, 42.0 * k),
            name,
            o.show_hints == on,
            16.0 * k,
        ) {
            o.show_hints = on;
        }
    }
    origin.y + h
}
