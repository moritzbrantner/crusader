//! What came in from keyboard and mouse since the last frame.

use glam::Vec2;
use winit::keyboard::KeyCode;

#[derive(Default)]
pub struct Input {
    pub edges: Vec<(input_bindings_core::InputStroke, bool)>,
    pub focus_lost: bool,
    pub pressed: Vec<KeyCode>,
    pub mouse_delta: Vec2,
    pub mouse_pos: Vec2,
    pub lmb_pressed: bool,
    /// Characters typed this frame, for text fields.
    pub typed: String,
}

impl Input {
    pub fn hit(&self, k: KeyCode) -> bool {
        self.pressed.contains(&k)
    }
    /// Clears what lasts one frame.
    pub fn end_frame(&mut self) {
        self.pressed.clear();
        self.mouse_delta = Vec2::ZERO;
        self.lmb_pressed = false;
        self.edges.clear();
        self.focus_lost = false;
        self.typed.clear();
    }
}
