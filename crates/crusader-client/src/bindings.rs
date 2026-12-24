//! Physical edges go through input-bindings. The UI and tutorial read the same
//! effective bindings as combat, and settings stores only the player's delta.
use crate::{
    input::Input,
    ui::{Align, Font, Fonts, Ui, rgba},
};
use glam::Vec2;
use input_bindings_core::{
    ActionDefinition, ActionRegistry, Binding, DeviceClass, DeviceStroke, InputRuntime,
    InputStroke, KeyMatch, KeyStroke, Profile, SemanticControlState, WheelDirection,
    profile_from_bindings,
};
use render_engine::world::World;
use winit::keyboard::KeyCode;

pub fn key(code: KeyCode) -> InputStroke {
    InputStroke::Keyboard(KeyStroke {
        key: KeyMatch::Physical {
            value: format!("{code:?}"),
        },
        modifiers: Default::default(),
    })
}
pub fn mouse(button: u16) -> InputStroke {
    InputStroke::Device(DeviceStroke::MouseButton {
        button,
        modifiers: Default::default(),
    })
}
pub fn wheel(up: bool) -> InputStroke {
    InputStroke::Device(DeviceStroke::Wheel {
        direction: if up {
            WheelDirection::Up
        } else {
            WheelDirection::Down
        },
        modifiers: Default::default(),
    })
}

const GROUPS: [&str; 2] = ["MOVEMENT & VIEW", "COMBAT & COMMAND"];

fn registry() -> ActionRegistry {
    use KeyCode::*;
    let groups = [
        vec![
            ("forward", "Forward", vec![key(KeyW)]),
            ("back", "Back", vec![key(KeyS)]),
            ("left", "Strafe left", vec![key(KeyA)]),
            ("right", "Strafe right", vec![key(KeyD)]),
            (
                "sprint",
                "Sprint / gallop",
                vec![key(ShiftLeft), key(ShiftRight)],
            ),
            ("jump", "Jump", vec![key(Space)]),
            ("view", "Switch camera", vec![key(KeyV)]),
            ("map", "Tactical map", vec![key(KeyM)]),
            ("scores", "Scoreboard", vec![key(Tab)]),
        ],
        vec![
            ("attack", "Strike / shoot", vec![mouse(0)]),
            ("guard", "Guard", vec![mouse(2)]),
            ("kick", "Kick", vec![key(KeyF), key(KeyE)]),
            (
                "switch",
                "Switch weapon",
                vec![
                    key(KeyX),
                    key(Digit1),
                    key(Digit2),
                    wheel(true),
                    wheel(false),
                ],
            ),
            ("engine", "Fire siege engine", vec![key(KeyG)]),
            ("follow", "Follow me", vec![key(F1)]),
            ("hold", "Hold ground", vec![key(F2)]),
            ("charge", "Charge", vec![key(F3)]),
            ("skip", "Skip lesson", vec![key(KeyN)]),
        ],
    ];
    ActionRegistry {
        actions: GROUPS
            .into_iter()
            .zip(groups)
            .flat_map(|(group, rows)| {
                rows.into_iter()
                    .map(move |(id, title, keys)| ActionDefinition {
                        id: id.into(),
                        title: title.into(),
                        description: None,
                        category_path: vec![group.into()],
                        repeat_policy: Default::default(),
                        allowed_devices: vec![DeviceClass::Keyboard, DeviceClass::Mouse],
                        provenance: None,
                        defaults: keys
                            .into_iter()
                            .enumerate()
                            .map(|(i, stroke)| Binding {
                                id: format!("{id}.{i}"),
                                action: id.into(),
                                sequence: vec![stroke],
                                when: Default::default(),
                                priority: 0,
                            })
                            .collect(),
                    })
            })
            .collect(),
    }
}

fn label(stroke: &InputStroke) -> &str {
    match stroke {
        InputStroke::Keyboard(KeyStroke {
            key: KeyMatch::Physical { value },
            ..
        }) => match value.as_str() {
            "ShiftLeft" => "L Shift",
            "ShiftRight" => "R Shift",
            "ControlLeft" => "L Ctrl",
            "ControlRight" => "R Ctrl",
            "AltLeft" => "L Alt",
            "AltRight" => "R Alt",
            code => code
                .strip_prefix("Key")
                .or_else(|| code.strip_prefix("Digit"))
                .unwrap_or(code),
        },
        InputStroke::Device(DeviceStroke::MouseButton { button, .. }) => match button {
            0 => "LMB",
            1 => "MMB",
            2 => "RMB",
            3 => "Mouse 4",
            _ => "Mouse 5",
        },
        InputStroke::Device(DeviceStroke::Wheel {
            direction: WheelDirection::Up,
            ..
        }) => "Wheel up",
        InputStroke::Device(DeviceStroke::Wheel { .. }) => "Wheel down",
        _ => "?",
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Context {
    Inactive,
    Deployment,
    Combat,
}

pub struct Bindings {
    config: ActionRegistry,
    runtime: InputRuntime,
    held: SemanticControlState,
    pressed: Vec<String>,
    context: Context,
    pub editing: bool,
    capture: Option<usize>,
    conflict: Option<usize>,
    message: String,
}

impl Bindings {
    pub fn load(saved: &str) -> Self {
        let config = registry();
        let profile = serde_json::from_str::<Profile>(saved).ok();
        let mut runtime = InputRuntime::new(config.clone(), profile, Default::default());
        let defaults = config.actions.iter().flat_map(|a| &a.defaults);
        let bindings = runtime.effective_bindings();
        // Keep every required slot reachable, even after a broken or stale edit.
        if !runtime.validation_report().valid
            || !runtime.validation_report().conflicts.is_empty()
            || bindings.len() != defaults.clone().count()
            || !defaults.into_iter().all(|d| {
                bindings.iter().any(|b| {
                    b.id == d.id
                        && b.action == d.action
                        && b.when == d.when
                        && b.sequence.len() == 1
                        && (b.sequence == d.sequence || recordable(&b.sequence[0]))
                })
            })
        {
            runtime.update_profile(None);
        }
        Self {
            runtime,
            held: Default::default(),
            pressed: vec![],
            context: Context::Inactive,
            config,
            editing: false,
            capture: None,
            conflict: None,
            message: String::new(),
        }
    }
    fn profile(&self) -> String {
        serde_json::to_string(&profile_from_bindings(
            &self.config,
            self.runtime.effective_bindings(),
            "crusader",
        ))
        .expect("serializable profile")
    }
    pub fn tick(&mut self, input: &Input, context: Context, time: f32) {
        self.pressed.clear();
        let context = if input.focus_lost {
            Context::Inactive
        } else {
            context
        };
        // A click on Deploy must never become an attack on the next frame.
        if self.context != context {
            self.runtime.reset("changed input context");
            self.held.clear();
            self.context = context;
        }
        if context == Context::Inactive {
            return;
        }
        let now = (time * 1000.) as u64;
        for (stroke, down) in &input.edges {
            let decisions = if *down {
                self.runtime.input_down(stroke.clone(), false, now)
            } else {
                self.runtime.input_up(stroke, now)
            };
            self.held.apply_decisions(&decisions);
        }
        self.pressed = self.held.drain_presses();
    }
    pub fn pressed(&self, id: &str) -> bool {
        self.pressed.iter().any(|v| v == id)
    }
    pub fn held(&self, id: &str) -> bool {
        self.held.is_held(id)
    }
    pub fn movement(&self) -> Vec2 {
        Vec2::new(
            self.held.axis("left", "right") as f32,
            self.held.axis("back", "forward") as f32,
        )
    }
    pub fn name(&self, id: &str) -> &str {
        self.runtime
            .effective_bindings()
            .iter()
            .find(|b| b.action == id && b.id.ends_with(".0"))
            .map_or("?", |b| label(&b.sequence[0]))
    }
    pub fn hints(&self, template: &str) -> String {
        let mut result = String::new();
        for part in template.split_inclusive('}') {
            if let Some((before, action)) = part.strip_suffix('}').and_then(|s| s.split_once('{')) {
                result.push_str(before);
                result.push_str(self.name(action));
            } else {
                result.push_str(part);
            }
        }
        result
    }
    fn assign(&mut self, index: usize, stroke: InputStroke, swap: bool) -> bool {
        if !recordable(&stroke) {
            self.message = "Choose a keyboard key or mouse button".into();
            return false;
        }
        let mut list = self.runtime.effective_bindings().to_vec();
        if let Some(other) = list
            .iter()
            .position(|b| b.sequence[0] == stroke && b.id != list[index].id)
        {
            if !swap {
                self.conflict = Some(other);
                self.message = format!(
                    "{} is assigned to {}. Swap these controls?",
                    label(&stroke),
                    list[other].action
                );
                return false;
            }
            list[other].sequence = list[index].sequence.clone();
        }
        list[index].sequence[0] = stroke;
        let profile = profile_from_bindings(&self.config, &list, "crusader");
        let report = input_bindings_core::validate_registry(&self.config, Some(&profile));
        if !report.valid || !report.conflicts.is_empty() {
            self.message = "Unsupported input. Choose another key.".into();
            return false;
        }
        self.runtime.update_profile(Some(profile));
        self.cancel();
        true
    }
    fn cancel(&mut self) {
        self.capture = None;
        self.conflict = None;
        self.message.clear();
    }
    pub fn editor(
        &mut self,
        ui: &mut Ui,
        world: &mut World,
        fonts: &mut Fonts,
        input: &Input,
    ) -> Option<String> {
        let k = ui.scale;
        let origin = ui.size * 0.5 - Vec2::new(622., 421.) * k;
        let at = |x, y| origin + Vec2::new(x, y) * k;
        let gold = rgba(236, 195, 122, 1.);
        let ink = rgba(22, 17, 13, 0.98);
        ui.quads.clear();
        ui.rect(Vec2::ZERO, ui.size, rgba(8, 6, 4, 0.74));
        ui.panel(origin, Vec2::new(1244., 842.) * k, ink, 8. * k);
        ui.frame(
            origin,
            Vec2::new(1244., 842.) * k,
            1.5,
            rgba(161, 127, 75, 1.),
        );
        ui.text(
            world,
            fonts,
            at(42., 65.),
            39. * k,
            Font::Title,
            gold,
            Align::Left,
            "Controls",
        );
        ui.text(
            world,
            fonts,
            at(1200., 58.),
            17. * k,
            Font::Regular,
            gold,
            Align::Right,
            "Keyboard & mouse    /    Battle",
        );
        let mut changed = false;
        let was_capturing = self.capture.is_some();
        let confirming = self.conflict.is_some();
        if input.hit(KeyCode::Escape) || input.focus_lost {
            if was_capturing {
                self.cancel();
            } else {
                self.editing = false;
            }
        } else if let Some(index) = self.capture
            && self.conflict.is_none()
            && let Some((stroke, _)) = input.edges.iter().find(|(_, d)| *d)
        {
            changed = self.assign(index, stroke.clone(), false);
        }
        if was_capturing && !confirming {
            ui.clicked = false;
        }
        let config = &self.config;
        let list = self.runtime.effective_bindings();
        for (col, title) in GROUPS.into_iter().enumerate() {
            let x = 42. + col as f32 * 600.;
            ui.text(
                world,
                fonts,
                at(x, 128.),
                16. * k,
                Font::Bold,
                gold,
                Align::Left,
                title,
            );
            let actions = config
                .actions
                .iter()
                .filter(|a| a.category_path[0] == title);
            let spacing = (513. / actions.clone().count() as f32).min(57.);
            for (row, a) in actions.enumerate() {
                let y = 148. + row as f32 * spacing;
                ui.rect(
                    at(x, y + spacing - 6.),
                    Vec2::new(556., 1.) * k,
                    rgba(102, 79, 51, 0.65),
                );
                ui.text(
                    world,
                    fonts,
                    at(x, y + 32.),
                    18. * k,
                    Font::Regular,
                    rgba(250, 237, 210, 1.),
                    Align::Left,
                    &a.title,
                );
                let keys: Vec<_> = a
                    .defaults
                    .iter()
                    .filter(|b| recordable(&b.sequence[0]))
                    .collect();
                let width = (334. / keys.len() as f32).min(162.);
                for (j, b) in keys.iter().enumerate() {
                    let index = list.iter().position(|v| v.id == b.id).unwrap();
                    let active = self.capture == Some(index);
                    let text = if active {
                        "Press key"
                    } else {
                        label(&list[index].sequence[0])
                    };
                    let px = (17. * k).min(
                        17. * k * (width - 15.) * k
                            / ui.measure(fonts, Font::Bold, 17. * k, text).max(1.),
                    );
                    if ui.button(
                        world,
                        fonts,
                        at(x + 556. - width * (keys.len() - j) as f32, y),
                        Vec2::new(width - 6., 43.) * k,
                        text,
                        active,
                        px,
                    ) && !was_capturing
                    {
                        self.capture = Some(index);
                        self.message = format!(
                            "{}   ·   Press a key or mouse button. Esc cancels.",
                            a.title
                        );
                    }
                }
            }
        }
        ui.text(
            world,
            fonts,
            at(42., 711.),
            18. * k,
            Font::Regular,
            gold,
            Align::Left,
            if self.message.is_empty() {
                "Select a binding to change it. The wheel also switches weapons. Esc always pauses."
            } else {
                &self.message
            },
        );
        let button = |ui: &mut Ui, world: &mut World, fonts: &mut Fonts, x, text, on| {
            ui.button(
                world,
                fonts,
                at(x, 753.),
                Vec2::new(224., 54.) * k,
                text,
                on,
                18. * k,
            )
        };
        if let (Some(i), Some(j)) = (self.capture, self.conflict) {
            if !changed && button(ui, world, fonts, 976., "Swap", true) {
                changed = self.assign(i, list[j].sequence[0].clone(), true);
            } else if button(ui, world, fonts, 725., "Cancel", false) {
                self.cancel();
            }
        } else if !was_capturing {
            if button(ui, world, fonts, 42., "Restore defaults", false) {
                self.runtime.update_profile(None);
                changed = true;
            }
            if button(ui, world, fonts, 976., "Done", true) {
                self.editing = false;
            }
        }
        changed.then(|| self.profile())
    }
}

fn recordable(stroke: &InputStroke) -> bool {
    match stroke {
        InputStroke::Keyboard(KeyStroke {
            key: KeyMatch::Physical { value },
            modifiers,
        }) => {
            *modifiers == Default::default()
                && value != "Escape"
                && serde_json::from_value::<KeyCode>(serde_json::Value::String(value.clone()))
                    .is_ok()
        }
        InputStroke::Device(DeviceStroke::MouseButton { button, modifiers }) => {
            *button < 5 && *modifiers == Default::default()
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use KeyCode::*;
    fn frame(b: &mut Bindings, edges: Vec<(InputStroke, bool)>) {
        b.tick(
            &Input {
                edges,
                ..Default::default()
            },
            Context::Combat,
            1.,
        );
    }

    #[test]
    fn held_axes_taps_and_aliases_survive_frame_boundaries() {
        let mut b = Bindings::load("");
        assert!(b.runtime.validation_report().valid);
        frame(
            &mut b,
            vec![
                (key(KeyW), true),
                (key(ShiftLeft), true),
                (key(ShiftRight), true),
                (mouse(0), true),
                (mouse(0), false),
            ],
        );
        assert!(b.pressed("attack") && !b.held("attack"));
        frame(&mut b, vec![(key(ShiftLeft), false), (key(KeyD), true)]);
        assert_eq!(b.movement(), Vec2::ONE);
        assert!(b.held("sprint") && !b.pressed("attack"));
        b.tick(&Input::default(), Context::Inactive, 2.);
        frame(&mut b, vec![]);
        assert_eq!(b.movement(), Vec2::ZERO);
        assert!(!b.held("sprint"));
        frame(&mut b, vec![(wheel(true), true), (wheel(true), false)]);
        assert!(b.pressed("switch"));
    }

    #[test]
    fn deployment_and_focus_changes_release_buttons() {
        let mut b = Bindings::load("");
        let click = Input {
            edges: vec![(mouse(0), true)],
            ..Default::default()
        };
        b.tick(&click, Context::Deployment, 1.);
        frame(&mut b, vec![]);
        assert!(!b.held("attack"));
        b.tick(&click, Context::Combat, 2.);
        assert!(b.held("attack"));
        b.tick(
            &Input {
                focus_lost: true,
                ..Default::default()
            },
            Context::Combat,
            3.,
        );
        assert!(!b.held("attack"));
    }

    #[test]
    fn swaps_require_confirmation_and_round_trip_as_profile_deltas() {
        let mut b = Bindings::load("");
        let i = b
            .runtime
            .effective_bindings()
            .iter()
            .position(|v| v.id == "jump.0")
            .unwrap();
        assert!(!b.assign(i, key(KeyW), false));
        assert_eq!(b.name("jump"), "Space");
        assert!(b.assign(i, key(KeyW), true));
        let dir = std::env::temp_dir().join(format!("crusader-bindings-{}", std::process::id()));
        let mut settings = crate::settings::Settings::open(Some(&dir));
        settings.set_bindings(b.profile());
        assert!(settings.problems.is_empty(), "{:?}", settings.problems);
        drop(settings);
        let saved = crate::settings::Settings::open(Some(&dir));
        let mut restored = Bindings::load(saved.bindings());
        std::fs::remove_dir_all(dir).unwrap();
        assert_eq!(restored.hints("{forward} / {jump}"), "Space / W");
        frame(&mut restored, vec![(key(KeyW), true)]);
        assert!(restored.pressed("jump"));
        assert!(!restored.held("forward"));
        assert!(restored.assign(i, mouse(3), false));
        frame(&mut restored, vec![(mouse(3), true)]);
        assert!(restored.pressed("jump"));
        assert_eq!(Bindings::load("broken").name("jump"), "Space");
    }
}
