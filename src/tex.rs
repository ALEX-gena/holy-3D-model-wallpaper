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
