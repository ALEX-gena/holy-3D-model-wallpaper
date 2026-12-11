use glam::{Mat4, Quat, Vec3};

use crate::skel::{Pose, Skeleton};

struct Arm {
    shoulder: usize,
    elbow: usize,
    wrist: usize,
}

// Pushes elbows and hands out of the torso and skirt, which are approximated by elliptic columns.
pub struct Body {
    arms: Vec<Arm>,
    scale: f32,
    width: f32,
}

// y range, half width, half depth (model units of the 19 unit tall model)
const COLUMNS: [(f32, f32, f32, f32); 2] = [(9.4, 14.3, 2.3, 1.75), (14.3, 16.6, 1.7, 1.25)];
const AXIS_Z: f32 = -0.3;
const MARGIN: f32 = 0.3;

impl Body {
    pub fn new(skel: &Skeleton, width: f32) -> Self {
        let mut arms = Vec::new();
        for side in ["左", "右"] {
            let find = |n: &str| skel.find(&format!("{side}{n}"));
            if let (Some(shoulder), Some(elbow), Some(wrist)) = (find("腕"), find("ひじ"), find("手首")) {
                arms.push(Arm { shoulder, elbow, wrist });
            }
        }
        let scale = skel.find("頭").map_or(1.0, |h| skel.rest(h).y / 17.68);
        Body { arms, scale, width }
    }

    fn push_out(&self, p: Vec3) -> Option<Vec3> {
        let s = self.scale;
        for &(y0, y1, a, b) in &COLUMNS {
            if p.y < y0 * s || p.y >= y1 * s {
                continue;
            }
            let (a, b) = (a * s * self.width + MARGIN * s, b * s * self.width + MARGIN * s);
            let (x, z) = (p.x, p.z - AXIS_Z * s);
            let d = ((x / a).powi(2) + (z / b).powi(2)).sqrt();
            if d < 1.0 {
                // a point exactly on the axis goes to the front
                let (ux, uz) = if d < 1e-4 { (0.0, -1.0) } else { (x / a / d, z / b / d) };
                let target = Vec3::new(ux * a, p.y, uz * b + AXIS_Z * s);
                return Some(target - p);
            }
        }
        None
    }

    // afterwards g holds transforms that are right for every bone outside the arms, or nothing
    pub fn resolve(&self, skel: &Skeleton, pose: &mut Pose, g: &mut Vec<Mat4>) {
        g.clear();
        let mut stale = true;
        for _ in 0..3 {
            let mut moved = false;
            for arm in &self.arms {
                // (bone to rotate, point to move)
                for (bone, pivot, point) in [
                    (arm.shoulder, arm.shoulder, arm.elbow),
                    (arm.elbow, arm.elbow, arm.wrist),
                    (arm.shoulder, arm.shoulder, arm.wrist),
                ] {
                    if stale {
                        skel.globals(pose, g);
                        stale = false;
                    }
                    let c = g[pivot].transform_point3(Vec3::ZERO);
                    let mut p = g[point].transform_point3(Vec3::ZERO);
                    if point == arm.wrist {
                        // the hand extends beyond the wrist
                        let e = g[arm.elbow].transform_point3(Vec3::ZERO);
                        p += (p - e).normalize_or_zero() * 0.6 * self.scale;
                    }
                    let Some(delta) = self.push_out(p) else { continue };
                    let v = p - c;
                    let w = p + delta - c;
                    if v.length() < 1e-3 || w.length() < 1e-3 {
                        continue;
                    }
                    let q = Quat::from_rotation_arc(v.normalize(), w.normalize());
                    let rp = skel.parent(bone).map_or(Quat::IDENTITY, |par| Quat::from_mat4(&g[par]));
                    pose.rot[bone] = rp.inverse() * q * rp * pose.rot[bone];
                    moved = true;
                    stale = true;
                }
            }
            if !moved {
                break;
            }
        }
    }
}
