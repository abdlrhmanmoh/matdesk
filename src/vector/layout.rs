//! Words to outlines: lines, directions, joined letters and marks.
use super::{
    Drawing, FLAT, Piece,
    font::Font,
    shape::{Glyph, places},
    trace::Trace,
};
use std::{
    ops::Range,
    sync::{Arc, LazyLock},
};

/// Letters in one call.
const LONGEST: usize = 2000;

/// Names of the fonts inside the program.
pub(crate) const FONTS: &[&str] = &["bold", "stencil"];
pub(crate) fn built_in(name: &str) -> Option<Arc<Font>> {
    static BOLD: LazyLock<Arc<Font>> = LazyLock::new(|| {
        let data = include_bytes!("../../fonts/cairo-bold.ttf");
        Arc::new(Font::parse(data.to_vec()).expect("checked by a test"))
    });
    static STENCIL: LazyLock<Arc<Font>> = LazyLock::new(|| {
        let data = include_bytes!("../../fonts/saira-stencil.ttf");
        Arc::new(Font::parse(data.to_vec()).expect("checked by a test"))
    });
    match name {
        "bold" => Some(BOLD.clone()),
        "stencil" => Some(STENCIL.clone()),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Align {
    Center,
    Left,
    Right,
}

/// How Arabic letters connect: on both sides, only to the letter before, or not at all.
/// Marks do not count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Joins {
    Both,
    Before,
    Never,
    Skip,
}

fn joins(c: char) -> Joins {
    match u32::from(c) {
        0x64B..=0x65F
        | 0x670
        | 0x610..=0x61A
        | 0x6D6..=0x6DC
        | 0x6DF..=0x6E4
        | 0x6E7
        | 0x6E8
        | 0x6EA..=0x6ED => Joins::Skip,
        // Kashida and the zero-width joiner.
        0x640 | 0x200D => Joins::Both,
        // Alef in its forms, dal, thal, reh, zain, waw and what is built on them.
        0x622..=0x625
        | 0x627
        | 0x629
        | 0x62F..=0x632
        | 0x648
        | 0x671..=0x673
        | 0x675..=0x677
        | 0x688..=0x699
        | 0x6C0
        | 0x6C3..=0x6CB
        | 0x6CD
        | 0x6CF
        | 0x6D2
        | 0x6D3
        | 0x6D5
        | 0x6EE
        | 0x6EF => Joins::Before,
        0x620
        | 0x626
        | 0x628
        | 0x62A..=0x62E
        | 0x633..=0x63F
        | 0x641..=0x647
        | 0x649
        | 0x64A
        | 0x66E
        | 0x66F
        | 0x678..=0x687
        | 0x69A..=0x6BF
        | 0x6C1
        | 0x6C2
        | 0x6CC
        | 0x6CE
        | 0x6D0
        | 0x6D1
        | 0x6FA..=0x6FC
        | 0x6FF => Joins::Both,
        _ => Joins::Never,
    }
}
fn is_mark(c: char) -> bool {
    joins(c) == Joins::Skip || matches!(u32::from(c), 0x300..=0x36F)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Left,
    Right,
}
/// Direction of a character that has one of its own.
fn way(c: char) -> Option<Way> {
    match u32::from(c) {
        // Digits run left to right in every script.
        0x660..=0x669 | 0x6F0..=0x6F9 | 0x30..=0x39 => Some(Way::Right),
        0x590..=0x8FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF => Some(Way::Left),
        _ if c.is_alphabetic() => Some(Way::Right),
        _ => None,
    }
}

/// Stretches of one direction in the order they are drawn from left to right.
fn runs(line: &[char]) -> Vec<(Range<usize>, Way)> {
    let leading = |c: &char| way(*c).filter(|_| !c.is_numeric());
    let base = line.iter().find_map(leading).unwrap_or(Way::Right);
    let mut ways: Vec<Option<Way>> = line.iter().map(|&c| way(c)).collect();
    // Spaces and signs between two stretches of the same direction belong to them, and
    // otherwise to the line. Separators inside a number stay with it.
    let mut i = 0;
    while i < ways.len() {
        if ways[i].is_some() {
            i += 1;
            continue;
        }
        let end = (i..ways.len())
            .find(|&j| ways[j].is_some())
            .unwrap_or(ways.len());
        let before = i.checked_sub(1).and_then(|j| ways[j]);
        let after = ways.get(end).copied().flatten();
        let between = if before == after { before } else { None };
        ways[i..end].fill(Some(between.unwrap_or(base)));
        i = end;
    }
    let mut runs: Vec<(Range<usize>, Way)> = Vec::new();
    for (i, way) in ways.into_iter().enumerate() {
        let way = way.unwrap_or(base);
        match runs.last_mut() {
            Some((range, last)) if *last == way => range.end = i + 1,
            _ => runs.push((i..i + 1, way)),
        }
    }
    if base == Way::Left {
        runs.reverse();
    }
    runs
}

/// Joining form of every character, as an index into `shape::FORMS`.
fn forms(text: &[char]) -> Vec<Option<u8>> {
    let kinds: Vec<Joins> = text.iter().map(|&c| joins(c)).collect();
    let next = |mut around: Box<dyn Iterator<Item = usize>>| {
        around.find(|&j| kinds[j] != Joins::Skip).map(|j| kinds[j])
    };
    (0..text.len())
        .map(|i| {
            let before = next(Box::new((0..i).rev())) == Some(Joins::Both);
            let after = matches!(
                next(Box::new(i + 1..text.len())),
                Some(Joins::Both | Joins::Before)
            );
            Some(match kinds[i] {
                Joins::Both => match (before, after) {
                    (false, false) => 0,
                    (false, true) => 1,
                    (true, true) => 2,
                    (true, false) => 3,
                },
                Joins::Before => 3 * u8::from(before),
                Joins::Never | Joins::Skip => return None,
            })
        })
        .collect()
}

fn mirrored(c: char) -> char {
    const PAIRS: &str = "()[]{}<>«»";
    match PAIRS.chars().position(|p| p == c) {
        Some(i) => PAIRS.chars().nth(i ^ 1).expect("pairs"),
        None => c,
    }
}

/// What is drawn for a character; nothing for invisible helpers that only steer others.
fn drawn(c: char, leftward: bool) -> Option<char> {
    match u32::from(c) {
        0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2069 => None,
        0x9 | 0xA0 => Some(' '),
        _ if leftward => Some(mirrored(c)),
        _ => Some(c),
    }
}

/// Split a run where the font changes: 0 has the letters, or else 1 does. In the order
/// they are drawn from left to right.
fn stretches(
    line: &[char],
    run: Range<usize>,
    fonts: [&Font; 2],
    leftward: bool,
) -> Vec<(Range<usize>, usize)> {
    let mut out: Vec<(Range<usize>, usize)> = Vec::new();
    for i in run {
        let has = |k: usize| drawn(line[i], leftward).and_then(|c| fonts[k].glyph(c));
        let last = out.last().map(|(_, k)| *k);
        let which = match last {
            // Marks, spaces and helpers stay with the letter before them.
            Some(k)
                if is_mark(line[i]) || line[i] == ' ' || has(0).is_none() && has(1).is_none() =>
            {
                k
            }
            _ => usize::from(has(0).is_none() && has(1).is_some()),
        };
        match out.last_mut() {
            Some((range, k)) if *k == which => range.end = i + 1,
            _ => out.push((i..i + 1, which)),
        }
    }
    if leftward {
        out.reverse();
    }
    out
}

/// Draw words around the origin: capital letters 1 high, the block centered upright on it
/// and its middle, left or right edge at 0. `spacing` is in capital heights, `leading` in
/// line heights.
pub(crate) fn text(
    text: &str,
    font: &Font,
    align: Align,
    spacing: f64,
    leading: f64,
) -> Result<Drawing, String> {
    if text.trim().is_empty() {
        return Err("there are no words to draw".into());
    }
    if text.chars().count() > LONGEST {
        return Err(format!("at most {LONGEST} letters"));
    }
    // Letters that the font lacks come from the built-in one that has the most.
    let spare = built_in("bold").expect("in the list");
    let fonts = [font, spare.as_ref()];
    // Room for descenders and the marks of the line below.
    let step = 1.6 * leading;
    let lines: Vec<Vec<char>> = text
        .split('\n')
        .map(|l| l.trim().chars().collect())
        .collect();
    let mut notes = Vec::new();
    let (mut missing, mut borrowed) = (String::new(), String::new());
    let mut joined = true;
    let mut rows = Vec::new();
    for line in &lines {
        let mut x = 0.;
        let mut placed = Vec::new();
        for (range, way) in runs(line) {
            let leftward = way == Way::Left;
            let forms = forms(&line[range.clone()]);
            for (part, which) in stretches(line, range.clone(), fonts, leftward) {
                let font = fonts[which];
                let scale = 1. / font.capital;
                let mut glyphs = Vec::new();
                for i in part {
                    let c = drawn(line[i], leftward);
                    let Some(id) = c.and_then(|c| font.glyph(c)) else {
                        if let Some(c) = c.filter(|&c| !missing.contains(c)) {
                            missing.push(c);
                        }
                        continue;
                    };
                    if which > 0 && !borrowed.contains(line[i]) {
                        borrowed.push(line[i]);
                    }
                    glyphs.push(Glyph::new(id, i, forms[i - range.start], is_mark(line[i])));
                }
                // Doubling and hamza sit on the letter, vowels on top of them, whichever
                // was typed first.
                for marks in glyphs.chunk_by_mut(|a, b| a.mark && b.mark) {
                    marks.sort_by_key(|g| match line[g.letter] {
                        '\u{654}' | '\u{655}' => 0,
                        '\u{651}' => 1,
                        _ => 2,
                    });
                }
                let arabic = glyphs.iter().any(|g| g.form.is_some());
                joined &= font.substitute(&mut glyphs, arabic);
                for glyph in &mut glyphs {
                    glyph.advance = if glyph.mark {
                        0.
                    } else {
                        font.advance(glyph.id)
                    };
                }
                font.position(&mut glyphs, arabic, leftward);
                for glyph in &mut glyphs {
                    glyph.advance *= scale;
                    glyph.shift = glyph.shift.map(|x| x * scale);
                    // Letters that hold hands cannot move apart.
                    if !glyph.mark && !matches!(glyph.form, Some(1 | 2)) {
                        glyph.advance += spacing;
                    }
                }
                // Leftward stretches are placed from their right end.
                let width: f64 = glyphs.iter().map(|g| g.advance).sum();
                let mut at = if leftward { x + width } else { x };
                let mut pens = Vec::with_capacity(glyphs.len());
                for glyph in &glyphs {
                    if leftward {
                        at -= glyph.advance;
                    }
                    pens.push(at);
                    if !leftward {
                        at += glyph.advance;
                    }
                }
                for (glyph, place) in glyphs.iter().zip(places(&glyphs, &pens)) {
                    placed.push((place, *glyph, font));
                }
                x += width;
            }
        }
        // The gap after the last letter is not part of the line.
        rows.push((f64::max(x - spacing, 0.), placed));
    }
    let list = |letters: &str| {
        let letters: Vec<String> = letters.chars().map(String::from).collect();
        letters.join(" ")
    };
    if !missing.is_empty() {
        notes.push(format!(
            "the font has no letter for {}; left out",
            list(&missing)
        ));
    }
    if !borrowed.is_empty() {
        let letters = list(&borrowed);
        notes.push(format!(
            "the font has no {letters}; drawn with the font bold"
        ));
    }
    if !joined {
        notes.push("the font has no joined Arabic letters; use another one".into());
    }
    let widest = rows.iter().fold(0., |w: f64, (width, _)| w.max(*width));
    let tall = 1. + step * (rows.len() - 1) as f64;
    let mut pieces = Vec::new();
    for (row, (width, placed)) in rows.into_iter().enumerate() {
        let left = match align {
            Align::Center => -width / 2.,
            Align::Left => 0.,
            Align::Right => -width,
        };
        let base = 1. - tall / 2. + step * row as f64;
        let mut letters = placed;
        letters.sort_by_key(|(_, glyph, _)| glyph.letter);
        let mut last = None;
        for ([x, y], glyph, font) in letters {
            let scale = 1. / font.capital;
            let mut pen = Trace::new(FLAT);
            font.draw(glyph.id, &mut pen, &|[u, v]| {
                [left + x + u * scale, base - y - v * scale]
            });
            let outlines: Vec<Vec<[f32; 2]>> = pen
                .contours
                .into_iter()
                .map(|c| c.points.into_iter().map(|p| p.map(|x| x as f32)).collect())
                .collect();
            if outlines.is_empty() {
                continue;
            }
            // Marks share the piece, and so the id, of their letter.
            if glyph.mark && last == Some(row) {
                let piece: &mut Piece = pieces.last_mut().expect("a letter before");
                piece.outlines.extend(outlines);
                continue;
            }
            last = Some(row);
            pieces.push(Piece {
                outlines,
                even_odd: false,
                color: [1.; 3],
                opacity: 1.,
            });
        }
    }
    if pieces.is_empty() {
        return Err("the font has none of these letters".into());
    }
    Drawing::new(pieces, Vec::new(), widest, notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    #[test]
    fn letters_join_across_marks_but_not_after_a_stop() {
        // "باب": initial, final after a letter that holds on, isolated after alef.
        assert_eq!(forms(&chars("باب")), [Some(1), Some(3), Some(0)]);
        assert_eq!(forms(&chars("سلم")), [Some(1), Some(2), Some(3)]);
        assert_eq!(forms(&chars("بَب")), [Some(1), None, Some(3)]);
        assert_eq!(forms(&chars("a b")), [None, None, None]);
    }

    #[test]
    fn stretches_are_drawn_from_left_to_right() {
        let order = |s: &str| -> Vec<String> {
            let line = chars(s);
            runs(&line)
                .into_iter()
                .map(|(range, _)| line[range].iter().collect())
                .collect()
        };
        assert_eq!(order("AB 12"), ["AB 12"]);
        assert_eq!(order("رقم 12 قف"), [" قف", "12", "رقم "]);
        assert_eq!(order("AB قف (x)"), ["AB ", "قف", " (x)"]);
        assert_eq!(order("12.5"), ["12.5"]);
    }

    #[test]
    fn built_in_fonts_draw_their_letters() {
        for name in FONTS {
            let font = built_in(name).unwrap();
            for c in ' '..='~' {
                assert!(font.glyph(c).is_some(), "{name} {c}");
            }
        }
        let font = built_in("bold").unwrap();
        for c in "ءآأؤإئابةتثجحخدذرزسشصضطظعغفقكلمنهوىي٠١٢٣٤٥٦٧٨٩ًٌٍَُِّْ،؟".chars()
        {
            assert!(font.glyph(c).is_some(), "{c}");
        }
    }

    #[test]
    fn a_vowel_sits_on_the_doubling_sign_whichever_was_typed_first() {
        let font = built_in("bold").unwrap();
        let draw = |s: &str| text(s, &font, Align::Center, 0., 1.).unwrap();
        // Meem with doubling and fatha, both ways.
        let (one, two) = (draw("\u{645}\u{651}\u{64e}"), draw("\u{645}\u{64e}\u{651}"));
        assert_eq!(format!("{one:?}"), format!("{two:?}"));
    }

    #[test]
    fn kerned_letters_keep_touching() {
        // The font pulls yeh far under feh; pushed the other way, the word would break.
        let font = built_in("bold").unwrap();
        let drawing = text("في", &font, Align::Center, 0., 1.).unwrap();
        let across = |i: usize| drawing.pieces[i].outlines.iter().flatten().map(|p| p[0]);
        let feh = across(0).fold(f32::INFINITY, f32::min);
        let yeh = across(1).fold(f32::NEG_INFINITY, f32::max);
        assert!(yeh > feh + 0.1, "{yeh} {feh}");
    }
}
