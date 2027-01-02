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
    /// Pixels of a picture of the whole tile in its real proportions, `side` on the longer.
    pub fn picture(&self, side: u32) -> [u32; 2] {
        let short = |ratio: f64| ((f64::from(side) * ratio).round() as u32).max(1);
        match self.aspect() {
            wide if wide >= 1. => [side, short(1. / wide)],
            tall => [short(tall), side],
        }
    }
    /// What a graph reads as `$surface.name`.
    pub(crate) const FIELDS: [&str; 5] = ["scale", "aspect", "width", "height", "depth"];

    fn fields(&self) -> [(&'static str, f64); 5] {
        let values = [
            self.scale(),
            self.aspect(),
            self.width,
            self.height,
            self.depth,
        ];
        std::array::from_fn(|i| (Self::FIELDS[i], values[i]))
    }
    /// What a graph reads about a material that it calls `name`: its size, how often its
    /// tile goes into that of the graph, and the depth in units of the graph's own.
    pub(crate) fn seen_from(&self, name: &str, outer: &Params) -> Vec<(String, String)> {
        let mut out: Vec<_> = self
            .fields()
            .map(|(key, value)| (format!("{name}.surface.{key}"), value.to_string()))
            .into();
        let own = |key: &str| -> Option<f64> { outer.get(&format!("surface.{key}"))?.parse().ok() };
        if let (Some(width), Some(height), Some(depth)) =
            (own("width"), own("height"), own("depth"))
        {
            for (key, ratio) in [
                ("across", width / self.width),
                ("down", height / self.height),
            ] {
                let count = ratio.round().clamp(1., 64.);
                out.push((format!("{name}.surface.{key}"), count.to_string()));
            }
            out.push((format!("{name}.relief"), (self.depth / depth).to_string()));
        }
        out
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

/// What light passes through where a material has a `transmission` or `subsurface` map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Volume {
    /// Refractive index: 1.33 for water, 1.5 for window glass, 2.4 for diamond.
    pub ior: f64,
    /// Meters of material behind the surface. Zero is a thin sheet.
    pub thickness: f64,
    /// Meters that light goes on average inside a `subsurface` material before it turns.
    pub scatter: f64,
}
impl Default for Volume {
    fn default() -> Self {
        Self {
            ior: 1.5,
            thickness: 0.,
            scatter: 0.002,
        }
    }
}

/// The values as written: literals or `$parameters`.
#[derive(Debug, Clone)]
pub(crate) struct Declaration {
    pub line: usize,
    values: [String; 3],
    /// `ior`, `thickness` and `scatter`, which can be left out.
    volume: [Option<String>; 3],
}

const NAMES: [&str; 6] = ["width", "height", "depth", "ior", "thickness", "scatter"];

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
        let mut values: [Option<String>; 6] = Default::default();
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
            [Some(w), Some(h), Some(d), ior, thickness, scatter] => Ok(Self {
                line,
                values: [w, h, d],
                volume: [ior, thickness, scatter],
            }),
            _ => Err(EXPECTED.into()),
        }
    }
    pub fn volume(&self, params: &Params) -> Result<Volume, String> {
        let mut volume = Volume::default();
        let [ior, thickness, scatter] = &self.volume;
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
        if let Some(text) = scatter {
            let meters = "meters from 0.000001 to 1000";
            volume.scatter = number("scatter", text, params, 1e-6..=1e3, meters)?;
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
        for (key, value) in surface.fields() {
            params.insert(format!("surface.{key}"), value.to_string());
        }
        Ok(params)
    }
}
