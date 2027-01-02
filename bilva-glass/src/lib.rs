//! Bilva's glass shell layer — the WGSL glass shader on wgpu 31.
//!
//! One pass draws one glass item into a transparent, premultiplied,
//! monitor-sized layer (`bilva::shaders::GLASS`, the port of BubuOS
//! `shader/glass.hlsl`). The parameter block is `glass.hlsl`'s `uA`..`uK`.
//!
//! ```text
//! let mut glass = GlassRenderer::new(1920, 1080)?;
//! glass.set_backdrop(&capture_rgba);        // the desktop behind the glass
//! let frame = glass.render(&params)?;       // premultiplied RGBA8, 1920x1080
//! ```
//!
//! The backdrop is sampled with mip maps for the blur; without mip levels the
//! blur falls back to the base level, which is fine for a first frame.

use bytemuck::{Pod, Zeroable};

/// The `Params` uniform of `glass.wgsl`: `uA`..`uK` of `glass.hlsl`, in the
/// same order and with the same meaning (see the shader header).
/// The liquid merge: up to 12 neighbours that flow into this item's shape
/// (`FlowSd` / `FlowOwn` from BubuOS's shader — the seam disappears because
/// every piece evaluates the same joint SDF).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct FlowParams {
    /// x = neighbour count (0 = alone), y = softness k (css px), z = this
    /// piece's place in the order, w = spare.
    pub n: [f32; 4],
    /// Neighbour: xy = centre from this piece's centre, zw = half size (css px).
    pub a: [[f32; 4]; 12],
    /// Neighbour: x = corner radius, y = opacity, z = order, w = spare.
    pub b: [[f32; 4]; 12],
}

impl Default for FlowParams {
    fn default() -> Self {
        Self {
            n: [0.0; 4],
            a: [[0.0; 4]; 12],
            b: [[0.0; 4]; 12],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct GlassParams {
    /// xy window size (px), zw glass centre in the window (px).
    pub a: [f32; 4],
    /// xy glass size (px), zw window origin in the capture texture (px).
    pub b: [f32; 4],
    /// xy capture size (px), z dpr, w time (s).
    pub c: [f32; 4],
    /// x refraction, y edge thickness, z chromatic aberration, w frosted opacity.
    pub d: [f32; 4],
    /// x grain opacity, y corner radius, z shadow opacity, w shadow softness.
    pub e: [f32; 4],
    /// rgb glass tint, w overall opacity.
    pub f: [f32; 4],
    /// clip rect (left, top, right, bottom) in window px.
    pub g: [f32; 4],
    /// xy shadow offset (px), z shadow edge-fade distance (px), w rim bend.
    pub h: [f32; 4],
    /// x shape (0 rounded rect, 1 pill, 3 speech bubble), y capture scale,
    /// z blur radius (px), w refraction (pill).
    pub i: [f32; 4],
    /// rounded rect: x press light, yz its centre, w its radius.
    /// bubble: x tail x, y tail height, z 1 down / -1 up.
    pub j: [f32; 4],
    /// x wallpaper (Spike H), y thumbnail layer + 1, z kit layer (0 off,
    /// 1 dock .. 2 menu ..), w performance mode.
    pub k: [f32; 4],
}

impl GlassParams {
    /// A rounded-rect glass item centred in a `window`-sized layer, over a
    /// backdrop the same size. The defaults are the `glass.hlsl` ones.
    pub fn rounded_rect(window: [f32; 2], centre: [f32; 2], size: [f32; 2]) -> Self {
        Self {
            a: [window[0], window[1], centre[0], centre[1]],
            b: [size[0], size[1], 0.0, 0.0],
            c: [window[0], window[1], 1.0, 0.0],
            d: [2.15, 5.0, 0.02, 0.25],
            e: [0.0, 24.0, 0.30, 18.0],
            f: [0.92, 0.96, 1.0, 1.0],
            g: [0.0, 0.0, window[0], window[1]],
            h: [0.0, 6.0, 40.0, 1.0],
            i: [0.0, 1.0, 12.0, 0.0],
            j: [0.0, 0.0, 0.0, 0.0],
            k: [0.0, 0.0, 0.0, 0.0], // no wallpaper, no thumbnail, no kit layer, no perf mode
        }
    }

    /// A rounded-rect item whose numbers come from the TOML config
    /// (`bilva::config::GlassParams`), with the geometry of `rounded_rect`.
    pub fn from_config(
        glass: &bilva::config::GlassParams,
        window: [f32; 2],
        centre: [f32; 2],
        size: [f32; 2],
    ) -> Self {
        let mut p = Self::rounded_rect(window, centre, size);
        p.d = [
            glass.refraction_strength,
            glass.edge_thickness,
            glass.chromatic_aberration,
            glass.frosted_opacity,
        ];
        p.e = [
            glass.grain_opacity,
            glass.corner_radius,
            glass.shadow_opacity,
            glass.shadow_softness,
        ];
        p.f = [glass.tint[0], glass.tint[1], glass.tint[2], glass.opacity];
        p.i[2] = glass.blur_radius;
        p
    }
}

/// Build the glass pipeline from a WGSL source. Validation errors are caught
/// by an error scope instead of panicking, so a bad hot-reload is just an Err.
fn build_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    source: &str,
    format: wgpu::TextureFormat,
) -> Result<wgpu::RenderPipeline, String> {
    let guard = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("glass.wgsl"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("glass pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                // the shader writes premultiplied colour: items composite
                // over each other and over the wallpaper with this blend
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    match pollster::block_on(guard.pop()) {
        Some(error) => Err(error.to_string()),
        None => Ok(pipeline),
    }
}

/// Encode one signed value as an IEEE half float.
pub fn f32_to_f16(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32 - 127 + 15;
    let mant = (bits & 0x007f_ffff) >> 13;
    if exp <= 0 {
        return sign; // subnormals flush to zero: SDF values never get that small
    }
    if exp >= 31 {
        return sign | 0x7c00;
    }
    sign | ((exp as u16) << 10) | (mant as u16)
}

/// `values` as an `Rgba16Float` texture: (distance, distance, 0, 1) per texel.
pub fn encode_sdf(values: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(values.len() * 8);
    for &v in values {
        let h = f32_to_f16(v);
        out.extend_from_slice(&h.to_le_bytes()); // x = distance
        out.extend_from_slice(&h.to_le_bytes()); // y = smoothed distance
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&f32_to_f16(1.0).to_le_bytes());
    }
    out
}

/// How many items one submit can carry (each in its own uniform slot).
const PARAM_SLOTS: usize = 128;

/// What a glass layer needs to draw.
pub struct GlassRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    params: wgpu::Buffer,
    /// Bytes between two GlassParams slots in `params` (the uniform offset
    /// alignment): the buffer holds PARAM_SLOTS of them so one submit can draw
    /// a whole batch, each draw binding its own slot as a dynamic offset.
    param_stride: u32,
    flow: wgpu::Buffer,
    backdrop: wgpu::Texture,
    backdrop_view: wgpu::TextureView,
    /// The text SDF texture (shape 2): x = distance, y = smoothed distance.
    sdf: wgpu::Texture,
    sdf_view: wgpu::TextureView,
    /// The atlas texture's height in px (0 until set_sdf): set_sdf_row
    /// bounds-checks against it.
    sdf_height: u32,
    /// The live wallpaper texture (Spike H): sampled instead of the backdrop
    /// when an item sets `u.k.x > 0.5`.
    wallpaper: wgpu::Texture,
    wallpaper_view: wgpu::TextureView,
    /// The size of the wallpaper texture (to reuse it when it does not change).
    wallpaper_size: (u32, u32),
    /// Overview thumbnails: an 8-layer 2D array (u.k.y = layer + 1).
    thumbs: wgpu::Texture,
    thumbs_view: wgpu::TextureView,
    target: wgpu::Texture,
    target_view: wgpu::TextureView,
    readback: wgpu::Buffer,
    width: u32,
    height: u32,
    /// `width * 4` rounded up to 256 — the row stride a texture copy needs.
    padded_bytes_per_row: u32,
    pipeline_layout: wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    /// The last good shader source and its version (hot reload, PROBLEMS §13).
    reloader: bilva::hot_reload::Reloader,
}

impl GlassRenderer {
    /// A headless renderer: a `width` x `height` layer, no surface.
    pub fn new(width: u32, height: u32) -> Result<Self, String> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: None,
            ..Default::default()
        }))
        .map_err(|e| format!("no adapter: {e}"))?;

        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))
            .map_err(|e| format!("request_device: {e}"))?;

        Self::from_device(
            device,
            queue,
            width,
            height,
            wgpu::TextureFormat::Rgba8Unorm,
        )
    }

    /// A renderer on an existing device, drawing to `format` — the format of
    /// the surface the shell presents (`Bgra8Unorm`, say).
    pub fn from_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
    ) -> Result<Self, String> {
        if width == 0 || height == 0 {
            return Err(format!("a glass layer cannot be {width}x{height}"));
        }
        // one uniform slot per item in a batch, each at a dynamic offset
        let align = device
            .limits()
            .min_uniform_buffer_offset_alignment
            .max(1) as usize;
        let slot = std::mem::size_of::<GlassParams>();
        let param_stride = ((slot + align - 1) / align * align) as u32;
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("glass params"),
            size: (param_stride as usize * PARAM_SLOTS) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let flow = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("glass flow"),
            size: std::mem::size_of::<FlowParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // the backdrop, one mip level
        let backdrop = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("backdrop"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let backdrop_view = backdrop.create_view(&wgpu::TextureViewDescriptor::default());

        // the text SDF texture, 1x1 zero until set_sdf is called
        let sdf = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("text sdf"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let sdf_view = sdf.create_view(&wgpu::TextureViewDescriptor::default());

        // thumbnails: 16 layers of 512x288 — 0..=7 one per tile (the overview,
        // the app switcher, the tray card), 8 the menu bar's app icon,
        // 9..=14 the dock's app icons and 15 the screenshot thumbnail
        let thumbs = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("thumbs"),
            size: wgpu::Extent3d {
                width: 512,
                height: 288,
                depth_or_array_layers: 16,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        // a 2D array view: every other field is the default (swizzle included)
        let thumbs_view = thumbs.create_view(&wgpu::TextureViewDescriptor {
            label: Some("thumbs view"),
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });

        // the wallpaper texture, 1x1 until set_wallpaper is called (Spike H)
        let wallpaper = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("wallpaper"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let wallpaper_view = wallpaper.create_view(&wgpu::TextureViewDescriptor::default());

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("glass sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glass bind group layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: wgpu::BufferSize::new(
                            std::mem::size_of::<GlassParams>() as u64,
                        ),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass bind group"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &params,
                        offset: 0,
                        size: wgpu::BufferSize::new(std::mem::size_of::<GlassParams>() as u64),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&backdrop_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&sdf_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&wallpaper_view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: flow.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(&thumbs_view),
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glass pipeline layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let pipeline = build_pipeline(&device, &pipeline_layout, bilva::shaders::GLASS, format)
            .map_err(|e| format!("glass shader: {e}"))?;

        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glass layer"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let target_view = target.create_view(&wgpu::TextureViewDescriptor::default());

        // a texture copy needs the row stride to be a multiple of 256
        let padded_bytes_per_row = (width * 4).div_ceil(256) * 256;
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("glass readback"),
            size: (padded_bytes_per_row * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        Ok(Self {
            device,
            queue,
            pipeline,
            bind_group,
            bind_group_layout,
            sampler,
            params,
            param_stride,
            flow,
            backdrop,
            backdrop_view,
            sdf,
            sdf_view,
            sdf_height: 0,
            wallpaper,
            wallpaper_view,
            wallpaper_size: (1, 1),
            thumbs,
            thumbs_view,
            target,
            target_view,
            readback,
            width,
            height,
            padded_bytes_per_row,
            pipeline_layout,
            format,
            reloader: bilva::hot_reload::Reloader::new(bilva::shaders::GLASS),
        })
    }

    /// Hot reload (PROBLEMS.md §13): a new WGSL source replaces the pipeline
    /// only if it validates; on an error the last good pipeline keeps running.
    /// Returns the shader version after the call.
    pub fn reload(&mut self, source: &str) -> Result<u32, String> {
        if source == self.reloader.source() {
            return Ok(self.reloader.version());
        }
        let pipeline = build_pipeline(&self.device, &self.pipeline_layout, source, self.format)?;
        let version = self
            .reloader
            .on_change(source, |_| Ok(()))
            .map_err(|e| e.0)?;
        self.pipeline = pipeline;
        Ok(version)
    }

    /// Hot reload from a file: read it and [`GlassRenderer::reload`].
    pub fn reload_file(&mut self, path: &std::path::Path) -> Result<u32, String> {
        let source =
            std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        self.reload(&source)
    }

    /// The version of the shader that is running (1 = the built-in one).
    pub fn shader_version(&self) -> u32 {
        self.reloader.version()
    }

    /// Upload the backdrop — the desktop behind the glass, RGBA8,
    /// `width` x `height`.
    /// Upload only a sub-rectangle of the backdrop (the cached-acrylic dirty
    /// patch): `rgba` is `w × h` RGBA pixels for the rect at (x, y).
    pub fn update_backdrop_region(&mut self, x: u32, y: u32, w: u32, h: u32, rgba: &[u8]) {
        bilva::trace!("glass: update_backdrop_region {x},{y} {w}x{h}");
        if w == 0 || h == 0 || x + w > self.width || y + h > self.height {
            return;
        }
        if rgba.len() < (w * h * 4) as usize {
            return;
        }
        let row = w * 4;
        let padded = row.div_ceil(256) * 256;
        let mut buf = vec![0u8; (padded * h) as usize];
        for row_i in 0..h as usize {
            let src = row_i * row as usize;
            let dst = row_i * padded as usize;
            buf[dst..dst + row as usize].copy_from_slice(&rgba[src..src + row as usize]);
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.backdrop,
                mip_level: 0,
                origin: wgpu::Origin3d { x, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            &buf,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
    }

    pub fn set_backdrop(&mut self, rgba: &[u8]) {
        bilva::trace!("glass: set_backdrop {} bytes", rgba.len());
        assert_eq!(rgba.len(), (self.width * self.height * 4) as usize);
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.backdrop,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(self.width * 4),
                rows_per_image: Some(self.height),
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Upload the live wallpaper (Spike H): `width` x `height` RGBA8. Items
    /// with `u.k.x > 0.5` refract this texture instead of the captured
    /// desktop — no capture involved.
    pub fn set_wallpaper(&mut self, rgba: &[u8], width: u32, height: u32) {
        assert_eq!(rgba.len(), (width * height * 4) as usize);
        assert!(width > 0 && height > 0);
        // same size: reuse the texture and just write into it
        if self.wallpaper_size == (width, height) {
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.wallpaper,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: Some(height),
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
            return;
        }
        self.wallpaper_size = (width, height);
        self.wallpaper = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("wallpaper"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        self.wallpaper_view = self
            .wallpaper
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.wallpaper,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass bind group"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.params,
                        offset: 0,
                        size: wgpu::BufferSize::new(std::mem::size_of::<GlassParams>() as u64),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.backdrop_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&self.sdf_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&self.wallpaper_view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: self.flow.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(&self.thumbs_view),
                },
            ],
        });
    }

    /// Sample a texture the caller owns as the wallpaper (binding 4) instead
    /// of the glass's own copy: the in-shell wallpaper host renders into the
    /// same device, so the glass reads that texture directly and the 8 MB
    /// readback + upload every frame goes away. `set_wallpaper` still works
    /// and switches back to the glass's own texture.
    pub fn set_wallpaper_view(&mut self, view: &wgpu::TextureView) {
        self.wallpaper_view = view.clone();
        self.wallpaper_size = (0, 0); // the glass's own texture is not in use
        self.bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass bind group"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.params,
                        offset: 0,
                        size: wgpu::BufferSize::new(std::mem::size_of::<GlassParams>() as u64),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.backdrop_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&self.sdf_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&self.wallpaper_view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: self.flow.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(&self.thumbs_view),
                },
            ],
        });
    }

    /// Upload the text SDF texture (shape 2, `u.i.x = 2`): `width` x `height`
    /// values, signed distance in units of `SDF_RANGE` (512 px) — negative
    /// inside the glyph. Stored as `Rgba16Float`, x = distance, y = smoothed
    /// distance (the shader reads both from the same value here).
    /// Upload one overview thumbnail (layer 0..8, 512x288, RGBA). An item
    /// with `u.k.y = layer + 1` shows it instead of the backdrop.
    pub fn set_thumbnail(&mut self, layer: u32, w: u32, h: u32, rgba: &[u8]) {
        bilva::trace!("glass: set_thumbnail layer {layer} {w}x{h}");
        if layer >= 16 || w == 0 || h == 0 || w > 512 || h > 288 {
            return;
        }
        if rgba.len() < (w * h * 4) as usize {
            return;
        }
        let row = w * 4;
        let padded = row.div_ceil(256) * 256;
        let mut buf = vec![0u8; (padded * h) as usize];
        for y in 0..h as usize {
            let src = y * row as usize;
            let dst = y * padded as usize;
            buf[dst..dst + row as usize].copy_from_slice(&rgba[src..src + row as usize]);
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.thumbs,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: layer,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &buf,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(h),
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Upload the liquid-merge neighbours: up to 12 shapes that flow into this
    /// item's shape (`FlowSd` / `FlowOwn`). `n[0] = 0` turns the merge off.
    pub fn set_flow(&mut self, flow: &FlowParams) {
        self.queue
            .write_buffer(&self.flow, 0, bytemuck::bytes_of(flow));
    }

    pub fn set_sdf(&mut self, values: &[f32], width: u32, height: u32) {
        bilva::trace!("glass: set_sdf {width}x{height}");
        assert_eq!(values.len(), (width * height) as usize);
        assert!(width > 0 && height > 0);
        self.sdf_height = height;
        let rgba = encode_sdf(values);
        self.sdf = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("text sdf"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        self.sdf_view = self
            .sdf
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.sdf,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 8),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        // the bind group holds the old view: rebuild it
        self.bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass bind group"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &self.params,
                        offset: 0,
                        size: wgpu::BufferSize::new(std::mem::size_of::<GlassParams>() as u64),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&self.backdrop_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&self.sdf_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&self.wallpaper_view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: self.flow.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(&self.thumbs_view),
                },
            ],
        });
        bilva::trace!("glass: set_sdf done");
    }

    /// Replace one row of the text atlas (a `width` x `height` slice at
    /// `row`) inside the existing texture: the clock tick used to rebuild and
    /// re-upload the whole atlas (20 MB) every minute.
    pub fn set_sdf_row(&mut self, row: usize, values: &[f32], width: u32, height: u32) {
        if width == 0 || height == 0 || values.len() != (width * height) as usize {
            return;
        }
        let y = (row as u32).saturating_mul(height);
        if y + height > self.sdf_height || width > 512 {
            return;
        }
        let rgba = encode_sdf(values);
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.sdf,
                mip_level: 0,
                origin: wgpu::Origin3d { x: 0, y, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            &rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 8),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Draw one glass item straight into `view` — the shell's swap-chain
    /// image — clearing it first when `clear` is true. No readback.
    pub fn draw_to(&mut self, view: &wgpu::TextureView, params: &GlassParams, clear: bool) {
        self.queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(params));
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("glass draw"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("glass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: if clear {
                            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                        } else {
                            wgpu::LoadOp::Load
                        },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[0]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit(std::iter::once(encoder.finish()));
    }

    /// Draw a list of glass items back to front into `view` — the shell's
    /// swap-chain image — clearing first when `clear` is true. Each item is
    /// scissored to its box plus the shadow, like `render_items`.
    pub fn draw_items_to(&mut self, view: &wgpu::TextureView, items: &[GlassParams], clear: bool) {
        self.draw_items_flow_to(view, items, None, clear);
    }

    /// The same, with one `FlowParams` per item (the liquid merge): the flow
    /// is written just before that item's draw, so each piece sees its own
    /// neighbours and every piece evaluates the same joint SDF.
    pub fn draw_items_flow_to(
        &mut self,
        view: &wgpu::TextureView,
        items: &[GlassParams],
        flows: Option<&[FlowParams]>,
        clear: bool,
    ) {
        let screen = [self.width, self.height];
        let mut cleared = !clear;
        if flows.is_none() {
            // no merge: a zero flow (n.x = 0) once
            self.set_flow(&FlowParams::default());
        }

        for (index, params) in items.iter().enumerate() {
            let rect = [
                params.a[2] - params.b[0] * 0.5,
                params.a[3] - params.b[1] * 0.5,
                params.b[0],
                params.b[1],
            ];
            let Some([x, y, w, h]) = bilva::items::scissor_rect(rect, screen, params.e[3] * 3.0)
            else {
                continue;
            };
            let mut p = *params;
            p.g = [x as f32, y as f32, (x + w) as f32, (y + h) as f32];
            self.queue
                .write_buffer(&self.params, 0, bytemuck::bytes_of(&p));
            if let Some(list) = flows {
                if let Some(f) = list.get(index) {
                    self.queue
                        .write_buffer(&self.flow, 0, bytemuck::bytes_of(f));
                }
            }

            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("glass draw"),
                });
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("glass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: if cleared {
                                wgpu::LoadOp::Load
                            } else {
                                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                            },
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &self.bind_group, &[0]);
                pass.set_scissor_rect(x, y, w, h);
                pass.draw(0..3, 0..1);
            }
            self.queue.submit(std::iter::once(encoder.finish()));
            cleared = true;
        }

        if !cleared {
            // nothing drew: clear anyway so a stale frame never comes back
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("glass clear"),
                });
            {
                let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("glass clear"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
            }
            self.queue.submit(std::iter::once(encoder.finish()));
        }
    }

    /// Draw one glass item and read the layer back, in the renderer's own
    /// format (RGBA8 for `new`, the surface format for `from_device`).
    pub fn render(&mut self, params: &GlassParams) -> Vec<u8> {
        self.render_items(&[*params])
    }

    /// Draw a list of glass items back to front and read the layer back.
    ///
    /// Each item is drawn with its own parameter block and scissored to its
    /// bounding box plus the shadow (`bilva::items::scissor_rect`); the first
    /// pass clears the layer, the rest load it, and the pipeline's
    /// premultiplied blend does the "over".
    pub fn render_items(&mut self, items: &[GlassParams]) -> Vec<u8> {
        let screen = [self.width, self.height];
        let stride = self.param_stride;
        let mut cleared = false;

        // the items that are on screen, with the clip rect the shader needs
        let mut batch: Vec<([u32; 4], GlassParams)> = Vec::with_capacity(items.len());
        for params in items {
            let rect = [
                params.a[2] - params.b[0] * 0.5,
                params.a[3] - params.b[1] * 0.5,
                params.b[0],
                params.b[1],
            ];
            // the shadow reaches a few softness lengths out; scissor there and
            // skip an item that is wholly off screen
            let Some([x, y, w, h]) = bilva::items::scissor_rect(rect, screen, params.e[3] * 3.0)
            else {
                continue;
            };
            // the shader fades the shadow to zero at the clip rect (u.g): keep
            // the clip rect on the scissor so the scissor never cuts it hard
            let mut p = *params;
            p.g = [x as f32, y as f32, (x + w) as f32, (y + h) as f32];
            batch.push(([x, y, w, h], p));
        }

        // one encoder and one submit per PARAM_SLOTS items (a whole editor
        // frame is one submit), each draw binding its own uniform slot
        for chunk in batch.chunks(PARAM_SLOTS) {
            for (slot, (_, p)) in chunk.iter().enumerate() {
                self.queue.write_buffer(
                    &self.params,
                    slot as u64 * stride as u64,
                    bytemuck::bytes_of(p),
                );
            }
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("glass pass"),
                });
            for (slot, (sc, _)) in chunk.iter().enumerate() {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("glass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.target_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: if cleared {
                                wgpu::LoadOp::Load
                            } else {
                                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
                            },
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &self.bind_group, &[slot as u32 * stride]);
                pass.set_scissor_rect(sc[0], sc[1], sc[2], sc[3]);
                pass.draw(0..3, 0..1);
                cleared = true;
            }
            self.queue.submit(std::iter::once(encoder.finish()));
        }

        if !cleared {
            // nothing drew: clear anyway, so a stale frame never comes back
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("glass clear"),
                });
            {
                let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("glass clear"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.target_view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
            }
            self.queue.submit(std::iter::once(encoder.finish()));
        }

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("glass readback"),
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
                    bytes_per_row: Some(self.padded_bytes_per_row),
                    rows_per_image: Some(self.height),
                },
            },
            wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(std::iter::once(encoder.finish()));

        let slice = self.readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result.is_ok());
        });
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());

        if rx.recv().unwrap_or(false) {
            match slice.get_mapped_range() {
                Ok(view) => {
                    // drop the padding at the end of every row
                    let row = (self.width * 4) as usize;
                    let stride = self.padded_bytes_per_row as usize;
                    let mut data = Vec::with_capacity(row * self.height as usize);
                    for y in 0..self.height as usize {
                        let start = y * stride;
                        data.extend_from_slice(&view[start..start + row]);
                    }
                    // the view borrows the mapping: it must be dropped before
                    // the buffer can be unmapped
                    drop(view);
                    self.readback.unmap();
                    data
                }
                Err(e) => {
                    eprintln!("[glass] get_mapped_range: {e}");
                    Vec::new()
                }
            }
        } else {
            Vec::new()
        }
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn the_flow_params_match_the_shader_uniform() {
        // n (vec4) + 12 * vec4 + 12 * vec4 = 16 + 192 + 192 = 400 bytes.
        // Rust aligns an [f32; 4] to 4, but every member is 16 bytes, so each
        // still lands on a 16-byte offset from the buffer start — the
        // alignment WGSL wants for a uniform vec4.
        assert_eq!(std::mem::size_of::<FlowParams>(), 400);
        assert_eq!(std::mem::align_of::<FlowParams>(), 4);
        assert_eq!(std::mem::offset_of!(FlowParams, n), 0);
        assert_eq!(std::mem::offset_of!(FlowParams, a), 16);
        assert_eq!(std::mem::offset_of!(FlowParams, b), 16 + 12 * 16);
        assert_eq!(std::mem::size_of::<GlassParams>(), 11 * 16); // a..k
    }

    #[test]
    fn a_default_flow_has_no_neighbours() {
        let f = FlowParams::default();
        assert_eq!(f.n[0], 0.0);
    }
}
