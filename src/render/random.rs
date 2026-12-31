//! Numbers for the paths of light: a Sobol sequence, scrambled anew for every pixel and for
//! every pair of choices along a path. Whole numbers only, so every computer draws the same.
//!
//! After B. Burley, Practical Hash-based Owen Scrambling, JCGT 9(4), 2020, with the
//! permutation of S. Laine and T. Karras. Written from the paper.

/// One sample of one pixel.
pub(super) struct Dice {
    seed: u32,
    index: u32,
    drawn: u32,
}

fn stir(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}
/// Flips each bit by what the lower ones are.
fn permute(mut x: u32, seed: u32) -> u32 {
    x = x.wrapping_add(seed);
    x ^= x.wrapping_mul(0x6c50_b47c);
    x ^= x.wrapping_mul(0xb82f_1e52);
    x ^= x.wrapping_mul(0xc7af_e638);
    x ^ x.wrapping_mul(0x8d22_f6e6)
}
/// Flips each bit by what the higher ones are.
fn scramble(x: u32, seed: u32) -> u32 {
    permute(x.reverse_bits(), seed).reverse_bits()
}
/// The second dimension: Pascal's triangle, odd numbers only.
fn second(index: u32) -> u32 {
    let mut v = index.reverse_bits();
    v ^= v << 16;
    v ^= (v & 0x00ff_00ff) << 8;
    v ^= (v & 0x0f0f_0f0f) << 4;
    v ^= (v & 0x3333_3333) << 2;
    v ^ (v & 0x5555_5555) << 1
}

impl Dice {
    pub fn new(pixel: u32, index: u32) -> Self {
        Self {
            seed: stir(pixel.wrapping_add(0x9e37_79b9)),
            index,
            drawn: 0,
        }
    }
    /// Two numbers from 0 up to 1, spread evenly over the samples of the pixel.
    pub fn pair(&mut self) -> [f32; 2] {
        self.drawn += 1;
        let seed = stir(self.seed ^ self.drawn.wrapping_mul(0x9e37_79b9));
        let index = scramble(self.index, seed);
        let x = scramble(index.reverse_bits(), stir(seed ^ 0x51ab_c1e5));
        let y = scramble(second(index), stir(seed ^ 0x2c1b_3c6d));
        [x, y].map(|x| (x >> 8) as f32 / 16_777_216.)
    }
    pub fn one(&mut self) -> f32 {
        self.pair()[0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Any 2^k samples from the start put one into each of 2^k boxes, whatever their shape.
    #[test]
    fn samples_fill_every_box_once() {
        for pixel in [0, 7, 123_456] {
            for skip in [0, 3] {
                let points: Vec<[f32; 2]> = (0..64)
                    .map(|i| {
                        let mut dice = Dice::new(pixel, i);
                        for _ in 0..skip {
                            dice.pair();
                        }
                        dice.pair()
                    })
                    .collect();
                for wide in 0..=6 {
                    let (w, h) = (1 << wide, 64 >> wide);
                    let mut seen = vec![0; 64];
                    for [x, y] in &points {
                        seen[(y * h as f32) as usize * w + (x * w as f32) as usize] += 1;
                    }
                    assert!(seen.iter().all(|n| *n == 1), "{w}x{h}: {seen:?}");
                }
            }
        }
        assert_ne!(Dice::new(1, 0).pair(), Dice::new(2, 0).pair());
    }
}
