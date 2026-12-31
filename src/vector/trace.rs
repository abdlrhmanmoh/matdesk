//! A pen that flattens curves as it goes, and the path data of SVG.
use super::Point;
use crate::mathlib::Math as _;
use std::f64::consts::PI;

/// Chords of one curve at most.
const FINEST: f64 = 256.;

#[derive(Debug, Clone, Default)]
pub(crate) struct Contour {
    pub points: Vec<Point>,
    pub closed: bool,
}

#[derive(Debug, Default)]
pub(crate) struct Trace {
    pub contours: Vec<Contour>,
    /// Largest distance between a curve and its chords.
    flat: f64,
    at: Point,
    /// Where `close` returns to.
    start: Point,
    drawing: bool,
    count: usize,
}

impl Trace {
    pub fn new(flat: f64) -> Self {
        Self {
            flat,
            ..Self::default()
        }
    }
    pub fn move_to(&mut self, p: Point) {
        (self.at, self.start, self.drawing) = (p, p, false);
    }
    pub fn line_to(&mut self, p: Point) {
        if !self.drawing {
            self.contours.push(Contour {
                points: vec![self.at],
                closed: false,
            });
            self.drawing = true;
        }
        self.at = p;
        self.count += 1;
        // One more than allowed is enough for the caller to refuse the drawing.
        if self.count <= super::LONGEST {
            let contour = self.contours.last_mut().expect("just begun");
            contour.points.push(p);
        }
    }
    pub fn quad_to(&mut self, c: Point, p: Point) {
        let a = self.at;
        // The curve leaves its chord by at most a quarter of this.
        let bend = f64::m_hypot(a[0] - 2. * c[0] + p[0], a[1] - 2. * c[1] + p[1]);
        let n = (bend / 4. / self.flat).sqrt().ceil().clamp(1., FINEST) as u32;
        for i in 1..n {
            let t = f64::from(i) / f64::from(n);
            let s = 1. - t;
            self.line_to([0, 1].map(|j| s * s * a[j] + 2. * s * t * c[j] + t * t * p[j]));
        }
        self.line_to(p);
    }
    pub fn cubic_to(&mut self, c: Point, d: Point, p: Point) {
        let a = self.at;
        let bend = |a: Point, b: Point, c: Point| {
            f64::m_hypot(a[0] - 2. * b[0] + c[0], a[1] - 2. * b[1] + c[1])
        };
        let bend = bend(a, c, d).max(bend(c, d, p));
        let n = (0.75 * bend / self.flat).sqrt().ceil().clamp(1., FINEST) as u32;
        for i in 1..n {
            let t = f64::from(i) / f64::from(n);
            let s = 1. - t;
            self.line_to([0, 1].map(|j| {
                s * s * s * a[j] + 3. * s * s * t * c[j] + 3. * s * t * t * d[j] + t * t * t * p[j]
            }));
        }
        self.line_to(p);
    }
    /// An elliptical arc as SVG writes it: radii, turn of the ellipse, which of the four.
    pub fn arc_to(&mut self, [rx, ry]: Point, degrees: f64, large: bool, sweep: bool, p: Point) {
        let a = self.at;
        let (mut rx, mut ry) = (rx.abs(), ry.abs());
        if a == p {
            return;
        }
        if rx == 0. || ry == 0. {
            return self.line_to(p);
        }
        // Seen with the ellipse as a unit circle around the middle of the chord.
        let (sin, cos) = crate::scatter::turn(degrees);
        let half = [(a[0] - p[0]) / 2., (a[1] - p[1]) / 2.];
        let q = [cos * half[0] + sin * half[1], cos * half[1] - sin * half[0]];
        let reach = f64::m_hypot(q[0] / rx, q[1] / ry);
        if reach > 1. {
            // Too small to span the chord: grow until it just does.
            rx *= reach;
            ry *= reach;
        }
        let unit = [q[0] / rx, q[1] / ry];
        let square = unit[0] * unit[0] + unit[1] * unit[1];
        let side = (1. / square - 1.).max(0.).sqrt() * if large == sweep { -1. } else { 1. };
        let center = [side * unit[1], -side * unit[0]];
        let from = f64::m_atan2(unit[1] - center[1], unit[0] - center[0]);
        let to = f64::m_atan2(-unit[1] - center[1], -unit[0] - center[0]);
        let mut turn = to - from;
        if sweep && turn <= 0. {
            turn += 2. * PI;
        } else if !sweep && turn >= 0. {
            turn -= 2. * PI;
        }
        // A chord over the angle t is off by r (1 - cos(t / 2)).
        let step = 2. * (1. - (self.flat / rx.max(ry)).min(1.)).m_acos();
        let n = (turn.abs() / step).ceil().clamp(1., 4. * FINEST) as u32;
        let middle = [(a[0] + p[0]) / 2., (a[1] + p[1]) / 2.];
        for i in 1..n {
            let (s, c) = (from + turn * f64::from(i) / f64::from(n)).m_sin_cos();
            let [x, y] = [rx * (c + center[0]), ry * (s + center[1])];
            self.line_to([middle[0] + cos * x - sin * y, middle[1] + sin * x + cos * y]);
        }
        self.line_to(p);
    }
    pub fn close(&mut self) {
        if self.drawing
            && let Some(contour) = self.contours.last_mut()
        {
            contour.closed = true;
            if contour.points.len() > 1 && contour.points.last() == Some(&self.start) {
                contour.points.pop();
            }
        }
        (self.at, self.drawing) = (self.start, false);
    }
    pub fn ellipse(&mut self, [x, y]: Point, [rx, ry]: Point) {
        self.move_to([x + rx, y]);
        self.arc_to([rx, ry], 0., false, true, [x - rx, y]);
        self.arc_to([rx, ry], 0., false, true, [x + rx, y]);
        self.close();
    }

    /// Path data as in the `d` of an SVG path. What stands before a mistake is kept, as
    /// the format asks, and the mistake comes back.
    pub fn data(&mut self, text: &str) -> Result<(), String> {
        let mut numbers = Numbers(text);
        let mut command = None;
        // The last control point, which S and T mirror.
        let mut handle: Option<(char, Point)> = None;
        let mut first = true;
        loop {
            if let Some(c) = numbers.command() {
                command = Some(c);
            } else if numbers.done() {
                return Ok(());
            } else if matches!(command, None | Some('z' | 'Z')) {
                return Err(format!("expected a command near `{}`", numbers.near()));
            }
            let c = command.expect("just checked");
            let upper = c.to_ascii_uppercase();
            if first && upper != 'M' {
                return Err("path data begins with M".into());
            }
            let base = if c.is_ascii_lowercase() && !first {
                self.at
            } else {
                [0.; 2]
            };
            first = false;
            let lost = || format!("expected more numbers after {c}");
            let point = |numbers: &mut Numbers| -> Option<Point> {
                Some([base[0] + numbers.next()?, base[1] + numbers.next()?])
            };
            let mirrored = |kind: &str, at: Point| match handle {
                Some((k, h)) if kind.contains(k) => [2. * at[0] - h[0], 2. * at[1] - h[1]],
                _ => at,
            };
            let mut bent = None;
            match upper {
                'M' => {
                    self.move_to(point(&mut numbers).ok_or_else(lost)?);
                    // Further pairs are lines.
                    command = Some(if c == 'm' { 'l' } else { 'L' });
                }
                'L' => self.line_to(point(&mut numbers).ok_or_else(lost)?),
                'H' => {
                    let x = base[0] + numbers.next().ok_or_else(lost)?;
                    self.line_to([x, self.at[1]]);
                }
                'V' => {
                    let y = base[1] + numbers.next().ok_or_else(lost)?;
                    self.line_to([self.at[0], y]);
                }
                'C' | 'S' => {
                    let a = match upper {
                        'S' => mirrored("CS", self.at),
                        _ => point(&mut numbers).ok_or_else(lost)?,
                    };
                    let b = point(&mut numbers).ok_or_else(lost)?;
                    let p = point(&mut numbers).ok_or_else(lost)?;
                    self.cubic_to(a, b, p);
                    bent = Some((upper, b));
                }
                'Q' | 'T' => {
                    let a = match upper {
                        'T' => mirrored("QT", self.at),
                        _ => point(&mut numbers).ok_or_else(lost)?,
                    };
                    let p = point(&mut numbers).ok_or_else(lost)?;
                    self.quad_to(a, p);
                    bent = Some((upper, a));
                }
                'A' => {
                    let mut arc = || {
                        let radii = [numbers.next()?, numbers.next()?];
                        let turn = numbers.next()?;
                        let flags = [numbers.flag()?, numbers.flag()?];
                        Some((radii, turn, flags, point(&mut numbers)?))
                    };
                    let (radii, turn, [large, sweep], p) = arc().ok_or_else(lost)?;
                    self.arc_to(radii, turn, large, sweep, p);
                }
                'Z' => self.close(),
                _ => return Err(format!("unknown command {c}")),
            }
            if !self.at.iter().all(|x| x.is_finite()) {
                return Err("a number is too large".into());
            }
            handle = bent;
        }
    }
}

/// Numbers as SVG packs them: `1-2`, `.5.5` and `1e3` need no separators.
pub(crate) struct Numbers<'a>(pub &'a str);
impl Numbers<'_> {
    fn skip(&mut self) {
        self.0 = self
            .0
            .trim_start_matches(|c: char| c.is_ascii_whitespace() || c == ',');
    }
    pub fn done(&mut self) -> bool {
        self.skip();
        self.0.is_empty()
    }
    fn near(&self) -> String {
        self.0.chars().take(12).collect()
    }
    fn command(&mut self) -> Option<char> {
        self.skip();
        let c = self.0.chars().next().filter(char::is_ascii_alphabetic)?;
        self.0 = &self.0[1..];
        Some(c)
    }
    /// Arc flags may stick to what follows.
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let flag = match self.0.as_bytes().first()? {
            b'0' => false,
            b'1' => true,
            _ => return None,
        };
        self.0 = &self.0[1..];
        Some(flag)
    }
    pub fn next(&mut self) -> Option<f64> {
        self.skip();
        let bytes = self.0.as_bytes();
        let digits = |mut i: usize| {
            while bytes.get(i).is_some_and(u8::is_ascii_digit) {
                i += 1;
            }
            i
        };
        let sign = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
        let whole = digits(sign);
        let mut end = whole;
        if bytes.get(end) == Some(&b'.') {
            end = digits(end + 1);
        }
        if end == sign || end == sign + 1 && bytes[sign] == b'.' {
            return None;
        }
        if matches!(bytes.get(end), Some(b'e' | b'E')) {
            let sign = usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
            let from = end + 1 + sign;
            if digits(from) > from {
                end = digits(from);
            }
        }
        let value = self.0[..end].parse().ok().filter(|x: &f64| x.is_finite())?;
        self.0 = &self.0[end..];
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trace(data: &str) -> Trace {
        let mut trace = Trace::new(1e-4);
        trace.data(data).unwrap();
        trace
    }

    #[test]
    fn packed_numbers_and_relative_commands() {
        let a = trace("M10-20l.5.5-1e1,3z");
        assert_eq!(a.contours.len(), 1);
        assert!(a.contours[0].closed);
        assert_eq!(
            a.contours[0].points,
            [[10., -20.], [10.5, -19.5], [0.5, -16.5]]
        );
        // Pairs after a move are lines, and a new command follows the closed start.
        let b = trace("m1 1 2 0 0 2zl0 5");
        assert_eq!(b.contours[0].points, [[1., 1.], [3., 1.], [3., 3.]]);
        assert_eq!(b.contours[1].points, [[1., 1.], [1., 6.]]);
        assert_eq!(trace("M0 0H4V3h-4").contours[0].points.len(), 4);
    }

    #[test]
    fn curves_stay_on_their_shape() {
        // Four quarter arcs, once each way of writing them.
        for data in [
            "M1 0A1 1 0 0 1 0 1A1 1 0 0 1-1 0A1 1 0 0 1 0-1A1 1 0 0 1 1 0z",
            "M1 0a1 1 0 01-1 1a1 1 0 01-1-1a1 1 0 011-1a1 1 0 011 1z",
            "M1 0A1 1 0 1 1 0-1 1 1 0 0 1 1 0z",
        ] {
            let circle = trace(data);
            for p in &circle.contours[0].points {
                assert!((p[0].m_hypot(p[1]) - 1.).abs() < 1e-9, "{data} {p:?}");
            }
            assert!(circle.contours[0].points.len() > 100);
        }
        // Too small radii grow to a half circle.
        let half = trace("M-1 0A.1.1 0 0 1 1 0");
        let top = half.contours[0].points.iter().map(|p| p[1]);
        assert!((top.fold(0., f64::min) + 1.).abs() < 1e-3);
        // S mirrors the last handle: a straight middle stays smooth.
        let wave = trace("M0 0C0 1 1 1 1 0S2-1 2 0");
        let points = &wave.contours[0].points;
        let middle = points.iter().position(|p| *p == [1., 0.]).unwrap();
        let [before, after] = [points[middle - 1], points[middle + 1]];
        assert!((before[1] + after[1]).abs() < 1e-9 && (before[0] + after[0] - 2.).abs() < 1e-9);
    }

    #[test]
    fn mistakes_keep_what_came_before() {
        for (data, message) in [
            ("L1 1", "begins with M"),
            ("M0 0L1 1 2", "more numbers after L"),
            ("M0 0L1 1ZX", "unknown command X"),
            ("M0 0L1 1z 5", "expected a command"),
        ] {
            let mut trace = Trace::new(1e-4);
            assert!(trace.data(data).unwrap_err().contains(message), "{data}");
        }
        let mut kept = Trace::new(1e-4);
        assert!(kept.data("M0 0L1 1L2").is_err());
        assert_eq!(kept.contours[0].points, [[0., 0.], [1., 1.]]);
    }
}
