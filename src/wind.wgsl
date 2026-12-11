struct Globals {
    view_proj: mat4x4<f32>,
    light: vec4<f32>,
    eye: vec4<f32>,
    viewport: vec4<f32>,
    // strength, phase, direction, model height
    wind: vec4<f32>,
}

@group(0) @binding(0) var<uniform> g: Globals;

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) a: f32,
    @location(1) across: f32,
}

fn hash(n: f32) -> f32 {
    return fract(sin(n * 91.3458) * 47453.5453);
}

const SEGS: u32 = 10u;

// thin arcs circling the body, each one a ribbon that fades at both ends
@vertex
fn vs(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> Out {
    let seg = vi / 6u;
    let corner = vi % 6u;
    var cu = array<f32, 6>(0.0, 1.0, 0.0, 1.0, 1.0, 0.0);
    var cv = array<f32, 6>(-1.0, -1.0, 1.0, -1.0, 1.0, 1.0);
    let t = (f32(seg) + cu[corner]) / f32(SEGS);
    let side = cv[corner];

    let id = f32(ii);
    let h = g.wind.w;
    let y = h * (0.12 + 0.78 * hash(id + 1.0));
    let r = h * (0.17 + 0.07 * hash(id + 2.0));
    let len = 1.2 + 1.2 * hash(id + 3.0);
    let speed = 1.0 + 0.5 * hash(id + 4.0);
    let a0 = 6.2832 * hash(id + 5.0) + g.wind.y * speed;
    let a = a0 - g.wind.z * len * t;
    let w = h * 0.004 * (1.0 - abs(2.0 * t - 1.0) * 0.6);

    let p = vec3<f32>(sin(a) * r, y + side * w, cos(a) * r);
    var o: Out;
    o.clip = g.view_proj * vec4<f32>(p, 1.0);
    o.a = sin(3.1416 * t) * g.wind.x * (0.5 + 0.5 * hash(id + 6.0));
    o.across = side;
    return o;
}

@fragment
fn fs(i: Out) -> @location(0) vec4<f32> {
    let soft = 1.0 - i.across * i.across;
    return vec4<f32>(1.0, 1.0, 1.0, i.a * soft * 0.4);
}
