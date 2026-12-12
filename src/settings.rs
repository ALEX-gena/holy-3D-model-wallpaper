use std::path::PathBuf;
use std::time::SystemTime;

use serde::Deserialize;

use crate::config::{Look, Order};

// values the settings app changes; config.toml stays the hand-written part
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Settings {
    pub view: ViewSettings,
    pub look: Option<Look>,
    pub order: Option<Order>,
    #[serde(alias = "idle_fps")]
    pub fps: Option<u32>,
    pub sleep_after: Option<f32>,
    pub sleep_fps: Option<u32>,
    pub look_fps: Option<u32>,
    pub model: Option<String>,
    pub touch: Option<bool>,
    // a pose to stay in; automatic changes are ignored while it is set
    pub hold: Option<String>,
    pub fix_camera: Option<bool>,
    pub play: Option<Play>,
}

// a pose picked in the settings app; n changes with every press so the same pose can be played twice
#[derive(Deserialize, Clone)]
pub struct Play {
    pub pose: String,
    pub n: i64,
}

#[derive(Deserialize)]
#[serde(default)]
pub struct ViewSettings {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
}

impl Default for ViewSettings {
    fn default() -> Self {
        ViewSettings { x: 0.0, y: 0.0, zoom: 1.0 }
    }
}

pub fn path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?;
    Some(base.join("holy-wallpaper/settings.json"))
}

pub struct Watch {
    path: PathBuf,
    seen: Option<SystemTime>,
}

impl Watch {
    pub fn new() -> Option<Self> {
        Some(Watch { path: path()?, seen: None })
    }

    // returns the settings only when the file changed since the last call
    pub fn poll(&mut self) -> Option<Settings> {
        let m = std::fs::metadata(&self.path).and_then(|m| m.modified()).ok()?;
        if self.seen == Some(m) {
            return None;
        }
        self.seen = Some(m);
        match serde_json::from_slice(&std::fs::read(&self.path).ok()?) {
            Ok(s) => Some(s),
            Err(e) => {
                eprintln!("settings.json: {e}");
                None
            }
        }
    }
}

// the settings app lists these as buttons
pub fn write_poses(names: &[String]) {
    let Some(dir) = path().and_then(|p| p.parent().map(|d| d.to_path_buf())) else { return };
    let list = names.iter().map(|n| format!("{n:?}")).collect::<Vec<_>>().join(",");
    let _ = std::fs::write(dir.join("poses.json"), format!("{{\"poses\":[{list}]}}"));
}

pub fn chosen_model() -> Option<String> {
    let s: Settings = serde_json::from_slice(&std::fs::read(path()?).ok()?).ok()?;
    s.model.filter(|m| std::path::Path::new(m).exists())
}

fn cache_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".cache")))?;
    Some(base.join("holy-wallpaper/thumbs"))
}

fn find_models(dir: &std::path::Path, depth: u32, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() && depth > 0 {
            find_models(&p, depth - 1, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("pmx")) {
            out.push(p);
        }
    }
}

// the settings app reads models.json; previews are rendered in the background by this same binary
pub fn publish_models(dirs: &[PathBuf], current: &std::path::Path) {
    let current = current.to_path_buf();
    let (Some(conf), Some(cache)) = (path().and_then(|p| p.parent().map(|d| d.to_path_buf())), cache_dir()) else { return };
    let mut found = Vec::new();
    for d in dirs {
        find_models(d, 3, &mut found);
    }
    found.sort();
    let _ = std::fs::create_dir_all(&cache);
    let items: Vec<(String, PathBuf, PathBuf)> = found
        .into_iter()
        .map(|m| {
            let key = m.to_string_lossy().bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
            let name = m.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let thumb = cache.join(format!("{key:016x}.png"));
            (name, m, thumb)
        })
        .collect();
    let write = move |items: &[(String, PathBuf, PathBuf)]| {
        let list: Vec<serde_json::Value> = items
            .iter()
            .map(|(n, m, t)| serde_json::json!({"name": n, "path": m, "thumb": t.exists().then_some(t)}))
            .collect();
        let _ = std::fs::write(conf.join("models.json"), serde_json::json!({ "current": current, "models": list }).to_string());
    };
    write(&items);
    if items.iter().all(|i| i.2.exists()) {
        return;
    }
    std::thread::spawn(move || {
        let Ok(exe) = std::env::current_exe() else { return };
        for (_, m, t) in &items {
            if !t.exists() {
                let _ = std::process::Command::new("nice").args(["-n", "19"]).arg(&exe).arg("thumb").arg(m).arg(t).status();
                write(&items);
            }
        }
    });
}
