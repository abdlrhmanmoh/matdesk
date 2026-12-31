//! Four numbers at a time. Every operation gives each of them the bits that it gives one.
#[cfg(target_arch = "x86_64")]
mod lanes {
    // Every processor of this kind has these.
    use std::arch::x86_64::*;

    #[derive(Clone, Copy)]
    pub struct Four(__m128);
    impl Four {
        #[inline(always)]
        pub fn all(x: f32) -> Self {
            Self(unsafe { _mm_set1_ps(x) })
        }
        #[inline(always)]
        pub fn of([a, b, c, d]: [f32; 4]) -> Self {
            Self(unsafe { _mm_set_ps(d, c, b, a) })
        }
        #[inline(always)]
        pub fn list(self) -> [f32; 4] {
            let mut out = [0.; 4];
            unsafe { _mm_storeu_ps(out.as_mut_ptr(), self.0) };
            out
        }
        /// The smaller one; the second where they do not compare.
        #[inline(always)]
        pub fn low(self, other: Self) -> Self {
            Self(unsafe { _mm_min_ps(self.0, other.0) })
        }
        /// The larger one; the second where they do not compare.
        #[inline(always)]
        pub fn high(self, other: Self) -> Self {
            Self(unsafe { _mm_max_ps(self.0, other.0) })
        }
        /// `other` where this is no number.
        #[inline(always)]
        pub fn or(self, other: Self) -> Self {
            unsafe {
                let good = _mm_cmpord_ps(self.0, self.0);
                Self(_mm_or_ps(
                    _mm_and_ps(good, self.0),
                    _mm_andnot_ps(good, other.0),
                ))
            }
        }
        #[inline(always)]
        pub fn root(self) -> Self {
            Self(unsafe { _mm_sqrt_ps(self.0) })
        }
        /// One bit for each that is at most the other.
        #[inline(always)]
        pub fn within(self, other: Self) -> u32 {
            unsafe { _mm_movemask_ps(_mm_cmple_ps(self.0, other.0)) as u32 }
        }
        /// One bit for each that is less than the other.
        #[inline(always)]
        pub fn below(self, other: Self) -> u32 {
            unsafe { _mm_movemask_ps(_mm_cmplt_ps(self.0, other.0)) as u32 }
        }
    }
    macro_rules! operator {
        ($($name:ident $call:ident $with:ident),*) => {$(
            impl std::ops::$name for Four {
                type Output = Self;
                #[inline(always)]
                fn $call(self, other: Self) -> Self {
                    Self(unsafe { $with(self.0, other.0) })
                }
            }
        )*};
    }
    operator!(Add add _mm_add_ps, Sub sub _mm_sub_ps, Mul mul _mm_mul_ps, Div div _mm_div_ps);
}

#[cfg(any(test, not(target_arch = "x86_64")))]
mod plain {
    use std::array::from_fn;

    #[derive(Clone, Copy)]
    pub struct Four([f32; 4]);
    impl Four {
        pub fn all(x: f32) -> Self {
            Self([x; 4])
        }
        pub fn of(list: [f32; 4]) -> Self {
            Self(list)
        }
        pub fn list(self) -> [f32; 4] {
            self.0
        }
        fn with(self, other: Self, f: impl Fn(f32, f32) -> f32) -> Self {
            Self(from_fn(|k| f(self.0[k], other.0[k])))
        }
        pub fn low(self, other: Self) -> Self {
            self.with(other, |a, b| if a < b { a } else { b })
        }
        pub fn high(self, other: Self) -> Self {
            self.with(other, |a, b| if a > b { a } else { b })
        }
        pub fn or(self, other: Self) -> Self {
            self.with(other, |a, b| if a.is_nan() { b } else { a })
        }
        pub fn root(self) -> Self {
            Self(self.0.map(f32::sqrt))
        }
        fn bits(self, other: Self, f: impl Fn(f32, f32) -> bool) -> u32 {
            (0..4).fold(0, |bits, k| bits | u32::from(f(self.0[k], other.0[k])) << k)
        }
        pub fn within(self, other: Self) -> u32 {
            self.bits(other, |a, b| a <= b)
        }
        pub fn below(self, other: Self) -> u32 {
            self.bits(other, |a, b| a < b)
        }
    }
    macro_rules! operator {
        ($($name:ident $call:ident $sign:tt),*) => {$(
            impl std::ops::$name for Four {
                type Output = Self;
                fn $call(self, other: Self) -> Self {
                    self.with(other, |a, b| a $sign b)
                }
            }
        )*};
    }
    operator!(Add add +, Sub sub -, Mul mul *, Div div /);
}

#[cfg(target_arch = "x86_64")]
pub(super) use lanes::Four;
#[cfg(not(target_arch = "x86_64"))]
pub(super) use plain::Four;

#[cfg(all(test, target_arch = "x86_64"))]
mod tests {
    use super::{lanes, plain};

    #[test]
    fn both_ways_give_the_same_bits() {
        const ODD: [f32; 9] = [
            0.,
            -0.,
            1.,
            -2.5,
            1e-40,
            f32::MAX,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
        ];
        for a in ODD {
            for b in ODD {
                let (x, y) = ([a, b, 3., a], [b, a, a, 0.5]);
                let (p, q) = (lanes::Four::of(x), lanes::Four::of(y));
                let (r, s) = (plain::Four::of(x), plain::Four::of(y));
                let same = |one: lanes::Four, two: plain::Four| {
                    for (one, two) in one.list().into_iter().zip(two.list()) {
                        assert!(one.to_bits() == two.to_bits() || one.is_nan() && two.is_nan());
                    }
                };
                same(p + q, r + s);
                same(p - q, r - s);
                same(p * q, r * s);
                same(p / q, r / s);
                same(p.low(q), r.low(s));
                same(p.high(q), r.high(s));
                same(p.or(q), r.or(s));
                same(p.root(), r.root());
                same(lanes::Four::all(a), plain::Four::all(a));
                assert_eq!(p.within(q), r.within(s));
                assert_eq!(p.below(q), r.below(s));
            }
        }
    }
}
