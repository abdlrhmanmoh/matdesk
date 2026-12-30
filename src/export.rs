//! Finished runs quantized for image files. Encoding and file access belong to the caller,
//! so every front end writes the same samples.
use crate::{
    Error, Pixels, RgbField, Run, Session, Surface, inspect::MAPS, json, linear_to_srgb, shade,
};

/// Maps a graph may add to the six in [`MAPS`] by declaring an `out` of that name.
pub const OPTIONAL_MAPS: [&str; 3] = ["opacity", "emissive", "subsurface"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Gray8,
    /// Big-endian, as PNG stores it.
    Gray16,
    Rgb8,
    /// Big-endian, as PNG stores it.
    Rgb16,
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
fn deep(x: f32) -> [u8; 2] {
    ((x.clamp(0., 1.) * 65535.).round() as u16).to_be_bytes()
}
fn normal8(field: &RgbField) -> Image {
    rgb8(field, |x| 0.5 + 0.5 * x)
}
fn deep_normal(field: &RgbField) -> Image {
    Image {
        dimensions: field.dimensions(),
        format: Format::Rgb16,
        bytes: field
            .pixels()
            .iter()
            .flatten()
            .flat_map(|x| deep(0.5 + 0.5 * x))
            .collect(),
    }
}
/// A normal with 16 bits per channel. Smooth relief needs them: under a sharp highlight
/// the steps of an 8-bit normal show as blotches.
pub fn normal16(run: &Run, name: &str) -> Result<Image, Error> {
    run.normal(name)
        .map(deep_normal)
        .ok_or(Error::InvalidParameter("expected tangent normal"))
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

/// The PBR maps of a run and a flat shaded preview.
pub struct Material<'a> {
    base: &'a RgbField,
    normal: &'a RgbField,
    ao: Pixels<'a, f32>,
    roughness: Pixels<'a, f32>,
    metallic: Pixels<'a, f32>,
    height: Pixels<'a, f32>,
    opacity: Option<Pixels<'a, f32>>,
    emissive: Option<&'a RgbField>,
    subsurface: Option<Pixels<'a, f32>>,
    normal16: bool,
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
        let optional = |name, wrong| match run.contains(name) {
            true => scalar(name, wrong).map(Some),
            false => Ok(None),
        };
        let emissive = run.color("emissive");
        if run.contains("emissive") && emissive.is_none() {
            return Err(Error::InvalidParameter("expected RGB emissive"));
        }
        Ok(Self {
            opacity: optional("opacity", "expected scalar opacity")?,
            subsurface: optional("subsurface", "expected scalar subsurface")?,
            emissive,
            base,
            normal,
            ao: scalar("ao", "expected scalar ao")?,
            roughness: scalar("roughness", "expected scalar roughness")?,
            metallic: scalar("metallic", "expected scalar metallic")?,
            height: scalar("height", "expected scalar height")?,
            normal16: false,
        })
    }
    /// Write the normal map with 16 bits per channel instead of 8.
    pub fn with_normal16(mut self, on: bool) -> Self {
        self.normal16 = on;
        self
    }
    /// File stems and samples, quantized one at a time to bound memory.
    pub fn images(&self) -> impl Iterator<Item = (&'static str, Image)> + '_ {
        let present = [
            self.opacity.is_some(),
            self.emissive.is_some(),
            self.subsurface.is_some(),
        ];
        let extra = OPTIONAL_MAPS.into_iter().zip(present);
        MAPS.into_iter()
            .chain(extra.filter(|(_, present)| *present).map(|(name, _)| name))
            .chain(["preview"])
            .map(|name| (name, self.image(name)))
    }
    fn image(&self, name: &str) -> Image {
        let gray = |pixels| gray8(self.base.dimensions(), pixels);
        match name {
            "base_color" => rgb8(self.base, linear_to_srgb),
            "normal" if self.normal16 => deep_normal(self.normal),
            "normal" => normal8(self.normal),
            "ao" => gray(self.ao),
            "roughness" => gray(self.roughness),
            "metallic" => gray(self.metallic),
            "height" => Image {
                dimensions: self.base.dimensions(),
                format: Format::Gray16,
                bytes: self.height.iter().flat_map(|x| deep(*x)).collect(),
            },
            "opacity" => gray(self.opacity.expect("listed map")),
            "emissive" => rgb8(self.emissive.expect("listed map"), linear_to_srgb),
            "subsurface" => gray(self.subsurface.expect("listed map")),
            _ => self.preview(),
        }
    }
    /// The tile seen straight on under one light.
    pub fn preview(&self) -> Image {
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
                    let glow = self.emissive.map_or([0.; 3], |f| f.pixels()[i]);
                    let cover = self.opacity.map_or(1., |o| o[i].clamp(0., 1.));
                    std::array::from_fn::<_, 3, _>(|j| {
                        byte(linear_to_srgb(show(lit[j], glow[j], cover)))
                    })
                })
                .collect(),
        }
    }
}

/// Light leaving a texel, over a neutral backdrop where it is transparent.
pub(crate) fn show(lit: f32, glow: f32, cover: f32) -> f32 {
    const BACKDROP: f32 = 0.18;
    if cover == 1. {
        return lit + glow;
    }
    (lit + glow) * cover + BACKDROP * (1. - cover)
}

impl Session {
    /// The six required maps and those of [`OPTIONAL_MAPS`] that the document declares.
    pub fn maps(&self) -> Vec<&'static str> {
        let outputs = self.definition().outputs();
        let extra = OPTIONAL_MAPS
            .into_iter()
            .filter(|name| outputs.iter().any(|out| out == name));
        MAPS.into_iter().chain(extra).collect()
    }
    /// What an importer needs to know about an export: `material.json` next to the maps.
    pub fn manifest(&self, width: u32, height: u32, normal16: bool) -> String {
        let definition = self.definition();
        let mut out = String::from("{\"format\":1,\"name\":");
        json::optional(
            &mut out,
            definition.named().then_some(definition.name.as_str()),
        );
        out.push_str(&format!(",\"pixels\":[{width},{height}],\"surface\":"));
        Surface::write_json(self.surface(), &mut out);
        out.push_str(",\"normal\":\"y_up\",\"parameters\":{");
        for (i, p) in self.parameters().iter().enumerate() {
            out.push_str(if i == 0 { "" } else { "," });
            json::string(&mut out, &p.name);
            out.push(':');
            json::string(&mut out, &p.default);
        }
        out.push_str("},\"maps\":");
        json::array(&mut out, self.maps(), |out, name| {
            let (color, bits) = match name {
                "base_color" | "emissive" => ("srgb", 8),
                "height" => ("linear", 16),
                "normal" if normal16 => ("linear", 16),
                _ => ("linear", 8),
            };
            out.push_str(&format!(
                "\n{{\"name\":\"{name}\",\"file\":\"{name}.png\",\"color\":\"{color}\",\"bits\":{bits}}}"
            ));
        });
        out.push_str("}\n");
        out
    }
}
