use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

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

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Color,
    Normal,
    Data,
}

pub struct Mips {
    pub w: u32,
    pub h: u32,
    pub levels: u32,
    pub format: wgpu::TextureFormat,
    pub data: Vec<u8>,
    pub cut: bool,
}

pub fn load_all(files: &[(PathBuf, Kind)], bc: bool) -> Vec<Option<Mips>> {
    // a fixed threshold keeps image sized buffers in mmap, so they go back to the system when
    // freed instead of staying in the arenas of the decoding threads
    unsafe { libc::mallopt(libc::M_MMAP_THRESHOLD, 1 << 20) };
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get());
    let next = AtomicUsize::new(0);
    let out: Vec<Mutex<Option<Mips>>> = files.iter().map(|_| Mutex::new(None)).collect();
    std::thread::scope(|sc| {
        for _ in 0..threads.min(files.len()) {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some((path, kind)) = files.get(i) else { break };
                match load(path, *kind, bc) {
                    Ok(m) => *out[i].lock().unwrap() = Some(m),
                    Err(e) => eprintln!("texture {}: {e}", path.display()),
                }
            });
        }
    });
    out.into_iter().map(|m| m.into_inner().unwrap()).collect()
}

fn load(path: &Path, kind: Kind, bc: bool) -> Result<Mips> {
    let cache = cache_path(path, kind, bc);
    if let Some(m) = cache.as_deref().and_then(read_cache) {
        return Ok(m);
    }
    let m = build(image::open(path)?.into_rgba8(), kind, bc);
    if let Some(c) = cache {
        if let Err(e) = write_cache(&c, &m) {
            eprintln!("texture cache {}: {e}", c.display());
        }
    }
    Ok(m)
}

pub fn build(img: image::RgbaImage, kind: Kind, bc: bool) -> Mips {
    let (w, h) = img.dimensions();
    let cut = img.pixels().any(|p| p[3] < 128);
    let alpha = img.pixels().any(|p| p[3] < 255);
    let (mut raw, levels) = chain(img);

    use wgpu::TextureFormat as F;
    // block formats need the top level to be whole blocks
    if !bc || w % 4 != 0 || h % 4 != 0 {
        let format = if kind == Kind::Color { F::Rgba8UnormSrgb } else { F::Rgba8Unorm };
        return Mips { w, h, levels, format, data: raw, cut };
    }
    let (fmt, format) = match kind {
        Kind::Color if alpha => (texpresso::Format::Bc3, F::Bc3RgbaUnormSrgb),
        Kind::Color => (texpresso::Format::Bc1, F::Bc1RgbaUnormSrgb),
        Kind::Normal => (texpresso::Format::Bc5, F::Bc5RgUnorm),
        Kind::Data => (texpresso::Format::Bc1, F::Bc1RgbaUnorm),
    };
    // BC1 turns alpha under 128 into transparent black, and these maps only use rgb
    if kind == Kind::Data {
        raw.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
    }
    let params = texpresso::Params { algorithm: texpresso::Algorithm::RangeFit, ..Default::default() };
    let mut data = Vec::new();
    let (mut cw, mut ch, mut at) = (w as usize, h as usize, 0);
    for _ in 0..levels {
        let start = data.len();
        data.resize(start + fmt.compressed_size(cw, ch), 0);
        fmt.compress(&raw[at..at + cw * ch * 4], cw, ch, params, &mut data[start..]);
        at += cw * ch * 4;
        (cw, ch) = ((cw / 2).max(1), (ch / 2).max(1));
    }
    Mips { w, h, levels, format, data, cut }
}

// 2x2 box filtered chain, all levels packed one after another
fn chain(img: image::RgbaImage) -> (Vec<u8>, u32) {
    let (w, h) = img.dimensions();
    let mut data = img.into_raw();
    let (mut cw, mut ch, mut at, mut levels) = (w, h, 0usize, 1);
    while cw > 1 || ch > 1 {
        let (nw, nh) = ((cw / 2).max(1), (ch / 2).max(1));
        let mut next = vec![0u8; (nw * nh * 4) as usize];
        {
            let src = &data[at..];
            for y in 0..nh {
                let (y0, y1) = ((y * 2).min(ch - 1), (y * 2 + 1).min(ch - 1));
                for x in 0..nw {
                    let (x0, x1) = ((x * 2).min(cw - 1), (x * 2 + 1).min(cw - 1));
                    let o = ((y * nw + x) * 4) as usize;
                    for k in 0..4 {
                        let px = |xx: u32, yy: u32| src[((yy * cw + xx) * 4) as usize + k] as u32;
                        next[o + k] = ((px(x0, y0) + px(x1, y0) + px(x0, y1) + px(x1, y1) + 2) / 4) as u8;
                    }
                }
            }
        }
        at = data.len();
        data.extend_from_slice(&next);
        (cw, ch) = (nw, nh);
        levels += 1;
    }
    (data, levels)
}

const FORMATS: [wgpu::TextureFormat; 6] = [
    wgpu::TextureFormat::Rgba8Unorm,
    wgpu::TextureFormat::Rgba8UnormSrgb,
    wgpu::TextureFormat::Bc1RgbaUnorm,
    wgpu::TextureFormat::Bc1RgbaUnormSrgb,
    wgpu::TextureFormat::Bc3RgbaUnormSrgb,
    wgpu::TextureFormat::Bc5RgUnorm,
];

// encoding takes seconds, so the result is kept per file, size, mtime and target format
fn cache_path(path: &Path, kind: Kind, bc: bool) -> Option<PathBuf> {
    let meta = std::fs::metadata(path).ok()?;
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    let mut hs = DefaultHasher::new();
    (path, meta.len(), meta.modified().ok(), kind, bc, 2u32).hash(&mut hs);
    Some(base.join("holy-wallpaper/tex").join(format!("{:016x}", hs.finish())))
}

fn read_cache(path: &Path) -> Option<Mips> {
    let b = std::fs::read(path).ok()?;
    let word = |i: usize| u32::from_le_bytes(b[i * 4..i * 4 + 4].try_into().unwrap());
    if b.len() < 18 || &b[..4] != b"HWT1" {
        return None;
    }
    let format = *FORMATS.get(b[16] as usize)?;
    Some(Mips { w: word(1), h: word(2), levels: word(3), format, cut: b[17] != 0, data: b[18..].to_vec() })
}

fn write_cache(path: &Path, m: &Mips) -> Result<()> {
    std::fs::create_dir_all(path.parent().unwrap())?;
    let mut b = Vec::with_capacity(m.data.len() + 18);
    b.extend_from_slice(b"HWT1");
    for v in [m.w, m.h, m.levels] {
        b.extend_from_slice(&v.to_le_bytes());
    }
    b.push(FORMATS.iter().position(|f| *f == m.format).unwrap() as u8);
    b.push(m.cut as u8);
    b.extend_from_slice(&m.data);
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, b)?;
    std::fs::rename(tmp, path)?;
    Ok(())
}
