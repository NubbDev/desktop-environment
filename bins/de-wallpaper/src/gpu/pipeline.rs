use std::collections::HashMap;

use de_ipc::{TransitionKind, WallpaperFilter};
use iced::wgpu;

const SHADER_WGSL: &str = r#"
struct Uniforms {
    brightness: f32,
    contrast: f32,
    saturation: f32,
    dim: f32,
    progress: f32,
    kind: u32,
    aspect: f32,
    _pad: f32,
};

struct VertexOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VertexOut {
    var out: VertexOut;
    let x = f32((idx << 1u) & 2u);
    let y = f32(idx & 2u);
    out.pos = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    out.uv = vec2<f32>(x, y);
    return out;
}

@group(0) @binding(0) var curr_tex: texture_2d<f32>;
@group(0) @binding(1) var prev_tex: texture_2d<f32>;
@group(0) @binding(2) var wp_sampler: sampler;
@group(0) @binding(3) var<uniform> u: Uniforms;

fn apply_filter(rgb: vec3<f32>) -> vec3<f32> {
    var c = rgb * u.brightness;
    c = (c - vec3<f32>(0.5)) * u.contrast + vec3<f32>(0.5);
    let luma = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    c = mix(vec3<f32>(luma), c, u.saturation);
    c = c * (1.0 - clamp(u.dim, 0.0, 1.0));
    return clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    let t = clamp(u.progress, 0.0, 1.0);
    let smooth_t = t * t * (3.0 - 2.0 * t);

    var color: vec3<f32>;
    if (u.kind == 0u || t >= 0.999) {
        color = textureSample(curr_tex, wp_sampler, in.uv).rgb;
    } else if (u.kind == 1u) {
        // Fade
        let a = textureSample(prev_tex, wp_sampler, in.uv).rgb;
        let b = textureSample(curr_tex, wp_sampler, in.uv).rgb;
        color = mix(a, b, smooth_t);
    } else if (u.kind == 2u) {
        // SlideLeft (new enters from right)
        let split = 1.0 - smooth_t;
        if (in.uv.x >= split) {
            color = textureSample(curr_tex, wp_sampler, vec2<f32>(in.uv.x - split, in.uv.y)).rgb;
        } else {
            color = textureSample(prev_tex, wp_sampler, vec2<f32>(in.uv.x + smooth_t, in.uv.y)).rgb;
        }
    } else if (u.kind == 3u) {
        // SlideRight (new enters from left)
        let split = smooth_t;
        if (in.uv.x <= split) {
            color = textureSample(curr_tex, wp_sampler, vec2<f32>(in.uv.x + (1.0 - split), in.uv.y)).rgb;
        } else {
            color = textureSample(prev_tex, wp_sampler, vec2<f32>(in.uv.x - split, in.uv.y)).rgb;
        }
    } else if (u.kind == 4u) {
        // SlideUp (new enters from bottom)
        let split = 1.0 - smooth_t;
        if (in.uv.y >= split) {
            color = textureSample(curr_tex, wp_sampler, vec2<f32>(in.uv.x, in.uv.y - split)).rgb;
        } else {
            color = textureSample(prev_tex, wp_sampler, vec2<f32>(in.uv.x, in.uv.y + smooth_t)).rgb;
        }
    } else if (u.kind == 5u) {
        // SlideDown (new enters from top)
        let split = smooth_t;
        if (in.uv.y <= split) {
            color = textureSample(curr_tex, wp_sampler, vec2<f32>(in.uv.x, in.uv.y + (1.0 - split))).rgb;
        } else {
            color = textureSample(prev_tex, wp_sampler, vec2<f32>(in.uv.x, in.uv.y - split)).rgb;
        }
    } else if (u.kind == 6u) {
        // WipeLeft
        let a = textureSample(prev_tex, wp_sampler, in.uv).rgb;
        let b = textureSample(curr_tex, wp_sampler, in.uv).rgb;
        let m = smoothstep(1.0 - smooth_t - 0.04, 1.0 - smooth_t + 0.04, in.uv.x);
        color = mix(a, b, m);
    } else if (u.kind == 7u) {
        // WipeRight
        let a = textureSample(prev_tex, wp_sampler, in.uv).rgb;
        let b = textureSample(curr_tex, wp_sampler, in.uv).rgb;
        let m = 1.0 - smoothstep(smooth_t - 0.04, smooth_t + 0.04, in.uv.x);
        color = mix(a, b, m);
    } else if (u.kind == 8u) {
        // WipeUp
        let a = textureSample(prev_tex, wp_sampler, in.uv).rgb;
        let b = textureSample(curr_tex, wp_sampler, in.uv).rgb;
        let m = smoothstep(1.0 - smooth_t - 0.04, 1.0 - smooth_t + 0.04, in.uv.y);
        color = mix(a, b, m);
    } else if (u.kind == 9u) {
        // WipeDown
        let a = textureSample(prev_tex, wp_sampler, in.uv).rgb;
        let b = textureSample(curr_tex, wp_sampler, in.uv).rgb;
        let m = 1.0 - smoothstep(smooth_t - 0.04, smooth_t + 0.04, in.uv.y);
        color = mix(a, b, m);
    } else if (u.kind == 10u) {
        // ZoomIn
        let scale = mix(0.86, 1.0, smooth_t);
        let uv_b = (in.uv - vec2<f32>(0.5)) / scale + vec2<f32>(0.5);
        let a = textureSample(prev_tex, wp_sampler, in.uv).rgb;
        let b = textureSample(curr_tex, wp_sampler, clamp(uv_b, vec2<f32>(0.0), vec2<f32>(1.0))).rgb;
        color = mix(a, b, smooth_t);
    } else if (u.kind == 11u) {
        // ZoomOut
        let scale = mix(1.16, 1.0, smooth_t);
        let uv_b = (in.uv - vec2<f32>(0.5)) / scale + vec2<f32>(0.5);
        let a = textureSample(prev_tex, wp_sampler, in.uv).rgb;
        let b = textureSample(curr_tex, wp_sampler, clamp(uv_b, vec2<f32>(0.0), vec2<f32>(1.0))).rgb;
        color = mix(a, b, smooth_t);
    } else {
        // CircleReveal (12)
        let a = textureSample(prev_tex, wp_sampler, in.uv).rgb;
        let b = textureSample(curr_tex, wp_sampler, in.uv).rgb;
        let d = in.uv - vec2<f32>(0.5);
        let dist = length(vec2<f32>(d.x * u.aspect, d.y));
        let max_r = length(vec2<f32>(0.5 * u.aspect, 0.5)) + 0.05;
        let r = smooth_t * max_r;
        let m = 1.0 - smoothstep(r - 0.04, r + 0.04, dist);
        color = mix(a, b, m);
    }

    return vec4<f32>(apply_filter(color), 1.0);
}
"#;

pub(super) struct MonitorTexture {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) uploaded_seq: u64,
    pub(super) uploaded_prev_seq: u64,
    pub(super) curr_tex: wgpu::Texture,
    pub(super) prev_tex: wgpu::Texture,
    pub(super) uniform_buf: wgpu::Buffer,
    pub(super) bind_group: wgpu::BindGroup,
}

/// Persistent GPU pipeline holding dedicated `(curr_tex, prev_tex)` + filter/transition
/// uniform buffers per monitor. Matches the swapchain's sRGB-ness so colors never dim.
pub(crate) struct WallpaperPipeline {
    pub(super) render_pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    texture_format: wgpu::TextureFormat,
    pub(super) textures: HashMap<String, MonitorTexture>,
}

impl WallpaperPipeline {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare_monitor(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        monitor: &str,
        seq: u64,
        width: u32,
        height: u32,
        pixels: &[u8],
        prev: Option<(u64, u32, u32, &[u8])>,
        filter: WallpaperFilter,
        transition_kind: TransitionKind,
        progress: f32,
    ) {
        if width == 0 || height == 0 || pixels.len() < (width as usize) * (height as usize) * 4 {
            return;
        }

        let needs_alloc = self
            .textures
            .get(monitor)
            .is_none_or(|t| t.width != width || t.height != height);

        if needs_alloc {
            let curr_tex = create_rgba_texture(device, self.texture_format, width, height, "wp-curr");
            let prev_tex = create_rgba_texture(device, self.texture_format, width, height, "wp-prev");
            let curr_view = curr_tex.create_view(&wgpu::TextureViewDescriptor::default());
            let prev_view = prev_tex.create_view(&wgpu::TextureViewDescriptor::default());

            let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("de-wallpaper-uniforms"),
                size: 32,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });

            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("de-wallpaper-bind-group"),
                layout: &self.bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&curr_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&prev_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: uniform_buf.as_entire_binding(),
                    },
                ],
            });

            self.textures.insert(
                monitor.to_string(),
                MonitorTexture {
                    width,
                    height,
                    uploaded_seq: 0,
                    uploaded_prev_seq: 0,
                    curr_tex,
                    prev_tex,
                    uniform_buf,
                    bind_group,
                },
            );
        }

        let Some(entry) = self.textures.get_mut(monitor) else {
            return;
        };

        if entry.uploaded_seq != seq {
            write_rgba(queue, &entry.curr_tex, width, height, pixels);
            entry.uploaded_seq = seq;
        }

        if let Some((prev_seq, pw, ph, prev_pixels)) = prev
            && entry.uploaded_prev_seq != prev_seq
            && pw == width
            && ph == height
            && prev_pixels.len() >= (width as usize) * (height as usize) * 4
        {
            write_rgba(queue, &entry.prev_tex, width, height, prev_pixels);
            entry.uploaded_prev_seq = prev_seq;
        }

        let aspect = (width as f32) / (height.max(1) as f32);
        let uniforms = pack_uniforms(filter, transition_kind, progress, aspect);
        queue.write_buffer(&entry.uniform_buf, 0, &uniforms);
    }
}

fn create_rgba_texture(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    width: u32,
    height: u32,
    label: &str,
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
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn write_rgba(queue: &wgpu::Queue, texture: &wgpu::Texture, width: u32, height: u32, pixels: &[u8]) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        pixels,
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
}

fn pack_uniforms(
    filter: WallpaperFilter,
    kind: TransitionKind,
    progress: f32,
    aspect: f32,
) -> [u8; 32] {
    let kind_u32: u32 = match kind {
        TransitionKind::None => 0,
        TransitionKind::Fade => 1,
        TransitionKind::SlideLeft => 2,
        TransitionKind::SlideRight => 3,
        TransitionKind::SlideUp => 4,
        TransitionKind::SlideDown => 5,
        TransitionKind::WipeLeft => 6,
        TransitionKind::WipeRight => 7,
        TransitionKind::WipeUp => 8,
        TransitionKind::WipeDown => 9,
        TransitionKind::ZoomIn => 10,
        TransitionKind::ZoomOut => 11,
        TransitionKind::CircleReveal => 12,
    };

    let mut out = [0u8; 32];
    out[0..4].copy_from_slice(&filter.brightness.to_ne_bytes());
    out[4..8].copy_from_slice(&filter.contrast.to_ne_bytes());
    out[8..12].copy_from_slice(&filter.saturation.to_ne_bytes());
    out[12..16].copy_from_slice(&filter.dim.to_ne_bytes());
    out[16..20].copy_from_slice(&progress.clamp(0.0, 1.0).to_ne_bytes());
    out[20..24].copy_from_slice(&kind_u32.to_ne_bytes());
    out[24..28].copy_from_slice(&aspect.to_ne_bytes());
    out
}

impl iced::widget::shader::Pipeline for WallpaperPipeline {
    fn new(
        device: &wgpu::Device,
        _queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("de-wallpaper-shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER_WGSL.into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("de-wallpaper-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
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
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("de-wallpaper-pipeline-layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let render_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("de-wallpaper-render-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: wgpu::PipelineCompilationOptions::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("de-wallpaper-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        // Match the swapchain's sRGB encoding so sampling never double-darkens the image.
        let texture_format = if format.is_srgb() {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };

        Self {
            render_pipeline,
            bind_group_layout,
            sampler,
            texture_format,
            textures: HashMap::new(),
        }
    }

    fn trim(&mut self) {
        // Keep persistent per-monitor textures alive across multi-window frames.
    }
}
