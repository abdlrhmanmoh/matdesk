use super::{Error, Field};
use crate::mathlib::Math as _;

#[derive(Clone, Copy, Default)]
struct Complex(f64, f64);

impl Complex {
    fn mul(self, rhs: Self) -> Self {
        Self(
            self.0 * rhs.0 - self.1 * rhs.1,
            self.0 * rhs.1 + self.1 * rhs.0,
        )
    }
}

// Unscaled radix-2 transform. Reuse the same roots and permutation for every line.
struct Plan {
    swaps: Vec<(usize, usize)>,
    roots: Vec<Complex>,
}

impl Plan {
    fn new(size: usize) -> Self {
        let swaps = (0..size)
            .filter_map(|i| {
                let j = i.reverse_bits() >> (usize::BITS - size.ilog2());
                (i < j).then_some((i, j))
            })
            .collect();
        let roots = (0..size / 2)
            .map(|i| {
                let (sin, cos) = (-std::f64::consts::TAU * i as f64 / size as f64).m_sin_cos();
                Complex(cos, sin)
            })
            .collect();
        Self { swaps, roots }
    }

    fn transform(&self, data: &mut [Complex], inverse: bool) {
        for &(i, j) in &self.swaps {
            data.swap(i, j);
        }
        let mut width = 2;
        while width <= data.len() {
            let step = data.len() / width;
            for block in data.chunks_exact_mut(width) {
                let (left, right) = block.split_at_mut(width / 2);
                for ((a, b), &root) in left
                    .iter_mut()
                    .zip(right)
                    .zip(self.roots.iter().step_by(step))
                {
                    let z = b.mul(if inverse {
                        Complex(root.0, -root.1)
                    } else {
                        root
                    });
                    *b = Complex(a.0 - z.0, a.1 - z.1);
                    *a = Complex(a.0 + z.0, a.1 + z.1);
                }
            }
            width *= 2;
        }
    }
}

pub(super) fn convolve(
    src: &Field,
    horizontal: bool,
    weights: &[f64],
    sum: f64,
) -> Result<Field, Error> {
    let [w, h] = src.dimensions();
    let (n, stride) = if horizontal {
        (w as usize, 1)
    } else {
        (h as usize, w as usize)
    };
    // Power-of-two lines already wrap in the FFT. Otherwise compute a linear
    // convolution of two n-element vectors and fold the tail modulo n.
    let size = if n.is_power_of_two() {
        n
    } else {
        (2 * n - 1).next_power_of_two()
    };
    let plan = Plan::new(size);
    let mut kernel = vec![Complex::default(); size];
    for (i, &weight) in weights.iter().enumerate() {
        // Multiple taps can land on one texel when the radius exceeds n/2.
        kernel[(n + weights.len() / 2 - i) % n].0 += weight;
    }
    plan.transform(&mut kernel, false);
    let scale = 1.0 / (sum * size as f64);
    let pixels = &src.pixels().to_slice();
    let mut out = vec![0.; pixels.len()];
    crate::parallel::rows(&mut out, n, 16384, |first, chunk| {
        let mut data = vec![Complex::default(); size];
        for (line, dst) in chunk.chunks_exact_mut(n).enumerate() {
            let base = if horizontal {
                (first + line) * n
            } else {
                first + line
            };
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            for (j, z) in data[..n].iter_mut().enumerate() {
                let x = pixels[base + j * stride];
                lo = lo.min(x);
                hi = hi.max(x);
                *z = Complex(x as f64, 0.);
            }
            data[n..].fill(Complex::default());
            plan.transform(&mut data, false);
            for (z, &k) in data.iter_mut().zip(&kernel) {
                *z = z.mul(k);
            }
            plan.transform(&mut data, true);
            for (j, x) in dst.iter_mut().enumerate() {
                let tail = if size == n { 0. } else { data[n + j].0 };
                // A positive normalized kernel cannot extend the input range.
                *x = (((data[j].0 + tail) * scale) as f32).clamp(lo, hi);
            }
        }
        Ok(())
    })?;
    if horizontal {
        Field::new(w, h, out)
    } else {
        // Workers own complete contiguous lines; restore row-major order once.
        Field::generate(w, h, |i| out[(i % stride) * n + i / stride])
    }
}

#[cfg(test)]
mod tests {
    use super::super::pass;
    use super::Field;
    use crate::mathlib::Math as _;

    fn fir(src: &Field, sigma: f32, horizontal: bool) -> Field {
        let [w, h] = src.dimensions();
        let n = i64::from(if horizontal { w } else { h });
        let s = sigma as f64 * n as f64;
        let r = (3. * s).ceil() as i64;
        let taps: Vec<_> = (-r..=r)
            .map(|j| (j, (-0.5 * (j as f64 / s).m_powi(2)).m_exp()))
            .collect();
        let sum: f64 = taps.iter().map(|t| t.1).sum();
        Field::generate(w, h, |i| {
            let w = i64::from(w);
            let (x, y) = (i as i64 % w, i as i64 / w);
            let mut value = 0.;
            for &(d, t) in &taps {
                let k = if horizontal {
                    y * w + (x + d).rem_euclid(n)
                } else {
                    (y + d).rem_euclid(n) * w + x
                };
                value += t * src.pixels()[k as usize] as f64;
            }
            (value / sum) as f32
        })
        .unwrap()
    }

    #[test]
    fn matches_wrapped_fir_on_both_axes() {
        for (n, sigma) in [(85, 0.25), (86, 0.25), (128, 0.25), (257, 0.09), (316, 0.2)] {
            for horizontal in [true, false] {
                let (w, h) = if horizontal { (n, 5) } else { (5, n) };
                let src = Field::generate(w, h, |i| ((i * 197) % 103) as f32 / 51. - 1.).unwrap();
                let expected = fir(&src, sigma, horizontal);
                let actual = pass(&src, sigma, horizontal).unwrap();
                for (a, b) in actual.pixels().iter().zip(expected.pixels().iter()) {
                    if n == 85 {
                        assert_eq!(a.to_bits(), b.to_bits());
                    } else {
                        assert!((a - b).abs() < 1e-7, "{a} != {b}");
                    }
                }
            }
        }
    }

    #[test]
    fn rectangular_corner_wraps_and_repeats() {
        let (w, h) = (256, 173);
        let src = Field::generate(w, h, |i| f32::from(i == 0)).unwrap();
        let blur = || pass(&pass(&src, 0.15, true).unwrap(), 0.15, false).unwrap();
        let actual = blur();
        let repeated = blur();
        let expected = fir(&fir(&src, 0.15, true), 0.15, false);
        assert!(*actual.pixels().iter().next_back().unwrap() > 0.);
        for ((a, b), c) in actual
            .pixels()
            .iter()
            .zip(expected.pixels().iter())
            .zip(repeated.pixels().iter())
        {
            assert!((a - b).abs() < 1e-10, "{a} != {b}");
            assert_eq!(a.to_bits(), c.to_bits());
        }
    }
}
