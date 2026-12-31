//! A small model that is always there: a box with a round knob, each in a slot of its own,
//! on one UV layout.
use super::{mesh::Mesh, obj};
use crate::mathlib::Math as _;
use std::{f32::consts::TAU, fmt::Write as _};

struct Text {
    out: String,
    count: usize,
}
impl Text {
    /// A corner with its place, UV from the lower left, and normal. Gives its number.
    fn corner(&mut self, p: [f32; 3], uv: [f32; 2], n: [f32; 3]) -> usize {
        let ([x, y, z], [u, v], [a, b, c]) = (p, uv, n);
        writeln!(self.out, "v {x} {y} {z}\nvt {u} {v}\nvn {a} {b} {c}").unwrap();
        self.count += 1;
        self.count
    }
    fn face(&mut self, corners: &[usize]) {
        self.out.push('f');
        for c in corners {
            write!(self.out, " {c}/{c}/{c}").unwrap();
        }
        self.out.push('\n');
    }
}

pub(super) fn make() -> Mesh {
    /// Half sides of the box, and texture length per meter.
    const HALF: [f32; 3] = [0.5, 0.3, 0.3];
    const SCALE: f32 = 0.3;
    let mut text = Text {
        out: String::from("o Block\nusemtl Body\n"),
        count: 0,
    };
    // Normal, right, up, and the lower left corner in the layout.
    type Side = ([f32; 3], [f32; 3], [f32; 3], [f32; 2]);
    let sides: [Side; 6] = [
        ([0., 0., 1.], [1., 0., 0.], [0., 1., 0.], [0.03, 0.03]),
        ([0., 0., -1.], [-1., 0., 0.], [0., 1., 0.], [0.03, 0.25]),
        ([0., 1., 0.], [1., 0., 0.], [0., 0., -1.], [0.03, 0.47]),
        ([0., -1., 0.], [1., 0., 0.], [0., 0., 1.], [0.03, 0.69]),
        ([1., 0., 0.], [0., 0., -1.], [0., 1., 0.], [0.37, 0.03]),
        ([-1., 0., 0.], [0., 0., 1.], [0., 1., 0.], [0.37, 0.25]),
    ];
    for (n, right, up, [u, v]) in sides {
        let long = |d: [f32; 3]| (0..3).map(|a| (d[a] * HALF[a]).abs()).sum::<f32>();
        let (w, h) = (long(right), long(up));
        let corners = [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]].map(|[x, y]: [f32; 2]| {
            let p = std::array::from_fn(|a| (n[a] + x * right[a] + y * up[a]) * HALF[a]);
            let uv = [u + (x + 1.) * w * SCALE, v + (y + 1.) * h * SCALE];
            text.corner(p, uv, n)
        });
        text.face(&corners);
    }
    text.out += "usemtl Trim\n";
    const STEPS: usize = 32;
    const RADIUS: f32 = 0.15;
    const TOP: [f32; 2] = [0.3, 0.42];
    let ring = |i: usize| (TAU * i as f32 / STEPS as f32).m_sin_cos();
    let mut wall = Vec::new();
    for i in 0..=STEPS {
        let (s, c) = ring(i);
        let u = 0.6 + SCALE * RADIUS * TAU * i as f32 / STEPS as f32;
        for (k, y) in TOP.into_iter().enumerate() {
            let v = 0.03 + k as f32 * (TOP[1] - TOP[0]) * SCALE;
            wall.push(text.corner([RADIUS * s, y, RADIUS * c], [u, v], [s, 0., c]));
        }
    }
    for i in 0..STEPS {
        text.face(&[
            wall[2 * i],
            wall[2 * i + 2],
            wall[2 * i + 3],
            wall[2 * i + 1],
        ]);
    }
    let lid: Vec<usize> = (0..STEPS)
        .map(|i| {
            let (s, c) = ring(i);
            let uv = [0.65 + SCALE * RADIUS * s, 0.13 - SCALE * RADIUS * c];
            text.corner([RADIUS * s, TOP[1], RADIUS * c], uv, [0., 1., 0.])
        })
        .collect();
    text.face(&lid);
    obj::parse(text.out.as_bytes()).expect("a sound model")
}
