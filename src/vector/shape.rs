//! Turns letters into the glyphs of a font and places them, by the rules in its own tables:
//! joined forms, ligatures, dots and vowels on their letters, letters that change beside
//! others, and kerning.
use std::cell::Cell;

use super::font::{Bytes, Font, search};

/// One glyph of a line, in reading order until the line is laid out.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Glyph {
    pub id: u16,
    /// Of the first letter it stands for.
    pub letter: usize,
    /// Joining form as an index into `FORMS`.
    pub form: Option<u8>,
    pub mark: bool,
    pub advance: f64,
    /// From the pen, or from the glyph it hangs on.
    pub shift: [f64; 2],
    pub hangs: Option<Hold>,
    /// The ligature it is or sits on, 0 for none, with its letters and the one it belongs to.
    ligature: u32,
    letters: u16,
    part: u16,
    /// Came out of one glyph together with others.
    split: bool,
}
impl Glyph {
    pub fn new(id: u16, letter: usize, form: Option<u8>, mark: bool) -> Self {
        Self {
            id,
            letter,
            form,
            mark,
            ..Self::default()
        }
    }
}
/// What a glyph is placed by, as an index into the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hold {
    /// A dot or vowel on its letter.
    Mark(usize),
    /// A letter that continues the stroke of its neighbor, at the same height.
    Stroke(usize),
}

/// How a letter joins its neighbors.
pub(crate) const FORMS: [&[u8; 4]; 4] = [b"isol", b"init", b"medi", b"fina"];
/// In the order in which fonts expect them.
const FORM_ORDER: [u8; 4] = [0, 3, 2, 1];
/// Rules may call rules, and a damaged font could do so without end.
const DEEPEST: u8 = 6;
const MOST_STEPS: u32 = 400_000;
const MOST_GLYPHS: usize = 16_384;

const BASE: u16 = 1;
const LIGATURE: u16 = 2;
const MARK: u16 = 3;

/// The rules of one table, `GSUB` or `GPOS`.
struct Rules<'a> {
    table: Bytes<'a>,
    places: bool,
    leftward: bool,
    kinds: Option<Bytes<'a>>,
    mark_kinds: Option<Bytes<'a>>,
    mark_sets: Option<Bytes<'a>>,
    steps: Cell<u32>,
    ligatures: Cell<u32>,
}
struct Lookup<'a> {
    kind: u16,
    flags: u16,
    /// The only marks that count, if stated.
    marks: Option<Bytes<'a>>,
    parts: Vec<Bytes<'a>>,
}
/// Glyphs that a rule matched, and what to do at which of them.
type Match = (Vec<usize>, Vec<(u16, u16)>);

impl Font {
    /// Join, compose and replace glyphs in place. False if the text has letters that join
    /// and the font has no forms for them.
    pub fn substitute(&self, glyphs: &mut Vec<Glyph>, arabic: bool) -> bool {
        let Some(rules) = self.rules(b"GSUB", arabic) else {
            return !arabic;
        };
        let mut stages: Vec<(Vec<u16>, Option<u8>)> = Vec::new();
        let mut joins = !arabic;
        let mut add = |names: &[&[u8; 4]], form: Option<u8>| {
            let found = rules.features(arabic, names);
            joins |= form.is_some() && !found.is_empty();
            stages.push((found, form));
        };
        if arabic {
            add(&[b"ccmp", b"locl"], None);
            for form in FORM_ORDER {
                add(&[FORMS[usize::from(form)]], Some(form));
            }
            add(&[b"rlig"], None);
            add(&[b"calt"], None);
            add(&[b"liga", b"clig", b"rclt", b"mset"], None);
        } else {
            let all: [&[u8; 4]; 7] = [
                b"ccmp", b"locl", b"rlig", b"calt", b"liga", b"clig", b"rclt",
            ];
            add(&all, None);
        }
        for (lookups, form) in stages {
            for lookup in lookups {
                rules.run(lookup, glyphs, form);
            }
        }
        if rules.kinds.is_some() {
            for glyph in glyphs {
                glyph.mark = rules.kind(glyph) == MARK;
            }
        }
        joins
    }

    /// Kerning, and marks on their letters. Glyphs are in reading order.
    pub fn position(&self, glyphs: &mut Vec<Glyph>, arabic: bool, leftward: bool) {
        let rules = self.rules(b"GPOS", arabic);
        let kern = |r: &Rules| !r.features(arabic, &[b"kern"]).is_empty();
        if !rules.as_ref().is_some_and(kern) {
            self.old_kerning(glyphs);
        }
        let Some(mut rules) = rules else { return };
        rules.leftward = leftward;
        for lookup in rules.features(arabic, &[b"kern", b"dist", b"curs", b"mark", b"mkmk"]) {
            rules.run(lookup, glyphs, None);
        }
        // Dots and vowels take no room of their own.
        for glyph in glyphs.iter_mut().filter(|g| g.mark) {
            glyph.advance = 0.;
        }
    }

    fn rules(&self, name: &[u8; 4], arabic: bool) -> Option<Rules<'_>> {
        let marks = self.table(b"GDEF");
        let sets = marks.filter(|t| t.u32(0) >= Some(0x1_0002));
        Some(Rules {
            table: self.table(name)?,
            places: name == b"GPOS",
            leftward: arabic,
            kinds: marks.and_then(|t| t.follow(4)),
            mark_kinds: marks.and_then(|t| t.follow(10)),
            mark_sets: sets.and_then(|t| t.follow(12)),
            steps: Cell::new(0),
            ligatures: Cell::new(0),
        })
    }

    fn old_kerning(&self, glyphs: &mut [Glyph]) {
        let Some(table) = self.table(b"kern").filter(|t| t.u16(0) == Some(0)) else {
            return;
        };
        let find = |a: u16, b: u16| {
            // One horizontal subtable of format 0 is all that fonts use.
            let sub = table.from(4)?;
            if sub.u16(4)? != 1 {
                return None;
            }
            let want = u32::from(a) << 16 | u32::from(b);
            let at = |i: usize| 14 + 6 * i;
            let i = search(sub.u16(6)?.into(), |i| Some(sub.u32(at(i))?.cmp(&want)))?;
            sub.i16(at(i) + 4)
        };
        for i in 1..glyphs.len() {
            let by = find(glyphs[i - 1].id, glyphs[i].id).unwrap_or(0);
            glyphs[i - 1].advance += f64::from(by);
        }
    }
}

impl<'a> Rules<'a> {
    /// Lookups of some features for the script of the text, in the order they apply.
    fn features(&self, arabic: bool, features: &[&[u8; 4]]) -> Vec<u16> {
        let read = || {
            let scripts = self.table.follow(4)?;
            let tag = |list: Bytes, i: usize| -> Option<[u8; 4]> {
                list.0.get(2 + 6 * i..6 + 6 * i)?.try_into().ok()
            };
            let find = |name: &[u8; 4]| {
                (0..usize::from(scripts.u16(0)?))
                    .find(|&i| tag(scripts, i).as_ref() == Some(name))
                    .and_then(|i| scripts.follow(6 + 6 * i))
            };
            let wanted = if arabic { b"arab" } else { b"latn" };
            let script = find(wanted).or_else(|| find(b"DFLT"))?;
            let language = script.follow(0)?;
            let list = self.table.follow(6)?;
            let mut out = Vec::new();
            for i in 0..usize::from(language.u16(4)?) {
                let i = usize::from(language.u16(6 + 2 * i)?);
                if !tag(list, i).is_some_and(|name| features.contains(&&name)) {
                    continue;
                }
                let feature = list.follow(6 + 6 * i)?;
                for j in 0..usize::from(feature.u16(2)?) {
                    out.push(feature.u16(4 + 2 * j)?);
                }
            }
            Some(out)
        };
        let mut found = read().unwrap_or_default();
        found.sort_unstable();
        found.dedup();
        found
    }

    fn lookup(&self, index: u16) -> Option<Lookup<'a>> {
        let lookup = self.table.follow(8)?.follow(2 + 2 * usize::from(index))?;
        let (mut kind, flags) = (lookup.u16(0)?, lookup.u16(2)?);
        let count = usize::from(lookup.u16(4)?);
        let extension = if self.places { 9 } else { 7 };
        let mut parts = Vec::new();
        for i in 0..count {
            let mut part = lookup.follow(6 + 2 * i)?;
            if lookup.u16(0)? == extension {
                kind = part.u16(2)?;
                part = part.from(part.u32(4)? as usize)?;
            }
            parts.push(part);
        }
        let marks = (flags & 16 != 0).then(|| {
            let set = usize::from(lookup.u16(6 + 2 * count)?);
            let sets = self.mark_sets?;
            sets.from(sets.u32(4 + 4 * set)? as usize)
        });
        Some(Lookup {
            kind,
            flags,
            marks: marks.flatten(),
            parts,
        })
    }

    fn kind(&self, glyph: &Glyph) -> u16 {
        match self.kinds {
            Some(kinds) => kinds.class(glyph.id),
            None if glyph.mark => MARK,
            None => BASE,
        }
    }
    /// Whether a lookup looks past this glyph as if it were not there.
    fn skips(&self, lookup: &Lookup, glyph: &Glyph) -> bool {
        let flags = lookup.flags;
        match self.kind(glyph) {
            BASE => flags & 2 != 0,
            LIGATURE => flags & 4 != 0,
            MARK if flags & 8 != 0 => true,
            MARK if flags & 16 != 0 => lookup
                .marks
                .is_none_or(|marks| marks.covers(glyph.id).is_none()),
            MARK if flags >> 8 != 0 => {
                self.mark_kinds.map_or(0, |kinds| kinds.class(glyph.id)) != flags >> 8
            }
            _ => false,
        }
    }
    fn next(&self, lookup: &Lookup, glyphs: &[Glyph], after: usize) -> Option<usize> {
        (after + 1..glyphs.len()).find(|&i| !self.skips(lookup, &glyphs[i]))
    }
    fn before(&self, lookup: &Lookup, glyphs: &[Glyph], i: usize) -> Option<usize> {
        (0..i).rev().find(|&i| !self.skips(lookup, &glyphs[i]))
    }

    /// Apply a lookup along the line, to all letters or to those of one joining form.
    fn run(&self, index: u16, glyphs: &mut Vec<Glyph>, form: Option<u8>) {
        let Some(lookup) = self.lookup(index) else {
            return;
        };
        let wanted = |glyph: &Glyph| form.is_none() || glyph.form == form;
        if !self.places && lookup.kind == 8 {
            // The one kind that works from the end, so that a letter sees what follows it.
            for i in (0..glyphs.len()).rev() {
                if wanted(&glyphs[i]) {
                    self.apply(&lookup, glyphs, i, 0);
                }
            }
            return;
        }
        let mut i = 0;
        while i < glyphs.len() {
            let next = wanted(&glyphs[i])
                .then(|| self.apply(&lookup, glyphs, i, 0))
                .flatten();
            i = next.unwrap_or(i + 1);
        }
    }

    /// Apply a lookup at one glyph; the first part that fits decides. Gives where to go on.
    fn apply(
        &self,
        lookup: &Lookup,
        glyphs: &mut Vec<Glyph>,
        i: usize,
        depth: u8,
    ) -> Option<usize> {
        self.steps.set(self.steps.get() + 1);
        if depth > DEEPEST || self.steps.get() > MOST_STEPS || glyphs.len() > MOST_GLYPHS {
            return None;
        }
        if self.skips(lookup, glyphs.get(i)?) {
            return None;
        }
        lookup
            .parts
            .iter()
            .find_map(|&part| match (self.places, lookup.kind) {
                (false, 1) => single(part, &mut glyphs[i]).map(|()| i + 1),
                (false, 2) => split(part, glyphs, i),
                (false, 4) => self.ligate(lookup, part, glyphs, i),
                (false, 8) => self.from_the_end(lookup, part, glyphs, i),
                (true, 1) => {
                    let index = part.follow(2)?.covers(glyphs[i].id)?;
                    let format = part.u16(4)?;
                    let at = match part.u16(0)? {
                        1 => 6,
                        _ => 8 + 2 * index * format.count_ones() as usize,
                    };
                    shift(part, at, format, &mut glyphs[i])?;
                    Some(i + 1)
                }
                (true, 2) => {
                    let second = self.next(lookup, glyphs, i)?;
                    pair(part, glyphs, i, second)
                }
                (true, 3) => self.connect(lookup, part, glyphs, i),
                (true, 4..=6) => self.hang(lookup, part, glyphs, i),
                (false, 5 | 6) | (true, 7 | 8) => {
                    let chained = lookup.kind == if self.places { 8 } else { 6 };
                    let (at, records) = self.find(lookup, part, glyphs, i, chained)?;
                    Some(self.follow(at, &records, glyphs, depth))
                }
                _ => None,
            })
    }

    /// Whether a contextual rule fits at `i`.
    fn find(
        &self,
        lookup: &Lookup,
        part: Bytes,
        glyphs: &[Glyph],
        i: usize,
        chained: bool,
    ) -> Option<Match> {
        let id = glyphs[i].id;
        let format = part.u16(0)?;
        if format == 3 {
            let test = |_: usize, want: u16, id: u16| {
                part.from(want.into())
                    .is_some_and(|c| c.covers(id).is_some())
            };
            return self.fits(lookup, part.from(2)?, glyphs, i, chained, true, &test);
        }
        let index = part.follow(2)?.covers(id)?;
        // Classes of the glyphs before, at and after the place.
        let classes = match (format, chained) {
            (2, true) => [part.follow(4), part.follow(6), part.follow(8)],
            (2, false) => [None, part.follow(4), None],
            _ => [None; 3],
        };
        let (index, sets) = match (format, chained) {
            (2, true) => (classes[1]?.class(id).into(), 10),
            (2, false) => (classes[1]?.class(id).into(), 6),
            _ => (index, 4),
        };
        if index >= usize::from(part.u16(sets)?) {
            return None;
        }
        let set = part.follow(sets + 2 + 2 * index)?;
        let test = |side: usize, want: u16, id: u16| match format {
            1 => want == id,
            _ => classes[side].map_or(0, |c| c.class(id)) == want,
        };
        (0..usize::from(set.u16(0)?)).find_map(|j| {
            let rule = set.follow(2 + 2 * j)?;
            self.fits(lookup, rule, glyphs, i, chained, false, &test)
        })
    }
    /// One rule: the glyphs before, from and after `i`, then what to do. `whole` rules also
    /// state the glyph at `i`.
    #[allow(clippy::too_many_arguments)]
    fn fits(
        &self,
        lookup: &Lookup,
        rule: Bytes,
        glyphs: &[Glyph],
        i: usize,
        chained: bool,
        whole: bool,
        test: &dyn Fn(usize, u16, u16) -> bool,
    ) -> Option<Match> {
        let mut at = 0;
        let mut read = || {
            at += 2;
            rule.u16(at - 2)
        };
        if chained {
            let mut from = i;
            for _ in 0..read()? {
                from = self.before(lookup, glyphs, from)?;
                if !test(0, read()?, glyphs[from].id) {
                    return None;
                }
            }
        }
        let count = read()?;
        let mut records = if chained { 0 } else { read()? };
        if whole && !test(1, read()?, glyphs[i].id) {
            return None;
        }
        let mut found = vec![i];
        let mut from = i;
        for _ in 1..count {
            from = self.next(lookup, glyphs, from)?;
            if !test(1, read()?, glyphs[from].id) {
                return None;
            }
            found.push(from);
        }
        if chained {
            for _ in 0..read()? {
                from = self.next(lookup, glyphs, from)?;
                if !test(2, read()?, glyphs[from].id) {
                    return None;
                }
            }
            records = read()?;
        }
        let records = (0..records)
            .map(|_| Some((read()?, read()?)))
            .collect::<Option<_>>()?;
        Some((found, records))
    }
    /// Do what a contextual rule says at the glyphs it matched, and keep track of them while
    /// the line grows and shrinks.
    fn follow(
        &self,
        mut at: Vec<usize>,
        records: &[(u16, u16)],
        glyphs: &mut Vec<Glyph>,
        depth: u8,
    ) -> usize {
        let first = at[0];
        let mut end = at[at.len() - 1] + 1;
        for &(which, index) in records {
            let which = usize::from(which);
            let Some(&place) = at.get(which) else {
                continue;
            };
            let Some(lookup) = self.lookup(index) else {
                continue;
            };
            let before = glyphs.len();
            if self.apply(&lookup, glyphs, place, depth + 1).is_none() {
                continue;
            }
            if glyphs.len() >= before {
                let more = glyphs.len() - before;
                end += more;
                at[which + 1..].iter_mut().for_each(|p| *p += more);
                for j in 0..more {
                    at.insert(which + 1 + j, place + 1 + j);
                }
            } else {
                let less = before - glyphs.len();
                end = end.saturating_sub(less).max(place);
                let gone = less.min(at.len() - which - 1);
                at.drain(which + 1..which + 1 + gone);
                for p in &mut at[which + 1..] {
                    *p = p.saturating_sub(less);
                }
            }
        }
        end.max(first + 1)
    }

    /// Several letters become one glyph; marks between them stay and remember their letter.
    fn ligate(
        &self,
        lookup: &Lookup,
        part: Bytes,
        glyphs: &mut Vec<Glyph>,
        i: usize,
    ) -> Option<usize> {
        let index = part.follow(2)?.covers(glyphs[i].id)?;
        let set = part.follow(6 + 2 * index)?;
        let first = glyphs[i];
        let fit = |j: usize| {
            let ligature = set.follow(2 + 2 * j)?;
            let mut found = vec![i];
            for k in 1..usize::from(ligature.u16(2)?) {
                let next = self.next(lookup, glyphs, found[k - 1])?;
                let glyph = glyphs[next];
                // Marks of different letters do not melt together.
                let apart = if first.ligature > 0 && first.part > 0 {
                    (first.ligature, first.part) != (glyph.ligature, glyph.part)
                } else {
                    glyph.ligature > 0 && glyph.part > 0 && glyph.ligature != first.ligature
                };
                if glyph.id != ligature.u16(2 + 2 * k)? || apart {
                    return None;
                }
                found.push(next);
            }
            Some((ligature.u16(0)?, found))
        };
        let (id, found) = (0..usize::from(set.u16(0)?)).find_map(fit)?;
        let mark = |&k: &usize| self.kind(&glyphs[k]) == MARK;
        let marks = found.iter().all(mark);
        let letters = !found[1..].iter().all(mark);
        glyphs[i].id = id;
        let own = |g: &Glyph| if g.part == 0 { g.letters.max(1) } else { 1 };
        let (mut group, mut size) = (first.ligature, own(&first));
        let mut so_far = size;
        let name = self.ligatures.get() + 1;
        self.ligatures.set(name);
        for k in i + 1..=found[found.len() - 1] {
            let glyph = glyphs[k];
            if found.contains(&k) {
                (group, size) = (glyph.ligature, own(&glyph));
                so_far = so_far.saturating_add(size);
            } else if letters {
                let part = if glyph.part == 0 { size } else { glyph.part };
                glyphs[k].ligature = name;
                glyphs[k].part = so_far - size + part.min(size);
            }
        }
        if letters {
            (glyphs[i].ligature, glyphs[i].letters, glyphs[i].part) = (name, so_far, 0);
            if group > 0 {
                for glyph in &mut glyphs[found[found.len() - 1] + 1..] {
                    if glyph.ligature != group || glyph.part == 0 {
                        break;
                    }
                    glyph.ligature = name;
                    glyph.part = so_far - size + glyph.part.min(size);
                }
            }
        } else if !marks {
            // A letter with its mark is still a letter.
            (glyphs[i].ligature, glyphs[i].letters) = (0, 0);
        }
        for &k in found[1..].iter().rev() {
            glyphs.remove(k);
        }
        Some(found[found.len() - 1] + 2 - found.len())
    }

    fn from_the_end(
        &self,
        lookup: &Lookup,
        part: Bytes,
        glyphs: &mut [Glyph],
        i: usize,
    ) -> Option<usize> {
        let index = part.follow(2)?.covers(glyphs[i].id)?;
        let mut at = 4;
        let mut read = || {
            at += 2;
            part.u16(at - 2)
        };
        for after in [false, true] {
            let mut from = i;
            for _ in 0..read()? {
                from = match after {
                    true => self.next(lookup, glyphs, from)?,
                    false => self.before(lookup, glyphs, from)?,
                };
                part.from(read()?.into())?.covers(glyphs[from].id)?;
            }
        }
        if index >= usize::from(read()?) {
            return None;
        }
        glyphs[i].id = part.u16(at + 2 * index)?;
        Some(i + 1)
    }

    /// Let a letter begin where the stroke of the one before it ends.
    fn connect(
        &self,
        lookup: &Lookup,
        part: Bytes,
        glyphs: &mut [Glyph],
        j: usize,
    ) -> Option<usize> {
        let place = |glyph: &Glyph, side: usize| {
            let index = part.follow(2)?.covers(glyph.id)?;
            part.follow(6 + 4 * index + 2 * side).and_then(anchor)
        };
        let entry = place(&glyphs[j], 0)?;
        let i = self.before(lookup, glyphs, j)?;
        let exit = place(&glyphs[i], 1)?;
        if self.leftward {
            let d = exit[0] + glyphs[i].shift[0];
            glyphs[i].advance -= d;
            glyphs[i].shift[0] -= d;
            glyphs[j].advance = entry[0] + glyphs[j].shift[0];
        } else {
            glyphs[i].advance = exit[0] + glyphs[i].shift[0];
            let d = entry[0] + glyphs[j].shift[0];
            glyphs[j].advance -= d;
            glyphs[j].shift[0] -= d;
        }
        // Which of the two keeps the height of the line.
        let (child, parent, up) = if lookup.flags & 1 != 0 {
            (i, j, entry[1] - exit[1])
        } else {
            (j, i, exit[1] - entry[1])
        };
        turn_around(glyphs, child, parent);
        glyphs[child].hangs = Some(Hold::Stroke(parent));
        glyphs[child].shift[1] = up;
        if glyphs[parent].hangs == Some(Hold::Stroke(child)) {
            glyphs[parent].hangs = None;
            glyphs[parent].shift[1] = 0.;
        }
        Some(j + 1)
    }

    /// Put mark `i` on what it belongs to: a letter, a ligature or another mark.
    fn hang(&self, lookup: &Lookup, part: Bytes, glyphs: &mut [Glyph], i: usize) -> Option<usize> {
        let mark = part.follow(2)?.covers(glyphs[i].id)?;
        let glyph = glyphs[i];
        let base = if lookup.kind == 6 {
            // Which marks count is stated, but none of the letters is looked past.
            let near = Lookup {
                kind: 6,
                flags: lookup.flags & !14,
                marks: lookup.marks,
                parts: Vec::new(),
            };
            let base = self.before(&near, glyphs, i)?;
            let other = glyphs[base];
            let together = if glyph.ligature == other.ligature {
                glyph.ligature == 0 || glyph.part == other.part
            } else {
                (glyph.ligature > 0 && glyph.part == 0) || (other.ligature > 0 && other.part == 0)
            };
            Some(base).filter(|_| together && self.kind(&other) == MARK)?
        } else {
            // Of a letter that was split, the first part carries the marks.
            (0..i).rev().find(|&k| {
                self.kind(&glyphs[k]) != MARK
                    && !(lookup.kind == 4
                        && glyphs[k].split
                        && glyphs[k].part > 0
                        && k > 0
                        && glyphs[k - 1].split
                        && self.kind(&glyphs[k - 1]) != MARK
                        && glyphs[k].ligature == glyphs[k - 1].ligature
                        && glyphs[k].part == glyphs[k - 1].part + 1)
            })?
        };
        let on = part.follow(4)?.covers(glyphs[base].id)?;
        let classes = usize::from(part.u16(6)?);
        let (marks, bases) = (part.follow(8)?, part.follow(10)?);
        let class = usize::from(marks.u16(2 + 4 * mark)?);
        let from = anchor(marks.follow(4 + 4 * mark)?)?;
        let to = if lookup.kind == 5 {
            // A ligature has places for each of its letters.
            let ligature = bases.follow(2 + 2 * on)?;
            let count = usize::from(ligature.u16(0)?);
            let same = glyph.ligature > 0 && glyph.ligature == glyphs[base].ligature;
            let letter = match usize::from(glyph.part) {
                part if same && part > 0 => part.min(count),
                _ => count,
            };
            ligature.follow(2 + 2 * (letter.checked_sub(1)? * classes + class))?
        } else {
            bases.follow(2 + 2 * (on * classes + class))?
        };
        let to = anchor(to)?;
        glyphs[i].shift = [to[0] - from[0], to[1] - from[1]];
        glyphs[i].hangs = Some(Hold::Mark(base));
        Some(i + 1)
    }
}

/// Where each glyph of a line lies: `pens` is where it would start by itself.
pub(crate) fn places(glyphs: &[Glyph], pens: &[f64]) -> Vec<[f64; 2]> {
    let place = |i: usize| {
        let (mut at, mut across, mut up) = (i, 0., 0.);
        let mut x = None;
        // A chain cannot be longer than the line, unless the font is damaged.
        for _ in 0..glyphs.len() {
            let glyph = &glyphs[at];
            across += glyph.shift[0];
            up += glyph.shift[1];
            // A mark follows its letter, a joined letter only takes the height of the other.
            if !matches!(glyph.hangs, Some(Hold::Mark(_))) {
                x.get_or_insert(pens[at] + across);
            }
            match glyph.hangs {
                Some(Hold::Mark(next) | Hold::Stroke(next)) => at = next,
                None => break,
            }
        }
        [x.unwrap_or(pens[i]), up]
    };
    (0..glyphs.len()).map(place).collect()
}

/// Reverse a chain of joined letters, so that `i` can follow someone else.
fn turn_around(glyphs: &mut [Glyph], mut i: usize, parent: usize) {
    let (mut before, mut up) = (None, 0.);
    for _ in 0..glyphs.len() {
        let old = (glyphs[i].hangs, glyphs[i].shift[1]);
        if let Some(before) = before {
            glyphs[i].hangs = Some(Hold::Stroke(before));
            glyphs[i].shift[1] = -up;
        }
        let (Some(Hold::Stroke(next)), height) = old else {
            return;
        };
        if next == parent {
            if before.is_none() {
                glyphs[i].hangs = None;
            }
            return;
        }
        (before, up) = (Some(i), height);
        i = next;
    }
}

fn anchor(table: Bytes) -> Option<[f64; 2]> {
    Some([table.i16(2)?, table.i16(4)?].map(f64::from))
}

fn single(part: Bytes, glyph: &mut Glyph) -> Option<()> {
    let index = part.follow(2)?.covers(glyph.id)?;
    glyph.id = match part.u16(0)? {
        1 => glyph.id.wrapping_add(part.u16(4)?),
        _ if index < usize::from(part.u16(4)?) => part.u16(6 + 2 * index)?,
        _ => return None,
    };
    Some(())
}

/// One glyph becomes several, such as a letter and its dots.
fn split(part: Bytes, glyphs: &mut Vec<Glyph>, i: usize) -> Option<usize> {
    let index = part.follow(2)?.covers(glyphs[i].id)?;
    let list = part.follow(6 + 2 * index)?;
    let ids: Vec<u16> = (0..usize::from(list.u16(0)?))
        .map(|j| list.u16(2 + 2 * j))
        .collect::<Option<_>>()?;
    let from = glyphs[i];
    let several = ids.len() > 1;
    let end = i + ids.len();
    let parts = ids.into_iter().enumerate().map(|(j, id)| Glyph {
        id,
        split: from.split || several,
        part: match from.ligature {
            0 if several => j.min(255) as u16,
            _ => from.part,
        },
        ..from
    });
    glyphs.splice(i..=i, parts);
    Some(end)
}

/// Move a glyph and its successor by the numbers in a value record.
fn shift(table: Bytes, mut at: usize, format: u16, glyph: &mut Glyph) -> Option<()> {
    let mut read = |bit: u16| {
        if format & bit == 0 {
            return Some(0.);
        }
        at += 2;
        table.i16(at - 2).map(f64::from)
    };
    let (x, y, wider) = (read(1)?, read(2)?, read(4)?);
    glyph.shift[0] += x;
    glyph.shift[1] += y;
    glyph.advance += wider;
    Some(())
}

fn pair(part: Bytes, glyphs: &mut [Glyph], a: usize, b: usize) -> Option<usize> {
    let index = part.follow(2)?.covers(glyphs[a].id)?;
    let (one, two) = (part.u16(4)?, part.u16(6)?);
    let skip = 2 * one.count_ones() as usize;
    let size = skip + 2 * two.count_ones() as usize;
    let id = glyphs[b].id;
    let (table, at) = if part.u16(0)? == 1 {
        let set = part.follow(10 + 2 * index)?;
        let at = |i: usize| 2 + (2 + size) * i;
        let i = search(set.u16(0)?.into(), |i| Some(set.u16(at(i))?.cmp(&id)))?;
        (set, at(i) + 2)
    } else {
        let first = part.follow(8)?.class(glyphs[a].id);
        let second = part.follow(10)?.class(id);
        if first >= part.u16(12)? || second >= part.u16(14)? {
            return None;
        }
        let columns = usize::from(part.u16(14)?);
        let cell = usize::from(first) * columns + usize::from(second);
        (part, 16 + size * cell)
    };
    shift(table, at, one, &mut glyphs[a])?;
    shift(table, at + skip, two, &mut glyphs[b])?;
    Some(if two == 0 { b } else { b + 1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A table of one lookup list, with the bytes given as 16-bit numbers.
    fn rules(table: &[u8]) -> Rules<'_> {
        Rules {
            table: Bytes(table),
            places: false,
            leftward: false,
            kinds: None,
            mark_kinds: None,
            mark_sets: None,
            steps: Cell::new(0),
            ligatures: Cell::new(0),
        }
    }
    fn bytes(numbers: &[u16]) -> Vec<u8> {
        numbers.iter().flat_map(|x| x.to_be_bytes()).collect()
    }
    fn line(ids: &[u16]) -> Vec<Glyph> {
        let mark = |id| id >= 100;
        ids.iter()
            .enumerate()
            .map(|(i, &id)| Glyph::new(id, i, None, mark(id)))
            .collect()
    }
    fn ids(glyphs: &[Glyph]) -> Vec<u16> {
        glyphs.iter().map(|g| g.id).collect()
    }
    /// Lookup 0: glyph 2 between 1 and 3 is replaced by lookup 1, which adds 10 to it.
    /// Marks are looked past.
    fn between() -> Vec<u8> {
        bytes(&[
            1, 0, 0, 0, 10, // header; the lookup list is next
            2, 6, 52, // two lookups, from the list
            6, 8, 1, 8, // contextual, past marks, one part
            3, 1, 20, 1, 26, 1, 32, 1, 0, 1, // before, at and after, then the rule
            1, 1, 1, 1, 1, 2, 1, 1, 3, // the three coverages
            1, 0, 1, 8, // a plain replacement
            1, 6, 10, 1, 1, 2,
        ])
    }

    #[test]
    fn a_letter_changes_only_between_its_neighbors() {
        let table = between();
        let run = |given: &[u16]| {
            let mut glyphs = line(given);
            rules(&table).run(0, &mut glyphs, None);
            ids(&glyphs)
        };
        assert_eq!(run(&[1, 2, 3]), [1, 12, 3]);
        assert_eq!(run(&[1, 100, 2, 101, 3]), [1, 100, 12, 101, 3]);
        assert_eq!(run(&[1, 2]), [1, 2]);
        assert_eq!(run(&[2, 2, 3]), [2, 2, 3]);
    }

    #[test]
    fn damaged_rules_end() {
        let table = between();
        for i in 0..table.len() {
            for value in [0, 1, 6, 0x7f, 0xff] {
                let mut broken = table.clone();
                broken[i] = value;
                let mut glyphs = line(&[1, 100, 2, 101, 3, 2, 3]);
                rules(&broken).run(0, &mut glyphs, None);
            }
        }
    }

    #[test]
    fn marks_follow_their_letter_and_strokes_share_a_height() {
        let mut glyphs = line(&[1, 2, 100, 101]);
        glyphs[1].shift = [3., 5.];
        glyphs[0].hangs = Some(Hold::Stroke(1));
        glyphs[0].shift = [0., 7.];
        glyphs[2].hangs = Some(Hold::Mark(0));
        glyphs[2].shift = [1., 1.];
        glyphs[3].hangs = Some(Hold::Mark(2));
        glyphs[3].shift = [2., 2.];
        let found = places(&glyphs, &[10., 20., 30., 40.]);
        assert_eq!(found, [[10., 12.], [23., 5.], [11., 13.], [13., 15.]]);
        // Two that hang on each other cannot hang the program.
        glyphs[1].hangs = Some(Hold::Mark(0));
        glyphs[0].hangs = Some(Hold::Mark(1));
        assert_eq!(places(&glyphs, &[0.; 4]).len(), 4);
    }
}
