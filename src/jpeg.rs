//! JPEG photos as input: 8 bits, gray or color, sequential or progressive.
//! Follows ITU-T T.81. Turned photos come upright by their Exif orientation.

use crate::mathlib::Math as _;
type Result<T> = std::result::Result<T, String>;

const LARGEST: usize = 1 << 26;
/// Place in the block of each coefficient, in the order they are stored.
const ORDER: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

pub(crate) fn is_jpeg(data: &[u8]) -> bool {
    data.starts_with(&[0xff, 0xd8, 0xff])
}

/// Size and packed RGB rows.
pub fn decode_jpeg(data: &[u8]) -> Result<([u32; 2], Vec<u8>)> {
    if !is_jpeg(data) {
        return Err("not a JPEG file".into());
    }
    let mut photo = Photo::default();
    photo.read(data)?;
    photo.finish()
}

#[derive(Clone, Default)]
struct Huffman {
    /// First code of each length, moved so that it indexes `values`, and the end of each
    /// length, aligned to 16 bits.
    offset: [i32; 17],
    end: [u32; 17],
    values: Vec<u8>,
}
impl Huffman {
    fn new(counts: &[u8], values: &[u8]) -> Self {
        let mut table = Self {
            values: values.to_vec(),
            ..Self::default()
        };
        let (mut code, mut index) = (0u32, 0i32);
        for length in 1..=16 {
            table.offset[length] = index - code as i32;
            let count = u32::from(counts[length - 1]);
            code += count;
            index += count as i32;
            table.end[length] = code << (16 - length);
            code <<= 1;
        }
        table
    }
}

#[derive(Default)]
struct Component {
    id: u8,
    /// Blocks per unit across and down.
    sampling: [usize; 2],
    quantizer: usize,
    /// Blocks stored per row and column, whole units.
    blocks: [usize; 2],
    /// Blocks that hold picture, for scans of one component.
    used: [usize; 2],
    coefficients: Vec<[i16; 64]>,
    table: [usize; 2],
    last: i32,
}

#[derive(Default)]
struct Photo {
    size: [usize; 2],
    components: Vec<Component>,
    quantizers: [Vec<u16>; 4],
    huffman: [[Huffman; 4]; 2],
    restart: usize,
    progressive: bool,
    /// Color transform named by an Adobe marker.
    transform: Option<u8>,
    turned: u8,
}

struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    held: u32,
    count: u32,
}
impl Bits<'_> {
    fn fill(&mut self) {
        while self.count <= 24 {
            // Behind the end and at a marker only zeros follow.
            let mut byte = 0;
            if let Some(&next) = self.data.get(self.at) {
                if next != 0xff {
                    byte = next;
                    self.at += 1;
                } else if self.data.get(self.at + 1) == Some(&0) {
                    byte = 0xff;
                    self.at += 2;
                }
            }
            self.held |= u32::from(byte) << (24 - self.count);
            self.count += 8;
        }
    }
    fn take(&mut self, count: u32) -> i32 {
        if count == 0 {
            return 0;
        }
        self.fill();
        let value = self.held >> (32 - count);
        self.held <<= count;
        self.count -= count;
        value as i32
    }
    /// A number of `size` bits whose first bit tells the sign.
    fn signed(&mut self, size: u32) -> i32 {
        let value = self.take(size);
        match size > 0 && value < 1 << (size - 1) {
            true => value - (1 << size) + 1,
            false => value,
        }
    }
    fn symbol(&mut self, table: &Huffman) -> Result<u8> {
        self.fill();
        let next = self.held >> 16;
        for length in 1..=16u32 {
            if next < table.end[length as usize] {
                let index = (next >> (16 - length)) as i32 + table.offset[length as usize];
                self.held <<= length;
                self.count -= length;
                let value = table.values.get(index as usize);
                return value.copied().ok_or_else(|| "damaged photo".into());
            }
        }
        Err("damaged photo".into())
    }
    fn restart(&mut self) {
        (self.held, self.count) = (0, 0);
        while let Some(pair) = self.data.get(self.at..self.at + 2) {
            if pair[0] == 0xff && (0xd0..=0xd7).contains(&pair[1]) {
                self.at += 2;
                return;
            }
            if pair[0] == 0xff && pair[1] != 0 && pair[1] != 0xff {
                return;
            }
            self.at += 1;
        }
    }
}

struct Scan {
    components: Vec<usize>,
    /// First and last coefficient.
    band: [usize; 2],
    /// Bit position before and in this scan.
    high: u32,
    low: u32,
}

impl Photo {
    fn read(&mut self, data: &[u8]) -> Result<()> {
        let short = || String::from("the photo is cut off");
        let mut at = 2;
        loop {
            while *data.get(at).ok_or_else(short)? != 0xff {
                at += 1;
            }
            while *data.get(at).ok_or_else(short)? == 0xff {
                at += 1;
            }
            let marker = data[at];
            at += 1;
            if marker == 0xd9 {
                return Ok(());
            }
            if marker == 0 || marker == 1 || (0xd0..=0xd8).contains(&marker) {
                continue;
            }
            let length = data.get(at..at + 2).ok_or_else(short)?;
            let length = usize::from(u16::from_be_bytes([length[0], length[1]]));
            let part = data.get(at + 2..at + length.max(2)).ok_or_else(short)?;
            at += length.max(2);
            match marker {
                0xc0..=0xc2 => {
                    self.progressive = marker == 0xc2;
                    self.frame(part)?;
                }
                0xc4 => self.huffman(part)?,
                0xc3 | 0xc5..=0xc7 | 0xc9..=0xcf => {
                    return Err(
                        "this kind of JPEG is rare; save the photo again as a normal JPEG or PNG"
                            .into(),
                    );
                }
                0xdb => self.quantizer(part)?,
                0xdd if part.len() >= 2 => {
                    self.restart = usize::from(u16::from_be_bytes([part[0], part[1]]));
                }
                0xe1 => self.turned = orientation(part).unwrap_or(self.turned),
                0xee if part.starts_with(b"Adobe") => self.transform = part.get(11).copied(),
                0xda => {
                    let scan = self.scan(part)?;
                    let mut bits = Bits {
                        data,
                        at,
                        held: 0,
                        count: 0,
                    };
                    self.fill(&scan, &mut bits)?;
                    at = bits.at;
                    // A photo cut off in its data still shows what came.
                    if at >= data.len() {
                        return Ok(());
                    }
                }
                _ => (),
            }
        }
    }

    fn frame(&mut self, part: &[u8]) -> Result<()> {
        let bad = || String::from("damaged photo header");
        let [depth, h1, h0, w1, w0, count, rest @ ..] = part else {
            return Err(bad());
        };
        if !self.components.is_empty() {
            return Err(bad());
        }
        if *depth != 8 {
            return Err("only photos of 8 bits are read".into());
        }
        let size = [[*w1, *w0], [*h1, *h0]].map(|b| usize::from(u16::from_be_bytes(b)));
        if size[0] == 0 || size[1] == 0 || size[0] * size[1] > LARGEST {
            return Err("the photo is empty or has over 67 million pixels".into());
        }
        if !matches!(count, 1 | 3) || rest.len() < 3 * usize::from(*count) {
            return Err("only gray and color photos are read, not print colors (CMYK)".into());
        }
        self.size = size;
        for part in rest.as_chunks::<3>().0.iter().take(usize::from(*count)) {
            let sampling = [part[1] >> 4, part[1] & 15].map(usize::from);
            if !sampling.iter().all(|n| (1..=4).contains(n)) || part[2] > 3 {
                return Err(bad());
            }
            self.components.push(Component {
                id: part[0],
                sampling,
                quantizer: usize::from(part[2]),
                ..Component::default()
            });
        }
        if let [only] = self.components.as_mut_slice() {
            only.sampling = [1, 1];
        }
        let most = self.most();
        for component in &mut self.components {
            for axis in 0..2 {
                let unit = 8 * most[axis];
                let samples = (size[axis] * component.sampling[axis]).div_ceil(most[axis]);
                component.used[axis] = samples.div_ceil(8);
                component.blocks[axis] = size[axis].div_ceil(unit) * component.sampling[axis];
            }
            component.coefficients = vec![[0; 64]; component.blocks[0] * component.blocks[1]];
        }
        Ok(())
    }
    fn most(&self) -> [usize; 2] {
        [0, 1].map(|axis| {
            let sampling = self.components.iter().map(|c| c.sampling[axis]);
            sampling.max().unwrap_or(1)
        })
    }

    fn huffman(&mut self, mut part: &[u8]) -> Result<()> {
        while let [kind, rest @ ..] = part {
            let (class, slot) = (usize::from(kind >> 4), usize::from(kind & 15));
            let counts = rest.get(..16).ok_or("damaged photo")?;
            let total: usize = counts.iter().map(|n| usize::from(*n)).sum();
            let values = rest.get(16..16 + total).ok_or("damaged photo")?;
            let table = self.huffman.get_mut(class).and_then(|t| t.get_mut(slot));
            *table.ok_or("damaged photo")? = Huffman::new(counts, values);
            part = &rest[16 + total..];
        }
        Ok(())
    }
    fn quantizer(&mut self, mut part: &[u8]) -> Result<()> {
        while let [kind, rest @ ..] = part {
            let wide = usize::from(kind >> 4 != 0);
            let values = rest.get(..64 << wide).ok_or("damaged photo")?;
            let table = self.quantizers.get_mut(usize::from(kind & 15));
            let table = table.ok_or("damaged photo")?;
            table.resize(64, 1);
            for (i, place) in ORDER.iter().enumerate() {
                table[usize::from(*place)] = match wide {
                    0 => u16::from(values[i]),
                    _ => u16::from_be_bytes([values[2 * i], values[2 * i + 1]]),
                };
            }
            part = &rest[64 << wide..];
        }
        Ok(())
    }

    fn scan(&mut self, part: &[u8]) -> Result<Scan> {
        let bad = || String::from("damaged photo");
        let (&count, rest) = part.split_first().ok_or_else(bad)?;
        let count = usize::from(count);
        if count == 0 || count > 3 || rest.len() < 2 * count + 3 {
            return Err(bad());
        }
        let mut components = vec![];
        for pair in rest[..2 * count].as_chunks::<2>().0 {
            let found = self.components.iter().position(|c| c.id == pair[0]);
            let index = found.filter(|i| !components.contains(i)).ok_or_else(bad)?;
            let table = [pair[1] >> 4, pair[1] & 15].map(usize::from);
            if table.iter().any(|t| *t > 3) {
                return Err(bad());
            }
            self.components[index].table = table;
            components.push(index);
        }
        let [first, last, bits] = [rest[2 * count], rest[2 * count + 1], rest[2 * count + 2]];
        let scan = match self.progressive {
            false => Scan {
                components,
                band: [0, 63],
                high: 0,
                low: 0,
            },
            true => Scan {
                components,
                band: [first, last].map(usize::from),
                high: u32::from(bits >> 4),
                low: u32::from(bits & 15),
            },
        };
        let [first, last] = scan.band;
        if last > 63 || first > last || scan.low > 13 || (first > 0 && count > 1) {
            return Err(bad());
        }
        Ok(scan)
    }

    /// Read every block of a scan.
    fn fill(&mut self, scan: &Scan, bits: &mut Bits) -> Result<()> {
        let most = self.most();
        let units = match scan.components.as_slice() {
            [one] => self.components[*one].used,
            _ => [0, 1].map(|axis| self.size[axis].div_ceil(8 * most[axis])),
        };
        let mut skip = 0u32;
        for unit in 0..units[0] * units[1] {
            if self.restart > 0 && unit > 0 && unit % self.restart == 0 {
                bits.restart();
                skip = 0;
                self.components.iter_mut().for_each(|c| c.last = 0);
            }
            let [x, y] = [unit % units[0], unit / units[0]];
            for &index in &scan.components {
                let component = &mut self.components[index];
                let tables = [
                    &self.huffman[0][component.table[0]],
                    &self.huffman[1][component.table[1]],
                ];
                let [across, down] = match scan.components.len() {
                    1 => [1, 1],
                    _ => component.sampling,
                };
                for part in 0..across * down {
                    let row = y * down + part / across;
                    let place = row * component.blocks[0] + x * across + part % across;
                    let block = &mut component.coefficients[place];
                    let mut reader = Block {
                        bits,
                        scan,
                        tables,
                        skip: &mut skip,
                    };
                    match self.progressive {
                        false => reader.whole(block, &mut component.last)?,
                        true => reader.part(block, &mut component.last)?,
                    }
                }
            }
        }
        self.components.iter_mut().for_each(|c| c.last = 0);
        // The next marker, past anything that was padded.
        while let Some(pair) = bits.data.get(bits.at..bits.at + 2) {
            if pair[0] == 0xff && !matches!(pair[1], 0 | 0xff | 0xd0..=0xd7) {
                break;
            }
            bits.at += 1;
        }
        Ok(())
    }

    fn finish(mut self) -> Result<([u32; 2], Vec<u8>)> {
        let known = |c: &Component| self.quantizers[c.quantizer].len() == 64;
        if self.components.is_empty() || !self.components.iter().all(known) {
            return Err("the file has no photo".into());
        }
        let most = self.most();
        let [w, h] = self.size;
        let planes: Vec<Vec<u8>> = std::mem::take(&mut self.components)
            .into_iter()
            .map(|c| {
                let table = &self.quantizers[c.quantizer];
                let stride = 8 * c.blocks[0];
                let mut plane = vec![0; stride * 8 * c.blocks[1]];
                for (i, block) in c.coefficients.iter().enumerate() {
                    let [x, y] = [i % c.blocks[0] * 8, i / c.blocks[0] * 8];
                    let samples = samples(block, table);
                    for (row, line) in samples.as_chunks::<8>().0.iter().enumerate() {
                        plane[(y + row) * stride + x..][..8].copy_from_slice(line);
                    }
                }
                let [sx, sy] = [0, 1].map(|axis| c.sampling[axis] as f32 / most[axis] as f32);
                let used =
                    [0, 1].map(|axis| (self.size[axis] * c.sampling[axis]).div_ceil(most[axis]));
                enlarge(plane, stride, used, [sx, sy], [w, h])
            })
            .collect();
        let mut rgb = Vec::with_capacity(3 * w * h);
        for i in 0..w * h {
            match planes.as_slice() {
                [gray] => rgb.extend([gray[i]; 3]),
                [a, b, c] if self.transform == Some(0) => rgb.extend([a[i], b[i], c[i]]),
                [y, cb, cr] => {
                    let [y, cb, cr] = [y[i], cb[i], cr[i]].map(f32::from);
                    let (cb, cr) = (cb - 128., cr - 128.);
                    rgb.extend(
                        [
                            y + 1.402 * cr,
                            y - 0.344_136 * cb - 0.714_136 * cr,
                            y + 1.772 * cb,
                        ]
                        .map(|v| v.round() as u8),
                    );
                }
                _ => unreachable!("one or three components"),
            }
        }
        Ok(upright([w, h], rgb, self.turned))
    }
}

struct Block<'a, 'b> {
    bits: &'a mut Bits<'b>,
    scan: &'a Scan,
    tables: [&'a Huffman; 2],
    /// Blocks left that end before their band does.
    skip: &'a mut u32,
}
impl Block<'_, '_> {
    fn first(&mut self, last: &mut i32) -> Result<i32> {
        let size = u32::from(self.bits.symbol(self.tables[0])?);
        if size > 16 {
            return Err("damaged photo".into());
        }
        *last = last.wrapping_add(self.bits.signed(size));
        Ok(*last)
    }
    fn whole(&mut self, block: &mut [i16; 64], last: &mut i32) -> Result<()> {
        block[0] = self.first(last)? as i16;
        let mut k = 1;
        while k < 64 {
            let symbol = self.bits.symbol(self.tables[1])?;
            let (run, size) = (usize::from(symbol >> 4), u32::from(symbol & 15));
            if size == 0 {
                if run != 15 {
                    break;
                }
                k += 16;
                continue;
            }
            k += run;
            if k > 63 {
                return Err("damaged photo".into());
            }
            block[usize::from(ORDER[k])] = self.bits.signed(size) as i16;
            k += 1;
        }
        Ok(())
    }
    /// One pass of a progressive photo over a block.
    fn part(&mut self, block: &mut [i16; 64], last: &mut i32) -> Result<()> {
        let Scan {
            band, high, low, ..
        } = *self.scan;
        match (band[0], high) {
            (0, 0) => block[0] = (self.first(last)? << low) as i16,
            (0, _) => block[0] |= (self.bits.take(1) << low) as i16,
            (_, 0) => return self.band(block, band, low),
            _ => return self.refine(block, band, low),
        }
        Ok(())
    }
    fn band(&mut self, block: &mut [i16; 64], [first, last]: [usize; 2], low: u32) -> Result<()> {
        if *self.skip > 0 {
            *self.skip -= 1;
            return Ok(());
        }
        let mut k = first;
        while k <= last {
            let symbol = self.bits.symbol(self.tables[1])?;
            let (run, size) = (u32::from(symbol >> 4), u32::from(symbol & 15));
            if size == 0 {
                if run < 15 {
                    *self.skip = (1 << run) - 1 + self.bits.take(run) as u32;
                    break;
                }
                k += 16;
                continue;
            }
            k += run as usize;
            if k > last {
                return Err("damaged photo".into());
            }
            block[usize::from(ORDER[k])] = (self.bits.signed(size) << low) as i16;
            k += 1;
        }
        Ok(())
    }
    fn refine(&mut self, block: &mut [i16; 64], [first, last]: [usize; 2], low: u32) -> Result<()> {
        let step = 1i16 << low;
        let mut k = first;
        if *self.skip == 0 {
            while k <= last {
                let symbol = self.bits.symbol(self.tables[1])?;
                let (mut run, size) = (u32::from(symbol >> 4), symbol & 15);
                let mut value = 0;
                if size == 0 {
                    if run < 15 {
                        // This block counts as one of those that end here.
                        *self.skip = (1 << run) + self.bits.take(run) as u32;
                        break;
                    }
                } else {
                    value = if self.bits.take(1) == 1 { step } else { -step };
                }
                while k <= last {
                    let place = &mut block[usize::from(ORDER[k])];
                    k += 1;
                    if *place != 0 {
                        self.correct(place, step);
                    } else if run == 0 {
                        *place = value;
                        break;
                    } else {
                        run -= 1;
                    }
                }
            }
        }
        if *self.skip > 0 {
            *self.skip -= 1;
            for &place in &ORDER[k..=last.max(k.saturating_sub(1))] {
                if block[usize::from(place)] != 0 {
                    self.correct(&mut block[usize::from(place)], step);
                }
            }
        }
        Ok(())
    }
    fn correct(&mut self, value: &mut i16, step: i16) {
        if self.bits.take(1) == 1 && *value & step == 0 {
            *value = value.wrapping_add(if *value > 0 { step } else { -step });
        }
    }
}

/// The 8 by 8 samples behind the coefficients of a block.
fn samples(block: &[i16; 64], table: &[u16]) -> [u8; 64] {
    // cos((2x+1)uπ/16)/2, with u=0 weighted by 1/√2.
    static WAVES: std::sync::LazyLock<[[f32; 8]; 8]> = std::sync::LazyLock::new(|| {
        std::array::from_fn(|x| {
            std::array::from_fn(|u| {
                let angle = (2 * x + 1) as f64 * u as f64 * std::f64::consts::PI / 16.;
                let weight = if u == 0 { 0.5f64.sqrt() } else { 1. };
                (angle.m_cos() * weight / 2.) as f32
            })
        })
    });
    let waves = &*WAVES;
    let mut rows = [0f32; 64];
    for v in 0..8 {
        let line: [f32; 8] =
            std::array::from_fn(|u| f32::from(block[8 * v + u]) * f32::from(table[8 * v + u]));
        if line.iter().any(|c| *c != 0.) {
            for x in 0..8 {
                rows[8 * v + x] = (0..8).map(|u| waves[x][u] * line[u]).sum();
            }
        }
    }
    std::array::from_fn(|i| {
        let [x, y] = [i % 8, i / 8];
        let sum: f32 = (0..8).map(|v| waves[y][v] * rows[8 * v + x]).sum();
        (sum + 128.).round() as u8
    })
}

/// Bring a plane of fewer samples to the size of the photo, blending neighbors.
fn enlarge(
    plane: Vec<u8>,
    stride: usize,
    used: [usize; 2],
    share: [f32; 2],
    [w, h]: [usize; 2],
) -> Vec<u8> {
    let at = |i: usize, axis: usize| {
        let x = ((i as f32 + 0.5) * share[axis] - 0.5).max(0.);
        let low = (x as usize).min(used[axis] - 1);
        (low, (low + 1).min(used[axis] - 1), x - low as f32)
    };
    if share == [1.; 2] {
        return (0..h)
            .flat_map(|y| plane[y * stride..][..w].iter().copied())
            .collect();
    }
    let columns: Vec<_> = (0..w).map(|x| at(x, 0)).collect();
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        let (top, bottom, down) = at(y, 1);
        let [top, bottom] = [top, bottom].map(|row| &plane[row * stride..][..stride]);
        for &(left, right, across) in &columns {
            let mix =
                |row: &[u8]| f32::from(row[left]) * (1. - across) + f32::from(row[right]) * across;
            out.push((mix(top) * (1. - down) + mix(bottom) * down).round() as u8);
        }
    }
    out
}

/// The Exif orientation, 1 to 8.
fn orientation(part: &[u8]) -> Option<u8> {
    let tiff = part.strip_prefix(b"Exif\0\0")?;
    let little = tiff.starts_with(b"II");
    let short = |at: usize| {
        let b: [u8; 2] = tiff.get(at..at + 2)?.try_into().ok()?;
        Some(if little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        })
    };
    let long = |at: usize| {
        let [a, b] = [short(at)?, short(at + 2)?].map(usize::from);
        Some(if little { b << 16 | a } else { a << 16 | b })
    };
    let start = long(4)?;
    let count = usize::from(short(start)?);
    let entry = (0..count).map(|i| start + 2 + 12 * i);
    let found = entry.take_while(|at| at + 12 <= tiff.len());
    let at = found.into_iter().find(|at| short(*at) == Some(0x112))?;
    short(at + 8).map(|v| v as u8)
}

fn upright([w, h]: [usize; 2], rgb: Vec<u8>, turned: u8) -> ([u32; 2], Vec<u8>) {
    if !(2..=8).contains(&turned) {
        return ([w as u32, h as u32], rgb);
    }
    let [tw, th] = if turned >= 5 { [h, w] } else { [w, h] };
    let mut out = Vec::with_capacity(rgb.len());
    for y in 0..th {
        for x in 0..tw {
            let [sx, sy] = match turned {
                2 => [w - 1 - x, y],
                3 => [w - 1 - x, h - 1 - y],
                4 => [x, h - 1 - y],
                5 => [y, x],
                6 => [y, h - 1 - x],
                7 => [w - 1 - y, h - 1 - x],
                _ => [w - 1 - y, x],
            };
            out.extend(&rgb[3 * (sy * w + sx)..][..3]);
        }
    }
    ([tw as u32, th as u32], out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ramp of 40 by 24 pixels: red grows to the right by 6, green downwards by 10.
    const PLAIN: &str = "\
        ffd8ffe000104a46494600010100000100010000ffdb0043000d090a0b0a080d0b0a0b0e0e0d0f1320151312\
        1213271c1e17202e2931302e292d2c333a4a3e333646372c2d405741464c4e525352323e5a615a50604a5152\
        4fffdb0043010e0e0e131113261515264f352d354f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f\
        4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4fffc000110800180028030122000211010311\
        01ffc4001800010101010100000000000000000000000003050106ffc4001710000301000000000000000000\
        0000000000020461ffc400160101010100000000000000000000000000050607ffc4001b1100030100030100\
        0000000000000000000002040311122122ffda000c03010002110311003f00f24926174930d64930ba498586\
        f487cf5992926174930d64930ba49811bd23d3d664a4980dd493005bd3e8ce75fc9d4930ba498008eeec6513\
        e8c5d24c2e9260011bbb0ecfa31749300018eedc8d67a3753fffd9";
    const PROGRESSIVE: &str = "\
        ffd8ffe000104a46494600010100000100010000ffdb0043000d090a0b0a080d0b0a0b0e0e0d0f1320151312\
        1213271c1e17202e2931302e292d2c333a4a3e333646372c2d405741464c4e525352323e5a615a50604a5152\
        4fffdb0043010e0e0e131113261515264f352d354f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f\
        4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4f4fffc200110800180028030122000211010311\
        01ffc4001800010003010000000000000000000000000002030405ffc4001601010101000000000000000000\
        00000000040506ffda000c03010002100310000001e459ae760f92cd731bf2378ac5827293b01ba60cdfffc4\
        001510010100000000000000000000000000000012ffda000801010001050294a5294a5294a5294a5fffc400\
        191100030101010000000000000000000000000203011121ffda0008010301013f019d49d45af84db49b68ad\
        bc3fffc40017110101010100000000000000000000000001000203ffda0008010201013f01df4b7d27a5b5b6\
        b2b7ffc40014100100000000000000000000000000000030ffda0008010100063f027fffc400151001010000\
        0000000000000000000000000001ffda0008010100013f218c6318c6318c6318c63fffda000c030100020003\
        00000010926ce08fdfffc40014110100000000000000000000000000000020ffda0008010301013f104a800f\
        ffc40017110100030000000000000000000000000010001121ffda0008010201013f103f776bd3ffc4001510\
        010100000000000000000000000000000061ffda0008010100013f109a69a69a69a69a69a69a69bfffd9";

    fn bytes(hex: &str) -> Vec<u8> {
        let pairs = hex.as_bytes().as_chunks::<2>().0.iter();
        pairs
            .map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap(), 16).unwrap())
            .collect()
    }
    #[test]
    fn both_kinds_give_the_same_ramp() {
        for photo in [PLAIN, PROGRESSIVE] {
            let (size, rgb) = decode_jpeg(&bytes(photo)).unwrap();
            assert_eq!(size, [40, 24]);
            for (i, texel) in rgb.as_chunks::<3>().0.iter().enumerate() {
                let (x, y) = ((i % 40) as i32, (i / 40) as i32);
                for (value, wanted) in texel.iter().zip([6 * x, 10 * y, 255 - 3 * x]) {
                    assert!((i32::from(*value) - wanted).abs() < 24, "{x} {y} {texel:?}");
                }
            }
        }
    }
    #[test]
    fn damaged_photos_are_refused_or_shown_in_part() {
        let photo = bytes(PROGRESSIVE);
        for end in 0..photo.len() {
            let _ = decode_jpeg(&photo[..end]);
        }
        for at in 2..photo.len() {
            for change in [0x01, 0x80, 0xff] {
                let mut photo = photo.clone();
                photo[at] ^= change;
                let _ = decode_jpeg(&photo);
            }
        }
    }
    #[test]
    fn turned_photos_come_upright() {
        let rgb: Vec<u8> = (0..6).flat_map(|v| [v; 3]).collect();
        let first = |turned| upright([3, 2], rgb.clone(), turned);
        assert_eq!(first(1).0, [3, 2]);
        // Taken with the camera on its side: the first row runs down the right edge.
        let (size, turned) = first(6);
        assert_eq!(size, [2, 3]);
        assert_eq!(
            turned.iter().step_by(3).copied().collect::<Vec<_>>(),
            [3, 0, 4, 1, 5, 2]
        );
    }
}
