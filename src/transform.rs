//! Phase 1J: periodic 2D coordinate transformations for gray and color fields.
use crate::mathlib::Math as _;
use crate::{
    Error, Field, Node, Run,
    field::Filter,
    pbr::{RgbField, Value},
};

enum Map {
    Transform2D {
        tx: f64,
        ty: f64,
        degrees: f64,
        sx: f64,
        sy: f64,
    },
    Translate(f64, f64),
    Rotate {
        degrees: f64,
        center: [f64; 2],
    },
    Scale {
        factor: [f64; 2],
        center: [f64; 2],
    },
    Mirror(u8),
    Symmetry([f64; 2]),
    Skew {
        amount: f64,
        axis: u8,
    },
    Polar([f64; 2]),
    Cartesian([f64; 2]),
    Tile {
        repeats: [f64; 2],
        offset: [f64; 2],
    },
    Crop {
        origin: [f64; 2],
        size: [f64; 2],
    },
}

impl Map {
    fn apply(&self, u: f64, v: f64) -> (f64, f64) {
        match *self {
            Self::Transform2D {
                tx,
                ty,
                degrees,
                sx,
                sy,
            } => {
                let (sin, cos) = degrees.to_radians().m_sin_cos();
                let (dx, dy) = (u - 0.5 - tx, v - 0.5 - ty);
                (
                    0.5 + (cos * dx + sin * dy) / sx,
                    0.5 + (-sin * dx + cos * dy) / sy,
                )
            }
            Self::Translate(x, y) => (u - x, v - y),
            Self::Rotate { degrees, center } => {
                let (sin, cos) = degrees.to_radians().m_sin_cos();
                let (dx, dy) = (u - center[0], v - center[1]);
                (
                    center[0] + cos * dx + sin * dy,
                    center[1] - sin * dx + cos * dy,
                )
            }
            Self::Scale { factor, center } => (
                center[0] + (u - center[0]) / factor[0],
                center[1] + (v - center[1]) / factor[1],
            ),
            Self::Mirror(axis) => (
                if axis == 0 || axis == 2 { 1. - u } else { u },
                if axis == 1 || axis == 2 { 1. - v } else { v },
            ),
            Self::Symmetry(repeats) => (fold(u * repeats[0]), fold(v * repeats[1])),
            Self::Skew { amount, axis } => {
                if axis == 0 {
                    (u - amount * (v - 0.5), v)
                } else {
                    (u, v - amount * (u - 0.5))
                }
            }
            Self::Polar(center) => {
                let (dx, dy) = (u - center[0], v - center[1]);
                (dy.m_atan2(dx) / std::f64::consts::TAU, 2. * dx.m_hypot(dy))
            }
            Self::Cartesian(center) => {
                let angle = u * std::f64::consts::TAU;
                let radius = v * 0.5;
                (
                    center[0] + radius * angle.m_cos(),
                    center[1] + radius * angle.m_sin(),
                )
            }
            Self::Tile { repeats, offset } => {
                (u * repeats[0] + offset[0], v * repeats[1] + offset[1])
            }
            Self::Crop { origin, size } => (origin[0] + u * size[0], origin[1] + v * size[1]),
        }
    }
}

fn fold(t: f64) -> f64 {
    let m = t.rem_euclid(2.);
    if m <= 1. { m } else { 2. - m }
}

impl Node {
    /// Code of the filter that reads the input between its texels; `None` where nothing does.
    /// Stamps keep theirs as a `StampFilter`.
    pub(crate) fn resample(&self) -> Option<u8> {
        match self {
            Self::Sample { resample, .. }
            | Self::Transform2D { resample, .. }
            | Self::Translate { resample, .. }
            | Self::Rotate { resample, .. }
            | Self::Scale { resample, .. }
            | Self::Mirror { resample, .. }
            | Self::Symmetry { resample, .. }
            | Self::Skew { resample, .. }
            | Self::Polar { resample, .. }
            | Self::Cartesian { resample, .. }
            | Self::Tile { resample, .. }
            | Self::Crop { resample, .. }
            | Self::Warp { resample, .. }
            | Self::DirectionalWarp { resample, .. }
            | Self::SlopeWarp { resample, .. }
            | Self::FlowWarp { resample, .. }
            | Self::SlopeBlur { resample, .. }
            | Self::SlopeExtrema { resample, .. }
            | Self::DirectionalBlur { resample, .. }
            | Self::Smear { resample, .. }
            | Self::PixelProcessor { resample, .. }
            | Self::RegionMap { resample, .. } => Some(*resample),
            _ => None,
        }
    }
    pub(crate) fn filter(&self) -> Filter {
        match self.resample() {
            Some(1) => Filter::Nearest,
            Some(2) => Filter::Bicubic,
            _ => Filter::Bilinear,
        }
    }
}

fn map_for(node: &Node) -> (&str, Map) {
    match node {
        Node::Transform2D {
            input,
            tx,
            ty,
            degrees,
            sx,
            sy,
            ..
        } => (
            input,
            Map::Transform2D {
                tx: f64::from(*tx),
                ty: f64::from(*ty),
                degrees: f64::from(*degrees),
                sx: f64::from(*sx),
                sy: f64::from(*sy),
            },
        ),
        Node::Translate { input, x, y, .. } => {
            (input, Map::Translate(f64::from(*x), f64::from(*y)))
        }
        Node::Rotate {
            input,
            degrees,
            center,
            ..
        } => (
            input,
            Map::Rotate {
                degrees: f64::from(*degrees),
                center: center.map(f64::from),
            },
        ),
        Node::Scale {
            input,
            factor,
            center,
            ..
        } => (
            input,
            Map::Scale {
                factor: factor.map(f64::from),
                center: center.map(f64::from),
            },
        ),
        Node::Mirror { input, axis, .. } => (input, Map::Mirror(*axis)),
        Node::Symmetry { input, repeats, .. } => (input, Map::Symmetry(repeats.map(f64::from))),
        Node::Skew {
            input,
            amount,
            axis,
            ..
        } => (
            input,
            Map::Skew {
                amount: f64::from(*amount),
                axis: *axis,
            },
        ),
        Node::Polar { input, center, .. } => (input, Map::Polar(center.map(f64::from))),
        Node::Cartesian { input, center, .. } => (input, Map::Cartesian(center.map(f64::from))),
        Node::Tile {
            input,
            repeats,
            offset,
            ..
        } => (
            input,
            Map::Tile {
                repeats: repeats.map(f64::from),
                offset: offset.map(f64::from),
            },
        ),
        Node::Crop {
            input,
            origin,
            size,
            ..
        } => (
            input,
            Map::Crop {
                origin: origin.map(f64::from),
                size: size.map(f64::from),
            },
        ),
        _ => unreachable!("not a transform"),
    }
}

pub(crate) fn evaluate(node: &Node, w: u32, h: u32, run: &Run) -> Result<Value, Error> {
    let filter = node.filter();
    if let Node::Sample { input, x, y, .. } = node {
        let [x, y] = [x, y].map(|key| run.get(key).unwrap().pixels());
        return lookup(run, input, w, h, filter, |i| {
            (f64::from(x[i]), f64::from(y[i]))
        });
    }
    let (input, map) = map_for(node);
    let [du, dv] = run.origin;
    lookup(run, input, w, h, filter, |i| {
        map.apply(
            ((i % w as usize) as f64 + 0.5) / w as f64 + du,
            ((i / w as usize) as f64 + 0.5) / h as f64 + dv,
        )
    })
}
fn lookup(
    run: &Run,
    input: &str,
    w: u32,
    h: u32,
    filter: Filter,
    uv: impl Fn(usize) -> (f64, f64) + Sync,
) -> Result<Value, Error> {
    if let Some(field) = run.get(input) {
        let out = Field::parallel(w, h, |i| {
            let (u, v) = uv(i);
            field
                .sample_with(u, v, filter)
                .expect("finite transformed coordinates")
        })?;
        Ok(Value::Gray(out))
    } else {
        let field = run.color(input).unwrap();
        let out = RgbField::parallel(w, h, |i| {
            let (u, v) = uv(i);
            field
                .sample_with(u, v, filter)
                .expect("finite transformed coordinates")
        })?;
        Ok(Value::Color(out))
    }
}
