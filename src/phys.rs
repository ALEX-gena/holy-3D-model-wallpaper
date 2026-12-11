use glam::{Mat4, Quat, Vec3};
use serde::Deserialize;

use crate::skel::{Pose, Skeleton};

#[derive(Deserialize, Clone, Copy)]
#[serde(default)]
pub struct PhysCfg {
    pub enabled: bool,
    // the rest pose already hangs down, so this only adds sag on top of it
    pub gravity: f32,
    pub drag: f32,
    // how strongly each family is pulled back to its rest shape
    pub hair: f32,
    pub skirt: f32,
    pub jacket: f32,
    pub cloth: f32,
}

impl Default for PhysCfg {
    fn default() -> Self {
        PhysCfg { enabled: true, gravity: 0.0, drag: 14.0, hair: 110.0, skirt: 80.0, jacket: 90.0, cloth: 45.0 }
    }
}

// bone name parts that put a bone into each swinging family
#[derive(Deserialize, Clone)]
#[serde(default)]
pub struct Groups {
    pub hair: Vec<String>,
    pub bangs: Vec<String>,
    pub skirt: Vec<String>,
    pub jacket: Vec<String>,
    pub cloth: Vec<String>,
}

impl Default for Groups {
    fn default() -> Self {
        let v = |s: &str| vec![s.to_string()];
        Groups { hair: v("Hair_"), bangs: v("Bangs_"), skirt: v("Skirt_"), jacket: v("Jacket_"), cloth: v("Cloth_") }
    }
}

struct Node {
    bone: usize,
    parent: Option<usize>,
    len: f32,
    rest_dir: Vec3,
    family: Family,
    tail: Vec3,
    prev: Vec3,
    ready: bool,
}

#[derive(Clone, Copy)]
enum Family {
    Hair,
    Bangs,
    Skirt,
    Jacket,
    Cloth,
}

pub struct Phys {
    nodes: Vec<Node>,
    g: Vec<Mat4>,
    head: Option<usize>,
    scale: f32,
}

fn family(name: &str, g: &Groups) -> Option<Family> {
    let has = |l: &[String]| l.iter().any(|p| !p.is_empty() && name.contains(p.as_str()));
    // bangs are listed before hair so a shared prefix still picks the narrower family
    if has(&g.bangs) {
        Some(Family::Bangs)
    } else if has(&g.hair) {
        Some(Family::Hair)
    } else if has(&g.skirt) {
        Some(Family::Skirt)
    } else if has(&g.jacket) {
        Some(Family::Jacket)
    } else if has(&g.cloth) {
        Some(Family::Cloth)
    } else {
        None
    }
}

impl Phys {
    pub fn new(skel: &Skeleton, groups: &Groups) -> Self {
        let n = skel.len();
        let fam: Vec<Option<Family>> = (0..n).map(|i| family(skel.name(i), groups)).collect();
        let depth = |mut i: usize| {
            let mut d = 0;
            while let Some(p) = skel.parent(i) {
                i = p;
                d += 1;
            }
            d
        };

        let mut nodes = Vec::new();
        for i in 0..n {
            let Some(f) = fam[i] else { continue };
            let child = (0..n).find(|&c| skel.parent(c) == Some(i) && fam[c].is_some());
            let (dir, len) = match child {
                Some(c) => {
                    let d = skel.rest(c) - skel.rest(i);
                    (d.normalize_or_zero(), d.length())
                }
                // the last bone of a chain swings on a virtual tail continuing the segment above it
                None => {
                    let d = skel.offset(i);
                    (d.normalize_or_zero(), d.length())
                }
            };
            if len < 0.05 || dir == Vec3::ZERO {
                continue;
            }
            nodes.push(Node { bone: i, parent: skel.parent(i), len, rest_dir: dir, family: f, tail: Vec3::ZERO, prev: Vec3::ZERO, ready: false });
        }
        nodes.sort_by_key(|nd| depth(nd.bone));
        let head = skel.find("頭");
        let scale = head.map_or(1.0, |h| skel.rest(h).y / 17.68);
        Phys { nodes, g: Vec::new(), head, scale }
    }

    pub fn reset(&mut self) {
        for nd in &mut self.nodes {
            nd.ready = false;
        }
    }

    // returns true while the cloth and hair are still swinging
    pub fn step(&mut self, skel: &Skeleton, pose: &mut Pose, dt: f32, cfg: &PhysCfg, flare: f32) -> bool {
        if !cfg.enabled || self.nodes.is_empty() {
            return false;
        }
        let dt = dt.clamp(0.0, 0.05);
        let subs = ((dt * 120.0).ceil() as usize).clamp(1, 6);
        let h = dt / subs as f32;
        let gravity = Vec3::new(0.0, -cfg.gravity, 0.0);

        skel.globals(pose, &mut self.g);
        // hair must not sink into the skull when the head turns or tilts
        let (hc, hr) = match self.head {
            Some(h) => (self.g[h].transform_point3(Vec3::new(0.0, 0.55 * self.scale, 0.0)), 1.3 * self.scale),
            None => (Vec3::ZERO, 0.0),
        };
        let mut moving = 0.0;
        for nd in &mut self.nodes {
            let gp = nd.parent.map_or(Mat4::IDENTITY, |p| self.g[p]);
            let rp = Quat::from_mat4(&gp);
            let head = gp.transform_point3(skel.offset(nd.bone));
            let rest_tail = head + rp * (nd.rest_dir * nd.len);
            if !nd.ready || dt == 0.0 {
                nd.tail = rest_tail;
                nd.prev = rest_tail;
                nd.ready = true;
            }
            // columns of the skirt and jacket are independent chains, so they only get a small swing
            let (k, limit, inertia) = match nd.family {
                Family::Hair => (cfg.hair, 0.4 + 0.3 * flare, 0.6 + 0.25 * flare),
                Family::Bangs => (cfg.hair * 2.0, 0.15, 0.5),
                Family::Skirt => (cfg.skirt, 0.035 + 0.035 * flare, 0.5 + 0.2 * flare),
                Family::Jacket => (cfg.jacket, 0.05 + 0.03 * flare, 0.5 + 0.2 * flare),
                Family::Cloth => (cfg.cloth, 0.25, 0.7),
            };
            for _ in 0..subs {
                let vel = (nd.tail - nd.prev) * (1.0 - cfg.drag * h).clamp(0.0, 1.0) * inertia;
                nd.prev = nd.tail;
                nd.tail += vel + (k * (rest_tail - nd.tail) + gravity) * h * h;
                let d = nd.tail - head;
                nd.tail = head + d.normalize_or_zero() * nd.len;
                if matches!(nd.family, Family::Hair | Family::Bangs) {
                    let o = nd.tail - hc;
                    if o.length() < hr {
                        let t = hc + o.normalize_or_zero() * hr;
                        nd.tail = head + (t - head).normalize_or_zero() * nd.len;
                    }
                }
            }
            moving += (nd.tail - nd.prev).length();

            let dir = (nd.tail - head).normalize_or_zero();
            let from = rp * nd.rest_dir;
            let mut delta = Quat::from_rotation_arc(from, dir);
            let (axis, angle) = delta.to_axis_angle();
            if angle > limit {
                delta = Quat::from_axis_angle(axis, limit);
                // the tail follows the clamped bone, otherwise it drifts away and snaps back late
                let clamped = head + delta * from * nd.len;
                nd.prev += clamped - nd.tail;
                nd.tail = clamped;
            }
            let rb = delta * rp;
            pose.rot[nd.bone] = rp.inverse() * rb;
            self.g[nd.bone] = Mat4::from_rotation_translation(rb, head);
        }
        moving / self.nodes.len() as f32 > 0.0005 * (dt / 0.016).max(1.0)
    }
}
