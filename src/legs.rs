use glam::{Mat4, Quat, Vec3};

use crate::skel::{Pose, Skeleton};

struct Leg {
    hip: usize,
    knee: usize,
    ankle: usize,
    dir1: Vec3,
    dir2: Vec3,
    len1: f32,
    len2: f32,
}

// keeps both feet where they stand while the body above moves
pub struct Legs {
    legs: Vec<Leg>,
    root: Option<usize>,
}

impl Legs {
    pub fn new(skel: &Skeleton) -> Self {
        let mut legs = Vec::new();
        for side in ["左", "右"] {
            let find = |n: &str| skel.find(&format!("{side}{n}"));
            let (Some(hip), Some(knee), Some(ankle)) = (find("足"), find("ひざ"), find("足首")) else {
                continue;
            };
            let d1 = skel.rest(knee) - skel.rest(hip);
            let d2 = skel.rest(ankle) - skel.rest(knee);
            legs.push(Leg { hip, knee, ankle, dir1: d1.normalize(), dir2: d2.normalize(), len1: d1.length(), len2: d2.length() });
        }
        Legs { legs, root: skel.find("全ての親") }
    }

    // pose.pos of an ankle is read as an offset of its foot from the standing spot and is then cleared
    // g may come from before the arms were moved, they do not affect the legs
    pub fn solve(&self, skel: &Skeleton, pose: &mut Pose, lift: f32, g: &mut Vec<Mat4>) {
        if self.legs.is_empty() {
            return;
        }
        if g.is_empty() {
            skel.globals(pose, g);
        }
        let root = self.root.map_or(Mat4::IDENTITY, |r| g[r]);
        let root_rot = Quat::from_mat4(&root);

        for leg in &self.legs {
            let offset = std::mem::take(&mut pose.pos[leg.ankle]);
            let target = root.transform_point3(skel.rest(leg.ankle)) + root_rot * offset + Vec3::new(0.0, lift, 0.0);

            let hip_g = g[leg.hip];
            let h = hip_g.transform_point3(Vec3::ZERO);
            let parent_rot = skel.parent(leg.hip).map_or(Quat::IDENTITY, |p| Quat::from_mat4(&g[p]));

            let to = target - h;
            let max = leg.len1 + leg.len2 - 0.01;
            let d = to.length().clamp(0.05, max);
            let u = to.normalize_or_zero();
            let a = (leg.len1 * leg.len1 - leg.len2 * leg.len2 + d * d) / (2.0 * d);
            let height = (leg.len1 * leg.len1 - a * a).max(0.0).sqrt();
            // the knee bends towards the front of the body
            let pole = root_rot * Vec3::new(0.0, 0.0, -1.0);
            let side = (pole - u * pole.dot(u)).normalize_or_zero();
            let knee = h + u * a + side * height;
            let end = h + u * d;

            let cur = Quat::from_mat4(&hip_g);
            let hip_rot = Quat::from_rotation_arc(cur * leg.dir1, (knee - h).normalize_or_zero()) * cur;
            pose.rot[leg.hip] = parent_rot.inverse() * hip_rot;

            let knee_cur = hip_rot * pose.rot[leg.knee];
            let knee_rot = Quat::from_rotation_arc(knee_cur * leg.dir2, (end - knee).normalize_or_zero()) * knee_cur;
            pose.rot[leg.knee] = hip_rot.inverse() * knee_rot;

            // shoes stay flat on the floor
            pose.rot[leg.ankle] = knee_rot.inverse() * root_rot;
        }
    }
}
