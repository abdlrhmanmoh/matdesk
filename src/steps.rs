//! Every step of a graph at a glance: one picture, numbers and likely mistakes.
use crate::mathlib::Math as _;
use crate::{
    Depth, Error, Kind, Run, Session,
    export::{self, Format, Image},
    json, label,
};
use std::{collections::HashSet, fmt};

/// Something that renders without an error but is probably not what was meant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    pub node: String,
    /// Operation inside the binding, when it was written there.
    pub call: Option<String>,
    /// Line in the document.
    pub line: Option<usize>,
    /// Stable snake_case name: `flat`, `sparse`, `clipped`, `weak`, `seam`,
    /// `high_poly` or `unused`.
    pub kind: &'static str,
    pub message: String,
}
impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(line) = self.line {
            write!(f, "line {line}, ")?;
        }
        f.write_str(&self.node)?;
        if let Some(call) = &self.call {
            write!(f, " ({call})")?;
        }
        write!(f, ": {}", self.message)
    }
}
impl Warning {
    /// One JSON object with a fixed field order.
    pub fn to_json(&self) -> String {
        let mut out = String::from("{\"node\":");
        json::string(&mut out, &self.node);
        out.push_str(",\"call\":");
        json::optional(&mut out, self.call.as_deref());
        out.push_str(&format!(",\"line\":{}", number(self.line)));
        out.push_str(",\"kind\":");
        json::string(&mut out, self.kind);
        out.push_str(",\"message\":");
        json::string(&mut out, &self.message);
        out.push('}');
        out
    }
}
fn number(line: Option<usize>) -> String {
    line.map_or("null".into(), |n| n.to_string())
}

/// One binding of the document, or one port of a graph it calls.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub name: String,
    pub line: Option<usize>,
    pub kind: Kind,
    /// Lowest, mean and highest value over all channels. `None` for paths and layouts.
    pub values: Option<[f32; 3]>,
    /// Set by the graph. `None` is the usual 32-bit float.
    pub depth: Option<Depth>,
    /// What a region step cut the tile into.
    pub pieces: Option<Pieces>,
}
/// How many regions there are and how large: width and height of their boxes, in
/// millimeters where the document has `surface(width=,height=)`, else in shares of the tile.
#[derive(Debug, Clone, PartialEq)]
pub struct Pieces {
    pub count: usize,
    pub millimeters: bool,
    /// Smallest, middle and largest width, then the same for the height.
    pub sizes: [[f64; 3]; 2],
}
impl Pieces {
    fn of(regions: &crate::Regions, surface: Option<crate::Surface>) -> Option<Self> {
        let sizes = regions.sizes();
        let unit = surface.map_or([1.; 2], |s| [1e3 * s.width, 1e3 * s.height]);
        let of = |axis: usize| {
            let mut all: Vec<f64> = sizes.iter().map(|s| s[axis] * unit[axis]).collect();
            all.sort_by(f64::total_cmp);
            Some([*all.first()?, all[all.len() / 2], *all.last()?])
        };
        Some(Self {
            count: sizes.len(),
            millimeters: surface.is_some(),
            sizes: [of(0)?, of(1)?],
        })
    }
}

#[derive(Debug)]
pub struct Steps {
    /// In the order of the text.
    pub steps: Vec<Step>,
    pub warnings: Vec<Warning>,
    pictures: Vec<(String, Image)>,
}

struct Stats {
    values: [f32; 3],
    /// Shares of all samples below 0, above 1, off the lowest and off the highest value.
    below: f64,
    above: f64,
    off_low: f64,
    off_high: f64,
    /// Steepest sideways lean of a normal.
    tilt: f32,
}
impl Stats {
    fn new(samples: &[f32]) -> Self {
        let (mut low, mut high, mut sum, mut n) = (f32::INFINITY, f32::NEG_INFINITY, 0., 0.);
        for &x in samples {
            low = low.min(x);
            high = high.max(x);
            sum += f64::from(x);
            n += 1.;
        }
        let band = 0.02 * (high - low);
        let share = |test: &dyn Fn(f32) -> bool| {
            samples.iter().filter(|x| test(**x)).count() as f64 / f64::max(n, 1.)
        };
        Self {
            values: [low, (sum / f64::max(n, 1.)) as f32, high],
            below: share(&|x| x < -0.002),
            above: share(&|x| x > 1.002),
            off_low: share(&|x| x > low + band),
            off_high: share(&|x| x < high - band),
            tilt: 0.,
        }
    }
    fn of(run: &Run, name: &str) -> Option<Self> {
        if let Some(f) = run.get(name) {
            return Some(Self::new(&f.pixels().to_vec()));
        }
        if let Some(r) = run.region(name) {
            return Some(Self::new(&r.preview().pixels().to_vec()));
        }
        let f = run.color(name).or(run.normal(name))?;
        let samples: Vec<_> = f.pixels().iter().flatten().copied().collect();
        let lean = |f: &crate::RgbField| {
            let sideways = f.pixels().iter().map(|[x, y, _]| x.m_hypot(*y));
            sideways.fold(0., f32::max)
        };
        Some(Self {
            tilt: run.normal(name).map_or(0., lean),
            ..Self::new(&samples)
        })
    }
}

fn percent(share: f64) -> String {
    let percent = 100. * share;
    if percent < 0.1 {
        "under 0.1%".into()
    } else if percent < 10. {
        format!("{percent:.1}%")
    } else {
        format!("{percent:.0}%")
    }
}

/// What the numbers of one step say. `map` is set for exported outputs.
fn judge(kind: Kind, stats: &Stats, map: bool) -> Vec<(&'static str, String)> {
    /// Less than this much of a tile is easy to miss and rarely intended.
    const SPARSE: f64 = 0.002;
    let mut found = Vec::new();
    let [low, _, high] = stats.values;
    if kind == Kind::Gray && low < high {
        for (share, value) in [(stats.off_low, low), (stats.off_high, high)] {
            if share < SPARSE {
                found.push((
                    "sparse",
                    format!(
                        "{} everywhere but {} of the tile",
                        short(value),
                        percent(share)
                    ),
                ));
            }
        }
    }
    if map && kind != Kind::Normal {
        for (share, side) in [(stats.above, "above 1"), (stats.below, "below 0")] {
            if share > 0.005 {
                found.push((
                    "clipped",
                    format!("{} is {side} and will be cut off", percent(share)),
                ));
            }
        }
    }
    // An 8-bit map would round all of it to flat.
    if map && kind == Kind::Normal && stats.tilt > 0. && stats.tilt < 0.5 / 127. {
        found.push(("weak", "the relief is too shallow to see".into()));
    }
    found
}

/// Gray steps with less contrast look plain black, white or gray on the sheet.
const NARROW: f32 = 0.2;

fn short(x: f32) -> String {
    // Two digits that count, so that a thin mask does not read as nothing.
    let digits = match x.abs() {
        0. ..0.0001 => 0,
        size @ ..0.1 => (1. - size.m_log10().floor()) as usize,
        _ => 2,
    };
    let text = format!("{x:.digits$}");
    if digits == 0 {
        return "0".into();
    }
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}

impl Session {
    /// Evaluate every binding of the document and look for likely mistakes. Slower than
    /// rendering the maps: keep the size small.
    pub fn steps(&mut self, width: u32, height: u32) -> Result<Steps, Error> {
        let maps = self.maps();
        let has_maps = maps.iter().all(|m| self.graph().position(m).is_some());
        let mut steps: Vec<_> = self
            .graph()
            .nodes
            .iter()
            .filter(|s| !s.name.contains('#') && s.written_here())
            // A graph with one output is its own port.
            .filter(|s| {
                !s.name
                    .split_once('.')
                    .is_some_and(|(owner, _)| self.graph().position(owner).is_some())
            })
            .map(|s| Step {
                name: s.name.to_string(),
                line: s.origin.as_ref().map(|o| o.line),
                kind: self.graph().kind(&s.name),
                values: None,
                depth: self.graph().depth(&s.name),
                pieces: None,
            })
            .collect();
        steps.sort_by_key(|s| s.line);
        let used = self.used();
        let mut warnings: Vec<_> = steps
            .iter()
            .filter(|s| used.as_ref().is_some_and(|used| !used.contains(&s.name)))
            // Unneeded ports of a called graph are normal.
            .filter(|s| !s.name.contains('.'))
            .map(|s| Warning {
                node: s.name.clone(),
                call: None,
                line: s.line,
                kind: "unused",
                message: "no output needs it".into(),
            })
            .collect();
        let names: Vec<_> = steps.iter().map(|s| s.name.clone()).collect();
        let mut targets: Vec<_> = names.iter().map(String::as_str).collect();
        if targets.is_empty() {
            return Err(Error::NoTargets);
        }
        if has_maps {
            targets.extend(maps.iter().filter(|m| !names.iter().any(|n| n == *m)));
        }
        let volume = self.volume();
        let model = self.model().filter(|_| has_maps);
        let surface = self.surface();
        let run = self.evaluate_outputs(&targets, width, height)?;
        warnings.extend(run.warnings().iter().cloned());
        let mut pictures = Vec::new();
        for step in &mut steps {
            step.pieces = run.region(&step.name).and_then(|r| Pieces::of(r, surface));
            let Some(stats) = Stats::of(&run, &step.name) else {
                continue;
            };
            step.values = Some(stats.values);
            let map = maps.contains(&step.name.as_str());
            warnings.extend(
                judge(step.kind, &stats, map)
                    .into_iter()
                    .map(|(kind, message)| Warning {
                        node: step.name.clone(),
                        call: None,
                        line: step.line,
                        kind,
                        message,
                    }),
            );
            pictures.push((step.name.clone(), picture(&run, step, &stats, map)?));
        }
        if let Some(model) = &model {
            warnings.extend(crate::model::seams(model, &run, &maps));
        }
        if has_maps && let Ok(material) = export::Material::new(&run) {
            pictures.extend(
                material
                    .with_volume(volume)
                    .images()
                    .filter(|(name, _)| *name == "preview")
                    .map(|(name, image)| (name.into(), image)),
            );
        }
        // One picture does not repeat, and a dot in it is no mistake.
        let sprite = self.is_sprite();
        if sprite {
            warnings.retain(|w| w.kind != "sparse");
        }
        warnings.extend(match has_maps {
            true => self.seams(&maps),
            false if sprite => vec![],
            false => {
                let outputs = self.definition().outputs();
                self.seams(&outputs.iter().map(String::as_str).collect::<Vec<_>>())
            }
        });
        warnings.sort_by_key(|w| w.line);
        Ok(Steps {
            steps,
            warnings,
            pictures,
        })
    }
    /// Results whose edges do not meet when the tile repeats, with the step that breaks
    /// them. Renders a small copy; real edges on the border do not count. A picture bound
    /// from a file is not judged. Plain ramps count for the maps of a material only.
    /// The layout of a model does not repeat; places of it that do not find their high poly
    /// come instead.
    pub fn seams(&self, names: &[&str]) -> Vec<Warning> {
        let maps = self.maps();
        if let Some(model) = self.model() {
            let lost = model.matches().1.into_iter();
            return lost
                .map(|message| Warning {
                    node: "model".into(),
                    call: None,
                    line: None,
                    kind: "high_poly",
                    message,
                })
                .collect();
        }
        self.graph()
            .seams(names, names.iter().all(|name| maps.contains(name)))
    }
    /// Bindings that some declared output needs. `None` without declared outputs.
    fn used(&self) -> Option<HashSet<String>> {
        let outputs = self.definition().outputs();
        if outputs.is_empty() {
            return None;
        }
        let graph = self.graph();
        let mut used = HashSet::new();
        let mut open: Vec<&str> = outputs.iter().map(String::as_str).collect();
        while let Some(name) = open.pop() {
            if used.insert(name.to_string()) {
                // Reaching a port reaches the instance.
                if let Some((owner, _)) = name.split_once('.') {
                    used.insert(owner.into());
                }
                open.extend(graph.node(name).into_iter().flat_map(|n| n.inputs()));
            }
        }
        Some(used)
    }
}

/// Values outside 0..1 or in a narrow band of it are stretched to fit. The caption gives
/// the real range. Maps show as they are written.
fn picture(run: &Run, step: &Step, stats: &Stats, map: bool) -> Result<Image, Error> {
    let [low, _, high] = stats.values;
    match run.get(&step.name) {
        Some(field)
            if low < -0.002 || high > 1.002 || (!map && low < high && high - low < NARROW) =>
        {
            let span = (high - low).max(f32::MIN_POSITIVE);
            let level = |x: &f32| ((x - low) / span * 255.).round() as u8;
            Ok(Image {
                dimensions: field.dimensions(),
                format: Format::Gray8,
                bytes: field.pixels().iter().map(level).collect(),
            })
        }
        _ => export::display(run, &step.name),
    }
}

impl Steps {
    /// All pictures on one sheet with names and value ranges. An orange frame marks a
    /// step with a warning.
    pub fn sheet(&self) -> Option<Image> {
        const GAP: usize = 6;
        const TEXT: usize = 2 * label::CELL[1] + 2;
        const PLAIN: [u8; 3] = [225, 225, 225];
        const DIM: [u8; 3] = [150, 150, 150];
        const ALERT: [u8; 3] = [255, 150, 40];
        let [w, h] = self.pictures.first()?.1.dimensions.map(|n| n as usize);
        let count = self.pictures.len();
        // Near a 4:3 sheet, so that a viewer shrinks it as little as possible.
        let cell = [w.max(72) + GAP, h + TEXT + GAP];
        let columns = ((count * cell[1] * 4) as f64 / (cell[0] * 3) as f64)
            .sqrt()
            .round()
            .clamp(1., count as f64) as usize;
        let width = columns * cell[0] + GAP;
        let height = count.div_ceil(columns) * cell[1] + GAP;
        let mut rgb = [28, 28, 30].repeat(width * height);
        for (i, (name, image)) in self.pictures.iter().enumerate() {
            let x = GAP + i % columns * cell[0];
            let y = GAP + i / columns * cell[1];
            let alert = self
                .warnings
                .iter()
                .any(|w| w.node == *name && w.kind != "unused");
            if alert {
                for row in y - 3..y + h + 3 {
                    let start = 3 * (row * width + x - 3);
                    for texel in rgb[start..start + 3 * (w + 6)].as_chunks_mut::<3>().0 {
                        *texel = ALERT;
                    }
                }
            }
            for row in 0..h {
                let out = &mut rgb[3 * ((y + row) * width + x)..][..3 * w];
                match image.format {
                    Format::Rgb8 => out.copy_from_slice(&image.bytes[3 * row * w..][..3 * w]),
                    _ => {
                        let gray = &image.bytes[row * w..][..w];
                        for (texel, g) in out.as_chunks_mut::<3>().0.iter_mut().zip(gray) {
                            *texel = [*g; 3];
                        }
                    }
                }
            }
            let fit = |text: &str| {
                text.chars()
                    .take((cell[0] - 2) / label::CELL[0])
                    .collect::<String>()
            };
            let color = if alert { ALERT } else { PLAIN };
            label::draw(&mut rgb, width, [x, y + h + 4], &fit(name), color);
            if let Some(step) = self.steps.iter().find(|s| s.name == *name)
                && let Some([low, _, high]) = step.values
            {
                let range = if low == high {
                    format!("= {}", short(low))
                } else {
                    format!("{}..{}", short(low), short(high))
                };
                let at = [x, y + h + 4 + label::CELL[1]];
                label::draw(&mut rgb, width, at, &fit(&range), DIM);
            }
        }
        Some(Image {
            dimensions: [width as u32, height as u32],
            format: Format::Rgb8,
            bytes: rgb,
        })
    }
    /// One JSON object with a fixed field order.
    pub fn to_json(&self) -> String {
        let mut out = String::from("{\"steps\":");
        json::array(&mut out, &self.steps, |out, s| {
            out.push_str("{\"name\":");
            json::string(out, &s.name);
            out.push_str(&format!(",\"line\":{},\"type\":", number(s.line)));
            json::string(out, &format!("{:?}", s.kind).to_ascii_lowercase());
            match s.values {
                Some([low, mean, high]) => {
                    out.push_str(&format!(",\"low\":{low},\"mean\":{mean},\"high\":{high}"))
                }
                None => out.push_str(",\"low\":null,\"mean\":null,\"high\":null"),
            }
            if let Some(p) = &s.pieces {
                let [[w0, w, w1], [h0, h, h1]] = p.sizes;
                let unit = if p.millimeters { "mm" } else { "tile" };
                out.push_str(&format!(
                    ",\"pieces\":{{\"count\":{},\"unit\":\"{unit}\",\"width\":[{w0},{w},{w1}],\"height\":[{h0},{h},{h1}]}}",
                    p.count
                ));
            }
            let bits = s.depth.map(|d| d.bits() as usize);
            out.push_str(&format!(",\"bits\":{}}}", number(bits)));
        });
        out.push_str(",\"warnings\":");
        json::array(&mut out, &self.warnings, |out, w| {
            out.push_str(&w.to_json())
        });
        out.push('}');
        out
    }
}
impl fmt::Display for Steps {
    /// One line per step, then the warnings.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for s in &self.steps {
            write!(f, "{} {:?}", s.name, s.kind)?;
            if let Some(depth) = s.depth {
                write!(f, " {}-bit", depth.bits())?;
            }
            match s.values {
                Some([low, _, high]) if low == high => writeln!(f, " = {}", short(low))?,
                Some([low, mean, high]) => {
                    writeln!(f, " {}..{}, mean {}", short(low), short(high), short(mean))?
                }
                None => writeln!(f)?,
            }
            if let Some(p) = &s.pieces {
                let [[w0, w, w1], [h0, h, h1]] = p.sizes.map(|all| all.map(|x| short(x as f32)));
                let unit = if p.millimeters { "mm" } else { "of the tile" };
                let count = p.count;
                writeln!(
                    f,
                    "  {count} pieces, {w} x {h} {unit} in the middle, {w0} to {w1} wide, {h0} to {h1} high"
                )?;
            }
        }
        for warning in &self.warnings {
            writeln!(f, "warning: {warning}")?;
        }
        Ok(())
    }
}
