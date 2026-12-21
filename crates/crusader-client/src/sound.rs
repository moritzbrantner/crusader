//! Battle sound through the owner's game-audio director (kira natively): steel on steel and on
//! shields, blows landing, bows and crossbows, the war horn of each reinforcement wave. The
//! clips are CC0 sets imported from asset-tooling's canonical sources (Kenney's impact sounds,
//! OpenGameArt's RPG and battle packs, StumpyStrust's horn), embedded in the binary.

use glam::Vec3;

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
}

macro_rules! clip {
    ($file:literal) => {
        (
            $file,
            include_bytes!(concat!("../assets/sounds/", $file)) as &[u8],
        )
    };
}

const CLIPS: &[(&str, &[u8])] = &[
    clip!("swing1.wav"),
    clip!("swing2.wav"),
    clip!("swing3.wav"),
    clip!("swish.wav"),
    clip!("bow.wav"),
    clip!("horn.ogg"),
    clip!("victory.ogg"),
    clip!("click.ogg"),
    clip!("impact-metal-heavy-000.ogg"),
    clip!("impact-metal-heavy-001.ogg"),
    clip!("impact-metal-heavy-003.ogg"),
    clip!("impact-metal-light-001.ogg"),
    clip!("impact-metal-medium-000.ogg"),
    clip!("impact-metal-medium-001.ogg"),
    clip!("impact-mining-000.ogg"),
    clip!("impact-punch-heavy-000.ogg"),
    clip!("impact-punch-heavy-001.ogg"),
    clip!("impact-punch-heavy-002.ogg"),
    clip!("impact-punch-medium-000.ogg"),
    clip!("impact-soft-heavy-000.ogg"),
    clip!("impact-soft-heavy-001.ogg"),
    clip!("impact-soft-medium-000.ogg"),
    clip!("impact-wood-heavy-000.ogg"),
    clip!("impact-wood-heavy-001.ogg"),
    clip!("impact-wood-medium-000.ogg"),
];

const MANIFEST: &str = r#"{
  "attenuation": { "min_distance": 3, "max_distance": 70 },
  "clips": [
    { "id": "swing1", "source": { "url": "swing1.wav" } },
    { "id": "swing2", "source": { "url": "swing2.wav" } },
    { "id": "swing3", "source": { "url": "swing3.wav" } },
    { "id": "swish", "source": { "url": "swish.wav" } },
    { "id": "bow", "source": { "url": "bow.wav" } },
    { "id": "horn", "source": { "url": "horn.ogg" } },
    { "id": "victory", "source": { "url": "victory.ogg" } },
    { "id": "click", "source": { "url": "click.ogg" } },
    { "id": "metal-h0", "source": { "url": "impact-metal-heavy-000.ogg" } },
    { "id": "metal-h1", "source": { "url": "impact-metal-heavy-001.ogg" } },
    { "id": "metal-h3", "source": { "url": "impact-metal-heavy-003.ogg" } },
    { "id": "metal-l1", "source": { "url": "impact-metal-light-001.ogg" } },
    { "id": "metal-m0", "source": { "url": "impact-metal-medium-000.ogg" } },
    { "id": "metal-m1", "source": { "url": "impact-metal-medium-001.ogg" } },
    { "id": "mining", "source": { "url": "impact-mining-000.ogg" } },
    { "id": "punch-h0", "source": { "url": "impact-punch-heavy-000.ogg" } },
    { "id": "punch-h1", "source": { "url": "impact-punch-heavy-001.ogg" } },
    { "id": "punch-h2", "source": { "url": "impact-punch-heavy-002.ogg" } },
    { "id": "punch-m0", "source": { "url": "impact-punch-medium-000.ogg" } },
    { "id": "soft-h0", "source": { "url": "impact-soft-heavy-000.ogg" } },
    { "id": "soft-h1", "source": { "url": "impact-soft-heavy-001.ogg" } },
    { "id": "soft-m0", "source": { "url": "impact-soft-medium-000.ogg" } },
    { "id": "wood-h0", "source": { "url": "impact-wood-heavy-000.ogg" } },
    { "id": "wood-h1", "source": { "url": "impact-wood-heavy-001.ogg" } },
    { "id": "wood-m0", "source": { "url": "impact-wood-medium-000.ogg" } }
  ],
  "cues": [
    { "kind": "swing", "clips": ["swing1", "swing2", "swing3", "swish"], "priority": 40, "max_voices": 8, "gain_db": -8, "pitch_jitter": 0.1, "spatial": true, "variants": "random" },
    { "kind": "flesh", "clips": ["punch-h0", "punch-h1", "punch-h2", "soft-h0", "soft-h1"], "priority": 70, "max_voices": 8, "gain_db": -2, "pitch_jitter": 0.12, "spatial": true, "variants": "random" },
    { "kind": "arrow-flesh", "clips": ["soft-m0", "punch-m0"], "priority": 55, "max_voices": 6, "gain_db": -4, "pitch_jitter": 0.15, "spatial": true, "variants": "random" },
    { "kind": "steel", "clips": ["metal-h0", "metal-h1", "metal-h3", "metal-m0", "metal-m1"], "priority": 75, "max_voices": 8, "gain_db": -3, "pitch_jitter": 0.1, "spatial": true, "variants": "random" },
    { "kind": "shield", "clips": ["wood-h0", "wood-h1", "wood-m0"], "priority": 70, "max_voices": 8, "gain_db": -2, "pitch_jitter": 0.1, "spatial": true, "variants": "random" },
    { "kind": "clang", "clips": ["mining", "metal-l1"], "priority": 60, "max_voices": 4, "gain_db": -4, "pitch_jitter": 0.1, "spatial": true, "variants": "random" },
    { "kind": "kick", "clips": ["punch-m0", "soft-h0"], "priority": 50, "max_voices": 3, "gain_db": -4, "pitch_jitter": 0.1, "spatial": true },
    { "kind": "bow", "clips": ["bow"], "priority": 45, "max_voices": 6, "gain_db": -6, "pitch_jitter": 0.12, "spatial": true },
    { "kind": "crossbow", "clips": ["bow", "wood-m0"], "priority": 50, "max_voices": 6, "gain_db": -4, "pitch_jitter": 0.06, "spatial": true, "variants": "random" },
    { "kind": "arrow-ground", "clips": ["soft-m0"], "priority": 20, "max_voices": 4, "gain_db": -12, "pitch_jitter": 0.2, "spatial": true },
    { "kind": "arrow-shield", "clips": ["wood-m0", "wood-h1"], "priority": 40, "max_voices": 4, "gain_db": -6, "pitch_jitter": 0.15, "spatial": true, "variants": "random" },
    { "kind": "death", "clips": ["soft-h0", "soft-h1"], "priority": 45, "max_voices": 4, "gain_db": -6, "pitch_jitter": 0.1, "spatial": true, "variants": "random" },
    { "kind": "horn", "clips": ["horn"], "priority": 90, "max_voices": 1, "cooldown_ms": 4000, "gain_db": -6 },
    { "kind": "victory", "clips": ["victory"], "priority": 95, "max_voices": 1 },
    { "kind": "captured", "clips": ["metal-l1"], "priority": 80, "max_voices": 2, "gain_db": -2 },
    { "kind": "lost", "clips": ["metal-h3"], "priority": 80, "max_voices": 2, "gain_db": -4, "pitch_jitter": 0.05 },
    { "kind": "defeat", "clips": ["horn"], "priority": 95, "max_voices": 1, "gain_db": -3 },
    { "kind": "swing-heavy", "clips": ["swing1", "swing3"], "priority": 45, "max_voices": 6, "gain_db": -5, "pitch_jitter": 0.06, "spatial": true, "variants": "random" },
    { "kind": "flesh-heavy", "clips": ["punch-h0", "punch-h1", "punch-h2"], "priority": 80, "max_voices": 6, "gain_db": 0, "pitch_jitter": 0.08, "spatial": true, "variants": "random" },
    { "kind": "click", "clips": ["click"], "bus": "ui", "priority": 90 },
    { "kind": "hoof", "clips": ["soft-m0", "punch-m0"], "priority": 15, "max_voices": 6, "gain_db": -16, "pitch_jitter": 0.25, "spatial": true, "variants": "random" }
  ]
}"#;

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
        let manifest =
            game_audio::SoundManifest::from_json(MANIFEST).expect("the sound manifest is valid");
        let director = game_audio::Director::new(manifest, game_audio::DirectorConfig::default());
        let backend = match game_audio::KiraBackend::new() {
            Ok(b) => Some(b.with_embedded_clips(CLIPS.iter().map(|(n, b)| (n.to_string(), *b)))),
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
                        "flesh-heavy"
                    } else {
                        "flesh"
                    },
                    Some(p),
                ),
                Cue::ArrowFlesh(p) => ("arrow-flesh", Some(p)),
                Cue::SteelBlock(p) => ("steel", Some(p)),
                Cue::ShieldBlock(p) => ("shield", Some(p)),
                Cue::Clang(p) => ("clang", Some(p)),
                Cue::Kick(p) => ("kick", Some(p)),
                Cue::Bow(p) => ("bow", Some(p)),
                Cue::Crossbow(p) => ("crossbow", Some(p)),
                Cue::ArrowGround(p) => ("arrow-ground", Some(p)),
                Cue::ArrowShield(p) => ("arrow-shield", Some(p)),
                Cue::Death(p) => ("death", Some(p)),
                Cue::Captured(ours) => (if ours { "captured" } else { "lost" }, None),
                Cue::Horn => ("horn", None),
                Cue::Victory(won) => (if won { "victory" } else { "defeat" }, None),
                Cue::Click => ("click", None),
                Cue::Hoof(p) => ("hoof", Some(p)),
            };
            // Distant sounds beyond hearing are not worth a voice.
            if let Some(p) = at
                && (p - eye).length() > 75.0
            {
                continue;
            }
            self.serial += 1;
            let mut event = game_audio::CueEvent::new(format!("{kind}:{}", self.serial), kind);
            if let Some(p) = at {
                event = event.at(p.to_array());
            }
            self.director.trigger(&event, self.clock_ms);
        }
        if let Some(backend) = &mut self.backend {
            self.director.pump(backend);
        } else {
            self.director.drain();
        }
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
            Cue::ArrowFlesh(at),
            Cue::SteelBlock(at),
            Cue::ShieldBlock(at),
            Cue::Clang(at),
            Cue::Kick(at),
            Cue::Bow(at),
            Cue::Crossbow(at),
            Cue::ArrowGround(at),
            Cue::ArrowShield(at),
            Cue::Death(at),
            Cue::Captured(true),
            Cue::Captured(false),
            Cue::Horn,
            Cue::Victory(true),
            Cue::Click,
        ];
        for (k, cue) in cues.iter().enumerate() {
            self.update(
                0.1,
                Some((Vec3::ZERO, Vec3::NEG_Z)),
                std::slice::from_ref(cue),
            );
            let _ = k;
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
