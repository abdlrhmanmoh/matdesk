//! Sine, powers and the like, the same on every system.
//!
//! Rust takes these from the C library of the system. Each rounds the last bits its own
//! way and may change with an update, and a few graphs grow that into another picture. So
//! the engine calls the functions here and never those of `f32` and `f64`:
//! `tests/same_everywhere.rs` refuses them. What the standard defines to the last bit is
//! used as it is: arithmetic, square root, remainder and rounding.
//!
//! The formulas are those of musl, which the first Linux releases carried, so published
//! materials keep their pixels. `libm` is musl's code in Rust, except for the
//! exponentials, logarithms, powers and the cube root, which are ported below.
//!
//! Ported from musl 1.2.4, src/math/{exp,exp2,log,log2,pow,expf,exp2f,logf,log2f,powf}.c
//! with their tables, Copyright (c) 2017-2018, Arm Limited, MIT; and cbrt.c, Copyright (C)
//! 1993 by Sun Microsystems, Inc. See THIRD_PARTY.md. Left out are the exception flags and
//! the ways for other rounding modes and for processors that fuse. Keep the order of every
//! operation: it decides the last bit.
#[rustfmt::skip]
mod tables;
use tables::*;

/// Functions whose last bit the standard leaves open, by the names of the standard library
/// with `m_` in front.
#[rustfmt::skip]
pub trait Math: Copy {
    fn m_sin(self) -> Self;
    fn m_cos(self) -> Self;
    fn m_tan(self) -> Self;
    fn m_asin(self) -> Self;
    fn m_acos(self) -> Self;
    fn m_atan(self) -> Self;
    fn m_atan2(self, x: Self) -> Self;
    fn m_tanh(self) -> Self;
    fn m_exp(self) -> Self;
    fn m_exp2(self) -> Self;
    fn m_ln(self) -> Self;
    fn m_log2(self) -> Self;
    fn m_log10(self) -> Self;
    fn m_powf(self, power: Self) -> Self;
    fn m_powi(self, power: i32) -> Self;
    fn m_cbrt(self) -> Self;
    fn m_hypot(self, other: Self) -> Self;
    fn m_sin_cos(self) -> (Self, Self) {
        (self.m_sin(), self.m_cos())
    }
}
macro_rules! math {
    ($t:ty, $sin:path, $cos:path, $tan:path, $asin:path, $acos:path, $atan:path, $atan2:path, $tanh:path,
     $exp:path, $exp2:path, $ln:path, $log2:path, $log10:path, $pow:path, $cbrt:path, $hypot:path) => {
        impl Math for $t {
            fn m_sin(self) -> Self {
                $sin(self)
            }
            fn m_cos(self) -> Self {
                $cos(self)
            }
            fn m_tan(self) -> Self {
                $tan(self)
            }
            fn m_asin(self) -> Self {
                $asin(self)
            }
            fn m_acos(self) -> Self {
                $acos(self)
            }
            fn m_atan(self) -> Self {
                $atan(self)
            }
            fn m_atan2(self, x: Self) -> Self {
                $atan2(self, x)
            }
            fn m_tanh(self) -> Self {
                $tanh(self)
            }
            fn m_exp(self) -> Self {
                $exp(self)
            }
            fn m_exp2(self) -> Self {
                $exp2(self)
            }
            fn m_ln(self) -> Self {
                $ln(self)
            }
            fn m_log2(self) -> Self {
                $log2(self)
            }
            fn m_log10(self) -> Self {
                $log10(self)
            }
            fn m_powf(self, power: Self) -> Self {
                $pow(self, power)
            }
            /// Squares step by step. Compilers are free to choose another order.
            #[inline]
            fn m_powi(self, power: i32) -> Self {
                let (mut square, mut left, mut result) = (self, power.unsigned_abs(), 1.);
                loop {
                    if left & 1 == 1 {
                        result *= square;
                    }
                    left >>= 1;
                    if left == 0 {
                        break;
                    }
                    square *= square;
                }
                if power < 0 { 1. / result } else { result }
            }
            fn m_cbrt(self) -> Self {
                $cbrt(self)
            }
            fn m_hypot(self, other: Self) -> Self {
                $hypot(self, other)
            }
        }
    };
}
math!(
    f64,
    libm::sin,
    libm::cos,
    libm::tan,
    libm::asin,
    libm::acos,
    libm::atan,
    libm::atan2,
    libm::tanh,
    ported::exp,
    ported::exp2,
    ported::log,
    ported::log2,
    libm::log10,
    ported::pow,
    ported::cbrt,
    libm::hypot
);
math!(
    f32,
    libm::sinf,
    libm::cosf,
    libm::tanf,
    libm::asinf,
    libm::acosf,
    libm::atanf,
    libm::atan2f,
    libm::tanhf,
    ported::expf,
    ported::exp2f,
    ported::logf,
    ported::log2f,
    libm::log10f,
    ported::powf,
    libm::cbrtf,
    libm::hypotf
);

mod ported {
    use super::*;

    const HIGH: u64 = u64::MAX << 32;
    const TWO_52: f64 = (1u64 << 52) as f64;
    /// 2^-1022, the smallest normal number.
    const SMALLEST: f64 = f64::MIN_POSITIVE;

    /// Sign and exponent.
    fn top12(x: f64) -> u32 {
        (x.to_bits() >> 52) as u32
    }
    /// `scale * (1 + tmp)` where the exponent of `scale` ran over by at most `down`.
    fn special(tmp: f64, mut bits: u64, k: u64, down: u64) -> f64 {
        if k & 0x8000_0000 == 0 {
            bits = bits.wrapping_sub(down << 52);
            let scale = f64::from_bits(bits);
            return f64::from_bits((1023 + down) << 52) * (scale + scale * tmp);
        }
        bits = bits.wrapping_add(1022 << 52);
        let scale = f64::from_bits(bits);
        let mut y = scale + scale * tmp;
        if y.abs() < 1. {
            // Round once, to the precision that is left below the normal numbers.
            let one = if y < 0. { -1. } else { 1. };
            let lo = scale - y + scale * tmp;
            let hi = one + y;
            let lo = one - hi + y + lo;
            y = (hi + lo) - one;
            if y == 0. {
                y = f64::from_bits(bits & 1 << 63);
            }
        }
        SMALLEST * y
    }
    /// The end of `exp`, `exp2` and `pow`: 2^(k/128) times a polynomial.
    fn scaled(k: u64, sign: u64, large: bool, down: u64, rest: impl Fn(f64) -> f64) -> f64 {
        let i = 2 * (k % 128) as usize;
        let top = k.wrapping_add(sign) << 45;
        let bits = EXP[i + 1].wrapping_add(top);
        let tmp = rest(f64::from_bits(EXP[i]));
        if large {
            return special(tmp, bits, k, down);
        }
        let scale = f64::from_bits(bits);
        scale + scale * tmp
    }
    const TINY: u32 = 0x3c9; // 2^-54
    /// Outside 2^-54..512.
    fn unusual(top: u32) -> bool {
        top.wrapping_sub(TINY) >= 0x408 - TINY
    }
    /// e^(x + tail), negative if `sign` is set.
    fn exponential(x: f64, tail: f64, sign: u64) -> f64 {
        let top = top12(x) & 0x7ff;
        let sided = |y: f64| if sign != 0 { -y } else { y };
        if unusual(top) {
            if top < TINY {
                return sided(1. + x);
            }
            if top >= 0x409 {
                return match x {
                    f64::NEG_INFINITY => 0.,
                    _ if top >= 0x7ff => 1. + x,
                    _ if x < 0. => sided(0.),
                    _ => sided(f64::INFINITY),
                };
            }
        }
        let kd = EXP_INV_LN2 * x + EXP_SHIFT;
        let k = kd.to_bits();
        let kd = kd - EXP_SHIFT;
        let mut r = x + kd * EXP_LN2_HI + kd * EXP_LN2_LO;
        if tail != 0. {
            r += tail;
        }
        let r2 = r * r;
        let [c2, c3, c4, c5] = EXP_POLY;
        scaled(k, sign, unusual(top), 1009, |t| {
            t + r + r2 * (c2 + r * c3) + r2 * r2 * (c4 + r * c5)
        })
    }
    pub fn exp(x: f64) -> f64 {
        exponential(x, 0., 0)
    }
    pub fn exp2(x: f64) -> f64 {
        let top = top12(x) & 0x7ff;
        let mut large = false;
        if unusual(top) {
            if top < TINY {
                return 1. + x;
            }
            if top >= 0x409 {
                if x == f64::NEG_INFINITY {
                    return 0.;
                }
                if top >= 0x7ff {
                    return 1. + x;
                }
                if x > 0. {
                    return f64::INFINITY;
                }
                if x <= -1075. {
                    return 0.;
                }
            }
            large = x.abs() > 928.;
        }
        let kd = x + EXP2_SHIFT;
        let k = kd.to_bits();
        let r = x - (kd - EXP2_SHIFT);
        let r2 = r * r;
        let [c1, c2, c3, c4, c5] = EXP2_POLY;
        scaled(k, 0, large, 1, |t| {
            t + r * c1 + r2 * (c2 + r * c3) + r2 * r2 * (c4 + r * c5)
        })
    }

    /// What is not a normal positive number: the answer, or its bits made normal.
    fn normal(x: f64) -> Result<u64, f64> {
        let bits = x.to_bits();
        let top = (bits >> 48) as u32;
        if top.wrapping_sub(0x10) < 0x7ff0 - 0x10 {
            return Ok(bits);
        }
        match x {
            0. => Err(f64::NEG_INFINITY),
            f64::INFINITY => Err(x),
            _ if x.is_nan() || x < 0. => Err(f64::NAN),
            _ => Ok((x * TWO_52).to_bits().wrapping_sub(52 << 52)),
        }
    }
    /// x = 2^k z with z from `off`: the number of the piece z is in, k and z.
    fn split(bits: u64, off: u64, pieces: u32) -> (usize, f64, u64) {
        let tmp = bits.wrapping_sub(off);
        let i = (tmp >> (52 - pieces)) as usize % (1 << pieces);
        let k = (tmp as i64 >> 52) as f64;
        (i, k, bits.wrapping_sub(tmp & 0xfff << 52))
    }
    const OFF: u64 = 0x3fe6_0000_0000_0000;

    pub fn log(x: f64) -> f64 {
        const LOW: f64 = 1. - 1. / 16.;
        const HIGH: f64 = 1. + (1. + 9. / 256.) / 16.;
        if (LOW..HIGH).contains(&x) {
            if x == 1. {
                return 0.;
            }
            let b = &LOG_NEAR;
            let r = x - 1.;
            let r2 = r * r;
            let r3 = r * r2;
            let mut y = r3
                * (b[1]
                    + r * b[2]
                    + r2 * b[3]
                    + r3 * (b[4]
                        + r * b[5]
                        + r2 * b[6]
                        + r3 * (b[7] + r * b[8] + r2 * b[9] + r3 * b[10])));
            let w = r * (1u64 << 27) as f64;
            let rhi = r + w - w;
            let rlo = r - rhi;
            let w = rhi * rhi * b[0];
            let hi = r + w;
            let mut lo = r - hi + w;
            lo += b[0] * rlo * (rhi + r);
            y += lo;
            y += hi;
            return y;
        }
        let bits = match normal(x) {
            Ok(bits) => bits,
            Err(y) => return y,
        };
        let (i, k, z) = split(bits, OFF, 7);
        let z = f64::from_bits(z);
        let [invc, logc, chi, clo] = LOG[i];
        let r = (z - chi - clo) * invc;
        let w = k * LOG_LN2_HI + logc;
        let hi = w + r;
        let lo = w - hi + r + k * LOG_LN2_LO;
        let r2 = r * r;
        let a = &LOG_POLY;
        lo + r2 * a[0] + r * r2 * (a[1] + r * a[2] + r2 * (a[3] + r * a[4])) + hi
    }
    pub fn log2(x: f64) -> f64 {
        let low = f64::from_bits(0x3fee_a4af_0000_0000);
        let high = f64::from_bits(0x3ff0_b559_0000_0000);
        let high_part = |r: f64| f64::from_bits(r.to_bits() & HIGH);
        if (low..high).contains(&x) {
            if x == 1. {
                return 0.;
            }
            let b = &LOG2_NEAR;
            let r = x - 1.;
            let rhi = high_part(r);
            let rlo = r - rhi;
            let hi = rhi * LOG2_INV_HI;
            let mut lo = rlo * LOG2_INV_HI + r * LOG2_INV_LO;
            let r2 = r * r;
            let r4 = r2 * r2;
            let p = r2 * (b[0] + r * b[1]);
            let y = hi + p;
            lo += hi - y + p;
            lo += r4
                * (b[2]
                    + r * b[3]
                    + r2 * (b[4] + r * b[5])
                    + r4 * (b[6] + r * b[7] + r2 * (b[8] + r * b[9])));
            return y + lo;
        }
        let bits = match normal(x) {
            Ok(bits) => bits,
            Err(y) => return y,
        };
        let (i, k, z) = split(bits, OFF, 6);
        let z = f64::from_bits(z);
        let [invc, logc, chi, clo] = LOG2[i];
        let r = (z - chi - clo) * invc;
        let rhi = high_part(r);
        let rlo = r - rhi;
        let t1 = rhi * LOG2_INV_HI;
        let t2 = rlo * LOG2_INV_HI + r * LOG2_INV_LO;
        let t3 = k + logc;
        let hi = t3 + t1;
        let lo = t3 - hi + t1 + t2;
        let r2 = r * r;
        let r4 = r2 * r2;
        let a = &LOG2_POLY;
        let p = a[0] + r * a[1] + r2 * (a[2] + r * a[3]) + r4 * (a[4] + r * a[5]);
        lo + r2 * p + hi
    }

    /// log(x) and what its rounding lost.
    fn precise_log(bits: u64) -> (f64, f64) {
        let (i, k, iz) = split(bits, 0x3fe6_9555_0000_0000, 7);
        let z = f64::from_bits(iz);
        let [invc, logc, logctail] = POW[i];
        let zhi = f64::from_bits(iz.wrapping_add(1 << 31) & HIGH);
        let zlo = z - zhi;
        let rhi = zhi * invc - 1.;
        let rlo = zlo * invc;
        let r = rhi + rlo;
        let t1 = k * POW_LN2_HI + logc;
        let t2 = t1 + r;
        let lo1 = k * POW_LN2_LO + logctail;
        let lo2 = t1 - t2 + r;
        let a = &POW_POLY;
        let ar = a[0] * r;
        let ar2 = r * ar;
        let ar3 = r * ar2;
        let arhi = a[0] * rhi;
        let arhi2 = rhi * arhi;
        let hi = t2 + arhi2;
        let lo3 = rlo * (ar + arhi);
        let lo4 = t2 - hi + arhi2;
        let p = ar3 * (a[1] + r * a[2] + ar2 * (a[3] + r * a[4] + ar2 * (a[5] + r * a[6])));
        let lo = lo1 + lo2 + lo3 + lo4 + p;
        let y = hi + lo;
        (y, hi - y + lo)
    }
    pub fn pow(x: f64, y: f64) -> f64 {
        if y == 0. || x == 1. {
            return 1.;
        }
        if x.is_nan() || y.is_nan() {
            return f64::NAN;
        }
        // Beyond 2^53 every number is even.
        let whole = y.abs() >= TWO_52 * 2. || y % 1. == 0.;
        let odd = y.abs() < TWO_52 * 2. && whole && y % 2. != 0.;
        if y.is_infinite() {
            return match x.abs() {
                1. => 1.,
                size if (size < 1.) == (y > 0.) => 0.,
                _ => f64::INFINITY,
            };
        }
        if x == 0. || x.is_infinite() {
            let square = x * x;
            let square = if x.is_sign_negative() && odd {
                -square
            } else {
                square
            };
            return if y < 0. { 1. / square } else { square };
        }
        if x < 0. && !whole {
            return f64::NAN;
        }
        let sign = if x < 0. && odd { 0x800 << 7 } else { 0 };
        let size = x.abs();
        let topy = top12(y) & 0x7ff;
        if topy < 0x3be {
            return if size > 1. { 1. + y } else { 1. - y };
        }
        if topy >= 0x43e {
            return match size {
                1. => 1.,
                _ if (size > 1.) == (y > 0.) => f64::INFINITY,
                _ => 0.,
            };
        }
        let bits = if size < SMALLEST {
            (size * TWO_52).to_bits().wrapping_sub(52 << 52)
        } else {
            size.to_bits()
        };
        let (hi, lo) = precise_log(bits);
        let cut = |v: f64| f64::from_bits(v.to_bits() & u64::MAX << 27);
        let yhi = cut(y);
        let ylo = y - yhi;
        let lhi = cut(hi);
        let llo = hi - lhi + lo;
        exponential(yhi * lhi, ylo * lhi + y * llo, sign)
    }

    // Developed at SunPro, a Sun Microsystems, Inc. business. Permission to use, copy, modify,
    // and distribute this software is freely granted, provided that this notice is preserved.
    // Optimized by Bruce D. Evans.
    pub fn cbrt(x: f64) -> f64 {
        #[allow(clippy::excessive_precision)] // As upstream writes them.
        const P: [f64; 5] = [
            1.87595182427177009643,
            -1.88497979543377169875,
            1.621429720105354466140,
            -0.758397934778766047437,
            0.145996192886612446982,
        ];
        let high = |x: f64| (x.to_bits() >> 32) as u32 & 0x7fff_ffff;
        let mut hx = high(x);
        if hx >= 0x7ff0_0000 {
            return x + x;
        }
        let mut scaled = x;
        if hx < 0x0010_0000 {
            scaled = x * (1u64 << 54) as f64;
            hx = high(scaled);
            if hx == 0 {
                return x;
            }
            hx = hx / 3 + 696_219_795;
        } else {
            hx = hx / 3 + 715_094_163;
        }
        let t = f64::from_bits(scaled.to_bits() & 1 << 63 | u64::from(hx) << 32);
        // To 23 bits, then one step of Newton to 53.
        let r = (t * t) * (t / x);
        let t = t * ((P[0] + r * (P[1] + r * P[2])) + ((r * r) * r) * (P[3] + r * P[4]));
        let t = f64::from_bits(t.to_bits().wrapping_add(0x8000_0000) & 0xffff_ffff_c000_0000);
        let s = t * t;
        let r = x / s;
        let w = t + t;
        let r = (r - t) / (w + r);
        t + t * r
    }

    /// 2^(k/32) times a polynomial, for `expf`, `exp2f` and `powf`.
    fn scaledf(k: u64, sign: u64, r: f64, c: &[f64; 3]) -> f32 {
        let bits = EXPF[(k % 32) as usize].wrapping_add(k.wrapping_add(sign) << 47);
        let s = f64::from_bits(bits);
        let z = c[0] * r + c[1];
        let r2 = r * r;
        let y = c[2] * r + 1.;
        let y = z * r2 + y;
        (y * s) as f32
    }
    pub fn expf(x: f32) -> f32 {
        if x.is_nan() {
            return x;
        }
        if x > f32::from_bits(0x42b1_7217) {
            return f32::INFINITY;
        }
        if x < f32::from_bits(0xc2cf_f1b4) {
            return 0.;
        }
        let z = EXPF_INV_LN2 * f64::from(x);
        let kd = z + EXPF_SHIFT;
        scaledf(kd.to_bits(), 0, z - (kd - EXPF_SHIFT), &EXPF_POLY)
    }
    fn two_to(x: f64, sign: u64) -> f32 {
        let kd = x + EXP2F_SHIFT;
        scaledf(kd.to_bits(), sign, x - (kd - EXP2F_SHIFT), &EXP2F_POLY)
    }
    pub fn exp2f(x: f32) -> f32 {
        match x {
            _ if x.is_nan() => x,
            _ if x >= 128. => f32::INFINITY,
            _ if x <= -150. => 0.,
            _ => two_to(f64::from(x), 0),
        }
    }
    /// As `normal`.
    fn normalf(x: f32) -> Result<u32, f32> {
        match x {
            0. => Err(f32::NEG_INFINITY),
            f32::INFINITY => Err(x),
            _ if x.is_nan() || x < 0. => Err(f32::NAN),
            _ if x < f32::MIN_POSITIVE => Ok(small(x)),
            _ => Ok(x.to_bits()),
        }
    }
    fn small(x: f32) -> u32 {
        (x * (1u32 << 23) as f32).to_bits().wrapping_sub(23 << 23)
    }
    /// x = 2^k z: the row of the table for z, k, and z/c - 1.
    fn splitf(bits: u32, table: &[[f64; 2]; 16]) -> (f64, f64, f64) {
        let tmp = bits.wrapping_sub(0x3f33_0000);
        let [invc, logc] = table[(tmp >> 19) as usize % 16];
        let k = f64::from(tmp as i32 >> 23);
        let z = f64::from(f32::from_bits(bits.wrapping_sub(tmp & 0xff80_0000)));
        (logc, k, z * invc - 1.)
    }
    pub fn logf(x: f32) -> f32 {
        if x == 1. {
            return 0.;
        }
        let bits = match normalf(x) {
            Ok(bits) => bits,
            Err(y) => return y,
        };
        let (logc, k, r) = splitf(bits, &LOGF);
        let a = &LOGF_POLY;
        let y0 = logc + k * LOGF_LN2;
        let r2 = r * r;
        let y = a[1] * r + a[2];
        let y = a[0] * r2 + y;
        (y * r2 + (y0 + r)) as f32
    }
    pub fn log2f(x: f32) -> f32 {
        if x == 1. {
            return 0.;
        }
        let bits = match normalf(x) {
            Ok(bits) => bits,
            Err(y) => return y,
        };
        let (logc, k, r) = splitf(bits, &LOG2F);
        let a = &LOG2F_POLY;
        let y0 = logc + k;
        let r2 = r * r;
        let y = a[1] * r + a[2];
        let y = a[0] * r2 + y;
        let p = a[3] * r + y0;
        (y * r2 + p) as f32
    }
    pub fn powf(x: f32, y: f32) -> f32 {
        if y == 0. || x == 1. {
            return 1.;
        }
        if x.is_nan() || y.is_nan() {
            return f32::NAN;
        }
        if x == 0. || x.is_infinite() || y.is_infinite() {
            return pow(f64::from(x), f64::from(y)) as f32;
        }
        let whole = y % 1. == 0.;
        if x < 0. && !whole {
            return f32::NAN;
        }
        let sign = if x < 0. && y % 2. != 0. { 1 << 16 } else { 0 };
        let size = x.abs();
        let bits = if size < f32::MIN_POSITIVE {
            small(size)
        } else {
            size.to_bits()
        };
        let (logc, k, r) = splitf(bits, &POWF);
        let a = &POWF_POLY;
        let y0 = logc + k;
        let r2 = r * r;
        let first = a[0] * r + a[1];
        let p = a[2] * r + a[3];
        let r4 = r2 * r2;
        let q = a[4] * r + y0;
        let q = p * r2 + q;
        let power = f64::from(y) * (first * r4 + q);
        let sided = |v: f32| if sign != 0 { -v } else { v };
        if power > f64::from_bits(0x405f_ffff_ffd1_d571) {
            return sided(f32::INFINITY);
        }
        if power <= -150. {
            return sided(0.);
        }
        two_to(power, sign)
    }
}
