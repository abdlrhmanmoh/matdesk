//! Adjustments that look at the whole map. Those of single texels are in `block`.
use crate::{
    Error, Field, Node, Run,
    pbr::Value,
};

pub(crate) fn evaluate(node: &Node, w: u32, h: u32, run: &Run) -> Result<Value, Error> {
    let gray = |name: &str| run.get(name).unwrap().pixels();
    let value = match node {
        Node::AutoLevels { input } => {
            let a = gray(input);
            let texels = a.to_slice();
            let lo = texels.iter().copied().fold(f32::INFINITY, f32::min);
            let hi = texels.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let out = if hi <= lo {
                Field::constant(w, h, 0.)?
            } else {
                let (lo, span) = (f64::from(lo), f64::from(hi) - f64::from(lo));
                Field::pointwise(w, h, [a], |[a]| ((f64::from(a) - lo) / span) as f32)?
            };
            Value::Gray(out)
        }
        _ => unreachable!("not an adjustment"),
    };
    Ok(value)
}
