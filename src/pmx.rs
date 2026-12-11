use anyhow::{Result, bail, ensure};

pub struct Model {
    pub name: String,
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub textures: Vec<String>,
    pub materials: Vec<Material>,
    pub bones: Vec<Bone>,
    pub morphs: Vec<Morph>,
}

pub struct Morph {
    pub name: String,
    pub kind: MorphKind,
}

pub enum MorphKind {
    Vertex(Vec<(u32, [f32; 3])>),
    Group(Vec<(i32, f32)>),
    Other,
}

pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    // first additional UV set, the main one when a model has none
    pub uv2: [f32; 2],
    pub bones: [i32; 4],
    pub weights: [f32; 4],
    pub edge: f32,
}

pub struct Material {
    pub name: String,
    pub diffuse: [f32; 4],
    pub specular: [f32; 3],
    pub shininess: f32,
    pub ambient: [f32; 3],
    pub flags: u8,
    pub edge_color: [f32; 4],
    pub edge_size: f32,
    pub texture: i32,
    pub sphere: i32,
    pub sphere_mode: u8,
    pub toon: Toon,
    pub index_count: u32,
}

#[derive(Clone, Copy)]
pub enum Toon {
    Texture(i32),
    Shared(u8),
}

#[derive(Clone)]
pub struct Bone {
    pub name: String,
    pub pos: [f32; 3],
    pub parent: i32,
    pub layer: i32,
    pub flags: u16,
    pub inherit: Option<(i32, f32)>,
    pub ik: Option<Ik>,
}

#[derive(Clone)]
pub struct Ik {
    pub target: i32,
    pub iterations: i32,
    pub limit: f32,
    pub links: Vec<IkLink>,
}

#[derive(Clone)]
pub struct IkLink {
    pub bone: i32,
    pub limits: Option<([f32; 3], [f32; 3])>,
}

struct Reader<'a> {
    buf: &'a [u8],
    at: usize,
    utf8: bool,
    uv_extra: usize,
    sz_vertex: usize,
    sz_texture: usize,
    sz_bone: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        ensure!(self.at + n <= self.buf.len(), "unexpected end of file");
        let s = &self.buf[self.at..self.at + n];
        self.at += n;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into()?))
    }

    fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into()?))
    }

    fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into()?))
    }

    fn vec<const N: usize>(&mut self) -> Result<[f32; N]> {
        let mut v = [0.0; N];
        for x in &mut v {
            *x = self.f32()?;
        }
        Ok(v)
    }

    fn text(&mut self) -> Result<String> {
        let n = self.i32()? as usize;
        let raw = self.take(n)?;
        if self.utf8 {
            Ok(String::from_utf8_lossy(raw).into_owned())
        } else {
            let units: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            Ok(String::from_utf16_lossy(&units))
        }
    }

    // size 1 and 2 are unsigned for vertex indices only; everything else is signed
    fn index(&mut self, size: usize) -> Result<i32> {
        Ok(match size {
            1 => self.u8()? as i8 as i32,
            2 => self.u16()? as i16 as i32,
            4 => self.i32()?,
            _ => bail!("bad index size {size}"),
        })
    }

    fn vertex_index(&mut self) -> Result<u32> {
        Ok(match self.sz_vertex {
            1 => self.u8()? as u32,
            2 => self.u16()? as u32,
            4 => self.i32()? as u32,
            n => bail!("bad vertex index size {n}"),
        })
    }
}

pub fn load(data: &[u8]) -> Result<Model> {
    ensure!(data.len() > 9 && &data[..4] == b"PMX ", "not a PMX file");
    let mut r = Reader { buf: data, at: 4, utf8: false, uv_extra: 0, sz_vertex: 0, sz_texture: 0, sz_bone: 0 };
    let version = r.f32()?;
    ensure!(version >= 2.0, "PMX {version} is not supported");

    let n = r.u8()? as usize;
    ensure!(n >= 8, "short globals");
    let g = r.take(n)?.to_vec();
    r.utf8 = g[0] == 1;
    r.uv_extra = g[1] as usize;
    r.sz_vertex = g[2] as usize;
    r.sz_texture = g[3] as usize;
    let sz_material = g[4] as usize;
    r.sz_bone = g[5] as usize;

    let name = r.text()?;
    r.text()?;
    r.text()?;
    r.text()?;

    let nv = r.i32()? as usize;
    let mut vertices = Vec::with_capacity(nv);
    for _ in 0..nv {
        let pos = r.vec::<3>()?;
        let normal = r.vec::<3>()?;
        let uv = r.vec::<2>()?;
        let mut uv2 = uv;
        for k in 0..r.uv_extra {
            let e = r.vec::<4>()?;
            if k == 0 {
                uv2 = [e[0], e[1]];
            }
        }
        let mut bones = [-1; 4];
        let mut weights = [0.0; 4];
        let sb = r.sz_bone;
        match r.u8()? {
            0 => {
                bones[0] = r.index(sb)?;
                weights[0] = 1.0;
            }
            1 => {
                bones[0] = r.index(sb)?;
                bones[1] = r.index(sb)?;
                weights[0] = r.f32()?;
                weights[1] = 1.0 - weights[0];
            }
            2 | 4 => {
                for b in &mut bones {
                    *b = r.index(sb)?;
                }
                for w in &mut weights {
                    *w = r.f32()?;
                }
            }
            3 => {
                bones[0] = r.index(sb)?;
                bones[1] = r.index(sb)?;
                weights[0] = r.f32()?;
                weights[1] = 1.0 - weights[0];
                r.vec::<9>()?;
            }
            t => bail!("unknown weight type {t}"),
        }
        let edge = r.f32()?;
        vertices.push(Vertex { pos, normal, uv, uv2, bones, weights, edge });
    }

    let ni = r.i32()? as usize;
    let mut indices = Vec::with_capacity(ni);
    for _ in 0..ni {
        indices.push(r.vertex_index()?);
    }

    let nt = r.i32()? as usize;
    let textures = (0..nt).map(|_| r.text()).collect::<Result<Vec<_>>>()?;

    let st = r.sz_texture;
    let nm = r.i32()? as usize;
    let mut materials = Vec::with_capacity(nm);
    for _ in 0..nm {
        let name = r.text()?;
        r.text()?;
        let diffuse = r.vec::<4>()?;
        let specular = r.vec::<3>()?;
        let shininess = r.f32()?;
        let ambient = r.vec::<3>()?;
        let flags = r.u8()?;
        let edge_color = r.vec::<4>()?;
        let edge_size = r.f32()?;
        let texture = r.index(st)?;
        let sphere = r.index(st)?;
        let sphere_mode = r.u8()?;
        let toon = if r.u8()? == 0 { Toon::Texture(r.index(st)?) } else { Toon::Shared(r.u8()?) };
        r.text()?;
        let index_count = r.i32()? as u32;
        materials.push(Material {
            name, diffuse, specular, shininess, ambient, flags, edge_color, edge_size,
            texture, sphere, sphere_mode, toon, index_count,
        });
    }

    let sb = r.sz_bone;
    let nb = r.i32()? as usize;
    let mut bones = Vec::with_capacity(nb);
    for _ in 0..nb {
        let name = r.text()?;
        r.text()?;
        let pos = r.vec::<3>()?;
        let parent = r.index(sb)?;
        let layer = r.i32()?;
        let flags = r.u16()?;
        if flags & 0x1 != 0 {
            r.index(sb)?;
        } else {
            r.vec::<3>()?;
        }
        let inherit = if flags & 0x300 != 0 {
            let p = r.index(sb)?;
            Some((p, r.f32()?))
        } else {
            None
        };
        if flags & 0x400 != 0 {
            r.vec::<3>()?;
        }
        if flags & 0x800 != 0 {
            r.vec::<6>()?;
        }
        if flags & 0x2000 != 0 {
            r.i32()?;
        }
        let ik = if flags & 0x20 != 0 {
            let target = r.index(sb)?;
            let iterations = r.i32()?;
            let limit = r.f32()?;
            let nl = r.i32()? as usize;
            let mut links = Vec::with_capacity(nl);
            for _ in 0..nl {
                let bone = r.index(sb)?;
                let limits = if r.u8()? != 0 { Some((r.vec::<3>()?, r.vec::<3>()?)) } else { None };
                links.push(IkLink { bone, limits });
            }
            Some(Ik { target, iterations, limit, links })
        } else {
            None
        };
        bones.push(Bone { name, pos, parent, layer, flags, inherit, ik });
    }

    let sm = g[6] as usize;
    let nm = r.i32()? as usize;
    let mut morphs = Vec::with_capacity(nm);
    for _ in 0..nm {
        let name = r.text()?;
        r.text()?;
        r.u8()?;
        let ty = r.u8()?;
        let count = r.i32()? as usize;
        let mut kind = MorphKind::Other;
        match ty {
            0 => {
                let mut v = Vec::with_capacity(count);
                for _ in 0..count {
                    v.push((r.index(sm)?, r.f32()?));
                }
                kind = MorphKind::Group(v);
            }
            1 => {
                let mut v = Vec::with_capacity(count);
                for _ in 0..count {
                    v.push((r.vertex_index()?, r.vec::<3>()?));
                }
                kind = MorphKind::Vertex(v);
            }
            2 => {
                for _ in 0..count {
                    r.index(sb)?;
                    r.vec::<7>()?;
                }
            }
            3..=7 => {
                for _ in 0..count {
                    r.vertex_index()?;
                    r.vec::<4>()?;
                }
            }
            8 => {
                for _ in 0..count {
                    r.index(sz_material)?;
                    r.u8()?;
                    r.vec::<28>()?;
                }
            }
            9 => {
                for _ in 0..count {
                    r.index(sm)?;
                    r.f32()?;
                }
            }
            10 => {
                for _ in 0..count {
                    r.index(g[7] as usize)?;
                    r.u8()?;
                    r.vec::<6>()?;
                }
            }
            _ => bail!("unknown morph type {ty}"),
        }
        morphs.push(Morph { name, kind });
    }

    Ok(Model { name, vertices, indices, textures, materials, bones, morphs })
}
