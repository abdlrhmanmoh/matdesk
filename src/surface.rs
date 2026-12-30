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

/// The three values as written: literals or `$parameters`.
#[derive(Debug, Clone)]
pub(crate) struct Declaration {
    pub line: usize,
    values: [String; 3],
}

const NAMES: [&str; 3] = ["width", "height", "depth"];

impl Declaration {
    /// Parse what stands between the parentheses.
    pub fn parse(line: usize, args: &str) -> Result<Self, String> {
        const EXPECTED: &str = "expected surface(width=1, height=1, depth=.01) in meters";
        let mut values: [Option<String>; 3] = Default::default();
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
            [Some(w), Some(h), Some(d)] => Ok(Self {
                line,
                values: [w, h, d],
            }),
            _ => Err(EXPECTED.into()),
        }
    }
    pub fn resolve(&self, params: &Params) -> Result<Surface, String> {
        let mut resolved = [0.; 3];
        for ((name, text), out) in NAMES.iter().zip(&self.values).zip(&mut resolved) {
            let literal = match text.strip_prefix('$') {
                Some(key) => params
                    .get(key)
                    .ok_or_else(|| format!("unknown parameter ${key}"))?,
                None => text,
            };
            *out = literal
                .parse()
                .ok()
                .filter(|x| (1e-6..=1e6).contains(x))
                .ok_or_else(|| {
                    format!("surface.{name}={literal}: expected meters from 0.000001 to 1000000")
                })?;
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
        let surface = self.resolve(params).map_err(|message| Error::Syntax {
            line: self.line,
            message,
        })?;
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
