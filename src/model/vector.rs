//! Three numbers at a time.
pub(crate) type V = [f32; 3];

pub(crate) fn add(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] + b[i])
}
pub(crate) fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
pub(crate) fn mul(a: V, s: f32) -> V {
    a.map(|x| x * s)
}
pub(crate) fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(crate) fn cross([x, y, z]: V, [a, b, c]: V) -> V {
    [y * c - z * b, z * a - x * c, x * b - y * a]
}
pub(crate) fn length(a: V) -> f32 {
    dot(a, a).sqrt()
}
pub(crate) fn unit(a: V) -> V {
    mul(a, 1. / length(a).max(1e-20))
}
/// `a` without its part along the unit vector `n`.
pub(crate) fn flat(a: V, n: V) -> V {
    sub(a, mul(n, dot(a, n)))
}
/// Any two directions that stand upright on a unit vector and on each other.
pub(crate) fn beside(n: V) -> [V; 2] {
    let other = if n[0].abs() < 0.7 {
        [1., 0., 0.]
    } else {
        [0., 1., 0.]
    };
    let t = unit(flat(other, n));
    [t, cross(n, t)]
}
/// Mean of three values with the weights of a place on a triangle.
pub(crate) fn mix(values: [V; 3], [a, b, c]: V) -> V {
    std::array::from_fn(|i| values[0][i] * a + values[1][i] * b + values[2][i] * c)
}
