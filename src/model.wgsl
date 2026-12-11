struct Globals {
    view_proj: mat4x4<f32>,
    light: vec4<f32>,
}

struct Mat {
    diffuse: vec4<f32>,
    ambient: vec4<f32>,
}

@group(0) @binding(0) var<uniform> g: Globals;
@group(1) @binding(0) var<uniform> m: Mat;
@group(1) @binding(1) var base_tex: texture_2d<f32>;
@group(1) @binding(2) var samp: sampler;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
}

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) uv: vec2<f32>,
}

@vertex
fn vs(v: VsIn) -> VsOut {
    var o: VsOut;
    o.clip = g.view_proj * vec4<f32>(v.pos, 1.0);
    o.normal = v.normal;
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
