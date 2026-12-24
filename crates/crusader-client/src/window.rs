//! The game in a window: the event loop's events to the game's input, and its frames to the screen.

use std::sync::Arc;

use glam::Vec2;
use render_engine::world::World;
use winit::application::ApplicationHandler;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{CursorGrabMode, Window, WindowId};

use crusader_sim::BattleConfig;

use crate::environment::ENVIRONMENT;
use crate::game::Game;
use crate::input::Input;
use crate::{bindings, display, sound, wgpu};

/// Opens the game, straight into the battle `demo` if there is one, until it is closed.
pub fn run(demo: Option<BattleConfig>) {
    let event_loop = EventLoop::new().expect("an event loop");
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App {
        state: None,
        input: Input::default(),
        last: web_time::Instant::now(),
        captured: false,
        demo,
        frames: 0,
        fps_t: 0.0,
        last_raw: web_time::Instant::now(),
    };
    event_loop.run_app(&mut app).expect("the event loop runs");
}

struct Running {
    display: display::Display,
    world: World,
    game: Game,
    sound: sound::Sound,
}

struct App {
    state: Option<Running>,
    input: Input,
    last: web_time::Instant,
    captured: bool,
    demo: Option<BattleConfig>,
    frames: u32,
    fps_t: f32,
    last_raw: web_time::Instant,
}

impl App {
    fn set_capture(&mut self, on: bool) {
        let Some(st) = &self.state else { return };
        if on == self.captured {
            return;
        }
        let w = &st.display.window;
        if on {
            let ok = w
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| w.set_cursor_grab(CursorGrabMode::Confined));
            if ok.is_ok() {
                w.set_cursor_visible(false);
                self.captured = true;
            }
        } else {
            let _ = w.set_cursor_grab(CursorGrabMode::None);
            w.set_cursor_visible(true);
            self.captured = false;
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("Crusader — Battles of Outremer")
            .with_inner_size(winit::dpi::LogicalSize::new(1600.0, 900.0))
            .with_maximized(true);
        let window = Arc::new(event_loop.create_window(attrs).expect("a window"));
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let display = display::Display::new(&instance, window);
        let mut world = World::new(&display.renderer);
        let mut game = Game::new(&mut world);
        if let Some(config) = self.demo.take() {
            game.start_battle(&mut world, config, true);
        }
        self.state = Some(Running {
            display,
            world,
            game,
            sound: sound::Sound::new(),
        });
        self.last = web_time::Instant::now();
    }

    fn device_event(&mut self, _event_loop: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event
            && self.captured
        {
            self.input.mouse_delta += Vec2::new(delta.0 as f32, delta.1 as f32);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(st) = &mut self.state {
                    st.display.resize(size.width, size.height);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    match event.state {
                        ElementState::Pressed => {
                            if !event.repeat {
                                self.input.pressed.push(code);
                            }
                            if let Some(text) = &event.text {
                                self.input
                                    .typed
                                    .extend(text.chars().filter(|c| !c.is_control()));
                            }
                            if event.repeat && code == winit::keyboard::KeyCode::Backspace {
                                self.input.pressed.push(code);
                            }
                            if !event.repeat {
                                self.input.edges.push((bindings::key(code), true));
                            }
                        }
                        ElementState::Released => {
                            self.input.edges.push((bindings::key(code), false));
                        }
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let down = state == ElementState::Pressed;
                let id = match button {
                    MouseButton::Left => 0,
                    MouseButton::Middle => 1,
                    MouseButton::Right => 2,
                    MouseButton::Back => 3,
                    MouseButton::Forward => 4,
                    _ => return,
                };
                self.input.lmb_pressed |= down && id == 0;
                self.input.edges.push((bindings::mouse(id), down));
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.input.mouse_pos = Vec2::new(position.x as f32, position.y as f32);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let amount = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.0,
                };
                if amount != 0. {
                    let stroke = bindings::wheel(amount > 0.);
                    self.input
                        .edges
                        .extend([(stroke.clone(), true), (stroke, false)]);
                }
            }
            WindowEvent::Focused(false) => {
                self.input = Input {
                    focus_lost: true,
                    ..Default::default()
                };
                self.set_capture(false);
            }
            WindowEvent::RedrawRequested => {
                let now = web_time::Instant::now();
                let dt = (now - self.last).as_secs_f32().min(0.1);
                self.frames += 1;
                self.fps_t += (now - self.last_raw).as_secs_f32();
                self.last_raw = now;
                if self.fps_t >= 5.0 {
                    if ENVIRONMENT.print_fps {
                        eprintln!("crusader: {:.0} fps", self.frames as f32 / self.fps_t);
                    }
                    self.frames = 0;
                    self.fps_t = 0.0;
                }
                self.last = now;
                let want_capture;
                {
                    let Some(st) = &mut self.state else { return };
                    let (w, h) = st.display.size();
                    let size = Vec2::new(w as f32, h as f32);
                    let frame = st.game.frame(&mut st.world, &self.input, dt, size);
                    st.display.set_quality(st.game.options.quality);
                    st.display.render(
                        &mut st.world,
                        &frame.scene,
                        &frame.instances,
                        dt,
                        frame.clouds,
                    );
                    let options = st.game.options;

                    st.sound
                        .set_volume(options.master_volume, options.effects_volume);
                    let cues = st.game.take_cues();
                    st.sound.update(dt, st.game.listener(), &cues);
                    if st.game.quit {
                        event_loop.exit();
                    }
                    want_capture = st.game.capture_mouse;
                }
                self.set_capture(want_capture);
                self.input.end_frame();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(st) = &self.state {
            st.display.window.request_redraw();
        }
    }
}
