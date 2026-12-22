//! Drawn UI on render-engine's overlay: rectangles, rounded panels, images and text from a glyph
//! atlas rasterized on demand with fontdue, and immediate-mode buttons.

use crate::wgpu;
use std::collections::HashMap;

use glam::{Vec2, Vec4};
use render_engine::material::{Sampler, TextureData};
use render_engine::scene::{OverlayImage, OverlayQuad};
use render_engine::world::TextureId;
use render_engine::world::World;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Font {
    Regular,
    Bold,
    Title,
}

#[derive(Clone, Copy)]
struct Glyph {
    uv_min: Vec2,
    uv_max: Vec2,
    size: Vec2,
    offset: Vec2,
    advance: f32,
}

const ATLAS: u32 = 2048;

pub struct Fonts {
    fonts: [fontdue::Font; 3],
    pub atlas: TextureId,
    glyphs: HashMap<(Font, u32, char), Glyph>,
    /// Shelf packing.
    cursor: (u32, u32),
    shelf: u32,
}

impl Fonts {
    pub fn new(world: &mut World) -> Self {
        let load = |bytes: &[u8]| {
            fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default())
                .expect("embedded font")
        };
        let fonts = [
            load(include_bytes!("../assets/fonts/NotoSerif-Regular.ttf")),
            load(include_bytes!("../assets/fonts/NotoSerif-Bold.ttf")),
            load(include_bytes!("../assets/fonts/NotoSerifDisplay-Bold.ttf")),
        ];
        let atlas = world.add_texture(&TextureData {
            width: ATLAS,
            height: ATLAS,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            levels: vec![vec![0u8; (ATLAS * ATLAS * 4) as usize]],
            sampler: Sampler {
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                ..Sampler::default()
            },
        });
        Self {
            fonts,
            atlas,
            glyphs: HashMap::new(),
            cursor: (1, 1),
            shelf: 0,
        }
    }

    fn glyph(&mut self, world: &mut World, font: Font, px: u32, c: char) -> Glyph {
        if let Some(g) = self.glyphs.get(&(font, px, c)) {
            return *g;
        }
        let f = &self.fonts[font as usize];
        let (metrics, bitmap) = f.rasterize(c, px as f32);
        let (w, h) = (metrics.width as u32, metrics.height as u32);
        if self.cursor.0 + w + 2 >= ATLAS {
            self.cursor = (1, self.cursor.1 + self.shelf + 2);
            self.shelf = 0;
        }
        if self.cursor.1 + h + 2 >= ATLAS {
            // Full: start over (rare; glyphs are re-rasterized as needed).
            self.glyphs.clear();
            self.cursor = (1, 1);
            self.shelf = 0;
        }
        let (x, y) = self.cursor;
        if w > 0 && h > 0 {
            let mut pixels = vec![0u8; (w * h * 4) as usize];
            for (k, a) in bitmap.iter().enumerate() {
                pixels[k * 4..k * 4 + 4].copy_from_slice(&[255, 255, 255, *a]);
            }
            world.write_texture(self.atlas, (x, y), (w, h), &pixels);
        }
        self.cursor.0 += w + 2;
        self.shelf = self.shelf.max(h);
        let g = Glyph {
            uv_min: Vec2::new(x as f32, y as f32) / ATLAS as f32,
            uv_max: Vec2::new((x + w) as f32, (y + h) as f32) / ATLAS as f32,
            size: Vec2::new(w as f32, h as f32),
            offset: Vec2::new(metrics.xmin as f32, -(metrics.ymin as f32) - h as f32),
            advance: metrics.advance_width,
        };
        self.glyphs.insert((font, px, c), g);
        g
    }
}

pub fn rgba(r: u8, g: u8, b: u8, a: f32) -> Vec4 {
    let f = |c: u8| {
        let c = c as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    Vec4::new(f(r), f(g), f(b), a)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct Ui {
    pub open_controls: bool,
    pub quads: Vec<OverlayQuad>,
    pub size: Vec2,
    pub mouse: Vec2,
    pub clicked: bool,
    pub scale: f32,
}

impl Ui {
    pub fn new(size: Vec2, mouse: Vec2, clicked: bool) -> Self {
        let scale = (size.y / 1080.0).min(size.x / 1600.0).clamp(0.4, 2.0);
        Self {
            open_controls: false,
            quads: Vec::new(),
            size,
            mouse,
            clicked,
            scale,
        }
    }

    pub fn rect(&mut self, pos: Vec2, size: Vec2, color: Vec4) {
        self.quads.push(OverlayQuad::new(pos, size, color));
    }

    pub fn panel(&mut self, pos: Vec2, size: Vec2, color: Vec4, radius: f32) {
        self.quads
            .push(OverlayQuad::new(pos, size, color).rounded(radius));
    }

    pub fn image(&mut self, pos: Vec2, size: Vec2, texture: TextureId, color: Vec4) {
        self.quads
            .push(OverlayQuad::new(pos, size, color).with_image(OverlayImage::whole(texture)));
    }

    /// A frame of `thickness` around a rectangle.
    pub fn frame(&mut self, pos: Vec2, size: Vec2, thickness: f32, color: Vec4) {
        self.rect(pos, Vec2::new(size.x, thickness), color);
        self.rect(
            pos + Vec2::new(0.0, size.y - thickness),
            Vec2::new(size.x, thickness),
            color,
        );
        self.rect(pos, Vec2::new(thickness, size.y), color);
        self.rect(
            pos + Vec2::new(size.x - thickness, 0.0),
            Vec2::new(thickness, size.y),
            color,
        );
    }

    pub fn measure(&self, fonts: &Fonts, font: Font, px: f32, text: &str) -> f32 {
        let f = &fonts.fonts[font as usize];
        text.chars()
            .map(|c| f.metrics(c, px.round()).advance_width)
            .sum()
    }

    /// Draws `text` with its baseline at `pos.y` (top-left origin); returns its width.
    pub fn text(
        &mut self,
        world: &mut World,
        fonts: &mut Fonts,
        pos: Vec2,
        px: f32,
        font: Font,
        color: Vec4,
        align: Align,
        text: &str,
    ) -> f32 {
        let px_i = px.round().max(6.0) as u32;
        let width = self.measure(fonts, font, px_i as f32, text);
        let mut x = match align {
            Align::Left => pos.x,
            Align::Center => pos.x - width / 2.0,
            Align::Right => pos.x - width,
        }
        .round();
        let y = pos.y.round();
        for c in text.chars() {
            let g = fonts.glyph(world, font, px_i, c);
            if g.size.x > 0.0 {
                self.quads.push(
                    OverlayQuad::new(Vec2::new(x + g.offset.x, y + g.offset.y), g.size, color)
                        .with_image(OverlayImage {
                            texture: fonts.atlas,
                            uv_min: g.uv_min,
                            uv_max: g.uv_max,
                        }),
                );
            }
            x += g.advance;
        }
        width
    }

    /// Text with a soft dark shadow for legibility over the scene.
    pub fn shadowed(
        &mut self,
        world: &mut World,
        fonts: &mut Fonts,
        pos: Vec2,
        px: f32,
        font: Font,
        color: Vec4,
        align: Align,
        text: &str,
    ) -> f32 {
        let shadow = Vec4::new(0.0, 0.0, 0.0, color.w * 0.7);
        self.text(
            world,
            fonts,
            pos + Vec2::splat(px * 0.06 + 1.0),
            px,
            font,
            shadow,
            align,
            text,
        );
        self.text(world, fonts, pos, px, font, color, align, text)
    }

    /// Wrapped text within `width`; returns the height used.
    pub fn paragraph(
        &mut self,
        world: &mut World,
        fonts: &mut Fonts,
        pos: Vec2,
        width: f32,
        px: f32,
        font: Font,
        color: Vec4,
        text: &str,
    ) -> f32 {
        let mut line = String::new();
        let mut y = pos.y;
        let lh = px * 1.4;
        for word in text.split_whitespace() {
            let trial = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };
            if self.measure(fonts, font, px, &trial) > width && !line.is_empty() {
                self.text(
                    world,
                    fonts,
                    Vec2::new(pos.x, y),
                    px,
                    font,
                    color,
                    Align::Left,
                    &line,
                );
                y += lh;
                line = word.to_string();
            } else {
                line = trial;
            }
        }
        if !line.is_empty() {
            self.text(
                world,
                fonts,
                Vec2::new(pos.x, y),
                px,
                font,
                color,
                Align::Left,
                &line,
            );
            y += lh;
        }
        y - pos.y
    }

    pub fn hovered(&self, pos: Vec2, size: Vec2) -> bool {
        let m = self.mouse;
        m.x >= pos.x && m.y >= pos.y && m.x <= pos.x + size.x && m.y <= pos.y + size.y
    }

    /// A button; true when clicked this frame.
    #[allow(clippy::too_many_arguments)]
    pub fn button(
        &mut self,
        world: &mut World,
        fonts: &mut Fonts,
        pos: Vec2,
        size: Vec2,
        label: &str,
        selected: bool,
        px: f32,
    ) -> bool {
        let hover = self.hovered(pos, size);
        let bg = if selected {
            rgba(150, 30, 24, 0.92)
        } else if hover {
            rgba(70, 56, 40, 0.92)
        } else {
            rgba(28, 22, 18, 0.82)
        };
        self.panel(pos, size, bg, 4.0 * self.scale);
        let border = if selected || hover {
            rgba(222, 186, 110, 0.9)
        } else {
            rgba(150, 120, 80, 0.5)
        };
        self.frame(pos, size, 1.5, border);
        let text_color = if selected || hover {
            rgba(250, 238, 210, 1.0)
        } else {
            rgba(220, 205, 175, 1.0)
        };
        self.text(
            world,
            fonts,
            Vec2::new(pos.x + size.x / 2.0, pos.y + size.y / 2.0 + px * 0.36),
            px,
            Font::Bold,
            text_color,
            Align::Center,
            label,
        );
        hover && self.clicked
    }
}
