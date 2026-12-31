//! Pictures that a graph reads from its folder, placed on the tile like a sticker.
use crate::mathlib::Math as _;
use crate::{
    Error, Field, Pixels, Placement, RgbField,
    minify::{Patch, taps},
    parallel,
    pbr::Value,
    srgb_to_linear,
    vector::spread,
};
use std::{
    fmt,
    io::Cursor,
    sync::{Arc, LazyLock},
};

/// Texels of one picture.
const LARGEST: u64 = 1 << 26;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureOutput {
    Color,
    /// Brightness as stored.
    Value,
    /// Opacity, with clean edges around the picture.
    Alpha,
}

/// How a picture that is not as wide as high gets its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PictureFit {
    /// All of it, in its own proportions.
    Whole,
    /// Bent to the shape of the tile.
    Stretch,
}

/// What to do with a picture besides where it goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PictureUse {
    pub fit: PictureFit,
    pub output: PictureOutput,
    /// Read the stored values as sRGB, as pigment is stored.
    pub srgb: bool,
    /// Keep the texels as blocks instead of averaging them.
    pub nearest: bool,
}

/// Decoded samples: values 0..=1 as stored in the file, and opacity if it has any.
#[derive(PartialEq)]
pub struct Picture {
    dims: [u32; 2],
    colors: Vec<[f32; 3]>,
    alpha: Vec<f32>,
    clear: bool,
    digest: u64,
}
impl fmt::Debug for Picture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Picture({:016x})", self.digest)
    }
}

/// Tells pictures apart in the cache.
fn digest(dims: [u32; 2], bytes: &[u8]) -> u64 {
    let start = 0xcbf2_9ce4_8422_2325_u64 ^ u64::from(dims[0]);
    bytes.iter().fold(start, |digest, byte| {
        (digest ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

impl Picture {
    pub(crate) fn decode(data: &[u8]) -> Result<Self, String> {
        if crate::jpeg::is_jpeg(data) {
            let (dims, rgb) = crate::jpeg::decode_jpeg(data)?;
            let texels = rgb.as_chunks::<3>().0.iter();
            return Ok(Self {
                dims,
                clear: false,
                colors: texels.map(|c| c.map(|v| f32::from(v) / 255.)).collect(),
                alpha: vec![1.; rgb.len() / 3],
                digest: digest(dims, &rgb),
            });
        }
        let mut decoder = png::Decoder::new(Cursor::new(data));
        decoder.set_transformations(png::Transformations::EXPAND);
        let mut reader = decoder.read_info().map_err(|e| e.to_string())?;
        let info = reader.info();
        let dims = [info.width, info.height];
        if u64::from(dims[0]) * u64::from(dims[1]) > LARGEST {
            return Err("the picture has over 67 million pixels; make it smaller".into());
        }
        let size = reader
            .output_buffer_size()
            .ok_or("the picture is too large")?;
        let mut buffer = vec![0; size];
        let frame = reader.next_frame(&mut buffer).map_err(|e| e.to_string())?;
        buffer.truncate(frame.buffer_size());
        let samples = frame.color_type.samples();
        let wide = frame.bit_depth == png::BitDepth::Sixteen;
        let value = |i: usize| match wide {
            true => f32::from(u16::from_be_bytes([buffer[2 * i], buffer[2 * i + 1]])) / 65535.,
            false => f32::from(buffer[i]) / 255.,
        };
        let count = dims[0] as usize * dims[1] as usize;
        let mut colors = Vec::with_capacity(count);
        let mut alpha = Vec::with_capacity(count);
        for i in 0..count {
            let at = |j: usize| value(samples * i + j);
            colors.push(match samples {
                1 | 2 => [at(0); 3],
                _ => [at(0), at(1), at(2)],
            });
            alpha.push(match samples {
                2 => at(1),
                4 => at(3),
                _ => 1.,
            });
        }
        Ok(Self {
            dims,
            clear: alpha.iter().any(|&a| a < 1.),
            colors,
            alpha,
            digest: digest(dims, &buffer),
        })
    }
    /// Stands in for a file: a board of 8 by 8 fields, every second one clear.
    pub(crate) fn board() -> Arc<Self> {
        static BOARD: LazyLock<Arc<Picture>> = LazyLock::new(|| {
            let field = |i: usize| [i % 64 / 8, i / 64 / 8];
            Arc::new(Picture {
                dims: [64, 64],
                colors: (0..64 * 64)
                    .map(|i| field(i).map(|x| x as f32 / 7.))
                    .map(|[x, y]| [0.9 - 0.6 * y, 0.3 + 0.4 * x, 0.3 + 0.5 * y])
                    .collect(),
                alpha: (0..64 * 64)
                    .map(|i| ((field(i)[0] + field(i)[1]) % 2) as f32)
                    .collect(),
                clear: true,
                digest: 0,
            })
        });
        BOARD.clone()
    }
    pub fn dimensions(&self) -> [u32; 2] {
        self.dims
    }
    pub(crate) fn has_alpha(&self) -> bool {
        self.clear
    }

    pub(crate) fn render(
        &self,
        place: &Placement,
        plan: PictureUse,
        w: u32,
        h: u32,
    ) -> Result<Value, Error> {
        let paint = self.paint(place, plan, w, h)?;
        let gray = |at: fn(&[f32; 4]) -> f32| {
            Field::new(w, h, paint.iter().map(at).collect()).map(Value::Gray)
        };
        match plan.output {
            PictureOutput::Alpha => gray(|p| p[3]),
            // The brightness that is seen, on black.
            PictureOutput::Value => gray(|p| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]),
            PictureOutput::Color => Ok(Value::Color(RgbField::collected(
                w,
                h,
                spread(paint, [w, h]),
            )?)),
        }
    }

    /// Color times opacity, and opacity.
    fn paint(
        &self,
        place: &Placement,
        plan: PictureUse,
        w: u32,
        h: u32,
    ) -> Result<Vec<[f32; 4]>, Error> {
        let aspect = f64::from(place.aspect);
        let size = f64::from(place.size);
        let [tall, wide] = [self.dims[1], self.dims[0]].map(f64::from);
        // Width and height of the picture in tile heights.
        let side = match plan.fit {
            PictureFit::Stretch => [size * aspect, size],
            PictureFit::Whole => [size * wide / wide.max(tall), size * tall / wide.max(tall)],
        };
        let copies = place.copies.map(f64::from);
        let close = |a: f64, b: f64| (a - b).abs() < 1e-6;
        // Copies that touch on all sides go on into each other.
        let repeats = place.degrees == 0.
            && place.shift == 0.
            && close(side[0] * copies[0], aspect)
            && close(side[1] * copies[1], 1.);
        let linear: Vec<[f32; 3]>;
        let colors = if plan.srgb {
            linear = self.colors.iter().map(|c| c.map(srgb_to_linear)).collect();
            &linear
        } else {
            &self.colors
        };
        let source = (
            Pixels::new(colors, colors.len()),
            Some(Pixels::new(&self.alpha, self.alpha.len())),
        );
        let mut patch = Patch::new(self.dims, source, |c: [f32; 3]| c);
        if repeats {
            patch = patch.repeating();
        }
        let (sin, cos) = crate::scatter::turn(f64::from(place.degrees));
        let texel = [aspect / f64::from(w), 1. / f64::from(h)];
        // One texel of the tile in shares of the picture.
        let step = [
            f64::m_hypot(cos * texel[0], sin * texel[1]) / side[0],
            f64::m_hypot(sin * texel[0], cos * texel[1]) / side[1],
        ];
        let spread = [0, 1].map(|a| step[a] * f64::from(self.dims[a]));
        let (key, rest) = if plan.nearest {
            ([0; 2], [0.; 2])
        } else {
            patch.prepare(spread)?
        };
        let taps = taps(rest, step);
        // How far a picture reaches from its middle, in tiles.
        let reach = [
            (cos.abs() * side[0] + sin.abs() * side[1]) / 2. / aspect + 1. / f64::from(w),
            (sin.abs() * side[0] + cos.abs() * side[1]) / 2. + 1. / f64::from(h),
        ];
        let center = place.center.map(f64::from);
        let shift = f64::from(place.shift);
        let [across, down] = place.copies;
        let row = |r: i64| shift * (r.rem_euclid(i64::from(down)) % 2) as f64;
        let len = (w as usize)
            .checked_mul(h as usize)
            .filter(|&n| n > 0)
            .ok_or(Error::InvalidExtent)?;
        let near = |at: f64, reach: f64| (at - reach).ceil() as i64..=(at + reach).floor() as i64;
        parallel::pixels(
            len,
            |p: &[f32; 4]| p.iter().all(|x| x.is_finite()),
            |i| {
                let x = ((i % w as usize) as f64 + 0.5) / f64::from(w) - center[0];
                let y = ((i / w as usize) as f64 + 0.5) / f64::from(h) - center[1];
                let mut out = [0.; 4];
                if repeats {
                    let uv = [x * copies[0] + 0.5, y * copies[1] + 0.5];
                    let (color, alpha) = self.read(&patch, colors, plan.nearest, key, uv, &taps);
                    return [color[0], color[1], color[2], alpha].map(|x| x as f32);
                }
                for r in near(y * copies[1], reach[1] * copies[1]) {
                    let dy = y - r as f64 / copies[1];
                    let column = x * f64::from(across) - row(r);
                    for c in near(column, reach[0] * copies[0]) {
                        let dx = (column - c as f64) / copies[0] * aspect;
                        let uv = [
                            (cos * dx + sin * dy) / side[0] + 0.5,
                            (cos * dy - sin * dx) / side[1] + 0.5,
                        ];
                        // Clean borders: the share of a texel on this side of each one.
                        let inside = |a: usize| {
                            let far = uv[a].min(1. - uv[a]) / step[a];
                            (far + 0.5).clamp(0., 1.)
                        };
                        let share = inside(0) * inside(1);
                        if share <= 0. {
                            continue;
                        }
                        let (color, alpha) =
                            self.read(&patch, colors, plan.nearest, key, uv, &taps);
                        let keep = 1. - alpha * share;
                        for j in 0..3 {
                            out[j] = out[j] * keep + color[j] * share;
                        }
                        out[3] = out[3] * keep + alpha * share;
                    }
                }
                out.map(|x| x as f32)
            },
        )
    }

    fn read(
        &self,
        patch: &Patch<[f32; 3], 3>,
        colors: &[[f32; 3]],
        nearest: bool,
        key: [u32; 2],
        uv: [f64; 2],
        taps: &[[f64; 2]],
    ) -> ([f64; 3], f64) {
        if !nearest {
            return patch.sample(key, uv, taps);
        }
        let [x, y] = [0, 1].map(|a| {
            let n = i64::from(self.dims[a]);
            (((uv[a].rem_euclid(1.)) * n as f64) as i64).min(n - 1) as usize
        });
        let i = y * self.dims[0] as usize + x;
        let alpha = f64::from(self.alpha[i]);
        (colors[i].map(|c| f64::from(c) * alpha), alpha)
    }
}
