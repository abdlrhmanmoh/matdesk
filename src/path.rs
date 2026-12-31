//! Unwrapped UV paths, flattened once; only rasterization makes them periodic.
use crate::mathlib::Math as _;
use crate::{Error, Field, Node, Run, pbr::Value};

/// Chords per spline span. Straight spans stay a single segment.
const STEPS: u32 = 32;
type Point = [f64; 2];

fn sub(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}
fn mix(a: Point, b: Point, t: f64) -> Point {
    [0, 1].map(|j| a[j] * (1. - t) + b[j] * t)
}

/// Resolution-independent polyline with cumulative arc length per vertex. Vertices never
/// repeat consecutively, and a closed path ends with a copy of its first vertex.
#[derive(Debug)]
pub(crate) struct PathData {
    vertices: Vec<Point>,
    lengths: Vec<f64>,
    pub(crate) closed: bool,
}

impl PathData {
    pub(crate) fn buffer_bytes(&self) -> usize {
        self.vertices.capacity() * size_of::<Point>() + self.lengths.capacity() * size_of::<f64>()
    }
    /// Expects validated points, at least two of them distinct.
    fn new(closed: bool, smooth: bool, points: &[[f32; 2]]) -> Self {
        let mut knots: Vec<Point> = points.iter().map(|p| p.map(f64::from)).collect();
        knots.dedup();
        if closed && knots.len() > 1 && knots.first() == knots.last() {
            knots.pop();
        }
        let n = knots.len();
        let mut path = Self {
            vertices: vec![knots[0]],
            lengths: vec![0.],
            closed,
        };
        for i in 0..if closed { n } else { n - 1 } {
            let (a, b) = (knots[i], knots[(i + 1) % n]);
            if smooth {
                // Open ends reflect their neighbor, so the end tangent follows the chord.
                let before = if closed || i > 0 {
                    knots[(i + n - 1) % n]
                } else {
                    mix(a, b, -1.)
                };
                let after = if closed || i + 2 < n {
                    knots[(i + 2) % n]
                } else {
                    mix(a, b, 2.)
                };
                for step in 1..=STEPS {
                    let t = f64::from(step) / f64::from(STEPS);
                    path.push(centripetal([before, a, b, after], t));
                }
            } else {
                path.push(b);
            }
        }
        path
    }
    /// A line through all points, or nothing if they are all the same.
    pub(crate) fn through(closed: bool, points: Vec<Point>) -> Option<Self> {
        let mut path = Self {
            vertices: vec![*points.first()?],
            lengths: vec![0.],
            closed,
        };
        points[1..].iter().for_each(|&p| path.push(p));
        if closed {
            path.push(points[0]);
        }
        (path.vertices.len() > 1).then_some(path)
    }
    pub(crate) fn fill(&self, w: u32, h: u32) -> Result<Field, Error> {
        crate::vector::inside(&self.vertices, w, h)
    }
    fn push(&mut self, p: Point) {
        let last = self.vertices.len() - 1;
        let [x, y] = sub(p, self.vertices[last]);
        let length = x.m_hypot(y);
        if length > 0. {
            self.vertices.push(p);
            self.lengths.push(self.lengths[last] + length);
        }
    }
    /// Whether it comes back to its start, on itself or whole tiles away.
    pub(crate) fn returns(&self) -> bool {
        let last = self.vertices[self.vertices.len() - 1];
        let way = sub(last, self.vertices[0]);
        self.closed || way.iter().all(|x| (x - x.round()).abs() < 1e-6)
    }
    /// Corners of the line; those of a loop end where they start.
    pub(crate) fn points(&self) -> &[Point] {
        &self.vertices
    }
    pub(crate) fn length(&self) -> f64 {
        self.lengths[self.lengths.len() - 1]
    }
    /// Position and unit tangent at a fraction of total arc length. A corner belongs to
    /// its outgoing segment; the tolerance keeps rounding error from choosing sides.
    pub(crate) fn at(&self, fraction: f64) -> (Point, Point) {
        let last = self.lengths.len() - 1;
        let total = self.lengths[last];
        let s = fraction * total;
        let end = self
            .lengths
            .partition_point(|&l| l <= s + 1e-6 * total)
            .clamp(1, last);
        let (a, b) = (self.vertices[end - 1], self.vertices[end]);
        let (from, to) = (self.lengths[end - 1], self.lengths[end]);
        let t = ((s - from) / (to - from)).clamp(0., 1.);
        let d = sub(b, a);
        let length = d[0].m_hypot(d[1]);
        (mix(a, b, t), d.map(|x| x / length))
    }
    /// Every periodic copy that can be nearest to some point of the unit tile.
    fn periodic_segments(&self) -> Vec<Segment> {
        // No point on the torus is farther than this from a given point.
        let reach = std::f64::consts::FRAC_1_SQRT_2 + 1e-9;
        let mut segments = Vec::new();
        for (index, pair) in self.vertices.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            let shifts = [0, 1].map(|j| {
                let first = (-reach - a[j].max(b[j])).ceil() as i64;
                first..=(1. + reach - a[j].min(b[j])).floor() as i64
            });
            for y in shifts[1].clone() {
                for x in shifts[0].clone() {
                    segments.push(Segment::new(
                        [a[0] + x as f64, a[1] + y as f64],
                        sub(b, a),
                        index,
                    ));
                }
            }
        }
        segments
    }
    fn stroke(&self, width: f32, w: u32, h: u32) -> Result<Field, Error> {
        let half = f64::from(width) * 0.5;
        let at = self.raster(w, h, move |segments, p| {
            (nearest(segments, p) - half) as f32
        });
        Field::scan(w, h, Vec::new, at)
    }
    /// The same with a width that changes evenly from the start to the end.
    fn tapered(&self, width: f32, ends: [f32; 2], w: u32, h: u32) -> Result<Field, Error> {
        let [a, b] = ends.map(|end| f64::from(width) * 0.5 * f64::from(end));
        let total = self.length();
        // A wider part farther away can be nearer than the closest line.
        let slack = (b - a).abs();
        let at = self.raster_within(slack, w, h, move |segments, p| {
            let edges = segments.iter().map(|segment| {
                let (squared, t) = segment.project(p);
                let i = segment.index;
                let arc = self.lengths[i] + t * (self.lengths[i + 1] - self.lengths[i]);
                squared.sqrt() - (a + (b - a) * arc / total)
            });
            edges.fold(f64::INFINITY, f64::min) as f32
        });
        Field::scan(w, h, Vec::new, at)
    }

    fn mapped<T: Default>(
        &self,
        w: u32,
        h: u32,
        width: f32,
        repeats: u32,
        sample: impl Fn(f64, f64) -> Result<T, Error>,
    ) -> impl Fn(&mut Near, usize) -> T {
        let width = f64::from(width);
        let total = *self.lengths.last().unwrap();
        let edge = 0.5 / f64::from(h);
        self.raster(w, h, move |segments, p| {
            // Stable segment and copy order survives block culling.
            let mut best = None;
            let mut distance = f64::INFINITY;
            for segment in segments {
                let (d, t) = segment.project(p);
                if d < distance {
                    distance = d;
                    best = Some((segment, t));
                }
            }
            if distance > width * width * 0.25 {
                return T::default();
            }
            let (segment, t) = best.unwrap();
            let i = segment.index;
            let arc = self.lengths[i] + t * (self.lengths[i + 1] - self.lengths[i]);
            let [dx, dy] = segment.delta;
            let [x, y] = sub(p, segment.start);
            let transverse = (dx * y - dy * x) / segment.squared_length.sqrt();
            let u = arc / total * f64::from(repeats);
            let v = (0.5 + transverse / width).clamp(edge, 1. - edge);
            sample(u, v).expect("finite path coordinates")
        })
    }

    fn raster<T>(
        &self,
        w: u32,
        h: u32,
        shade: impl Fn(&[Segment], Point) -> T,
    ) -> impl Fn(&mut Near, usize) -> T {
        self.raster_within(0., w, h, shade)
    }

    /// `slack` keeps segments that are this much farther away than the nearest one.
    fn raster_within<T>(
        &self,
        slack: f64,
        w: u32,
        h: u32,
        shade: impl Fn(&[Segment], Point) -> T,
    ) -> impl Fn(&mut Near, usize) -> T {
        const BLOCK: usize = 16;
        let (fw, fh) = (f64::from(w), f64::from(h));
        let segments = self.periodic_segments();
        // Distance is 1-Lipschitz: a segment nearest to any texel in a block is at most
        // two block radii farther from the block center than the center's own nearest.
        let radius = (BLOCK as f64 * 0.5 / fw).m_hypot(BLOCK as f64 * 0.5 / fh);
        let columns = (w as usize).div_ceil(BLOCK);
        move |near: &mut Near, i: usize| {
            let (x, y) = (i % w as usize, i / w as usize);
            let (column, row) = (x / BLOCK, y / BLOCK);
            near.resize_with(columns, Default::default);
            let (known, near) = &mut near[column];
            if *known != Some(row) {
                *known = Some(row);
                let center = [
                    ((column * BLOCK) as f64 + BLOCK as f64 * 0.5) / fw,
                    ((row * BLOCK) as f64 + BLOCK as f64 * 0.5) / fh,
                ];
                let limit = nearest(&segments, center) + 2. * radius + 1e-9 + slack;
                near.clear();
                near.extend(
                    segments
                        .iter()
                        .filter(|s| s.squared(center) <= limit * limit),
                );
            }
            let p = [(x as f64 + 0.5) / fw, (y as f64 + 0.5) / fh];
            shade(near, p)
        }
    }
}

/// For each column of blocks the row it was last asked for, and the segments that can be
/// nearest to a texel there.
type Near = Vec<(Option<usize>, Vec<Segment>)>;

#[derive(Debug, Clone, Copy)]
struct Segment {
    start: Point,
    delta: Point,
    squared_length: f64,
    index: usize,
}
impl Segment {
    fn new(start: Point, delta: Point, index: usize) -> Self {
        Self {
            index,
            start,
            delta,
            squared_length: delta[0] * delta[0] + delta[1] * delta[1],
        }
    }
    fn squared(&self, p: Point) -> f64 {
        self.project(p).0
    }
    fn project(&self, p: Point) -> (f64, f64) {
        let [x, y] = sub(p, self.start);
        let [dx, dy] = self.delta;
        let t = ((x * dx + y * dy) / self.squared_length).clamp(0., 1.);
        let (x, y) = (x - t * dx, y - t * dy);
        (x * x + y * y, t)
    }
}
fn nearest(segments: &[Segment], p: Point) -> f64 {
    segments
        .iter()
        .fold(f64::INFINITY, |d, s| d.min(s.squared(p)))
        .sqrt()
}

/// Hermite form of the nonuniform Catmull-Rom span b..c with knot spacing |chord|^0.5.
fn centripetal([a, b, c, d]: [Point; 4], t: f64) -> Point {
    let knot = |p: Point, q: Point| {
        let [x, y] = sub(q, p);
        x.m_hypot(y).sqrt()
    };
    let (before, span, after) = (knot(a, b), knot(b, c), knot(c, d));
    let (t2, t3) = (t * t, t * t * t);
    [0, 1].map(|j| {
        let chord = (c[j] - b[j]) / span;
        let start = span * ((b[j] - a[j]) / before - (c[j] - a[j]) / (before + span) + chord);
        let end = span * (chord - (d[j] - b[j]) / (span + after) + (d[j] - c[j]) / after);
        (2. * t3 - 3. * t2 + 1.) * b[j]
            + (t3 - 2. * t2 + t) * start
            + (3. * t2 - 2. * t3) * c[j]
            + (t3 - t2) * end
    })
}

pub(crate) fn evaluate(node: &Node, w: u32, h: u32, run: &Run) -> Result<Value, Error> {
    Ok(match node {
        Node::Path {
            closed,
            smooth,
            points,
        } => Value::Path(PathData::new(*closed == 1, *smooth == 1, points)),
        Node::CurveMap {
            path,
            pattern,
            width,
            repeats,
        } => {
            let path = run.path(path);
            if let Some(gray) = run.get(pattern) {
                Value::Gray(Field::scan(
                    w,
                    h,
                    Vec::new,
                    path.mapped(w, h, *width, *repeats, |u, v| gray.sample(u, v)),
                )?)
            } else {
                let color = run.color(pattern).unwrap();
                Value::Color(crate::RgbField::scan(
                    w,
                    h,
                    Vec::new,
                    path.mapped(w, h, *width, *repeats, |u, v| color.sample(u, v)),
                )?)
            }
        }
        Node::Stroke { path, width, ends } => {
            let path = run.path(path);
            Value::Gray(if *ends == [1.; 2] {
                path.stroke(*width, w, h)?
            } else {
                path.tapered(*width, *ends, w, h)?
            })
        }
        _ => unreachable!("not a path operation"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Point, b: Point, tolerance: f64) -> bool {
        let [x, y] = sub(a, b);
        x.m_hypot(y) <= tolerance
    }

    #[test]
    fn spline_passes_through_every_control_point() {
        let points = [[0.1, 0.7], [0.3, 0.25], [0.32, 0.27], [0.9, 0.2]];
        for closed in [false, true] {
            let smooth = PathData::new(closed, true, &points);
            for (i, p) in points.iter().enumerate() {
                assert_eq!(smooth.vertices[i * STEPS as usize], p.map(f64::from));
            }
            let straight = PathData::new(closed, false, &points);
            assert_eq!(straight.vertices.len(), if closed { 5 } else { 4 });
            assert!(smooth.lengths.last() > straight.lengths.last());
            if closed {
                assert_eq!(smooth.vertices.first(), smooth.vertices.last());
            }
        }
    }

    #[test]
    fn coincident_neighbors_collapse_and_two_point_splines_are_straight() {
        let p = [
            [0.25, 0.5],
            [0.25, 0.5],
            [0.75, 0.5],
            [0.75, 0.5],
            [0.25, 0.5],
        ];
        assert_eq!(PathData::new(true, false, &p).lengths, [0., 0.5, 1.]);
        for smooth in [false, true] {
            let path = PathData::new(false, smooth, &p[1..3]);
            assert!((path.lengths.last().unwrap() - 0.5).abs() < 1e-12);
            let (center, tangent) = path.at(0.25);
            assert!(close(center, [0.375, 0.5], 1e-12));
            assert!(close(tangent, [1., 0.], 1e-12));
        }
    }

    #[test]
    fn arc_length_lookup_ignores_uneven_control_spacing() {
        let line = PathData::new(false, true, &[[0., 0.], [0.0625, 0.], [1., 0.]]);
        for i in 0..=10 {
            let t = f64::from(i) / 10.;
            assert!(close(line.at(t).0, [t, 0.], 1e-12));
        }
    }

    #[test]
    fn corners_take_the_outgoing_tangent_and_open_ends_the_incoming_one() {
        let square = [[0.2, 0.1], [0.8, 0.1], [0.8, 0.7], [0.2, 0.7]];
        let path = PathData::new(true, false, &square);
        for (i, tangent) in [[1., 0.], [0., 1.], [-1., 0.], [0., -1.]]
            .into_iter()
            .enumerate()
        {
            let (center, found) = path.at(i as f64 / 4.);
            assert!(close(center, square[i].map(f64::from), 1e-6));
            assert!(close(found, tangent, 1e-12), "corner {i}");
        }
        let open = PathData::new(false, false, &square);
        assert!(close(open.at(1.).0, square[3].map(f64::from), 0.));
        assert!(close(open.at(1.).1, [-1., 0.], 1e-12));
    }

    #[test]
    fn culled_stroke_matches_every_segment_over_all_wide_copies() {
        let points = [
            [-0.9, 0.2],
            [0.4, 1.8],
            [1.9, -0.7],
            [0.6, 0.55],
            [0.95, 0.1],
        ];
        for (closed, smooth) in [(false, false), (true, false), (false, true), (true, true)] {
            let path = PathData::new(closed, smooth, &points);
            let mut all = Vec::new();
            for pair in path.vertices.windows(2) {
                for x in -4..=4 {
                    for y in -4..=4 {
                        let start = [pair[0][0] + f64::from(x), pair[0][1] + f64::from(y)];
                        all.push(Segment::new(start, sub(pair[1], pair[0]), 0));
                    }
                }
            }
            let field = path.stroke(0.03, 53, 37).unwrap();
            for (i, &found) in field.pixels().iter().enumerate() {
                let p = [((i % 53) as f64 + 0.5) / 53., ((i / 53) as f64 + 0.5) / 37.];
                let expected = nearest(&all, p) - f64::from(0.03_f32) * 0.5;
                assert!((f64::from(found) - expected).abs() < 1e-7);
            }
        }
    }
}
