use std::path::Path;

use anyhow::Result;
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use wgpu::util::{BufferInitDescriptor, DeviceExt, TextureDataOrder};

use crate::{pmx, tex};

const SAMPLES: u32 = 4;
const MAX_BONES: usize = 512;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuVertex {
    pos: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    bones: [u32; 4],
    weights: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    light: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MatUniform {
    diffuse: [f32; 4],
    ambient: [f32; 4],
}

struct Draw {
    bind: wgpu::BindGroup,
    first: u32,
    count: u32,
    double_sided: bool,
}

struct Targets {
    size: (u32, u32),
    msaa: wgpu::TextureView,
    depth: wgpu::TextureView,
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    format: wgpu::TextureFormat,
    pipe_cull: wgpu::RenderPipeline,
    pipe_both: wgpu::RenderPipeline,
    globals: wgpu::Buffer,
    skin: wgpu::Buffer,
    globals_bind: wgpu::BindGroup,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    draws: Vec<Draw>,
    targets: Option<Targets>,
    center: Vec3,
    height: f32,
}

impl Renderer {
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        model: &pmx::Model,
        dir: &Path,
    ) -> Result<Self> {
        let shader = device.create_shader_module(wgpu::include_wgsl!("model.wgsl"));

        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                uniform_entry(1, wgpu::ShaderStages::VERTEX),
            ],
        });
        let mat_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::FRAGMENT),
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
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&globals_layout), Some(&mat_layout)],
            immediate_size: 0,
        });

        let make_pipe = |cull: Option<wgpu::Face>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<GpuVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Uint32x4, 4 => Float32x4],
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    front_face: wgpu::FrontFace::Cw,
                    cull_mode: cull,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: SAMPLES, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(format.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipe_cull = make_pipe(Some(wgpu::Face::Back));
        let pipe_both = make_pipe(None);

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let identity = vec![glam::Mat4::IDENTITY.to_cols_array_2d(); MAX_BONES];
        let skin = device.create_buffer_init(&BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&identity),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let globals_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &globals_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: skin.as_entire_binding() },
            ],
        });

        let verts: Vec<GpuVertex> = model
            .vertices
            .iter()
            .map(|v| GpuVertex {
                pos: v.pos,
                normal: v.normal,
                uv: v.uv,
                bones: v.bones.map(|b| b.clamp(0, MAX_BONES as i32 - 1) as u32),
                weights: v.weights,
            })
            .collect();
        let vertices = device.create_buffer_init(&BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&verts),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let indices = device.create_buffer_init(&BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&model.indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });

        let white = upload_texture(&device, &queue, &image::RgbaImage::from_pixel(1, 1, image::Rgba([255; 4])));
        let mut cache: Vec<Option<wgpu::TextureView>> = vec![None; model.textures.len()];

        let mut draws = Vec::new();
        let mut first = 0;
        for m in &model.materials {
            let view = if m.texture >= 0 {
                let i = m.texture as usize;
                if cache[i].is_none() {
                    cache[i] = Some(match tex::find(dir, &model.textures[i]).and_then(|p| Ok(image::open(p)?)) {
                        Ok(img) => upload_texture(&device, &queue, &img.to_rgba8()),
                        Err(e) => {
                            eprintln!("texture {}: {e}", model.textures[i]);
                            white.clone()
                        }
                    });
                }
                cache[i].clone().unwrap()
            } else {
                white.clone()
            };

            let uniform = device.create_buffer_init(&BufferInitDescriptor {
                label: None,
                contents: bytemuck::bytes_of(&MatUniform {
                    diffuse: m.diffuse,
                    ambient: [m.ambient[0], m.ambient[1], m.ambient[2], 1.0],
                }),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &mat_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
                ],
            });
            draws.push(Draw { bind, first, count: m.index_count, double_sided: m.flags & 1 != 0 });
            first += m.index_count;
        }

        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for v in &model.vertices {
            lo = lo.min(Vec3::from(v.pos));
            hi = hi.max(Vec3::from(v.pos));
        }

        Ok(Self {
            device, queue, format, pipe_cull, pipe_both, globals, skin, globals_bind,
            vertices, indices, draws, targets: None,
            center: (lo + hi) * 0.5,
            height: hi.y - lo.y,
        })
    }

    pub fn set_skin(&self, mats: &[glam::Mat4]) {
        let m: Vec<[[f32; 4]; 4]> = mats.iter().take(MAX_BONES).map(|m| m.to_cols_array_2d()).collect();
        self.queue.write_buffer(&self.skin, 0, bytemuck::cast_slice(&m));
    }

    pub fn present(&self, frame: wgpu::SurfaceTexture) {
        self.queue.present(frame);
    }

    pub fn draw(&mut self, target: &wgpu::TextureView, size: (u32, u32), clear: wgpu::Color) {
        if self.targets.as_ref().is_none_or(|t| t.size != size) {
            self.targets = Some(self.make_targets(size));
        }
        let t = self.targets.as_ref().unwrap();

        let aspect = size.0 as f32 / size.1 as f32;
        let fov = 25f32.to_radians();
        let dist = self.height * 0.62 / (fov * 0.5).tan();
        let eye = self.center + Vec3::new(0.0, 0.0, -dist);
        let look = self.center;
        let proj = glam::camera::lh::proj::directx::perspective(fov, aspect, dist * 0.1, dist * 3.0);
        let view = glam::camera::lh::view::look_at_mat4(eye, look, Vec3::Y);
        let g = Globals {
            view_proj: (proj * view).to_cols_array_2d(),
            light: [0.3, -0.5, 0.8, 0.0],
        };
        self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&g));

        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.msaa,
                    depth_slice: None,
                    resolve_target: Some(target),
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Discard },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.globals_bind, &[]);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
            for d in &self.draws {
                pass.set_pipeline(if d.double_sided { &self.pipe_both } else { &self.pipe_cull });
                pass.set_bind_group(1, &d.bind, &[]);
                pass.draw_indexed(d.first..d.first + d.count, 0, 0..1);
            }
        }
        self.queue.submit(Some(enc.finish()));
    }

    fn make_targets(&self, size: (u32, u32)) -> Targets {
        let make = |format, samples| {
            self.device
                .create_texture(&wgpu::TextureDescriptor {
                    label: None,
                    size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
                .create_view(&Default::default())
        };
        Targets { size, msaa: make(self.format, SAMPLES), depth: make(DEPTH, SAMPLES) }
    }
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

fn upload_texture(device: &wgpu::Device, queue: &wgpu::Queue, img: &image::RgbaImage) -> wgpu::TextureView {
    let (w, h) = img.dimensions();
    let mut levels = vec![img.clone()];
    while levels.last().unwrap().width() > 1 || levels.last().unwrap().height() > 1 {
        let p = levels.last().unwrap();
        let next = image::imageops::resize(
            p,
            (p.width() / 2).max(1),
            (p.height() / 2).max(1),
            image::imageops::FilterType::Triangle,
        );
        levels.push(next);
    }
    let data: Vec<u8> = levels.iter().flat_map(|l| l.as_raw().iter().copied()).collect();
    device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                mip_level_count: levels.len() as u32,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            TextureDataOrder::LayerMajor,
            &data,
        )
        .create_view(&Default::default())
}
