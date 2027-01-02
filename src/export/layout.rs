//! Which files an export writes: the maps as they are, or what one engine reads.
use super::{Depths, Format, Image, Material, OPTIONAL_MAPS, Sprite, encode};
use crate::layers::{COAT_ROUGH, SHEEN_ROUGH};
use crate::mathlib::Math as _;
use crate::{Pixels, Run, Session, inspect::MAPS, json, linear_to_srgb};

/// Programs differ in file names, in what shares a picture, in which way green points in a
/// normal map and in whether they want roughness or its opposite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Target {
    /// One file per map under its own name. Fits Blender and most renderers.
    #[default]
    Maps,
    /// glTF files.
    Gltf,
    Godot,
    Unreal,
    /// One mask map that HDRP, URP and the built-in pipeline all read.
    Unity,
    /// The older workflow: diffuse, specular and glossiness.
    SpecGloss,
}
impl Target {
    pub const NAMES: [&str; 6] = ["blender", "gltf", "godot", "unreal", "unity", "specgloss"];

    pub fn parse(name: &str) -> Option<Self> {
        let i = Self::NAMES.iter().position(|n| *n == name)?;
        Some(
            [
                Self::Maps,
                Self::Gltf,
                Self::Godot,
                Self::Unreal,
                Self::Unity,
                Self::SpecGloss,
            ][i],
        )
    }
    fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }
    /// File stem for a role such as `base_color` or `orm`.
    fn stem(self, material: &str, role: &str) -> String {
        let other = match (self, role) {
            (Self::Maps, _) => return role.into(),
            (Self::Unreal, "base_color") => "BC",
            (Self::Unreal, "normal") => "N",
            (Self::Unreal, "orm") => "ORM",
            (Self::Unreal, "height") => "H",
            (Self::Unreal, "emissive") => "E",
            (Self::Unreal, "opacity") => "O",
            (Self::Unreal, "subsurface") => "SSS",
            (Self::Unreal, "transmission") => "Transmission",
            (Self::Unreal, "coat_weight") => "ClearCoat",
            (Self::Unreal, "coat_roughness") => "ClearCoatRoughness",
            (Self::Unreal, "sheen_weight") => "Sheen",
            (Self::Unreal, "sheen_roughness") => "SheenRoughness",
            (Self::Unreal, "sheen_color") => "SheenColor",
            (Self::Unreal, "film_weight") => "Film",
            (Self::Unreal, "film_thickness") => "FilmThickness",
            (Self::Unreal, "film_normal") => "FilmNormal",
            (Self::Unreal, "anisotropy") => "Anisotropy",
            (Self::Unreal, "anisotropy_rotation") => "AnisotropyRotation",
            (Self::Unity, "base_color") => "BaseMap",
            (Self::Unity, "normal") => "NormalMap",
            (Self::Unity, "mask") => "MaskMap",
            (Self::Unity, "height") => "HeightMap",
            (Self::Unity, "emissive") => "EmissionMap",
            (Self::Gltf, "base_color") => "baseColor",
            (Self::Gltf, "orm") => "occlusionRoughnessMetallic",
            (Self::Godot, "base_color") => "albedo",
            (Self::Godot, "emissive") => "emission",
            _ => role,
        };
        match self {
            Self::Unreal => format!("T_{material}_{other}"),
            _ => format!("{material}_{other}"),
        }
    }
}

/// Where one channel comes from.
#[derive(Debug, Clone, PartialEq)]
enum Channel {
    /// A gray map or step, or one minus it.
    Step { name: String, invert: bool },
    /// The same value everywhere.
    Level(f32),
}
impl Channel {
    fn parse(text: &str) -> Option<Self> {
        if let Ok(level) = text.parse() {
            return (0. ..=1.).contains(&level).then_some(Self::Level(level));
        }
        let (name, invert) = match text.strip_prefix("1-") {
            Some(name) => (name, true),
            None => (text, false),
        };
        let name = name.trim();
        name.split('.').all(word).then(|| Self::Step {
            name: name.into(),
            invert,
        })
    }
}
impl std::fmt::Display for Channel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Step { name, invert } => write!(f, "{}{name}", if *invert { "1-" } else { "" }),
            Self::Level(x) => write!(f, "{x}"),
        }
    }
}

fn word(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Gray results in the channels of one picture, without a color curve.
#[derive(Debug, Clone, PartialEq)]
pub struct Pack {
    /// File stem.
    pub name: String,
    channels: Vec<Channel>,
}
impl Pack {
    /// `orm` puts ao, roughness and metallic into red, green and blue. `name=a,b,c` or
    /// `name=a,b,c,d` chooses freely from maps, steps, `1-step` and numbers.
    pub fn parse(text: &str) -> Result<Self, String> {
        let (name, list) = match text.split_once('=') {
            None if text == "orm" => (text, "ao,roughness,metallic"),
            None => {
                return Err(format!(
                    "unknown pack {text}; use orm, or name=red,green,blue such as mask=height,0,1-roughness"
                ));
            }
            Some(parts) => parts,
        };
        if !word(name) {
            return Err(format!("pack {name:?}: a name has letters, digits and _"));
        }
        if name == "preview" || MAPS.iter().chain(&OPTIONAL_MAPS).any(|m| *m == name) {
            return Err(format!("pack {name}: that is the name of another file"));
        }
        let channels: Option<Vec<_>> = list.split(',').map(|c| Channel::parse(c.trim())).collect();
        let channels = channels.ok_or_else(|| {
            format!(
                "pack {name}: a channel is a map or step, 1- and its name, or a number from 0 to 1"
            )
        })?;
        if !(3..=4).contains(&channels.len()) {
            return Err(format!(
                "pack {name}: name three channels, or four with alpha, such as {name}=ao,roughness,metallic"
            ));
        }
        Ok(Self {
            name: name.into(),
            channels,
        })
    }
    /// Results that have to be evaluated for it.
    pub fn sources(&self) -> impl Iterator<Item = &str> {
        self.channels.iter().filter_map(|c| match c {
            Channel::Step { name, .. } => Some(name.as_str()),
            Channel::Level(_) => None,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Content {
    /// A map as it is.
    Map(&'static str),
    /// Base color with opacity in alpha.
    Cutout,
    /// Normal with green pointing down.
    NormalDown,
    FilmDown,
    Glossiness,
    Diffuse,
    Specular,
    /// Direction in red and green and strength in blue, as KHR_materials_anisotropy.
    Anisotropy,
    /// Color times weight, and roughness in alpha, as KHR_materials_sheen.
    Sheen,
    Packed(Vec<Channel>),
    /// Color with opacity in alpha, from a graph that may be no material.
    Sprite {
        premultiplied: bool,
    },
}

/// One file of an export.
#[derive(Debug, Clone, PartialEq)]
pub struct File {
    /// What it is, whatever the file is called: `base_color`, `orm`, `glossiness`. Bit
    /// depths are chosen by this name.
    pub role: String,
    /// File name without `.png`.
    pub stem: String,
    content: Content,
}
impl File {
    fn color(&self) -> &'static str {
        match self.content {
            Content::Map("base_color" | "emissive" | "sheen_color")
            | Content::Sheen
            | Content::Cutout
            | Content::Diffuse
            | Content::Specular
            | Content::Sprite { .. } => "srgb",
            _ => "linear",
        }
    }
    /// Whether a program should read it as color, with the sRGB curve.
    pub fn is_color(&self) -> bool {
        self.color() == "srgb"
    }
    /// The map whose own depth counts for this file.
    fn origin(&self) -> &str {
        match &self.content {
            Content::Map(name) => name,
            Content::Cutout | Content::Diffuse | Content::Specular | Content::Sprite { .. } => {
                "base_color"
            }
            Content::NormalDown => "normal",
            Content::FilmDown => "film_normal",
            Content::Glossiness => "roughness",
            Content::Anisotropy => "anisotropy",
            Content::Sheen => "sheen_color",
            Content::Packed(_) => "",
        }
    }
    /// Red, green, blue and alpha where they hold different things.
    fn channels(&self) -> Vec<String> {
        match &self.content {
            Content::Packed(channels) => channels.iter().map(Channel::to_string).collect(),
            Content::Cutout | Content::Sprite { .. } => {
                ["base_color", "base_color", "base_color", "opacity"]
                    .map(String::from)
                    .into()
            }
            Content::Sheen => ["sheen", "sheen", "sheen", "sheen_roughness"]
                .map(String::from)
                .into(),
            _ => Vec::new(),
        }
    }
}

/// What an export asks for. The default is every map as it is.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Request {
    pub target: Target,
    /// `Some(true)` turns green down, as DirectX has it. `None` leaves it to the target.
    pub normals_down: Option<bool>,
    /// Save glossiness in place of roughness.
    pub glossiness: bool,
    /// Further pictures.
    pub packs: Vec<Pack>,
}

fn file_name(material: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let safe = material.chars().map(|c| if plain(c) { c } else { '_' });
    safe.collect()
}

/// The files of one export in writing order, without the preview.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub files: Vec<File>,
    target: Target,
    normals_down: bool,
}

impl Layout {
    /// `maps` are those of the material, or none to save packed pictures alone. `material`
    /// goes into the file names of engines.
    pub fn new(request: &Request, material: &str, maps: &[&'static str]) -> Result<Self, String> {
        let target = request.target;
        let normals_down = request.normals_down.unwrap_or(target == Target::Unreal);
        if request.glossiness && !matches!(target, Target::Maps | Target::SpecGloss) {
            return Err(format!(
                "{} reads its own mix of maps; ask for glossiness without a target",
                target.name()
            ));
        }
        let material = file_name(material);
        let has = |map: &str| maps.contains(&map);
        let mut contents: Vec<(&str, Content)> = Vec::new();
        for &map in maps {
            let content = match (map, target) {
                ("anisotropy", Target::Gltf) => Content::Anisotropy,
                ("anisotropy_rotation", Target::Gltf) if has("anisotropy") => continue,
                // Its green turns like that of the other normal map.
                ("film_normal", _) if normals_down => Content::FilmDown,
                ("coat_weight", Target::Gltf) => {
                    // Red and green, as KHR_materials_clearcoat.
                    let rough = match has("coat_roughness") {
                        true => "coat_roughness".into(),
                        false => COAT_ROUGH.to_string(),
                    };
                    let text = format!("clearcoat=coat_weight,{rough},0");
                    Content::Packed(Pack::parse(&text)?.channels)
                }
                ("coat_roughness", Target::Gltf) if has("coat_weight") => continue,
                ("sheen_weight", Target::Gltf) => Content::Sheen,
                ("sheen_roughness" | "sheen_color", Target::Gltf) if has("sheen_weight") => {
                    continue;
                }
                ("normal", _) if normals_down => Content::NormalDown,
                ("base_color", Target::SpecGloss) => Content::Diffuse,
                // These read coverage from the alpha of the color.
                ("base_color", Target::Gltf | Target::Godot | Target::Unity) if has("opacity") => {
                    Content::Cutout
                }
                ("opacity", Target::Gltf | Target::Godot | Target::Unity) => continue,
                (
                    "ao" | "metallic",
                    Target::Gltf | Target::Godot | Target::Unreal | Target::Unity,
                )
                | ("metallic", Target::SpecGloss) => continue,
                ("roughness", Target::Gltf | Target::Godot | Target::Unreal) => {
                    Content::Packed(Pack::parse("orm")?.channels)
                }
                ("roughness", Target::Unity) => {
                    // Blue is the mask of a detail map. HDRP takes .5 as neutral.
                    Content::Packed(Pack::parse("mask=metallic,ao,0.5,1-roughness")?.channels)
                }
                ("roughness", Target::SpecGloss) => {
                    contents.push(("specular", Content::Specular));
                    Content::Glossiness
                }
                ("roughness", _) if request.glossiness => Content::Glossiness,
                (map, _) => Content::Map(map),
            };
            let role = match (&content, target) {
                (Content::Packed(_), _) if map == "coat_weight" => "clearcoat",
                (Content::Sheen, _) => "sheen",
                (Content::Packed(_), Target::Unity) => "mask",
                (Content::Packed(_), _) => "orm",
                (Content::Diffuse, _) => "diffuse",
                (Content::Glossiness, _) => "glossiness",
                _ => map,
            };
            contents.push((role, content));
        }
        let mut files: Vec<File> = contents
            .into_iter()
            .map(|(role, content)| File {
                role: role.into(),
                stem: target.stem(&material, role),
                content,
            })
            .collect();
        for pack in &request.packs {
            if files
                .iter()
                .any(|f| f.stem == pack.name || f.role == pack.name)
            {
                return Err(format!("pack {}: another file has that name", pack.name));
            }
            files.push(File {
                role: pack.name.clone(),
                stem: pack.name.clone(),
                content: Content::Packed(pack.channels.clone()),
            });
        }
        Ok(Self {
            files,
            target,
            normals_down,
        })
    }
    /// One picture with alpha, called like the graph.
    pub fn sprite(name: &str, premultiplied: bool) -> Self {
        Self {
            files: vec![File {
                role: "sprite".into(),
                stem: file_name(name),
                content: Content::Sprite { premultiplied },
            }],
            target: Target::Maps,
            normals_down: false,
        }
    }
    /// Where the relief of the normal map turns its green: up as in OpenGL, or down.
    pub fn normals(&self) -> &'static str {
        if self.normals_down {
            "DirectX (green down)"
        } else {
            "OpenGL (green up)"
        }
    }
}

impl Depths {
    fn of_file(&self, file: &File, own: impl Fn(&str) -> Option<crate::Depth>) -> crate::Depth {
        let origin = file.origin();
        match self.named.contains_key(&file.role) {
            true => self.of(&file.role, None),
            false => self.of(origin, own(origin)),
        }
    }
}

/// What a missing map means: nothing in shadow, no metal, no holes.
fn usual(map: &str) -> Option<f32> {
    match map {
        "ao" | "opacity" => Some(1.),
        "metallic" => Some(0.),
        _ => None,
    }
}

/// Reflectance of everything that is not metal.
const DIELECTRIC: f32 = 0.04;

impl File {
    /// The picture, and what was filled in because the run has no such map. `material` is
    /// needed for everything but packed channels.
    pub fn image(
        &self,
        run: &Run,
        material: Option<&Material>,
        dimensions: [u32; 2],
        depths: &Depths,
    ) -> Result<(Image, Vec<String>), String> {
        let depth = depths.of_file(self, |name| run.depth(name));
        if let Content::Packed(channels) = &self.content {
            return self.pack(channels, run, dimensions, depth);
        }
        if let Content::Sprite { premultiplied } = self.content {
            let sprite = Sprite::new(run).map_err(|e| e.to_string())?;
            return Ok((sprite.image(premultiplied, depth), Vec::new()));
        }
        let Some(m) = material else {
            return Err(format!("{} needs a complete material", self.role));
        };
        let colors = |f: &dyn Fn([f32; 3], f32) -> [f32; 3]| {
            let pairs = m.base.pixels().iter().enumerate();
            let samples: Vec<f32> = pairs
                .flat_map(|(i, c)| f(*c, m.metallic[i].clamp(0., 1.)).map(linear_to_srgb))
                .collect();
            encode(dimensions, 3, depth, samples.into_iter())
        };
        let image = match &self.content {
            Content::Map(name) => m.map(name, depth),
            Content::NormalDown | Content::FilmDown => {
                let field = match self.content {
                    Content::FilmDown => m.film_normal.expect("planned with its normal"),
                    _ => m.normal,
                };
                let samples = field.pixels().iter().flat_map(|[x, y, z]| [*x, -y, *z]);
                encode(dimensions, 3, depth, samples.map(super::signed))
            }
            Content::Glossiness => {
                let samples = m.roughness.iter().map(|r| 1. - r.clamp(0., 1.));
                encode(dimensions, 1, depth, samples)
            }
            Content::Anisotropy => {
                let strength = m.anisotropy.expect("planned with anisotropy");
                let samples = strength.iter().enumerate().flat_map(|(i, s)| {
                    let turns = m.rotation.map_or(0., |f| f[i]);
                    let (sin, cos) = (std::f32::consts::TAU * turns).m_sin_cos();
                    [super::signed(cos), super::signed(sin), *s]
                });
                encode(dimensions, 3, depth, samples)
            }
            Content::Sheen => {
                let weight = m.sheen[0].expect("planned with sheen");
                let samples = weight.iter().enumerate().flat_map(|(i, w)| {
                    let color = m.sheen_color.map_or([1.; 3], |f| f.pixels()[i]);
                    let [r, g, b] = color.map(|c| linear_to_srgb(c * w.clamp(0., 1.)));
                    [r, g, b, m.sheen[1].map_or(SHEEN_ROUGH, |f| f[i])]
                });
                encode(dimensions, 4, depth, samples)
            }
            Content::Diffuse => colors(&|c, metal| c.map(|x| x * (1. - metal))),
            Content::Specular => {
                colors(&|c, metal| c.map(|x| DIELECTRIC * (1. - metal) + x * metal))
            }
            Content::Cutout => {
                let opacity = m.opacity.expect("planned with opacity");
                let texels = m.base.pixels().iter().enumerate();
                let samples = texels.flat_map(|(i, c)| {
                    let [r, g, b] = c.map(linear_to_srgb);
                    [r, g, b, opacity[i]]
                });
                encode(dimensions, 4, depth, samples)
            }
            Content::Packed(_) | Content::Sprite { .. } => unreachable!("handled above"),
        };
        Ok((image, Vec::new()))
    }
    fn pack(
        &self,
        channels: &[Channel],
        run: &Run,
        [w, h]: [u32; 2],
        depth: crate::Depth,
    ) -> Result<(Image, Vec<String>), String> {
        enum Source<'a> {
            Field(Pixels<'a, f32>, bool),
            Level(f32),
        }
        let mut filled = Vec::new();
        let mut sources = Vec::new();
        for channel in channels {
            let (name, invert) = match channel {
                Channel::Level(level) => {
                    sources.push(Source::Level(*level));
                    continue;
                }
                Channel::Step { name, invert } => (name, *invert),
            };
            if let Some(field) = run.get(name) {
                sources.push(Source::Field(field.pixels(), invert));
            } else if run.contains(name) {
                return Err(format!("{}: {name} is not gray", self.stem));
            } else if let Some(level) = usual(name) {
                let level = if invert { 1. - level } else { level };
                filled.push(format!(
                    "{}: {name} is missing, so its channel is {level}",
                    self.stem
                ));
                sources.push(Source::Level(level));
            } else {
                return Err(format!("{}: there is no {name}", self.stem));
            }
        }
        let samples = (0..w as usize * h as usize).flat_map(|i| {
            sources.iter().map(move |source| match source {
                Source::Field(pixels, false) => pixels[i],
                Source::Field(pixels, true) => 1. - pixels[i].clamp(0., 1.),
                Source::Level(level) => *level,
            })
        });
        Ok((encode([w, h], sources.len(), depth, samples), filled))
    }
    /// What the channels hold, for people: `R ao, G roughness, B metallic`.
    pub fn summary(&self) -> Option<String> {
        if let Content::Sprite { premultiplied } = self.content {
            return Some(match premultiplied {
                true => "opacity in alpha, color premultiplied by it".into(),
                false => "opacity in alpha, straight color".into(),
            });
        }
        let channels = self.channels();
        if channels.is_empty() || self.content == Content::Cutout {
            return (self.content == Content::Cutout).then(|| "opacity in alpha".into());
        }
        let named = ["R", "G", "B", "A"].iter().zip(&channels);
        Some(
            named
                .map(|(c, name)| format!("{c} {name}"))
                .collect::<Vec<_>>()
                .join(", "),
        )
    }
}

impl Format {
    fn new(channels: usize, deep: bool) -> Self {
        match (channels, deep) {
            (1, false) => Self::Gray8,
            (1, true) => Self::Gray16,
            (3, false) => Self::Rgb8,
            (3, true) => Self::Rgb16,
            (_, false) => Self::Rgba8,
            (_, true) => Self::Rgba16,
        }
    }
    pub(super) fn of(channels: usize, depth: crate::Depth) -> Self {
        Self::new(channels, depth.in_file() == crate::Depth::Sixteen)
    }
    pub fn bits(self) -> u32 {
        match self {
            Self::Gray8 | Self::Rgb8 | Self::Rgba8 => 8,
            Self::Gray16 | Self::Rgb16 | Self::Rgba16 => 16,
        }
    }
}

impl Session {
    /// What an importer needs to know about an export: `material.json` next to the maps.
    pub fn manifest(&self, width: u32, height: u32, depths: &Depths, layout: &Layout) -> String {
        let mut out = String::from("{\"format\":1,\"name\":");
        json::optional(&mut out, self.name());
        if layout.target != Target::Maps {
            out.push_str(&format!(",\"target\":\"{}\"", layout.target.name()));
        }
        out.push_str(&format!(",\"pixels\":[{width},{height}],\"surface\":"));
        crate::Surface::write_json(self.surface(), &mut out);
        out.push_str(&format!(
            ",\"normal\":\"{}\",\"parameters\":{{",
            if layout.normals_down {
                "y_down"
            } else {
                "y_up"
            }
        ));
        let clear = layout.files.iter().any(|f| f.role == "transmission");
        for (i, p) in self.parameters().iter().enumerate() {
            out.push_str(if i == 0 { "" } else { "," });
            json::string(&mut out, &p.name);
            out.push(':');
            json::string(&mut out, &p.default);
        }
        out.push('}');
        if let Some(model) = self.model() {
            // The layout of a model, not a tile.
            let sets = model.sets();
            let set = &sets[self.set().min(sets.len() - 1)];
            out.push_str(",\"model\":{\"set\":");
            json::optional(&mut out, Some(set.name.as_str()).filter(|n| !n.is_empty()));
            out.push_str(",\"slots\":");
            json::array(&mut out, model.slots_of(set), |out, slot| {
                json::string(out, slot)
            });
            if let Some(chosen) = self.chosen_model() {
                out.push_str(",\"chosen\":");
                json::string(&mut out, chosen);
            }
            out.push_str(",\"tangents\":\"mikktspace\"}");
        }
        if clear {
            let glass = self.volume();
            out.push_str(&format!(
                ",\"transmission\":{{\"ior\":{},\"thickness\":{},\"tint\":\"base_color\"}}",
                glass.ior, glass.thickness
            ));
        }
        let body = self.volume();
        if layout.files.iter().any(|f| f.role == "subsurface") && body.thickness > 0. {
            out.push_str(&format!(
                ",\"subsurface\":{{\"thickness\":{},\"scatter\":{}}}",
                body.thickness, body.scatter
            ));
        }
        out.push_str(",\"maps\":");
        json::array(&mut out, &layout.files, |out, file| {
            let bits = depths.of_file(file, |name| self.graph().depth(name)).bits();
            out.push_str(&format!(
                "\n{{\"name\":\"{}\",\"file\":\"{}.png\",\"color\":\"{}\",\"bits\":{bits}",
                file.role,
                file.stem,
                file.color()
            ));
            let channels = file.channels();
            if !channels.is_empty() {
                out.push_str(",\"channels\":");
                json::array(out, &channels, |out, channel| json::string(out, channel));
            }
            out.push('}');
        });
        out.push_str("}\n");
        out
    }
}
