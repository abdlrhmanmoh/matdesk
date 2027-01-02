//! What light does where it meets a surface: a mirror of tiny facets over a matte ground,
//! or clear glass.
//!
//! Facets after Walter and others 2007 (GGX) with the height-correlated shadowing of Heitz
//! 2014, drawn as in Dupuy and Benyoub 2023. The light that facets pass on among themselves
//! is given back as in Turquin 2019, so a white metal of any roughness loses nothing.
use super::random::Dice;
use crate::mathlib::Math as _;
use crate::model::vector::{V, add, beside, cross, dot, mul, sub, unit};
use std::{f32::consts::PI, sync::LazyLock};

const STEPS: usize = 32;
/// Mirrored share of a surface that mirrors everything straight on, and what that lacks
/// towards 1 at the edge: by roughness, then by the root of the cosine of the view.
static SHARES: LazyLock<Vec<[f32; 2]>> = LazyLock::new(|| {
    const SAMPLES: u32 = 1024;
    let mut out = Vec::with_capacity(STEPS * STEPS);
    for rough in 0..STEPS {
        let alpha = alpha(rough as f32 / (STEPS - 1) as f32);
        for cos in 0..STEPS {
            let z = (cos as f32 / (STEPS - 1) as f32).m_powi(2).max(1e-3);
            let view = [(1. - z * z).max(0.).sqrt(), 0., z];
            let mut sum = [0.; 2];
            for i in 0..SAMPLES {
                let half = facet(view, alpha, Dice::new(1, i).pair());
                let facing = dot(view, half);
                let way = sub(mul(half, 2. * facing), view);
                if way[2] > 0. {
                    let kept = seen(view[2], way[2], alpha) / seen_one(view[2], alpha);
                    let edge = (1. - facing).max(0.).m_powi(5);
                    sum[0] += kept * (1. - edge);
                    sum[1] += kept * edge;
                }
            }
            out.push(sum.map(|x| x / SAMPLES as f32));
        }
    }
    out
});
fn shares(rough: f32, cos: f32) -> [f32; 2] {
    let place = |x: f32| {
        let x = x.clamp(0., 1.) * (STEPS - 1) as f32;
        let i = (x as usize).min(STEPS - 2);
        (i, x - i as f32)
    };
    let ((r, s), (c, t)) = (place(rough), place(cos.max(0.).sqrt()));
    let table = &*SHARES;
    std::array::from_fn(|k| {
        let row = |r: usize| table[r * STEPS + c][k] * (1. - t) + table[r * STEPS + c + 1][k] * t;
        row(r) * (1. - s) + row(r + 1) * s
    })
}

fn alpha(rough: f32) -> f32 {
    (rough * rough).max(1e-3)
}
/// How many facets look along `half`.
fn spread_along([x, y, z]: V, [a, b]: [f32; 2]) -> f32 {
    let d = (x / a).m_powi(2) + (y / b).m_powi(2) + z * z;
    1. / (PI * a * b * d * d).max(1e-20)
}
fn spread(z: f32, alpha: f32) -> f32 {
    let a = alpha * alpha;
    let d = z * z * (a - 1.) + 1.;
    a / (PI * d * d).max(1e-20)
}
fn hidden(z: f32, alpha: f32) -> f32 {
    let t = (1. - z * z).max(0.) / (z * z).max(1e-12);
    0.5 * ((1. + alpha * alpha * t).sqrt() - 1.)
}
fn seen_one(z: f32, alpha: f32) -> f32 {
    1. / (1. + hidden(z, alpha))
}
fn seen(view: f32, way: f32, alpha: f32) -> f32 {
    1. / (1. + hidden(view, alpha) + hidden(way, alpha))
}
/// The same with a roughness of its own for each side.
fn hidden_along([x, y, z]: V, [a, b]: [f32; 2]) -> f32 {
    let t = ((a * x).m_powi(2) + (b * y).m_powi(2)) / (z * z).max(1e-12);
    0.5 * ((1. + t).sqrt() - 1.)
}
/// One of the facets that the eye sees, in the frame of the surface.
fn facet(view: V, alpha: f32, pair: [f32; 2]) -> V {
    facet_along(view, [alpha; 2], pair)
}
fn facet_along(view: V, [across, up]: [f32; 2], [a, b]: [f32; 2]) -> V {
    let v = unit([across * view[0], up * view[1], view[2]]);
    let z = (1. - b) * (1. + v[2]) - v[2];
    let r = (1. - z * z).max(0.).sqrt();
    let (sin, cos) = (2. * PI * a).m_sin_cos();
    let h = add([r * cos, r * sin, z], v);
    unit([across * h[0], up * h[1], h[2].max(1e-7)])
}

/// Share that glass mirrors, from outside or from within. 1 beyond the critical angle.
pub(super) fn mirrored(cos: f32, ratio: f32) -> f32 {
    let rest = 1. - ratio * ratio * (1. - cos * cos);
    if rest <= 0. {
        return 1.;
    }
    let inner = rest.sqrt();
    let p = (cos - ratio * inner) / (cos + ratio * inner);
    let s = (ratio * cos - inner) / (ratio * cos + inner);
    0.5 * (p * p + s * s)
}
/// Where a ray goes on behind a surface with this normal, `view` pointing back along it.
pub(super) fn bent(view: V, normal: V, ratio: f32) -> Option<V> {
    let cos = dot(view, normal);
    let rest = 1. - ratio * ratio * (1. - cos * cos);
    (rest > 0.).then(|| sub(mul(normal, ratio * cos - rest.sqrt()), mul(view, ratio)))
}

/// The surface at one place, ready to be lit.
pub(super) struct Surface {
    normal: V,
    sides: [V; 2],
    /// Towards the eye, in the frame of the surface.
    view: V,
    alpha: f32,
    /// Along and across a highlight that is drawn out, if it is.
    grain: Option<[f32; 2]>,
    /// Color of the mirror straight on.
    straight: V,
    /// Scale that gives back what facets pass on.
    returned: V,
    matte: V,
    /// Share of even light that the mirror sends to the eye.
    mirror: f32,
    /// What the matte part would be of a white surface.
    body: f32,
    /// How often the mirror is chosen.
    chance: f32,
}
pub(super) struct Bounce {
    pub way: V,
    /// Light that comes back along the path per light from there.
    pub share: V,
    pub density: f32,
    pub smooth: bool,
}

pub(super) fn bright(c: V) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

impl Surface {
    #[cfg(test)]
    fn new(normal: V, view: V, base: V, rough: f32, metal: f32, ior: f32) -> Self {
        Self::brushed(normal, view, base, [rough, metal, ior], None)
    }
    /// With highlights that are drawn out along a direction in the plane of the surface.
    pub fn brushed(
        normal: V,
        view: V,
        base: V,
        [rough, metal, ior]: [f32; 3],
        grain: Option<(V, f32)>,
    ) -> Self {
        let sides = match grain {
            Some((along, _)) => [along, cross(normal, along)],
            None => beside(normal),
        };
        let grain = grain.map(|(_, strength)| {
            crate::studio::drawn_out(rough, strength).map(|alpha| alpha.max(1e-3))
        });
        let view = [dot(view, sides[0]), dot(view, sides[1]), dot(view, normal)];
        let view = [view[0], view[1], view[2].max(1e-3)];
        let plain = ((ior - 1.) / (ior + 1.)).m_powi(2);
        let straight = base.map(|c| plain * (1. - metal) + c * metal);
        let alpha = alpha(rough);
        let [a, b] = match grain {
            None => shares(rough, view[2]),
            // Between what both roughnesses hide, nearer to the wide one; fits within 5%.
            Some(sides) => {
                let [a, b] = sides.map(|alpha| shares(alpha.sqrt(), view[2]));
                [0, 1].map(|k| 0.65 * a[k] + 0.35 * b[k])
            }
        };
        let lost = 1. / (a + b).max(0.05) - 1.;
        let once = |f: f32| f * a + b;
        let mirror = |f: f32| once(f) * (1. + f * lost);
        // Of a surface that is partly metal each part gives back its own.
        let whole = base.map(|c| metal * mirror(c) + (1. - metal) * mirror(plain));
        let returned = std::array::from_fn(|i| whole[i] / once(straight[i]).max(1e-6));
        let matte = base.map(|c| c * (1. - metal) * (1. - mirror(plain)).max(0.));
        let body = (1. - metal) * (1. - mirror(plain)).max(0.);
        let mirror = bright(whole);
        let chance = mirror / (mirror + bright(matte)).max(1e-6);
        Self {
            normal,
            sides,
            view,
            alpha,
            grain,
            straight,
            returned,
            matte,
            body,
            mirror,
            chance: match bright(matte) > 0. {
                true => chance.clamp(0.1, 0.95),
                false => 1.,
            },
        }
    }
    /// Facets that look along `half`, and what of them is in sight of the eye alone and of
    /// both the eye and the light.
    fn facets(&self, half: V, way: V) -> [f32; 3] {
        match self.grain {
            None => [
                spread(half[2], self.alpha),
                seen_one(self.view[2], self.alpha),
                seen(self.view[2], way[2], self.alpha),
            ],
            Some(sides) => {
                let [eye, light] = [self.view, way].map(|v| hidden_along(v, sides));
                [
                    spread_along(half, sides),
                    1. / (1. + eye),
                    1. / (1. + eye + light),
                ]
            }
        }
    }
    /// Gives a share of the matte light to the other side, where it has a color of its own.
    pub fn pass(&mut self, share: f32, color: V) -> V {
        let given = std::array::from_fn(|i| self.body * share * color[i]);
        self.matte = mul(self.matte, 1. - share);
        given
    }
    /// Share of even light that the mirror alone sends to the eye.
    pub fn mirrored(&self) -> f32 {
        self.mirror
    }
    /// Colors that a picture of this place is made of, to clean noise around them.
    pub fn color(&self) -> V {
        std::array::from_fn(|i| self.matte[i] + self.straight[i] * self.returned[i])
    }
    fn local(&self, way: V) -> V {
        [
            dot(way, self.sides[0]),
            dot(way, self.sides[1]),
            dot(way, self.normal),
        ]
    }
    fn world(&self, [x, y, z]: V) -> V {
        let across = add(mul(self.sides[0], x), mul(self.sides[1], y));
        add(across, mul(self.normal, z))
    }
    /// Share of the light from `way` that goes to the eye, and how likely `bounce` goes there.
    pub fn answer(&self, way: V) -> (V, f32) {
        let way = self.local(way);
        if way[2] <= 0. {
            return ([0.; 3], 0.);
        }
        let half = unit(add(way, self.view));
        let edge = (1. - dot(self.view, half)).max(0.).m_powi(5);
        let [facets, one, both] = self.facets(half, way);
        let facets = facets / (4. * self.view[2]);
        let mirror = facets * both;
        let share = std::array::from_fn(|i| {
            let f = self.straight[i];
            (f + (1. - f) * edge) * self.returned[i] * mirror + self.matte[i] * way[2] / PI
        });
        let density = self.chance * facets * one + (1. - self.chance) * way[2] / PI;
        (share, density)
    }
    pub fn bounce(&self, dice: &mut Dice) -> Option<Bounce> {
        let smooth = dice.one() < self.chance;
        let [a, b] = dice.pair();
        let way = if smooth {
            let half = match self.grain {
                Some(sides) => facet_along(self.view, sides, [a, b]),
                None => facet(self.view, self.alpha, [a, b]),
            };
            sub(mul(half, 2. * dot(self.view, half)), self.view)
        } else {
            let (sin, cos) = (2. * PI * a).m_sin_cos();
            let r = b.sqrt();
            [r * cos, r * sin, (1. - b).max(0.).sqrt()]
        };
        if way[2] <= 0. {
            return None;
        }
        let way = unit(self.world(way));
        let (share, density) = self.answer(way);
        (density > 1e-12).then(|| Bounce {
            way,
            share: share.map(|x| x / density),
            density,
            smooth: smooth && self.grain.map_or(self.alpha, |[a, _]| a) < 0.1,
        })
    }
}

/// One facet of rough glass, facing the eye.
pub(super) fn glass_facet(normal: V, view: V, rough: f32, dice: &mut Dice) -> V {
    let pair = dice.pair();
    if rough < 0.02 {
        return normal;
    }
    let sides = beside(normal);
    let local = [dot(view, sides[0]), dot(view, sides[1]), dot(view, normal)];
    let [x, y, z] = facet(local, alpha(rough), pair);
    unit(add(add(mul(sides[0], x), mul(sides[1], y)), mul(normal, z)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_light(surface: &Surface) -> V {
        const N: u32 = 4096;
        let mut sum = [0.; 3];
        for i in 0..N {
            let mut dice = Dice::new(9, i);
            if let Some(b) = surface.bounce(&mut dice) {
                sum = add(sum, b.share);
            }
        }
        sum.map(|x| x / N as f32)
    }
    /// In light that is the same from everywhere a white thing cannot be seen.
    #[test]
    fn white_surfaces_lose_and_make_no_light() {
        let up = [0., 0., 1.];
        for rough in [0., 0.1, 0.3, 0.5, 0.8, 1.] {
            for metal in [0., 0.5, 1.] {
                for z in [1., 0.7, 0.3, 0.1_f32] {
                    let view = [(1. - z * z).sqrt(), 0., z];
                    let s = Surface::new(up, view, [1.; 3], rough, metal, 1.5);
                    let [r, ..] = all_light(&s);
                    assert!((r - 1.).abs() < 0.02, "{rough} {metal} {z}: {r}");
                }
            }
        }
    }
    /// Drawn out highlights give back about what comes in.
    #[test]
    fn brushed_surfaces_keep_their_light_and_zero_changes_nothing() {
        let up = [0., 0., 1.];
        for rough in [0.2, 0.4, 0.7] {
            for turn in [0., 0.7, 1.57_f32] {
                let view = unit([0.5, 0.1, 0.8]);
                let along = [turn.m_cos(), turn.m_sin(), 0.];
                let new = |strength| {
                    let grain = Some((along, strength));
                    Surface::brushed(up, view, [1.; 3], [rough, 1., 1.5], grain)
                };
                for strength in [0.3, 0.8, 1.] {
                    let [r, ..] = all_light(&new(strength));
                    assert!((0.9..1.08).contains(&r), "{rough} {turn} {strength}: {r}");
                }
                let way = unit([-0.3, 0.2, 0.9]);
                let (plain, none) = (Surface::new(up, view, [1.; 3], rough, 1., 1.5), new(0.));
                let gap = plain.answer(way).0[0] - none.answer(way).0[0];
                assert!(gap.abs() < 1e-3 * plain.answer(way).0[0], "{gap}");
            }
        }
    }
    #[test]
    fn chances_add_up_to_one() {
        let up = [0., 0., 1.];
        for rough in [0.3, 0.6, 1.] {
            let s = Surface::new(up, unit([0.6, 0.1, 0.8]), [0.5; 3], rough, 0.2, 1.5);
            const N: u32 = 200;
            let mut sum = 0.;
            for i in 0..N * N {
                let z = ((i % N) as f32 + 0.5) / N as f32;
                let (sin, cos) = (2. * PI * ((i / N) as f32 + 0.5) / N as f32).m_sin_cos();
                let r = (1. - z * z).sqrt();
                sum += s.answer([r * cos, r * sin, z]).1;
            }
            let all = 2. * PI * sum / (N * N) as f32;
            // Facets may also throw light into the ground.
            assert!(all < 1.005 && all > 0.8, "{rough}: {all}");
        }
    }
    #[test]
    fn glass_bends_as_snell_says() {
        let view = unit([0.6, 0., 0.8]);
        let inside = bent(view, [0., 0., 1.], 1. / 1.5).unwrap();
        assert!((inside[0] + 0.4).abs() < 1e-6 && inside[2] < 0.);
        assert!((mirrored(1., 1. / 1.5) - 0.04).abs() < 1e-6);
        assert_eq!(mirrored(0.2, 1.5), 1.);
    }
}
