use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::time::Instant;

use glam::{EulerRot, Mat4, Quat, Vec3};

use crate::config::Config;
use crate::gfx::Cam;
use crate::pmx;
use crate::skel::{Pose, Skeleton};

const KICK_LEN: f32 = 2.2;
const SPIN_LEN: f32 = 1.7;

// zero at both ends with a flat start and finish
fn smoother(p: f32) -> f32 {
    let p = p.clamp(0.0, 1.0);
    p * p * p * (p * (p * 6.0 - 15.0) + 10.0)
}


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
    duration: Cell<f32>,
    transition: f32,
    root: Option<usize>,
    t0: Instant,
    spine: Option<usize>,
    spine2: Option<usize>,
    hips: Option<usize>,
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
    spin: Cell<(Instant, f32)>,
    phys: RefCell<crate::phys::Phys>,
    legs: crate::legs::Legs,
    body: crate::body::Body,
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
            let mut moves = base.map(|b| b.moves.clone()).unwrap_or_default();
            moves.extend(def.moves.iter().map(|(k, v)| (k.clone(), *v)));
            for (bone, v) in &moves {
                match skel.find(bone) {
                    Some(i) => p.pos[i] = Vec3::from(*v),
                    None => eprintln!("pose {name}: unknown bone {bone}"),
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
            root: skel.find("全ての親"),
            blink: morphs.iter().position(|m| m.name == "まばたき"),
            faces,
            face_from: face.clone(),
            face_to: face,
            spine: skel.find("上半身"),
            spine2: skel.find("上半身2"),
            hips: skel.find("下半身"),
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
            spin: Cell::new((ago, 0.0)),
            phys: RefCell::new(phys),
            legs: crate::legs::Legs::new(&skel),
            body: crate::body::Body::new(&skel),
            phys_cfg: Cell::new(cfg.physics),
            phys_at: Cell::new(now),
            skel,
            poses,
            from: to.clone(),
            to,
            start: ago,
            kick: ago,
            duration: Cell::new(cfg.transition),
            transition: cfg.transition,
            t0: now,
        }
    }

    pub fn go(&mut self, name: &str, cur: &Pose) {
        self.go_for(name, cur, self.transition);
    }

    pub fn go_for(&mut self, name: &str, cur: &Pose, secs: f32) {
        let Some(target) = self.poses.get(name) else {
            eprintln!("no pose named {name}");
            return;
        };
        self.duration.set(secs);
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
        let p = ((now - self.start).as_secs_f32() / self.duration.get()).clamp(0.0, 1.0);
        let e = ease_out_back(p);
        let mut out = self.from.clone();
        for i in 0..out.rot.len() {
            if self.from.rot[i] != self.to.rot[i] {
                out.rot[i] = self.from.rot[i].slerp(self.to.rot[i], e);
            }
            if self.from.pos[i] != self.to.pos[i] {
                out.pos[i] = self.from.pos[i].lerp(self.to.pos[i], e);
            }
        }
        out
    }

    fn face_at(&self, now: Instant) -> Vec<f32> {
        let p = ((now - self.start).as_secs_f32() / (self.duration.get() * 1.2)).clamp(0.0, 1.0);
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

        // weight slowly moves from one leg to the other, the feet stay put
        let ws = (t * TAU / 6.5).sin();
        add(&mut pose, self.hips, [0.0, 0.0, 2.4 * ws]);
        add(&mut pose, self.spine, [0.0, 2.0 * (t * TAU / 9.0).sin(), -1.8 * ws]);
        add(&mut pose, self.spine2, [0.0, 0.0, -0.9 * ws]);
        add(&mut pose, self.head, [0.0, 0.0, 1.0 * ws]);
        if let Some(i) = self.center {
            pose.pos[i].x += 0.17 * ws;
        }

        // damped bounce right after a switch
        let decay = (-3.0 * k).exp();
        let wave = (k * TAU * 1.6).sin() * decay;
        add(&mut pose, self.spine, [5.0 * wave, 0.0, 0.0]);
        add(&mut pose, self.head, [-8.0 * wave, 0.0, 0.0]);
        // a full turn on the spot when the desktop changes
        let (since, dir) = self.spin.get();
        let sk = (now - since).as_secs_f32();
        let sp = sk / SPIN_LEN;
        let mut hop = 0.0;
        if (0.0..1.0).contains(&sp) {
            let angle = dir * TAU * smoother(sp);
            if let Some(i) = self.root {
                pose.rot[i] *= Quat::from_rotation_y(angle);
            }
            let lift = (sp * std::f32::consts::PI).sin();
            hop = 0.9 * lift * lift;
            add(&mut pose, self.arm_l, [0.0, 0.0, 28.0 * lift]);
            add(&mut pose, self.arm_r, [0.0, 0.0, -28.0 * lift]);
            add(&mut pose, self.spine, [0.0, 0.0, -dir * 4.0 * lift]);
        }
        if let Some(i) = self.center {
            pose.pos[i] += Vec3::new(0.0, 0.25 * (k * TAU * 2.0).sin() * (-4.0 * k).exp() + hop, 0.0);
        }

        let looking = self.apply_look(&mut pose, now);
        self.body.resolve(&self.skel, &mut pose);
        self.legs.solve(&self.skel, &mut pose, hop);

        let dt = (now - self.phys_at.replace(now)).as_secs_f32();
        let swinging = self.phys.borrow_mut().step(&self.skel, &mut pose, dt, &self.phys_cfg.get());

        self.skel.skin(&pose, out);
        (now - self.start).as_secs_f32() < self.duration.get() * 1.2 || k < KICK_LEN || sk < SPIN_LEN + 1.0 || self.blink_at(now) > 0.0 || looking || swinging
    }

    pub fn set_look_limits(&self, l: crate::config::Look) {
        self.look.set(l);
    }

    pub fn spin(&self, dir: f32) {
        self.spin.set((Instant::now(), if dir < 0.0 { -1.0 } else { 1.0 }));
    }

    // pulls back and leans into the turn, then pushes in once as it lands
    pub fn camera(&self, now: Instant) -> Cam {
        let (since, dir) = self.spin.get();
        let sk = (now - since).as_secs_f32();
        let p = sk / SPIN_LEN;
        let mut c = Cam { zoom: 1.0, x: 0.0, y: 0.0, roll: 0.0 };
        if (0.0..1.0).contains(&p) {
            let b = (p * std::f32::consts::PI).sin();
            c.zoom = 1.0 - 0.16 * b;
            c.roll = dir * 0.075 * b;
            c.x = dir * 0.03 * b;
            c.y = 0.015 * b;
        } else if p >= 1.0 {
            let t = sk - SPIN_LEN;
            let d = (-3.5 * t).exp();
            c.zoom = 1.0 + 0.06 * d;
            c.roll = -dir * 0.02 * d * (t * 7.0).sin();
        } else {
            let k = (now - self.kick).as_secs_f32();
            c.zoom = 1.0 + 0.025 * (-4.0 * k).exp();
        }
        c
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
