//! What lies over a surface and what shines through it: a clear coat, the fibers of cloth
//! and light from behind a thin body. Shared by the previews and the final picture.
use crate::mathlib::Math as _;
use crate::studio::{self, Light};
use std::{f32::consts::PI, sync::LazyLock};
type V = [f32; 3];

fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// What a clear coat mirrors straight on, as varnish and epoxy do.
pub(crate) const COAT: f32 = 0.04;
/// Where a material has a coat or sheen and says nothing of its roughness.
pub(crate) const COAT_ROUGH: f32 = 0.03;
pub(crate) const SHEEN_ROUGH: f32 = 0.5;

/// A coat or sheen at one spot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Layers {
    /// Share of the spot under a clear coat, and the roughness of the coat.
    pub coat: [f32; 2],
    /// How much fiber stands on the spot, and how far its light is spread.
    pub sheen: [f32; 2],
    pub color: V,
}
impl Layers {
    /// None where nothing lies on the surface.
    pub fn new(coat: [f32; 2], sheen: [f32; 2], color: V) -> Option<Self> {
        let unit = |x: f32| x.clamp(0., 1.);
        let own = Self {
            coat: coat.map(unit),
            sheen: sheen.map(unit),
            color: color.map(unit),
        };
        (own.coat[0] > 0. || own.fiber() > 0.).then_some(own)
    }
    fn fiber(&self) -> f32 {
        self.sheen[0] * self.color[0].max(self.color[1]).max(self.color[2])
    }
}

/// Light of fibers that stand on end, which shows at the edge: A. Estevez and C. Kulla,
/// Production Friendly Microfacet Sheen BRDF, 2017, with the shadowing of D. Neubelt and
/// M. Pettineo, 2013. `way` and `view` by their cosines and that between normal and half.
pub(crate) fn sheen(rough: f32, way: f32, view: f32, half: f32) -> f32 {
    if way <= 0. || view <= 0. {
        return 0.;
    }
    let sharp = 1. / (rough * rough).max(0.01);
    let sin = (1. - half * half).max(0.).sqrt();
    let spread = (2. + sharp) * sin.m_powf(sharp) / (2. * PI);
    spread / (4. * (way + view - way * view)).max(1e-4)
}
const STEPS: usize = 16;
/// Share of even light that sheen gives back, by roughness, then by the cosine of the view.
static SHARES: LazyLock<Vec<f32>> = LazyLock::new(|| {
    const RINGS: usize = 48;
    const TURNS: usize = 48;
    let mut out = Vec::with_capacity(STEPS * STEPS);
    for rough in 0..STEPS {
        let rough = rough as f32 / (STEPS - 1) as f32;
        for cos in 0..STEPS {
            let z = (cos as f32 / (STEPS - 1) as f32).max(0.01);
            let x = (1. - z * z).sqrt();
            let mut sum = 0.;
            for i in 0..RINGS * TURNS {
                let up = ((i % RINGS) as f32 + 0.5) / RINGS as f32;
                let turn = PI * ((i / RINGS) as f32 + 0.5) / TURNS as f32;
                let side = (1. - up * up).sqrt();
                let between = x * side * turn.m_cos() + z * up;
                let half = (up + z) / (2. + 2. * between).max(1e-6).sqrt();
                sum += sheen(rough, up, z, half.min(1.)) * up;
            }
            out.push((2. * PI * sum / (RINGS * TURNS) as f32).min(1.));
        }
    }
    out
});
pub(crate) fn sheen_share(rough: f32, view: f32) -> f32 {
    let place = |x: f32| {
        let x = x.clamp(0., 1.) * (STEPS - 1) as f32;
        let i = (x as usize).min(STEPS - 2);
        (i, x - i as f32)
    };
    let ((r, s), (c, t)) = (place(rough), place(view));
    let row = |r: usize| SHARES[r * STEPS + c] * (1. - t) + SHARES[r * STEPS + c + 1] * t;
    row(r) * (1. - s) + row(r + 1) * s
}

/// A spot of a preview as its layers see it.
pub(crate) struct Spot {
    /// The shape without its relief, which a coat fills, and the eye, both in the frame of
    /// the studio's reflections.
    pub smooth: V,
    pub eye: V,
    /// Normal and eye in the frame of its lamps.
    pub normal: V,
    pub view: V,
}
/// What the studio shows of them.
pub(crate) struct Seen {
    /// Share of the light from below that comes through both.
    pub under: f32,
    /// Light from the coat as it leaves the fibers, and from the fibers.
    pub coat: V,
    pub fiber: V,
}

impl Layers {
    /// `lamps` have their direction and the light they bring to a surface that faces them;
    /// `all` comes from everywhere.
    pub fn seen(&self, at: &Spot, all: f32, lamps: [(V, V); 2], light: Light) -> Seen {
        let [weight, rough] = self.coat;
        let (mut through, mut coat) = (1., [0.; 3]);
        if weight > 0. {
            let edge = (1. - dot(at.smooth, at.eye).clamp(0., 1.)).m_powi(5);
            let grazing = (1. - rough).m_powi(2).max(COAT);
            through = 1. - weight * (COAT + (grazing - COAT) * edge);
            let base = [0.; 3];
            coat = studio::reflection(at.smooth, at.eye, base, rough, 0., COAT, light)
                .map(|x| x * weight);
        }
        let (mut left, mut fiber) = (1., [0.; 3]);
        if self.fiber() > 0. {
            let [weight, rough] = self.sheen;
            let view = dot(at.normal, at.view).clamp(0.02, 1.);
            let share = sheen_share(rough, view);
            left = 1. - self.fiber() * share;
            fiber = [all * share; 3];
            for (way, bright) in lamps {
                let facing = dot(at.normal, way);
                let sum: V = std::array::from_fn(|i| way[i] + at.view[i]);
                let half = dot(at.normal, sum) / dot(sum, sum).max(1e-9).sqrt();
                // A lamp is wide, so its light on fibers never peaks as that of a point.
                let back = (PI * sheen(rough, facing, view, half.clamp(0., 1.))).min(2.);
                fiber = std::array::from_fn(|i| fiber[i] + back * facing.max(0.) * bright[i]);
            }
            fiber = std::array::from_fn(|i| fiber[i] * weight * self.color[i]);
        }
        Seen {
            under: through * left,
            coat: coat.map(|x| x * left),
            fiber,
        }
    }
}

/// How a thin body scatters light from one side to the other.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Body {
    /// Share of the matte light that leaves behind, where the map is white.
    share: f32,
    /// The color goes deeper with the way through.
    deep: f32,
}
impl Body {
    /// Half of the light leaves on each side of a sheet. A thicker body keeps more of it on
    /// the side where it came from, as a slab does in which light wanders.
    pub fn new(volume: crate::Volume) -> Self {
        let paths = (volume.thickness / volume.scatter) as f32;
        Self {
            share: 0.5 / (1. + 0.75 * paths),
            deep: 1. + (0.5 * paths).min(7.),
        }
    }
    /// Share that passes where the map has this value, and its color.
    pub fn passed(self, subsurface: f32, base: V) -> (f32, V) {
        let color = match self.deep == 1. {
            true => base,
            false => base.map(|c| c.max(0.).m_powf(self.deep)),
        };
        (self.share * subsurface.clamp(0., 1.), color)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheen_shows_at_the_edge_and_never_makes_light() {
        for rough in [0., 0.1, 0.3, 0.5, 0.8, 1.] {
            for view in [0., 0.05, 0.3, 0.7, 1.] {
                let share = sheen_share(rough, view);
                assert!((0. ..=1.).contains(&share), "{rough} {view}: {share}");
            }
            assert!(sheen_share(rough, 0.15) > sheen_share(rough, 1.));
        }
    }
    #[test]
    fn a_thick_body_lets_less_and_deeper_light_through() {
        let body = |thickness| {
            Body::new(crate::Volume {
                thickness,
                ..Default::default()
            })
        };
        let (sheet, slab) = (
            body(0.).passed(1., [0.8; 3]),
            body(0.01).passed(1., [0.8; 3]),
        );
        assert_eq!(sheet, (0.5, [0.8; 3]));
        assert!(slab.0 < 0.2 && slab.1[0] < 0.5);
    }
}
