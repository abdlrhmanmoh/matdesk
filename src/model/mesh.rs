//! A model as its file has it: corners, triangles and names.
use super::{
    rays::Tree,
    unwrap::Unwrap,
    vector::{V, cross, dot, flat, sub, unit},
};
use std::{
    collections::BTreeMap,
    fmt,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
};

/// Triangles of one model.
pub(super) const MOST_FACES: usize = 10_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Face {
    pub corners: [u32; 3],
    /// Material slot.
    pub slot: u32,
    pub object: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Object {
    pub name: String,
    /// Its own right, up and back in the scene, as unit vectors.
    pub axes: [V; 3],
    pub origin: V,
}
impl Object {
    pub fn plain(name: &str) -> Self {
        Self {
            name: name.into(),
            axes: [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
            origin: [0.; 3],
        }
    }
    /// `axes` may be scaled, skewed or mirrored.
    pub fn new(name: &str, [x, y, _]: [V; 3], origin: V) -> Self {
        let x = unit(x);
        let y = unit(flat(y, x));
        let upright = |v: V| (dot(v, v) - 1.).abs() < 1e-3;
        if !upright(x) || !upright(y) {
            return Self {
                origin,
                ..Self::plain(name)
            };
        }
        Self {
            name: name.into(),
            axes: [x, y, cross(x, y)],
            origin,
        }
    }
}

pub struct Mesh {
    pub(crate) points: Vec<V>,
    pub(crate) normals: Vec<V>,
    /// UV maps, V counted down from the top. NaN where a part has none.
    pub(crate) uvs: Vec<Vec<[f32; 2]>>,
    /// Vertex colors, linear.
    pub(crate) paint: Option<Vec<V>>,
    pub(crate) faces: Vec<Face>,
    pub(crate) slots: Vec<String>,
    pub(crate) objects: Vec<Object>,
    /// Lowest and highest corner.
    pub(crate) bounds: [V; 2],
    /// Files that were read besides the model itself.
    pub(crate) files: Vec<PathBuf>,
    pub(crate) notes: Vec<String>,
    digest: u64,
    tree: OnceLock<Tree>,
    unwraps: Mutex<BTreeMap<u32, Arc<Unwrap>>>,
}
impl PartialEq for Mesh {
    fn eq(&self, other: &Self) -> bool {
        self.digest == other.digest
            && self.points == other.points
            && self.normals == other.normals
            && self.faces == other.faces
            && self.paint == other.paint
            && (self.slots == other.slots && self.objects == other.objects)
            && self.uvs.len() == other.uvs.len()
            && (self.uvs.iter().flatten().flatten())
                .map(|x| x.to_bits())
                .eq(other.uvs.iter().flatten().flatten().map(|x| x.to_bits()))
    }
}
impl fmt::Debug for Mesh {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Mesh({:016x})", self.digest)
    }
}
impl Mesh {
    /// Triangles that no file has, to trace rays through. Nothing else reads them.
    pub(crate) fn bare(points: Vec<V>, normals: Vec<V>, uvs: Vec<[f32; 2]>) -> Self {
        Self {
            points,
            normals,
            uvs: vec![uvs],
            paint: None,
            faces: Vec::new(),
            slots: Vec::new(),
            objects: Vec::new(),
            bounds: [[f32::MAX; 3], [f32::MIN; 3]],
            files: Vec::new(),
            notes: Vec::new(),
            digest: 0,
            tree: OnceLock::new(),
            unwraps: Mutex::default(),
        }
    }
    /// The box around what its triangles use.
    pub(crate) fn measure(&mut self) {
        let mut bounds = [[f32::MAX; 3], [f32::MIN; 3]];
        for p in (self.faces.iter()).flat_map(|f| f.corners.map(|c| self.points[c as usize])) {
            for a in 0..3 {
                bounds[0][a] = bounds[0][a].min(p[a]);
                bounds[1][a] = bounds[1][a].max(p[a]);
            }
        }
        self.bounds = bounds;
    }
    /// The parts with these slot or object names, separated by commas, as a model alone.
    pub(crate) fn only(self: &Arc<Self>, names: &str) -> Result<Arc<Self>, String> {
        let wanted = names.split(',').map(str::trim).filter(|n| !n.is_empty());
        let mut keep = [
            vec![false; self.slots.len()],
            vec![false; self.objects.len()],
        ];
        let mut any = false;
        for name in wanted {
            any = true;
            match super::find(self, name)? {
                super::Part::Slot(i) => keep[0][i as usize] = true,
                super::Part::Object(i) => keep[1][i as usize] = true,
            }
        }
        if !any {
            return Ok(Arc::clone(self));
        }
        // Objects choose what is there; slots then choose from that.
        let kept = |k: usize, i: u32| !keep[k].contains(&true) || keep[k][i as usize];
        let faces = self.faces.iter().copied();
        let faces = faces.filter(|f| kept(0, f.slot) && kept(1, f.object));
        let mut numbers = vec![None; self.objects.len()];
        let mut objects = Vec::new();
        let faces = faces
            .map(|f| {
                let number = *numbers[f.object as usize].get_or_insert_with(|| {
                    objects.push(self.objects[f.object as usize].clone());
                    objects.len() as u32 - 1
                });
                Face {
                    object: number,
                    ..f
                }
            })
            .collect();
        let raw = Raw {
            points: self.points.clone(),
            normals: self.normals.clone(),
            uvs: self.uvs.clone(),
            painted: self.paint.is_some(),
            paint: self.paint.clone().unwrap_or_default(),
            faces,
            slots: self.slots.clone(),
            keys: Vec::new(),
            objects,
            notes: self.notes.clone(),
        };
        let mut mesh = raw.finish().map_err(|_| "no part has all of these names")?;
        mesh.files.clone_from(&self.files);
        Ok(Arc::new(mesh))
    }
    /// Diagonal of its box.
    pub(crate) fn size(&self) -> f32 {
        super::vector::length(sub(self.bounds[1], self.bounds[0])).max(1e-9)
    }
    /// Longest side of its box.
    pub(crate) fn longest(&self) -> f32 {
        let [low, high] = self.bounds;
        (0..3).fold(1e-6, |m, a| m.max(high[a] - low[a]))
    }
    pub(crate) fn corners(&self, face: usize) -> [V; 3] {
        self.faces[face].corners.map(|c| self.points[c as usize])
    }
    /// For rays; made when it is first needed.
    pub(crate) fn tree(&self) -> &Tree {
        self.tree.get_or_init(|| Tree::new(self))
    }
    /// One of its UV maps, counted from 0, with everything that follows from it.
    pub(crate) fn unwrap(&self, map: u32) -> Arc<Unwrap> {
        let mut unwraps = self.unwraps.lock().unwrap_or_else(|e| e.into_inner());
        let made = unwraps
            .entry(map)
            .or_insert_with(|| Arc::new(Unwrap::new(self, map as usize)));
        Arc::clone(made)
    }
}

/// A mesh in the making.
#[derive(Default)]
pub(super) struct Raw {
    points: Vec<V>,
    normals: Vec<V>,
    uvs: Vec<Vec<[f32; 2]>>,
    paint: Vec<V>,
    painted: bool,
    faces: Vec<Face>,
    slots: Vec<String>,
    keys: Vec<Option<usize>>,
    objects: Vec<Object>,
    notes: Vec<String>,
}
impl Raw {
    /// A name nobody has yet: a second Wood becomes `Wood 2`.
    fn free(name: &str, taken: impl Fn(&str) -> bool) -> String {
        if !taken(name) {
            return name.into();
        }
        (2..)
            .map(|n| format!("{name} {n}"))
            .find(|name| !taken(name))
            .unwrap()
    }
    pub fn object(&mut self, object: Object) -> usize {
        let name = Self::free(&object.name, |n| self.objects.iter().any(|o| o.name == n));
        self.objects.push(Object { name, ..object });
        self.objects.len() - 1
    }
    /// The slot of a material of the file, by its number there.
    pub fn slot(&mut self, key: Option<usize>, name: &str) -> usize {
        if let Some(i) = self.keys.iter().position(|k| *k == key) {
            return i;
        }
        let name = Self::free(name, |n| self.slots.iter().any(|s| s == n));
        self.keys.push(key);
        self.slots.push(name);
        self.slots.len() - 1
    }
    pub fn note(&mut self, text: &str) {
        if !self.notes.iter().any(|n| n == text) {
            self.notes.push(text.into());
        }
    }
    #[expect(clippy::too_many_arguments, reason = "one per kind of data")]
    pub fn part(
        &mut self,
        points: Vec<V>,
        normals: Option<Vec<V>>,
        uvs: Vec<Vec<[f32; 2]>>,
        paint: Option<Vec<V>>,
        faces: &[[u32; 3]],
        slot: usize,
        object: usize,
    ) -> Result<(), String> {
        let count = points.len();
        let even = normals.as_ref().is_none_or(|n| n.len() == count)
            && paint.as_ref().is_none_or(|p| p.len() == count)
            && uvs.iter().all(|u| u.len() == count)
            && faces.iter().flatten().all(|c| (*c as usize) < count);
        if !even
            || !points
                .iter()
                .flatten()
                .all(|x| x.is_finite() && x.abs() < 1e7)
        {
            return Err("its corners do not fit together; the file is damaged".into());
        }
        if self.faces.len() + faces.len() > MOST_FACES {
            return Err(format!(
                "it has over {} million triangles; use a lighter version",
                MOST_FACES / 1_000_000
            ));
        }
        let face = |corners| Face {
            corners,
            slot: slot as u32,
            object: object as u32,
        };
        let start = self.points.len();
        let sound =
            |n: &V| n.iter().all(|x| x.is_finite()) && dot(*n, *n) > 0.25 && dot(*n, *n) < 4.;
        match normals.filter(|n| n.iter().all(sound)) {
            Some(normals) => {
                self.points.extend(&points);
                self.normals.extend(normals.into_iter().map(unit));
                let shift = |c: u32| c + start as u32;
                self.faces.extend(faces.iter().map(|f| face(f.map(shift))));
                for (map, uv) in uvs.into_iter().enumerate() {
                    self.map(map, start).extend(uv);
                }
                self.painted |= paint.is_some();
                self.paint
                    .extend(paint.unwrap_or_else(|| vec![[1.; 3]; count]));
            }
            // Without normals every triangle is flat and has corners of its own.
            None => {
                self.note("parts without normals are shaded flat");
                for f in faces {
                    let first = self.points.len() as u32;
                    let [a, b, c] = f.map(|c| points[c as usize]);
                    let n = unit(cross(sub(b, a), sub(c, a)));
                    self.points.extend([a, b, c]);
                    self.normals.extend([n; 3]);
                    self.faces.push(face([first, first + 1, first + 2]));
                    let white = |c: &u32| paint.as_ref().map_or([1.; 3], |p| p[*c as usize]);
                    self.paint.extend(f.iter().map(white));
                }
                self.painted |= paint.is_some();
                for (map, uv) in uvs.iter().enumerate() {
                    let at = f32_pairs(uv, faces);
                    self.map(map, start).extend(at);
                }
            }
        }
        let now = self.points.len();
        self.uvs
            .iter_mut()
            .for_each(|m| m.resize(now, [f32::NAN; 2]));
        Ok(())
    }
    fn map(&mut self, map: usize, start: usize) -> &mut Vec<[f32; 2]> {
        while self.uvs.len() <= map {
            self.uvs.push(vec![[f32::NAN; 2]; start]);
        }
        &mut self.uvs[map]
    }
    pub fn finish(mut self) -> Result<Mesh, String> {
        // A triangle without an area shows nothing and has no direction.
        let points = &self.points;
        self.faces.retain(|f| {
            let [a, b, c] = f.corners.map(|c| points[c as usize]);
            let n = cross(sub(b, a), sub(c, a));
            dot(n, n) > 0.
        });
        if self.faces.is_empty() {
            return Err("it has no faces".into());
        }
        let used: Vec<bool> = (0..self.slots.len())
            .map(|s| self.faces.iter().any(|f| f.slot as usize == s))
            .collect();
        // Slots that nothing uses would only confuse.
        let mut next = 0;
        let numbers: Vec<u32> = used
            .iter()
            .map(|used| {
                next += u32::from(*used);
                next.saturating_sub(1)
            })
            .collect();
        let mut keep = used.iter();
        self.slots.retain(|_| *keep.next().unwrap());
        for f in &mut self.faces {
            f.slot = numbers[f.slot as usize];
        }
        let mut bounds = [[f32::MAX; 3], [f32::MIN; 3]];
        for f in &self.faces {
            for p in f.corners.map(|c| self.points[c as usize]) {
                for a in 0..3 {
                    bounds[0][a] = bounds[0][a].min(p[a]);
                    bounds[1][a] = bounds[1][a].max(p[a]);
                }
            }
        }
        let mut digest = 0xcbf2_9ce4_8422_2325_u64;
        let mut eat = |x: u32| digest = (digest ^ u64::from(x)).wrapping_mul(0x0100_0000_01b3);
        let floats = self.points.iter().chain(&self.normals).flatten();
        floats.for_each(|x| eat(x.to_bits()));
        let uvs = self.uvs.iter().flatten().flatten();
        uvs.for_each(|x| eat(x.to_bits()));
        self.paint.iter().flatten().for_each(|x| eat(x.to_bits()));
        for f in &self.faces {
            f.corners.into_iter().for_each(&mut eat);
            eat(f.slot);
            eat(f.object);
        }
        let names = self
            .slots
            .iter()
            .chain(self.objects.iter().map(|o| &o.name));
        names.flat_map(|n| n.bytes()).for_each(|b| eat(b.into()));
        Ok(Mesh {
            points: self.points,
            normals: self.normals,
            uvs: self.uvs,
            paint: self.painted.then_some(self.paint),
            faces: self.faces,
            slots: self.slots,
            objects: self.objects,
            bounds,
            files: Vec::new(),
            notes: self.notes,
            digest,
            tree: OnceLock::new(),
            unwraps: Mutex::default(),
        })
    }
}

fn f32_pairs(uv: &[[f32; 2]], faces: &[[u32; 3]]) -> Vec<[f32; 2]> {
    faces.iter().flatten().map(|c| uv[*c as usize]).collect()
}
