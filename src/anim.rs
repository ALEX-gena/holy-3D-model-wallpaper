use std::cell::{Cell, RefCell};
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
    faces: HashMap<String, Vec<f32>>,
    face_from: Vec<f32>,
    face_to: Vec<f32>,
    blink: Option<usize>,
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
    eyes: Option<usize>,
    neck: Option<usize>,
    look: Cell<crate::config::Look>,
    look_target: Cell<[f32; 2]>,
    // eye x, eye y, head x, head y
    look_cur: Cell<[f32; 4]>,
    look_at: Cell<Instant>,
    slide: Cell<(Instant, f32)>,
    phys: RefCell<crate::phys::Phys>,
    phys_cfg: Cell<crate::phys::PhysCfg>,
    phys_at: Cell<Instant>,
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
    pub fn new(bones: &[pmx::Bone], morphs: &[pmx::Morph], cfg: &Config) -> Self {
        let skel = Skeleton::new(bones);
        let n = skel.len();
        let mut poses = HashMap::new();
        let mut faces = HashMap::new();
        let base = cfg.base.as_ref().and_then(|b| cfg.poses.get(b));
        for (name, def) in &cfg.poses {
            let mut p = Pose::new(n);
            let mut f = vec![0.0; morphs.len()];
            // a pose only lists what differs from the base pose
            let mut bones = base.map(|b| b.bones.clone()).unwrap_or_default();
            bones.extend(def.bones.iter().map(|(k, v)| (k.clone(), *v)));
            let mut face = base.map(|b| b.face.clone()).unwrap_or_default();
            face.extend(def.face.iter().map(|(k, v)| (k.clone(), *v)));
            for (morph, w) in &face {
                match morphs.iter().position(|m| m.name == *morph) {
                    Some(i) => f[i] = *w,
                    None => eprintln!("pose {name}: unknown morph {morph}"),
                }
            }
            faces.insert(name.clone(), f);
            for (bone, deg) in &bones {
                match skel.find(bone) {
                    Some(i) => p.rot[i] = euler(*deg),
                    None => eprintln!("pose {name}: unknown bone {bone}"),
                }
            }
            poses.insert(name.clone(), p);
        }
        let rest = Pose::new(n);
        let to = cfg.default.names().first().and_then(|n| poses.get(n)).cloned().unwrap_or_else(|| rest.clone());
        let phys = crate::phys::Phys::new(&skel);
        let first = cfg.default.names().first();
        let face = first.and_then(|n| faces.get(n)).cloned().unwrap_or_else(|| vec![0.0; morphs.len()]);
        let now = Instant::now();
        let ago = now - std::time::Duration::from_secs(60);
        Self {
            blink: morphs.iter().position(|m| m.name == "まばたき"),
            faces,
            face_from: face.clone(),
            face_to: face,
            spine: skel.find("上半身"),
            spine2: skel.find("上半身2"),
            head: skel.find("頭"),
            center: skel.find("センター"),
            arm_l: skel.find("左腕"),
            arm_r: skel.find("右腕"),
            eyes: skel.find("両目"),
            neck: skel.find("首"),
            look: Cell::new(cfg.look),
            look_target: Cell::new([0.0; 2]),
            look_cur: Cell::new([0.0; 4]),
            look_at: Cell::new(now),
            slide: Cell::new((ago, 0.0)),
            phys: RefCell::new(phys),
            phys_cfg: Cell::new(cfg.physics),
            phys_at: Cell::new(now),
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
        self.face_from = self.face_at(Instant::now());
        if let Some(f) = self.faces.get(name) {
            self.face_to = f.clone();
        }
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

    fn face_at(&self, now: Instant) -> Vec<f32> {
        let p = ((now - self.start).as_secs_f32() / (self.duration * 1.2)).clamp(0.0, 1.0);
        let e = p * p * (3.0 - 2.0 * p);
        self.face_from.iter().zip(&self.face_to).map(|(a, b)| a + (b - a) * e).collect()
    }

    // morph weights for this frame, with an occasional blink on top
    pub fn weights(&self, now: Instant) -> Vec<f32> {
        let mut w = self.face_at(now);
        if let (Some(i), true) = (self.blink, !w.is_empty()) {
            w[i] = w[i].max(self.blink_at(now));
        }
        w
    }

    fn blink_at(&self, now: Instant) -> f32 {
        let t = (now - self.t0).as_secs_f32();
        let x = (t % 4.7) / 0.18;
        if x < 1.0 { 1.0 - (2.0 * x - 1.0).abs() } else { 0.0 }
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
        // the desktop slides sideways and drags her along for a moment
        let (since, dir) = self.slide.get();
        let sk = (now - since).as_secs_f32();
        let sd = (-2.6 * sk).exp();
        let sway = (sk * TAU * 0.8).sin() * sd;
        add(&mut pose, self.head, [0.0, -dir * 14.0 * sway, 0.0]);
        add(&mut pose, self.spine, [0.0, 0.0, -dir * 5.0 * sway]);
        if let Some(i) = self.center {
            pose.pos[i] = Vec3::new(-dir * 1.6 * sway, 0.25 * (k * TAU * 2.0).sin() * (-4.0 * k).exp(), 0.0);
        }

        let looking = self.apply_look(&mut pose, now);

        let dt = (now - self.phys_at.replace(now)).as_secs_f32();
        let swinging = self.phys.borrow_mut().step(&self.skel, &mut pose, dt, &self.phys_cfg.get());

        self.skel.skin(&pose, out);
        (now - self.start).as_secs_f32() < self.duration * 1.2 || k < KICK_LEN || sk < 2.5 || self.blink_at(now) > 0.0 || looking || swinging
    }

    pub fn set_look_limits(&self, l: crate::config::Look) {
        self.look.set(l);
    }

    pub fn slide(&self, dir: f32) {
        self.slide.set((Instant::now(), dir));
    }

    // x and y are -1..1, positive to the right and downwards
    pub fn look_at(&self, x: f32, y: f32) {
        self.look_target.set([x.clamp(-1.0, 1.0), y.clamp(-1.0, 1.0)]);
    }

    fn apply_look(&self, pose: &mut Pose, now: Instant) -> bool {
        let l = self.look.get();
        if !l.enabled {
            return false;
        }
        let dt = (now - self.look_at.replace(now)).as_secs_f32().clamp(0.0, 0.25);
        let t = self.look_target.get();
        let mut c = self.look_cur.get();
        let ke = 1.0 - (-l.eye_speed * dt).exp();
        let kh = 1.0 - (-l.head_speed * dt).exp();
        for i in 0..2 {
            c[i] += (t[i] - c[i]) * ke;
            c[2 + i] += (t[i] - c[2 + i]) * kh;
        }
        self.look_cur.set(c);

        // pitch is negative when nodding down
        let rot = |p: &mut Pose, bone: Option<usize>, lim: [f32; 2], x: f32, y: f32| {
            if let Some(i) = bone {
                p.rot[i] *= euler([-y * lim[1], -x * lim[0], 0.0]);
            }
        };
        rot(pose, self.eyes, l.eye, c[0], c[1]);
        rot(pose, self.head, l.head, c[2], c[3]);
        rot(pose, self.neck, l.neck, c[2], c[3]);
        (0..2).any(|i| (t[i] - c[i]).abs() > 0.004 || (t[i] - c[2 + i]).abs() > 0.004)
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
