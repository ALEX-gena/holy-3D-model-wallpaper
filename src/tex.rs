use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

// PMX paths use backslashes and the files on disk rarely match the case
pub fn find(dir: &Path, name: &str) -> Result<PathBuf> {
    let mut cur = dir.to_path_buf();
    for part in name.replace('\\', "/").split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        let found = std::fs::read_dir(&cur)?
            .filter_map(|e| e.ok())
            .find(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(part));
        match found {
            Some(e) => cur = e.path(),
            None => bail!("{name} not found"),
        }
    }
    Ok(cur)
}

#[derive(Default)]
pub struct Companions {
    pub normal: Option<PathBuf>,
    pub rmo: Option<PathBuf>,
    pub spec: Option<PathBuf>,
}

// names like c_AsteriaSSR01_slg_cloth1_d.png pair with normalmap/..._cloth1_n.png and ..._cloth1_rmo_*.png
fn key(s: &str) -> String {
    let s = s.to_lowercase();
    match s.find("slg_") {
        Some(i) => s[i + 4..].to_string(),
        None => s,
    }
}

pub fn companions(dir: &Path, base: &str) -> Companions {
    let mut out = Companions::default();
    let file = base.rsplit(['\\', '/']).next().unwrap_or(base).to_lowercase();
    let stem = file.rsplit_once('.').map_or(file.as_str(), |x| x.0);
    let stem = stem.strip_suffix("_da").or_else(|| stem.strip_suffix("_d")).unwrap_or(stem);
    let want = key(stem);

    let Ok(folder) = find(dir, "normalmap") else { return out };
    let Ok(entries) = std::fs::read_dir(folder) else { return out };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_lowercase();
        let stem = name.rsplit_once('.').map_or(name.as_str(), |x| x.0);
        let (head, slot) = if let Some(h) = stem.strip_suffix("_n") {
            (h, &mut out.normal)
        } else if let Some(i) = stem.find("_rmo") {
            (&stem[..i], &mut out.rmo)
        } else if let Some(h) = stem.strip_suffix("_spc") {
            (h, &mut out.spec)
        } else {
            continue;
        };
        if key(head) == want {
            *slot = Some(e.path());
        }
    }
    out
}
