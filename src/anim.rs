use std::collections::HashMap;
use std::f32::consts::TAU;
use std::time::Instant;

use glam::{EulerRot, Mat4, Quat, Vec3};

use crate::config::Config;
use crate::pmx;
use crate::skel::{Pose, Skeleton};

const KICK_LEN: f32 = 2.2;

pub struct Anim {
    skel: Skeleton,
    poses: HashMap<String, Pose>,
    from: Pose,
    to: Pose,
    start: Instant,
    kick: Instant,
    duration: f32,
    t0: Instant,
    spine: Option<usize>,
    spine2: Option<usize>,
    head: Option<usize>,
    center: Option<usize>,
    arm_l: Option<usize>,
    arm_r: Option<usize>,
}

fn euler(d: [f32; 3]) -> Quat {
    Quat::from_euler(EulerRot::YXZ, d[1].to_radians(), d[0].to_radians(), d[2].to_radians())
}

fn ease_out_back(p: f32) -> f32 {
    let c1 = 1.5;
    let q = p - 1.0;
    1.0 + (c1 + 1.0) * q * q * q + c1 * q * q
}

impl Anim {
    pub fn new(bones: &[pmx::Bone], cfg: &Config) -> Self {
        let skel = Skeleton::new(bones);
        let n = skel.len();
        let mut poses = HashMap::new();
        for (name, def) in &cfg.poses {
            let mut p = Pose::new(n);
            for (bone, deg) in def {
                match skel.find(bone) {
                    Some(i) => p.rot[i] = euler(*deg),
                    None => eprintln!("pose {name}: unknown bone {bone}"),
                }
            }
            poses.insert(name.clone(), p);
        }
        let rest = Pose::new(n);
        let to = cfg.default.names().first().and_then(|n| poses.get(n)).cloned().unwrap_or_else(|| rest.clone());
        let now = Instant::now();
        let ago = now - std::time::Duration::from_secs(60);
        Self {
            spine: skel.find("上半身"),
            spine2: skel.find("上半身2"),
            head: skel.find("頭"),
            center: skel.find("センター"),
            arm_l: skel.find("左腕"),
            arm_r: skel.find("右腕"),
            skel,
            poses,
            from: to.clone(),
            to,
            start: ago,
            kick: ago,
            duration: cfg.transition,
            t0: now,
        }
    }

    pub fn go(&mut self, name: &str, cur: &Pose) {
        let Some(target) = self.poses.get(name) else {
            eprintln!("no pose named {name}");
            return;
        };
        self.from = cur.clone();
        self.to = target.clone();
        let now = Instant::now();
        self.start = now;
        self.kick = now;
    }

    pub fn pose(&self, now: Instant) -> Pose {
        let p = ((now - self.start).as_secs_f32() / self.duration).clamp(0.0, 1.0);
        let e = ease_out_back(p);
        let mut out = self.from.clone();
        for i in 0..out.rot.len() {
            if self.from.rot[i] != self.to.rot[i] {
                out.rot[i] = self.from.rot[i].slerp(self.to.rot[i], e);
            }
        }
        out
    }

    // returns true while something is moving fast enough to need a high frame rate
    pub fn update(&self, now: Instant, out: &mut Vec<Mat4>) -> bool {
        let mut pose = self.pose(now);
        let t = (now - self.t0).as_secs_f32();
        let k = (now - self.kick).as_secs_f32();

        let add = |pose: &mut Pose, bone: Option<usize>, d: [f32; 3]| {
            if let Some(i) = bone {
                pose.rot[i] *= euler(d);
            }
        };

        // slow breathing and drift
        let breath = (t * TAU / 4.2).sin();
        add(&mut pose, self.spine, [0.6 * breath, 0.0, 0.0]);
        add(&mut pose, self.spine2, [0.4 * (t * TAU / 4.2 + 0.5).sin(), 0.0, 0.0]);
        add(&mut pose, self.head, [0.5 * (t * TAU / 5.3).sin(), 1.2 * (t * TAU / 7.0).sin(), 0.0]);
        let sway = 0.8 * (t * TAU / 4.2 + 1.0).sin();
        add(&mut pose, self.arm_l, [0.0, 0.0, sway]);
        add(&mut pose, self.arm_r, [0.0, 0.0, -sway]);

        // damped bounce right after a switch
        let decay = (-3.0 * k).exp();
        let wave = (k * TAU * 1.6).sin() * decay;
        add(&mut pose, self.spine, [5.0 * wave, 0.0, 0.0]);
        add(&mut pose, self.head, [-8.0 * wave, 0.0, 0.0]);
        if let Some(i) = self.center {
            pose.pos[i] = Vec3::new(0.0, 0.25 * (k * TAU * 2.0).sin() * (-4.0 * k).exp(), 0.0);
        }

        self.skel.skin(&pose, out);
        (now - self.start).as_secs_f32() < self.duration || k < KICK_LEN
    }

    pub fn current(&self, now: Instant) -> Pose {
        self.pose(now)
    }

    pub fn skeleton(&self) -> &Skeleton {
        &self.skel
    }

    pub fn has_pose(&self, name: &str) -> bool {
        self.poses.contains_key(name)
    }

    pub fn snap(&mut self, name: &str) {
        if let Some(p) = self.poses.get(name) {
            self.from = p.clone();
            self.to = p.clone();
        }
    }
}
