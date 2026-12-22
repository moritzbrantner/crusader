//! Battle sound through the owner's game-audio director (kira natively): blades on mail, shields
//! and steel, bows, voices, hooves, the war horn of each reinforcement wave. The clips are built
//! by `art/audio/build.py` from CC0 recordings (see `assets/sounds/CREDITS.md`) and embedded in
//! the binary. The browser plays the same clips through `web/audio.js`, which has its own table
//! in `assets/sounds/manifest.json`.

use glam::Vec3;

// The game does not raise every cue yet; the later ones are here for it to use.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub enum Cue {
    Swing(Vec3, bool),
    Flesh(Vec3, f32),
    ArrowFlesh(Vec3),
    SteelBlock(Vec3),
    ShieldBlock(Vec3),
    Clang(Vec3),
    Kick(Vec3),
    Bow(Vec3),
    Crossbow(Vec3),
    ArrowGround(Vec3),
    ArrowShield(Vec3),
    Death(Vec3),
    Captured(bool),
    Horn,
    Victory(bool),
    Click,
    Hoof(Vec3),
    /// A guard timed to the blow.
    Parry(Vec3),
    /// A blow on the helmet.
    Head(Vec3),
    ShieldBreak(Vec3),
    /// A cut that finds no mail.
    Cut(Vec3),
    Pain(Vec3),
    Effort(Vec3),
    Warcry(Vec3),
    /// A footfall; heavy for armoured men.
    Step(Vec3, bool),
    Horse(Vec3),
    DrawWeapon(Vec3),
    BowDraw(Vec3),
    CrossbowSpan(Vec3),
    ArrowWhizz(Vec3),
    StoneImpact(Vec3),
}

/// Every embedded clip, `cue-1.ogg`, `cue-2.ogg`, …, by the cue it is a variant of.
#[cfg(not(target_arch = "wasm32"))]
macro_rules! clips {
    ($($cue:literal: $($n:literal)*;)*) => {
        &[$($((
            $cue,
            concat!($cue, "-", $n, ".ogg"),
            include_bytes!(concat!("../assets/sounds/", $cue, "-", $n, ".ogg")) as &[u8],
        ),)*)*]
    };
}

#[cfg(not(target_arch = "wasm32"))]
const VARIANTS: &[(&str, &str, &[u8])] = clips! {
    "swing": 1 2 3 4 5 6;
    "swing-heavy": 1 2 3 4;
    "hit-mail": 1 2 3 4 5 6;
    "hit-flesh": 1 2 3 4 5;
    "hit-heavy": 1 2 3 4 5;
    "hit-head": 1 2 3 4;
    "block-shield": 1 2 3 4 5 6;
    "block-steel": 1 2 3 4 5 6 7;
    "parry": 1 2 3 4 5;
    "clang": 1 2 3 4;
    "kick": 1 2 3 4;
    "shield-break": 1 2 3;
    "bow-draw": 1 2 3;
    "bow-loose": 1 2 3 4 5;
    "crossbow-loose": 1 2 3 4;
    "crossbow-span": 1 2;
    "arrow-ground": 1 2 3 4;
    "arrow-shield": 1 2 3 4 5;
    "arrow-flesh": 1 2 3 4;
    "arrow-whizz": 1 2 3 4 5 6;
    "pain": 1 2 3 4 5 6 7 8;
    "effort": 1 2 3 4 5 6 7;
    "death": 1 2 3 4 5 6 7;
    "warcry": 1 2 3 4 5;
    "step": 1 2 3 4 5 6 7 8;
    "step-heavy": 1 2 3 4 5;
    "hoof": 1 2 3 4 5 6 7;
    "horse": 1 2 3 4 5 6;
    "draw-weapon": 1 2 3;
    "stone-impact": 1 2 3;
    "horn": 1 2;
    "click": 1 2;
};

/// The clips that have no variants.
#[cfg(not(target_arch = "wasm32"))]
const SINGLES: &[(&str, &str, &[u8])] = &[
    (
        "victory",
        "victory.ogg",
        include_bytes!("../assets/sounds/victory.ogg"),
    ),
    (
        "defeat",
        "defeat.ogg",
        include_bytes!("../assets/sounds/defeat.ogg"),
    ),
    (
        "captured",
        "captured.ogg",
        include_bytes!("../assets/sounds/captured.ogg"),
    ),
    (
        "lost",
        "lost.ogg",
        include_bytes!("../assets/sounds/lost.ogg"),
    ),
];

/// One cue in the mix. The clips are all levelled to their cue's loudness already, so `gain_db`
/// is the balance between cues. Nothing limits the sum of the voices behind the director: the
/// table stays about 7 dB under the browser's, which has a limiter.
#[cfg(not(target_arch = "wasm32"))]
struct Row {
    kind: &'static str,
    gain_db: f32,
    /// Playback rate varies by this much either way.
    pitch: f32,
    voices: u8,
    priority: u8,
    cooldown_ms: u32,
    /// Metres beyond which it is not played; 0 plays in both ears, without a place.
    reach: f32,
}

#[cfg(not(target_arch = "wasm32"))]
const fn row(
    kind: &'static str,
    gain_db: f32,
    pitch: f32,
    voices: u8,
    priority: u8,
    cooldown_ms: u32,
    reach: f32,
) -> Row {
    Row {
        kind,
        gain_db,
        pitch,
        voices,
        priority,
        cooldown_ms,
        reach,
    }
}

#[cfg(not(target_arch = "wasm32"))]
const MIX: &[Row] = &[
    row("swing", -17.0, 0.09, 6, 34, 35, 26.0),
    row("swing-heavy", -13.0, 0.07, 5, 42, 40, 32.0),
    row("hit-mail", -8.0, 0.07, 7, 70, 25, 55.0),
    row("hit-flesh", -9.0, 0.08, 6, 70, 25, 50.0),
    row("hit-heavy", -6.0, 0.06, 5, 80, 30, 70.0),
    row("hit-head", -7.0, 0.05, 4, 82, 0, 60.0),
    row("block-shield", -7.0, 0.07, 6, 68, 25, 65.0),
    row("block-steel", -8.0, 0.06, 6, 72, 25, 75.0),
    row("parry", -6.0, 0.04, 4, 88, 0, 75.0),
    row("clang", -11.0, 0.08, 4, 52, 40, 50.0),
    row("kick", -9.0, 0.08, 3, 60, 0, 35.0),
    row("shield-break", -6.0, 0.05, 2, 84, 0, 70.0),
    row("bow-draw", -20.0, 0.06, 3, 30, 0, 14.0),
    row("bow-loose", -12.0, 0.07, 6, 48, 30, 45.0),
    row("crossbow-loose", -10.0, 0.05, 6, 52, 30, 55.0),
    row("crossbow-span", -18.0, 0.04, 2, 32, 0, 16.0),
    row("arrow-ground", -17.0, 0.12, 4, 22, 45, 30.0),
    row("arrow-shield", -11.0, 0.08, 5, 50, 30, 45.0),
    row("arrow-flesh", -10.0, 0.09, 5, 58, 30, 45.0),
    row("arrow-whizz", -13.0, 0.08, 4, 46, 60, 14.0),
    row("pain", -11.0, 0.06, 4, 62, 160, 45.0),
    row("effort", -17.0, 0.06, 3, 36, 250, 24.0),
    row("death", -9.0, 0.05, 5, 74, 60, 60.0),
    row("warcry", -10.0, 0.05, 3, 66, 350, 75.0),
    row("step", -23.0, 0.1, 6, 14, 45, 18.0),
    row("step-heavy", -19.0, 0.09, 5, 18, 45, 24.0),
    row("hoof", -17.0, 0.1, 8, 26, 35, 50.0),
    row("horse", -13.0, 0.05, 2, 44, 900, 60.0),
    row("draw-weapon", -15.0, 0.05, 3, 40, 0, 20.0),
    row("stone-impact", -4.0, 0.05, 3, 86, 0, 75.0),
    row("horn", -11.0, 0.0, 1, 90, 3000, 0.0),
    row("victory", -9.0, 0.0, 1, 95, 0, 0.0),
    row("defeat", -9.0, 0.0, 1, 95, 0, 0.0),
    row("captured", -11.0, 0.0, 1, 86, 600, 0.0),
    row("lost", -11.0, 0.0, 1, 86, 600, 0.0),
    row("click", -14.0, 0.03, 2, 92, 30, 0.0),
];

#[cfg(not(target_arch = "wasm32"))]
fn embedded() -> impl Iterator<Item = &'static (&'static str, &'static str, &'static [u8])> {
    VARIANTS.iter().chain(SINGLES)
}

#[cfg(not(target_arch = "wasm32"))]
fn manifest() -> game_audio::SoundManifest {
    use game_audio::{Attenuation, Bus, ClipSource, ClipSpec, CueSpec, SoundManifest, VariantMode};
    let clips = embedded().map(|(_, file, _)| ClipSpec {
        id: file.to_string(),
        source: ClipSource::Url(file.to_string()),
    });
    let cues = MIX.iter().map(|row| {
        let files: Vec<&str> = embedded()
            .filter(|(cue, _, _)| *cue == row.kind)
            .map(|(_, file, _)| *file)
            .collect();
        CueSpec {
            variants: VariantMode::Random,
            bus: if row.kind == "click" {
                Bus::Ui
            } else {
                Bus::Effects
            },
            priority: row.priority,
            max_voices: row.voices,
            cooldown_ms: row.cooldown_ms,
            gain_db: row.gain_db,
            pitch_jitter: row.pitch,
            spatial: row.reach > 0.0,
            ..CueSpec::new(row.kind, &files)
        }
    });
    SoundManifest {
        attenuation: Attenuation {
            min_distance: 3.5,
            max_distance: 80.0,
        },
        clips: clips.collect(),
        cues: cues.collect(),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub struct Sound {
    director: game_audio::Director,
    backend: Option<game_audio::KiraBackend>,
    serial: u64,
    clock_ms: f64,
}

#[cfg(not(target_arch = "wasm32"))]
impl Sound {
    pub fn new() -> Self {
        let manifest = manifest();
        manifest.validate().expect("the sound table is valid");
        let director = game_audio::Director::new(manifest, game_audio::DirectorConfig::default());
        let backend = match game_audio::KiraBackend::new() {
            Ok(b) => Some(b.with_embedded_clips(
                embedded().map(|(_, file, bytes)| (file.to_string(), *bytes)),
            )),
            Err(e) => {
                eprintln!("crusader: no audio output ({e:?})");
                None
            }
        };
        Self {
            director,
            backend,
            serial: 0,
            clock_ms: 0.0,
        }
    }

    /// The player's volume sliders (0..1); the director only acts when they change.
    pub fn set_volume(&mut self, master: f32, effects: f32) {
        let current = self.director.settings();
        let wanted = game_audio::AudioSettings {
            master,
            effects,
            ..current
        };
        if wanted != current {
            self.director.apply_settings(wanted);
        }
    }

    pub fn update(&mut self, dt: f32, listener: Option<(Vec3, Vec3)>, cues: &[Cue]) {
        self.clock_ms += dt as f64 * 1000.0;
        if let Some((eye, fwd)) = listener {
            let right = fwd.cross(Vec3::Y).normalize_or(Vec3::X);
            self.director.set_listener(eye.to_array(), right.to_array());
        }
        let eye = listener.map(|l| l.0).unwrap_or(Vec3::ZERO);
        for cue in cues {
            let (kind, at) = match *cue {
                Cue::Swing(p, heavy) => (if heavy { "swing-heavy" } else { "swing" }, Some(p)),
                Cue::Flesh(p, damage) => (
                    if damage > 35.0 {
                        "hit-heavy"
                    } else {
                        "hit-mail"
                    },
                    Some(p),
                ),
                Cue::ArrowFlesh(p) => ("arrow-flesh", Some(p)),
                Cue::SteelBlock(p) => ("block-steel", Some(p)),
                Cue::ShieldBlock(p) => ("block-shield", Some(p)),
                Cue::Clang(p) => ("clang", Some(p)),
                Cue::Kick(p) => ("kick", Some(p)),
                Cue::Bow(p) => ("bow-loose", Some(p)),
                Cue::Crossbow(p) => ("crossbow-loose", Some(p)),
                Cue::ArrowGround(p) => ("arrow-ground", Some(p)),
                Cue::ArrowShield(p) => ("arrow-shield", Some(p)),
                Cue::Death(p) => ("death", Some(p)),
                Cue::Captured(ours) => (if ours { "captured" } else { "lost" }, None),
                Cue::Horn => ("horn", None),
                Cue::Victory(won) => (if won { "victory" } else { "defeat" }, None),
                Cue::Click => ("click", None),
                Cue::Hoof(p) => ("hoof", Some(p)),
                Cue::Parry(p) => ("parry", Some(p)),
                Cue::Head(p) => ("hit-head", Some(p)),
                Cue::ShieldBreak(p) => ("shield-break", Some(p)),
                Cue::Cut(p) => ("hit-flesh", Some(p)),
                Cue::Pain(p) => ("pain", Some(p)),
                Cue::Effort(p) => ("effort", Some(p)),
                Cue::Warcry(p) => ("warcry", Some(p)),
                Cue::Step(p, heavy) => (if heavy { "step-heavy" } else { "step" }, Some(p)),
                Cue::Horse(p) => ("horse", Some(p)),
                Cue::DrawWeapon(p) => ("draw-weapon", Some(p)),
                Cue::BowDraw(p) => ("bow-draw", Some(p)),
                Cue::CrossbowSpan(p) => ("crossbow-span", Some(p)),
                Cue::ArrowWhizz(p) => ("arrow-whizz", Some(p)),
                Cue::StoneImpact(p) => ("stone-impact", Some(p)),
            };
            self.trigger(kind, at, eye);
            // The men behind the blows. A dying man has his own cry.
            match *cue {
                Cue::Swing(p, true) => self.trigger("effort", Some(p), eye),
                Cue::Flesh(p, _) | Cue::ArrowFlesh(p)
                    if !cues
                        .iter()
                        .any(|c| matches!(c, Cue::Death(d) if d.distance(p) < 2.5)) =>
                {
                    self.trigger("pain", Some(p), eye);
                }
                _ => {}
            }
        }
        if let Some(backend) = &mut self.backend {
            self.director.pump(backend);
        } else {
            self.director.drain();
        }
    }

    fn trigger(&mut self, kind: &str, at: Option<Vec3>, eye: Vec3) {
        // Sounds beyond hearing are not worth a voice.
        if let Some(p) = at
            && let Some(row) = MIX.iter().find(|row| row.kind == kind)
            && p.distance(eye) > row.reach
        {
            return;
        }
        self.serial += 1;
        let mut event = game_audio::CueEvent::new(format!("{kind}:{}", self.serial), kind);
        if let Some(p) = at {
            event = event.at(p.to_array());
        }
        self.director.trigger(&event, self.clock_ms);
    }
}

#[cfg(target_arch = "wasm32")]
pub struct Sound;

#[cfg(target_arch = "wasm32")]
impl Sound {
    pub fn new() -> Self {
        Sound
    }
    pub fn set_volume(&mut self, _master: f32, _effects: f32) {}
    pub fn update(&mut self, _dt: f32, _listener: Option<(Vec3, Vec3)>, _cues: &[Cue]) {}
}

#[cfg(not(target_arch = "wasm32"))]
impl Sound {
    /// Plays one of every cue and reports what the backend could not do.
    pub fn check(&mut self) -> Vec<String> {
        let at = Vec3::new(2.0, 1.5, -3.0);
        let cues = [
            Cue::Swing(at, false),
            Cue::Swing(at, true),
            Cue::Flesh(at, 20.0),
            Cue::Flesh(at, 50.0),
            Cue::Cut(at),
            Cue::Head(at),
            Cue::ArrowFlesh(at),
            Cue::SteelBlock(at),
            Cue::ShieldBlock(at),
            Cue::Parry(at),
            Cue::ShieldBreak(at),
            Cue::Clang(at),
            Cue::Kick(at),
            Cue::DrawWeapon(at),
            Cue::BowDraw(at),
            Cue::Bow(at),
            Cue::CrossbowSpan(at),
            Cue::Crossbow(at),
            Cue::ArrowGround(at),
            Cue::ArrowShield(at),
            Cue::ArrowWhizz(at),
            Cue::Pain(at),
            Cue::Effort(at),
            Cue::Warcry(at),
            Cue::Death(at),
            Cue::Step(at, false),
            Cue::Step(at, true),
            Cue::Hoof(at),
            Cue::Horse(at),
            Cue::StoneImpact(at),
            Cue::Captured(true),
            Cue::Captured(false),
            Cue::Horn,
            Cue::Victory(true),
            Cue::Victory(false),
            Cue::Click,
        ];
        for cue in &cues {
            self.update(
                0.1,
                Some((Vec3::ZERO, Vec3::NEG_Z)),
                std::slice::from_ref(cue),
            );
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        for _ in 0..10 {
            self.update(0.1, Some((Vec3::ZERO, Vec3::NEG_Z)), &[]);
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let mut out = Vec::new();
        match &mut self.backend {
            Some(b) => out.extend(b.take_errors().into_iter().map(|e| format!("{e:?}"))),
            None => out.push("no audio device".into()),
        }
        out
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;

    #[test]
    fn the_table_and_the_clips_agree() {
        manifest().validate().expect("every cue has its clips");
        for (cue, file, _) in embedded() {
            assert!(
                MIX.iter().any(|row| row.kind == *cue),
                "{file} is never played"
            );
        }
    }
}
