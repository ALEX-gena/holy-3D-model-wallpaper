struct Globals {
    view_proj: mat4x4<f32>,
    light: vec4<f32>,
    eye: vec4<f32>,
    viewport: vec4<f32>,
    wind: vec4<f32>,
    slash: vec4<f32>,
    tune: vec4<f32>,
    look: vec4<f32>,
    grade: vec4<f32>,
    misc: vec4<f32>,
}

struct Mat {
    diffuse: vec4<f32>,
    ambient: vec4<f32>,
    // has normal map, has rmo map, kind (0 cloth, 1 skin, 2 hair, 3 flat)
    params: vec4<f32>,
    edge: vec4<f32>,
}

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var<storage, read> skin: array<mat4x4<f32>>;
@group(0) @binding(2) var ramp_tex: texture_2d<f32>;
@group(0) @binding(3) var ramp_samp: sampler;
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
    @location(7) edge: f32,
    @location(8) uv2: vec2<f32>,
    @location(9) fade: f32,
}

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) tangent: vec3<f32>,
    @location(4) bitangent: vec3<f32>,
    @location(5) uv2: vec2<f32>,
    @location(6) fade: f32,
}

@vertex
fn vs(v: VsIn) -> VsOut {
    var o: VsOut;
    let sk = skin[v.bones.x] * v.weights.x
        + skin[v.bones.y] * v.weights.y
        + skin[v.bones.z] * v.weights.z
        + skin[v.bones.w] * v.weights.w;
    let p = sk * vec4<f32>(v.pos, 1.0);
    o.world = p.xyz;
    o.clip = g.view_proj * p;
    o.normal = (sk * vec4<f32>(v.normal, 0.0)).xyz;
    o.tangent = (sk * vec4<f32>(v.tangent, 0.0)).xyz;
    o.bitangent = (sk * vec4<f32>(v.bitangent, 0.0)).xyz;
    o.uv = v.uv;
    o.uv2 = v.uv2;
    o.fade = v.fade;
    return o;
}

const KEY_COLOR = vec3<f32>(0.97, 0.98, 1.0);
const RIM_BACK = vec3<f32>(0.30, 0.56, 0.62);

@fragment
fn fs(i: VsOut) -> @location(0) vec4<f32> {
    let tex = textureSample(base_tex, samp, i.uv);
    if tex.a * m.diffuse.a < 0.5 {
        discard;
    }
    return shade(i, tex.rgb * m.diffuse.rgb);
}

// materials without see-through texels skip the alpha test so early depth testing stays on
@fragment
fn fs_solid(i: VsOut) -> @location(0) vec4<f32> {
    return shade(i, textureSample(base_tex, samp, i.uv).rgb * m.diffuse.rgb);
}

fn shade(i: VsOut, base: vec3<f32>) -> vec4<f32> {
    let kind = m.params.z;

    // unlit parts such as eyes and brows keep their painted look
    if kind > 2.5 {
        return vec4<f32>(base, 1.0);
    }

    var n = normalize(i.normal);
    if m.params.x > 0.5 {
        // normal maps may be two channel, so z is rebuilt
        let xy = textureSample(normal_tex, samp, i.uv).xy * 2.0 - 1.0;
        let t = vec3<f32>(xy, sqrt(max(1.0 - dot(xy, xy), 0.0)));
        let tb = normalize(i.tangent);
        let bt = normalize(i.bitangent);
        n = normalize(tb * t.x + bt * t.y + n * t.z);
    }

    var rough = 0.6;
    var metal = 0.0;
    var occ = 1.0;
    if m.params.y > 0.5 {
        let r = textureSample(rmo_tex, samp, i.uv).rgb;
        rough = r.r;
        metal = smoothstep(0.45, 0.75, r.g);
        occ = r.b;
    }
    // models with a glossier rmo map set shine below 1
    rough = mix(0.85, rough, g.tune.x);
    metal = metal * g.tune.x;

    let l = normalize(-g.light.xyz);
    let v = normalize(g.eye.xyz - i.world);
    let h = normalize(l + v);
    let ndl = dot(n, l);
    let ndv = clamp(dot(n, v), 0.0, 1.0);

    // light to shadow tint from the ramp, one row per material kind
    let row = select(select(0.0, 1.0, kind > 0.5 && kind < 1.5), 2.0, kind > 1.5);
    let tint = textureSampleLevel(ramp_tex, ramp_samp, vec2<f32>(ndl * 0.5 + 0.5, (row + 0.5) / 8.0), 0.0).rgb;
    var col = base * tint;
    col = col * mix(1.0, occ, 0.85);
    col = mix(col, col * 0.45, metal);

    // highlight: crisp on metal, broad and faint on dielectrics
    let ndh = max(dot(n, h), 0.0);
    let soft = pow(ndh, mix(160.0, 6.0, rough)) * 0.10 * (1.0 - rough);
    let crisp = smoothstep(0.35, 0.6, pow(ndh, mix(700.0, 30.0, rough)));
    let spec_amt = mix(soft, crisp, metal) * g.tune.x;
    let spec_col = mix(vec3<f32>(1.0), base * 1.6, metal);
    let hrow = select(3.5, 4.5, kind > 0.5) / 8.0;
    let hl_tint = textureSampleLevel(ramp_tex, ramp_samp, vec2<f32>(clamp(spec_amt * 4.0, 0.0, 1.0), hrow), 0.0).rgb;
    col += spec_col * hl_tint * spec_amt * smoothstep(0.0, 0.2, ndl);

    // hair uses its own highlight map
    if kind > 1.5 {
        // the highlight band slides along the strand as the view angle changes
        let slide = dot(normalize(i.bitangent), v) * g.look.z;
        let hl = textureSample(spec_tex, samp, i.uv + vec2<f32>(0.0, slide)).rgb;
        col += KEY_COLOR * hl * pow(ndh, 6.0) * 0.9 * g.look.y;
    }

    // key colored rim where light arrives, cool ambient where it does not
    let mid = g.tune.z;
    let rim = smoothstep(mid - g.tune.w, mid + g.tune.w, 1.0 - ndv);
    let side = smoothstep(-0.2, 0.3, ndl);
    let rim_col = mix(RIM_BACK, KEY_COLOR, side);
    let rim_amt = g.tune.y * mix(1.0, g.look.x, m.params.w) * 0.28;
    col += rim_col * rim * mix(0.5, 1.0, side) * rim_amt;

    // light from above: cool sky fill on faces turned up, everything dimmer toward the floor
    let up = clamp(n.y * 0.5 + 0.5, 0.0, 1.0);
    col += base * vec3<f32>(0.05, 0.09, 0.10) * up * (1.0 - side);
    let height = clamp((i.world.y - g.grade.w) / g.wind.w, 0.0, 1.0);
    col *= 1.0 - g.grade.y * (1.0 - smoothstep(0.0, 0.8, height));

    // soft shoulder so lit white cloth does not clip, and a teal floor under the blacks
    col = col / (1.0 + 0.25 * col);
    col = col * 1.25;
    col += vec3<f32>(0.55, 0.9, 1.0) * g.grade.z * (1.0 - col);

    let grey = dot(col, vec3<f32>(0.3, 0.59, 0.11));
    col = mix(vec3<f32>(grey), col, g.grade.x);

    // thin rim of even width in pixels on silhouettes facing the light: the mesh normal's
    // facing ratio over its screen derivative says how many pixels remain to the edge.
    // abs keeps the back of double sided cloth from lighting up whole.
    let facing = abs(dot(normalize(i.normal), v));
    let to_edge = facing / max(fwidth(facing), 1e-4);
    let thin = (1.0 - smoothstep(g.misc.z * 0.5, g.misc.z, to_edge)) * side * g.misc.w;
    // multiplied in, so lit surfaces glow and dark cloth barely changes
    col *= 1.0 + KEY_COLOR * thin;

    return vec4<f32>(col, 1.0);
}

// blush, sweat and tears keep their soft painted edges instead of the alpha test
@fragment
fn fs_emote(i: VsOut) -> @location(0) vec4<f32> {
    let tex = textureSample(base_tex, samp, i.uv);
    return vec4<f32>(tex.rgb * m.diffuse.rgb, tex.a * m.diffuse.a * i.fade);
}

// brows drawn again where bangs cover them
@fragment
fn fs_brow(i: VsOut) -> @location(0) vec4<f32> {
    let tex = textureSample(base_tex, samp, i.uv);
    if tex.a * m.diffuse.a < 0.5 {
        discard;
    }
    return vec4<f32>(tex.rgb * m.diffuse.rgb * 0.6, g.viewport.w);
}

// bangs shadow: hair moved along the light on screen, kept to face pixels by the stencil
@vertex
fn vs_fringe(v: VsIn) -> EdgeOut {
    var o: EdgeOut;
    let sk = skin[v.bones.x] * v.weights.x
        + skin[v.bones.y] * v.weights.y
        + skin[v.bones.z] * v.weights.z
        + skin[v.bones.w] * v.weights.w;
    let clip = g.view_proj * (sk * vec4<f32>(v.pos, 1.0));
    // only x and y move, so the depth test still drops hair behind the face
    let shift = g.view_proj * vec4<f32>(normalize(g.light.xyz) * g.misc.y, 0.0);
    o.clip = vec4<f32>(clip.xy + shift.xy, clip.zw);
    o.uv = v.uv;
    return o;
}

@fragment
fn fs_fringe(i: EdgeOut) -> @location(0) vec4<f32> {
    let tex = textureSample(base_tex, samp, i.uv);
    if tex.a * m.diffuse.a < 0.5 {
        discard;
    }
    let dark = textureSampleLevel(ramp_tex, ramp_samp, vec2<f32>(0.0, 1.5 / 8.0), 0.0).rgb;
    let lit = textureSampleLevel(ramp_tex, ramp_samp, vec2<f32>(1.0, 1.5 / 8.0), 0.0).rgb;
    return vec4<f32>(clamp(mix(vec3<f32>(1.0), dark / max(lit, vec3<f32>(0.01)), g.misc.x), vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}

struct EdgeOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

// inverted hull pushed outward along the normal by a fixed number of pixels
@vertex
fn vs_edge(v: VsIn) -> EdgeOut {
    var o: EdgeOut;
    let sk = skin[v.bones.x] * v.weights.x
        + skin[v.bones.y] * v.weights.y
        + skin[v.bones.z] * v.weights.z
        + skin[v.bones.w] * v.weights.w;
    let p = sk * vec4<f32>(v.pos, 1.0);
    let nw = normalize((sk * vec4<f32>(v.normal, 0.0)).xyz);
    var clip = g.view_proj * p;
    let cn = (g.view_proj * vec4<f32>(nw, 0.0)).xy * g.viewport.xy;
    if length(cn) > 1e-6 {
        let px = g.viewport.z * m.edge.w * v.edge;
        clip = vec4<f32>(clip.xy + normalize(cn) / g.viewport.xy * 2.0 * px * clip.w, clip.zw);
    }
    o.clip = clip;
    o.uv = v.uv;
    return o;
}

@fragment
fn fs_edge(i: EdgeOut) -> @location(0) vec4<f32> {
    let tex = textureSample(base_tex, samp, i.uv);
    if tex.a * m.diffuse.a < 0.5 {
        discard;
    }
    return edge_color(tex.rgb * m.diffuse.rgb);
}

@fragment
fn fs_edge_solid(i: EdgeOut) -> @location(0) vec4<f32> {
    return edge_color(textureSample(base_tex, samp, i.uv).rgb * m.diffuse.rgb);
}

fn edge_color(base: vec3<f32>) -> vec4<f32> {
    let tinted = max(m.edge.r, max(m.edge.g, m.edge.b)) > 0.01;
    var col = base * 0.18;
    if g.look.w > 0.5 {
        let row = select(select(0.0, 1.0, m.params.z > 0.5 && m.params.z < 1.5), 2.0, m.params.z > 1.5);
        let shadow = textureSampleLevel(ramp_tex, ramp_samp, vec2<f32>(0.0, (row + 0.5) / 8.0), 0.0).rgb;
        col = base * shadow * 0.3;
    }
    if tinted {
        col = mix(col, m.edge.rgb * 0.45, 0.6);
    }
    return vec4<f32>(col, 1.0);
}
