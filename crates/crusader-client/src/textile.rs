//! Woven cloth for tents, awnings and other untextured canvas.
use crate::textures::{Image, texture_data};
use render_engine::world::{TextureId, World};
use std::f32::consts::TAU;

pub fn weave(world: &mut World) -> TextureId {
    const N: u32 = 256;
    let mut rgba = Vec::with_capacity((N * N * 4) as usize);
    for j in 0..N {
        for i in 0..N {
            let x = i as f32 * TAU / N as f32;
            let y = j as f32 * TAU / N as f32;
            let thread = (x * 64.).sin() * (y * 64.).cos();
            let slub = (x * 31. + (y * 3.).sin()).sin() + (y * 57.).cos();
            let fold = (x * 4. + 0.55 * (y * 2.).sin()).sin();
            let ripple = (x * 9. - y + fold).sin();
            let grain = (i * 173 + j * 397 + i * j * 71) % 41;
            let value = (211. + 14. * thread + 6. * slub + 17. * fold + 10. * ripple + grain as f32
                - 20.)
                .clamp(0., 255.) as u8;
            rgba.extend_from_slice(&[value, value, value.saturating_sub(4), 255]);
        }
    }
    world.add_texture(&texture_data(
        &Image {
            width: N,
            height: N,
            rgba,
        },
        true,
    ))
}
