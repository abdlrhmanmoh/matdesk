//! Lines with a width as outlines that overlap: one for each stretch, corner and end. All
//! turn the same way, so that the nonzero rule joins them.
use super::{Point, trace::Contour};
use crate::mathlib::Math as _;
use std::f64::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Join {
    Miter(f64),
    Round,
    Bevel,
}
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Cap {
    Butt,
    Round,
    Square,
}
#[derive(Debug, Clone)]
pub(crate) struct Pen {
    pub width: f64,
    pub join: Join,
    pub cap: Cap,
    /// Drawn and empty lengths in turn; empty for a full line.
    pub dashes: Vec<f64>,
    pub offset: f64,
}

/// Dashes of one drawing.
const MOST_DASHES: f64 = 20_000.;

fn add(a: Point, b: Point, by: f64) -> Point {
    [a[0] + b[0] * by, a[1] + b[1] * by]
}

/// Add the outlines of one line to `out`. Stops once they hold more than `most` points.
pub(crate) fn outline(
    contour: &Contour,
    pen: &Pen,
    flat: f64,
    most: usize,
    out: &mut Vec<Vec<Point>>,
) {
    let half = pen.width / 2.;
    let step = 2. * (1. - (flat / half).min(1.)).m_acos();
    let round = (2. * PI / step).ceil().clamp(8., 512.) as u32;
    // No outline here has fewer than three points or more than `round`.
    let full = |out: &Vec<Vec<Point>>| {
        out.len() > most / round as usize && out.iter().map(Vec::len).sum::<usize>() > most
    };
    for Contour { mut points, closed } in dashed(contour, pen) {
        if full(out) {
            return;
        }
        points.dedup();
        if closed && points.len() > 1 && points.first() == points.last() {
            points.pop();
        }
        let disc = |at: Point| {
            (0..round)
                .map(|i| {
                    let (s, c) = (2. * PI * f64::from(i) / f64::from(round)).m_sin_cos();
                    [at[0] + half * c, at[1] + half * s]
                })
                .collect()
        };
        if points.len() < 2 {
            // A dot: visible with caps only.
            let [x, y] = points[0];
            match pen.cap {
                Cap::Round => out.push(disc([x, y])),
                Cap::Square => out.push(vec![
                    [x - half, y - half],
                    [x + half, y - half],
                    [x + half, y + half],
                    [x - half, y + half],
                ]),
                Cap::Butt => {}
            }
            continue;
        }
        let n = points.len();
        let stretches = if closed { n } else { n - 1 };
        let along: Vec<Point> = (0..stretches)
            .map(|i| {
                let (a, b) = (points[i], points[(i + 1) % n]);
                let d = [b[0] - a[0], b[1] - a[1]];
                let length = d[0].m_hypot(d[1]);
                d.map(|x| x / length)
            })
            .collect();
        for i in 0..stretches {
            let (mut a, mut b, d) = (points[i], points[(i + 1) % n], along[i]);
            if pen.cap == Cap::Square && !closed {
                if i == 0 {
                    a = add(a, d, -half);
                }
                if i == stretches - 1 {
                    b = add(b, d, half);
                }
            }
            let side = [-d[1], d[0]];
            out.push(vec![
                add(a, side, -half),
                add(b, side, -half),
                add(b, side, half),
                add(a, side, half),
            ]);
        }
        for i in if closed { 0..n } else { 1..n - 1 } {
            let (d, e) = (along[(i + n - 1) % n], along[i % stretches]);
            let turn = d[0] * e[1] - d[1] * e[0];
            let ahead = d[0] * e[0] + d[1] * e[1];
            if i % 4096 == 4095 && full(out) {
                return;
            }
            // The steps of a flattened curve need no corner of their own.
            if turn.abs() < 1e-9 && ahead > 0. {
                continue;
            }
            let at = points[i];
            // The open side of the corner.
            let out_side = if turn > 0. { -half } else { half };
            let a = add(at, [-d[1], d[0]], out_side);
            let b = add(at, [-e[1], e[0]], out_side);
            let mut corner = vec![at, a];
            match pen.join {
                Join::Round if ahead < 0.999 => {
                    out.push(disc(at));
                    continue;
                }
                Join::Miter(limit) => {
                    // Length of the point over the width: 1 / sin of half the angle.
                    let sharp = ((1. + ahead) / 2.).max(0.).sqrt();
                    if sharp * limit >= 1. {
                        let middle = [(a[0] + b[0]) / 2. - at[0], (a[1] + b[1]) / 2. - at[1]];
                        corner.push(add(at, middle, 1. / (sharp * sharp)));
                    }
                }
                _ => {}
            }
            corner.push(b);
            if turn < 0. {
                corner.reverse();
            }
            out.push(corner);
        }
        if pen.cap == Cap::Round && !closed {
            out.push(disc(points[0]));
            out.push(disc(points[n - 1]));
        }
    }
}

/// Cut a line into its dashes.
fn dashed(contour: &Contour, pen: &Pen) -> Vec<Contour> {
    let mut pattern = pen.dashes.clone();
    if pattern.len() % 2 == 1 {
        pattern.extend_from_within(..);
    }
    let period: f64 = pattern.iter().sum();
    let mut points = contour.points.clone();
    if contour.closed {
        points.push(points[0]);
    }
    let total: f64 = points
        .windows(2)
        .map(|p| f64::m_hypot(p[1][0] - p[0][0], p[1][1] - p[0][1]))
        .sum();
    let usable = pattern.iter().all(|&x| x >= 0.) && period > 0.;
    if !usable || total / period * pattern.len() as f64 > MOST_DASHES {
        return vec![contour.clone()];
    }
    let mut place = pen.offset.rem_euclid(period);
    let mut i = 0;
    while place >= pattern[i] {
        place -= pattern[i];
        i = (i + 1) % pattern.len();
    }
    let mut left = pattern[i] - place;
    let mut out = Vec::new();
    let mut dash = vec![points[0]];
    for pair in points.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let length = f64::m_hypot(b[0] - a[0], b[1] - a[1]);
        let mut done = 0.;
        while length - done > left {
            done += left;
            let p = [0, 1].map(|j| a[j] + (b[j] - a[j]) * done / length);
            if i % 2 == 0 {
                dash.push(p);
                out.push(std::mem::take(&mut dash));
            }
            dash = vec![p];
            i = (i + 1) % pattern.len();
            left = pattern[i];
        }
        left -= length - done;
        dash.push(b);
    }
    if i % 2 == 0 {
        out.push(dash);
    }
    out.into_iter()
        .map(|points| Contour {
            points,
            closed: false,
        })
        .collect()
}
