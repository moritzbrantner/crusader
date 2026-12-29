//! The command line.

use crusader_sim::Team;
use crusader_sim::maps::MapId;

use crate::{menu, settings};

pub struct Args {
    pub screenshot: Option<String>,
    pub map: MapId,
    pub seconds: f32,
    pub team: Team,
    pub size: usize,
    pub view: String,
    pub width: u32,
    pub height: u32,
    pub shots: usize,
    pub demo: bool,
    pub bench: usize,
    pub quality: settings::Quality,
    pub pose: String,
    pub class: Option<crusader_sim::soldier::Class>,
    pub hour: usize,
    pub cycle_at: Option<f32>,
    /// The menu page a `--view menu` capture shows.
    pub page: menu::Page,
    pub controls: bool,
    /// A campaign in progress for captures: the next battle's index.
    pub campaign: Option<usize>,
    /// What `--view near` looks at.
    pub near: Vec<Near>,
}

/// A thing on the field to stand before: `trebuchet`, `tower:2` (the third tower) or
/// `well:0:4:1.7:30` (4 m away, 1.7 m up, 30 degrees round from its front).
pub struct Near {
    pub name: String,
    pub nth: usize,
    pub distance: f32,
    pub height: f32,
    pub bearing: f32,
}

impl Near {
    fn parse(text: &str) -> Self {
        let mut parts = text.split(':');
        let name = parts.next().unwrap_or_default().to_lowercase();
        let mut number = |or: f32| parts.next().and_then(|v| v.parse().ok()).unwrap_or(or);
        Self {
            name,
            nth: number(0.0) as usize,
            distance: number(6.0),
            height: number(1.7),
            bearing: number(35.0),
        }
    }
}

pub fn parse() -> Args {
    let mut a = Args {
        screenshot: None,
        map: MapId::Hattin,
        seconds: 30.0,
        team: Team::Crusaders,
        size: 48,
        view: "first".into(),
        width: 1600,
        height: 900,
        shots: 1,
        demo: false,
        bench: 0,
        quality: settings::Quality::Medium,
        pose: "idle".into(),
        class: None,
        hour: 0,
        cycle_at: None,
        page: menu::Page::Main,
        controls: false,
        campaign: None,
        near: Vec::new(),
    };
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        let next = args.get(i + 1).cloned().unwrap_or_default();
        match args[i].as_str() {
            "--screenshot" => a.screenshot = Some(next),
            "--map" => a.map = MapId::named(&next).unwrap_or(MapId::Hattin),
            "--seconds" => a.seconds = next.parse().unwrap_or(30.0),
            "--team" => {
                a.team = if next == "saracens" {
                    Team::Saracens
                } else {
                    Team::Crusaders
                }
            }
            "--size" => a.size = next.parse().unwrap_or(48),
            "--view" => a.view = next,
            "--width" => a.width = next.parse().unwrap_or(1600),
            "--height" => a.height = next.parse().unwrap_or(900),
            "--shots" => a.shots = next.parse().unwrap_or(1),
            "--quality" => {
                a.quality = match next.as_str() {
                    "low" => settings::Quality::Low,
                    "high" => settings::Quality::High,
                    _ => settings::Quality::Medium,
                }
            }
            "--bench" => a.bench = next.parse().unwrap_or(0),
            "--pose" => a.pose = next,
            "--of" => a.near = next.split(',').map(Near::parse).collect(),
            "--campaign" => a.campaign = next.parse().ok(),
            "--page" => {
                a.controls = next == "controls";
                a.page = match next.as_str() {
                    "battle" => menu::Page::Battle,
                    "campaign" => menu::Page::Campaign,
                    "options" | "controls" => menu::Page::Options,
                    "lan" => menu::Page::Lan,
                    "online" => menu::Page::Online,
                    _ => menu::Page::Main,
                }
            }
            "--cycle-at" => {
                a.cycle_at = next
                    .parse::<f32>()
                    .ok()
                    .filter(|v| v.is_finite() && *v >= 0.)
            }
            "--hour" => {
                a.hour = crusader_sim::maps::Hour::named(&next)
                    .unwrap_or(crusader_sim::maps::Hour::Own) as usize
            }
            "--class" => {
                use crusader_sim::soldier::Class::*;
                a.class = match next.as_str() {
                    "knight" => Some(Knight),
                    "sergeant" => Some(Sergeant),
                    "crossbowman" => Some(Crossbowman),
                    "hospitaller" => Some(Hospitaller),
                    "templar" => Some(Templar),
                    "mamluk" => Some(Mamluk),
                    "spearman" => Some(Spearman),
                    "archer" => Some(Archer),
                    "ghulam" => Some(Ghulam),
                    "horsearcher" => Some(HorseArcher),
                    "camel" => Some(CamelArcher),
                    _ => None,
                }
            }
            "--demo" => {
                a.demo = true;
                i += 1;
                continue;
            }
            _ => {
                i += 1;
                continue;
            }
        }
        i += 2;
    }
    a
}
