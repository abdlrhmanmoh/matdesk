//! Finished runs quantized for image files. Encoding and file access belong to the caller,
//! so every front end writes the same samples.
use crate::{
    Depth, Error, Pixels, RgbField, Run, Session, Surface, inspect::MAPS, json, linear_to_srgb,
    shade,
};

use std::collections::BTreeMap;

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

/// Bit depths to save with. What is chosen here wins over what the graph sets with
/// `bits=`, and that wins over the usual depth: 16 for height, 8 for everything else.
#[derive(Debug, Clone, Default)]
pub struct Depths {
    /// For all files.
    pub every: Option<Depth>,
    /// For single files by name, before `every`.
    pub named: BTreeMap<String, Depth>,
    /// Save normals with 16 bits where nothing else is said.
    pub fine_normals: bool,
}
impl Depths {
    /// `own` is the depth that the graph sets. PNG ends at 16 bits, so 32 becomes 16.
    pub fn of(&self, name: &str, own: Option<Depth>) -> Depth {
        let usual = match name {
            "height" => Depth::Sixteen,
            "normal" if self.fine_normals => Depth::Sixteen,
            _ => Depth::Eight,
        };
        let chosen = self.named.get(name).copied().or(self.every).or(own);
        chosen.unwrap_or(usual).in_file()
    }
}

/// Samples at a depth of 8 or 16 bits.
fn store(
    dimensions: [u32; 2],
    rgb: bool,
    depth: Depth,
    samples: impl Iterator<Item = f32>,
) -> Image {
    let deep = depth.in_file() == Depth::Sixteen;
    let levels = samples.map(|x| depth.level(x));
    Image {
        dimensions,
        format: match (rgb, deep) {
            (false, false) => Format::Gray8,
            (false, true) => Format::Gray16,
            (true, false) => Format::Rgb8,
            (true, true) => Format::Rgb16,
        },
        bytes: if deep {
            levels.flat_map(u16::to_be_bytes).collect()
        } else {
            levels.map(|v| v as u8).collect()
        },
    }
}
fn byte(x: f32) -> u8 {
    Depth::Eight.level(x) as u8
}
fn gray(dimensions: [u32; 2], pixels: Pixels<f32>, depth: Depth) -> Image {
    store(dimensions, false, depth, pixels.iter().copied())
}
fn rgb(field: &RgbField, depth: Depth, encode: impl Fn(f32) -> f32) -> Image {
    let samples = field.pixels().iter().flatten().map(|x| encode(*x));
    store(field.dimensions(), true, depth, samples)
}
fn signed(x: f32) -> f32 {
    0.5 + 0.5 * x
}

/// One evaluated field to look at, with 8 bits: gray as is, linear color with the sRGB
/// transfer, normals mapped from [-1,1] and regions as their preview shades.
pub fn display(run: &Run, name: &str) -> Result<Image, Error> {
    field(run, name, Depth::Eight)
}
/// Like [`display`], with the samples of a file of that depth.
pub fn field(run: &Run, name: &str, depth: Depth) -> Result<Image, Error> {
    if let Some(f) = run.get(name) {
        Ok(gray(f.dimensions(), f.pixels(), depth))
    } else if let Some(regions) = run.region(name) {
        let f = regions.preview();
        Ok(gray(f.dimensions(), f.pixels(), depth))
    } else if let Some(f) = run.color(name) {
        Ok(rgb(f, depth, linear_to_srgb))
    } else {
        run.normal(name).map(|f| rgb(f, depth, signed)).ok_or(Error::InvalidParameter(
            "expected a gray, color, normal or region field; render a path through stroke or a layout through splatter",
        ))
    }
}

/// Packed data channels: linear color without a transfer function.
pub fn data(run: &Run, name: &str, depth: Depth) -> Result<Image, Error> {
    run.color(name)
        .map(|f| rgb(f, depth, |x| x))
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
    /// Depths that the graph sets itself.
    own: BTreeMap<&'static str, Depth>,
    depths: Depths,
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
            own: (MAPS.into_iter().chain(OPTIONAL_MAPS))
                .filter_map(|name| Some((name, run.depth(name)?)))
                .collect(),
            depths: Depths::default(),
        })
    }
    /// Save with other depths than those of the graph.
    pub fn with_depths(mut self, depths: Depths) -> Self {
        self.depths = depths;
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
        let depth = self.depths.of(name, self.own.get(name).copied());
        let gray = |pixels| gray(self.base.dimensions(), pixels, depth);
        match name {
            "base_color" => rgb(self.base, depth, linear_to_srgb),
            "normal" => rgb(self.normal, depth, signed),
            "ao" => gray(self.ao),
            "roughness" => gray(self.roughness),
            "metallic" => gray(self.metallic),
            "height" => gray(self.height),
            "opacity" => gray(self.opacity.expect("listed map")),
            "emissive" => rgb(self.emissive.expect("listed map"), depth, linear_to_srgb),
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
    pub fn manifest(&self, width: u32, height: u32, depths: &Depths) -> String {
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
            let color = match name {
                "base_color" | "emissive" => "srgb",
                _ => "linear",
            };
            let bits = depths.of(name, self.graph().depth(name)).bits();
            out.push_str(&format!(
                "\n{{\"name\":\"{name}\",\"file\":\"{name}.png\",\"color\":\"{color}\",\"bits\":{bits}}}"
            ));
        });
        out.push_str("}\n");
        out
    }
}
