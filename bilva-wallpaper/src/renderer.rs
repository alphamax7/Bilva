//! The wgpu side of the wallpaper: seven GPU passes that reproduce the
//! PyTorch design.
//!
//! Ported from ascii_wave (`github.com/unknown-xenon-star/ascii_wave`, MIT OR
//! Apache-2.0); the only change is that the geometry constants come from
//! `bilva::geometry` through build.rs.
//!
//! ```text
//!   cells    (240x90)  shoreline + beach + sea per character cell
//!   spray    (940)     particles stamp the cell they land on
//!   resolve  (240x90)  winning particle per cell is written over the sea
//!   combine  (240x90)  sea over beach, then the cursor glow
//!   light    (240x90)  per-cell mean glyph coverage times the ink
//!   halo     (240x90)  near + far gaussian blur of that light image
//!   composite (1920x1080) glyph tiles screened with the upsampled halo
//! ```

use std::borrow::Cow;

use bytemuck::{Pod, Zeroable};

use crate::atlas;
use crate::consts::*;

/// The geometry constants, generated from `bilva::geometry` by build.rs.
const GEOMETRY: &str = include_str!(concat!(env!("OUT_DIR"), "/geometry.wgsl"));
const PRELUDE: &str = include_str!("shaders/prelude.wgsl");

/// Join the shader parts: geometry first, then the prelude and the pass.
fn source(parts: &[&str]) -> String {
    parts.join("\n")
}
const NOISE: &str = include_str!("shaders/noise.wgsl");
const SHORE: &str = include_str!("shaders/shore.wgsl");
const SPRAY_COMMON: &str = include_str!("shaders/spray_common.wgsl");
const CELLS_WGSL: &str = include_str!("shaders/cells.wgsl");
const SPRAY: &str = include_str!("shaders/spray.wgsl");
const RESOLVE: &str = include_str!("shaders/resolve.wgsl");
const COMBINE: &str = include_str!("shaders/combine.wgsl");
const LIGHT: &str = include_str!("shaders/light.wgsl");
const HALO: &str = include_str!("shaders/halo.wgsl");
const COMPOSITE: &str = include_str!("shaders/composite.wgsl");
const BLIT: &str = include_str!("shaders/blit.wgsl");

/// Layout of the per-frame uniform block. The explicit pad keeps `mouse` at
/// byte 8, where WGSL puts a `vec2<f32>`.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct Globals {
    t: f32,
    _pad: f32,
    mouse: [f32; 2],
    prev: [f32; 2],
    flags: [u32; 2],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct Particle {
    pos: f32,
    col: u32,
    by: u32,
    emission: f32,
    life: f32,
    kicks: f32,
    cross: f32,
    spark: f32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct BlitUniforms {
    size: [f32; 2],
    pad: [f32; 2],
}

/// splitmix64, so the particle and noise fields are the same on every run.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Rng(seed)
    }

    fn next_u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z = z ^ (z >> 31);
        (z >> 32) as u32
    }

    fn unit(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }

    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unit()
    }
}

// Many fields exist only to keep GPU resources alive for the lifetime of the
// bind groups that reference them.
#[allow(dead_code)]
/// Frames rendered so far, for the first-three-frames trace.
static TRACE_FRAMES: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

// The buffers and textures below are kept alive for the bind groups that use
// them (and so the GPU memory is not released); they are never read by Rust.
#[allow(dead_code)]
pub struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,

    globals: wgpu::Buffer,
    blit_uniforms: wgpu::Buffer,
    field_buf: wgpu::Buffer,
    particles: wgpu::Buffer,
    glyph_mean: wgpu::Buffer,

    beach_l: wgpu::Buffer,
    beach_rgb: wgpu::Buffer,
    sea_l: wgpu::Buffer,
    sea_rgb: wgpu::Buffer,
    sea_raw_g: wgpu::Buffer,
    spray_prio: wgpu::Buffer,
    out_l: wgpu::Buffer,
    out_ink: wgpu::Buffer,

    light_tex: wgpu::Texture,
    halo_tex: wgpu::Texture,
    light_view: wgpu::TextureView,
    halo_view: wgpu::TextureView,
    atlas_tex: wgpu::Texture,
    atlas_view: wgpu::TextureView,
    sampler: wgpu::Sampler,

    target: wgpu::Texture,
    target_view: wgpu::TextureView,
    readback: wgpu::Buffer,

    pipe_cells: wgpu::ComputePipeline,
    pipe_spray: wgpu::ComputePipeline,
    pipe_resolve: wgpu::ComputePipeline,
    pipe_combine: wgpu::ComputePipeline,
    pipe_light: wgpu::ComputePipeline,
    pipe_halo: wgpu::ComputePipeline,
    pipe_composite: wgpu::RenderPipeline,
    pipe_blit: wgpu::RenderPipeline,

    bg_cells: wgpu::BindGroup,
    bg_spray: wgpu::BindGroup,
    bg_combine: wgpu::BindGroup,
    bg_light: wgpu::BindGroup,
    bg_halo: wgpu::BindGroup,
    bg_composite: wgpu::BindGroup,
    bg_blit: wgpu::BindGroup,

    prev_mouse: Option<(f32, f32)>,

    blit_format: wgpu::TextureFormat,
}

async fn request_adapter(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'_>>,
) -> Result<wgpu::Adapter, String> {
    instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: surface,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        })
        .await
        .map_err(|e| format!("no compatible GPU adapter found: {e}"))
}

impl Renderer {
    /// Headless renderer, used by the wallpaper host.
    pub async fn new(instance: &wgpu::Instance) -> Result<Self, String> {
        let adapter = request_adapter(instance, None).await?;
        Self::build(adapter, wgpu::TextureFormat::Rgba8Unorm).await
    }

    /// Renderer plus a configured surface, used by the window preview.
    pub async fn with_surface(
        instance: &wgpu::Instance,
        surface: &wgpu::Surface<'_>,
        width: u32,
        height: u32,
    ) -> Result<(Self, wgpu::SurfaceConfiguration), String> {
        let adapter = request_adapter(instance, Some(surface)).await?;
        let caps = surface.get_capabilities(&adapter);

        // The design writes raw 8-bit values, so a non-sRGB surface keeps the
        // colours exactly as the Python produced them.
        eprintln!(
            "[wgpu] surface formats: {:?} (alpha {:?}, present {:?})",
            caps.formats, caps.alpha_modes, caps.present_modes
        );

        // wgpu 31 has no `TextureFormat::is_srgb`: the default config fills the
        // colour space and view formats, then a non-sRGB format is picked the
        // same way the shell does (Bgra8Unorm when the surface offers it).
        let mut config = surface
            .get_default_config(&adapter, width.max(1), height.max(1))
            .ok_or_else(|| "no default surface config".to_string())?;
        if caps.formats.contains(&wgpu::TextureFormat::Bgra8Unorm) {
            config.format = wgpu::TextureFormat::Bgra8Unorm;
        }
        config.present_mode = wgpu::PresentMode::Fifo;
        let format = config.format;

        let renderer = Self::build(adapter, format).await?;
        surface.configure(&renderer.device, &config);
        Ok((renderer, config))
    }

    async fn build(
        adapter: wgpu::Adapter,
        blit_format: wgpu::TextureFormat,
    ) -> Result<Self, String> {
        let info = adapter.get_info();
        eprintln!(
            "[wgpu] {} ({:?}, {:?})",
            info.name, info.backend, info.device_type
        );

        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("shoreline"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::default().using_resolution(adapter.limits()),
                    ..Default::default()
                },
            )
            .await
            .map_err(|e| format!("request_device failed: {e}"))?;

        Self::from_device(device, queue, blit_format)
    }

    /// Build the renderer on a device and queue the caller already owns — the
    /// shell's — so the wallpaper and the glass share one adapter and one
    /// device (the last TODO item: one event loop, one adapter).
    pub fn from_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        blit_format: wgpu::TextureFormat,
    ) -> Result<Self, String> {
        // ------------------------------------------------------------ data
        let atlas = atlas::build();
        let inked = atlas.texels.iter().filter(|v| **v > 0).count();
        eprintln!(
            "[atlas] {} of {} texels inked, mean coverage {:.4}",
            inked,
            atlas.texels.len(),
            atlas.mean.iter().sum::<f32>() / atlas.mean.len() as f32
        );

        let mut rng = Rng::new(0x005E_ED21_8493);

        let mut field = vec![0.0f32; 256 * 256];
        for v in field.iter_mut() {
            *v = rng.range(-1.0, 1.0);
        }

        let mut particles = Vec::with_capacity(PARTICLE_COUNT as usize);
        for _ in 0..PARTICLE_COUNT {
            let pos = rng.range(-93.0, 93.0);
            let col = (0.607 * pos + 119.5).round().clamp(0.0, 239.0) as u32;
            let by = (-0.795 * pos / 1.5 + 44.5).round().clamp(0.0, 89.0) as u32;
            let emission = 0.24 + 1.96 * rng.unit().powf(1.36);
            let life = rng.range(0.23, 0.63);
            let kicks = rng.range(6.0, 32.0);
            let cross = rng.range(-11.0, 11.0);
            let spark = rng.unit();
            particles.push(Particle {
                pos,
                col,
                by,
                emission,
                life,
                kicks,
                cross,
                spark,
            });
        }

        // --------------------------------------------------------- buffers
        let globals = buffer(
            &device,
            "globals",
            std::mem::size_of::<Globals>() as u64,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let blit_uniforms = buffer(
            &device,
            "blit uniforms",
            std::mem::size_of::<BlitUniforms>() as u64,
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        );
        let field_buf = buffer(
            &device,
            "field",
            (field.len() * 4) as u64,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        );
        let particle_buf = buffer(
            &device,
            "particles",
            std::mem::size_of_val(&particles[..]) as u64,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        );
        let glyph_mean = buffer(
            &device,
            "glyph mean",
            (atlas.mean.len() * 4) as u64,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        );

        let cells_bytes = (CELLS * 4) as u64;
        let rgb_bytes = (CELLS * 16) as u64;

        let beach_l = buffer(
            &device,
            "beach letters",
            cells_bytes,
            wgpu::BufferUsages::STORAGE,
        );
        let beach_rgb = buffer(&device, "beach rgb", rgb_bytes, wgpu::BufferUsages::STORAGE);
        let sea_l = buffer(
            &device,
            "sea letters",
            cells_bytes,
            wgpu::BufferUsages::STORAGE,
        );
        let sea_rgb = buffer(&device, "sea rgb", rgb_bytes, wgpu::BufferUsages::STORAGE);
        let sea_raw_g = buffer(
            &device,
            "sea raw green",
            cells_bytes,
            wgpu::BufferUsages::STORAGE,
        );
        let spray_prio = buffer(
            &device,
            "spray priority",
            cells_bytes,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        );
        let out_l = buffer(&device, "letters", cells_bytes, wgpu::BufferUsages::STORAGE);
        let out_ink = buffer(&device, "ink", rgb_bytes, wgpu::BufferUsages::STORAGE);

        queue.write_buffer(&field_buf, 0, bytemuck::cast_slice(&field));
        queue.write_buffer(&particle_buf, 0, bytemuck::cast_slice(&particles));
        queue.write_buffer(&glyph_mean, 0, bytemuck::cast_slice(&atlas.mean));

        // -------------------------------------------------------- textures
        let light_tex = texture(
            &device,
            "light",
            COLS,
            ROWS,
            wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let halo_tex = texture(
            &device,
            "halo",
            COLS,
            ROWS,
            wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let atlas_tex = texture(
            &device,
            "atlas",
            atlas::ATLAS_W as u32,
            atlas::ATLAS_H as u32,
            wgpu::TextureFormat::R8Unorm,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        let target = texture(
            &device,
            "frame",
            WIDTH,
            HEIGHT,
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
        );

        let light_view = light_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let halo_view = halo_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let atlas_view = atlas_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let target_view = target.create_view(&wgpu::TextureViewDescriptor::default());

        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &atlas_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &atlas.texels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(atlas::ATLAS_W as u32),
                rows_per_image: Some(atlas::ATLAS_H as u32),
            },
            wgpu::Extent3d {
                width: atlas::ATLAS_W as u32,
                height: atlas::ATLAS_H as u32,
                depth_or_array_layers: 1,
            },
        );

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("halo sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });

        let readback = buffer(
            &device,
            "readback",
            (WIDTH * HEIGHT * 4) as u64,
            wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        );

        // ------------------------------------------------------------ bgls
        let vis = wgpu::ShaderStages::COMPUTE;

        let bgl_cells = bgl(
            &device,
            "cells",
            vec![
                uniform_entry(0, vis),
                storage_entry(1, vis, true),
                storage_entry(2, vis, false),
                storage_entry(3, vis, false),
                storage_entry(4, vis, false),
                storage_entry(5, vis, false),
                storage_entry(6, vis, false),
            ],
        );
        let bgl_spray = bgl(
            &device,
            "spray",
            vec![
                uniform_entry(0, vis),
                storage_entry(1, vis, true),
                storage_entry(2, vis, true),
                storage_entry(3, vis, false),
                storage_entry(4, vis, false),
                storage_entry(5, vis, false),
                storage_entry(6, vis, true),
            ],
        );
        let bgl_combine = bgl(
            &device,
            "combine",
            vec![
                uniform_entry(0, vis),
                storage_entry(1, vis, true),
                storage_entry(2, vis, true),
                storage_entry(3, vis, true),
                storage_entry(4, vis, true),
                storage_entry(5, vis, true),
                storage_entry(6, vis, false),
                storage_entry(7, vis, false),
            ],
        );
        let bgl_light = bgl(
            &device,
            "light",
            vec![
                uniform_entry(0, vis),
                storage_entry(1, vis, true),
                storage_entry(2, vis, true),
                storage_entry(3, vis, true),
                storage_entry(4, vis, true),
                storage_texture_entry(5, vis, wgpu::TextureFormat::Rgba16Float),
            ],
        );
        let bgl_halo = bgl(
            &device,
            "halo",
            vec![
                uniform_entry(0, vis),
                storage_entry(1, vis, true),
                texture_entry(2, vis),
                storage_texture_entry(3, vis, wgpu::TextureFormat::Rgba16Float),
            ],
        );
        let bgl_composite = bgl(
            &device,
            "composite",
            vec![
                uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                storage_entry(1, wgpu::ShaderStages::FRAGMENT, true),
                storage_entry(2, wgpu::ShaderStages::FRAGMENT, true),
                texture_entry(3, wgpu::ShaderStages::FRAGMENT),
                texture_entry(4, wgpu::ShaderStages::FRAGMENT),
                sampler_entry(5, wgpu::ShaderStages::FRAGMENT),
            ],
        );
        let bgl_blit = bgl(
            &device,
            "blit",
            vec![
                uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                texture_entry(1, wgpu::ShaderStages::FRAGMENT),
                sampler_entry(2, wgpu::ShaderStages::FRAGMENT),
            ],
        );

        // ------------------------------------------------------- pipelines
        let layout_cells = layout(&device, "cells", &bgl_cells);
        let layout_spray = layout(&device, "spray", &bgl_spray);
        let layout_combine = layout(&device, "combine", &bgl_combine);
        let layout_light = layout(&device, "light", &bgl_light);
        let layout_halo = layout(&device, "halo", &bgl_halo);
        let layout_composite = layout(&device, "composite", &bgl_composite);
        let layout_blit = layout(&device, "blit", &bgl_blit);

        let pipe_cells = compute_pipeline(
            &device,
            "cells",
            source(&[GEOMETRY, PRELUDE, NOISE, SHORE, CELLS_WGSL]),
            &layout_cells,
        );
        let pipe_spray = compute_pipeline(
            &device,
            "spray",
            source(&[GEOMETRY, PRELUDE, NOISE, SHORE, SPRAY_COMMON, SPRAY]),
            &layout_spray,
        );
        let pipe_resolve = compute_pipeline(
            &device,
            "resolve",
            source(&[GEOMETRY, PRELUDE, NOISE, SHORE, SPRAY_COMMON, RESOLVE]),
            &layout_spray,
        );
        let pipe_combine = compute_pipeline(
            &device,
            "combine",
            source(&[GEOMETRY, PRELUDE, NOISE, COMBINE]),
            &layout_combine,
        );
        let pipe_light = compute_pipeline(
            &device,
            "light",
            source(&[GEOMETRY, PRELUDE, NOISE, LIGHT]),
            &layout_light,
        );
        let pipe_halo = compute_pipeline(
            &device,
            "halo",
            source(&[GEOMETRY, PRELUDE, NOISE, HALO]),
            &layout_halo,
        );

        let pipe_composite = render_pipeline(
            &device,
            "composite",
            source(&[GEOMETRY, PRELUDE, COMPOSITE]),
            &layout_composite,
            wgpu::TextureFormat::Rgba8Unorm,
        );
        let pipe_blit =
            render_pipeline(&device, "blit", BLIT.to_string(), &layout_blit, blit_format);

        // ----------------------------------------------------- bind groups
        let bg_cells = bind_group(
            &device,
            "cells",
            &bgl_cells,
            vec![
                uniform_res(&globals),
                storage_res(&field_buf),
                storage_res(&beach_l),
                storage_res(&beach_rgb),
                storage_res(&sea_l),
                storage_res(&sea_rgb),
                storage_res(&sea_raw_g),
            ],
        );
        let bg_spray = bind_group(
            &device,
            "spray",
            &bgl_spray,
            vec![
                uniform_res(&globals),
                storage_res(&field_buf),
                storage_res(&particle_buf),
                storage_res(&sea_l),
                storage_res(&sea_rgb),
                storage_res(&spray_prio),
                storage_res(&sea_raw_g),
            ],
        );
        let bg_combine = bind_group(
            &device,
            "combine",
            &bgl_combine,
            vec![
                uniform_res(&globals),
                storage_res(&field_buf),
                storage_res(&beach_l),
                storage_res(&beach_rgb),
                storage_res(&sea_l),
                storage_res(&sea_rgb),
                storage_res(&out_l),
                storage_res(&out_ink),
            ],
        );
        let bg_light = bind_group(
            &device,
            "light",
            &bgl_light,
            vec![
                uniform_res(&globals),
                storage_res(&field_buf),
                storage_res(&out_l),
                storage_res(&out_ink),
                storage_res(&glyph_mean),
                wgpu::BindingResource::TextureView(&light_view),
            ],
        );
        let bg_halo = bind_group(
            &device,
            "halo",
            &bgl_halo,
            vec![
                uniform_res(&globals),
                storage_res(&field_buf),
                wgpu::BindingResource::TextureView(&light_view),
                wgpu::BindingResource::TextureView(&halo_view),
            ],
        );
        let bg_composite = bind_group(
            &device,
            "composite",
            &bgl_composite,
            vec![
                uniform_res(&globals),
                storage_res(&out_l),
                storage_res(&out_ink),
                wgpu::BindingResource::TextureView(&atlas_view),
                wgpu::BindingResource::TextureView(&halo_view),
                wgpu::BindingResource::Sampler(&sampler),
            ],
        );
        let bg_blit = bind_group(
            &device,
            "blit",
            &bgl_blit,
            vec![
                uniform_res(&blit_uniforms),
                wgpu::BindingResource::TextureView(&target_view),
                wgpu::BindingResource::Sampler(&sampler),
            ],
        );

        Ok(Self {
            device,
            queue,
            globals,
            blit_uniforms,
            field_buf,
            particles: particle_buf,
            glyph_mean,
            beach_l,
            beach_rgb,
            sea_l,
            sea_rgb,
            sea_raw_g,
            spray_prio,
            out_l,
            out_ink,
            light_tex,
            halo_tex,
            light_view,
            halo_view,
            atlas_tex,
            atlas_view,
            sampler,
            target,
            target_view,
            readback,
            pipe_cells,
            pipe_spray,
            pipe_resolve,
            pipe_combine,
            pipe_light,
            pipe_halo,
            pipe_composite,
            pipe_blit,
            bg_cells,
            bg_spray,
            bg_combine,
            bg_light,
            bg_halo,
            bg_composite,
            bg_blit,
            blit_format,
            prev_mouse: None,
        })
    }

    /// Render one frame. `mouse` is in design pixels (0..1920, 0..1080).
    pub fn render(&mut self, t: f32, mouse: Option<(f32, f32)>) {
        let (mx, my) = mouse.unwrap_or((0.0, 0.0));
        let has_mouse = if mouse.is_some() { 1u32 } else { 0u32 };
        let (px, py, has_prev) = match (self.prev_mouse, has_mouse) {
            (Some((x, y)), 1) => (x, y, 1u32),
            _ => (0.0, 0.0, 0u32),
        };

        let globals = Globals {
            t: t % PERIOD,
            _pad: 0.0,
            mouse: [mx, my],
            prev: [px, py],
            flags: [has_mouse, has_prev],
        };
        let n = TRACE_FRAMES.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        let tr = n <= 3;
        if tr {
            bilva::trace!("wgpu: frame {n}: write globals");
        }
        self.queue
            .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
        self.prev_mouse = if has_mouse == 1 { Some((mx, my)) } else { None };

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });

        let groups = (
            COLS.div_ceil(8),
            ROWS.div_ceil(8),
            PARTICLE_COUNT.div_ceil(64),
        );

        encoder.clear_buffer(&self.spray_prio, 0, None);

        compute_pass(
            &mut encoder,
            "cells",
            &self.pipe_cells,
            &self.bg_cells,
            groups.0,
            groups.1,
        );
        compute_pass(
            &mut encoder,
            "spray",
            &self.pipe_spray,
            &self.bg_spray,
            groups.2,
            1,
        );
        compute_pass(
            &mut encoder,
            "resolve",
            &self.pipe_resolve,
            &self.bg_spray,
            groups.0,
            groups.1,
        );
        compute_pass(
            &mut encoder,
            "combine",
            &self.pipe_combine,
            &self.bg_combine,
            groups.0,
            groups.1,
        );
        compute_pass(
            &mut encoder,
            "light",
            &self.pipe_light,
            &self.bg_light,
            groups.0,
            groups.1,
        );
        compute_pass(
            &mut encoder,
            "halo",
            &self.pipe_halo,
            &self.bg_halo,
            groups.0,
            groups.1,
        );

        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("composite"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipe_composite);
            pass.set_bind_group(0, &self.bg_composite, &[]);
            pass.draw(0..3, 0..1);
        }

        if tr {
            bilva::trace!("wgpu: frame {n}: submit");
        }
        self.queue.submit(Some(encoder.finish()));
        if tr {
            bilva::trace!("wgpu: frame {n}: submitted");
        }
    }

    /// Copy the finished frame back to the CPU as RGBA8 (1920 * 1080 * 4).
    /// The texture the shoreline is drawn into — for a consumer on the same
    /// device (the glass in the in-shell host) to sample directly.
    pub fn output_view(&self) -> &wgpu::TextureView {
        &self.target_view
    }

    pub fn read_pixels(&mut self) -> Vec<u8> {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("readback"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &self.target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &self.readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(WIDTH * 4),
                    rows_per_image: Some(HEIGHT),
                },
            },
            wgpu::Extent3d {
                width: WIDTH,
                height: HEIGHT,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));

        let slice = self.readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result.is_ok());
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());

        // get_mapped_range() panics if the map failed (device lost), and this
        // runs inside a window procedure, so check the callback result first.
        if rx.recv().unwrap_or(false) {
            let data = match slice.get_mapped_range() {
                Ok(view) => view.to_vec(),
                Err(_) => Vec::new(),
            };
            self.readback.unmap();
            data
        } else {
            Vec::new()
        }
    }

    /// Draw the finished frame onto a swapchain image.
    pub fn present(&mut self, view: &wgpu::TextureView, width: u32, height: u32) {
        let uniforms = BlitUniforms {
            size: [width.max(1) as f32, height.max(1) as f32],
            pad: [0.0, 0.0],
        };
        self.queue
            .write_buffer(&self.blit_uniforms, 0, bytemuck::bytes_of(&uniforms));

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("present"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("blit"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipe_blit);
            pass.set_bind_group(0, &self.bg_blit, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit(Some(encoder.finish()));
    }
}

// ------------------------------------------------------------------ helpers

fn buffer(
    device: &wgpu::Device,
    label: &str,
    size: u64,
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage,
        mapped_at_creation: false,
    })
}

fn texture(
    device: &wgpu::Device,
    label: &str,
    width: u32,
    height: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

fn uniform_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn storage_entry(
    binding: u32,
    visibility: wgpu::ShaderStages,
    read_only: bool,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn texture_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn storage_texture_entry(
    binding: u32,
    visibility: wgpu::ShaderStages,
    format: wgpu::TextureFormat,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::StorageTexture {
            access: wgpu::StorageTextureAccess::WriteOnly,
            format,
            view_dimension: wgpu::TextureViewDimension::D2,
        },
        count: None,
    }
}

fn sampler_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

fn bgl(
    device: &wgpu::Device,
    label: &str,
    entries: Vec<wgpu::BindGroupLayoutEntry>,
) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &entries,
    })
}

fn layout(device: &wgpu::Device, label: &str, bgl: &wgpu::BindGroupLayout) -> wgpu::PipelineLayout {
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(bgl)],
        immediate_size: 0,
    })
}

fn uniform_res(buffer: &wgpu::Buffer) -> wgpu::BindingResource<'_> {
    wgpu::BindingResource::Buffer(buffer.as_entire_buffer_binding())
}

fn storage_res(buffer: &wgpu::Buffer) -> wgpu::BindingResource<'_> {
    wgpu::BindingResource::Buffer(buffer.as_entire_buffer_binding())
}

fn bind_group(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    resources: Vec<wgpu::BindingResource<'_>>,
) -> wgpu::BindGroup {
    let entries: Vec<wgpu::BindGroupEntry<'_>> = resources
        .into_iter()
        .enumerate()
        .map(|(i, resource)| wgpu::BindGroupEntry {
            binding: i as u32,
            resource,
        })
        .collect();

    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &entries,
    })
}

fn module(device: &wgpu::Device, label: &str, source: String) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(Cow::Owned(source)),
    })
}

fn compute_pipeline(
    device: &wgpu::Device,
    label: &str,
    source: String,
    layout: &wgpu::PipelineLayout,
) -> wgpu::ComputePipeline {
    let module = module(device, label, source);
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        module: &module,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    })
}

fn render_pipeline(
    device: &wgpu::Device,
    label: &str,
    source: String,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let module = module(device, label, source);
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn compute_pass(
    encoder: &mut wgpu::CommandEncoder,
    label: &str,
    pipeline: &wgpu::ComputePipeline,
    bind_group: &wgpu::BindGroup,
    x: u32,
    y: u32,
) {
    let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
        label: Some(label),
        timestamp_writes: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bind_group, &[]);
    pass.dispatch_workgroups(x, y, 1);
}
