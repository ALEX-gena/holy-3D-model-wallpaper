use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::Result;
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use wgpu::util::{BufferInitDescriptor, DeviceExt, TextureDataOrder};

use crate::toon::{self, Toon};
use crate::pmx;
use crate::tex::{self, Kind, Mips};

const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuVertex {
    pos: [f32; 3],
    normal: [f32; 3],
    uv: [f32; 2],
    uv2: [f32; 2],
    bones: [u32; 4],
    weights: [f32; 4],
    tangent: [f32; 3],
    bitangent: [f32; 3],
    edge: f32,
    // alpha of blush, sweat and tear cards, set from their morph weight
    fade: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Globals {
    view_proj: [[f32; 4]; 4],
    light: [f32; 4],
    eye: [f32; 4],
    // width, height, outline width in pixels per unit of edge size
    viewport: [f32; 4],
    wind: [f32; 4],
    slash: [f32; 4],
    // glossiness, rim strength, rim width, rim softness
    tune: [f32; 4],
    // face rim scale, hair highlight strength, hair highlight slide, outline from ramp
    look: [f32; 4],
    // saturation, darkening toward the feet, black lift, floor height
    grade: [f32; 4],
    // bangs shadow strength and offset along the light in model units, thin rim width in pixels and strength
    misc: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MatUniform {
    diffuse: [f32; 4],
    ambient: [f32; 4],
    // has normal map, has rmo map, kind, is face
    params: [f32; 4],
    // outline color and size
    edge: [f32; 4],
}

// how a material is shaded, picked from its name
fn kind(name: &str) -> f32 {
    let n = name.to_lowercase();
    if n.starts_with("face") || n.contains("skin") {
        1.0
    } else if n.starts_with("hair") {
        2.0
    } else if n.contains("brow") {
        4.0
    } else if ["eye", "lash", "emotion", "teeth", "tongue"].iter().any(|k| n.contains(k)) {
        3.0
    } else {
        0.0
    }
}

// face normals pulled toward a sphere around the face, which keeps shadows on it clean.
// A face shadow map shipped with a model could replace this later.
fn round_faces(model: &pmx::Model, amount: f32) -> Vec<[f32; 3]> {
    let mut normals: Vec<[f32; 3]> = model.vertices.iter().map(|v| v.normal).collect();
    if amount <= 0.0 {
        return normals;
    }
    let mut face = Vec::new();
    let mut at = 0usize;
    for m in &model.materials {
        let n = m.index_count as usize;
        if m.name.to_lowercase().starts_with("face") {
            face.extend(model.indices[at..at + n].iter().map(|&i| i as usize));
        }
        at += n;
    }
    face.sort_unstable();
    face.dedup();
    if face.is_empty() {
        return normals;
    }
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for &i in &face {
        lo = lo.min(Vec3::from(model.vertices[i].pos));
        hi = hi.max(Vec3::from(model.vertices[i].pos));
    }
    let center = (lo + hi) * 0.5;
    for &i in &face {
        let v = &model.vertices[i];
        let sphere = (Vec3::from(v.pos) - center).normalize_or_zero();
        normals[i] = (Vec3::from(v.normal) + (sphere - Vec3::from(v.normal)) * amount).normalize_or_zero().into();
    }
    normals
}

fn tangents(model: &pmx::Model, normals: &[[f32; 3]]) -> Vec<([f32; 3], [f32; 3])> {
    let n = model.vertices.len();
    let mut t = vec![Vec3::ZERO; n];
    let mut b = vec![Vec3::ZERO; n];
    for tri in model.indices.chunks_exact(3) {
        let [i0, i1, i2] = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        let (v0, v1, v2) = (&model.vertices[i0], &model.vertices[i1], &model.vertices[i2]);
        let (p0, p1, p2) = (Vec3::from(v0.pos), Vec3::from(v1.pos), Vec3::from(v2.pos));
        let (e1, e2) = (p1 - p0, p2 - p0);
        let (du1, dv1) = (v1.uv[0] - v0.uv[0], v1.uv[1] - v0.uv[1]);
        let (du2, dv2) = (v2.uv[0] - v0.uv[0], v2.uv[1] - v0.uv[1]);
        let det = du1 * dv2 - du2 * dv1;
        if det.abs() < 1e-12 {
            continue;
        }
        let r = 1.0 / det;
        let tan = (e1 * dv2 - e2 * dv1) * r;
        // PMX v runs downward, normal maps are authored with v up
        let bit = -(e2 * du1 - e1 * du2) * r;
        for i in [i0, i1, i2] {
            t[i] += tan;
            b[i] += bit;
        }
    }
    (0..n)
        .map(|i| {
            let nrm = Vec3::from(normals[i]);
            let tan = (t[i] - nrm * nrm.dot(t[i])).normalize_or_zero();
            let bit = (b[i] - nrm * nrm.dot(b[i]) - tan * tan.dot(b[i])).normalize_or_zero();
            (tan.into(), bit.into())
        })
        .collect()
}

struct Draw {
    bind: wgpu::BindGroup,
    first: u32,
    count: u32,
    double_sided: bool,
    edge: bool,
    hair: bool,
    face: bool,
    brow: bool,
    // blush, sweat and tears, painted with soft alpha
    emote: bool,
    // has see-through texels, so it needs the alpha test
    cut: bool,
}

// brow morphs; while one is on, brows show more clearly through the bangs
const BROW_MORPHS: [&str; 4] = ["怒り", "困る", "上", "下"];

struct Targets {
    size: (u32, u32),
    msaa: Option<wgpu::TextureView>,
    depth: wgpu::TextureView,
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    format: wgpu::TextureFormat,
    // indexed by stencil marking (hair or face), double sided and alpha tested, one bit each
    pipes: Vec<wgpu::RenderPipeline>,
    pipe_brow: wgpu::RenderPipeline,
    pipe_fringe: wgpu::RenderPipeline,
    pipe_emote: wgpu::RenderPipeline,
    // solid, alpha tested
    pipe_edge: [wgpu::RenderPipeline; 2],
    pipe_wind: wgpu::RenderPipeline,
    pipe_slash: wgpu::RenderPipeline,
    globals: wgpu::Buffer,
    skin: wgpu::Buffer,
    globals_bind: wgpu::BindGroup,
    toon: Toon,
    vertices: wgpu::Buffer,
    base: Vec<GpuVertex>,
    morphs: Vec<Vec<(u32, [f32; 3])>>,
    weights: Vec<f32>,
    // vertices of the blush, sweat and tear cards, and their pending alpha in set_morphs
    emote: Vec<bool>,
    fade: Vec<f32>,
    // the move of the strongest morph on each card vertex
    card: Vec<[f32; 3]>,
    brow_morphs: Vec<usize>,
    // strongest brow morph weight right now
    brow: f32,
    moved: Vec<u32>,
    // per vertex morph offset, kept zero outside set_morphs
    acc: Vec<[f32; 3]>,
    indices: wgpu::Buffer,
    draws: Vec<Draw>,
    targets: Option<Targets>,
    samples: u32,
    center: Vec3,
    bounds: (Vec3, Vec3),
    height: f32,
    pub view: View,
    pub cam: Cam,
    // strength 0..1, phase in radians, direction
    pub wind: [f32; 3],
    // angle, progress, intensity of the diagonal speed lines
    pub slash: [f32; 3],
    pub shine: f32,
}

// x and y are screen fractions (+x right, +y up), zoom multiplies the size
#[derive(Clone, Copy)]
pub struct View {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
}

// short-lived camera moves layered over the fixed view
#[derive(Clone, Copy)]
pub struct Cam {
    pub zoom: f32,
    pub x: f32,
    pub y: f32,
    pub roll: f32,
    pub yaw: f32,
    pub pitch: f32,
    // look point lifted by this fraction of her height, for face close-ups
    pub rise: f32,
}

impl Default for Cam {
    fn default() -> Self {
        Cam { zoom: 1.0, x: 0.0, y: 0.0, roll: 0.0, yaw: 0.0, pitch: 0.0, rise: 0.0 }
    }
}

impl Default for View {
    fn default() -> Self {
        View { x: 0.0, y: 0.0, zoom: 1.0 }
    }
}

impl Renderer {
    pub fn new(
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        model: &pmx::Model,
        dir: &Path,
        samples: u32,
        toon: &Toon,
    ) -> Result<Self> {
        // this hardware only offers 1x and 4x
        let samples = if samples == 1 { 1 } else { 4 };
        let shader = device.create_shader_module(wgpu::include_wgsl!("model.wgsl"));

        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                texture_entry(2),
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let mat_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                uniform_entry(0, wgpu::ShaderStages::VERTEX_FRAGMENT),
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
                texture_entry(3),
                texture_entry(4),
                texture_entry(5),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&globals_layout), Some(&mat_layout)],
            immediate_size: 0,
        });

        // hair marks the stencil with 1 and the face with 2; brows are redrawn behind hair,
        // and the bangs shadow lands only where the face is left uncovered
        let mark = wgpu::StencilFaceState { compare: wgpu::CompareFunction::Always, fail_op: wgpu::StencilOperation::Keep, depth_fail_op: wgpu::StencilOperation::Keep, pass_op: wgpu::StencilOperation::Replace };
        let only = wgpu::StencilFaceState { compare: wgpu::CompareFunction::Equal, ..wgpu::StencilFaceState::IGNORE };
        let make_pipe = |cull: Option<wgpu::Face>, vs: &str, fs: &str, stencil: wgpu::StencilState, depth: wgpu::CompareFunction, blend: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<GpuVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 8 => Float32x2, 3 => Uint32x4, 4 => Float32x4, 5 => Float32x3, 6 => Float32x3, 7 => Float32, 9 => Float32],
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    front_face: wgpu::FrontFace::Cw,
                    cull_mode: cull,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(blend.is_none()),
                    depth_compare: Some(depth),
                    stencil,
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let less = wgpu::CompareFunction::Less;
        let plain = wgpu::StencilState::default();
        let write = wgpu::StencilState { front: mark, back: mark, read_mask: 0xff, write_mask: 0xff };
        let read = wgpu::StencilState { front: only, back: only, read_mask: 0xff, write_mask: 0 };
        let pipes = (0..8)
            .map(|i| {
                let stencil = if i & 4 != 0 { write.clone() } else { plain.clone() };
                let cull = if i & 2 != 0 { None } else { Some(wgpu::Face::Back) };
                make_pipe(cull, "vs", if i & 1 != 0 { "fs" } else { "fs_solid" }, stencil, less, None)
            })
            .collect();
        let pipe_brow = make_pipe(None, "vs", "fs_brow", read, wgpu::CompareFunction::Greater, Some(wgpu::BlendState::ALPHA_BLENDING));
        // the stencil is bumped on the first hit so overlapping strands darken a pixel once
        let once = wgpu::StencilFaceState { pass_op: wgpu::StencilOperation::IncrementClamp, ..only };
        let multiply = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Dst, dst_factor: wgpu::BlendFactor::Zero, operation: wgpu::BlendOperation::Add };
        let pipe_fringe = make_pipe(
            None,
            "vs_fringe",
            "fs_fringe",
            wgpu::StencilState { front: once, back: once, read_mask: 0xff, write_mask: 0xff },
            less,
            Some(wgpu::BlendState { color: multiply, alpha: wgpu::BlendComponent::REPLACE }),
        );
        let keep_alpha = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add };
        let pipe_emote = make_pipe(
            None,
            "vs",
            "fs_emote",
            plain.clone(),
            less,
            Some(wgpu::BlendState { color: wgpu::BlendState::ALPHA_BLENDING.color, alpha: keep_alpha }),
        );
        let pipe_edge = [
            make_pipe(Some(wgpu::Face::Front), "vs_edge", "fs_edge_solid", plain.clone(), less, None),
            make_pipe(Some(wgpu::Face::Front), "vs_edge", "fs_edge", plain, less, None),
        ];

        let wind_shader = device.create_shader_module(wgpu::include_wgsl!("wind.wgsl"));
        let wind_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&globals_layout)],
            immediate_size: 0,
        });
        let pipe_wind = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&wind_layout),
            vertex: wgpu::VertexState { module: &wind_shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &wind_shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let pipe_slash = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: None,
            layout: Some(&wind_layout),
            vertex: wgpu::VertexState { module: &wind_shader, entry_point: Some("vs_slash"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &wind_shader,
                entry_point: Some("fs_slash"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // sized to the model: outfit models carry 600 and more bones
        let bone_count = model.bones.len().max(1);
        let identity = vec![glam::Mat4::IDENTITY.to_cols_array_2d(); bone_count];
        let skin = device.create_buffer_init(&BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&identity),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });
        let ramp = device
            .create_texture_with_data(
                &queue,
                &wgpu::TextureDescriptor {
                    label: None,
                    size: wgpu::Extent3d { width: toon::RAMP_W, height: toon::RAMP_H, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                },
                TextureDataOrder::LayerMajor,
                &toon::ramp(toon),
            )
            .create_view(&Default::default());
        let ramp_samp = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let globals_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &globals_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: skin.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&ramp) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&ramp_samp) },
            ],
        });

        let normals = round_faces(model, toon.face_round);
        let tb = tangents(model, &normals);
        let emote = emote_vertices(model);
        let morphs = flatten_morphs(&model.morphs);
        let mut verts: Vec<GpuVertex> = model
            .vertices
            .iter()
            .zip(tb.iter().zip(&normals))
            .map(|(v, (&(tangent, bitangent), &normal))| GpuVertex {
                pos: v.pos,
                normal,
                uv: v.uv,
                uv2: v.uv2,
                bones: v.bones.map(|b| b.clamp(0, bone_count as i32 - 1) as u32),
                weights: v.weights,
                tangent,
                bitangent,
                edge: v.edge,
                fade: 1.0,
            })
            .collect();
        // cards that a morph brings out stay invisible until it does
        for &(v, _) in morphs.iter().flatten() {
            if emote[v as usize] {
                verts[v as usize].fade = 0.0;
            }
        }
        let vertices = device.create_buffer_init(&BufferInitDescriptor {
            label: None,
            contents: bytemuck::cast_slice(&verts),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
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

        let bc = device.features().contains(wgpu::Features::TEXTURE_COMPRESSION_BC);
        let flat = |c: [u8; 4], kind| upload(&device, &queue, &tex::build(image::RgbaImage::from_pixel(1, 1, image::Rgba(c)), kind, bc));
        let white = flat([255; 4], Kind::Color);
        let flat_normal = flat([128, 128, 255, 255], Kind::Normal);
        // roughness, metallic, occlusion
        let flat_rmo = flat([160, 0, 255, 255], Kind::Data);
        let black = flat([0, 0, 0, 255], Kind::Data);

        let files: Vec<(Option<PathBuf>, tex::Companions)> = model
            .materials
            .iter()
            .map(|m| {
                let name = (m.texture >= 0).then(|| model.textures[m.texture as usize].as_str());
                (name.and_then(|n| tex::find(dir, n).ok()), name.map(|n| tex::companions(dir, n)).unwrap_or_default())
            })
            .collect();
        let mut wanted: Vec<(PathBuf, Kind)> = Vec::new();
        for (base, comp) in &files {
            let all = [(base, Kind::Color), (&comp.normal, Kind::Normal), (&comp.rmo, Kind::Data), (&comp.spec, Kind::Data)];
            for (p, kind) in all {
                if let Some(p) = p {
                    if !wanted.iter().any(|w| w.0 == *p && w.1 == kind) {
                        wanted.push((p.clone(), kind));
                    }
                }
            }
        }
        // decoding and mip building dominate the start, so they run on every core
        let decoded = tex::load_all(&wanted, bc);
        let mut views: HashMap<(PathBuf, Kind), (wgpu::TextureView, bool)> = HashMap::new();
        for (key, d) in wanted.into_iter().zip(decoded) {
            if let Some(d) = d {
                let cut = d.cut;
                views.insert(key, (upload(&device, &queue, &d), cut));
            }
        }
        let load = |path: &Option<PathBuf>, kind| path.as_ref().and_then(|p| views.get(&(p.clone(), kind)).cloned());

        let mut draws = Vec::new();
        let mut first = 0;
        for (m, (base_path, comp)) in model.materials.iter().zip(&files) {
            let base = load(base_path, Kind::Color);
            let cut = base.as_ref().is_none_or(|b| b.1) || m.diffuse[3] < 0.999;
            let base = base.map(|b| b.0);
            let normal = load(&comp.normal, Kind::Normal).map(|v| v.0);
            let rmo = load(&comp.rmo, Kind::Data).map(|v| v.0);
            let spec = load(&comp.spec, Kind::Data).map(|v| v.0);

            let uniform = device.create_buffer_init(&BufferInitDescriptor {
                label: None,
                contents: bytemuck::bytes_of(&MatUniform {
                    diffuse: m.diffuse,
                    ambient: [m.ambient[0], m.ambient[1], m.ambient[2], 1.0],
                    params: [normal.is_some() as u32 as f32, rmo.is_some() as u32 as f32, kind(&m.name), m.name.to_lowercase().starts_with("face") as u32 as f32],
                    edge: [m.edge_color[0], m.edge_color[1], m.edge_color[2], m.edge_size],
                }),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let base = base.unwrap_or_else(|| white.clone());
            let normal = normal.unwrap_or_else(|| flat_normal.clone());
            let rmo = rmo.unwrap_or_else(|| flat_rmo.clone());
            let spec = spec.unwrap_or_else(|| black.clone());
            let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &mat_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&base) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&sampler) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&normal) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&rmo) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&spec) },
                ],
            });
            draws.push(Draw {
                bind,
                first,
                count: m.index_count,
                double_sided: m.flags & 1 != 0,
                edge: m.flags & 0x10 != 0 && m.edge_size > 0.0 && kind(&m.name) < 2.5,
                hair: kind(&m.name) == 2.0,
                face: m.name.to_lowercase().starts_with("face"),
                cut,
                brow: kind(&m.name) == 4.0,
                emote: m.name.to_lowercase().starts_with("emotions"),
            });
            first += m.index_count;
        }

        // solid parts first, so they fill the depth buffer before the alpha tested ones
        draws.sort_by_key(|d| d.cut);
        if std::env::var("CUTS").is_ok() {
            eprintln!("alpha tested {} of {}", draws.iter().filter(|d| d.cut).count(), draws.len());
        }

        let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for v in &model.vertices {
            lo = lo.min(Vec3::from(v.pos));
            hi = hi.max(Vec3::from(v.pos));
        }

        Ok(Self {
            device, queue, format, pipes, pipe_brow, pipe_fringe, pipe_emote, pipe_edge, pipe_wind, pipe_slash, globals, skin, globals_bind, toon: *toon,
            vertices, base: verts, weights: vec![0.0; morphs.len()], morphs,
            brow_morphs: model.morphs.iter().enumerate().filter(|(_, m)| BROW_MORPHS.contains(&m.name.as_str())).map(|(i, _)| i).collect(),
            brow: 0.0,
            fade: vec![0.0; model.vertices.len()],
            card: vec![[0.0; 3]; model.vertices.len()],
            emote, moved: Vec::new(), acc: vec![[0.0; 3]; model.vertices.len()],
            indices, draws, targets: None, samples,
            center: (lo + hi) * 0.5,
            bounds: (lo, hi),
            height: hi.y - lo.y,
            view: View::default(),
            cam: Cam::default(),
            wind: [0.0; 3],
            slash: [0.0; 3],
            shine: 1.0,
        })
    }

    pub fn set_morphs(&mut self, w: &[f32]) {
        if w.len() != self.weights.len() || w.iter().zip(&self.weights).all(|(a, b)| (a - b).abs() < 1e-3) {
            return;
        }
        self.weights.copy_from_slice(w);
        self.brow = self.brow_morphs.iter().map(|&i| w[i]).fold(0.0, f32::max).min(1.0);

        // vertices that moved last time have to be reset even if no morph touches them now
        let mut touched = std::mem::take(&mut self.moved);
        let reset = touched.len();
        let mut moved = Vec::new();
        let mut cards = Vec::new();
        for (m, &wt) in self.morphs.iter().zip(&self.weights) {
            if wt == 0.0 {
                continue;
            }
            for &(v, d) in m {
                // a card hidden inside the head would stay half buried at part weight, so it moves all
                // the way out and fades in instead. Several morphs share some cards; the strongest one
                // places them, as adding full moves would push them past their spot.
                if self.emote[v as usize] {
                    let f = &mut self.fade[v as usize];
                    if *f == 0.0 {
                        cards.push(v);
                    }
                    if wt > *f {
                        *f = wt;
                        self.card[v as usize] = d;
                    }
                    continue;
                }
                let e = &mut self.acc[v as usize];
                if *e == [0.0; 3] {
                    moved.push(v);
                }
                for k in 0..3 {
                    e[k] += d[k] * wt;
                }
            }
        }
        for &v in &cards {
            // card vertices get no other moves, so their offset is still zero here
            self.acc[v as usize] = self.card[v as usize];
            moved.push(v);
        }
        touched.extend_from_slice(&moved);
        if touched.len() > reset {
            touched.sort_unstable();
            touched.dedup();
        }

        // nearby vertices go out in one write; the untouched ones in between are sent as they are
        let size = std::mem::size_of::<GpuVertex>() as u64;
        let mut i = 0;
        while i < touched.len() {
            let mut j = i + 1;
            while j < touched.len() && touched[j] - touched[j - 1] <= 64 {
                j += 1;
            }
            let (lo, hi) = (touched[i] as usize, touched[j - 1] as usize);
            let mut run = self.base[lo..=hi].to_vec();
            for &v in &touched[i..j] {
                let d = std::mem::take(&mut self.acc[v as usize]);
                let g = &mut run[v as usize - lo];
                for k in 0..3 {
                    g.pos[k] += d[k];
                }
                if self.emote[v as usize] {
                    g.fade = std::mem::take(&mut self.fade[v as usize]);
                }
            }
            self.queue.write_buffer(&self.vertices, lo as u64 * size, bytemuck::cast_slice(&run));
            i = j;
        }
        moved.sort_unstable();
        moved.dedup();
        self.moved = moved;
    }

    pub fn set_skin(&self, mats: &[glam::Mat4]) {
        let m: Vec<[[f32; 4]; 4]> = mats.iter().take(self.skin.size() as usize / 64).map(|m| m.to_cols_array_2d()).collect();
        self.queue.write_buffer(&self.skin, 0, bytemuck::cast_slice(&m));
    }

    pub fn present(&self, frame: wgpu::SurfaceTexture) {
        self.queue.present(frame);
    }

    fn camera(&self, aspect: f32) -> (glam::Mat4, Vec3) {
        let fov = 25f32.to_radians();
        let half = self.height * 0.62 / (self.view.zoom * self.cam.zoom);
        let dist = half / (fov * 0.5).tan();
        let shift = Vec3::new(-(self.view.x + self.cam.x) * 2.0 * half * aspect, -(self.view.y + self.cam.y) * 2.0 * half, 0.0);
        let look = self.center + shift + Vec3::new(0.0, self.cam.rise * self.height, 0.0);
        let eye = look + glam::Quat::from_euler(glam::EulerRot::YXZ, self.cam.yaw, self.cam.pitch, 0.0) * Vec3::new(0.0, 0.0, -dist);
        let proj = glam::camera::lh::proj::directx::perspective(fov, aspect, dist * 0.1, dist * 3.0);
        let view = glam::camera::lh::view::look_at_mat4(eye, look, Vec3::new(self.cam.roll.sin(), self.cam.roll.cos(), 0.0));
        (proj * view, eye)
    }

    // normalized screen position, 0..1 from the top left
    pub fn project(&self, p: Vec3, aspect: f32) -> [f32; 2] {
        let c = self.camera(aspect).0 * p.extend(1.0);
        [c.x / c.w * 0.5 + 0.5, 0.5 - c.y / c.w * 0.5]
    }

    // the Cam rise that puts the look point at this height
    pub fn rise_to(&self, y: f32) -> f32 {
        (y - self.center.y) / self.height
    }

    // screen rectangle around the model's rest box, normalized like project
    pub fn screen_box(&self, aspect: f32) -> [f32; 4] {
        let (lo, hi) = self.bounds;
        let mut r = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for i in 0..8 {
            let p = Vec3::new(
                if i & 1 == 0 { lo.x } else { hi.x },
                if i & 2 == 0 { lo.y } else { hi.y },
                if i & 4 == 0 { lo.z } else { hi.z },
            );
            let [x, y] = self.project(p, aspect);
            r = [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)];
        }
        r
    }

    pub fn draw(&mut self, target: &wgpu::TextureView, size: (u32, u32), clear: wgpu::Color) {
        if self.targets.as_ref().is_none_or(|t| t.size != size) {
            self.targets = Some(self.make_targets(size));
        }
        let t = self.targets.as_ref().unwrap();

        let (view_proj, eye) = self.camera(size.0 as f32 / size.1 as f32);
        let g = Globals {
            view_proj: view_proj.to_cols_array_2d(),
            light: [0.3, -0.5, 0.8, 0.0],
            eye: [eye.x, eye.y, eye.z, 0.0],
            // brows behind the bangs come through more while they carry the expression
            viewport: [size.0 as f32, size.1 as f32, 0.0015 * size.1 as f32 * self.toon.edge, self.toon.see_alpha + (1.0 - self.toon.see_alpha) * 0.7 * self.brow],
            wind: [self.wind[0], self.wind[1], self.wind[2], self.height],
            slash: [self.slash[0], self.slash[1], self.slash[2], size.0 as f32 / size.1 as f32],
            tune: [self.shine, self.toon.rim, self.toon.rim_width, self.toon.rim_soft],
            grade: [self.toon.sat, self.toon.ground, self.toon.lift, self.center.y - self.height * 0.5],
            look: [self.toon.face_rim, self.toon.hair_shine, self.toon.hair_slide, self.toon.edge_tint as u32 as f32],
            misc: [self.toon.fringe_shadow, self.toon.fringe_offset, self.toon.edge_rim_width * size.1 as f32, self.toon.edge_rim],
        };
        self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&g));

        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: t.msaa.as_ref().unwrap_or(target),
                    depth_slice: None,
                    resolve_target: t.msaa.as_ref().map(|_| target),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(clear),
                        store: if t.msaa.is_some() { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store },
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard }),
                }),
                ..Default::default()
            });
            pass.set_bind_group(0, &self.globals_bind, &[]);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
            for d in self.draws.iter().filter(|d| !d.emote) {
                pass.set_stencil_reference(if d.face { 2 } else { 1 });
                pass.set_pipeline(&self.pipes[(d.hair || d.face) as usize * 4 + d.double_sided as usize * 2 + d.cut as usize]);
                pass.set_bind_group(1, &d.bind, &[]);
                pass.draw_indexed(d.first..d.first + d.count, 0, 0..1);
            }
            if self.toon.fringe_shadow > 0.0 {
                pass.set_stencil_reference(2);
                pass.set_pipeline(&self.pipe_fringe);
                for d in self.draws.iter().filter(|d| d.hair) {
                    pass.set_bind_group(1, &d.bind, &[]);
                    pass.draw_indexed(d.first..d.first + d.count, 0, 0..1);
                }
            }
            pass.set_pipeline(&self.pipe_emote);
            for d in self.draws.iter().filter(|d| d.emote) {
                pass.set_bind_group(1, &d.bind, &[]);
                pass.draw_indexed(d.first..d.first + d.count, 0, 0..1);
            }
            pass.set_stencil_reference(1);
            if self.toon.see_through {
                pass.set_pipeline(&self.pipe_brow);
                for d in self.draws.iter().filter(|d| d.brow) {
                    pass.set_bind_group(1, &d.bind, &[]);
                    pass.draw_indexed(d.first..d.first + d.count, 0, 0..1);
                }
            }
            for d in self.draws.iter().filter(|d| d.edge) {
                pass.set_pipeline(&self.pipe_edge[d.cut as usize]);
                pass.set_bind_group(1, &d.bind, &[]);
                pass.draw_indexed(d.first..d.first + d.count, 0, 0..1);
            }
            if self.wind[0] > 0.01 {
                pass.set_pipeline(&self.pipe_wind);
                pass.draw(0..60, 0..8);
            }
            if self.slash[2] > 0.01 {
                pass.set_pipeline(&self.pipe_slash);
                pass.draw(0..6, 0..9);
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
        Targets { size, msaa: (self.samples > 1).then(|| make(self.format, self.samples)), depth: make(DEPTH, self.samples) }
    }
}

pub fn device(adapter: &wgpu::Adapter) -> Result<(wgpu::Device, wgpu::Queue)> {
    let desc = wgpu::DeviceDescriptor {
        required_features: adapter.features() & wgpu::Features::TEXTURE_COMPRESSION_BC,
        // the default reserves memory in blocks of up to 256MB, and on an integrated GPU that is system RAM
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        ..Default::default()
    };
    Ok(pollster::block_on(adapter.request_device(&desc))?)
}

fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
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

fn upload(device: &wgpu::Device, queue: &wgpu::Queue, m: &Mips) -> wgpu::TextureView {
    device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d { width: m.w, height: m.h, depth_or_array_layers: 1 },
                mip_level_count: m.levels,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: m.format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            TextureDataOrder::LayerMajor,
            &m.data,
        )
        .create_view(&Default::default())
}

// vertices of the materials holding blush, sweat and tears
fn emote_vertices(model: &pmx::Model) -> Vec<bool> {
    let mut emote = vec![false; model.vertices.len()];
    let mut at = 0usize;
    for m in &model.materials {
        let n = m.index_count as usize;
        if m.name.to_lowercase().starts_with("emotions") {
            for &i in &model.indices[at..at + n] {
                emote[i as usize] = true;
            }
        }
        at += n;
    }
    emote
}

fn flatten_morphs(morphs: &[pmx::Morph]) -> Vec<Vec<(u32, [f32; 3])>> {
    let mut out: Vec<Vec<(u32, [f32; 3])>> = vec![Vec::new(); morphs.len()];
    for (i, m) in morphs.iter().enumerate() {
        match &m.kind {
            pmx::MorphKind::Vertex(v) => out[i] = v.clone(),
            pmx::MorphKind::Group(g) => {
                for &(j, w) in g {
                    if let Some(pmx::Morph { kind: pmx::MorphKind::Vertex(v), .. }) = morphs.get(j as usize) {
                        out[i].extend(v.iter().map(|&(vi, d)| (vi, [d[0] * w, d[1] * w, d[2] * w])));
                    }
                }
            }
            pmx::MorphKind::Other => {}
        }
    }
    out
}
