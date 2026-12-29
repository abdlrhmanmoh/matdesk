//! Straight-line scalar programs shared by the texel and stamp domains.
use crate::{
    Error, Field,
    catalog::{Args, Parsed},
    field::random,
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
) -> Result<f32, Error> {
    use Instruction::*;
    let mut a = input.sample(u, v)?;
    for (slot, &(op, k)) in program.iter().enumerate() {
        a = match op {
            Add => a + k,
            Mul => a * k,
            U => a + k * u as f32,
            V => a + k * v as f32,
            Wave => 0.5 - 0.5 * (std::f32::consts::TAU * k * a).cos(),
            Random => a + k * random(seed, index * 64 + slot as u64),
            TapX => a + input.sample(u + f64::from(k).fract(), v)?,
            TapY => a + input.sample(u, v + f64::from(k).fract())?,
        };
        if !a.is_finite() {
            return Err(Error::NonFinite);
        }
    }
    Ok(a)
}

pub(crate) fn pixels(
    input: &Field,
    w: u32,
    h: u32,
    seed: u64,
    program: &[Step],
) -> Result<Field, Error> {
    Field::parallel(w, h, |i| {
        let u = ((i % w as usize) as f64 + 0.5) / f64::from(w);
        let v = ((i / w as usize) as f64 + 0.5) / f64::from(h);
        // The parallel field builder rejects nonfinite pixels.
        execute(input, [u, v], seed, i as u64, program).unwrap_or(f32::NAN)
    })
}
