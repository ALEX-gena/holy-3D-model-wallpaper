struct Globals {
    view_proj: mat4x4<f32>,
    light: vec4<f32>,
    eye: vec4<f32>,
}

struct Mat {
    diffuse: vec4<f32>,
    ambient: vec4<f32>,
    params: vec4<f32>,
}

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var<uniform> skin: array<mat4x4<f32>, 512>;
@group(1) @binding(0) var<uniform> m: Mat;
@group(1) @binding(1) var base_tex: texture_2d<f32>;
@group(1) @binding(2) var samp: sampler;
@group(1) @binding(3) var normal_tex: texture_2d<f32>;
@group(1) @binding(4) var rmo_tex: texture_2d<f32>;
@group(1) @binding(5) var spec_tex: texture_2d<f32>;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) bones: vec4<u32>,
    @location(4) weights: vec4<f32>,
    @location(5) tangent: vec3<f32>,
    @location(6) bitangent: vec3<f32>,
}

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
}

@vertex
fn vs(v: VsIn) -> VsOut {
    var o: VsOut;
    let sk = skin[v.bones.x] * v.weights.x
        + skin[v.bones.y] * v.weights.y
        + skin[v.bones.z] * v.weights.z
        + skin[v.bones.w] * v.weights.w;
    o.clip = g.view_proj * (sk * vec4<f32>(v.pos, 1.0));
    o.normal = (sk * vec4<f32>(v.normal, 0.0)).xyz;
    o.uv = v.uv;
    return o;
}

@fragment
fn fs(i: VsOut) -> @location(0) vec4<f32> {
    let base = textureSample(base_tex, samp, i.uv) * m.diffuse;
    if base.a < 0.5 {
        discard;
    }
    let n = normalize(i.normal);
    let l = dot(n, normalize(-g.light.xyz)) * 0.5 + 0.5;
    return vec4<f32>(base.rgb * (0.55 + 0.45 * l), 1.0);
}
