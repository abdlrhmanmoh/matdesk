//! Models from other programs: their shape as fields over their own UV layout, and
//! materials laid on them.
//!
//! A tile knows nothing of a model. A graph that opens one renders the layout of its UV
//! map instead of a tile: `model` finds the surface behind every texel, the other
//! operations read it. Tiles are still made as tiles and then laid on by `on_model`.
use crate::asset::AssetKind;
use crate::{Error, Field, Kind, Node, Regions, RgbField, Run, pbr::Value};
use std::{
    fmt,
    path::Path,
    sync::{Arc, LazyLock},
};

mod block;
mod detail;
mod four;
mod gltf;
mod json;
mod lay;
mod layout;
mod mesh;
mod obj;
pub(crate) mod rays;
mod report;
mod shape;
mod unwrap;
pub(crate) mod vector;
mod view;

pub(crate) use layout::Atlas;
pub use layout::Set;
pub(crate) use mesh::Face;
pub use mesh::Mesh;
pub(crate) use view::seams;
pub use view::{Dressed, Shot};

/// Bytes of a model file.
pub(crate) const LARGEST: usize = 512 << 20;
/// Triangles of a model that gets maps. A high poly may have more, up to `mesh::MOST_FACES`.
const MOST_LIGHT_FACES: usize = 4_000_000;
/// Layouts that the triangles may fill before it is plain that they repeat a texture.
const MOST_REPEATS: f64 = 24.;

/// How many sets of maps a model gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sets {
    /// One, or one for each slot when slots lie over each other.
    Auto,
    One,
    Slots,
}

/// A mesh with one of its UV maps, as a graph uses it.
#[derive(Clone)]
pub struct Model {
    pub(crate) mesh: Arc<Mesh>,
    /// Counted from 0.
    map: u32,
    sets: Sets,
    unwrap: Arc<unwrap::Unwrap>,
    /// A dense model whose shape is read in place of this one.
    detail: Option<Arc<detail::Detail>>,
    /// Names that a graph uses, and what they are here.
    names: Vec<(String, Vec<Part>)>,
}
impl PartialEq for Model {
    fn eq(&self, other: &Self) -> bool {
        (self.map, self.sets) == (other.map, other.sets)
            && (Arc::ptr_eq(&self.mesh, &other.mesh) || self.mesh == other.mesh)
            && self.detail == other.detail
            && self.names == other.names
    }
}
impl fmt::Debug for Model {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Model({:?}, {}, {:?}", self.mesh, self.map, self.sets)?;
        if let Some(detail) = &self.detail {
            write!(f, ", {detail:?}")?;
        }
        if !self.names.is_empty() {
            write!(f, ", {:?}", self.names)?;
        }
        f.write_str(")")
    }
}
impl Model {
    /// Whether a file of this name is read as a model.
    pub fn knows(name: &str) -> bool {
        AssetKind::of(name) == Some(AssetKind::Model)
    }
    /// A file with its first UV map: all of it, or the parts with these names.
    pub fn open(path: &Path, parts: &str) -> Result<Self, String> {
        if !Self::knows(&path.to_string_lossy()) {
            return Err("a model is a .glb, .gltf or .obj file; .blend and .fbx are not read, export glTF 2.0 instead".into());
        }
        match AssetKind::Model.read(path)? {
            crate::asset::Asset::Model(mesh) => Self::new(&mesh.only(parts)?, 1, Sets::Auto),
            _ => unreachable!("read as a model"),
        }
    }
    /// `map` counts from 1.
    pub fn new(mesh: &Arc<Mesh>, map: u32, sets: Sets) -> Result<Self, String> {
        if mesh.faces.len() > MOST_LIGHT_FACES {
            return Err(format!(
                "it has over {} million triangles; give its maps to the low-poly version, with this one as high=",
                MOST_LIGHT_FACES / 1_000_000
            ));
        }
        let maps = mesh.uvs.len() as u32;
        if maps == 0 {
            return Err(
                "it has no UVs; unwrap it in the 3D program and export it with them".into(),
            );
        }
        if !(1..=maps).contains(&map) {
            return Err(match maps {
                1 => "the model has one UV map".into(),
                _ => format!("the model has {maps} UV maps, counted from 1"),
            });
        }
        let map = map - 1;
        let unwrap = mesh.unwrap(map);
        if unwrap.slopes.iter().all(Option::is_none) {
            return Err("it has no usable UVs: none at all, or all in one point; unwrap it in the 3D program and export it with them".into());
        }
        let model = Self {
            mesh: Arc::clone(mesh),
            map,
            sets,
            unwrap,
            detail: None,
            names: vec![],
        };
        let load = model.uses().load;
        if load > MOST_REPEATS {
            return Err(format!(
                "its UVs fill the layout {load:.0} times over, as for a texture that repeats. Give the model a UV map of its own in the 3D program (in Blender: Smart UV Project or Lightmap Pack on a new UV map)"
            ));
        }
        Ok(model)
    }
    /// With the shape of a dense model of the same thing. `distance` in meters is how far
    /// from this one it is looked for, 0 finds out; `named` pairs objects by their names,
    /// among all those of `light`, the file that this one was taken from.
    pub fn with_detail(
        mut self,
        dense: &Arc<Mesh>,
        distance: f32,
        named: bool,
        light: &Mesh,
    ) -> Self {
        self.detail = Some(Arc::new(detail::Detail::new(dense, distance, named, light)));
        self
    }
    /// Whether a triangle has UVs that a map can use.
    pub(crate) fn sloped(&self, face: usize) -> bool {
        self.unwrap.slopes[face].is_some()
    }
    /// Whether the layout has a triangle the right way round.
    pub(crate) fn straight(&self, face: usize) -> bool {
        self.unwrap.slopes[face].is_none_or(|s| s.straight)
    }
    /// Corners of the parts with these slot or object names, separated by commas.
    pub(crate) fn part_points(&self, names: &str) -> Result<Vec<vector::V>, String> {
        let part = self.mesh.only(names)?;
        let used = part.faces.iter().flat_map(|f| f.corners);
        Ok(used.map(|c| part.points[c as usize]).collect())
    }
    /// With names for its parts that a graph made for another model uses:
    /// `Metal=Steel+Bolts,Rope=`, where nothing after the sign means that it has none.
    pub fn with_names(mut self, names: &str) -> Result<Self, String> {
        for pair in names.split(',').map(str::trim).filter(|n| !n.is_empty()) {
            let (name, own) = pair
                .split_once('=')
                .ok_or_else(|| format!("{pair}: names are written as Metal=Steel"))?;
            let name = name.trim();
            if name.is_empty() || self.names.iter().any(|(known, _)| same(known, name)) {
                return Err(format!("{pair}: name each part of the graph once"));
            }
            // A plus can belong to a name.
            let parts = match find(&self.mesh, own) {
                Ok(part) => vec![part],
                Err(_) => own
                    .split('+')
                    .filter(|n| !n.trim().is_empty())
                    .map(|n| find(&self.mesh, n))
                    .collect::<Result<_, _>>()?,
            };
            self.names.push((name.into(), parts));
        }
        Ok(self)
    }
    pub(crate) fn renames(&self, name: &str) -> bool {
        self.names.iter().any(|(known, _)| same(known, name))
    }
    fn find(&self, name: &str) -> Result<Vec<Part>, String> {
        match self.names.iter().find(|(known, _)| same(known, name)) {
            Some((_, parts)) => Ok(parts.clone()),
            None => find(&self.mesh, name).map(|part| vec![part]),
        }
    }
    /// What is wrong when a graph asks for these parts: every one that is not there.
    pub(crate) fn lacks(&self, asked: &[&str]) -> Option<String> {
        let mut missing: Vec<&str> = vec![];
        for name in asked {
            if self.find(name).is_err() && !missing.contains(name) {
                missing.push(name);
            }
        }
        let first = *missing.first()?;
        let list: Vec<_> = missing.iter().map(|n| format!("{n:?}")).collect();
        let part = self.mesh.slots.first().map_or("", String::as_str);
        Some(format!(
            "no part {}. {}. If one of them is meant, say so behind the file, as in model=FILE.glb,{first}={part} from outside or names=\"{first}={part}\" in model(); {first}= says that there is none",
            list.join(", "),
            parts(&self.mesh)
        ))
    }
}
fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}
/// The number of a slot or object, by its name in any case.
fn find(mesh: &Mesh, name: &str) -> Result<Part, String> {
    let slots = &mesh.slots;
    let objects = &mesh.objects;
    let same = |n: &str| same(n, name);
    let slot = slots.iter().position(|s| s == name);
    if let Some(i) = slot.or_else(|| slots.iter().position(|s| same(s))) {
        return Ok(Part::Slot(i as u32));
    }
    let object = objects.iter().position(|o| o.name == name);
    if let Some(i) = object.or_else(|| objects.iter().position(|o| same(&o.name))) {
        return Ok(Part::Object(i as u32));
    }
    Err(format!("no part {name:?}. {}", parts(mesh)))
}
/// The names that a model has.
fn parts(mesh: &Mesh) -> String {
    let list = |names: &mut dyn Iterator<Item = &str>| -> String {
        let names: Vec<_> = names.take(24).collect();
        names.join(", ")
    };
    format!(
        "Slots: {}. Objects: {}",
        list(&mut mesh.slots.iter().map(String::as_str)),
        list(&mut mesh.objects.iter().map(|o| o.name.as_str()))
    )
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    Slot(u32),
    Object(u32),
}

impl Mesh {
    /// The model that needs no file.
    pub(crate) fn block() -> Arc<Self> {
        static BLOCK: LazyLock<Arc<Mesh>> = LazyLock::new(|| Arc::new(block::make()));
        Arc::clone(&BLOCK)
    }
    /// A `.glb`, `.gltf` or `.obj` file.
    pub fn read(path: &Path) -> Result<Self, String> {
        let data = std::fs::read(path).map_err(|e| e.to_string())?;
        let ending = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        match ending.to_ascii_lowercase().as_str() {
            "obj" => obj::parse(&data),
            _ => gltf::parse(&data, path.parent().unwrap_or(Path::new("."))),
        }
    }
}

/// What tells parts of a model apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelIds {
    Slot,
    Object,
    /// Loose pieces of the mesh.
    Piece,
    /// Pieces of the UV layout.
    Island,
    /// Vertex colors.
    Paint,
}

/// A plain number of each place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelNumber {
    /// 0 at the lowest corner of the model, 1 at the highest.
    Level,
    /// 1 where the surface looks up, 0 on walls and below.
    Up,
    X,
    Y,
    Z,
    /// Texels that the layout uses.
    Cover,
    /// Lines of the triangles.
    Wire,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelColor {
    /// Place in the box of the model.
    Position,
    /// Direction of the surface in the scene.
    Normal,
    /// Vertex colors.
    Paint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelBend {
    Edges,
    Hollows,
    /// Hollows below .5, edges above.
    Both,
}

/// A gray map of a dense model on a light one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelRelief {
    /// How far it lies above or below, .5 on the light model.
    Height,
    /// Where rays meet nothing of it.
    Missed,
}

/// Directions that a tile is laid by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelAxes {
    Object,
    /// Along the longest side of each loose piece.
    Piece,
    World,
}

/// How a tile is laid on a model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Laying {
    /// Width and height of the tile in meters, or 0 for the size of the model.
    pub size: [f32; 2],
    /// Follow the UV layout instead of the six sides of a box.
    pub by_uv: bool,
    pub axes: ModelAxes,
    /// How far sides run into each other on slopes between them.
    pub blend: f32,
    /// Clockwise turn on every side.
    pub degrees: f32,
    /// What gets its own cut of the tile.
    pub vary: Option<ModelIds>,
    pub seed: u64,
}

/// What a step reads from a model.
#[derive(Debug, Clone, PartialEq)]
pub enum ModelRead {
    Number(ModelNumber),
    Color(ModelColor),
    /// Shadow of the model on itself: reach in meters, or 0 for as far as fits its size,
    /// and rays per texel.
    Occlusion {
        reach: f32,
        rays: u32,
    },
    /// Width in meters, or 0 for one that fits, times a factor.
    Bend {
        width: f32,
        scale: f32,
        show: ModelBend,
    },
    /// Mask of a slot or object.
    Part(String),
    Ids(ModelIds),
    /// The input, laid on as a tile.
    Lay(Laying),
    /// Normals of the dense model, with this many samples per texel.
    Detail {
        samples: u32,
    },
    /// How far the dense model lies above and below, `range` meters both ways, or 0 for all.
    Rise {
        show: ModelRelief,
        range: f32,
        samples: u32,
    },
    /// Normals of a height in the layout: meters from 0 to 1.
    Relief {
        depth: f32,
        /// Adds a part of the longest side of the model.
        share: f32,
        /// Which part of this many meters, or 0 for the longest side of the model.
        of: f32,
    },
}
impl ModelRead {
    /// What is outside its limits, if anything.
    pub(crate) fn issue(&self) -> Option<&'static str> {
        use crate::constraints::{
            NONNEGATIVE, POSITIVE, RAYS, SIGNED_DEGREES, TEXEL_SAMPLES, UNIT_INTERVAL,
        };
        let ok = match self {
            Self::Occlusion { reach, rays } => {
                NONNEGATIVE.contains(f64::from(*reach)) && RAYS.contains(f64::from(*rays))
            }
            Self::Bend { width, scale, .. } => {
                NONNEGATIVE.contains(f64::from(*width)) && POSITIVE.contains(f64::from(*scale))
            }
            Self::Detail { samples } => TEXEL_SAMPLES.contains(f64::from(*samples)),
            Self::Rise { range, samples, .. } => {
                NONNEGATIVE.contains(f64::from(*range))
                    && TEXEL_SAMPLES.contains(f64::from(*samples))
            }
            Self::Relief { depth, share, of } => [depth, share, of]
                .iter()
                .all(|x| NONNEGATIVE.contains(f64::from(**x))),
            Self::Lay(l) => {
                l.size.iter().all(|x| NONNEGATIVE.contains(f64::from(*x)))
                    && UNIT_INTERVAL.contains(f64::from(l.blend))
                    && SIGNED_DEGREES.contains(f64::from(l.degrees))
            }
            _ => true,
        };
        (!ok).then_some(match self {
            Self::Occlusion { .. } => "model_ao reach is 0 or more, rays 4..=1024",
            Self::Bend { .. } => "model_edges width is 0 or more, scale above 0",
            Self::Detail { .. } => "model_detail samples are 1..=64",
            Self::Rise { .. } => "model_relief range is 0 or more, samples 1..=64",
            Self::Relief { .. } => "model_normal depth, share and of are 0 or more",
            _ => "on_model width and height are 0 or more, blend 0..=1, degrees -360..=360",
        })
    }
    pub(crate) fn numbers(&self) -> Vec<f32> {
        match self {
            Self::Occlusion { reach, .. } => vec![*reach],
            Self::Bend { width, scale, .. } => vec![*width, *scale],
            Self::Lay(l) => vec![l.size[0], l.size[1], l.blend, l.degrees],
            Self::Relief { depth, share, of } => vec![*depth, *share, *of],
            Self::Rise { range, .. } => vec![*range],
            _ => vec![],
        }
    }
    pub(crate) fn kind(&self, input: Option<Kind>) -> Result<Kind, Error> {
        match (self, input) {
            (
                Self::Number(_)
                | Self::Occlusion { .. }
                | Self::Bend { .. }
                | Self::Rise { .. }
                | Self::Part(_),
                None,
            ) => Ok(Kind::Gray),
            (Self::Color(_), None) => Ok(Kind::Color),
            (Self::Detail { .. }, None) => Ok(Kind::Normal),
            (Self::Ids(_), None) => Ok(Kind::Region),
            (Self::Lay(_), Some(kind @ (Kind::Gray | Kind::Color | Kind::Normal))) => Ok(kind),
            (Self::Relief { .. }, Some(Kind::Gray)) => Ok(Kind::Normal),
            _ => Err(Error::InvalidParameter(
                "on_model lays gray, color or normal, model_normal takes a gray height",
            )),
        }
    }
}

pub(crate) fn evaluate(node: &Node, w: u32, h: u32, run: &Run, set: usize) -> Result<Value, Error> {
    let (atlas, input, read) = match node {
        Node::Model(model) => return Atlas::new(model, set, [w, h]).map(Value::Model),
        Node::ModelRead { model, input, read } => (run.model(model), input, read),
        _ => unreachable!("not a model"),
    };
    let model = &atlas.model;
    match read {
        ModelRead::Number(what) => atlas.number(*what).map(Value::Gray),
        ModelRead::Color(what) => atlas.color(*what).map(Value::Color),
        ModelRead::Occlusion { reach, rays } => atlas.occlusion(*reach, *rays).map(Value::Gray),
        ModelRead::Bend { width, scale, show } => {
            atlas.bend(*width, *scale, *show).map(Value::Gray)
        }
        ModelRead::Detail { samples } => atlas.detail_normal(*samples).map(Value::Normal),
        ModelRead::Rise {
            show,
            range,
            samples,
        } => atlas.relief_of(*show, *range, *samples).map(Value::Gray),
        ModelRead::Part(name) => {
            let parts = model.find(name).map_err(Error::Composite)?;
            Field::parallel(w, h, |i| {
                let face = model.mesh.faces[atlas.spots[i].face()];
                f32::from(u8::from(parts.iter().any(|part| match part {
                    Part::Slot(slot) => face.slot == *slot,
                    Part::Object(object) => face.object == *object,
                })))
            })
            .map(Value::Gray)
        }
        ModelRead::Ids(by) => {
            let ids = model.ids(*by);
            let labels = atlas.spots.iter().map(|s| 1 + ids[s.face()]).collect();
            let key = |label: u32| u64::from(label) | (*by as u64 + 1) << 40;
            Ok(Value::Region(Regions::label([w, h], labels, key)))
        }
        ModelRead::Lay(plan) => {
            let longest = atlas.model.mesh.longest();
            let size = plan.size.map(|x| if x > 0. { x } else { longest });
            let plan = &Laying { size, ..*plan };
            match run.fields[input.as_deref().expect("checked on insert")].as_ref() {
                Value::Gray(f) => atlas.lay_gray(f, plan).map(Value::Gray),
                Value::Color(f) => atlas.lay_color(f, plan).map(Value::Color),
                Value::Normal(f) => atlas.lay_normal(f, plan).map(Value::Normal),
                _ => unreachable!("checked on insert"),
            }
        }
        ModelRead::Relief { depth, share, of } => {
            let whole = match *of > 0. {
                true => *of,
                false => atlas.model.mesh.longest(),
            };
            let height = run
                .get(input.as_deref().expect("checked on insert"))
                .unwrap();
            atlas
                .relief(height, depth + share * whole)
                .map(Value::Normal)
        }
    }
}

/// A color as one number, to compare vertex colors.
fn stamp(c: [f32; 3]) -> u32 {
    let byte = |x: f32| (crate::linear_to_srgb(x.clamp(0., 1.)) * 255.).round() as u32;
    // Interpolated or compressed colors wobble by a step or two.
    let [r, g, b] = c.map(|x| (byte(x) + 2) / 5);
    r << 16 | g << 8 | b
}

impl Model {
    /// A number for every triangle, counted from 0.
    fn ids(&self, by: ModelIds) -> Vec<u32> {
        let faces = self.mesh.faces.iter();
        match by {
            ModelIds::Slot => faces.map(|f| f.slot).collect(),
            ModelIds::Object => faces.map(|f| f.object).collect(),
            ModelIds::Piece => self.unwrap.piece.clone(),
            ModelIds::Island => self.unwrap.island.clone(),
            ModelIds::Paint => {
                let mut known = std::collections::BTreeMap::new();
                faces
                    .map(|f| {
                        let color = self.painted(f.corners);
                        let next = known.len() as u32;
                        *known.entry(stamp(color)).or_insert(next)
                    })
                    .collect()
            }
        }
    }
    /// The vertex color that most corners of a triangle share, or the first.
    fn painted(&self, corners: [u32; 3]) -> [f32; 3] {
        let Some(paint) = &self.mesh.paint else {
            return [1.; 3];
        };
        let [a, b, c] = corners.map(|c| paint[c as usize]);
        if stamp(b) == stamp(c) { b } else { a }
    }
}
impl RgbField {
    fn of(dims: [u32; 2], at: impl Fn(usize) -> [f32; 3] + Sync) -> Result<Self, Error> {
        Self::parallel(dims[0], dims[1], at)
    }
}
