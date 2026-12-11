use glam::{Mat4, Quat, Vec3};

use crate::pmx;

pub struct Skeleton {
    names: Vec<String>,
    rest: Vec<Vec3>,
    parent: Vec<i32>,
    // (source bone, weight) for rotation and translation inheritance
    inherit_rot: Vec<Option<(usize, f32)>>,
    inherit_move: Vec<Option<(usize, f32)>>,
    // transform order: layer first, then index
    order: Vec<usize>,
    // parents before children
    topo: Vec<usize>,
}

#[derive(Clone)]
pub struct Pose {
    pub rot: Vec<Quat>,
    pub pos: Vec<Vec3>,
}

impl Pose {
    pub fn new(n: usize) -> Self {
        Self { rot: vec![Quat::IDENTITY; n], pos: vec![Vec3::ZERO; n] }
    }
}

impl Skeleton {
    pub fn new(bones: &[pmx::Bone]) -> Self {
        let n = bones.len();
        let inh = |b: &pmx::Bone, bit: u16| match b.inherit {
            Some((src, w)) if b.flags & bit != 0 && src >= 0 && (src as usize) < n => Some((src as usize, w)),
            _ => None,
        };

        // skirt bones hang from the chest in the file; they belong to the hips
        let mut bones = bones.to_vec();
        if let Some(hips) = bones.iter().position(|b| b.name == "下半身") {
            let chest = bones.iter().position(|b| b.name == "上半身2").map(|i| i as i32);
            for b in bones.iter_mut() {
                if b.name.starts_with("Skirt_") && Some(b.parent) == chest {
                    b.parent = hips as i32;
                }
            }
        }
        let bones = &bones[..];

        let depth: Vec<usize> = (0..n)
            .map(|mut i| {
                let mut d = 0;
                while bones[i].parent >= 0 && d < n {
                    i = bones[i].parent as usize;
                    d += 1;
                }
                d
            })
            .collect();
        let mut topo: Vec<usize> = (0..n).collect();
        topo.sort_by_key(|&i| depth[i]);
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&i| (bones[i].layer, i));

        Self {
            names: bones.iter().map(|b| b.name.clone()).collect(),
            rest: bones.iter().map(|b| Vec3::from(b.pos)).collect(),
            parent: bones.iter().map(|b| b.parent).collect(),
            inherit_rot: bones.iter().map(|b| inh(b, 0x100)).collect(),
            inherit_move: bones.iter().map(|b| inh(b, 0x200)).collect(),
            order,
            topo,
        }
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn find(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name)
    }

    pub fn name(&self, i: usize) -> &str {
        &self.names[i]
    }

    pub fn rest(&self, i: usize) -> Vec3 {
        self.rest[i]
    }

    pub fn parent(&self, i: usize) -> Option<usize> {
        (self.parent[i] >= 0).then(|| self.parent[i] as usize)
    }

    // offset of a bone from its parent in the rest pose
    pub fn offset(&self, i: usize) -> Vec3 {
        match self.parent[i] {
            p if p >= 0 => self.rest[i] - self.rest[p as usize],
            _ => self.rest[i],
        }
    }

    pub fn skin(&self, pose: &Pose, out: &mut Vec<Mat4>) {
        let mut global = Vec::new();
        self.globals(pose, &mut global);
        out.clear();
        out.extend((0..self.len()).map(|i| global[i] * Mat4::from_translation(-self.rest[i])));
    }

    pub fn globals(&self, pose: &Pose, global: &mut Vec<Mat4>) {
        let n = self.len();
        let mut rot = pose.rot.clone();
        let mut pos = pose.pos.clone();

        for &i in &self.order {
            if let Some((src, w)) = self.inherit_rot[i] {
                let q = if w >= 0.0 {
                    Quat::IDENTITY.slerp(rot[src], w)
                } else {
                    Quat::IDENTITY.slerp(rot[src].conjugate(), -w)
                };
                rot[i] = pose.rot[i] * q;
            }
            if let Some((src, w)) = self.inherit_move[i] {
                pos[i] = pose.pos[i] + pos[src] * w;
            }
        }

        global.clear();
        global.resize(n, Mat4::IDENTITY);
        for &i in &self.topo {
            let offset = match self.parent[i] {
                p if p >= 0 => self.rest[i] - self.rest[p as usize],
                _ => self.rest[i],
            };
            let local = Mat4::from_rotation_translation(rot[i], offset + pos[i]);
            global[i] = match self.parent[i] {
                p if p >= 0 => global[p as usize] * local,
                _ => local,
            };
        }
    }
}
