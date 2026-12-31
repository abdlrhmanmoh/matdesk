//! Up to nine versions of one picture, over the values of one or two parameters.
use super::{CHECK_SIZE, json::Value, resize, setting, shot::Shot, small_enough};
use crate::Result;
use matdesk::{Session, export::Image, sheet};

const MOST: usize = 9;

/// Each parameter with its values, as text for the caption and as the graph reads them.
pub(super) struct Variants(Vec<(String, Vec<[String; 2]>)>);

impl Variants {
    pub fn parse(value: &Value) -> Result<Self> {
        let expected = "variants is an object of one or two parameters with a list of values each, such as {\"seed\":[1,2,3]}";
        let Value::Object(members) = value else {
            return Err(expected.into());
        };
        let mut axes = vec![];
        for (name, values) in members {
            let Value::Array(values) = values else {
                return Err(expected.into());
            };
            let read = |value: &Value| -> Result<[String; 2]> {
                let shown = match value {
                    Value::Number(text) | Value::String(text) => text.clone(),
                    _ => String::new(),
                };
                Ok([shown, setting("variants", name, value)?])
            };
            axes.push((
                name.clone(),
                values.iter().map(read).collect::<Result<Vec<_>>>()?,
            ));
        }
        let count: usize = axes.iter().map(|(_, values)| values.len()).product();
        if axes.is_empty() || axes.len() > 2 || count == 0 {
            return Err(expected.into());
        }
        if count > MOST {
            return Err(format!("{count} variants; a picture holds up to {MOST}").into());
        }
        Ok(Self(axes))
    }

    /// The first model of a list of them, for a graph that needs one to be read at all.
    pub fn first_model(&self) -> Option<(String, String)> {
        let mut axes = self.0.iter();
        axes.find_map(|(name, values)| {
            let [shown, value] = values.first()?;
            matdesk::chooses_model(shown).then(|| (name.clone(), value.clone()))
        })
    }
    /// The settings of every variant with its caption, row by row.
    fn all(&self) -> Vec<(String, Vec<(String, String)>)> {
        let mut all = vec![(String::new(), vec![])];
        // The first parameter runs across, so it changes fastest.
        for (name, values) in self.0.iter().rev() {
            let before = std::mem::take(&mut all);
            for (caption, set) in before {
                for [shown, value] in values {
                    let caption = match caption.as_str() {
                        "" => format!("{name}={shown}"),
                        rest => format!("{name}={shown} {rest}"),
                    };
                    let mut set: Vec<(String, String)> = set.clone();
                    set.push((name.clone(), value.clone()));
                    all.push((caption, set));
                }
            }
        }
        all
    }
    fn columns(&self) -> usize {
        match self.0.as_slice() {
            [_, (_, rows)] if rows.len() == 1 => self.0[0].1.len().min(3),
            [(_, across), _] => across.len(),
            _ => match self.0[0].1.len() {
                4 => 2,
                n => n.min(3),
            },
        }
    }

    /// All of them on one sheet, `size` pixels on its longer side or a little more.
    pub fn sheet(
        &self,
        session: &mut Session,
        mut shot: Shot,
        size: u32,
    ) -> Result<(Image, String)> {
        let all = self.all();
        let columns = self.columns();
        let across = columns.max(all.len().div_ceil(columns)) as u32;
        let cell = (size / across).max(96);
        // What one picture may cost is shared by all.
        shot.affordable = (f64::from(shot.affordable) / (all.len() as f64).sqrt()) as u32;
        let fine = ((f64::from(cell) * shot.zoom).round() as u32)
            .min(4096)
            .min(shot.affordable.max(cell));
        // Steps that no variant changes are computed once.
        session.set_cache_budget(512 << 20);
        let (mut pictures, mut notes) = (vec![], String::new());
        let mut warnings: Vec<(String, Vec<String>)> = vec![];
        for (caption, set) in &all {
            session
                .set_parameters(set)
                .map_err(|e| format!("{caption}: {e}"))?;
            let steps = session.steps(CHECK_SIZE, CHECK_SIZE)?;
            let taken = shot
                .take(session, &steps, cell, fine)
                .map_err(|e| format!("{caption}: {e}"))?;
            if shot.step.is_some() {
                notes += &format!("{caption}: {}. {}\n", taken.text, taken.figures);
            } else {
                if notes.is_empty() {
                    notes = taken.text + "\n";
                }
                notes += &format!("{caption}: {}\n", taken.figures);
            }
            for warning in &steps.warnings {
                let text = warning.to_string();
                match warnings.iter_mut().find(|(w, _)| *w == text) {
                    Some((_, at)) => at.push(caption.clone()),
                    None => warnings.push((text, vec![caption.clone()])),
                }
            }
            pictures.push((caption.clone(), taken.image));
        }
        for (warning, at) in warnings {
            notes += &match at.len() == all.len() {
                true => format!("warning: {warning}\n"),
                false => format!("warning with {}: {warning}\n", at.join("; ")),
            };
        }
        let mut whole = sheet(&pictures, columns);
        let full = whole.dimensions[0];
        let (_, sent) = small_enough(&whole)?;
        if sent[0] < full {
            // Smaller pictures keep the captions sharp.
            let share = 0.97 * f64::from(sent[0]) / f64::from(full);
            for (_, image) in &mut pictures {
                let from = image.dimensions.map(|n| n as usize);
                let to = from.map(|n| ((n as f64 * share) as usize).max(1));
                image.bytes = resize(from, &image.bytes, to);
                image.dimensions = to.map(|n| n as u32);
            }
            whole = sheet(&pictures, columns);
        }
        Ok((whole, notes))
    }
}
