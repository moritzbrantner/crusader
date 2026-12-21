//! The menu's pages for playing with others: the local network (games found by broadcast, and
//! hosting one) and online servers (a list the player keeps, asked what they are playing).
//! Both join over WebTransport through [`crate::net`].

use glam::Vec2;
use render_engine::world::World;
use winit::keyboard::KeyCode;

use crusader_server::query::Found;
use crusader_sim::maps;

use crate::game::{ARMY_SIZES, DIFFICULTIES, Input, MenuState};
use crate::menu::{Action, Context, Page};
use crate::ui::{Align, Font, Fonts, Ui, rgba};

/// A text field being edited on these pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    Server,
}

/// A one-line text field. Clicking focuses it; typing edits it while focused; returns true
/// when Enter is pressed in it.
#[allow(clippy::too_many_arguments)]
fn text_field(
    ui: &mut Ui,
    world: &mut World,
    fonts: &mut Fonts,
    pos: Vec2,
    size: Vec2,
    value: &mut String,
    focused: &mut bool,
    placeholder: &str,
    max: usize,
    input: &Input,
) -> bool {
    let k = ui.scale;
    let hover = ui.hovered(pos, size);
    if ui.clicked {
        *focused = hover;
    }
    ui.panel(pos, size, rgba(12, 9, 7, 0.9), 4.0 * k);
    ui.frame(
        pos,
        size,
        1.5,
        if *focused {
            rgba(230, 190, 110, 1.0)
        } else {
            rgba(130, 100, 64, 0.6)
        },
    );
    let mut submitted = false;
    if *focused {
        for c in input.typed.chars() {
            if value.chars().count() < max {
                value.push(c);
            }
        }
        if input.hit(KeyCode::Backspace) {
            value.pop();
        }
        if input.hit(KeyCode::Enter) || input.hit(KeyCode::NumpadEnter) {
            submitted = true;
        }
    }
    let shown = if value.is_empty() && !*focused {
        placeholder.to_string()
    } else if *focused {
        format!("{value}|")
    } else {
        value.clone()
    };
    ui.text(
        world,
        fonts,
        pos + Vec2::new(12.0 * k, size.y / 2.0 + 6.0 * k),
        17.0 * k,
        Font::Regular,
        if value.is_empty() && !*focused {
            rgba(160, 145, 120, 0.8)
        } else {
            rgba(250, 238, 210, 1.0)
        },
        Align::Left,
        &shown,
    );
    submitted
}

fn label(ui: &mut Ui, world: &mut World, fonts: &mut Fonts, at: Vec2, text: &str) {
    let k = ui.scale;
    ui.shadowed(
        world,
        fonts,
        at,
        19.0 * k,
        Font::Bold,
        rgba(235, 215, 170, 1.0),
        Align::Left,
        text,
    );
}

fn note(ui: &mut Ui, world: &mut World, fonts: &mut Fonts, at: Vec2, width: f32, text: &str) {
    let k = ui.scale;
    ui.paragraph(
        world,
        fonts,
        at,
        width,
        14.0 * k,
        Font::Regular,
        rgba(215, 198, 165, 0.95),
        text,
    );
}

/// The player's name, editable; asks to keep it when changed.
fn name_row(
    ui: &mut Ui,
    world: &mut World,
    fonts: &mut Fonts,
    menu: &mut MenuState,
    ctx: &Context,
    input: &Input,
    at: Vec2,
) -> Option<Action> {
    let k = ui.scale;
    label(ui, world, fonts, at + Vec2::new(0.0, 30.0 * k), "Your name");
    let entry = menu.name_entry.get_or_insert_with(|| ctx.name.clone());
    let mut focused = menu.focus == Some(Field::Name);
    let was = focused;
    let submitted = text_field(
        ui,
        world,
        fonts,
        at + Vec2::new(150.0 * k, 0.0),
        Vec2::new(300.0 * k, 44.0 * k),
        entry,
        &mut focused,
        "Crusader",
        crusader_sim::wire::MAX_NAME,
        input,
    );
    if focused {
        menu.focus = Some(Field::Name);
    } else if was {
        menu.focus = None;
    }
    let entry = entry.trim().to_string();
    if (submitted || (was && !focused)) && !entry.is_empty() && entry != ctx.name {
        menu.focus = None;
        return Some(Action::SetName(entry));
    }
    None
}

/// One server in a list: its name, field, people and ping, and a Join button. Returns whether
/// Join was pressed.
fn server_row(
    ui: &mut Ui,
    world: &mut World,
    fonts: &mut Fonts,
    at: Vec2,
    width: f32,
    f: &Found,
) -> bool {
    let k = ui.scale;
    let h = 58.0 * k;
    ui.panel(at, Vec2::new(width, h), rgba(22, 18, 14, 0.84), 5.0 * k);
    ui.frame(at, Vec2::new(width, h), 1.5, rgba(130, 100, 64, 0.6));
    ui.text(
        world,
        fonts,
        at + Vec2::new(14.0 * k, 25.0 * k),
        18.0 * k,
        Font::Bold,
        rgba(250, 238, 210, 1.0),
        Align::Left,
        &f.info.name,
    );
    let compatible = f.info.version == crusader_sim::wire::WIRE_VERSION;
    let line = format!(
        "{} · {}/{} people · {} ms · {}",
        maps::spec(f.info.map).name,
        f.info.people,
        f.info.max_people,
        f.ping.as_millis(),
        if compatible {
            f.addr.ip().to_string()
        } else {
            "another version of the game".to_string()
        }
    );
    ui.text(
        world,
        fonts,
        at + Vec2::new(14.0 * k, 46.0 * k),
        13.0 * k,
        Font::Regular,
        rgba(215, 195, 160, 1.0),
        Align::Left,
        &line,
    );
    let bw = Vec2::new(110.0 * k, 40.0 * k);
    compatible
        && f.info.people < f.info.max_people
        && ui.button(
            world,
            fonts,
            at + Vec2::new(width - bw.x - 9.0 * k, 9.0 * k),
            bw,
            "Join",
            true,
            17.0 * k,
        )
}

fn error_line(
    ui: &mut Ui,
    world: &mut World,
    fonts: &mut Fonts,
    ctx: &Context,
    at: Vec2,
    width: f32,
) {
    if let Some(e) = &ctx.error {
        let k = ui.scale;
        ui.paragraph(
            world,
            fonts,
            at,
            width,
            15.0 * k,
            Font::Bold,
            rgba(240, 150, 110, 1.0),
            e,
        );
    }
}

/// Games on this network, and hosting one.
pub fn lan_page(
    ui: &mut Ui,
    world: &mut World,
    fonts: &mut Fonts,
    menu: &mut MenuState,
    ctx: &Context,
    input: &Input,
) -> Option<Action> {
    let k = ui.scale;
    let size = ui.size;
    let left = size.x / 2.0 - 620.0 * k;
    let right = size.x / 2.0 + 20.0 * k;
    let top = 222.0 * k;
    let mut action = name_row(ui, world, fonts, menu, ctx, input, Vec2::new(left, top));

    // Hosting.
    let mut y = top + 100.0 * k;
    label(ui, world, fonts, Vec2::new(left, y), "Host a battle");
    y += 14.0 * k;
    let field = maps::spec(maps::MapId::ALL[menu.map]);
    let host_text = format!(
        "{} first, then the other fields in turn · armies of {} · {} bots. Change these on the Skirmish page. Others on this network see it under Games on this network; across the internet, forward UDP ports 4433 and 4434 to this machine and give them your address.",
        field.name,
        ARMY_SIZES[menu.size].0,
        DIFFICULTIES[menu.difficulty].1.to_lowercase(),
    );
    note(
        ui,
        world,
        fonts,
        Vec2::new(left, y + 16.0 * k),
        580.0 * k,
        &host_text,
    );
    y += 110.0 * k;
    if ui.button(
        world,
        fonts,
        Vec2::new(left, y),
        Vec2::new(280.0 * k, 56.0 * k),
        "Host and join",
        true,
        20.0 * k,
    ) {
        action = Some(Action::HostLan);
    }
    if ui.button(
        world,
        fonts,
        Vec2::new(left + 300.0 * k, y),
        Vec2::new(200.0 * k, 56.0 * k),
        "Skirmish settings",
        false,
        16.0 * k,
    ) {
        menu.page = Page::Battle;
    }
    error_line(
        ui,
        world,
        fonts,
        ctx,
        Vec2::new(left, y + 90.0 * k),
        580.0 * k,
    );

    // Found.
    let mut y = top;
    label(
        ui,
        world,
        fonts,
        Vec2::new(right, y + 30.0 * k),
        if ctx.searching && ctx.lan.is_empty() {
            "Games on this network (looking...)"
        } else {
            "Games on this network"
        },
    );
    y += 50.0 * k;
    if ctx.lan.is_empty() {
        note(
            ui,
            world,
            fonts,
            Vec2::new(right, y + 10.0 * k),
            600.0 * k,
            "None found yet. Games hosted on this network appear here by themselves; the list is asked again every few seconds.",
        );
    }
    for f in ctx.lan.iter().take(8) {
        if server_row(ui, world, fonts, Vec2::new(right, y), 600.0 * k, f) {
            action = Some(Action::Join(f.clone()));
        }
        y += 66.0 * k;
    }
    back_button(ui, world, fonts, menu, Vec2::new(left, size.y - 140.0 * k));
    action
}

/// Servers on the internet: a list the player keeps.
pub fn online_page(
    ui: &mut Ui,
    world: &mut World,
    fonts: &mut Fonts,
    menu: &mut MenuState,
    ctx: &Context,
    input: &Input,
) -> Option<Action> {
    let k = ui.scale;
    let size = ui.size;
    let left = size.x / 2.0 - 620.0 * k;
    let right = size.x / 2.0 + 20.0 * k;
    let top = 222.0 * k;
    let mut action = name_row(ui, world, fonts, menu, ctx, input, Vec2::new(left, top));

    let mut y = top + 100.0 * k;
    label(ui, world, fonts, Vec2::new(left, y), "Add a server");
    y += 16.0 * k;
    let mut focused = menu.focus == Some(Field::Server);
    let was = focused;
    let submitted = text_field(
        ui,
        world,
        fonts,
        Vec2::new(left, y),
        Vec2::new(400.0 * k, 46.0 * k),
        &mut menu.server_entry,
        &mut focused,
        "host or host:port",
        80,
        input,
    );
    if focused {
        menu.focus = Some(Field::Server);
    } else if was {
        menu.focus = None;
    }
    let add = ui.button(
        world,
        fonts,
        Vec2::new(left + 420.0 * k, y),
        Vec2::new(160.0 * k, 46.0 * k),
        "Add",
        false,
        18.0 * k,
    );
    if (add || submitted) && !menu.server_entry.trim().is_empty() {
        action = Some(Action::AddServer(menu.server_entry.trim().to_string()));
        menu.server_entry.clear();
    }
    note(
        ui,
        world,
        fonts,
        Vec2::new(left, y + 70.0 * k),
        580.0 * k,
        "A server is anyone running crusader-server (cargo run --release -p crusader-server), or a game hosted from the Local network page with its ports forwarded. Servers are asked what they are playing every few seconds; Remove takes one off your list.",
    );
    error_line(
        ui,
        world,
        fonts,
        ctx,
        Vec2::new(left, y + 170.0 * k),
        580.0 * k,
    );

    let mut y = top;
    label(
        ui,
        world,
        fonts,
        Vec2::new(right, y + 30.0 * k),
        if ctx.searching && ctx.online.is_empty() {
            "Servers (asking...)"
        } else {
            "Servers"
        },
    );
    y += 50.0 * k;
    if ctx.servers.is_empty() {
        note(
            ui,
            world,
            fonts,
            Vec2::new(right, y + 10.0 * k),
            600.0 * k,
            "No servers yet: add one by its address.",
        );
    }
    for address in ctx.servers.iter().take(8) {
        let target = crusader_server::query::target_of(address);
        let found = ctx
            .online
            .iter()
            .find(|f| target.is_some_and(|t| t.ip() == f.addr.ip() && t.port() == f.addr.port()));
        let row_w = 600.0 * k - 120.0 * k;
        match found {
            Some(f) => {
                if server_row(ui, world, fonts, Vec2::new(right, y), row_w, f) {
                    action = Some(Action::Join(f.clone()));
                }
            }
            None => {
                let h = 58.0 * k;
                ui.panel(
                    Vec2::new(right, y),
                    Vec2::new(row_w, h),
                    rgba(22, 18, 14, 0.7),
                    5.0 * k,
                );
                ui.text(
                    world,
                    fonts,
                    Vec2::new(right + 14.0 * k, y + 25.0 * k),
                    18.0 * k,
                    Font::Bold,
                    rgba(200, 185, 160, 1.0),
                    Align::Left,
                    address,
                );
                ui.text(
                    world,
                    fonts,
                    Vec2::new(right + 14.0 * k, y + 46.0 * k),
                    13.0 * k,
                    Font::Regular,
                    rgba(190, 160, 130, 1.0),
                    Align::Left,
                    if target.is_none() {
                        "not an address"
                    } else if ctx.searching {
                        "asking..."
                    } else {
                        "no answer"
                    },
                );
            }
        }
        if ui.button(
            world,
            fonts,
            Vec2::new(right + row_w + 10.0 * k, y + 9.0 * k),
            Vec2::new(110.0 * k, 40.0 * k),
            "Remove",
            false,
            15.0 * k,
        ) {
            action = Some(Action::RemoveServer(address.clone()));
        }
        y += 66.0 * k;
    }
    back_button(ui, world, fonts, menu, Vec2::new(left, size.y - 140.0 * k));
    action
}

fn back_button(ui: &mut Ui, world: &mut World, fonts: &mut Fonts, menu: &mut MenuState, at: Vec2) {
    let k = ui.scale;
    if ui.button(
        world,
        fonts,
        at,
        Vec2::new(220.0 * k, 50.0 * k),
        "Back",
        false,
        19.0 * k,
    ) {
        menu.page = Page::Main;
        menu.focus = None;
    }
}

/// The screen while joining: where, and a way back.
pub fn joining(ui: &mut Ui, world: &mut World, fonts: &mut Fonts, address: &str, t: f32) -> bool {
    let k = ui.scale;
    let size = ui.size;
    ui.rect(Vec2::ZERO, size, rgba(8, 6, 4, 0.6));
    let dots = ".".repeat(1 + (t * 2.0) as usize % 3);
    ui.shadowed(
        world,
        fonts,
        Vec2::new(size.x / 2.0, size.y / 2.0 - 30.0 * k),
        34.0 * k,
        Font::Title,
        rgba(245, 225, 180, 1.0),
        Align::Center,
        &format!("Joining {address}{dots}"),
    );
    let bw = Vec2::new(220.0 * k, 50.0 * k);
    ui.button(
        world,
        fonts,
        Vec2::new(size.x / 2.0 - bw.x / 2.0, size.y / 2.0 + 20.0 * k),
        bw,
        "Cancel",
        false,
        19.0 * k,
    )
}
