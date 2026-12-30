//! Filled outlines: words, SVG files and closed curves. Everything is flattened once, in
//! units of its own, and only painting makes it periodic.
use crate::{Error, Field, Node, RgbField, Run, parallel, path::PathData, pbr::Value};
use std::fmt;

pub(crate) mod font;
pub(crate) mod layout;
mod shape;
mod stroke;
mod style;
pub(crate) mod svg;
mod trace;
pub(crate) mod xml;

pub(crate) type Point = [f64; 2];

/// Largest distance of a flattened curve from the true one, in units of a drawing whose
/// longer side, or capital letter, is 1.
pub(crate) const FLAT: f64 = 4e-5;
/// Points in one drawing.
const LONGEST: usize = 3_000_000;
/// Lines per texel at which outlines are read. Along a line coverage is exact.
const LINES: usize = 16;

/// Closed outlines painted at once in one color.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Piece {
    pub outlines: Vec<Vec<[f32; 2]>>,
    pub even_odd: bool,
    /// Linear RGB.
    pub color: [f32; 3],
    pub opacity: f32,
}

/// A curve of an SVG file, for use as a path.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Line {
    pub points: Vec<[f32; 2]>,
    pub closed: bool,
}

/// What a `text` or `svg` call paints. The place it is put at is its origin.
#[derive(Clone)]
pub struct Drawing {
    /// Painted in order, later ones on top.
    pieces: Vec<Piece>,
    lines: Vec<Line>,
    /// Width, to shrink words that are too long.
    width: f64,
    notes: Vec<String>,
    digest: u64,
}
impl PartialEq for Drawing {
    fn eq(&self, other: &Self) -> bool {
        self.digest == other.digest
            && self.width == other.width
            && self.pieces == other.pieces
            && self.lines == other.lines
    }
}
/// Short, since the cache hashes it. Equality compares everything.
impl fmt::Debug for Drawing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Drawing({:016x})", self.digest)
    }
}

impl Drawing {
    pub(crate) fn new(
        pieces: Vec<Piece>,
        lines: Vec<Line>,
        width: f64,
        notes: Vec<String>,
    ) -> Result<Self, String> {
        // FNV-1a over all numbers.
        let mut digest = 0xcbf2_9ce4_8422_2325_u64;
        let mut count = 0;
        let mut add = |bits: u32| {
            digest = (digest ^ u64::from(bits)).wrapping_mul(0x0100_0000_01b3);
        };
        for piece in &pieces {
            for outline in &piece.outlines {
                count += outline.len();
                for p in outline {
                    if !p.iter().all(|x| x.is_finite() && x.abs() < 1e4) {
                        return Err("an outline runs too far away".into());
                    }
                    p.iter().for_each(|x| add(x.to_bits()));
                }
                add(1);
            }
            piece.color.iter().for_each(|x| add(x.to_bits()));
            add(piece.opacity.to_bits() ^ u32::from(piece.even_odd));
        }
        for line in &lines {
            count += line.points.len();
            line.points.iter().flatten().for_each(|x| add(x.to_bits()));
            add(u32::from(line.closed));
        }
        if count > LONGEST {
            return Err(format!("too detailed: over {LONGEST} points"));
        }
        Ok(Self {
            pieces,
            lines,
            width,
            notes,
            digest,
        })
    }
    /// What was left out or read differently, in plain words.
    pub fn notes(&self) -> &[String] {
        &self.notes
    }
    pub(crate) fn lines(&self) -> &[Line] {
        &self.lines
    }
    /// One curve in tile coordinates, from SVG path data.
    pub(crate) fn curve(data: &str) -> Result<Self, String> {
        let mut pen = trace::Trace::new(FLAT);
        pen.data(data)?;
        let count = pen.contours.len();
        let [contour] = pen.contours.as_slice() else {
            return Err(format!("expected one curve, there are {count}"));
        };
        let far = |x: &f64| !crate::constraints::PATH_COORDS.contains(*x);
        if contour.points.as_flattened().iter().any(far) {
            return Err("the curve leaves -1..2".into());
        }
        let line = Line {
            points: contour.points.iter().map(|p| p.map(|x| x as f32)).collect(),
            closed: contour.closed,
        };
        Self::new(Vec::new(), vec![line], 1., Vec::new())
    }
}

pub(crate) fn evaluate(node: &Node, w: u32, h: u32, run: &Run) -> Result<Value, Error> {
    match node {
        Node::Drawn {
            drawing,
            place,
            output,
        } => match output {
            DrawingOutput::Mask => drawing.mask(place, w, h).map(Value::Gray),
            DrawingOutput::Id => drawing.ids(place, w, h).map(Value::Gray),
            DrawingOutput::Color => drawing.color(place, w, h).map(Value::Color),
        },
        Node::DrawnPath {
            drawing,
            index,
            place,
        } => {
            let line = (*index as usize).checked_sub(1);
            let line = line.and_then(|i| drawing.lines.get(i));
            let line = line.ok_or(Error::InvalidParameter("no curve of this index"))?;
            let map = place.map(drawing.width);
            let points: Vec<Point> = line.points.iter().map(|&p| map(p)).collect();
            let path = PathData::through(line.closed, points);
            path.map(Value::Path)
                .ok_or(Error::InvalidParameter("the curve has no length"))
        }
        Node::FillPath { path } => run.path(path).fill(w, h).map(Value::Gray),
        Node::Picture {
            picture,
            place,
            plan,
        } => picture.render(place, *plan, w, h),
        _ => unreachable!("not a drawing"),
    }
}

/// Where and how large something is drawn on the tile.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    /// Of a capital letter or the longer side, in tile heights.
    pub size: f32,
    /// Shrink until it is at most this share of the tile wide; 0 leaves the size alone.
    pub width: f32,
    pub center: [f32; 2],
    /// Clockwise.
    pub degrees: f32,
    /// Physical width of the tile over its height.
    pub aspect: f32,
    /// Copies side by side and one below the other.
    pub copies: [u32; 2],
    /// Move every second row by this share of the distance between copies.
    pub shift: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawingOutput {
    Mask,
    Color,
    /// A gray of its own for every letter or shape, 0 around.
    Id,
}

impl Placement {
    /// Scale of the drawing in tile heights.
    fn scale(&self, width: f64) -> f64 {
        let (size, limit) = (f64::from(self.size), f64::from(self.width));
        let wide = size * width / f64::from(self.aspect);
        if limit > 0. && wide > limit {
            size * limit / wide
        } else {
            size
        }
    }
    /// From drawing units to tile coordinates of the first copy.
    pub(crate) fn map(&self, width: f64) -> impl Fn([f32; 2]) -> Point + use<> {
        let scale = self.scale(width);
        let (sin, cos) = crate::scatter::turn(f64::from(self.degrees));
        let across = scale / f64::from(self.aspect);
        let center = self.center.map(f64::from);
        move |p| {
            let [x, y] = p.map(f64::from);
            [
                center[0] + (cos * x - sin * y) * across,
                center[1] + (sin * x + cos * y) * scale,
            ]
        }
    }
    /// The offsets of one row of copies, in tiles.
    fn row(&self, row: u32) -> (f64, impl Iterator<Item = f64> + use<>) {
        let [across, down] = self.copies;
        let shift = f64::from(self.shift) * f64::from(row % 2);
        let columns = (0..across).map(move |i| (f64::from(i) + shift) / f64::from(across));
        (f64::from(row) / f64::from(down), columns)
    }
}

/// Outlines of one piece in texels, sorted into rows.
struct Shape {
    edges: Vec<Edge>,
    even_odd: bool,
    top: f64,
    bottom: f64,
    /// Edges of the row `top.floor() + i` are `order[starts[i]..starts[i + 1]]`.
    starts: Vec<u32>,
    order: Vec<u32>,
}
struct Edge {
    top: Point,
    bottom: Point,
    down: bool,
}

impl Shape {
    fn new(piece: &Piece, map: impl Fn([f32; 2]) -> Point) -> Self {
        let mut edges = Vec::new();
        let (mut top, mut bottom) = (f64::INFINITY, f64::NEG_INFINITY);
        for outline in &piece.outlines {
            let points: Vec<Point> = outline.iter().map(|&p| map(p)).collect();
            for (i, &a) in points.iter().enumerate() {
                let b = points[(i + 1) % points.len()];
                top = top.min(a[1]);
                bottom = bottom.max(a[1]);
                if a[1] != b[1] {
                    let down = a[1] < b[1];
                    let (top, bottom) = if down { (a, b) } else { (b, a) };
                    edges.push(Edge { top, bottom, down });
                }
            }
        }
        if edges.is_empty() {
            (top, bottom) = (0., 0.);
        }
        // Count, then fill: two passes over the rows of every edge.
        let first = top.floor();
        let rows = (bottom.floor() - first) as usize + 1;
        let span = |e: &Edge| {
            let row = |y: f64| (y.floor() - first) as usize;
            row(e.top[1])..=row(e.bottom[1])
        };
        let mut starts = vec![0u32; rows + 1];
        for edge in &edges {
            for row in span(edge) {
                starts[row + 1] += 1;
            }
        }
        for i in 0..rows {
            starts[i + 1] += starts[i];
        }
        let mut next = starts.clone();
        let mut order = vec![0; starts[rows] as usize];
        for (i, edge) in edges.iter().enumerate() {
            for row in span(edge) {
                order[next[row] as usize] = i as u32;
                next[row] += 1;
            }
        }
        Self {
            edges,
            even_odd: piece.even_odd,
            top,
            bottom,
            starts,
            order,
        }
    }
    /// The insides along the line at `y`, from left to right.
    fn cut(&self, y: f64, crossings: &mut Vec<(f64, i32)>, mut span: impl FnMut(f64, f64)) {
        if y < self.top || y >= self.bottom {
            return;
        }
        let row = (y.floor() - self.top.floor()) as usize;
        crossings.clear();
        for &i in &self.order[self.starts[row] as usize..self.starts[row + 1] as usize] {
            let Edge { top, bottom, down } = &self.edges[i as usize];
            if y >= top[1] && y < bottom[1] {
                let t = (y - top[1]) / (bottom[1] - top[1]);
                let x = top[0] + t * (bottom[0] - top[0]);
                crossings.push((x, if *down { 1 } else { -1 }));
            }
        }
        crossings.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut winding = 0;
        let mut start = 0.;
        for &(x, turn) in crossings.iter() {
            let inside = |n: i32| if self.even_odd { n & 1 != 0 } else { n != 0 };
            let was = inside(winding);
            winding += turn;
            match (was, inside(winding)) {
                (false, true) => start = x,
                (true, false) if x > start => span(start, x),
                _ => {}
            }
        }
    }
}

/// Everything of one drawing that is needed row by row.
struct Canvas {
    shapes: Vec<Shape>,
    place: Placement,
    size: [f64; 2],
}

impl Canvas {
    fn new(drawing: &Drawing, place: &Placement, [w, h]: [u32; 2]) -> Self {
        let size = [f64::from(w), f64::from(h)];
        let map = place.map(drawing.width);
        let texel = |p| {
            let [x, y] = map(p);
            [x * size[0], y * size[1]]
        };
        Self {
            shapes: drawing
                .pieces
                .iter()
                .map(|piece| Shape::new(piece, texel))
                .collect(),
            place: *place,
            size,
        }
    }
    /// Whether any copy of a shape reaches into row `y`.
    fn touches(&self, shape: &Shape, y: usize) -> bool {
        let h = self.size[1];
        (0..self.place.copies[1]).any(|row| {
            let y = y as f64 - self.place.row(row).0 * h;
            ((shape.top - y - 1.) / h).ceil() <= ((shape.bottom - y) / h).floor()
        })
    }
    /// The insides of one shape and all its copies at `y`, wrapped into the tile.
    fn cut(&self, shape: &Shape, y: f64, room: &mut Room) {
        let [w, h] = self.size;
        let Room {
            spans, crossings, ..
        } = room;
        for row in 0..self.place.copies[1] {
            let (down, _) = self.place.row(row);
            let y = y - down * h;
            let first = ((shape.top - y) / h).ceil() as i64;
            let last = ((shape.bottom - y) / h).floor() as i64;
            for turn in first..=last {
                shape.cut(y + turn as f64 * h, crossings, |a, b| {
                    for across in self.place.row(row).1 {
                        let from = a + across * w;
                        let from = from - (from / w).floor() * w;
                        if b - a >= w {
                            spans.push((0., w));
                            continue;
                        }
                        let to = from + (b - a);
                        spans.push((from, to.min(w)));
                        if to > w {
                            spans.push((0., to - w));
                        }
                    }
                });
            }
        }
    }
}

/// Scratch memory of one worker.
#[derive(Default)]
struct Room {
    spans: Vec<(f64, f64)>,
    crossings: Vec<(f64, i32)>,
    /// Covered share of each texel, and what is added from each texel on.
    cover: Vec<f64>,
    steps: Vec<f64>,
    /// Texels that the row has touched so far.
    reach: std::ops::Range<usize>,
}

impl Room {
    fn new(w: usize) -> Self {
        Self {
            cover: vec![0.; w],
            steps: vec![0.; w],
            ..Self::default()
        }
    }
    /// Add the union of the spans, as one line of a row.
    fn merge(&mut self) {
        self.spans
            .sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let weight = 1. / LINES as f64;
        let last = self.cover.len() - 1;
        let mut done = 0.;
        for &(from, to) in &self.spans {
            let from = f64::max(from, done);
            if to <= from {
                continue;
            }
            done = to;
            let (a, b) = ((from as usize).min(last), (to as usize).min(last));
            self.reach = if self.reach.is_empty() {
                a..b + 1
            } else {
                self.reach.start.min(a)..self.reach.end.max(b + 1)
            };
            if a == b {
                self.cover[a] += (to - from) * weight;
            } else {
                self.cover[a] += ((a + 1) as f64 - from) * weight;
                self.cover[b] += (to - b as f64) * weight;
                self.steps[a + 1] += weight;
                self.steps[b] -= weight;
            }
        }
        self.spans.clear();
    }
    /// Read the finished row and start the next one.
    fn finish(&mut self, mut at: impl FnMut(usize, f64)) {
        let mut full = 0.;
        for i in std::mem::take(&mut self.reach) {
            full += std::mem::take(&mut self.steps[i]);
            let share = std::mem::take(&mut self.cover[i]) + full;
            // Sums of sixteenths of spans can miss 0 and 1 by rounding alone.
            if share > 1e-9 {
                at(i, if share > 1. - 1e-9 { 1. } else { share });
            }
        }
    }
}

fn fill<T: Copy + Send>(
    w: u32,
    h: u32,
    empty: T,
    row: impl Fn(usize, &mut [T], &mut Room) + Sync,
) -> Result<Vec<T>, Error> {
    // The caller's field constructors check the extent; do it before the buffer exists.
    let len = (w as usize)
        .checked_mul(h as usize)
        .filter(|&n| n > 0)
        .ok_or(Error::InvalidExtent)?;
    let mut out = Vec::new();
    out.try_reserve_exact(len)
        .map_err(|_| Error::InvalidExtent)?;
    out.resize(len, empty);
    let w = w as usize;
    parallel::rows(&mut out, w, 8192, |first, chunk| {
        let mut room = Room::new(w);
        for (i, texels) in chunk.chunks_mut(w).enumerate() {
            row(first + i, texels, &mut room);
        }
        Ok(())
    })?;
    Ok(out)
}

fn lines(y: usize) -> impl Iterator<Item = f64> {
    (0..LINES).map(move |k| y as f64 + (k as f64 + 0.5) / LINES as f64)
}

/// The inside of one closed outline in tile coordinates.
pub(crate) fn inside(outline: &[Point], w: u32, h: u32) -> Result<Field, Error> {
    let piece = Piece {
        outlines: vec![outline.iter().map(|p| p.map(|x| x as f32)).collect()],
        even_odd: false,
        color: [1.; 3],
        opacity: 1.,
    };
    let drawing = Drawing::new(vec![piece], Vec::new(), 1., Vec::new());
    let place = Placement {
        size: 1.,
        width: 0.,
        center: [0.; 2],
        degrees: 0.,
        aspect: 1.,
        copies: [1; 2],
        shift: 0.,
    };
    let drawing = drawing.map_err(|_| Error::InvalidParameter("the path is too long to fill"))?;
    drawing.mask(&place, w, h)
}

impl Drawing {
    pub(crate) fn mask(&self, place: &Placement, w: u32, h: u32) -> Result<Field, Error> {
        if self.pieces.iter().any(|p| p.opacity < 1.) {
            let paint = self.paint(place, w, h)?;
            return Field::new(w, h, paint.iter().map(|p| p[3]).collect());
        }
        let canvas = Canvas::new(self, place, [w, h]);
        // All pieces of a line together, so that neighbors that touch leave no gap.
        let pixels = fill(w, h, 0_f32, |y, texels, room| {
            let here = canvas.shapes.iter().filter(|s| canvas.touches(s, y));
            let here: Vec<&Shape> = here.collect();
            for line in lines(y) {
                for shape in &here {
                    canvas.cut(shape, line, room);
                }
                room.merge();
            }
            room.finish(|x, share| texels[x] = share as f32);
        })?;
        Field::new(w, h, pixels)
    }
    /// Color times coverage, and coverage.
    fn paint(&self, place: &Placement, w: u32, h: u32) -> Result<Vec<[f32; 4]>, Error> {
        let canvas = Canvas::new(self, place, [w, h]);
        fill(w, h, [0_f32; 4], |y, texels, room| {
            for (shape, piece) in canvas.shapes.iter().zip(&self.pieces) {
                if !canvas.touches(shape, y) {
                    continue;
                }
                for line in lines(y) {
                    canvas.cut(shape, line, room);
                    room.merge();
                }
                let [r, g, b] = piece.color;
                room.finish(|x, share| {
                    let share = share as f32 * piece.opacity;
                    for (old, new) in texels[x].iter_mut().zip([r, g, b, 1.]) {
                        *old += (new - *old) * share;
                    }
                });
            }
        })
    }
    /// Straight colors, carried a little past the edge, so that neither a mask over it nor
    /// a stamp made of it brings in the black around.
    pub(crate) fn color(&self, place: &Placement, w: u32, h: u32) -> Result<RgbField, Error> {
        RgbField::collected(w, h, spread(self.paint(place, w, h)?, [w, h]))
    }
    pub(crate) fn ids(&self, place: &Placement, w: u32, h: u32) -> Result<Field, Error> {
        let canvas = Canvas::new(self, place, [w, h]);
        let count = self.pieces.len() as f64;
        let pixels = fill(w, h, 0_f32, |y, texels, room| {
            for (i, shape) in canvas.shapes.iter().enumerate() {
                canvas.cut(shape, y as f64 + 0.5, room);
                let id = ((i + 1) as f64 / count) as f32;
                for (from, to) in room.spans.drain(..) {
                    // Texels whose center lies inside.
                    let (a, b) = ((from - 0.5).ceil() as usize, (to - 0.5).ceil() as usize);
                    texels[a..b.min(w as usize)].fill(id);
                }
            }
        })?;
        Field::new(w, h, pixels)
    }
}

/// Divide coverage out, and give empty texels the colors next to them for a few steps.
pub(crate) fn spread(paint: Vec<[f32; 4]>, [w, h]: [u32; 2]) -> Vec<[f32; 3]> {
    const STEPS: usize = 4;
    let (w, h) = (w as usize, h as usize);
    let straight = |p: [f32; 4]| [0, 1, 2].map(|j| if p[3] > 0. { p[j] / p[3] } else { 0. });
    let mut known: Vec<bool> = paint.iter().map(|p| p[3] > 0.).collect();
    let mut colors: Vec<[f32; 3]> = paint.into_iter().map(straight).collect();
    let mut front: Vec<usize> = (0..known.len()).filter(|&i| known[i]).collect();
    if front.len() == known.len() {
        return colors;
    }
    let around = |i: usize| {
        let (x, y) = (i % w, i / w);
        [(0, h - 1), (w - 1, 0), (1, 0), (0, 1)].map(|(dx, dy)| (y + dy) % h * w + (x + dx) % w)
    };
    for _ in 0..STEPS {
        let mut next: Vec<usize> = front
            .iter()
            .flat_map(|&i| around(i))
            .filter(|&i| !known[i])
            .collect();
        next.sort_unstable();
        next.dedup();
        let found: Vec<_> = next
            .iter()
            .map(|&i| {
                let near = around(i).into_iter().filter(|&j| known[j]);
                let (sum, n) = near.fold(([0.; 3], 0.), |(sum, n), j| {
                    let color: [f32; 3] = colors[j];
                    ([0, 1, 2].map(|k| sum[k] + color[k]), n + 1.)
                });
                sum.map(|x: f32| x / n)
            })
            .collect();
        for (&i, color) in next.iter().zip(found) {
            colors[i] = color;
            known[i] = true;
        }
        front = next;
    }
    colors
}
