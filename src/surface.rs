//! Real-world size of one tile, so that relief means the same everywhere.
use crate::{Error, composite::Params};
use std::fmt::Write as _;

/// Declared as `surface(width=1.2, height=.8, depth=.01)`. All in meters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Surface {
    pub width: f64,
    pub height: f64,
    /// Distance between height 0 and height 1.
    pub depth: f64,
}

impl Surface {
    /// Relief scale for `normal`, `ao` and `curvature`: depth in tile heights.
    pub fn scale(&self) -> f64 {
        self.depth / self.height
    }
    /// Physical width divided by height.
    pub fn aspect(&self) -> f64 {
        self.width / self.height
    }
    pub(crate) fn write_json(this: Option<Self>, out: &mut String) {
        match this {
            Some(s) => write!(
                out,
                "{{\"width\":{},\"height\":{},\"depth\":{},\"unit\":\"m\"}}",
                s.width, s.height, s.depth
            )
            .expect("string write"),
            None => out.push_str("null"),
        }
    }
}

/// What light passes through where a material has a `transmission` map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Volume {
    /// Refractive index: 1.33 for water, 1.5 for window glass, 2.4 for diamond.
    pub ior: f64,
    /// Meters of material behind the surface. Zero is a thin sheet.
    pub thickness: f64,
}
impl Default for Volume {
    fn default() -> Self {
        Self {
            ior: 1.5,
            thickness: 0.,
        }
    }
}

/// The values as written: literals or `$parameters`.
#[derive(Debug, Clone)]
pub(crate) struct Declaration {
    pub line: usize,
    values: [String; 3],
    /// `ior` and `thickness`, which can be left out.
    volume: [Option<String>; 2],
}

const NAMES: [&str; 5] = ["width", "height", "depth", "ior", "thickness"];

fn number(
    name: &str,
    text: &str,
    params: &Params,
    range: std::ops::RangeInclusive<f64>,
    expected: &str,
) -> Result<f64, String> {
    let literal = match text.strip_prefix('$') {
        Some(key) => params
            .get(key)
            .ok_or_else(|| format!("unknown parameter ${key}"))?,
        None => text,
    };
    let value = literal.parse().ok().filter(|x| range.contains(x));
    value.ok_or_else(|| format!("surface.{name}={literal}: expected {expected}"))
}

impl Declaration {
    /// Parse what stands between the parentheses.
    pub fn parse(line: usize, args: &str) -> Result<Self, String> {
        const EXPECTED: &str = "expected surface(width=1, height=1, depth=.01) in meters";
        let mut values: [Option<String>; 5] = Default::default();
        for arg in args.split(',') {
            let (key, value) = arg.split_once('=').ok_or(EXPECTED)?;
            let i = NAMES
                .iter()
                .position(|n| *n == key.trim())
                .ok_or(EXPECTED)?;
            if values[i].replace(value.trim().into()).is_some() {
                return Err(format!("duplicate surface.{}", NAMES[i]));
            }
        }
        match values {
            [Some(w), Some(h), Some(d), ior, thickness] => Ok(Self {
                line,
                values: [w, h, d],
                volume: [ior, thickness],
            }),
            _ => Err(EXPECTED.into()),
        }
    }
    pub fn volume(&self, params: &Params) -> Result<Volume, String> {
        let mut volume = Volume::default();
        let [ior, thickness] = &self.volume;
        if let Some(text) = ior {
            volume.ior = number(
                "ior",
                text,
                params,
                1. ..=4.,
                "a refractive index from 1 to 4",
            )?;
        }
        if let Some(text) = thickness {
            let meters = "meters from 0 to 1000000";
            volume.thickness = number("thickness", text, params, 0. ..=1e6, meters)?;
        }
        Ok(volume)
    }
    pub fn resolve(&self, params: &Params) -> Result<Surface, String> {
        let mut resolved = [0.; 3];
        for ((name, text), out) in NAMES.iter().zip(&self.values).zip(&mut resolved) {
            let meters = "meters from 0.000001 to 1000000";
            *out = number(name, text, params, 1e-6..=1e6, meters)?;
        }
        let [width, height, depth] = resolved;
        Ok(Surface {
            width,
            height,
            depth,
        })
    }
    /// Make `$surface.scale` and `$surface.aspect` available to the graph's own calls.
    pub fn extend(&self, params: &Params) -> Result<Params, Error> {
        let wrong = |message| Error::Syntax {
            line: self.line,
            message,
        };
        let surface = self.resolve(params).map_err(wrong)?;
        self.volume(params).map_err(wrong)?;
        let mut params = params.clone();
        for (key, value) in [
            ("surface.scale", surface.scale()),
            ("surface.aspect", surface.aspect()),
        ] {
            params.insert(key.into(), value.to_string());
        }
        Ok(params)
    }
}
