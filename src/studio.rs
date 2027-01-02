//! What surfaces reflect in previews: a sky over a dark floor, a tall window to the upper
//! left and a strip of light behind the right shoulder. Computed, not loaded. Blurred by
//! roughness in closed form, so a preview costs no samples and has no noise.

use crate::mathlib::Math as _;
type V = [f32; 3];

fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn mix(a: V, b: V, t: f32) -> V {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
/// A step from 0 to 1 around zero, blurred over about `width`.
fn soft(x: f32, width: f32) -> f32 {
    0.5 + 0.5 * (1.3 * x / width).m_tanh()
}

/// A bright rectangle seen along `axis`, `half` its half sides as tangents.
struct Lamp {
    axis: V,
    right: V,
    up: V,
    half: [f32; 2],
    color: V,
    /// Half width of the bars that split it in four, or zero.
    bars: f32,
}

// Axes are orthonormal: x to the right, y up, z towards the viewer.
const WINDOW: Lamp = Lamp {
    axis: [-0.6, 0.64, 0.48],
    right: [0.624_695, 0., 0.780_869],
    up: [0.499_756, 0.768_375, -0.399_805],
    half: [0.34, 0.46],
    color: [7.2, 7., 6.6],
    bars: 0.035,
};
const STRIP: Lamp = Lamp {
    axis: [0.851_278, 0.480_722, -0.210_316],
    right: [-0.239_847, 0., -0.970_811],
    up: [-0.466_69, 0.876_873, 0.115_3],
    half: [0.12, 0.7],
    color: [2.1, 2.5, 3.1],
    bars: 0.,
};

/// The wide soft light of [`Light::Even`], with no color of its own.
const BOX: Lamp = Lamp {
    half: [0.55, 0.55],
    color: [1.; 3],
    bars: 0.,
    ..WINDOW
};

impl Lamp {
    fn seen(&self, direction: V, blur: f32) -> f32 {
        let ahead = dot(direction, self.axis);
        if ahead <= 0.05 {
            return 0.;
        }
        let at = [dot(direction, self.right), dot(direction, self.up)].map(|x| x / ahead);
        let band = |x: f32, half: f32| soft(x + half, blur) - soft(x - half, blur);
        let open = |a: usize| {
            let bar = if self.bars > 0. {
                band(at[a], self.bars)
            } else {
                0.
            };
            band(at[a], self.half[a]) - bar
        };
        // Light from the side fades instead of ending at the plane of the lamp.
        (open(0) * open(1)).max(0.) * ((ahead - 0.05) / 0.3).min(1.)
    }
}

/// Light from one direction, averaged over the lobe of a surface with this roughness.
fn surroundings(direction: V, roughness: f32, light: Light) -> V {
    let blur = 0.012 + 1.1 * roughness * roughness;
    let height = direction[1];
    if light == Light::Even {
        let dome = 0.42 + 0.5 * soft(height, 0.9 + 0.6 * blur);
        return [dome + 0.9 * BOX.seen(direction, 0.12 + blur); 3];
    }
    let floor = mix(
        [0.3, 0.29, 0.28],
        [0.56, 0.54, 0.52],
        soft(height + 0.3, 0.3 + blur),
    );
    let sky = mix(
        [1.16, 1.2, 1.26],
        [0.5, 0.55, 0.64],
        soft(height - 0.9, 0.2 + blur),
    );
    let mut light = mix(floor, sky, soft(height, 0.22 + 0.6 * blur));
    for lamp in [WINDOW, STRIP] {
        let seen = lamp.seen(direction, blur);
        light = std::array::from_fn(|i| light[i] + seen * lamp.color[i]);
    }
    light
}

/// Turns a plane that faces the viewer into a floor of the studio, the top of the tile
/// towards the window. Mirrors the scene, so use it for reflections only.
pub(crate) fn lay([x, y, z]: V) -> V {
    [x, z, y]
}
/// Towards the eye from such a floor, in the frame of the plane.
pub(crate) const ABOVE: V = [0., -0.743, 0.669];

/// Share of light that a surface of this refractive index mirrors straight on.
pub(crate) fn mirror(ior: f32) -> f32 {
    ((ior - 1.) / (ior + 1.)).m_powi(2)
}

/// Where the light of a preview comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Light {
    /// From the studio, with a checkered board behind transparent things.
    #[default]
    Front,
    /// From a bright sky behind, seen from a dim room, as a window by day.
    Behind,
    /// From a wide gray dome with one soft box: no window to burn out, no tint, little shade.
    /// The same for every material, to compare colors and roughness.
    Even,
    /// The studio, with a chart behind transparent things: a red ball and bars that nearly
    /// touch the glass, a blue ball and bars far behind it.
    Chart,
}
impl Light {
    /// Names that `parse` knows, for messages.
    pub const NAMES: &str = "front, behind, even or chart";
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "front" => Some(Self::Front),
            "behind" => Some(Self::Behind),
            "even" => Some(Self::Even),
            "chart" => Some(Self::Chart),
            _ => None,
        }
    }
    /// Share of the studio light that reaches the front.
    pub(crate) fn front(self) -> f32 {
        match self {
            Self::Front | Self::Even => 1.,
            Self::Behind => 0.22,
            Self::Chart => 0.5,
        }
    }
    /// How much a matte surface gets from everywhere, from the key light and from the rim,
    /// given what the studio has there.
    pub(crate) fn matte(self, studio: V) -> V {
        match self {
            Self::Even => [0.55, 0.55, 0.],
            _ => studio,
        }
    }
    /// What lies behind transparent things, `at` in the units of [`board`].
    pub(crate) fn backdrop(self, at: [f32; 2], roughness: f32) -> V {
        match self {
            Self::Front | Self::Even => board(at, roughness),
            Self::Behind => sky(at, roughness),
            Self::Chart => chart(at, roughness),
        }
    }
    /// Light on the back of a body, as it lies on a matte surface. Only a sky behind the
    /// material is bright enough to be seen through one that scatters.
    pub(crate) fn rear(self) -> Option<V> {
        (self == Self::Behind).then_some([1.9, 1.92, 2.])
    }
    /// Linear light as the picture shows it. Against a sky the bright end rolls off as on
    /// film, so that pale glass keeps its color.
    pub(crate) fn expose(self, x: f32) -> f32 {
        match self {
            Self::Front | Self::Even | Self::Chart => x,
            Self::Behind => 1. - (-x.max(0.)).m_exp(),
        }
    }
}

/// A light and how long the picture is exposed to it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lighting {
    pub light: Light,
    /// Times as bright; 1 is the usual picture.
    gain: f32,
}
impl From<Light> for Lighting {
    fn from(light: Light) -> Self {
        Self { light, gain: 1. }
    }
}
impl Lighting {
    /// Stops that [`Lighting::new`] takes.
    pub const STOPS: std::ops::RangeInclusive<f64> = -6. ..=6.;
    /// In stops: 1 is twice as bright, -1 half.
    pub fn new(light: Light, stops: f64) -> Self {
        let gain = 2_f32.m_powf(stops as f32);
        Self { light, gain }
    }
    /// Linear light as the picture shows it.
    pub(crate) fn expose(self, x: f32) -> f32 {
        self.light.expose(self.gain * x)
    }
    /// What shines by itself gets brighter with the rest.
    pub(crate) fn glow(self, glow: V) -> V {
        glow.map(|x| x * self.gain)
    }
}

/// An overcast sky with faint broad clouds. It repeats with the tile.
fn sky(at: [f32; 2], roughness: f32) -> V {
    use std::f32::consts::TAU;
    let [x, y] = at.map(|t| t * TAU);
    // Frost hides the clouds.
    let clouds = 0.42 / (1. + 6. * roughness * roughness);
    let shape = (2. * x + (y + 1.).m_sin() * 1.3).m_sin() * (3. * y + x.m_cos()).m_cos()
        + 0.5 * (5. * x + 2. * y).m_sin() * (4. * y - x).m_sin();
    let bright = 1.9 * (1. + clouds * shape);
    [bright, bright * 1.01, bright * 1.05]
}

/// Two balls and two sets of bars on a pale ground. Frosted glass blurs what lies behind it by
/// the distance, so the near ones stay readable long after the far ones are gone; something
/// opaque hides both. It repeats with the tile.
fn chart(at: [f32; 2], roughness: f32) -> V {
    use std::f32::consts::{PI, TAU};
    const BARS: f32 = 14.;
    let [x, y] = at.map(|t| (t + 0.5) - (t + 0.5).floor());
    let far = x >= 0.5;
    let blur = 0.003 + if far { 0.55 } else { 0.06 } * roughness * roughness;
    let x = x - if far { 0.75 } else { 0.25 };
    let ground = [0.78, 0.77, 0.74];
    let ball = if far {
        [0.05, 0.16, 0.5]
    } else {
        [0.6, 0.07, 0.04]
    };
    let light = mix(ground, ball, soft(0.14 - x.m_hypot(y - 0.72), blur));
    let inside = soft(0.16 - x.abs(), blur) * soft(0.13 - (y - 0.3).abs(), blur);
    let fade = (-2. * (PI * BARS * blur).m_powi(2) * 0.3).m_exp();
    let wave = ((x * BARS * TAU).m_cos() / (0.08 + 12. * blur)).m_tanh();
    mix(light, [0.02; 3], inside * (0.5 + 0.5 * fade * wave))
}

/// A checkered board behind transparent things, `at` in units of eight fields.
pub(crate) fn board(at: [f32; 2], roughness: f32) -> V {
    use std::f32::consts::{PI, TAU};
    let blur = 0.015 + 0.9 * roughness * roughness;
    // One wave spans two fields. Blur softens the edges first, then the whole pattern.
    let fade = (-2. * (PI * 4. * blur).m_powi(2) * 0.1).m_exp();
    let wave = |x: f32| ((x * 4. * TAU).m_sin() / (0.1 + 12. * blur)).m_tanh();
    let shade = 0.34 + 0.2 * fade * wave(at[0]) * wave(at[1]);
    [shade, shade, shade * 1.03]
}

/// A see-through spot of a surface.
#[derive(Clone, Copy)]
pub(crate) struct Glass {
    /// Share of light let through instead of scattered.
    pub clear: f32,
    pub ior: f32,
    /// The board or the sky as seen there.
    pub behind: V,
}

/// How far to the side the board shows through a surface, for a board one unit behind it.
pub(crate) fn bend(normal: V, view: V, ior: f32) -> [f32; 2] {
    let facing = dot(normal, view).clamp(0., 1.);
    let ratio = 1. / ior;
    let inside = (1. - ratio * ratio * (1. - facing * facing)).max(0.).sqrt();
    let ray: V = std::array::from_fn(|i| (ratio * facing - inside) * normal[i] - ratio * view[i]);
    // Measured against a ray that is not bent, so that flat glass shifts nothing.
    let depth = ray[2].min(-0.15);
    std::array::from_fn(|a| (view[a] / view[2] - ray[a] / depth).clamp(-1.5, 1.5))
}

/// Light mirrored to the viewer. `normal` and `view` are unit vectors, `view` pointing to
/// the eye, `straight` the share mirrored straight on by anything but metal. Metals tint
/// it, everything reflects more at a grazing angle.
pub(crate) fn reflection(
    normal: V,
    view: V,
    base: V,
    roughness: f32,
    metallic: f32,
    straight: f32,
    light: Light,
) -> V {
    let facing = dot(normal, view).clamp(0., 1.);
    let mirrored = std::array::from_fn(|i| 2. * dot(normal, view) * normal[i] - view[i]);
    let light = surroundings(mirrored, roughness, light);
    let edge = (1. - facing).m_powi(5);
    std::array::from_fn(|i| {
        let straight = straight * (1. - metallic) + base[i] * metallic;
        let grazing = (1. - roughness).m_powi(2).max(straight);
        (straight + (grazing - straight) * edge) * light[i]
    })
}

/// Roughness along and across the way that a highlight is drawn out, as Blender has it.
/// Both are squared, as facets count it.
pub(crate) fn drawn_out(roughness: f32, strength: f32) -> [f32; 2] {
    let aspect = (1. - 0.9 * strength.clamp(0., 1.)).sqrt();
    let alpha = roughness * roughness;
    [(alpha / aspect).min(1.), alpha * aspect]
}
/// Direction in which highlights are drawn out, and how much. `turns` counts from the
/// tangent towards the bitangent, as the map has it.
#[derive(Clone, Copy)]
pub(crate) struct Grain {
    pub strength: f32,
    pub turns: f32,
}
impl Grain {
    /// None where a surface mirrors the same every way.
    pub fn new(strength: f32, turns: f32) -> Option<Self> {
        (strength > 0.).then_some(Self { strength, turns })
    }
    /// In the plane of the normal.
    pub fn along(self, normal: V, tangent: V, across: V) -> V {
        let (sin, cos) = (std::f32::consts::TAU * self.turns).m_sin_cos();
        let way: V = std::array::from_fn(|i| cos * tangent[i] + sin * across[i]);
        let off = dot(way, normal);
        let way: V = std::array::from_fn(|i| way[i] - off * normal[i]);
        let long = dot(way, way).max(1e-12).sqrt();
        way.map(|x| x / long)
    }
}
/// `reflection` of a brushed surface: the narrow mirror across the highlight, seen in
/// normals that lean along it as often as facets do.
pub(crate) fn brushed(
    normal: V,
    view: V,
    (along, strength): (V, f32),
    base: V,
    [roughness, metallic]: [f32; 2],
    straight: f32,
    light: Light,
) -> V {
    const LEANS: usize = 17;
    let [wide, narrow] = drawn_out(roughness, strength);
    let lean = (wide * wide - narrow * narrow).max(0.).sqrt();
    let mut sum = [0.; 3];
    for k in 0..LEANS {
        let share = 2. * (k as f32 + 0.5) / LEANS as f32 - 1.;
        let slope = lean * share / (1. - share * share).sqrt();
        let n: V = std::array::from_fn(|i| normal[i] + slope * along[i]);
        let long = dot(n, n).sqrt();
        let n = n.map(|x| x / long);
        let seen = reflection(n, view, base, narrow.sqrt(), metallic, straight, light);
        sum = std::array::from_fn(|i| sum[i] + seen[i] / LEANS as f32);
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lamps_have_square_axes() {
        for lamp in [WINDOW, STRIP] {
            for (a, b, expected) in [
                (lamp.axis, lamp.axis, 1.),
                (lamp.right, lamp.right, 1.),
                (lamp.up, lamp.up, 1.),
                (lamp.axis, lamp.right, 0.),
                (lamp.axis, lamp.up, 0.),
                (lamp.right, lamp.up, 0.),
            ] {
                assert!((dot(a, b) - expected).abs() < 1e-4, "{a:?} {b:?}");
            }
        }
    }
    #[test]
    fn roughness_spreads_the_window() {
        // The middle of one pane, clear of the bars.
        let pane =
            std::array::from_fn(|i| WINDOW.axis[i] + 0.17 * WINDOW.right[i] + 0.2 * WINDOW.up[i]);
        let window = |r| surroundings(pane, r, Light::Front)[1];
        let beside = |r| surroundings([-0.95, 0.1, 0.3], r, Light::Front)[1];
        assert!(window(0.1) > 2. * window(0.8) && window(0.1) > 5.);
        assert!(beside(0.8) > beside(0.1));
        for r in [0., 0.5, 1.] {
            let all = surroundings([0., -1., 0.], r, Light::Front);
            assert!(all.iter().all(|x| x.is_finite() && *x > 0.05));
        }
    }
    #[test]
    fn glass_bends_the_board_and_frost_blurs_it() {
        let front = [0., 0., 1.];
        assert_eq!(bend(front, front, 1.5), [0.; 2]);
        let tilted = [0.6, 0., 0.8];
        assert!(bend(tilted, front, 1.5)[0] < -0.1);
        assert!(bend(tilted, front, 1.)[0].abs() < 1e-5);
        let contrast = |r| board([0.0625; 2], r)[0] - board([0.1875, 0.0625], r)[0];
        assert!(contrast(0.) > 0.3 && contrast(1.) < 0.05);
    }
    #[test]
    fn metals_tint_and_edges_shine() {
        let gold = [1., 0.7, 0.3];
        let front = Light::Front;
        let gold = reflection([0., 0., 1.], [0., 0., 1.], gold, 0.2, 1., 0.04, front);
        assert!(gold[0] > 2. * gold[2]);
        let at = |n: V| reflection(n, [0., 0., 1.], [0.5; 3], 0.05, 0., 0.04, front)[1];
        assert!(at([0., 0.95, 0.312]) > 4. * at([0., 0.3, 0.954]));
    }
}
