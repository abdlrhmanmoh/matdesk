//! A model in words: what it is made of and what its UVs lack.
use super::{
    Model, Set, Sets, stamp,
    vector::{cross, length, sub},
};
use std::{collections::BTreeMap, fmt::Write as _};

fn percent(x: f64) -> String {
    match 100. * x {
        p if p <= 0. => "0%".into(),
        p if p < 1. => "under 1%".into(),
        p => format!("{p:.0}%"),
    }
}
/// Meters with as many digits as a person would say.
pub(super) fn meters(x: f32) -> String {
    match x.abs() {
        0. ..0.00995 => format!("{:.1} mm", 1000. * x),
        0.00995..0.995 => format!("{:.1} cm", 100. * x),
        _ => format!("{x:.2} m"),
    }
}

impl Model {
    /// Names of its material slots, in the order of the file.
    pub fn slots(&self) -> &[String] {
        &self.mesh.slots
    }
    /// Every slot that a set of maps covers.
    pub fn slots_of(&self, set: &Set) -> Vec<&str> {
        let faces = self.mesh.faces.iter().enumerate();
        let mut found = vec![false; self.mesh.slots.len()];
        for (f, face) in faces {
            if !found[face.slot as usize] && self.shows(set, f) {
                found[face.slot as usize] = true;
            }
        }
        let names = self.mesh.slots.iter().zip(found);
        names.filter(|(_, f)| *f).map(|(n, _)| n.as_str()).collect()
    }
    /// The slots and sets of maps of a model that a graph reads, and what its UVs lack.
    pub fn brief(&self) -> String {
        let sets = self.sets();
        let names: Vec<_> = sets.iter().map(|s| s.name.as_str()).collect();
        let mut out = format!(
            "Made for a model with the slots {}: {}.\n",
            self.mesh.slots.join(", "),
            match sets.len() {
                1 => "one set of maps".into(),
                n => format!("{n} sets of maps, {}", names.join(", ")),
            }
        );

        if let (Some(detail), _) = self.matches() {
            out += &format!("{detail}\n");
        }
        for problem in self.problems() {
            out += &format!("model: {problem}\n");
        }
        out
    }
    /// Facts and problems, a line each.
    pub fn report(&self) -> String {
        let (mesh, unwrap, uses) = (&self.mesh, &self.unwrap, self.uses());
        let mut out = String::new();
        let mut line = |text: String| {
            out += &text;
            out.push('\n');
        };
        let [x, y, z] = [0, 1, 2].map(|a| meters(mesh.bounds[1][a] - mesh.bounds[0][a]));
        line(format!(
            "{x} wide, {y} high, {z} deep. {} triangles.",
            mesh.faces.len()
        ));
        let mut area = vec![0.; mesh.slots.len()];
        let mut whole = 0.;
        for (f, face) in mesh.faces.iter().enumerate() {
            let [a, b, c] = mesh.corners(f);
            let part = 0.5 * f64::from(length(cross(sub(b, a), sub(c, a))));
            area[face.slot as usize] += part;
            whole += part;
        }
        let slots = mesh.slots.iter().zip(&area);
        let slots: Vec<_> = slots
            .map(|(name, a)| format!("{name} {}", percent(a / whole)))
            .collect();
        line(format!(
            "Material slots, with their share of the surface: {}.",
            slots.join(", ")
        ));
        let names: Vec<_> = mesh.objects.iter().map(|o| o.name.as_str()).collect();
        let more = names.len().saturating_sub(30);
        line(format!(
            "Objects: {}{}.",
            names[..names.len() - more].join(", "),
            if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            }
        ));
        if let Some(paint) = &mesh.paint {
            let mut shares: BTreeMap<u32, (f64, [f32; 3])> = BTreeMap::new();
            for face in &mesh.faces {
                for c in face.corners.map(|c| paint[c as usize]) {
                    shares.entry(stamp(c)).or_insert((0., c)).0 += 1.;
                }
            }
            let mut shares: Vec<_> = shares.into_values().collect();
            shares.sort_by(|a, b| b.0.total_cmp(&a.0));
            let count = 3. * mesh.faces.len() as f64;
            line(match shares.len() {
                0..=12 => {
                    let colors = shares.iter().map(|(n, c)| {
                        let byte = |x: f32| (255. * crate::linear_to_srgb(x)).round() as u8;
                        let [r, g, b] = c.map(byte);
                        format!("srgb({r},{g},{b}) {}", percent(n / count))
                    });
                    let colors: Vec<_> = colors.collect();
                    format!("Vertex colors, by corners: {}.", colors.join(", "))
                }
                n => format!("Vertex colors: {n} different ones, painted softly."),
            });
        }
        if mesh.uvs.len() > 1 {
            line(format!(
                "{} UV maps; this is number {}. model(..., uv=2) reads the second.",
                mesh.uvs.len(),
                self.map + 1
            ));
        }
        let islands: Vec<_> = unwrap.islands.iter().filter(|i| i.area > 0.).collect();
        let cells = f64::from(super::layout::GRID * super::layout::GRID);
        let layers = uses.tiles.len().max(1) as f64;
        line(format!(
            "The UV layout has {} pieces and uses {} of its space.",
            islands.len(),
            percent(uses.covered as f64 / cells / layers)
        ));
        let sets = self.sets();
        if sets.len() > 1 {
            let names: Vec<_> = sets.iter().map(|s| s.name.as_str()).collect();
            let why = match (uses.tiles.is_empty(), self.sets) {
                (false, _) => "Its UVs lie on several tiles",
                (_, Sets::Slots) => "sets=slots",
                _ => {
                    "Its slots lie over each other in the layout, so each has a texture of its own"
                }
            };
            line(format!(
                "{why}: {} sets of maps, {}. One graph makes them all.",
                sets.len(),
                names.join(", ")
            ));
        } else if mesh.slots.len() > 1 {
            line("All slots share one layout: one set of maps for the whole model.".into());
        }
        // Detail that the maps get, where most of the surface lies.
        let mut dense: Vec<(f32, f64)> = islands
            .iter()
            .map(|i| (2048. / i.meters(), i.area))
            .collect();
        dense.sort_by(|a, b| a.0.total_cmp(&b.0));
        let all: f64 = dense.iter().map(|d| d.1).sum();
        let at = |share: f64| {
            let mut sum = 0.;
            let found = dense.iter().find(|d| {
                sum += d.1;
                sum >= share * all
            });
            found.or(dense.last()).map_or(0., |d| d.0)
        };
        let (low, middle, high) = (at(0.05), at(0.5), at(0.95));
        let mut text =
            format!("Maps of 2048 pixels give {middle:.0} pixels per meter of the surface");
        if high > 1.3 * low {
            write!(text, ", {low:.0} to {high:.0} in different places").unwrap();
        }
        line(text + ".");
        for problem in self.problems() {
            line(problem);
        }
        out
    }
    /// What in the UVs will show on the maps.
    pub fn problems(&self) -> Vec<String> {
        let (mesh, uses) = (&self.mesh, self.uses());
        let mut found = Vec::new();
        if uses.bare > 1e-5 {
            // Objects without any UVs, and shares of slots whose UVs are one point or line.
            let map = &mesh.uvs[self.map as usize];
            let mut lacking: Vec<&str> = Vec::new();
            let mut flat: BTreeMap<(u32, u32), [f64; 2]> = BTreeMap::new();
            for (f, face) in mesh.faces.iter().enumerate() {
                let [a, b, c] = mesh.corners(f);
                let area = f64::from(length(cross(sub(b, a), sub(c, a))));
                if face.corners.iter().any(|c| map[*c as usize][0].is_nan()) {
                    let name = mesh.objects[face.object as usize].name.as_str();
                    if !lacking.contains(&name) {
                        lacking.push(name);
                    }
                    continue;
                }
                let share = flat.entry((face.object, face.slot)).or_default();
                share[0] += area;
                share[1] += if self.unwrap.slopes[f].is_none() {
                    area
                } else {
                    0.
                };
            }
            let short = |names: Vec<String>| match names.len() {
                0..=12 => names.join(", "),
                n => format!("{} and {} more", names[..12].join(", "), n - 12),
            };
            if !lacking.is_empty() {
                let names = lacking.iter().map(|n| n.to_string()).collect();
                found.push(format!(
                    "No UVs at all: {}. No map can color them; unwrap them in the 3D program.",
                    short(names)
                ));
            }
            let flat: Vec<_> = (flat.iter().filter(|(_, [all, bad])| *bad > 0.005 * all))
                .map(|((object, slot), [all, bad])| {
                    format!(
                        "{} of {} on {}",
                        percent(bad / all),
                        mesh.slots[*slot as usize],
                        mesh.objects[*object as usize].name
                    )
                })
                .collect();
            if !flat.is_empty() {
                found.push(format!(
                    "UVs collapsed to a point or a line: {}. No map can color those places; unwrap them again in the 3D program, after its modifiers are applied.",
                    short(flat)
                ));
            }
        }
        let twice: Vec<_> = (uses.slots.iter().zip(&mesh.slots))
            .filter(|([all, twice], _)| *twice as f64 > 0.01 * *all as f64 && *twice > 8)
            .map(|([all, twice], name)| {
                let over = 1. + *twice as f64 / *all as f64;
                match over < 1.95 {
                    true => format!("{name} at {}", percent(over - 1.)),
                    false => format!("{name} {over:.0} layers deep"),
                }
            })
            .collect();
        if !twice.is_empty() {
            found.push(format!(
                "UVs that lie over each other within a slot: {}. Those places get the same texture, which is meant for mirrored or repeated parts; dirt and shadow then come from one of them.",
                twice.join(", ")
            ));
        }
        if self.sets == Sets::One && uses.clash {
            found.push(
                "Slots lie over each other in the layout and sets=one makes them share a texture."
                    .into(),
            );
        }
        if uses.outside > 0.001 {
            found.push(format!(
                "UVs outside the 0 to 1 square: {} of the surface. The maps repeat there, so it shares its texture with what lies inside.",
                percent(uses.outside)
            ));
        }
        if uses.crowded > 0.1 {
            found.push(format!(
                "Pieces of the layout lie very close at {} of their borders: under 6 pixels at 1024. Larger maps, or more margin when packing, keep them from bleeding into each other.",
                percent(uses.crowded)
            ));
        }
        found.extend(mesh.notes.iter().map(|n| format!("Note: {n}.")));
        found
    }
}
