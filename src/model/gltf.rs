//! glTF 2.0, as one binary file or as text with a binary file beside it.
use super::{
    json::Json,
    mesh::{Mesh, Object, Raw},
    vector::V,
};
use std::path::{Path, PathBuf};

/// Rows of a 3x4 matrix.
type Matrix = [[f64; 4]; 3];
const SAME: Matrix = [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.]];

fn then(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|r| {
        std::array::from_fn(|c| {
            let moved = if c == 3 { a[r][3] } else { 0. };
            (0..3).map(|k| a[r][k] * b[k][c]).sum::<f64>() + moved
        })
    })
}
fn local(node: &Json) -> Matrix {
    if let Some(m) = node.get("matrix").numbers::<16>() {
        return std::array::from_fn(|r| std::array::from_fn(|c| m[4 * c + r]));
    }
    let [x, y, z, w] = node.get("rotation").numbers().unwrap_or([0., 0., 0., 1.]);
    let s = node.get("scale").numbers().unwrap_or([1.; 3]);
    let t = node.get("translation").numbers().unwrap_or([0.; 3]);
    let turn = [
        [
            1. - 2. * (y * y + z * z),
            2. * (x * y - z * w),
            2. * (x * z + y * w),
        ],
        [
            2. * (x * y + z * w),
            1. - 2. * (x * x + z * z),
            2. * (y * z - x * w),
        ],
        [
            2. * (x * z - y * w),
            2. * (y * z + x * w),
            1. - 2. * (x * x + y * y),
        ],
    ];
    std::array::from_fn(|r| std::array::from_fn(|c| if c == 3 { t[r] } else { turn[r][c] * s[c] }))
}

struct File<'a> {
    json: &'a Json,
    buffers: Vec<Vec<u8>>,
}

fn word(data: &[u8], at: usize) -> Option<usize> {
    let bytes = data.get(at..at + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(bytes) as usize)
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut held) = (0u32, 0);
    for c in text.bytes().filter(|c| *c != b'=') {
        let six = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(six);
        held += 6;
        if held >= 8 {
            held -= 8;
            out.push((bits >> held) as u8);
        }
    }
    Some(out)
}

/// Bytes of one buffer. Only plain names beside the model are read.
fn buffer(uri: &str, dir: &Path, files: &mut Vec<PathBuf>) -> Result<Vec<u8>, String> {
    if let Some(data) = uri.strip_prefix("data:") {
        let (_, data) = data.split_once("base64,").ok_or("unreadable data")?;
        return base64(data).ok_or_else(|| "unreadable data".into());
    }
    let name = uri.replace("%20", " ");
    let plain = !name.contains(['/', '\\', ':', '%']) && !name.starts_with('.');
    let missing =
        || format!("it needs {name} beside it; one .glb file holds everything and is easier");
    if !plain {
        return Err(missing());
    }
    let path = dir.join(&name).canonicalize().map_err(|_| missing())?;
    let near = path.parent() == Some(dir) && path.is_file();
    let small = || {
        path.metadata()
            .is_ok_and(|m| m.len() <= super::LARGEST as u64)
    };
    if !near || !small() {
        return Err(missing());
    }
    let data = std::fs::read(&path).map_err(|_| missing())?;
    files.push(path);
    Ok(data)
}

impl File<'_> {
    /// Every element of an accessor as `N` numbers; whole numbers that stand for fractions
    /// are already divided.
    fn read<const N: usize>(&self, index: usize) -> Result<Vec<[f32; N]>, String> {
        let bad = || format!("accessor {index} is damaged");
        let accessor = self.json.get("accessors").at(index);
        if !matches!(accessor.get("sparse"), Json::Null) {
            return Err("it uses sparse accessors; export it again without them".into());
        }
        let count = accessor.get("count").index().ok_or_else(bad)?;
        let width = match accessor.get("type").text() {
            Some("SCALAR") => 1,
            Some("VEC2") => 2,
            Some("VEC3") => 3,
            Some("VEC4") => 4,
            _ => return Err(bad()),
        };
        let code = accessor.get("componentType").index().ok_or_else(bad)?;
        let size = match code {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return Err(bad()),
        };
        let share = accessor.get("normalized") == &Json::Bool(true);
        let Some(view) = accessor.get("bufferView").index() else {
            return Err(bad());
        };
        let view = self.json.get("bufferViews").at(view);
        let data = (view.get("buffer").index())
            .and_then(|b| self.buffers.get(b))
            .ok_or_else(bad)?;
        let from = view.get("byteOffset").index().unwrap_or(0);
        let long = view.get("byteLength").index().ok_or_else(bad)?;
        let data = from
            .checked_add(long)
            .and_then(|end| data.get(from..end))
            .ok_or_else(bad)?;
        let start = accessor.get("byteOffset").index().unwrap_or(0);
        let stride = view.get("byteStride").index().unwrap_or(size * width);
        let needed = count
            .checked_sub(1)
            .and_then(|n| n.checked_mul(stride))
            .and_then(|n| n.checked_add(start)?.checked_add(size * width));
        if count > 0 && needed.is_none_or(|n| n > data.len()) {
            return Err(bad());
        }
        let one = |at: usize| {
            let b = &data[at..at + size];
            let (value, most) = match code {
                5120 => (f32::from(b[0] as i8), 127.),
                5121 => (f32::from(b[0]), 255.),
                5122 => (f32::from(i16::from_le_bytes([b[0], b[1]])), 32767.),
                5123 => (f32::from(u16::from_le_bytes([b[0], b[1]])), 65535.),
                _ => (f32::from_le_bytes([b[0], b[1], b[2], b[3]]), 1.),
            };
            if share {
                (value / most).max(-1.)
            } else {
                value
            }
        };
        Ok((0..count)
            .map(|i| {
                std::array::from_fn(|k| {
                    if k < width {
                        one(start + i * stride + k * size)
                    } else {
                        1.
                    }
                })
            })
            .collect())
    }
    /// Corner numbers, which no f32 could hold.
    fn corners(&self, index: usize) -> Result<Vec<u32>, String> {
        let bad = || format!("accessor {index} is damaged");
        let accessor = self.json.get("accessors").at(index);
        if accessor.get("componentType").index() != Some(5125) {
            return Ok(self
                .read::<1>(index)?
                .into_iter()
                .map(|[i]| i as u32)
                .collect());
        }
        // Checked by the general reader, then read again as what they are.
        let count = self.read::<1>(index)?.len();
        let view = (accessor.get("bufferView").index()).ok_or_else(bad)?;
        let view = self.json.get("bufferViews").at(view);
        let data = &self.buffers[view.get("buffer").index().ok_or_else(bad)?];
        let start = view.get("byteOffset").index().unwrap_or(0)
            + accessor.get("byteOffset").index().unwrap_or(0);
        let stride = view.get("byteStride").index().unwrap_or(4);
        (0..count)
            .map(|i| {
                word(data, start + i * stride)
                    .map(|n| n as u32)
                    .ok_or_else(bad)
            })
            .collect()
    }
}

/// Extensions that leave the shape as the plain file has it.
const HARMLESS: [&str; 3] = [
    "KHR_mesh_quantization",
    "KHR_texture_transform",
    "KHR_lights_punctual",
];

pub(super) fn parse(data: &[u8], dir: &Path) -> Result<Mesh, String> {
    let mut chunk = None;
    let text = if data.starts_with(b"glTF") {
        if word(data, 4) != Some(2) {
            return Err("only version 2 of glTF is read".into());
        }
        let mut text = None;
        let mut at = 12;
        while let (Some(size), Some(kind)) = (word(data, at), word(data, at + 4)) {
            let body = (at + 8)
                .checked_add(size)
                .and_then(|end| data.get(at + 8..end))
                .ok_or("the file ends too early")?;
            match kind {
                0x4e4f_534a if text.is_none() => text = Some(body),
                0x004e_4942 if chunk.is_none() => chunk = Some(body.to_vec()),
                _ => {}
            }
            at += 8 + size;
        }
        text.ok_or("the file has no header")?
    } else {
        data
    };
    let text = std::str::from_utf8(text).map_err(|_| "the header is not text")?;
    let json = Json::parse(text.trim_start_matches('\u{feff}').trim_end_matches('\0'))?;
    for name in json.get("extensionsRequired").list() {
        let name = name.text().unwrap_or("?");
        if name.contains("draco") || name.contains("meshopt") {
            return Err("its mesh is compressed; export it again with Compression off".into());
        }
        if !HARMLESS.contains(&name) && !name.starts_with("KHR_materials") {
            return Err(format!("it needs the extension {name}, which is not read"));
        }
    }
    let mut files = Vec::new();
    let mut buffers = Vec::new();
    for item in json.get("buffers").list() {
        buffers.push(match item.get("uri").text() {
            Some(uri) => buffer(uri, dir, &mut files)?,
            None => chunk.take().ok_or("the file has no data")?,
        });
    }
    let file = File {
        json: &json,
        buffers,
    };
    let mut raw = Raw::default();
    let nodes = json.get("nodes").list();
    let scene = json.get("scene").index().unwrap_or(0);
    let roots = json.get("scenes").at(scene).get("nodes").list();
    let mut open: Vec<_> = roots
        .iter()
        .rev()
        .filter_map(|n| Some((n.index()?, SAME, 0)))
        .collect();
    if json.get("scenes").list().is_empty() {
        open = (0..nodes.len()).rev().map(|i| (i, SAME, 0)).collect();
    }
    let mut seen = vec![false; nodes.len()];
    while let Some((i, above, depth)) = open.pop() {
        let Some(node) = nodes.get(i).filter(|_| depth < 256) else {
            continue;
        };
        if std::mem::replace(&mut seen[i], true) {
            continue;
        }
        let matrix = then(&above, &local(node));
        let children = node.get("children").list().iter().rev();
        open.extend(children.filter_map(|n| Some((n.index()?, matrix, depth + 1))));
        if let Some(mesh) = node.get("mesh").index() {
            let mesh = json.get("meshes").at(mesh);
            let name = node.get("name").text().or(mesh.get("name").text());
            object(&file, mesh, name.unwrap_or("Object"), &matrix, &mut raw)?;
        }
    }
    let mut mesh = raw.finish()?;
    mesh.files = files;
    Ok(mesh)
}

fn object(
    file: &File,
    mesh: &Json,
    name: &str,
    matrix: &Matrix,
    raw: &mut Raw,
) -> Result<(), String> {
    let column = |c: usize| [matrix[0][c], matrix[1][c], matrix[2][c]];
    let [a, b, c] = [column(0), column(1), column(2)];
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    // Normals turn with the cofactors, which already flip under a mirror.
    let turn = [cross(b, c), cross(c, a), cross(a, b)];
    let mirrored = (0..3).map(|i| a[i] * turn[0][i]).sum::<f64>() < 0.;
    let moved = |p: V| -> V {
        std::array::from_fn(|r| {
            let sum: f64 = (0..3).map(|c| matrix[r][c] * f64::from(p[c])).sum();
            (sum + matrix[r][3]) as f32
        })
    };
    let turned = |n: V| -> V {
        let n: V = std::array::from_fn(|r| {
            (0..3).map(|c| turn[c][r] * f64::from(n[c])).sum::<f64>() as f32
        });
        let n = super::vector::unit(n);
        if mirrored { n.map(|x| -x) } else { n }
    };
    let index = raw.object(Object::new(
        name,
        [a, b, c].map(|v| v.map(|x| x as f32)),
        column(3).map(|x| x as f32),
    ));
    for part in mesh.get("primitives").list() {
        let mode = part.get("mode").index().unwrap_or(4);
        let attributes = part.get("attributes");
        let Some(points) = attributes.get("POSITION").index() else {
            continue;
        };
        if !(4..=6).contains(&mode) {
            raw.note("lines and loose points are left out");
            continue;
        }
        let slot = match part.get("material").index() {
            None => raw.slot(None, "Default"),
            Some(i) => {
                let name = file.json.get("materials").at(i).get("name").text();
                raw.slot(
                    Some(i),
                    name.filter(|n| !n.is_empty()).unwrap_or("Material"),
                )
            }
        };
        let points: Vec<V> = file.read(points)?;
        let normals = attributes.get("NORMAL").index();
        let normals = normals.map(|i| file.read::<3>(i)).transpose()?;
        let paint = attributes.get("COLOR_0").index();
        let paint = paint.map(|i| file.read::<3>(i)).transpose()?;
        let mut uvs = Vec::new();
        while let Some(i) = attributes
            .get(&format!("TEXCOORD_{}", uvs.len()))
            .index()
            .filter(|_| uvs.len() < 8)
        {
            uvs.push(file.read::<2>(i)?);
        }
        let list = match part.get("indices").index() {
            Some(i) => file.corners(i)?,
            None => (0..points.len() as u32).collect(),
        };
        let mut faces: Vec<[u32; 3]> = match mode {
            4 => list.as_chunks::<3>().0.to_vec(),
            5 => (0..list.len().saturating_sub(2))
                .map(|i| match i % 2 {
                    0 => [list[i], list[i + 1], list[i + 2]],
                    _ => [list[i + 1], list[i], list[i + 2]],
                })
                .collect(),
            _ => (1..list.len().saturating_sub(1))
                .map(|i| [list[0], list[i], list[i + 1]])
                .collect(),
        };
        if mirrored {
            faces.iter_mut().for_each(|f| f.swap(1, 2));
        }
        raw.part(
            points.into_iter().map(moved).collect(),
            normals.map(|n| n.into_iter().map(turned).collect()),
            uvs,
            paint,
            &faces,
            slot,
            index,
        )?;
    }
    Ok(())
}
