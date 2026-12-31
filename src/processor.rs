//! Straight-line scalar programs shared by the texel and stamp domains.
use crate::mathlib::Math as _;
use crate::{
    Error, Field,
    catalog::{Args, Parsed},
    field::{Filter, random},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Instruction {
    Add,
    Mul,
    U,
    V,
    Wave,
    Random,
    TapX,
    TapY,
}

type Step = (Instruction, f32);

pub(crate) fn parse(args: &Args) -> Parsed<Vec<Step>> {
    use Instruction::*;
    let ops = [Add, Mul, U, V, Wave, Random, TapX, TapY];
    args.repeat
        .iter()
        .map(|pair| Ok((ops[pair.u8(0)? as usize], pair.number(1)?)))
        .collect()
}

pub(crate) fn execute(
    input: &Field,
    [u, v]: [f64; 2],
    seed: u64,
    index: u64,
    program: &[Step],
    filter: Filter,
) -> Result<f32, Error> {
    use Instruction::*;
    let mut a = input.sample_with(u, v, filter)?;
    for (slot, &(op, k)) in program.iter().enumerate() {
        a = match op {
            Add => a + k,
            Mul => a * k,
            U => a + k * u as f32,
            V => a + k * v as f32,
            Wave => 0.5 - 0.5 * (std::f32::consts::TAU * k * a).m_cos(),
            Random => a + k * random(seed, index * 64 + slot as u64),
            TapX => a + input.sample_with(u + f64::from(k).fract(), v, filter)?,
            TapY => a + input.sample_with(u, v + f64::from(k).fract(), filter)?,
        };
        if !a.is_finite() {
            return Err(Error::NonFinite);
        }
    }
    Ok(a)
}

pub(crate) fn pixels(
    input: &Field,
    [w, h]: [u32; 2],
    [du, dv]: [f64; 2],
    seed: u64,
    program: &[Step],
    filter: Filter,
) -> Result<Field, Error> {
    Field::parallel(w, h, |i| {
        let u = ((i % w as usize) as f64 + 0.5) / f64::from(w) + du;
        let v = ((i / w as usize) as f64 + 0.5) / f64::from(h) + dv;
        // The parallel field builder rejects nonfinite pixels.
        execute(input, [u, v], seed, i as u64, program, filter).unwrap_or(f32::NAN)
    })
}
