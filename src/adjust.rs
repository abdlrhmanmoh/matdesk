//! Phase 1I math/adjustment kernels and the additional blend-mode pack.
use crate::{
    BinaryOp, Error, Field, Node, Run, UnaryOp,
    pbr::{RgbField, Value},
};

pub(crate) fn evaluate(node: &Node, w: u32, h: u32, run: &Run) -> Result<Value, Error> {
    let gray = |name: &str| run.get(name).unwrap().pixels();
    let value = match node {
        Node::Unary { op, input } => {
            let a = gray(input);
            let out = Field::pointwise(w, h, [a], |[a]| match op {
                UnaryOp::Abs => a.abs(),
                UnaryOp::Sqrt => a.max(0.).sqrt(),
                UnaryOp::Fract => {
                    let x = a as f64;
                    (x - x.floor()) as f32
                }
                UnaryOp::Floor => a.floor(),
                UnaryOp::Ceil => a.ceil(),
                UnaryOp::Round => a.round(),
            })?;
            Value::Gray(out)
        }
        Node::Binary { op, a, b } => {
            let (a, b) = (gray(a), gray(b));
            let out = Field::pointwise(w, h, [a, b], |[a, b]| {
                let (x, y) = (f64::from(a), f64::from(b));
                let v = match op {
                    BinaryOp::Divide => {
                        if y == 0. {
                            0.
                        } else {
                            x / y
                        }
                    }
                    BinaryOp::Power => x.powf(y),
                    BinaryOp::Min => x.min(y),
                    BinaryOp::Max => x.max(y),
                    BinaryOp::Modulo => {
                        if y == 0. {
                            0.
                        } else {
                            x - y * (x / y).floor()
                        }
                    }
                };
                v as f32
            })?;
            Value::Gray(out)
        }
        Node::Smoothstep { input, low, high } => {
            let a = gray(input);
            let (lo, hi) = (f64::from(*low), f64::from(*high));
            let out = Field::pointwise(w, h, [a], |[a]| {
                let x = f64::from(a);
                if lo == hi {
                    return (if x < lo { 0. } else { 1. }) as f32;
                }
                let t = ((x - lo) / (hi - lo)).clamp(0., 1.);
                (t * t * (3. - 2. * t)) as f32
            })?;
            Value::Gray(out)
        }
        Node::Remap {
            input,
            from_min,
            from_max,
            to_min,
            to_max,
        } => {
            let a = gray(input);
            let (f0, f1) = (f64::from(*from_min), f64::from(*from_max));
            let (t0, t1) = (f64::from(*to_min), f64::from(*to_max));
            let out = Field::pointwise(w, h, [a], |[a]| {
                let t = ((f64::from(a) - f0) / (f1 - f0)).clamp(0., 1.);
                (t0 + t * (t1 - t0)) as f32
            })?;
            Value::Gray(out)
        }
        Node::Quantize { input, steps, soft } => {
            let n = f64::from(*steps) - 1.;
            let soft = f64::from(*soft);
            let snap = |x: f64| {
                let x = x.clamp(0., 1.) * n;
                if soft == 0. {
                    return x.round() / n;
                }
                let t = ((x - x.floor() - 0.5) / soft + 0.5).clamp(0., 1.);
                (x.floor() + t * t * (3. - 2. * t)) / n
            };
            if let Some(field) = run.get(input) {
                let a = field.pixels();
                Value::Gray(Field::pointwise(w, h, [a], |[a]| {
                    snap(f64::from(a)) as f32
                })?)
            } else {
                let a = run.color(input).unwrap().pixels();
                Value::Color(RgbField::pointwise(w, h, [a], [], |[a], []| {
                    let seen = |x: f32| f64::from(crate::linear_to_srgb(x.clamp(0., 1.)));
                    a.map(|x| crate::srgb_to_linear(snap(seen(x)) as f32))
                })?)
            }
        }
        Node::AutoLevels { input } => {
            let a = gray(input);
            let texels = a.to_slice();
            let lo = texels.iter().copied().fold(f32::INFINITY, f32::min);
            let hi = texels.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let out = if hi <= lo {
                Field::constant(w, h, 0.)?
            } else {
                let (lo, span) = (f64::from(lo), f64::from(hi) - f64::from(lo));
                Field::pointwise(w, h, [a], |[a]| ((f64::from(a) - lo) / span) as f32)?
            };
            Value::Gray(out)
        }
        Node::HistogramRange { input, low, high } => {
            let a = gray(input);
            let (lo, hi) = (f64::from(*low), f64::from(*high));
            let out = Field::pointwise(w, h, [a], |[a]| {
                ((f64::from(a) - lo) / (hi - lo)).clamp(0., 1.) as f32
            })?;
            Value::Gray(out)
        }
        Node::HistogramCompress { input, low, high } => {
            let (lo, hi) = (f64::from(*low), f64::from(*high));
            Value::Gray(Field::pointwise(w, h, [gray(input)], |[x]| {
                (lo + f64::from(x).clamp(0., 1.) * (hi - lo)) as f32
            })?)
        }
        Node::HistogramBand {
            input,
            low,
            high,
            feather,
        } => {
            let (lo, hi, fade) = (f64::from(*low), f64::from(*high), f64::from(*feather));
            Value::Gray(Field::pointwise(w, h, [gray(input)], |[x]| {
                let x = f64::from(x);
                let outside = (lo - x).max(x - hi);
                if outside <= 0. {
                    1.
                } else if outside >= fade {
                    0.
                } else {
                    (1. - outside / fade) as f32
                }
            })?)
        }
        Node::HistogramSelect {
            input,
            position,
            width,
        } => {
            let a = gray(input);
            let (p, width) = (f64::from(*position), f64::from(*width));
            let out = Field::pointwise(w, h, [a], |[a]| {
                let x = f64::from(a);
                if width == 0. {
                    (if x == p { 1. } else { 0. }) as f32
                } else {
                    (1. - (x - p).abs() / (width * 0.5)).clamp(0., 1.) as f32
                }
            })?;
            Value::Gray(out)
        }
        Node::Curve { input, points } => {
            let a = gray(input);
            let [x1, y1, x2, y2] = points.map(f64::from);
            let out = Field::pointwise(w, h, [a], |[a]| {
                let u = f64::from(a).clamp(0., 1.);
                if u == 0. {
                    return 0.;
                }
                if u == 1. {
                    return 1.;
                }
                let mut lo = 0.;
                let mut hi = 1.;
                for _ in 0..32 {
                    let t = 0.5 * (lo + hi);
                    let s = 1. - t;
                    let x = 3. * s * s * t * x1 + 3. * s * t * t * x2 + t * t * t;
                    if x < u {
                        lo = t;
                    } else {
                        hi = t;
                    }
                }
                let t = 0.5 * (lo + hi);
                let s = 1. - t;
                (3. * s * s * t * y1 + 3. * s * t * t * y2 + t * t * t) as f32
            })?;
            Value::Gray(out)
        }
        Node::GradientStops { input, stops } => {
            let a = gray(input);
            let colors: Vec<_> = stops
                .iter()
                .map(|(_, name)| run.color(name).unwrap().pixels())
                .collect();
            let out = RgbField::generate(w, h, |i| {
                let x = f64::from(a[i]);
                if x <= stops[0].0 as f64 {
                    return colors[0][i];
                }
                let last = stops.len() - 1;
                if x >= stops[last].0 as f64 {
                    return colors[last][i];
                }
                let k = stops
                    .windows(2)
                    .position(|pair| x <= pair[1].0 as f64)
                    .unwrap();
                let t = (x - stops[k].0 as f64) / (stops[k + 1].0 as f64 - stops[k].0 as f64);
                let (a, b) = (colors[k][i], colors[k + 1][i]);
                std::array::from_fn(|j| (f64::from(a[j]) * (1. - t) + f64::from(b[j]) * t) as f32)
            })?;
            Value::Color(out)
        }
        Node::Grayscale { input } => {
            let c = run.color(input).unwrap().pixels();
            let out = Field::generate(w, h, |i| {
                let [r, g, b] = c[i].map(f64::from);
                (0.2126 * r + 0.7152 * g + 0.0722 * b) as f32
            })?;
            Value::Gray(out)
        }
        Node::BlendMode { a, b, mask, mode } => {
            let m = gray(mask);
            if let Some(source) = run.get(a) {
                let a = source.pixels();
                let b = gray(b);
                let out = Field::pointwise(w, h, [a, b, m], |[a, b, m]| blend_mix(mode, a, b, m))?;
                Value::Gray(out)
            } else {
                let a = run.color(a).unwrap().pixels();
                let b = run.color(b).unwrap().pixels();
                let out = RgbField::pointwise(w, h, [a, b], [m], |[a, b], [m]| {
                    std::array::from_fn(|j| blend_mix(mode, a[j], b[j], m))
                })?;
                Value::Color(out)
            }
        }
        _ => unreachable!("not an adjustment"),
    };
    Ok(value)
}

fn blend_mix(mode: &u8, a: f32, b: f32, mask: f32) -> f32 {
    let (a, b) = (f64::from(a), f64::from(b));
    let blended = match mode {
        0 => b,
        1 => a * b,
        2 => 1. - (1. - a) * (1. - b),
        3 => {
            if a <= 0.5 {
                2. * a * b
            } else {
                1. - 2. * (1. - a) * (1. - b)
            }
        }
        4 => a.min(b),
        5 => a.max(b),
        6 => a + b,
        7 => a - b,
        8 => (a - b).abs(),
        9 => a + b - 2. * a * b,
        10 => a + (2. * b - 1.) * a * (1. - a),
        11 => {
            if b <= 0.5 {
                2. * a * b
            } else {
                1. - 2. * (1. - a) * (1. - b)
            }
        }
        _ => unreachable!("validated blend mode"),
    };
    let t = f64::from(mask).clamp(0., 1.);
    (a * (1. - t) + blended * t) as f32
}
