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
    /// x kit layer (unused), y glow size, z strength, w performance mode.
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
            k: [0.0, 1.0, 1.0, 0.0],
        }
    }
}

/// What a glass layer needs to draw.
pub struct GlassRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    params: wgpu::Buffer,
    backdrop: wgpu::Texture,
    target: wgpu::Texture,
    target_view: wgpu::TextureView,
    readback: wgpu::Buffer,
    width: u32,
    height: u32,
    /// `width * 4` rounded up to 256 — the row stride a texture copy needs.
    padded_bytes_per_row: u32,
}

impl GlassRenderer {
    /// A headless renderer: a `width` x `height` layer, no surface.
    pub fn new(width: u32, height: u32) -> Result<Self, String> {
        if width == 0 || height == 0 {
            return Err(format!("a glass layer cannot be {width}x{height}"));
        }
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: None,
            ..Default::default()
        }))
        .map_err(|e| format!("no adapter: {e}"))?;

        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))
            .map_err(|e| format!("request_device: {e}"))?;

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("glass.wgsl"),
            source: wgpu::ShaderSource::Wgsl(bilva::shaders::GLASS.into()),
        });

        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("glass params"),
            size: std::mem::size_of::<GlassParams>() as u64,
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

        let bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("glass bind group layout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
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
                ],
            });

        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass bind group"),
            layout: &bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&backdrop_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glass pipeline layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("glass pipeline"),
            layout: Some(&pipeline_layout),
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
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    // the shader writes premultiplied colour: items composite
                    // over each other and over the wallpaper with this blend
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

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
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let target_view = target.create_view(&wgpu::TextureViewDescriptor::default());

        // a texture copy needs the row stride to be a multiple of 256
        let padded_bytes_per_row = (width * 4 + 255) / 256 * 256;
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
            params,
            backdrop,
            target,
            target_view,
            readback,
            width,
            height,
            padded_bytes_per_row,
        })
    }

    /// Upload the backdrop — the desktop behind the glass, RGBA8,
    /// `width` x `height`.
    pub fn set_backdrop(&mut self, rgba: &[u8]) {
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

    /// Draw one glass item and read the layer back: premultiplied RGBA8.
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
        let mut cleared = false;

        for params in items {
            let rect = [
                params.a[2] - params.b[0] * 0.5,
                params.a[3] - params.b[1] * 0.5,
                params.b[0],
                params.b[1],
            ];
            // the shadow reaches a few softness lengths out; scissor there and
            // skip an item that is wholly off screen
            let Some([x, y, w, h]) =
                bilva::items::scissor_rect(rect, screen, params.e[3] * 3.0)
            else {
                continue;
            };

            // the shader fades the shadow to zero at the clip rect (u.g): keep
            // the clip rect on the scissor so the scissor never cuts it hard
            let mut p = *params;
            p.g = [x as f32, y as f32, (x + w) as f32, (y + h) as f32];
            self.queue
                .write_buffer(&self.params, 0, bytemuck::bytes_of(&p));

            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("glass pass"),
                });
            {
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
                pass.set_bind_group(0, &self.bind_group, &[]);
                pass.set_scissor_rect(x, y, w, h);
                pass.draw(0..3, 0..1);
            }
            self.queue.submit(std::iter::once(encoder.finish()));
            cleared = true;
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
