//! Display-only comparisons and root-file watching. Never publish a partial frame.
use crate::{Options, Result, Session, diagnostic, png, render};
use ::png::{BitDepth, ColorType, Decoder, Transformations};
use std::{fs, io::BufReader, path::Path, time::Duration};

pub fn execute(args: &[String], opts: &Options) -> Result<()> {
    let mut session = Session::default();
    if !opts.watch {
        return render(args, opts, &mut session);
    }
    let file = args
        .first()
        .filter(|s| *s != "-" && !s.starts_with("--"))
        .ok_or("--watch requires a graph file")?;
    let stamp = || fs::metadata(file).and_then(|m| m.modified()).ok();
    let mut last = stamp();
    render(args, opts, &mut session)?;
    loop {
        std::thread::sleep(Duration::from_millis(250));
        let next = stamp();
        if next != last {
            last = next;
            if let Err(error) = render(args, opts, &mut session) {
                diagnostic(error, opts.error_format)
            }
        }
    }
}

pub fn publish(path: &str, opts: &Options, write: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let path = Path::new(path);
    if !opts.watch && opts.compare.is_none() {
        return write(path);
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::File::create_new(&tmp)?;
    let result = (|| {
        write(&tmp)?;
        if let Some(reference) = &opts.compare {
            pair(&tmp, Path::new(reference), opts.crop)?;
        }
        fs::rename(&tmp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

struct Image {
    w: usize,
    h: usize,
    rgb: Vec<u8>,
}
impl Image {
    fn read(path: &Path) -> Result<Self> {
        let mut decoder = Decoder::new(BufReader::new(fs::File::open(path)?));
        decoder.set_transformations(Transformations::normalize_to_color8());
        let mut reader = decoder.read_info()?;
        let (w, h) = reader.info().size();
        if w > 8192 || h > 8192 || reader.info().animation_control.is_some() {
            return Err("expected still PNG up to 8192 per axis".into());
        }
        let mut buf = vec![0; reader.output_buffer_size().ok_or("image too large")?];
        let info = reader.next_frame(&mut buf)?;
        let rgb = match info.color_type {
            ColorType::Rgb => buf,
            ColorType::Grayscale => buf.into_iter().flat_map(|v| [v; 3]).collect(),
            _ => return Err("expected opaque grayscale or RGB reference".into()),
        };
        Ok(Self {
            w: w as usize,
            h: h as usize,
            rgb,
        })
    }
}

fn pair(path: &Path, reference: &Path, crop: Option<[u32; 4]>) -> Result<()> {
    let new = Image::read(path)?;
    let reference = Image::read(reference)?;
    let [x, y, w, h] = crop
        .map(|a| a.map(|n| n as usize))
        .unwrap_or([0, 0, new.w, new.h]);
    if w == 0 || h == 0 || x > new.w || y > new.h || w > new.w - x || h > new.h - y {
        return Err("crop outside render".into());
    }
    let panel = w.max(15);
    let stride = 2 * panel + 1;
    let mut pixels = vec![32; 3 * stride * (h + 9)];
    // Three-bit rows: NEW and REF.
    let labels = [
        [5, 7, 7, 7, 5, 7, 4, 6, 4, 7, 5, 5, 7, 7, 5],
        [6, 5, 6, 5, 5, 7, 4, 6, 4, 7, 7, 4, 6, 4, 4],
    ];
    for (side, img) in [&new, &reference].into_iter().enumerate() {
        let origin = side * (panel + 1);
        for (i, bits) in labels[side].iter().enumerate() {
            for j in 0..3 {
                if bits & (4 >> j) != 0 {
                    let k = 3 * ((2 + i % 5) * stride + origin + 2 + 4 * (i / 5) + j);
                    pixels[k..k + 3].fill(235);
                }
            }
        }
        for row in 0..h {
            let sy = ((y + row) * 2 + 1) * img.h / (new.h * 2);
            for col in 0..w {
                let sx = ((x + col) * 2 + 1) * img.w / (new.w * 2);
                let src = 3 * (sy * img.w + sx);
                let dst = 3 * ((row + 9) * stride + origin + col);
                pixels[dst..dst + 3].copy_from_slice(&img.rgb[src..src + 3]);
            }
        }
    }
    png(
        path,
        [stride as u32, h as u32 + 9],
        ColorType::Rgb,
        BitDepth::Eight,
        pixels,
    )
}
