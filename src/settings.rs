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
    pub idle_fps: Option<u32>,
    pub touch: Option<bool>,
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
