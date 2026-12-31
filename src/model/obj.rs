//! Wavefront OBJ: positions, UVs, normals, objects and material names.
use super::{
    mesh::{Mesh, Object, Raw},
    vector::{V, cross, dot, sub},
};
use std::collections::HashMap;

/// Position, UV and normal of a corner; the last two may be missing.
type Corner = (usize, Option<usize>, Option<usize>);

#[derive(Default)]
struct Part {
    corners: HashMap<Corner, u32>,
    order: Vec<Corner>,
    faces: Vec<[u32; 3]>,
}

pub(super) fn parse(data: &[u8]) -> Result<Mesh, String> {
    let text = String::from_utf8_lossy(data);
    let (mut points, mut paint) = (Vec::<V>::new(), Vec::<V>::new());
    let (mut uvs, mut normals) = (Vec::<[f32; 2]>::new(), Vec::<V>::new());
    let mut raw = Raw::default();
    let mut parts: Vec<((usize, usize), Part)> = Vec::new();
    let mut found: HashMap<(usize, usize), usize> = HashMap::new();
    let mut names: HashMap<String, usize> = HashMap::new();
    let mut slots: HashMap<String, usize> = HashMap::new();
    let (mut object, mut slot) = (None, None);
    let mut at = |raw: &mut Raw, name: &str| {
        *names
            .entry(name.into())
            .or_insert_with(|| raw.object(Object::plain(name)))
    };
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        let (key, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let bad = || format!("line {} is damaged", i + 1);
        let numbers = || -> Result<Vec<f32>, String> {
            let numbers = rest.split_whitespace().map(|n| n.parse::<f32>());
            numbers.collect::<Result<_, _>>().map_err(|_| bad())
        };
        match key {
            "v" => {
                let n = numbers()?;
                points.push(n.first_chunk::<3>().copied().ok_or_else(bad)?);
                if let [_, _, _, r, g, b] = n[..] {
                    paint.resize(points.len() - 1, [1.; 3]);
                    // Programs write what they show.
                    paint.push([r, g, b].map(crate::srgb_to_linear));
                }
            }
            "vt" => {
                let n = numbers()?;
                let [u, v] = n.first_chunk::<2>().copied().ok_or_else(bad)?;
                uvs.push([u, 1. - v]);
            }
            "vn" => normals.push(numbers()?.first_chunk::<3>().copied().ok_or_else(bad)?),
            "o" => object = Some(at(&mut raw, rest.trim())),
            "usemtl" => {
                let name = rest.trim();
                let new = slots.len();
                let key = *slots.entry(name.into()).or_insert(new);
                slot = Some(raw.slot(Some(key), name));
            }
            "f" => {
                let object = *object.get_or_insert_with(|| at(&mut raw, "Object"));
                let slot = *slot.get_or_insert_with(|| raw.slot(None, "Default"));
                let find = |text: &str, count: usize| -> Option<usize> {
                    let n: i64 = text.parse().ok()?;
                    let i = if n < 0 { count as i64 + n } else { n - 1 };
                    usize::try_from(i).ok().filter(|i| *i < count)
                };
                let mut ring = Vec::new();
                for corner in rest.split_whitespace() {
                    let mut parts = corner.split('/');
                    let p = parts.next().and_then(|t| find(t, points.len()));
                    let optional = |text: Option<&str>, count| match text {
                        None | Some("") => Ok(None),
                        Some(text) => find(text, count).map(Some).ok_or_else(bad),
                    };
                    let t = optional(parts.next(), uvs.len())?;
                    let n = optional(parts.next(), normals.len())?;
                    ring.push((p.ok_or_else(bad)?, t, n));
                }
                if ring.len() < 3 {
                    return Err(bad());
                }
                let next = parts.len();
                let part = *found.entry((slot, object)).or_insert(next);
                if part == next {
                    parts.push(((slot, object), Part::default()));
                }
                let part = &mut parts[part].1;
                let places: Vec<V> = ring.iter().map(|c| points[c.0]).collect();
                let ids: Vec<u32> = ring
                    .iter()
                    .map(|corner| {
                        *part.corners.entry(*corner).or_insert_with(|| {
                            part.order.push(*corner);
                            part.order.len() as u32 - 1
                        })
                    })
                    .collect();
                part.faces
                    .extend(split(&places).into_iter().map(|f| f.map(|k| ids[k])));
            }
            _ => {}
        }
    }
    paint.resize(if paint.is_empty() { 0 } else { points.len() }, [1.; 3]);
    for ((slot, object), part) in parts {
        let pick = |c: &Corner| c.1.map_or([f32::NAN; 2], |i| uvs[i]);
        let smooth = part.order.iter().all(|c| c.2.is_some());
        raw.part(
            part.order.iter().map(|c| points[c.0]).collect(),
            smooth.then(|| part.order.iter().map(|c| normals[c.2.unwrap()]).collect()),
            vec![part.order.iter().map(pick).collect()],
            (!paint.is_empty()).then(|| part.order.iter().map(|c| paint[c.0]).collect()),
            &part.faces,
            slot,
            object,
        )?;
    }
    raw.finish()
}

/// Triangles of a flat polygon that may have inward corners.
fn split(ring: &[V]) -> Vec<[usize; 3]> {
    let mut left: Vec<usize> = (0..ring.len()).collect();
    let mut out = Vec::with_capacity(ring.len() - 2);
    // Twice the area as a vector, which no inward corner turns around.
    let up = (1..ring.len() - 1).fold([0.; 3], |sum, i| {
        let n = cross(sub(ring[i], ring[0]), sub(ring[i + 1], ring[0]));
        super::vector::add(sum, n)
    });
    let side =
        |a: usize, b: usize, c: usize| dot(cross(sub(ring[b], ring[a]), sub(ring[c], ring[a])), up);
    while left.len() > 3 {
        let n = left.len();
        let ear = (0..n).find(|&i| {
            let [a, b, c] = [left[(i + n - 1) % n], left[i], left[(i + 1) % n]];
            let inside = |p: usize| {
                p != a
                    && p != b
                    && p != c
                    && side(a, b, p) >= 0.
                    && side(b, c, p) >= 0.
                    && side(c, a, p) >= 0.
            };
            side(a, b, c) > 0. && !left.iter().any(|&p| inside(p))
        });
        let i = ear.unwrap_or(1);
        out.push([left[(i + n - 1) % n], left[i], left[(i + 1) % n]]);
        left.remove(i);
    }
    out.push([left[0], left[1], left[2]]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polygons_with_inward_corners_keep_their_area() {
        // An L, one quad and a triangle.
        let l = [[0., 0.], [2., 0.], [2., 1.], [1., 1.], [1., 2.], [0., 2.]];
        for ring in [&l[..], &l[..4], &l[..3]] {
            for start in 0..ring.len() {
                let mut ring: Vec<V> = ring.iter().map(|[x, y]| [*x, *y, 0.]).collect();
                ring.rotate_left(start);
                let area = |f: &[usize; 3]| {
                    0.5 * cross(sub(ring[f[1]], ring[f[0]]), sub(ring[f[2]], ring[f[0]]))[2]
                };
                let whole: f32 = (0..ring.len())
                    .map(|i| (ring[i], ring[(i + 1) % ring.len()]))
                    .map(|(a, b)| 0.5 * (a[0] * b[1] - b[0] * a[1]))
                    .sum();
                let faces = split(&ring);
                assert_eq!(faces.len(), ring.len() - 2);
                assert!(faces.iter().all(|f| area(f) >= 0.), "{ring:?} {faces:?}");
                assert!((faces.iter().map(area).sum::<f32>() - whole).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn reads_names_negative_numbers_and_flips_v() {
        let mesh = parse(
            b"o Box\nv 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\n\
              usemtl Wood\nf 1/1 2/2 3/3 4/4\nusemtl Steel\nf -4/-4 -3/-3 -2/-2\n",
        )
        .unwrap();
        assert_eq!(mesh.slots, ["Wood", "Steel"]);
        assert_eq!(mesh.objects[0].name, "Box");
        assert_eq!(mesh.faces.len(), 3);
        let first = mesh.faces[0].corners.map(|c| c as usize);
        let low = first.iter().find(|c| mesh.points[**c] == [0.; 3]).unwrap();
        assert_eq!(mesh.uvs[0][*low], [0., 1.]);
        assert_eq!(mesh.normals[0], [0., 0., 1.]);
        assert!(parse(b"v 0 0 0\nf 1 2 3\n").is_err());
        assert!(parse(b"v 0 x 0\n").is_err());
    }
}
