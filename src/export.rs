//! Finished runs quantized for image files. Encoding and file access belong to the caller,
//! so every front end writes the same samples.
use crate::{Depth, Error, Pixels, RgbField, Run, Session, inspect::MAPS, linear_to_srgb};
use crate::{
    Light, Lighting,
    layers::{Body, COAT_ROUGH, FILM, Layers, SHEEN_ROUGH},
    pbr::{More, shade_glass},
    studio::{self, Glass, Grain},
};

use std::collections::BTreeMap;

mod layout;
mod sprite;
pub use layout::{File, Layout, Pack, Request, Target};
pub use sprite::{Ground, Sprite};

/// Maps a graph may add to the six in [`MAPS`] by declaring an `out` of that name.
///
/// `anisotropy` is how far highlights are drawn out, from 0 to 1, and `anisotropy_rotation`
/// which way: a share of a full turn from U towards the top of the tile. Both are what the
/// Principled BSDF of Blender takes under those names.
///
/// `coat_weight` and `coat_roughness` are a clear, smooth layer over everything else,
/// `sheen_weight`, `sheen_roughness` and `sheen_color` the fibers of cloth and suede.
/// `film_weight`, `film_thickness` in micrometers and `film_normal` are a thin film or fine
/// plates whose color comes from light that meets itself: oil, tempered steel, labradorite.
pub const OPTIONAL_MAPS: [&str; 14] = [
    "opacity",
    "emissive",
    "subsurface",
    "transmission",
    "anisotropy",
    "anisotropy_rotation",
    "coat_weight",
    "coat_roughness",
    "sheen_weight",
    "sheen_roughness",
    "sheen_color",
    "film_weight",
    "film_thickness",
    "film_normal",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Gray8,
    /// Big-endian, as PNG stores it.
    Gray16,
    Rgb8,
    /// Big-endian, as PNG stores it.
    Rgb16,
    Rgba8,
    /// Big-endian, as PNG stores it.
    Rgba16,
}

/// Tightly packed row-major samples.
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

/// Bytes of a picture whose texels are worked out apart from each other. Those of texel
/// `i` go where `at` is told to put them.
fn painted(texels: usize, bytes: usize, at: impl Fn(usize, &mut [u8]) + Sync) -> Vec<u8> {
    let mut out = vec![0; texels * bytes];
    let done = crate::parallel::rows(&mut out, bytes, 1 << 16, |first, part| {
        for (i, texel) in part.chunks_exact_mut(bytes).enumerate() {
            at(first + i, texel);
        }
        Ok(())
    });
    done.expect("painting cannot fail");
    out
}

/// Samples in 0..1 at a depth of 8 or 16 bits.
fn encode(
    dimensions: [u32; 2],
    channels: usize,
    depth: Depth,
    samples: impl Iterator<Item = f32>,
) -> Image {
    let levels = samples.map(|x| depth.level(x));
    let format = Format::of(channels, depth);
    Image {
        dimensions,
        format,
        bytes: if format.bits() == 16 {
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
    encode(dimensions, 1, depth, pixels.iter().copied())
}
fn rgb(field: &RgbField, depth: Depth, curve: impl Fn(f32) -> f32 + Sync) -> Image {
    let pixels = field.pixels();
    let format = Format::of(3, depth);
    let wide = format.bits() == 16;
    let bytes = painted(pixels.len(), if wide { 6 } else { 3 }, |i, out| {
        let levels = pixels[i].map(|x| depth.level(curve(x)));
        if wide {
            out.copy_from_slice(levels.map(u16::to_be_bytes).as_flattened());
        } else {
            out.copy_from_slice(&levels.map(|v| v as u8));
        }
    });
    Image {
        dimensions: field.dimensions(),
        format,
        bytes,
    }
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
    transmission: Option<Pixels<'a, f32>>,
    anisotropy: Option<Pixels<'a, f32>>,
    rotation: Option<Pixels<'a, f32>>,
    /// Weight and roughness.
    coat: [Option<Pixels<'a, f32>>; 2],
    sheen: [Option<Pixels<'a, f32>>; 2],
    sheen_color: Option<&'a RgbField>,
    /// Weight and thickness, and which way it lies.
    film: [Option<Pixels<'a, f32>>; 2],
    film_normal: Option<&'a RgbField>,
    ior: f32,
    body: Body,
    light: Lighting,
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
        let sheen_color = run.color("sheen_color");
        if run.contains("sheen_color") && sheen_color.is_none() {
            return Err(Error::InvalidParameter("expected RGB sheen_color"));
        }
        let film_normal = run.normal("film_normal");
        if run.contains("film_normal") && film_normal.is_none() {
            return Err(Error::InvalidParameter("expected tangent film_normal"));
        }
        Ok(Self {
            opacity: optional("opacity", "expected scalar opacity")?,
            subsurface: optional("subsurface", "expected scalar subsurface")?,
            transmission: optional("transmission", "expected scalar transmission")?,
            anisotropy: optional("anisotropy", "expected scalar anisotropy")?,
            rotation: optional("anisotropy_rotation", "expected scalar anisotropy_rotation")?,
            coat: [
                optional("coat_weight", "expected scalar coat_weight")?,
                optional("coat_roughness", "expected scalar coat_roughness")?,
            ],
            sheen: [
                optional("sheen_weight", "expected scalar sheen_weight")?,
                optional("sheen_roughness", "expected scalar sheen_roughness")?,
            ],
            sheen_color,
            film: [
                optional("film_weight", "expected scalar film_weight")?,
                optional("film_thickness", "expected scalar film_thickness")?,
            ],
            film_normal,
            ior: 1.5,
            body: Body::new(crate::Volume::default()),
            light: Light::Front.into(),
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
    /// Where the light comes from. `Light::Behind` shows glass as a window by day.
    pub fn with_light(mut self, light: impl Into<Lighting>) -> Self {
        self.light = light.into();
        self
    }
    /// Refractive index where `transmission` lets light through; 1.5 is window glass.
    pub fn with_ior(mut self, ior: f64) -> Self {
        self.ior = ior as f32;
        self
    }
    /// The refractive index, and how far light comes through where there is `subsurface`.
    pub fn with_volume(mut self, volume: crate::Volume) -> Self {
        self.body = Body::new(volume);
        self.with_ior(volume.ior)
    }
    /// File stems and samples, quantized one at a time to bound memory.
    pub fn images(&self) -> impl Iterator<Item = (&'static str, Image)> + '_ {
        let present = [
            self.opacity.is_some(),
            self.emissive.is_some(),
            self.subsurface.is_some(),
            self.transmission.is_some(),
            self.anisotropy.is_some(),
            self.rotation.is_some(),
            self.coat[0].is_some(),
            self.coat[1].is_some(),
            self.sheen[0].is_some(),
            self.sheen[1].is_some(),
            self.sheen_color.is_some(),
            self.film[0].is_some(),
            self.film[1].is_some(),
            self.film_normal.is_some(),
        ];
        let extra = OPTIONAL_MAPS.into_iter().zip(present);
        MAPS.into_iter()
            .chain(extra.filter(|(_, present)| *present).map(|(name, _)| name))
            .chain(["preview"])
            .map(|name| (name, self.image(name)))
    }
    /// What lies on a texel, if anything does.
    fn layers(&self, i: usize) -> Option<Layers> {
        if self.coat[0].is_none() && self.sheen[0].is_none() && self.film[0].is_none() {
            return None;
        }
        let at = |f: Option<Pixels<f32>>, none| f.map_or(none, |f| f[i]);
        Layers::new(
            [at(self.coat[0], 0.), at(self.coat[1], COAT_ROUGH)],
            [at(self.sheen[0], 0.), at(self.sheen[1], SHEEN_ROUGH)],
            self.sheen_color.map_or([1.; 3], |f| f.pixels()[i]),
            [at(self.film[0], 0.), at(self.film[1], FILM)],
        )
    }
    fn image(&self, name: &str) -> Image {
        match name {
            "preview" => self.preview(),
            name => self.map(name, self.depths.of(name, self.own.get(name).copied())),
        }
    }
    fn map(&self, name: &str, depth: Depth) -> Image {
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
            "transmission" => gray(self.transmission.expect("listed map")),
            "anisotropy" => gray(self.anisotropy.expect("listed map")),
            "anisotropy_rotation" => gray(self.rotation.expect("listed map")),
            "coat_weight" => gray(self.coat[0].expect("listed map")),
            "coat_roughness" => gray(self.coat[1].expect("listed map")),
            "sheen_weight" => gray(self.sheen[0].expect("listed map")),
            "sheen_roughness" => gray(self.sheen[1].expect("listed map")),
            "film_weight" => gray(self.film[0].expect("listed map")),
            "film_thickness" => gray(self.film[1].expect("listed map")),
            "film_normal" => rgb(self.film_normal.expect("listed map"), depth, signed),
            "sheen_color" => rgb(self.sheen_color.expect("listed map"), depth, linear_to_srgb),
            _ => unreachable!("not a map"),
        }
    }
    /// The preview with a bright sky behind, for glass.
    pub fn backlit(&self) -> Image {
        self.lit(Light::Behind.into())
    }
    /// The tile seen straight on under one light.
    pub fn preview(&self) -> Image {
        self.lit(self.light)
    }
    fn lit(&self, light: Lighting) -> Image {
        let (base, normals) = (self.base.pixels(), self.normal.pixels());
        let [w, h] = self.base.dimensions().map(|n| n as usize);
        Image {
            dimensions: self.base.dimensions(),
            format: Format::Rgb8,
            bytes: painted(w * h, 3, |i, out| {
                let (c, n, roughness) = (base[i], normals[i], self.roughness[i]);
                let glass = self.transmission.map(|f| Glass {
                    clear: f[i].clamp(0., 1.),
                    ior: self.ior,
                    behind: {
                        // The board repeats with the tile.
                        let at = [i % w, i / w];
                        let shift = studio::bend(n, [0., 0., 1.], self.ior);
                        let u = (at[0] as f32 + 0.5) / w as f32 + 0.2 * shift[0];
                        let v = (at[1] as f32 + 0.5) / h as f32 - 0.2 * shift[1];
                        light.light.backdrop([u, v], roughness.clamp(0., 1.))
                    },
                });
                let kinds = [roughness, self.metallic[i]];
                let turns = self.rotation.map_or(0., |f| f[i]);
                let grain = self.anisotropy.and_then(|f| Grain::new(f[i], turns));
                let more = More {
                    grain,
                    glass,
                    layers: self.layers(i),
                    film: self.film_normal.map_or(n, |f| f.pixels()[i]),
                    passed: self.subsurface.map(|f| self.body.passed(f[i], c)),
                };
                let lit = shade_glass(c, n, self.ao[i], kinds, more, light);
                let glow = light.glow(self.emissive.map_or([0.; 3], |f| f.pixels()[i]));
                let cover = self.opacity.map_or(1., |o| o[i].clamp(0., 1.));
                for (j, out) in out.iter_mut().enumerate() {
                    *out = byte(linear_to_srgb(show(lit[j], glow[j], cover)));
                }
            }),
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
}
