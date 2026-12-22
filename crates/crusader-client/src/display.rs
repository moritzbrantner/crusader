//! The window's GPU side: surface, device and render-engine's renderer and viewport. The game
//! owns the frame; render-engine draws its world and the frame's instances into the surface.

use crate::wgpu;
use std::sync::Arc;

use render_engine::renderer::{Renderer, Viewport, renderer_limits};
use render_engine::scene::Scene;
use render_engine::world::{Instance, World};
use winit::window::Window;

pub struct Display {
    pub window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pub renderer: Renderer,
    viewport: Viewport,
    quality: Option<crate::settings::Quality>,
}

impl Display {
    pub fn new(instance: &wgpu::Instance, window: Arc<Window>) -> Self {
        let surface = instance
            .create_surface(Arc::clone(&window))
            .expect("create wgpu surface");
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .expect("no GPU adapter could draw to the window: Crusader needs Vulkan, Metal or DX12 (on Linux, check that your Vulkan driver is installed)");
        let features = adapter.features()
            & (wgpu::Features::DEPTH_CLIP_CONTROL
                | wgpu::Features::TEXTURE_COMPRESSION_BC
                | wgpu::Features::DUAL_SOURCE_BLENDING
                | wgpu::Features::FLOAT32_FILTERABLE);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("crusader"),
            required_features: features,
            required_limits: renderer_limits(&adapter.limits()),
            ..Default::default()
        }))
        .expect("request GPU device");
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .expect("surface unsupported by adapter");
        let caps = surface.get_capabilities(&adapter);
        if let Some(format) = caps.formats.iter().find(|f| f.is_srgb()) {
            config.format = *format;
        }
        // Mailbox where offered: tear-free without blocking when the window is hidden (Wayland
        // stops frame callbacks for occluded surfaces, and FIFO would stall the game).
        config.present_mode = if caps.present_modes.contains(&wgpu::PresentMode::Mailbox) {
            wgpu::PresentMode::Mailbox
        } else {
            wgpu::PresentMode::AutoVsync
        };
        surface.configure(&device, &config);
        let renderer = Renderer::new(&device, &queue, config.format);
        renderer.set_async_pipelines(true);
        let mut viewport = Viewport::new(&renderer, config.width, config.height);
        viewport.set_wind(Some(render_engine::wind::Wind::default()));

        Self {
            window,
            surface,
            config,
            device,
            queue,
            renderer,
            viewport,
            quality: None,
        }
    }

    /// Update persistent GPU resources only when the graphics preset changes.
    pub fn set_quality(&mut self, quality: crate::settings::Quality) {
        if self.quality != Some(quality) {
            self.quality = Some(quality);
            configure(&mut self.viewport, &self.renderer, quality);
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.viewport.resize(&self.renderer, width, height);
    }

    pub fn render(
        &mut self,
        world: &mut World,
        scene: &Scene,
        instances: &[Instance],
        dt: f32,
        clouds: Option<render_engine::cloud_shadows::CloudShadows>,
    ) {
        if self.viewport.cloud_shadows() != clouds {
            self.viewport.set_cloud_shadows(clouds);
        }
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(f)
            | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            _ => return,
        };
        let target = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        world.step_particles(&mut encoder, dt.min(0.1), None);
        self.renderer
            .prepare(&mut self.viewport, world, scene, instances);
        self.renderer
            .encode(&mut encoder, &self.viewport, world, &target, None);
        self.queue.submit([encoder.finish()]);
        self.window.pre_present_notify();
        self.queue.present(frame);
    }
}

/// Keep captures and the live renderer on the same lighting path.
pub fn configure(view: &mut Viewport, renderer: &Renderer, quality: crate::settings::Quality) {
    use crate::settings::Quality;
    use render_engine::renderer::{AmbientOcclusion, AmbientOcclusionQuality, Bloom};
    view.set_grass(Some(quality.grass()));
    view.set_deband_dither(true);
    let mut grade = render_engine::grading::ColorGrading::default();
    grade.shadows.saturation = 0.84;
    grade.shadows.gamma = 1.025;
    grade.midtones.contrast = 1.09;
    grade.highlights.saturation = 0.88;
    grade.global.post_saturation = 1.06;
    view.set_color_grading(grade);
    let ao = match quality {
        Quality::Low => None,
        Quality::Medium => Some(AmbientOcclusionQuality::Medium),
        Quality::High => Some(AmbientOcclusionQuality::High),
    };
    if let Err(reason) = view.set_ambient_occlusion(
        renderer,
        ao.map(|quality| AmbientOcclusion {
            quality,
            radius: 1.05,
            thickness: 0.36,
            ..Default::default()
        }),
    ) {
        eprintln!("Ambient occlusion unavailable: {reason:?}");
    }
    view.set_bloom(
        renderer,
        ao.map(|_| Bloom {
            intensity: 0.065,
            threshold: 0.88,
            max_mip_dimension: if quality == Quality::High { 512 } else { 256 },
            ..Bloom::EMISSIVE
        }),
    );
}
