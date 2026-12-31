//! What the samples of a picture add up to, and how light turns into colors on a screen.
use crate::mathlib::Math as _;
use crate::model::vector::{V, add, mul};

/// Sums over the samples of one pixel.
#[derive(Clone, Copy, Default)]
pub(super) struct Texel {
    /// Light of the even samples and of the odd ones.
    light: [V; 2],
    color: V,
    normal: V,
    far: f32,
}
/// What one path brings besides its light: the first surface that it met.
#[derive(Clone, Copy)]
pub(super) struct First {
    pub color: V,
    pub normal: V,
    pub far: f32,
}
impl Texel {
    pub fn add(&mut self, sample: u32, light: V, first: &First) {
        let half = &mut self.light[(sample & 1) as usize];
        *half = add(*half, light);
        self.color = add(self.color, first.color);
        self.normal = add(self.normal, first.normal);
        self.far += first.far;
    }
    pub fn halves(&self, samples: u32) -> [V; 2] {
        self.light.map(|l| mul(l, 2. / samples as f32))
    }
    pub fn light(&self, samples: u32) -> V {
        mul(add(self.light[0], self.light[1]), 1. / samples as f32)
    }
    /// Color of the surface, never zero.
    pub fn color(&self, samples: u32) -> V {
        self.color.map(|c| c / samples as f32 + 0.02)
    }
    pub fn guide(&self, samples: u32) -> [f32; 7] {
        let by = 1. / samples as f32;
        let ([a, b, c], [d, e, f]) = (mul(self.normal, by), mul(self.color, by));
        [a, b, c, d, e, f, self.far * by]
    }
}
pub(super) struct Film {
    pub size: [usize; 2],
    pub texels: Vec<Texel>,
    /// Samples of every pixel, an even number.
    pub samples: u32,
}

/// How bright light is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    /// Colors as they are up to a bright gray; lights roll off to white, as on film.
    #[default]
    Film,
    /// Cut off at white, to compare numbers.
    Linear,
}
impl Tone {
    pub(super) fn show(self, light: V) -> V {
        if self == Self::Linear {
            return light.map(|x| x.clamp(0., 1.));
        }
        // Where the curve leaves the straight line.
        const KNEE: f32 = 0.68;
        let peak = light[0].max(light[1]).max(light[2]);
        if peak <= KNEE {
            return light;
        }
        let over = (peak - KNEE) / (1. - KNEE);
        let shown = KNEE + (1. - KNEE) * (1. - (-over).m_exp());
        // Strong light loses its color.
        let pale = 1. - 1. / (0.12 * (peak - shown) + 1.);
        light.map(|x| {
            let x = x * shown / peak;
            x + (shown - x) * pale
        })
    }
}
/// Bytes for a screen. A little unevenness hides the steps between them in soft shades.
pub(super) fn bytes(light: V, tone: Tone, dither: f32) -> [u8; 3] {
    tone.show(light).map(|x| {
        let x = 255. * crate::linear_to_srgb(x);
        (x + dither).round().clamp(0., 255.) as u8
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn film_keeps_colors_and_never_turns_back() {
        let show = |x: f32| Tone::Film.show([x, 0.5 * x, 0.2 * x]);
        assert_eq!(show(0.5), [0.5, 0.25, 0.1]);
        let mut last = [0.; 3];
        for i in 1..400 {
            let now = show(i as f32 * 0.05);
            assert!((0..3).all(|c| now[c] >= last[c] && now[c] <= 1.));
            last = now;
        }
        assert!(last[2] > 0.6, "{last:?}");
    }
}
