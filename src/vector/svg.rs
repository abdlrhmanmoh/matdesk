//! SVG files as painted outlines. Text, pictures, filters and links to other files are left
//! out, with a note.
use super::{
    Drawing, FLAT, Line, Piece, Point,
    stroke::{self, Pen},
    style::{Paint, Sheet, Style, length},
    trace::{Contour, Numbers, Trace},
    xml::{self, Element},
};
use crate::mathlib::Math as _;
use std::collections::HashMap;

/// Bytes of one file.
pub(crate) const LARGEST: usize = 8 << 20;
/// Elements drawn, with every `use` counted again.
const MOST: usize = 100_000;

/// x' = a x + c y + e, y' = b x + d y + f.
type Matrix = [f64; 6];
const STAY: Matrix = [1., 0., 0., 1., 0., 0.];

fn chain(m: Matrix, n: Matrix) -> Matrix {
    let [a, b, c, d, e, f] = m;
    let at = |x: f64, y: f64| [a * x + c * y, b * x + d * y];
    let ([p, q], [r, s], [t, u]) = (at(n[0], n[1]), at(n[2], n[3]), at(n[4], n[5]));
    [p, q, r, s, t + e, u + f]
}
fn apply([a, b, c, d, e, f]: Matrix, [x, y]: Point) -> Point {
    [a * x + c * y + e, b * x + d * y + f]
}

fn transform(text: &str) -> Option<Matrix> {
    let mut all = STAY;
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let (name, tail) = rest.split_once('(')?;
        let (body, tail) = tail.split_once(')')?;
        rest = tail.trim_start_matches(|c: char| c.is_whitespace() || c == ',');
        let mut numbers = Numbers(body);
        let mut v = Vec::new();
        while !numbers.done() {
            v.push(numbers.next()?);
        }
        let one = match (name.trim(), v.as_slice()) {
            ("matrix", &[a, b, c, d, e, f]) => [a, b, c, d, e, f],
            ("translate", &[x]) => [1., 0., 0., 1., x, 0.],
            ("translate", &[x, y]) => [1., 0., 0., 1., x, y],
            ("scale", &[s]) => [s, 0., 0., s, 0., 0.],
            ("scale", &[x, y]) => [x, 0., 0., y, 0., 0.],
            ("rotate", &[angle, ref center @ ..]) if matches!(center.len(), 0 | 2) => {
                let (s, c) = crate::scatter::turn(angle);
                let [x, y] = <[f64; 2]>::try_from(center).unwrap_or_default();
                [c, s, -s, c, x - c * x + s * y, y - s * x - c * y]
            }
            ("skewX", &[angle]) => [1., 0., angle.to_radians().m_tan(), 1., 0., 0.],
            ("skewY", &[angle]) => [1., angle.to_radians().m_tan(), 0., 1., 0., 0.],
            _ => return None,
        };
        all = chain(all, one);
    }
    Some(all)
}

struct Reader<'a> {
    ids: HashMap<&'a str, &'a Element>,
    sheet: Sheet,
    /// Width and height of the page, for lengths in percent.
    page: Point,
    /// Largest error of a curve on the page.
    flat: f64,
    /// In page units until the end.
    pieces: Vec<(Piece, Vec<Vec<Point>>)>,
    lines: Vec<Contour>,
    drawn: usize,
    points: usize,
}

/// The rectangle that is fitted into the tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Fit {
    Page,
    Drawing,
}

pub(crate) fn parse(text: &str, fit: Fit) -> Result<Drawing, String> {
    let root = xml::parse(text)?;
    if root.name != "svg" {
        return Err(format!(
            "this is no SVG file: it begins with <{}>",
            root.name
        ));
    }
    let side = |name: &str| {
        let text = root.get(name).filter(|t| !t.contains('%'))?;
        length(text, 0.).filter(|&x| x > 0.)
    };
    let view = root.get("viewBox").and_then(|text| {
        let mut numbers = Numbers(text);
        let mut next = || numbers.next();
        Some([next()?, next()?, next()?, next()?]).filter(|v| v[2] > 0. && v[3] > 0.)
    });
    let stated = view.or_else(|| Some([0., 0., side("width")?, side("height")?]));
    let [_, _, w, h] = stated.unwrap_or([0., 0., 100., 100.]);
    let mut reader = Reader {
        ids: HashMap::new(),
        sheet: Sheet::default(),
        page: [w, h],
        flat: FLAT * w.max(h),
        pieces: Vec::new(),
        lines: Vec::new(),
        drawn: 0,
        points: 0,
    };
    reader.sheet.gather(&root);
    gather(&root, &mut reader.ids);
    let style = reader.sheet.style(&root, &Style::default(), 1.);
    for child in &root.children {
        reader.element(child, STAY, &style, 0)?;
    }
    reader.finish(stated, fit)
}

impl<'a> Reader<'a> {
    fn element(
        &mut self,
        element: &'a Element,
        matrix: Matrix,
        parent: &Style,
        depth: usize,
    ) -> Result<(), String> {
        self.drawn += 1;
        if self.drawn > MOST {
            return Err(format!("over {MOST} shapes"));
        }
        match element.name.as_str() {
            "defs" | "symbol" | "style" | "title" | "desc" | "metadata" | "linearGradient"
            | "radialGradient" | "clipPath" | "mask" | "marker" | "pattern" | "filter"
            | "namedview" => return Ok(()),
            name @ ("text" | "image" | "foreignObject" | "script" | "switch" | "video"
            | "animate" | "animateTransform" | "set") => {
                self.sheet.note(match name {
                    "text" => {
                        "text is left out: turn it into paths before saving, or use text()".into()
                    }
                    "image" => "pictures inside it are left out".into(),
                    _ => format!("<{name}> is left out"),
                });
                return Ok(());
            }
            _ => {}
        }
        let [w, h] = self.page;
        let diagonal = ((w * w + h * h) / 2.).sqrt();
        let style = self.sheet.style(element, parent, diagonal);
        if !style.shown {
            return Ok(());
        }
        let own = match element.get("transform") {
            Some(text) => transform(text).unwrap_or_else(|| {
                self.sheet
                    .note(format!("transform {text} is not understood"));
                STAY
            }),
            None => STAY,
        };
        let mut matrix = chain(matrix, own);
        let at = |name: &str, whole: f64| {
            element
                .get(name)
                .and_then(|text| length(text, whole))
                .unwrap_or(0.)
        };
        let scale = (matrix[0] * matrix[3] - matrix[1] * matrix[2]).abs().sqrt();
        let flat = if scale > 0. {
            self.flat / scale
        } else {
            return Ok(());
        };
        let mut pen = Trace::new(flat);
        match element.name.as_str() {
            "g" | "a" | "svg" => {
                if element.name == "svg" {
                    matrix = chain(matrix, [1., 0., 0., 1., at("x", w), at("y", h)]);
                }
                for child in &element.children {
                    self.element(child, matrix, &style, depth)?;
                }
                return Ok(());
            }
            "use" => {
                let link = element.get("href").unwrap_or("");
                let Some(id) = link.strip_prefix('#') else {
                    self.sheet.note("links to other files are never followed");
                    return Ok(());
                };
                let Some(&target) = self.ids.get(id) else {
                    return Ok(());
                };
                if depth > 16 {
                    return Err(format!("#{id} uses itself"));
                }
                let matrix = chain(matrix, [1., 0., 0., 1., at("x", w), at("y", h)]);
                if target.name == "symbol" {
                    for child in &target.children {
                        self.element(child, matrix, &style, depth + 1)?;
                    }
                    return Ok(());
                }
                return self.element(target, matrix, &style, depth + 1);
            }
            "path" => {
                if let Err(message) = pen.data(element.get("d").unwrap_or("")) {
                    // An empty path is a legal way to draw nothing.
                    if !element.get("d").unwrap_or("").trim().is_empty() {
                        let which = element.get("id").unwrap_or("a path");
                        self.sheet.note(format!("{which} stops early: {message}"));
                    }
                }
            }
            "rect" => {
                let (x, y) = (at("x", w), at("y", h));
                let (width, height) = (at("width", w), at("height", h));
                if width <= 0. || height <= 0. {
                    return Ok(());
                }
                let given = |name: &str, whole| {
                    element
                        .get(name)
                        .and_then(|t| length(t, whole))
                        .filter(|r| *r >= 0.)
                };
                let (rx, ry) = (given("rx", w), given("ry", h));
                let rx = rx.or(ry).unwrap_or(0.);
                let ry = given("ry", h).unwrap_or(rx).min(height / 2.);
                let rx = rx.min(width / 2.);
                let (right, bottom) = (x + width, y + height);
                pen.move_to([x + rx, y]);
                pen.line_to([right - rx, y]);
                pen.arc_to([rx, ry], 0., false, true, [right, y + ry]);
                pen.line_to([right, bottom - ry]);
                pen.arc_to([rx, ry], 0., false, true, [right - rx, bottom]);
                pen.line_to([x + rx, bottom]);
                pen.arc_to([rx, ry], 0., false, true, [x, bottom - ry]);
                pen.line_to([x, y + ry]);
                pen.arc_to([rx, ry], 0., false, true, [x + rx, y]);
                pen.close();
            }
            "circle" | "ellipse" => {
                let radii = match element.name.as_str() {
                    "circle" => [at("r", diagonal); 2],
                    _ => [at("rx", w), at("ry", h)],
                };
                if radii.iter().any(|r| *r <= 0.) {
                    return Ok(());
                }
                pen.ellipse([at("cx", w), at("cy", h)], radii);
            }
            "line" => {
                pen.move_to([at("x1", w), at("y1", h)]);
                pen.line_to([at("x2", w), at("y2", h)]);
            }
            "polyline" | "polygon" => {
                let mut numbers = Numbers(element.get("points").unwrap_or(""));
                let mut begun = false;
                while let Some(x) = numbers.next()
                    && let Some(y) = numbers.next()
                {
                    match begun {
                        true => pen.line_to([x, y]),
                        false => pen.move_to([x, y]),
                    }
                    begun = true;
                }
                if element.name == "polygon" {
                    pen.close();
                }
            }
            name => {
                self.sheet.note(format!("<{name}> is left out"));
                return Ok(());
            }
        }
        self.shape(pen.contours, matrix, &style, flat)
    }

    fn shape(
        &mut self,
        contours: Vec<Contour>,
        matrix: Matrix,
        style: &Style,
        flat: f64,
    ) -> Result<(), String> {
        if !style.visible || contours.is_empty() {
            return Ok(());
        }
        let placed =
            |points: &[Point]| -> Vec<Point> { points.iter().map(|&p| apply(matrix, p)).collect() };
        let mut paint = |outlines: Vec<Vec<Point>>, color, opacity: f64, even_odd| {
            self.points += outlines.iter().map(Vec::len).sum::<usize>();
            let Paint::Color(color) = color else { return };
            let opacity = opacity * style.opacity;
            if opacity <= 0. || outlines.is_empty() {
                return;
            }
            let piece = Piece {
                outlines: Vec::new(),
                even_odd,
                color: color.map(crate::srgb_byte),
                opacity: opacity as f32,
            };
            self.pieces.push((piece, outlines));
        };
        if style.fill != Paint::None {
            let outlines = contours.iter().map(|c| placed(&c.points)).collect();
            paint(outlines, style.fill, style.fill_opacity, style.even_odd);
        }
        if style.stroke != Paint::None && style.width > 0. {
            let pen = Pen {
                width: style.width,
                join: style.join,
                cap: style.cap,
                dashes: style.dashes.clone(),
                offset: style.offset,
            };
            let mut outlines = Vec::new();
            for contour in &contours {
                stroke::outline(contour, &pen, flat, super::LONGEST, &mut outlines);
            }
            let outlines = outlines.iter().map(|o| placed(o)).collect();
            paint(outlines, style.stroke, style.stroke_opacity, false);
        }
        if self.points > super::LONGEST {
            return Err(format!("too detailed: over {} points", super::LONGEST));
        }
        self.lines.extend(contours.iter().map(|c| Contour {
            points: placed(&c.points),
            closed: c.closed,
        }));
        Ok(())
    }

    fn finish(mut self, page: Option<[f64; 4]>, fit: Fit) -> Result<Drawing, String> {
        let painted = self.pieces.iter().flat_map(|(_, o)| o).flatten();
        let lines = self.lines.iter().flat_map(|l| &l.points);
        let mut bounds = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        let mut grow = |p: &Point| {
            for j in 0..2 {
                bounds[j] = bounds[j].min(p[j]);
                bounds[j + 2] = bounds[j + 2].max(p[j]);
            }
        };
        if self.pieces.is_empty() {
            lines.for_each(&mut grow);
        } else {
            painted.for_each(&mut grow);
        }
        if !(bounds[0] <= bounds[2] && bounds.iter().all(|x| x.is_finite())) {
            let why = match self.sheet.notes.is_empty() {
                true => String::new(),
                false => format!(": {}", self.sheet.notes.join("; ")),
            };
            return Err(format!("nothing in it can be drawn{why}"));
        }
        let drawing = [
            bounds[0],
            bounds[1],
            bounds[2] - bounds[0],
            bounds[3] - bounds[1],
        ];
        let [x, y, w, h] = page.filter(|_| fit == Fit::Page).unwrap_or(drawing);
        let long = w.max(h);
        if long <= 0. {
            return Err("nothing in it has a size".into());
        }
        let slack = 0.01 * long;
        let outside = bounds[0] < x - slack
            || bounds[1] < y - slack
            || bounds[2] > x + w + slack
            || bounds[3] > y + h + slack;
        if outside {
            self.sheet.note(
                "some shapes reach outside its page and are drawn too; fit=drawing takes all of them",
            );
        }
        let center = [x + w / 2., y + h / 2.];
        let unit = |points: Vec<Point>| -> Vec<[f32; 2]> {
            points
                .into_iter()
                .map(|p| [0, 1].map(|j| ((p[j] - center[j]) / long) as f32))
                .collect()
        };
        let pieces = self
            .pieces
            .into_iter()
            .map(|(piece, outlines)| Piece {
                outlines: outlines.into_iter().map(&unit).collect(),
                ..piece
            })
            .collect();
        let lines = self
            .lines
            .into_iter()
            .map(|line| Line {
                closed: line.closed,
                points: unit(line.points),
            })
            .collect();
        Drawing::new(pieces, lines, w / long, self.sheet.notes)
    }
}

fn gather<'a>(element: &'a Element, ids: &mut HashMap<&'a str, &'a Element>) {
    if let Some(id) = element.get("id") {
        ids.entry(id).or_insert(element);
    }
    element.children.iter().for_each(|child| gather(child, ids));
}
