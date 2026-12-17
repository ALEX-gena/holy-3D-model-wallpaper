use serde::Deserialize;

pub const RAMP_W: u32 = 256;
pub const RAMP_H: u32 = 8;

#[derive(Deserialize, Clone, Copy)]
#[serde(default)]
pub struct Toon {
    // shadow colors and the step come from a generated ramp; off keeps the plain two tone step
    pub ramp: bool,
    // width of the light to shadow step, in half lambert units
    pub ramp_soft: f32,
    // color saturation, below 1 pulls the picture toward grey
    pub sat: f32,
    // how much darker the feet are than the head, light falling from above
    pub ground: f32,
    // raises pure black toward a dark teal, like the haze of the game's rooms
    pub lift: f32,
    // darkens shadows fully and lit areas by 0.6 of that
    pub dark: f32,
    // thin warm band on skin along the terminator
    pub skin_glow: f32,
    // brows and eyes show through bangs
    pub see_through: bool,
    pub see_alpha: f32,
    pub rim: f32,
    pub rim_width: f32,
    pub rim_soft: f32,
    // rim strength on face materials, relative to the rest
    pub face_rim: f32,
    // how far face normals are pulled toward a sphere, 0 keeps the model normals
    pub face_round: f32,
    // hair highlight strength and how far it slides with the view angle
    pub hair_shine: f32,
    pub hair_slide: f32,
    // shadow the bangs cast on the face, and how far it falls along the light in model units
    pub fringe_shadow: f32,
    pub fringe_offset: f32,
    // thin rim of even width on silhouettes facing the light; width is a fraction of the screen height
    pub edge_rim: f32,
    pub edge_rim_width: f32,
    // outline width scale
    pub edge: f32,
    // outline color comes from the base color and the shadow ramp
    pub edge_tint: bool,
}

impl Default for Toon {
    fn default() -> Self {
        Self {
            ramp: true,
            ramp_soft: 0.09,
            dark: 0.42,
            sat: 0.9,
            ground: 0.3,
            lift: 0.02,
            skin_glow: 1.0,
            see_through: true,
            see_alpha: 0.5,
            rim: 0.7,
            rim_width: 0.55,
            rim_soft: 0.25,
            face_rim: 0.3,
            face_round: 0.8,
            hair_shine: 0.6,
            hair_slide: 0.25,
            fringe_shadow: 0.9,
            fringe_offset: 0.3,
            edge_rim: 1.0,
            edge_rim_width: 0.0045,
            edge: 0.5,
            edge_tint: true,
        }
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t)
}

// rows 0 to 2 hold the light to shadow tint of cloth, skin and hair against half lambert,
// rows 3 and 4 the highlight tint of cloth and of skin and hair against highlight strength
pub fn ramp(t: &Toon) -> Vec<u8> {
    let k = if t.ramp { t.dark } else { 0.0 };
    let lit = [0.97, 0.98, 1.0].map(|v| v * (1.0 - k * 0.6));
    let (edge, soft) = if t.ramp { (0.47, t.ramp_soft.max(0.01)) } else { (0.46, 0.16) };
    let shade: [[f32; 3]; 3] = if t.ramp {
        [[0.50, 0.58, 0.66], [0.86, 0.68, 0.68], [0.46, 0.52, 0.66]]
    } else {
        [[0.52, 0.54, 0.68], [0.80, 0.60, 0.62], [0.52, 0.54, 0.68]]
    };
    let mut px = vec![255u8; (RAMP_W * RAMP_H * 4) as usize];
    for x in 0..RAMP_W {
        let u = x as f32 / (RAMP_W - 1) as f32;
        let band = smooth(edge - soft, edge + soft, u);
        // cloth and hair turn over slowly like the game's lit materials, skin keeps a cleaner edge
        let wide = smooth(edge - soft * 1.8, edge + soft * 1.8, u);
        for row in 0..3 {
            let b = if t.ramp && row != 1 { wide } else { band };
            let mut c = mix(shade[row].map(|v| v * (1.0 - k)), lit, b);
            if t.ramp {
                // lift the dark end a little so the far side never goes flat
                let lift = 1.0 + 0.10 * (1.0 - u / edge).max(0.0);
                c = c.map(|v| v * lift);
                if row == 1 {
                    let glow = (-((u - edge - soft * 0.6) / (soft * 2.5 + 0.03)).powi(2)).exp() * 0.10 * t.skin_glow;
                    c = [c[0] + glow, c[1] + glow * 0.25, c[2]];
                }
            }
            set(&mut px, x, row as u32, c);
        }
        let s = u;
        set(&mut px, x, 3, mix([0.88, 0.94, 1.0], [1.0, 0.97, 0.90], s));
        set(&mut px, x, 4, mix([1.0, 0.86, 0.80], [1.0, 0.95, 0.90], s));
    }
    px
}

fn set(px: &mut [u8], x: u32, y: u32, c: [f32; 3]) {
    let i = ((y * RAMP_W + x) * 4) as usize;
    for k in 0..3 {
        px[i + k] = (c[k].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    }
}
