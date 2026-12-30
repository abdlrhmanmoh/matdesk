//! Finished runs quantized for image files. Encoding and file access belong to the caller,
//! so every front end writes the same samples.
use crate::{Error, Pixels, RgbField, Run, inspect::MAPS, linear_to_srgb, shade};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Gray8,
    /// Big-endian, as PNG stores it.
    Gray16,
    Rgb8,
}

/// Tightly packed row-major samples, with no alpha channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    pub dimensions: [u32; 2],
    pub format: Format,
    pub bytes: Vec<u8>,
}

fn byte(x: f32) -> u8 {
    (x.clamp(0., 1.) * 255.).round() as u8
}
fn gray8(dimensions: [u32; 2], pixels: Pixels<f32>) -> Image {
    Image {
        dimensions,
        format: Format::Gray8,
        bytes: pixels.iter().copied().map(byte).collect(),
    }
}
fn rgb8(field: &RgbField, encode: impl Fn(f32) -> f32) -> Image {
    Image {
        dimensions: field.dimensions(),
        format: Format::Rgb8,
        bytes: field
            .pixels()
            .iter()
            .flat_map(|p| p.map(|x| byte(encode(x))))
            .collect(),
    }
}
fn normal8(field: &RgbField) -> Image {
    rgb8(field, |x| 0.5 + 0.5 * x)
}

/// One evaluated field as it should look: gray as is, linear color with the sRGB
/// transfer, normals mapped from [-1,1] and regions as their preview shades.
pub fn display(run: &Run, name: &str) -> Result<Image, Error> {
    if let Some(f) = run.get(name) {
        Ok(gray8(f.dimensions(), f.pixels()))
    } else if let Some(regions) = run.region(name) {
        let f = regions.preview();
        Ok(gray8(f.dimensions(), f.pixels()))
    } else if let Some(f) = run.color(name) {
        Ok(rgb8(f, linear_to_srgb))
    } else {
        run.normal(name).map(normal8).ok_or(Error::InvalidParameter(
            "expected a gray, color, normal or region field; render a path through stroke or a layout through splatter",
        ))
    }
}

/// Packed data channels: linear color without a transfer function.
pub fn data(run: &Run, name: &str) -> Result<Image, Error> {
    run.color(name)
        .map(|f| rgb8(f, |x| x))
        .ok_or(Error::InvalidParameter(
            "expected color; use rgb_channels to pack or normal_encode for normals",
        ))
}

/// The six PBR maps of a run and a flat shaded preview.
pub struct Material<'a> {
    base: &'a RgbField,
    normal: &'a RgbField,
    ao: Pixels<'a, f32>,
    roughness: Pixels<'a, f32>,
    metallic: Pixels<'a, f32>,
    height: Pixels<'a, f32>,
}
impl<'a> Material<'a> {
    /// Checks every map, so a caller can refuse a bad material before writing anything.
    pub fn new(run: &'a Run) -> Result<Self, Error> {
        let base = run
            .color("base_color")
            .ok_or(Error::InvalidParameter("expected RGB base_color"))?;
        let normal = run
            .normal("normal")
            .ok_or(Error::InvalidParameter("expected tangent normal"))?;
        let scalar = |name, missing| {
            run.get(name)
                .map(|f| f.pixels())
                .ok_or(Error::InvalidParameter(missing))
        };
        Ok(Self {
            base,
            normal,
            ao: scalar("ao", "expected scalar ao")?,
            roughness: scalar("roughness", "expected scalar roughness")?,
            metallic: scalar("metallic", "expected scalar metallic")?,
            height: scalar("height", "expected scalar height")?,
        })
    }
    /// File stems and samples, quantized one at a time to bound memory.
    pub fn images(&self) -> impl Iterator<Item = (&'static str, Image)> + '_ {
        MAPS.into_iter()
            .chain(["preview"])
            .map(|name| (name, self.image(name)))
    }
    fn image(&self, name: &str) -> Image {
        let gray = |pixels| gray8(self.base.dimensions(), pixels);
        match name {
            "base_color" => rgb8(self.base, linear_to_srgb),
            "normal" => normal8(self.normal),
            "ao" => gray(self.ao),
            "roughness" => gray(self.roughness),
            "metallic" => gray(self.metallic),
            "height" => Image {
                dimensions: self.base.dimensions(),
                format: Format::Gray16,
                bytes: self
                    .height
                    .iter()
                    .flat_map(|x| ((x.clamp(0., 1.) * 65535.).round() as u16).to_be_bytes())
                    .collect(),
            },
            _ => self.preview(),
        }
    }
    fn preview(&self) -> Image {
        let normals = self.normal.pixels();
        Image {
            dimensions: self.base.dimensions(),
            format: Format::Rgb8,
            bytes: self
                .base
                .pixels()
                .iter()
                .enumerate()
                .flat_map(|(i, &c)| {
                    let lit = shade(
                        c,
                        normals[i],
                        self.ao[i],
                        self.roughness[i],
                        self.metallic[i],
                    );
                    lit.map(|x| byte(linear_to_srgb(x)))
                })
                .collect(),
        }
    }
}
