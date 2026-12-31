//! Figures beside a picture. They inform; nothing is refused for them.
use super::{Picture, color};
use crate::Result;
use matdesk::{
    Field, Measure, Repetition, Run,
    export::{self, Image},
};

/// The darkest and the brightest hundredth among scans of 25 real surfaces, as sRGB gray.
const REAL: [f64; 2] = [26., 227.];
const ROWS: usize = 512;

fn measure(image: &Image, rows: usize) -> Measure {
    Measure::new(image.dimensions.map(|n| n as usize), &image.bytes, rows)
}

/// A gray step: its mean, middle range and what a mask covers.
fn gray(field: &Field) -> String {
    let mut values: Vec<f32> = field.pixels().iter().copied().collect();
    values.sort_unstable_by(f32::total_cmp);
    let at = |share: f64| values[(share * (values.len() - 1) as f64) as usize];
    let mean = values.iter().map(|v| f64::from(*v)).sum::<f64>() / values.len() as f64;
    format!("mean {mean:.2}, {:.2} to {:.2}", at(0.01), at(0.99))
}

pub(super) fn of_step(run: &Run, step: &str, image: &Image) -> String {
    match run.get(step) {
        Some(field) => {
            let above = field.pixels().iter().filter(|v| **v >= 0.5).count();
            let share = 100. * above as f64 / field.pixels().iter().len() as f64;
            let contrast = measure(image, ROWS).contrast;
            format!(
                "{share:.0}% of the tile is above 0.5. As a picture its contrast is fine {:.1}, middle {:.1}, coarse {:.1}",
                contrast[0], contrast[1], contrast[2]
            )
        }
        None => match run.color(step) {
            Some(_) => measure(image, ROWS).to_string(),
            None => String::new(),
        },
    }
}

/// How much of a sprite is there, and whether its border cuts it off.
pub(super) fn of_sprite(sprite: &export::Sprite) -> String {
    let ([solid, empty], borders) = sprite.cover();
    let mut text = format!(
        "{:.0}% of it is solid, {:.0}% see-through and {:.0}% empty.",
        100. * solid,
        100. * (1. - solid - empty),
        100. * empty
    );
    if !borders.is_empty() {
        text += &format!(
            " It reaches the border at the {}; what goes on there is cut off.",
            borders.join(", ")
        );
    }
    text
}

/// base_color, roughness and metallic of a material. `tile` when it repeats.
pub(super) fn of_material(run: &Run, tile: bool) -> Result<String> {
    let image = color(export::display(run, "base_color")?);
    let mut text = format!("base_color {}.", measure(&image, ROWS));
    // Metals may be brighter than any other surface.
    let metal: Vec<bool> = match run.get("metallic") {
        Some(field) => field.pixels().iter().map(|v| *v > 0.5).collect(),
        None => vec![],
    };
    let plain = |i: usize| !metal.get(i).copied().unwrap_or(false);
    let (mut count, mut dark, mut bright) = (0, 0, 0);
    for (i, texel) in image.bytes.as_chunks::<3>().0.iter().enumerate() {
        if plain(i) {
            let [r, g, b] = texel.map(f64::from);
            let gray = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            count += 1;
            dark += usize::from(gray < REAL[0]);
            bright += usize::from(gray > REAL[1]);
        }
    }
    let share = |n: usize| 100. * n as f64 / count.max(1) as f64;
    for (n, word, end) in [(dark, "darker", REAL[0]), (bright, "brighter", REAL[1])] {
        if share(n) >= 1. {
            text += &format!(
                " {:.0}% of it is {word} than gray {end:.0}, where the scans of real surfaces end.",
                share(n)
            );
        }
    }
    for map in ["roughness", "metallic"] {
        if let Some(field) = run.get(map) {
            text += &match field.pixels().uniform() {
                Some(value) => format!(" {map} {value:.2} everywhere."),
                None => format!(" {map} {}.", gray(field)),
            };
        }
    }
    if tile {
        text += &repetition(&image);
    }
    Ok(text)
}

/// How far the broadest shapes will show when the tile repeats, from comparing repeated
/// pictures of the ready materials.
fn repetition(image: &Image) -> String {
    let found = Repetition::new(image.dimensions.map(|n| n as usize), &image.bytes);
    let word = match found.broad {
        x if x < 3. => "seldom seen",
        x if x < 5. => "seen on a large surface",
        _ => "easily seen",
    };
    let mut text = format!(" Repetition {:.1}, {word}", found.broad);
    if found.broad >= 3. {
        let [x, y] = found.at;
        text += &format!(
            "; the broadest shapes are strongest around [{x:.2},{y:.2}]. A planned pattern counts too"
        );
    }
    text + "."
}

/// The same figures of a picture and its reference, and what differs most.
pub(super) fn against(name: &str, image: &Image, reference: &Picture) -> String {
    let rows = ROWS.min(image.dimensions[1] as usize).min(reference.h);
    let yours = measure(image, rows);
    let other = Measure::new([reference.w, reference.h], &reference.rgb, rows);
    let differences = yours.differences(&other);
    let verdict = match differences.is_empty() {
        true => "No figure differs by much.".to_owned(),
        false => format!("Yours is {}.", differences.join("; ")),
    };
    format!(
        "{name}: {yours}.\nreference: {other}.\n{verdict} Lightness and contrast count from 0 to 100, and the light in a photo is part of its figures.\n"
    )
}

/// Figures of a picture and its main colors, ready for a graph.
pub(super) fn of_photo(image: &Image, count: usize) -> String {
    let [w, h] = image.dimensions;
    format!(
        "{w}x{h}, {}.\n{}",
        measure(image, ROWS),
        crate::colors(&image.bytes, count)
    )
}
