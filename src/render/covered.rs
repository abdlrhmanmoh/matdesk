//! A surface with what lies over it, fibers above a clear coat above the surface itself, and
//! with the light that a thin body passes on to its other side.
//!
//! Each layer takes from those below it what it sends back itself, so a white thing stays
//! white. As in the OpenPBR model, 2024, without light that the layers pass back and forth.
use super::random::Dice;
use super::surface::{Bounce, Surface, bright};
use crate::layers::{self, Layers};
use crate::mathlib::Math as _;
use crate::model::vector::{V, add, beside, dot, mul, unit};
use std::f32::consts::PI;

struct Fiber {
    /// Weight and color.
    color: V,
    rough: f32,
}
pub(super) struct Covered {
    surface: Surface,
    normal: V,
    view: V,
    /// What is left of the surface under its layers.
    under: V,
    /// The mirror of a film in the surface, and its color and strength.
    film: Option<(Surface, V)>,
    /// The mirror of the coat and its strength.
    coat: Option<(Surface, f32)>,
    fiber: Option<Fiber>,
    /// Light that passes to the other side.
    passed: V,
    /// How often a ray follows the fibers, the coat, the way through and the film.
    odds: [f32; 4],
    /// Nothing of all this: the surface alone.
    plain: bool,
}
impl Covered {
    /// `smooth` is the normal of the coat, which fills the relief, `lies` that of the film, whose
    /// roughness is `rough`. `passed` is the share of
    /// matte light that goes through, and its color.
    pub fn new(
        surface: Surface,
        [normal, smooth, lies, view]: [V; 4],
        layers: Option<Layers>,
        [rough, blur]: [f32; 2],
        passed: Option<(f32, V)>,
    ) -> Self {
        let mut out = Self {
            surface,
            normal,
            view,
            under: [1.; 3],
            film: None,
            coat: None,
            fiber: None,
            passed: [0.; 3],
            odds: [0.; 4],
            plain: true,
        };
        let mut shares = [0.; 4];
        if let Some((share, color)) = passed {
            out.passed = out.surface.pass(share, color);
            shares[2] = bright(out.passed);
        }
        if let Some(l) = layers {
            if l.film[0] > 0. && l.film[1] > 0. {
                let color = layers::interference(l.film[1], dot(lies, view).max(0.));
                let color = mul(color, l.film[0]);
                let film = Surface::brushed(lies, view, [1.; 3], [rough, 1., 1.5], None);
                shares[3] = bright(color);
                out.under = color.map(|c| 1. - c);
                out.film = Some((film, color));
            }
            if l.coat[0] > 0. {
                let kinds = [l.coat[1].max(blur), 0., 1.5];
                let coat = Surface::brushed(smooth, view, [0.; 3], kinds, None);
                let share = l.coat[0] * coat.mirrored();
                out.cover(&mut shares, 1. - share);
                shares[1] = share;
                out.coat = Some((coat, l.coat[0]));
            }
            let color = l.color.map(|c| c * l.sheen[0]);
            let most = color[0].max(color[1]).max(color[2]);
            if most > 0. {
                let share = layers::sheen_share(l.sheen[1], dot(normal, view).max(0.));
                out.cover(&mut shares, 1. - most * share);
                shares[0] = bright(color) * share;
                out.fiber = Some(Fiber {
                    color,
                    rough: l.sheen[1],
                });
            }
        }
        out.passed = std::array::from_fn(|i| out.passed[i] * out.under[i]);
        shares[2] = bright(out.passed);
        out.plain = shares.iter().all(|s| *s <= 0.);
        if !out.plain {
            let own = out.surface.color();
            let below = bright(std::array::from_fn(|i| own[i] * out.under[i]));
            let all = (below + shares.iter().sum::<f32>()).max(1e-6);
            // Each is asked now and then, also where it gives little.
            let least = |s: f32| if s > 0. { (s / all).max(0.1) } else { 0. };
            out.odds = shares.map(least);
            let sum: f32 = out.odds.iter().sum();
            if sum > 0.9 {
                out.odds = out.odds.map(|o| o * 0.9 / sum);
            }
        }
        out
    }
    /// A new layer leaves this share to all below it.
    fn cover(&mut self, shares: &mut [f32; 4], left: f32) {
        self.under = mul(self.under, left);
        if let Some((_, color)) = &mut self.film {
            *color = mul(*color, left);
        }
        if let Some((_, weight)) = &mut self.coat {
            *weight *= left;
        }
        shares[1] *= left;
        shares[3] *= left;
    }
    /// Colors that a picture of this place is made of, to clean noise around them.
    pub fn color(&self) -> V {
        let own = self.surface.color();
        match self.plain {
            true => own,
            false => std::array::from_fn(|i| {
                let over = self.fiber.as_ref().map_or(0., |f| 0.5 * f.color[i]);
                let film = self.film.as_ref().map_or(0., |(_, color)| color[i]);
                own[i] * self.under[i] + self.passed[i] + over + film
            }),
        }
    }
    /// Whether light from behind is seen.
    pub fn thin(&self) -> bool {
        self.odds[2] > 0.
    }
    /// Share of the light from `way` that goes to the eye, and how likely `bounce` goes there.
    pub fn answer(&self, way: V) -> (V, f32) {
        if self.plain {
            return self.surface.answer(way);
        }
        let facing = dot(way, self.normal);
        if facing < 0. {
            let share = self.passed.map(|c| -c * facing / PI);
            return (share, -self.odds[2] * facing / PI);
        }
        let (share, density) = self.surface.answer(way);
        let mut share: V = std::array::from_fn(|i| share[i] * self.under[i]);
        let rest = 1. - self.odds.iter().sum::<f32>();
        let mut density = density * rest;
        if let Some((coat, weight)) = &self.coat {
            let (own, chance) = coat.answer(way);
            share = add(share, mul(own, *weight));
            density += self.odds[1] * chance;
        }
        if let Some((film, color)) = &self.film {
            let (own, chance) = film.answer(way);
            share = std::array::from_fn(|i| share[i] + own[i] * color[i]);
            density += self.odds[3] * chance;
        }
        if let Some(f) = &self.fiber {
            let half = dot(unit(add(way, self.view)), self.normal);
            let view = dot(self.view, self.normal);
            let own = layers::sheen(f.rough, facing, view, half.clamp(0., 1.));
            share = add(share, mul(f.color, own * facing));
            density += self.odds[0] * facing / PI;
        }
        (share, density)
    }
    pub fn bounce(&self, dice: &mut Dice) -> Option<Bounce> {
        if self.plain {
            return self.surface.bounce(dice);
        }
        let [fiber, coat, through, film] = self.odds;
        let chosen = dice.one();
        let matte = |up: f32, dice: &mut Dice| {
            let [a, b] = dice.pair();
            let (sin, cos) = (2. * PI * a).m_sin_cos();
            let sides = beside(self.normal);
            let r = b.sqrt();
            let flat = add(mul(sides[0], r * cos), mul(sides[1], r * sin));
            let way = add(flat, mul(self.normal, up * (1. - b).max(0.).sqrt()));
            Some((unit(way), false))
        };
        let (way, smooth) = if chosen < fiber {
            matte(1., dice)
        } else if chosen < fiber + through {
            matte(-1., dice)
        } else {
            let at = chosen - fiber - through;
            let from = match (&self.coat, &self.film) {
                (Some((surface, _)), _) if at < coat => surface,
                (_, Some((surface, _))) if at < coat + film => surface,
                _ => &self.surface,
            };
            from.bounce(dice).map(|b| (b.way, b.smooth))
        }?;
        let (share, density) = self.answer(way);
        (density > 1e-12).then(|| Bounce {
            way,
            share: share.map(|x| x / density),
            density,
            smooth,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::vector::sub;

    fn covered(layers: Layers, passed: Option<(f32, V)>, view: V) -> Covered {
        let up = [0., 0., 1.];
        let below = Surface::brushed(up, view, [1.; 3], [0.6, 0., 1.5], None);
        Covered::new(below, [up, up, up, view], Some(layers), [0.6, 0.], passed)
    }
    /// In light that is the same from everywhere a white thing cannot be seen, whatever lies
    /// on it, and chances fit what is drawn.
    #[test]
    fn layers_lose_and_make_no_light() {
        for (coat, sheen, passed, film) in [
            ([1., 0.1], [0., 0.5], None, [0.; 2]),
            ([1., 0.6], [0., 0.5], None, [0.; 2]),
            ([0., 0.], [1., 0.3], None, [0.; 2]),
            ([0.5, 0.2], [0.7, 0.6], None, [0.; 2]),
            ([0., 0.], [0., 0.5], Some((0.5, [1.; 3])), [0.; 2]),
            ([0., 0.], [0., 0.5], None, [1., 0.3]),
            ([0.6, 0.2], [0.3, 0.5], Some((0.3, [1.; 3])), [0.7, 0.45]),
            ([0.8, 0.1], [0.4, 0.5], Some((0.3, [1.; 3])), [0.; 2]),
        ] {
            for z in [1., 0.7, 0.3_f32] {
                let view = [(1. - z * z).sqrt(), 0., z];
                let layers = Layers::new(coat, sheen, [1.; 3], film).unwrap_or_default();
                let s = covered(layers, passed, view);
                const N: u32 = 1 << 14;
                let mut sum = 0.;
                let mut below = 0;
                for i in 0..N {
                    if let Some(b) = s.bounce(&mut Dice::new(9, i)) {
                        sum += b.share[0];
                        below += u32::from(b.way[2] < 0.);
                    }
                }
                let sum = sum / N as f32;
                assert!((sum - 1.).abs() < 0.03, "{coat:?} {sheen:?} {z}: {sum}");
                assert_eq!(below > 0, passed.is_some());
            }
        }
    }
    #[test]
    fn a_coat_mirrors_apart_from_the_surface() {
        let view = unit([0.5, 0., 0.9]);
        let way = sub(mul([0., 0., 1.], 2. * view[2]), view);
        let light = |coat| {
            let layers = Layers::new([coat, 0.1], [0.; 2], [1.; 3], [0.; 2]).unwrap_or_default();
            covered(layers, None, view).answer(way).0[0]
        };
        assert!(light(1.) > 3. * light(0.));
    }
}
