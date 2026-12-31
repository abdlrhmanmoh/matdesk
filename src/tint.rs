//! Changes of whole colors, and colors taken from another picture. Works in Oklab, whose
//! steps look even (Björn Ottosson, 2020, public domain).
use crate::mathlib::Math as _;
use crate::{
    Error, Field, Node, Run, linear_to_srgb,
    pbr::{RgbField, Value},
    srgb_to_linear,
};

pub(crate) fn evaluate(node: &Node, w: u32, h: u32, run: &Run) -> Result<Value, Error> {
    let gray = |key: &str| run.get(key).unwrap().pixels();
    let color = |key: &str| run.color(key).unwrap().pixels();
    if let Node::Equalize { input } = node {
        let input = gray(input);
        let ranks = Ranks::new(&input.to_vec());
        return Field::pointwise(w, h, [input], |[v]| ranks.of(v)).map(Value::Gray);
    }
    if let Node::ColorMask {
        input,
        pick,
        tolerance,
        soft,
    } = node
    {
        let (input, pick) = (color(input), color(pick));
        let seen = |c: [f32; 3]| c.map(|x| linear_to_srgb(x.clamp(0., 1.)));
        return Field::parallel(w, h, |i| {
            let (a, b) = (seen(input[i]), seen(pick[i]));
            let gap = (0..3).fold(0_f32, |m, k| m.max((a[k] - b[k]).abs()));
            // Files keep colors in steps, so the same color is allowed half a step.
            let over = gap - tolerance - 0.002;
            1. - (over / soft.max(1e-6)).clamp(0., 1.)
        })
        .map(Value::Gray);
    }
    Ok(Value::Color(match node {
        Node::ColorAdjust { input, by } => {
            let input = color(input);
            let mean = {
                // Contrast turns around the mean, so the picture keeps its brightness.
                let all: f64 = input.iter().map(|c| f64::from(to_lab(*c)[0])).sum();
                (all / input.len() as f64) as f32
            };
            let maps = by.each_ref().map(|key| key.as_deref().map(gray));
            RgbField::parallel(w, h, |i| {
                let [l, a, b] = to_lab(input[i]);
                let at = |n: usize, usual: f32| maps[n].as_ref().map_or(usual, |map| map[i]);
                let (sin, cos) = at(0, 0.).to_radians().m_sin_cos();
                let (rich, warm) = (at(1, 1.).max(0.), at(2, 0.));
                let l = mean + (l - mean) * at(3, 1.).max(0.) + at(4, 0.);
                // Nothing dark enough to be black takes on a color.
                let light = l.clamp(0., 1.);
                fit([
                    light,
                    (a * cos - b * sin) * rich + 0.02 * warm * light,
                    (a * sin + b * cos) * rich + 0.07 * warm * light,
                ])
            })?
        }
        Node::MatchColor { input, to, amount } => {
            let from: Vec<[f32; 3]> = match run.get(input) {
                Some(field) => field.pixels().iter().map(|v| [*v; 3]).collect(),
                None => color(input).to_vec(),
            };
            let light: Vec<f32> = match run.get(input) {
                Some(_) => from.iter().map(|c| c[0]).collect(),
                None => from.iter().map(|c| to_lab(*c)[0]).collect(),
            };
            let (table, ranks) = (Ordered::new(&color(to)), Ranks::new(&light));
            let amount = amount.as_deref().map(gray);
            RgbField::parallel(w, h, |i| {
                let found = table.at(ranks.of(light[i]));
                let t = amount.as_ref().map_or(1., |m| m[i].clamp(0., 1.));
                std::array::from_fn(|c| from[i][c] + (found[c] - from[i][c]) * t)
            })?
        }
        _ => unreachable!("not a change of color"),
    }))
}

/// Colors of a picture from its darkest to its brightest place.
struct Ordered(Vec<[f32; 3]>);
impl Ordered {
    const STEPS: usize = 256;
    fn new(colors: &crate::Pixels<[f32; 3]>) -> Self {
        let mut all: Vec<[f32; 4]> = colors
            .iter()
            .map(|c| [to_lab(*c)[0], c[0], c[1], c[2]])
            .collect();
        all.sort_unstable_by(|a, b| {
            (0..4)
                .map(|i| a[i].total_cmp(&b[i]))
                .find(|o| o.is_ne())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let steps = Self::STEPS.min(all.len());
        let mean = |n: usize| {
            let part = &all[n * all.len() / steps..(n + 1) * all.len() / steps];
            std::array::from_fn(|c| {
                let sum: f64 = part.iter().map(|p| f64::from(p[c + 1])).sum();
                (sum / part.len() as f64) as f32
            })
        };
        Self((0..steps).map(mean).collect())
    }
    fn at(&self, rank: f32) -> [f32; 3] {
        let x = (rank * self.0.len() as f32 - 0.5).clamp(0., (self.0.len() - 1) as f32);
        let (low, t) = (x as usize, x.fract());
        let next = self.0[(low + 1).min(self.0.len() - 1)];
        std::array::from_fn(|c| self.0[low][c] + (next[c] - self.0[low][c]) * t)
    }
}

/// The share of a picture that is darker than a value.
struct Ranks {
    low: f32,
    step: f32,
    below: Vec<f32>,
}
impl Ranks {
    const STEPS: usize = 4096;
    fn new(values: &[f32]) -> Self {
        let (low, high) = values
            .iter()
            .fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
        let step = ((high - low) / Self::STEPS as f32).max(f32::MIN_POSITIVE);
        let mut counts = vec![0u32; Self::STEPS + 1];
        for v in values {
            counts[(((v - low) / step) as usize).min(Self::STEPS - 1) + 1] += 1;
        }
        let mut sum = 0;
        let below = counts.iter().map(|n| {
            sum += n;
            sum as f32 / values.len() as f32
        });
        Self {
            low,
            step,
            below: below.collect(),
        }
    }
    fn of(&self, value: f32) -> f32 {
        let x = ((value - self.low) / self.step).clamp(0., Self::STEPS as f32);
        let n = (x as usize).min(Self::STEPS - 1);
        if self.below[n + 1] - self.below[n] > 0.2 {
            // One tone that covers much of the picture gets one color.
            return (self.below[n] + self.below[n + 1]) * 0.5;
        }
        self.below[n] + (self.below[n + 1] - self.below[n]) * (x - n as f32)
    }
}

/// Linear sRGB to Oklab.
fn to_lab([r, g, b]: [f32; 3]) -> [f32; 3] {
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).m_cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).m_cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).m_cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}
fn from_lab([l, a, b]: [f32; 3]) -> [f32; 3] {
    let x = (l + 0.396_337_78 * a + 0.215_803_76 * b).m_powi(3);
    let y = (l - 0.105_561_346 * a - 0.063_854_17 * b).m_powi(3);
    let z = (l - 0.089_484_18 * a - 1.291_485_5 * b).m_powi(3);
    [
        4.076_741_7 * x - 3.307_711_6 * y + 0.230_969_94 * z,
        -1.268_438 * x + 2.609_757_4 * y - 0.341_319_4 * z,
        -0.004_196_086_3 * x - 0.703_418_6 * y + 1.707_614_7 * z,
    ]
}
/// The color itself, or a paler one of the same hue where a screen cannot show it.
fn fit([l, a, b]: [f32; 3]) -> [f32; 3] {
    let shown = |c: &[f32; 3]| c.iter().all(|v| (-1e-4..=1.0001).contains(v));
    let mut color = from_lab([l, a, b]);
    if !shown(&color) {
        let (mut low, mut high) = (0., 1.);
        for _ in 0..12 {
            let share = (low + high) * 0.5;
            color = from_lab([l, a * share, b * share]);
            if shown(&color) {
                low = share;
            } else {
                high = share;
            }
        }
        color = from_lab([l, a * low, b * low]);
    }
    color.map(|v| v.clamp(0., 1.))
}

/// The main colors of packed RGB rows with their shares, from dark to light.
pub fn palette(rgb: &[u8], count: usize) -> Vec<([u8; 3], f64)> {
    let texels = rgb.as_chunks::<3>().0;
    if texels.is_empty() || count == 0 {
        return vec![];
    }
    // Every so many texels; an odd step does not run along columns.
    let step = (texels.len() / 60_000).max(1) | 1;
    let points: Vec<[f32; 3]> = texels
        .iter()
        .step_by(step)
        .map(|c| to_lab(c.map(|v| srgb_to_linear(f32::from(v) / 255.))))
        .collect();
    let apart = |a: &[f32; 3], b: &[f32; 3]| -> f32 {
        // Hue tells colors apart more than brightness does.
        let [l, x, y] = std::array::from_fn(|i| a[i] - b[i]);
        l * l + 4. * (x * x + y * y)
    };
    // Start from the middle one and add where most is still far away.
    let mut centers = vec![mean(&points)];
    let mut far: Vec<f32> = points.iter().map(|p| apart(p, &centers[0])).collect();
    while centers.len() < count {
        let total: f64 = far.iter().map(|d| f64::from(*d)).sum();
        if total < 1e-6 * points.len() as f64 {
            break;
        }
        // Steps through the sum are as good as chance and always the same.
        let candidates = (0..24).map(|n| {
            let mut left = total * (f64::from(n) + 0.5) / 24.;
            let place = far.iter().position(|d| {
                left -= f64::from(*d);
                left <= 0.
            });
            points[place.unwrap_or(points.len() - 1)]
        });
        let rest = |c: &[f32; 3]| -> f64 {
            let left = points.iter().zip(&far).map(|(p, d)| d.min(apart(p, c)));
            left.map(f64::from).sum()
        };
        let best = candidates
            .map(|c| (rest(&c), c))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let center = best.expect("some candidates").1;
        for (d, p) in far.iter_mut().zip(&points) {
            *d = d.min(apart(p, &center));
        }
        centers.push(center);
    }
    let mut groups = vec![vec![]; centers.len()];
    for _ in 0..16 {
        groups.iter_mut().for_each(Vec::clear);
        for p in &points {
            let near = (0..centers.len())
                .min_by(|a, b| apart(p, &centers[*a]).total_cmp(&apart(p, &centers[*b])));
            groups[near.expect("some centers")].push(*p);
        }
        for (center, group) in centers.iter_mut().zip(&groups) {
            if !group.is_empty() {
                *center = mean(group);
            }
        }
    }
    let mut found: Vec<_> = centers.into_iter().zip(groups).collect();
    found.retain(|(_, group)| !group.is_empty());
    found.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
    let share = |n: usize| n as f64 / points.len() as f64;
    found
        .into_iter()
        .map(|(center, group)| {
            let color = fit(center).map(|v| (linear_to_srgb(v) * 255.).round() as u8);
            (color, share(group.len()))
        })
        .collect()
}
fn mean(points: &[[f32; 3]]) -> [f32; 3] {
    std::array::from_fn(|c| {
        let sum: f64 = points.iter().map(|p| f64::from(p[c])).sum();
        (sum / points.len() as f64) as f32
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_survive_the_way_there_and_back() {
        for color in [[0.; 3], [1.; 3], [0.2, 0.5, 0.1], [0.9, 0.01, 0.3]] {
            let back = fit(to_lab(color));
            assert!(
                (0..3).all(|c| (back[c] - color[c]).abs() < 2e-3),
                "{back:?}"
            );
        }
    }
    #[test]
    fn a_palette_finds_the_colors_and_their_shares() {
        let rgb: Vec<u8> = (0..10_000)
            .flat_map(|i| match i % 10 {
                0..=5 => [180, 100, 70],
                6..=8 => [40, 42, 44],
                _ => [90, 140, 60],
            })
            .collect();
        let found = palette(&rgb, 6);
        let colors: Vec<_> = found.iter().map(|(c, _)| *c).collect();
        assert_eq!(colors, [[40, 42, 44], [90, 140, 60], [180, 100, 70]]);
        for ((_, share), wanted) in found.iter().zip([0.3, 0.1, 0.6]) {
            assert!((share - wanted).abs() < 0.02, "{share}");
        }
    }
}
