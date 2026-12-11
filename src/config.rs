use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Config {
    pub model: String,
    #[serde(default = "default_transition")]
    pub transition: f32,
    #[serde(default = "default_idle_fps")]
    pub idle_fps: u32,
    #[serde(default = "default_msaa")]
    pub msaa: u32,
    #[serde(default = "default_pose")]
    pub default: String,
    #[serde(default)]
    pub poses: HashMap<String, HashMap<String, [f32; 3]>>,
    #[serde(default)]
    pub rules: Vec<Rule>,
    #[serde(skip)]
    pub dir: PathBuf,
}

#[derive(Deserialize)]
pub struct Rule {
    pub class: String,
    pub title: Option<String>,
    pub pose: String,
}

fn default_transition() -> f32 {
    0.5
}

fn default_idle_fps() -> u32 {
    10
}

fn default_msaa() -> u32 {
    4
}

fn default_pose() -> String {
    "idle".into()
}

impl Config {
    pub fn load() -> Result<Self> {
        let path = std::env::var_os("HOLY_CONFIG")
            .map(PathBuf::from)
            .or_else(|| {
                let home = std::env::var_os("HOME")?;
                let p = Path::new(&home).join(".config/holy-wallpaper/config.toml");
                p.exists().then_some(p)
            })
            .unwrap_or_else(|| "config.toml".into());
        let text = std::fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
        let mut cfg: Config = toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        cfg.dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        Ok(cfg)
    }

    pub fn model_path(&self) -> PathBuf {
        self.dir.join(&self.model)
    }

    pub fn pose_for(&self, class: &str, title: &str) -> &str {
        self.rules
            .iter()
            .find(|r| {
                r.class.eq_ignore_ascii_case(class)
                    && r.title.as_ref().is_none_or(|t| title.to_lowercase().contains(&t.to_lowercase()))
            })
            .map(|r| r.pose.as_str())
            .unwrap_or(&self.default)
    }
}
