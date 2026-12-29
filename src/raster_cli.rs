//! PNG file handling stays on the CLI side of the graph boundary.
use crate::{Result, byte, png};
use ::png::{BitDepth, ColorType, Decoder};
use matdesk::{Bitmap, BitmapFilter, Run, Session};
use std::{fs::File, io::BufReader, path::Path};

pub struct Binding {
    pub name: String,
    pub mode: String,
    pub filter: String,
    pub path: String,
}
impl Binding {
    pub fn bind(&self, session: &mut Session) -> Result<()> {
        let bitmap = self
            .decode()
            .map_err(|e| format!("bitmap {} ({}): {e}", self.name, self.path))?;
        session.bind_bitmap(&self.name, bitmap)?;
        Ok(())
    }
    fn decode(&self) -> Result<Bitmap> {
        let filter = match self.filter.as_str() {
            "nearest" => BitmapFilter::Nearest,
            "bilinear" => BitmapFilter::Bilinear,
            "bicubic" => BitmapFilter::Bicubic,
            _ => return Err("expected nearest, bilinear or bicubic".into()),
        };
        let mut reader = Decoder::new(BufReader::new(File::open(&self.path)?)).read_info()?;
        let info = reader.info();
        let (w, h) = (info.width, info.height);
        if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
            return Err("dimensions must be 1..=8192".into());
        }
        if info.animation_control.is_some() || info.trns.is_some() {
            return Err("expected opaque still PNG".into());
        }
        let format = (self.mode.as_str(), info.color_type, info.bit_depth);
        match format {
            ("gray", ColorType::Grayscale, BitDepth::Eight | BitDepth::Sixteen)
            | ("linear" | "srgb", ColorType::Rgb, BitDepth::Eight) => (),
            _ => {
                return Err(
                    "expected gray (gray8/16), linear (RGB8) or srgb (RGB8); no alpha".into(),
                );
            }
        }
        let mut buf = vec![0; reader.output_buffer_size().ok_or("image too large")?];
        reader.next_frame(&mut buf)?;
        Ok(match format {
            ("gray", _, BitDepth::Sixteen) => {
                let data: Vec<_> = buf
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .copied()
                    .map(u16::from_be_bytes)
                    .collect();
                Bitmap::gray16(w, h, &data, filter)?
            }
            ("gray", _, _) => Bitmap::gray8(w, h, &buf, filter)?,
            _ => Bitmap::rgb8(w, h, &buf, self.mode == "srgb", filter)?,
        })
    }
}

pub fn data(run: &Run, name: &str, path: &Path) -> Result<()> {
    let rgb = run
        .color(name)
        .ok_or("--data expects Color; use rgb_channels to pack or normal_encode for normals")?;
    png(
        path,
        rgb.dimensions(),
        ColorType::Rgb,
        BitDepth::Eight,
        rgb.pixels().iter().flat_map(|p| p.map(byte)).collect(),
    )
}
