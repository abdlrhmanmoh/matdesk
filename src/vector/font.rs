//! TrueType files: outlines, widths, and the tables that join, stack and space letters.
//! Every offset comes from the file, so every read is checked.
use super::trace::Trace;
use std::{collections::HashMap, fmt};

/// Fonts are small; anything larger is another kind of file.
pub(crate) const LARGEST: usize = 32 << 20;

pub(crate) struct Font {
    data: Vec<u8>,
    tables: HashMap<[u8; 4], (usize, usize)>,
    pub units: f64,
    /// Height of a capital letter.
    pub capital: f64,
    glyphs: u16,
    long_offsets: bool,
    widths: u16,
    /// Format 4 or 12 subtable of `cmap`.
    characters: usize,
}
impl fmt::Debug for Font {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Font({} bytes)", self.data.len())
    }
}

/// Bytes from a place on. Reads beyond the end are `None`.
#[derive(Clone, Copy)]
pub(super) struct Bytes<'a>(pub &'a [u8]);
impl<'a> Bytes<'a> {
    pub fn u16(self, at: usize) -> Option<u16> {
        let b = self.0.get(at..at.checked_add(2)?)?;
        Some(u16::from_be_bytes([b[0], b[1]]))
    }
    pub fn i16(self, at: usize) -> Option<i16> {
        self.u16(at).map(|x| x as i16)
    }
    pub fn u32(self, at: usize) -> Option<u32> {
        Some(u32::from(self.u16(at)?) << 16 | u32::from(self.u16(at + 2)?))
    }
    pub fn from(self, at: usize) -> Option<Self> {
        self.0.get(at..).map(Self)
    }
    /// Follow a 16-bit offset, where 0 is nothing.
    pub fn follow(self, at: usize) -> Option<Self> {
        match self.u16(at)? {
            0 => None,
            offset => self.from(offset.into()),
        }
    }
    /// Index of a glyph in a coverage table.
    pub fn covers(self, glyph: u16) -> Option<usize> {
        let count = usize::from(self.u16(2)?);
        match self.u16(0)? {
            1 => search(count, |i| Some(self.u16(4 + 2 * i)?.cmp(&glyph))),
            2 => {
                let i = search(count, |i| {
                    let at = 4 + 6 * i;
                    range(self.u16(at)?, self.u16(at + 2)?, glyph)
                })?;
                let at = 4 + 6 * i;
                Some(usize::from(self.u16(at + 4)?) + usize::from(glyph - self.u16(at)?))
            }
            _ => None,
        }
    }
    /// Class of a glyph; 0 when it has none.
    pub fn class(self, glyph: u16) -> u16 {
        let found = || match self.u16(0)? {
            1 => {
                let i = usize::from(glyph.checked_sub(self.u16(2)?)?);
                (i < usize::from(self.u16(4)?)).then(|| self.u16(6 + 2 * i))?
            }
            2 => {
                let i = search(self.u16(2)?.into(), |i| {
                    let at = 4 + 6 * i;
                    range(self.u16(at)?, self.u16(at + 2)?, glyph)
                })?;
                self.u16(4 + 6 * i + 4)
            }
            _ => None,
        };
        found().unwrap_or(0)
    }
}

type Order = std::cmp::Ordering;
fn range(first: u16, last: u16, glyph: u16) -> Option<Order> {
    Some(if last < glyph {
        Order::Less
    } else if first > glyph {
        Order::Greater
    } else {
        Order::Equal
    })
}
pub(super) fn search(count: usize, order: impl Fn(usize) -> Option<Order>) -> Option<usize> {
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = (low + high) / 2;
        match order(middle)? {
            Order::Less => low = middle + 1,
            Order::Greater => high = middle,
            Order::Equal => return Some(middle),
        }
    }
    None
}

impl Font {
    pub fn parse(data: Vec<u8>) -> Result<Self, String> {
        let bytes = Bytes(&data);
        let broken = || "not a complete TrueType font".to_string();
        match data.get(..4) {
            Some([0, 1, 0, 0] | b"true") => {}
            Some(b"OTTO") => {
                return Err(
                    "this font has PostScript outlines (.otf), which are not read; copy a TrueType (.ttf) version or another font next to the graph"
                        .into(),
                );
            }
            Some(b"ttcf") => return Err("this is a collection of fonts, which is not read; copy a single .ttf next to the graph".into()),
            Some(b"wOFF" | b"wOF2") => {
                return Err("this is a packed web font, which is not read; copy its .ttf version next to the graph".into());
            }
            _ => return Err("not a TrueType font; copy a .ttf next to the graph".into()),
        }
        let count = bytes.u16(4).ok_or_else(broken)?;
        let mut tables = HashMap::new();
        for i in 0..usize::from(count) {
            let at = 12 + 16 * i;
            let read = || {
                let name: [u8; 4] = data.get(at..at + 4)?.try_into().ok()?;
                let (from, length) = (bytes.u32(at + 8)? as usize, bytes.u32(at + 12)? as usize);
                let end = from.checked_add(length).filter(|&end| end <= data.len())?;
                Some((name, (from, end)))
            };
            let (name, place) = read().ok_or_else(broken)?;
            tables.insert(name, place);
        }
        let mut font = Self {
            data,
            tables,
            units: 0.,
            capital: 0.,
            glyphs: 0,
            long_offsets: false,
            widths: 0,
            characters: 0,
        };
        if font.table(b"glyf").is_none() || font.table(b"loca").is_none() {
            return Err("this font has no TrueType outlines".into());
        }
        font.header().ok_or_else(broken)?;
        font.characters = font
            .subtable()
            .ok_or("this font has no Unicode character table")?;
        let stated = || {
            let table = font.table(b"OS/2").filter(|t| t.u16(0) >= Some(2))?;
            table.i16(88).filter(|&x| x > 0).map(f64::from)
        };
        // Measured, since what a font states about itself can be a round number.
        let measured = font.glyph('H').and_then(|h| font.top(h));
        font.capital = measured.or_else(stated).unwrap_or(0.7 * font.units);
        Ok(font)
    }
    pub(super) fn table(&self, name: &[u8; 4]) -> Option<Bytes<'_>> {
        let &(from, end) = self.tables.get(name)?;
        Some(Bytes(&self.data[from..end]))
    }
    fn header(&mut self) -> Option<()> {
        let head = self.table(b"head")?;
        let units = head.u16(18).filter(|&u| u >= 16)?;
        let long_offsets = head.i16(50)? != 0;
        let glyphs = self.table(b"maxp")?.u16(4)?;
        let widths = self.table(b"hhea")?.u16(34).filter(|&n| n > 0)?;
        (self.units, self.long_offsets) = (units.into(), long_offsets);
        (self.glyphs, self.widths) = (glyphs, widths);
        Some(())
    }
    /// The best Unicode subtable that can be read here.
    fn subtable(&self) -> Option<usize> {
        let cmap = self.table(b"cmap")?;
        (0..usize::from(cmap.u16(2)?))
            .filter_map(|i| {
                let at = 4 + 8 * i;
                let unicode =
                    matches!((cmap.u16(at)?, cmap.u16(at + 2)?), (0, _) | (3, 0 | 1 | 10));
                let from = cmap.u32(at + 4)? as usize;
                let format = cmap.u16(from)?;
                (unicode && matches!(format, 4 | 12)).then_some((format, from))
            })
            .max_by_key(|&(format, _)| format)
            .map(|(_, from)| from)
    }
    pub fn glyph(&self, c: char) -> Option<u16> {
        let map = self.table(b"cmap")?.from(self.characters)?;
        let c = u32::from(c);
        let id = if map.u16(0)? == 12 {
            let at = |i: usize| 16 + 12 * i;
            let i = search(map.u32(12)? as usize, |i| {
                let (first, last) = (map.u32(at(i))?, map.u32(at(i) + 4)?);
                Some(if last < c {
                    Order::Less
                } else if first > c {
                    Order::Greater
                } else {
                    Order::Equal
                })
            })?;
            u16::try_from(map.u32(at(i) + 8)?.checked_add(c - map.u32(at(i))?)?).ok()?
        } else {
            let c = u16::try_from(c).ok()?;
            let twice = usize::from(map.u16(6)?);
            let i = 2 * (0..twice / 2).find(|&i| map.u16(14 + 2 * i).is_some_and(|x| x >= c))?;
            let first = map.u16(16 + twice + i)?;
            if first > c {
                return None;
            }
            let delta = map.u16(16 + 2 * twice + i)?;
            let place = 16 + 3 * twice + i;
            match map.u16(place)? {
                0 => c.wrapping_add(delta),
                offset => {
                    match map.u16(place + usize::from(offset) + 2 * usize::from(c - first))? {
                        0 => 0,
                        id => id.wrapping_add(delta),
                    }
                }
            }
        };
        (id != 0 && id < self.glyphs).then_some(id)
    }
    pub fn advance(&self, glyph: u16) -> f64 {
        let last = usize::from(self.widths - 1);
        let width = self
            .table(b"hmtx")
            .and_then(|t| t.u16(4 * usize::from(glyph).min(last)));
        width.unwrap_or(0).into()
    }
    fn outline(&self, glyph: u16) -> Option<Bytes<'_>> {
        let (loca, i) = (self.table(b"loca")?, usize::from(glyph));
        let place = |i: usize| match self.long_offsets {
            true => loca.u32(4 * i).map(|x| x as usize),
            false => loca.u16(2 * i).map(|x| 2 * usize::from(x)),
        };
        let (from, to) = (place(i)?, place(i + 1)?);
        // An empty range is a blank glyph.
        self.table(b"glyf")?.0.get(from..to).map(Bytes)
    }
    fn top(&self, glyph: u16) -> Option<f64> {
        self.outline(glyph)?
            .i16(8)
            .filter(|&y| y > 0)
            .map(f64::from)
    }
    /// Draw a glyph with `map` from font units, which point up.
    pub fn draw(&self, glyph: u16, pen: &mut Trace, map: &dyn Fn([f64; 2]) -> [f64; 2]) {
        self.compose(glyph, pen, map, 0);
    }
    fn compose(
        &self,
        glyph: u16,
        pen: &mut Trace,
        map: &dyn Fn([f64; 2]) -> [f64; 2],
        depth: u8,
    ) -> Option<()> {
        let data = self.outline(glyph).filter(|d| !d.0.is_empty())?;
        let contours = data.i16(0)?;
        if contours >= 0 {
            return simple(data, contours as usize, pen, map);
        }
        if depth > 5 {
            return None;
        }
        let mut at = 10;
        // A font cannot need more parts than this for one letter.
        for _ in 0..64 {
            let (flags, part) = (data.u16(at)?, data.u16(at + 2)?);
            at += 4;
            let shift = if flags & 1 != 0 {
                at += 4;
                [data.i16(at - 4)?, data.i16(at - 2)?].map(f64::from)
            } else {
                at += 2;
                let [x, y] = data.u16(at - 2)?.to_be_bytes();
                [f64::from(x as i8), f64::from(y as i8)]
            };
            // Parts placed by matching point numbers are rare; they stay unmoved.
            let shift = if flags & 2 != 0 { shift } else { [0.; 2] };
            let mut fixed = || {
                at += 2;
                data.i16(at - 2).map(|x| f64::from(x) / 16384.)
            };
            let [a, b, c, d] = if flags & 8 != 0 {
                let s = fixed()?;
                [s, 0., 0., s]
            } else if flags & 0x40 != 0 {
                [fixed()?, 0., 0., fixed()?]
            } else if flags & 0x80 != 0 {
                [fixed()?, fixed()?, fixed()?, fixed()?]
            } else {
                [1., 0., 0., 1.]
            };
            let inner =
                |[x, y]: [f64; 2]| map([a * x + c * y + shift[0], b * x + d * y + shift[1]]);
            self.compose(part, pen, &inner, depth + 1);
            if flags & 0x20 == 0 {
                break;
            }
        }
        Some(())
    }
}

fn simple(
    data: Bytes,
    contours: usize,
    pen: &mut Trace,
    map: &dyn Fn([f64; 2]) -> [f64; 2],
) -> Option<()> {
    if contours == 0 {
        return Some(());
    }
    let count = usize::from(data.u16(10 + 2 * (contours - 1))?) + 1;
    let mut at = 10 + 2 * contours;
    at += 2 + usize::from(data.u16(at)?);
    let mut flags = Vec::with_capacity(count);
    while flags.len() < count {
        let flag = *data.0.get(at)?;
        at += 1;
        let mut times = 1;
        if flag & 8 != 0 {
            times += usize::from(*data.0.get(at)?);
            at += 1;
        }
        flags.extend(std::iter::repeat_n(flag, times));
    }
    flags.truncate(count);
    let mut axis = |short: u8, same: u8| -> Option<Vec<f64>> {
        let mut value = 0_i32;
        flags
            .iter()
            .map(|flag| {
                if flag & short != 0 {
                    let step = i32::from(*data.0.get(at)?);
                    at += 1;
                    value += if flag & same != 0 { step } else { -step };
                } else if flag & same == 0 {
                    value += i32::from(data.i16(at)?);
                    at += 2;
                }
                Some(f64::from(value))
            })
            .collect()
    };
    let (xs, ys) = (axis(2, 16)?, axis(4, 32)?);
    let mut first = 0;
    for contour in 0..contours {
        let end = usize::from(data.u16(10 + 2 * contour)?) + 1;
        if end > count || end <= first {
            return None;
        }
        let n = end - first;
        let point = |i: usize| map([xs[first + i % n], ys[first + i % n]]);
        let on = |i: usize| flags[first + i % n] & 1 != 0;
        let middle = |a: [f64; 2], b: [f64; 2]| [(a[0] + b[0]) / 2., (a[1] + b[1]) / 2.];
        // Between two control points lies a point of the curve.
        let start = (0..n).find(|&i| on(i));
        let (from, begin) = match start {
            Some(i) => (i, point(i)),
            None => (0, middle(point(n - 1), point(0))),
        };
        pen.move_to(begin);
        let mut control = None;
        for i in from + usize::from(start.is_some())..from + n {
            let p = point(i);
            match (control, on(i)) {
                (None, true) => pen.line_to(p),
                (None, false) => control = Some(p),
                (Some(c), true) => {
                    pen.quad_to(c, p);
                    control = None;
                }
                (Some(c), false) => {
                    pen.quad_to(c, middle(c, p));
                    control = Some(p);
                }
            }
        }
        if let Some(c) = control {
            pen.quad_to(c, begin);
        }
        pen.close();
        first = end;
    }
    Some(())
}
