//! The player's options and the campaign's progress, declared, validated and persisted with the
//! owner's `settings-core`: one registry of definitions, the player's overrides in a
//! [`SettingsState`], and one versioned JSON snapshot per scope, replaced atomically on disk.
//!
//! Options (volume, mouse, field of view, graphics, the last menu choices) are the `User` scope in
//! `options.json`; the campaign is the `Save` scope in `campaign.json`. Both live in
//! `$CRUSADER_HOME`, else `$XDG_CONFIG_HOME/crusader`, else `~/.config/crusader`.

use std::path::{Path, PathBuf};

use settings_core::{
    ApplyMode, AtomicSettingsStorage, PreservedEntries, SettingDefinition, SettingId, SettingKind,
    SettingScope, SettingValue, SettingsRegistry, SettingsState, export_scope_json,
    import_scope_json,
};

pub mod keys {
    pub const MASTER_VOLUME: &str = "audio.master_volume";
    pub const EFFECTS_VOLUME: &str = "audio.effects_volume";
    pub const SENSITIVITY: &str = "input.mouse_sensitivity";
    pub const INVERT_Y: &str = "input.invert_y";
    pub const FOV: &str = "camera.field_of_view";
    pub const QUALITY: &str = "graphics.quality";
    pub const BINDINGS: &str = "input.bindings";
    pub const HUD_SCALE: &str = "hud.scale";
    pub const SHOW_HINTS: &str = "hud.hints";
    pub const AIM_SCALE: &str = "input.aim_multiplier";
    pub const SHOW_FPS: &str = "hud.show_fps";
    pub const MENU_MAP: &str = "menu.map";
    pub const MENU_TEAM: &str = "menu.team";
    pub const MENU_SIZE: &str = "menu.army_size";
    pub const MENU_DIFFICULTY: &str = "menu.difficulty";
    pub const MENU_HOUR: &str = "menu.hour";
    pub const CAMPAIGN_TEAM: &str = "campaign.team";
    pub const CAMPAIGN_NEXT: &str = "campaign.next_battle";
    pub const CAMPAIGN_KILLS: &str = "campaign.kills";
    pub const CAMPAIGN_DEATHS: &str = "campaign.deaths";
    pub const TRAINED: &str = "campaign.trained";
    pub const PLAYER_NAME: &str = "multiplayer.name";
    pub const SERVERS: &str = "multiplayer.servers";
}

/// How much the renderer draws: grass density and reach, and how far the sun's shadows go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Low,
    Medium,
    High,
}

impl Quality {
    pub const ALL: [Quality; 3] = [Quality::Low, Quality::Medium, Quality::High];

    pub fn name(self) -> &'static str {
        match self {
            Quality::Low => "Low",
            Quality::Medium => "Medium",
            Quality::High => "High",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Quality::Low => "low",
            Quality::Medium => "medium",
            Quality::High => "high",
        }
    }

    fn from_key(key: &str) -> Self {
        match key {
            "low" => Quality::Low,
            "high" => Quality::High,
            _ => Quality::Medium,
        }
    }

    pub fn grass(self) -> render_engine::grass::GrassView {
        match self {
            Quality::Low => render_engine::grass::GrassView::LOW,
            Quality::Medium => render_engine::grass::GrassView::MEDIUM,
            Quality::High => render_engine::grass::GrassView::HIGH,
        }
    }

    /// How far the sun's cascaded shadows reach, in metres.
    pub fn shadow_distance(self) -> f32 {
        match self {
            Quality::Low => 90.0,
            Quality::Medium => 180.0,
            Quality::High => 260.0,
        }
    }
}

/// The options as the game uses them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// 0..1, perceptual (game-audio squares it into gain).
    pub master_volume: f32,
    pub effects_volume: f32,
    /// Radians of turn per pixel of mouse motion.
    pub sensitivity: f32,
    pub invert_y: bool,
    /// Vertical field of view in first person, in degrees.
    pub fov: f32,
    pub quality: Quality,
    pub show_fps: bool,
    pub hud_scale: i32,
    pub show_hints: bool,
    pub aim_scale: i32,
}

/// The campaign's progress.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Campaign {
    /// The side the campaign is fought for; `None` before one is begun.
    pub team: Option<crusader_sim::Team>,
    /// The index into [`crate::campaign::BATTLES`] of the battle to fight next.
    pub next: usize,
    pub kills: u32,
    pub deaths: u32,
}

pub const SENSITIVITY_RANGE: (f64, f64) = (0.0004, 0.01);
pub const FOV_RANGE: (i64, i64) = (60, 100);

fn id(key: &str) -> SettingId {
    SettingId::new(key).expect("a valid setting id")
}

fn define(
    registry: &mut SettingsRegistry,
    key: &str,
    kind: SettingKind,
    default: SettingValue,
    scope: SettingScope,
) {
    registry
        .register(SettingDefinition {
            id: id(key),
            kind,
            default,
            scope,
            apply_mode: ApplyMode::Immediate,
            availability: None,
        })
        .expect("the game's settings are well formed");
}

/// Every setting the game declares.
pub fn registry() -> SettingsRegistry {
    use SettingScope::{Save, User};
    let mut r = SettingsRegistry::new();
    let unit = || SettingKind::Number { min: 0.0, max: 1.0 };
    define(
        &mut r,
        keys::MASTER_VOLUME,
        unit(),
        SettingValue::Number(0.8),
        User,
    );
    define(
        &mut r,
        keys::EFFECTS_VOLUME,
        unit(),
        SettingValue::Number(1.0),
        User,
    );
    define(
        &mut r,
        keys::SENSITIVITY,
        SettingKind::Number {
            min: SENSITIVITY_RANGE.0,
            max: SENSITIVITY_RANGE.1,
        },
        SettingValue::Number(0.0022),
        User,
    );
    define(
        &mut r,
        keys::INVERT_Y,
        SettingKind::Bool,
        SettingValue::Bool(false),
        User,
    );
    define(
        &mut r,
        keys::FOV,
        SettingKind::Integer {
            min: FOV_RANGE.0,
            max: FOV_RANGE.1,
        },
        SettingValue::Integer(72),
        User,
    );
    define(
        &mut r,
        keys::QUALITY,
        SettingKind::Choice {
            options: Quality::ALL.iter().map(|q| q.key().to_string()).collect(),
        },
        SettingValue::Choice("medium".into()),
        User,
    );
    define(
        &mut r,
        keys::SHOW_FPS,
        SettingKind::Bool,
        SettingValue::Bool(false),
        User,
    );
    define(
        &mut r,
        keys::BINDINGS,
        SettingKind::Text {
            min_chars: 0,
            max_chars: 16384,
        },
        SettingValue::Text(String::new()),
        User,
    );
    define(
        &mut r,
        keys::HUD_SCALE,
        SettingKind::Integer { min: 85, max: 120 },
        SettingValue::Integer(100),
        User,
    );
    define(
        &mut r,
        keys::SHOW_HINTS,
        SettingKind::Bool,
        SettingValue::Bool(true),
        User,
    );
    define(
        &mut r,
        keys::AIM_SCALE,
        SettingKind::Integer { min: 25, max: 125 },
        SettingValue::Integer(100),
        User,
    );
    let index = |max: i64| SettingKind::Integer { min: 0, max };
    define(
        &mut r,
        keys::MENU_MAP,
        index(crusader_sim::maps::MapId::ALL.len() as i64 - 1),
        SettingValue::Integer(0),
        User,
    );
    define(
        &mut r,
        keys::MENU_TEAM,
        index(1),
        SettingValue::Integer(0),
        User,
    );
    define(
        &mut r,
        keys::MENU_SIZE,
        index(3),
        SettingValue::Integer(1),
        User,
    );
    define(
        &mut r,
        keys::MENU_DIFFICULTY,
        index(2),
        SettingValue::Integer(1),
        User,
    );
    define(
        &mut r,
        keys::MENU_HOUR,
        index(crusader_sim::maps::Hour::ALL.len() as i64 - 1),
        SettingValue::Integer(crusader_sim::maps::Hour::Cycle as i64),
        User,
    );
    define(
        &mut r,
        keys::CAMPAIGN_TEAM,
        SettingKind::Choice {
            options: vec!["none".into(), "crusaders".into(), "saracens".into()],
        },
        SettingValue::Choice("none".into()),
        Save,
    );
    define(
        &mut r,
        keys::CAMPAIGN_NEXT,
        index(crate::campaign::BATTLES.len() as i64),
        SettingValue::Integer(0),
        Save,
    );
    let count = SettingKind::Integer {
        min: 0,
        max: 1_000_000,
    };
    define(
        &mut r,
        keys::CAMPAIGN_KILLS,
        count.clone(),
        SettingValue::Integer(0),
        Save,
    );
    define(
        &mut r,
        keys::CAMPAIGN_DEATHS,
        count,
        SettingValue::Integer(0),
        Save,
    );
    define(
        &mut r,
        keys::TRAINED,
        SettingKind::Bool,
        SettingValue::Bool(false),
        Save,
    );
    define(
        &mut r,
        keys::PLAYER_NAME,
        SettingKind::Text {
            min_chars: 1,
            max_chars: crusader_sim::wire::MAX_NAME,
        },
        SettingValue::Text("Crusader".into()),
        User,
    );
    define(
        &mut r,
        keys::SERVERS,
        SettingKind::Text {
            min_chars: 0,
            max_chars: 1000,
        },
        SettingValue::Text(String::new()),
        User,
    );
    r
}

/// One snapshot file, replaced by writing a sibling and renaming it over the old one.
pub struct FileStorage {
    pub path: PathBuf,
}

impl AtomicSettingsStorage for FileStorage {
    type Error = std::io::Error;

    fn read(&self) -> Result<Option<Vec<u8>>, Self::Error> {
        match std::fs::read(&self.path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn replace_atomically(&mut self, contents: &[u8]) -> Result<(), Self::Error> {
        use std::io::Write;
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        {
            let mut f = std::fs::File::create(&tmp)?;
            f.write_all(contents)?;
            f.sync_all()?;
        }
        std::fs::rename(&tmp, &self.path)
    }
}

/// Where the game keeps its files.
pub fn home() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("CRUSADER_HOME") {
        return Some(PathBuf::from(dir));
    }
    if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME") {
        return Some(PathBuf::from(dir).join("crusader"));
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config").join("crusader"))
}

struct Scope {
    scope: SettingScope,
    storage: Option<FileStorage>,
    preserved: PreservedEntries,
}

/// The game's settings: the registry, the player's values, and where they are kept.
pub struct Settings {
    registry: SettingsRegistry,
    state: SettingsState,
    scopes: [Scope; 2],
    /// Problems met loading or saving, for the log.
    pub problems: Vec<String>,
}

impl Settings {
    /// Settings kept in `dir` (nothing is read or written without one).
    pub fn open(dir: Option<&Path>) -> Self {
        let registry = registry();
        let mut state = SettingsState::new();
        let mut problems = Vec::new();
        let mut scopes = [
            (SettingScope::User, "options.json"),
            (SettingScope::Save, "campaign.json"),
        ]
        .map(|(scope, file)| Scope {
            scope,
            storage: dir.map(|d| FileStorage { path: d.join(file) }),
            preserved: PreservedEntries::new(scope).expect("a persistent scope"),
        });
        for sc in &mut scopes {
            let Some(storage) = &sc.storage else { continue };
            match storage.read() {
                Ok(None) => {}
                Ok(Some(bytes)) => {
                    let text = String::from_utf8_lossy(&bytes);
                    match import_scope_json(&registry, sc.scope, &text) {
                        Ok(report) => {
                            for d in &report.diagnostics {
                                problems.push(format!("{}: {d:?}", storage.path.display()));
                            }
                            if let Err(e) = state.merge_from(&registry, &report.state) {
                                problems.push(format!("{}: {e}", storage.path.display()));
                            }
                            sc.preserved = report.preserved_entries;
                        }
                        Err(e) => {
                            // Keep the unreadable file aside rather than overwrite it.
                            let aside = storage.path.with_extension("json.unreadable");
                            let _ = std::fs::rename(&storage.path, &aside);
                            problems.push(format!(
                                "{} could not be read ({e}); moved to {}",
                                storage.path.display(),
                                aside.display()
                            ));
                        }
                    }
                }
                Err(e) => problems.push(format!("{}: {e}", storage.path.display())),
            }
        }
        Self {
            registry,
            state,
            scopes,
            problems,
        }
    }

    /// Settings in the default place.
    pub fn load() -> Self {
        let s = Self::open(home().as_deref());
        for p in &s.problems {
            eprintln!("crusader: settings: {p}");
        }
        s
    }

    fn value(&self, key: &str) -> &SettingValue {
        self.state
            .effective_value(&self.registry, &id(key))
            .expect("a declared setting")
    }

    fn number(&self, key: &str) -> f64 {
        match self.value(key) {
            SettingValue::Number(v) => *v,
            SettingValue::Integer(v) => *v as f64,
            _ => 0.0,
        }
    }

    fn integer(&self, key: &str) -> i64 {
        match self.value(key) {
            SettingValue::Integer(v) => *v,
            SettingValue::Number(v) => *v as i64,
            _ => 0,
        }
    }

    fn boolean(&self, key: &str) -> bool {
        matches!(self.value(key), SettingValue::Bool(true))
    }

    fn choice(&self, key: &str) -> &str {
        match self.value(key) {
            SettingValue::Choice(c) | SettingValue::Text(c) => c,
            _ => "",
        }
    }

    /// Sets `key`, clamping numbers into range, and saves its scope. Returns whether it changed.
    pub fn set(&mut self, key: &str, value: SettingValue) -> bool {
        let sid = id(key);
        let Some(def) = self.registry.get(&sid) else {
            return false;
        };
        let value = match (&def.kind, value) {
            (SettingKind::Number { min, max }, SettingValue::Number(v)) => {
                SettingValue::Number(if v.is_finite() {
                    v.clamp(*min, *max)
                } else {
                    *min
                })
            }
            (SettingKind::Integer { min, max }, SettingValue::Integer(v)) => {
                SettingValue::Integer(v.clamp(*min, *max))
            }
            (_, v) => v,
        };
        if self.value(key) == &value {
            return false;
        }
        let scope = def.scope;
        if let Err(e) = self.state.set(&self.registry, &sid, value) {
            self.problems.push(e.to_string());
            return false;
        }
        self.save(scope);
        true
    }

    fn save(&mut self, scope: SettingScope) {
        let Some(sc) = self.scopes.iter_mut().find(|s| s.scope == scope) else {
            return;
        };
        let Some(storage) = &mut sc.storage else {
            return;
        };
        let result = export_scope_json(&self.registry, &self.state, scope, &sc.preserved)
            .map_err(|e| e.to_string())
            .and_then(|json| {
                storage
                    .replace_atomically(json.as_bytes())
                    .map_err(|e| e.to_string())
            });
        if let Err(e) = result {
            eprintln!("crusader: could not save {}: {e}", storage.path.display());
            self.problems.push(e);
        }
    }

    pub fn bindings(&self) -> &str {
        self.choice(keys::BINDINGS)
    }
    pub fn set_bindings(&mut self, profile: String) {
        self.set(keys::BINDINGS, SettingValue::Text(profile));
    }
    pub fn options(&self) -> Options {
        Options {
            master_volume: self.number(keys::MASTER_VOLUME) as f32,
            effects_volume: self.number(keys::EFFECTS_VOLUME) as f32,
            sensitivity: self.number(keys::SENSITIVITY) as f32,
            invert_y: self.boolean(keys::INVERT_Y),
            fov: self.integer(keys::FOV) as f32,
            quality: Quality::from_key(self.choice(keys::QUALITY)),
            show_fps: self.boolean(keys::SHOW_FPS),
            hud_scale: self.integer(keys::HUD_SCALE) as i32,
            aim_scale: self.integer(keys::AIM_SCALE) as i32,
            show_hints: self.boolean(keys::SHOW_HINTS),
        }
    }

    /// Stores every option that differs from `o`.
    pub fn set_options(&mut self, o: Options) {
        self.set(
            keys::MASTER_VOLUME,
            SettingValue::Number(o.master_volume as f64),
        );
        self.set(
            keys::EFFECTS_VOLUME,
            SettingValue::Number(o.effects_volume as f64),
        );
        self.set(
            keys::SENSITIVITY,
            SettingValue::Number(o.sensitivity as f64),
        );
        self.set(keys::INVERT_Y, SettingValue::Bool(o.invert_y));
        self.set(keys::FOV, SettingValue::Integer(o.fov.round() as i64));
        self.set(keys::QUALITY, SettingValue::Choice(o.quality.key().into()));
        self.set(keys::HUD_SCALE, SettingValue::Integer(o.hud_scale.into()));
        self.set(keys::AIM_SCALE, SettingValue::Integer(o.aim_scale.into()));
        self.set(keys::SHOW_HINTS, SettingValue::Bool(o.show_hints));
        self.set(keys::SHOW_FPS, SettingValue::Bool(o.show_fps));
    }

    /// The last choices made in the menu: map, team, army size, enemy, hour.
    pub fn menu(&self) -> [usize; 5] {
        [
            keys::MENU_MAP,
            keys::MENU_TEAM,
            keys::MENU_SIZE,
            keys::MENU_DIFFICULTY,
            keys::MENU_HOUR,
        ]
        .map(|k| self.integer(k).max(0) as usize)
    }

    pub fn set_menu(&mut self, m: [usize; 5]) {
        for (k, v) in [
            keys::MENU_MAP,
            keys::MENU_TEAM,
            keys::MENU_SIZE,
            keys::MENU_DIFFICULTY,
            keys::MENU_HOUR,
        ]
        .into_iter()
        .zip(m)
        {
            self.set(k, SettingValue::Integer(v as i64));
        }
    }

    pub fn campaign(&self) -> Campaign {
        Campaign {
            team: match self.choice(keys::CAMPAIGN_TEAM) {
                "crusaders" => Some(crusader_sim::Team::Crusaders),
                "saracens" => Some(crusader_sim::Team::Saracens),
                _ => None,
            },
            next: self.integer(keys::CAMPAIGN_NEXT).max(0) as usize,
            kills: self.integer(keys::CAMPAIGN_KILLS).max(0) as u32,
            deaths: self.integer(keys::CAMPAIGN_DEATHS).max(0) as u32,
        }
    }

    pub fn set_campaign(&mut self, c: Campaign) {
        let team = match c.team {
            None => "none",
            Some(crusader_sim::Team::Crusaders) => "crusaders",
            Some(crusader_sim::Team::Saracens) => "saracens",
        };
        self.set(keys::CAMPAIGN_TEAM, SettingValue::Choice(team.into()));
        self.set(keys::CAMPAIGN_NEXT, SettingValue::Integer(c.next as i64));
        self.set(keys::CAMPAIGN_KILLS, SettingValue::Integer(c.kills as i64));
        self.set(
            keys::CAMPAIGN_DEATHS,
            SettingValue::Integer(c.deaths as i64),
        );
    }

    pub fn trained(&self) -> bool {
        self.boolean(keys::TRAINED)
    }

    pub fn set_trained(&mut self) {
        self.set(keys::TRAINED, SettingValue::Bool(true));
    }

    /// The name others see in networked battles.
    pub fn name(&self) -> String {
        self.choice(keys::PLAYER_NAME).to_string()
    }

    /// Keeps `name` if it is one a person may bear (1 to 24 characters, not blank).
    pub fn set_name(&mut self, name: &str) {
        let name: String = name
            .chars()
            .filter(|c| !c.is_control())
            .take(crusader_sim::wire::MAX_NAME)
            .collect();
        let name = name.trim();
        if !name.is_empty() {
            self.set(keys::PLAYER_NAME, SettingValue::Text(name.to_string()));
        }
    }

    /// The servers the player keeps in the online list (`host[:port]`).
    pub fn servers(&self) -> Vec<String> {
        self.choice(keys::SERVERS)
            .split_whitespace()
            .map(str::to_string)
            .collect()
    }

    pub fn set_servers(&mut self, servers: &[String]) {
        let mut list = String::new();
        for s in servers {
            if list.len() + s.len() + 1 > 1000 {
                break;
            }
            if !list.is_empty() {
                list.push(' ');
            }
            list.push_str(s);
        }
        self.set(keys::SERVERS, SettingValue::Text(list));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("crusader-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn defaults_without_files() {
        let s = Settings::open(None);
        let o = s.options();
        assert_eq!(o.quality, Quality::Medium);
        assert_eq!(o.fov, 72.0);
        assert!(!o.invert_y);
        assert_eq!(s.campaign().team, None);
        assert_eq!(s.menu(), [0, 0, 1, 1, 5]);
    }

    #[test]
    fn options_and_campaign_survive_a_restart() {
        let dir = scratch("roundtrip");
        {
            let mut s = Settings::open(Some(&dir));
            let mut o = s.options();
            o.master_volume = 0.3;
            o.invert_y = true;
            o.fov = 90.0;
            o.quality = Quality::High;
            o.aim_scale = 65;
            o.hud_scale = 115;
            o.show_hints = false;
            s.set_bindings("sample profile".into());
            s.set_options(o);
            s.set_menu([3, 1, 2, 0, 4]);
            s.set_campaign(Campaign {
                team: Some(crusader_sim::Team::Saracens),
                next: 2,
                kills: 41,
                deaths: 7,
            });
            assert!(s.problems.is_empty(), "{:?}", s.problems);
        }
        assert!(dir.join("options.json").exists());
        assert!(dir.join("campaign.json").exists());
        let s = Settings::open(Some(&dir));
        assert!(s.problems.is_empty(), "{:?}", s.problems);
        let o = s.options();
        assert!((o.master_volume - 0.3).abs() < 1e-6);
        assert!(o.invert_y);
        assert_eq!(o.fov, 90.0);
        assert_eq!(o.quality, Quality::High);
        assert_eq!((o.aim_scale, o.hud_scale, o.show_hints), (65, 115, false));
        assert_eq!(s.bindings(), "sample profile");
        assert_eq!(s.menu(), [3, 1, 2, 0, 4]);
        let c = s.campaign();
        assert_eq!(c.team, Some(crusader_sim::Team::Saracens));
        assert_eq!((c.next, c.kills, c.deaths), (2, 41, 7));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn out_of_range_values_are_clamped() {
        let mut s = Settings::open(None);
        s.set(keys::FOV, SettingValue::Integer(500));
        s.set(keys::SENSITIVITY, SettingValue::Number(-3.0));
        let o = s.options();
        assert_eq!(o.fov, FOV_RANGE.1 as f32);
        assert!((o.sensitivity as f64 - SENSITIVITY_RANGE.0).abs() < 1e-9);
    }

    #[test]
    fn a_corrupt_file_is_set_aside_not_lost() {
        let dir = scratch("corrupt");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("options.json"), b"{ not json").unwrap();
        let s = Settings::open(Some(&dir));
        assert_eq!(s.options().quality, Quality::Medium);
        assert_eq!(s.problems.len(), 1);
        assert!(dir.join("options.json.unreadable").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
