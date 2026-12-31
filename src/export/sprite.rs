//! Color and opacity in one picture, for effects, icons and frames that are no tile.
use super::{Format, Image, encode, painted};
use crate::{Depth, Error, Pixels, RgbField, Run, Session, inspect::MAPS, linear_to_srgb};

/// `base_color` cut out by `opacity`. Nothing else of a material is needed.
pub struct Sprite<'a> {
    color: &'a RgbField,
    /// `None` is solid everywhere.
    opacity: Option<Pixels<'a, f32>>,
}

/// What a sprite is shown on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ground {
    Board,
    Black,
    White,
}
impl Ground {
    /// Brightness on screen. The board has `square` pixels per field.
    fn level(self, [x, y]: [usize; 2], square: usize) -> f32 {
        match self {
            Self::Black => 0.,
            Self::White => 1.,
            Self::Board if (x / square + y / square).is_multiple_of(2) => 0.42,
            Self::Board => 0.3,
        }
    }
}

impl<'a> Sprite<'a> {
    pub fn new(run: &'a Run) -> Result<Self, Error> {
        let wrong = |what| Error::InvalidParameter(what);
        Ok(Self {
            color: (run.color("base_color")).ok_or(wrong("a sprite needs a color base_color"))?,
            opacity: match run.contains("opacity") {
                false => None,
                true => Some(
                    run.get("opacity")
                        .ok_or(wrong("expected scalar opacity"))?
                        .pixels(),
                ),
            },
        })
    }
    /// Color as seen on screen, and the share of a texel that is covered.
    fn texel(&self, i: usize) -> ([f32; 3], f32) {
        let color = self.color.pixels()[i];
        let cover = self.opacity.map_or(1., |o| o[i].clamp(0., 1.));
        (color.map(|x| linear_to_srgb(x.clamp(0., 1.))), cover)
    }
    fn texels(&self) -> usize {
        self.color.pixels().len()
    }
    /// Red, green, blue and alpha. `premultiplied` has the color, as the file holds it,
    /// times alpha.
    pub fn image(&self, premultiplied: bool, depth: Depth) -> Image {
        let samples = (0..self.texels()).flat_map(|i| {
            let ([r, g, b], a) = self.texel(i);
            let k = if premultiplied { a } else { 1. };
            [r * k, g * k, b * k, a]
        });
        encode(self.color.dimensions(), 4, depth, samples)
    }
    /// Laid over a ground the way most 2D programs do it, with the values on screen.
    pub fn over(&self, ground: Ground) -> Image {
        let [w, h] = self.color.dimensions();
        let square = (w.max(h) as usize / 32).max(4);
        Image {
            dimensions: [w, h],
            format: Format::Rgb8,
            bytes: painted(self.texels(), 3, |i, out| {
                let (color, a) = self.texel(i);
                let below = ground.level([i % w as usize, i / w as usize], square);
                for (out, x) in out.iter_mut().zip(color) {
                    *out = super::byte(x * a + below * (1. - a));
                }
            }),
        }
    }
    /// Shares of the picture that are solid and empty, and the borders that it reaches.
    pub fn cover(&self) -> ([f64; 2], Vec<&'static str>) {
        // One step of an 8-bit file.
        const STEP: f32 = 0.5 / 255.;
        let [w, h] = self.color.dimensions().map(|n| n as usize);
        let count = |test: &dyn Fn(f32) -> bool| {
            let n = (0..w * h).filter(|i| test(self.texel(*i).1)).count();
            n as f64 / (w * h) as f64
        };
        let seen = |i: usize| self.texel(i).1 > STEP;
        let borders = [
            ("top", (0..w).any(seen)),
            ("bottom", (0..w).any(|x| seen((h - 1) * w + x))),
            ("left", (0..h).any(|y| seen(y * w))),
            ("right", (0..h).any(|y| seen(y * w + w - 1))),
        ];
        (
            [count(&|a| a >= 1. - STEP), count(&|a| a <= STEP)],
            borders
                .into_iter()
                .filter_map(|(side, seen)| seen.then_some(side))
                .collect(),
        )
    }
}

impl Session {
    /// The document declares color and opacity, but not all maps of a material.
    pub fn is_sprite(&self) -> bool {
        let outputs = self.definition().outputs();
        let has = |name: &str| outputs.iter().any(|out| out == name);
        has("base_color") && has("opacity") && !MAPS.into_iter().all(has)
    }
}
