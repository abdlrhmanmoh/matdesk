//! How much maps change where the tile meets itself, next to how much they change inside.
//!
//! A joint that lies on the border changes as much there as the joints inside do, and a
//! nearly even map makes any ratio large. So a figure alone says little: whether something is
//! cut comes from the neighboring tile, see [`crate::seam`], and the figures only show it.
use crate::{Error, Run, Session, json, linear_to_srgb, steps::Warning};
use std::fmt;

/// One map across one pair of edges. Changes are means along a line, in steps of 8 bits.
#[derive(Debug, Clone)]
pub struct Seams {
    pub map: String,
    /// Left to right, or top to bottom.
    pub sideways: bool,
    /// From the last line of texels to the first one.
    pub border: f64,
    /// The same between neighboring lines inside: the mean of all and the largest.
    pub inside: f64,
    pub strongest: f64,
    /// Share of the lines inside that change less than the border does.
    pub rank: f64,
    /// Whether the tile next to this one goes on differently.
    pub cut: bool,
}
#[derive(Debug, Clone)]
pub struct SeamReport {
    pub size: u32,
    pub seams: Vec<Seams>,
    /// What cuts the tile, and how to mend it.
    pub warnings: Vec<Warning>,
}

/// A map as an 8-bit file shows it, without rounding, and its channels.
fn levels(run: &Run, name: &str) -> Option<(Vec<f32>, usize)> {
    if let Some(color) = run.color(name) {
        let flat = color.pixels().iter().flatten();
        return Some((flat.map(|&x| 255. * linear_to_srgb(x)).collect(), 3));
    }
    if let Some(normal) = run.normal(name) {
        let flat = normal.pixels().iter().flatten();
        return Some((flat.map(|x| 127.5 * (x + 1.)).collect(), 3));
    }
    let gray = run.get(name)?.pixels();
    Some((gray.iter().map(|x| 255. * x.clamp(0., 1.)).collect(), 1))
}

/// Mean change from line `i` to the next one, the last entry being the border.
fn changes(levels: &[f32], channels: usize, [w, h]: [usize; 2], sideways: bool) -> Vec<f64> {
    let (lines, along) = if sideways { (w, h) } else { (h, w) };
    let at = |line: usize, k: usize| {
        let texel = if sideways { k * w + line } else { line * w + k };
        &levels[texel * channels..][..channels]
    };
    (0..lines)
        .map(|line| {
            let next = (line + 1) % lines;
            let sum: f64 = (0..along)
                .flat_map(|k| at(line, k).iter().zip(at(next, k)))
                .map(|(a, b)| f64::from((a - b).abs()))
                .sum();
            sum / (along * channels) as f64
        })
        .collect()
}

impl Session {
    /// Measure every map of the material where the tile meets itself.
    pub fn seam_report(&mut self, size: u32) -> Result<SeamReport, Error> {
        let maps = self.maps();
        let warnings = self.seams(&maps);
        let cuts = self.graph().cuts(&maps)?;
        let run = self.evaluate_outputs(&maps, size, size)?;
        let mut seams = vec![];
        for (name, cuts) in maps.iter().zip(cuts) {
            let Some((levels, channels)) = levels(&run, name) else {
                continue;
            };
            for (axis, cut) in cuts.into_iter().enumerate() {
                let mut inside = changes(&levels, channels, [size as usize; 2], axis == 0);
                let border = inside.pop().expect("at least one line");
                let less = inside.iter().filter(|x| **x < border).count();
                let count = inside.len().max(1) as f64;
                seams.push(Seams {
                    map: (*name).into(),
                    sideways: axis == 0,
                    border,
                    inside: inside.iter().sum::<f64>() / count,
                    strongest: inside.iter().copied().fold(0., f64::max),
                    rank: less as f64 / count,
                    cut,
                });
            }
        }
        Ok(SeamReport {
            size,
            seams,
            warnings,
        })
    }
}

impl Seams {
    /// Under half a step of 8 bits nobody sees a line, however even the rest is.
    fn verdict(&self) -> &'static str {
        match self {
            Seams { cut: true, .. } => "cut",
            s if s.border < 0.5 => "meets, no visible change",
            s if s.border <= s.strongest => "meets, lines inside change more",
            _ => "meets, an edge of the pattern lies here",
        }
    }
}
impl SeamReport {
    pub fn to_json(&self) -> String {
        let mut out = format!("{{\"size\":{},\"seams\":", self.size);
        json::array(&mut out, &self.seams, |out, s| {
            out.push_str("\n{\"map\":");
            json::string(out, &s.map);
            let edges = if s.sideways {
                "left_right"
            } else {
                "top_bottom"
            };
            out.push_str(&format!(
                ",\"edges\":\"{edges}\",\"cut\":{},\"border\":{:.4},\"inside\":{:.4},\"strongest_inside\":{:.4},\"rank\":{:.4}}}",
                s.cut, s.border, s.inside, s.strongest, s.rank
            ));
        });
        out.push_str(",\"warnings\":");
        json::array(&mut out, &self.warnings, |out, w| {
            out.push_str(&w.to_json())
        });
        out.push('}');
        out
    }
}
impl fmt::Display for SeamReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "Mean change from one line of texels to the next at {0}x{0}, in steps of 8 bits.",
            self.size
        )?;
        writeln!(
            f,
            "{:<20} {:<12} {:>7} {:>7} {:>9}",
            "map", "edges", "border", "inside", "strongest"
        )?;
        for s in &self.seams {
            let edges = if s.sideways {
                "left-right"
            } else {
                "top-bottom"
            };
            writeln!(
                f,
                "{:<20} {edges:<12} {:>7.2} {:>7.2} {:>9.2}  {}",
                s.map,
                s.border,
                s.inside,
                s.strongest,
                s.verdict()
            )?;
        }
        for warning in &self.warnings {
            writeln!(f, "warning: {warning}")?;
        }
        Ok(())
    }
}
