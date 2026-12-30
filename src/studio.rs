//! What surfaces reflect in previews: a sky over a dark floor, a tall window to the upper
//! left and a strip of light behind the right shoulder. Computed, not loaded. Blurred by
//! roughness in closed form, so a preview costs no samples and has no noise.

type V = [f32; 3];

fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn mix(a: V, b: V, t: f32) -> V {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}
/// A step from 0 to 1 around zero, blurred over about `width`.
fn soft(x: f32, width: f32) -> f32 {
    0.5 + 0.5 * (1.3 * x / width).tanh()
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
fn surroundings(direction: V, roughness: f32) -> V {
    let blur = 0.012 + 1.1 * roughness * roughness;
    let height = direction[1];
    let floor = mix(
        [0.13, 0.12, 0.11],
        [0.3, 0.28, 0.26],
        soft(height + 0.35, 0.35 + blur),
    );
    let sky = mix(
        [1.16, 1.2, 1.26],
        [0.5, 0.55, 0.64],
        soft(height - 0.9, 0.2 + blur),
    );
    let mut light = mix(floor, sky, soft(height, 0.6 * blur));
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

/// Light mirrored to the viewer. `normal` and `view` are unit vectors, `view` pointing to
/// the eye. Metals tint it, everything reflects more at a grazing angle.
pub(crate) fn reflection(normal: V, view: V, base: V, roughness: f32, metallic: f32) -> V {
    let facing = dot(normal, view).clamp(0., 1.);
    let mirrored = std::array::from_fn(|i| 2. * dot(normal, view) * normal[i] - view[i]);
    let light = surroundings(mirrored, roughness);
    let edge = (1. - facing).powi(5);
    std::array::from_fn(|i| {
        let straight = 0.04 * (1. - metallic) + base[i] * metallic;
        let grazing = (1. - roughness).powi(2).max(straight);
        (straight + (grazing - straight) * edge) * light[i]
    })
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
        let window = |r| surroundings(pane, r)[1];
        let beside = |r| surroundings([-0.95, 0.1, 0.3], r)[1];
        assert!(window(0.1) > 2. * window(0.8) && window(0.1) > 5.);
        assert!(beside(0.8) > beside(0.1));
        for r in [0., 0.5, 1.] {
            let all = surroundings([0., -1., 0.], r);
            assert!(all.iter().all(|x| x.is_finite() && *x > 0.05));
        }
    }
    #[test]
    fn metals_tint_and_edges_shine() {
        let gold = reflection([0., 0., 1.], [0., 0., 1.], [1., 0.7, 0.3], 0.2, 1.);
        assert!(gold[0] > 2. * gold[2]);
        let at = |n: V| reflection(n, [0., 0., 1.], [0.5; 3], 0.05, 0.)[1];
        assert!(at([0., 0.95, 0.312]) > 4. * at([0., 0.3, 0.954]));
    }
}
