use crate::choice::Chosen;
use crate::composite::Definition;
use crate::{
    Error, Graph, Node, Run,
    cache::{Cache, Identities, Key},
    graph::Stage,
    lang,
};
use std::{
    collections::{BTreeMap, HashSet},
    sync::Arc,
};

#[derive(Debug)]
pub enum Edit {
    Set(String, Node),
    Remove(String),
}

/// A named graph and a byte-bounded cache of successful results.
#[derive(Default, Debug)]
pub struct Session {
    definition: Arc<Definition>,
    /// The only folder that the document may read, if it is held to one.
    folder: Option<std::path::PathBuf>,
    instances: HashSet<String>,
    graph: Graph,
    /// Content of each graph node, in order; aliases share the id of their source.
    ids: Vec<u64>,
    identities: Identities,
    cache: Cache,
}

impl Session {
    pub fn graph(&self) -> &Graph {
        &self.graph
    }
    pub fn clear_cache(&mut self) {
        self.cache.clear()
    }
    /// Limit cached buffer bytes (default 512 MiB); zero disables caching.
    pub fn set_cache_budget(&mut self, bytes: usize) {
        self.cache.set_budget(bytes);
    }
    /// Do something large without keeping its results, and without losing those kept.
    pub fn aside<T>(&mut self, work: impl FnOnce(&mut Self) -> T) -> T {
        let mut none = Cache::default();
        none.set_budget(0);
        let kept = std::mem::replace(&mut self.cache, none);
        let result = work(self);
        self.cache = kept;
        result
    }
    /// How long the steps that were made at a size took when they were, together. Kept
    /// results count as if they were made now; without a cache it is zero.
    pub fn cost(&self, width: u32, height: u32) -> std::time::Duration {
        let ids: HashSet<u64> = self.ids.iter().copied().collect();
        let took = |id, dims| Some(self.cache.seen(Key { id, dims })?.took);
        ids.into_iter()
            .filter_map(|id| took(id, Some([width, height])).or_else(|| took(id, None)))
            .sum()
    }
    /// Buffers plus fixed bookkeeping of all cached values. Aliases share one entry.
    pub fn cache_bytes(&self) -> usize {
        self.cache.bytes()
    }
    pub fn evaluate(
        &mut self,
        targets: &[&str],
        width: u32,
        height: u32,
    ) -> Result<Run<'_>, Error> {
        let cache = Some((self.ids.as_slice(), &mut self.cache));
        self.graph.run(targets, width, height, cache, false)
    }
    /// Like evaluate, but keep only targets in the run and skip whatever a cached value
    /// makes unnecessary.
    pub fn evaluate_outputs(
        &mut self,
        targets: &[&str],
        width: u32,
        height: u32,
    ) -> Result<Run<'_>, Error> {
        let cache = Some((self.ids.as_slice(), &mut self.cache));
        self.graph.run(targets, width, height, cache, true)
    }
    /// Apply a binding patch, or replace the entire document with a named graph.
    pub fn apply(&mut self, source: &str) -> Result<(), Error> {
        let input = Definition::inline(source)?;
        if input.named() {
            return self.replace(Arc::new(input));
        }
        let mut base = Arc::clone(&self.definition);
        if input.version.is_some() && self.graph.nodes.is_empty() {
            // Nothing exists yet, so the first patch may choose the version.
            Arc::make_mut(&mut base).version = input.version;
        }
        self.commit(base.patch(input)?, false)?;
        self.definition = base;
        Ok(())
    }
    /// Replace the document and its imports atomically, retaining clean cached fields.
    pub fn load(&mut self, path: impl AsRef<std::path::Path>) -> Result<(), Error> {
        self.load_with_parameters(path, &[])
    }
    /// Compile a file with numeric root overrides in one transaction.
    pub fn load_with_parameters(
        &mut self,
        path: impl AsRef<std::path::Path>,
        edits: &[(String, String)],
    ) -> Result<(), Error> {
        self.load_observing(path, edits, |_| {})
    }

    /// Load with root overrides, visiting every requested file before resolution.
    /// Includes missing imports so a watcher can retry after a failed edit.
    pub fn load_observing(
        &mut self,
        path: impl AsRef<std::path::Path>,
        edits: &[(String, String)],
        mut observe: impl FnMut(&std::path::Path),
    ) -> Result<(), Error> {
        let path = path.as_ref();
        let definition = Definition::load(path, &mut observe)?;
        self.replace_with_parameters(definition, edits, None, &mut observe)
            .map_err(|e| Error::File {
                path: path.into(),
                cause: Box::new(e),
            })?;
        Ok(())
    }
    /// Load a graph that may only read files inside `folder`, imports and links included.
    /// `draft` stands in for the text of the file, to check an edit before saving it.
    /// Gives the canonical paths of all files that the graph reads, its own included.
    pub fn load_within(
        &mut self,
        folder: &std::path::Path,
        path: impl AsRef<std::path::Path>,
        draft: Option<&str>,
        edits: &[(String, String)],
    ) -> Result<Vec<std::path::PathBuf>, Error> {
        let path = path.as_ref();
        let root = folder
            .canonicalize()
            .map_err(|e| Error::Composite(format!("{}: {e}", crate::shown(folder))))?;
        let (definition, mut files) = Definition::load_within(&root, path, draft)?;
        let further = self
            .replace_with_parameters(definition, edits, Some(root), &mut |_| {})
            .map_err(|e| Error::File {
                path: path.into(),
                cause: Box::new(e),
            })?;
        files.extend(further);
        files.sort_unstable();
        files.dedup();
        Ok(files)
    }
    /// Replace a complete inline graph with numeric root overrides.
    pub fn replace_inline(
        &mut self,
        source: &str,
        edits: &[(String, String)],
    ) -> Result<(), Error> {
        let definition = Arc::new(Definition::inline(source)?);
        self.replace_with_parameters(definition, edits, None, &mut |_| {})?;
        Ok(())
    }
    /// Change parameters of the loaded document, keeping what does not depend on them.
    pub fn set_parameters(&mut self, edits: &[(String, String)]) -> Result<(), Error> {
        let folder = self.folder.clone();
        let definition = Arc::clone(&self.definition);
        self.replace_with_parameters(definition, edits, folder, &mut |_| {})?;
        Ok(())
    }
    fn replace_with_parameters(
        &mut self,
        mut definition: Arc<Definition>,
        edits: &[(String, String)],
        folder: Option<std::path::PathBuf>,
        observe: &mut dyn FnMut(&std::path::Path),
    ) -> Result<Vec<std::path::PathBuf>, Error> {
        let mut extreme = false;
        let mut files = vec![];
        for (key, value) in edits {
            if definition.takes_model(key) {
                let (chosen, read) = Chosen::open(value, folder.as_deref(), observe)?;
                Arc::make_mut(&mut definition).chosen = Some(chosen);
                files.extend(read);
                continue;
            }
            extreme |= definition.is_end(key, value);
            Arc::make_mut(&mut definition).set(key, value)?;
        }
        let batch = definition.compile()?;
        let mut nodes = batch.iter().flat_map(|(_, stages)| stages);
        if definition.chosen.is_some() && !nodes.any(|s| matches!(*s.node, Node::Model(_))) {
            return Err(Error::Composite("this graph makes a tile and reads no model. A graph for models has m: model in its header and lays tiles on it with on_model(tile,m,1)".into()));
        }
        self.commit(batch, true)?;
        self.definition = definition;
        self.folder = folder;
        self.graph.extreme = extreme;
        Ok(files)
    }
    fn replace(&mut self, definition: Arc<Definition>) -> Result<(), Error> {
        self.commit(definition.compile()?, true)?;
        self.definition = definition;
        Ok(())
    }
    /// Supply or replace a declared gray or color input with an immutable bitmap.
    pub fn bind_bitmap(&mut self, name: &str, bitmap: crate::Bitmap) -> Result<(), Error> {
        if !self.definition.inputs.iter().any(|(key, _)| key == name) {
            return Err(Error::Unknown(name.into()));
        }
        let mut stage = Stage::new(name, Node::Bitmap(bitmap));
        if let Some(i) = self.graph.position(name) {
            stage.origin = self.graph.nodes[i].origin.clone();
        }
        self.commit(vec![(name.into(), vec![stage])], false)
    }
    pub fn interface(&self) -> String {
        self.definition.interface(&self.graph)
    }
    /// Name in the graph header of the document.
    pub fn name(&self) -> Option<&str> {
        self.definition
            .named()
            .then_some(self.definition.name.as_str())
    }
    /// Declared parameters of the document in header order, with overrides applied.
    pub fn parameters(&self) -> &[crate::Parameter] {
        &self.definition.parameters
    }
    /// Physical size of one tile, if the document declares it.
    pub fn surface(&self) -> Option<crate::Surface> {
        self.definition.sized()
    }
    /// What light passes through where the document has a `transmission` map.
    pub fn volume(&self) -> crate::Volume {
        self.definition.volume()
    }
    /// Relief as deep as the document says, for [`crate::inspect::Material`].
    pub fn relief(&self) -> crate::inspect::Relief {
        let mut relief = crate::inspect::Relief::default();
        if let Some(surface) = self.surface() {
            relief.depth = surface.scale();
        }
        relief
    }
    /// Choose the set of maps to make for a model that has several. Steps that read no
    /// model keep their cached results.
    pub fn use_set(&mut self, set: usize) {
        if self.graph.set == set {
            return;
        }
        self.graph.set = set;
        let mut moved = vec![false; self.graph.nodes.len()];
        for i in 0..moved.len() {
            let stage = &self.graph.nodes[i];
            let inputs = stage.node.inputs().filter_map(|k| self.graph.position(k));
            let inputs: Vec<usize> = inputs.collect();
            let model = matches!(stage.node.as_ref(), Node::Model(_));
            moved[i] = model || inputs.iter().any(|k| moved[*k]);
            if moved[i] {
                self.ids[i] = self.identity(i, &inputs);
            }
        }
    }
    /// The set of maps chosen with `use_set`.
    pub fn set(&self) -> usize {
        self.graph.set
    }
    /// What the result of a step is known by in the cache.
    fn identity(&mut self, i: usize, inputs: &[usize]) -> u64 {
        let graph = &self.graph;
        match graph.nodes[i].node.as_ref() {
            Node::Copy(_) => self.ids[inputs[0]],
            // Reading a region through a gray socket is a conversion, not an alias.
            Node::Socket(k, kind) if graph.kind(k) == *kind => self.ids[inputs[0]],
            // Each set shows another part of the surface.
            node @ Node::Model(_) => self.identities.id(node, vec![graph.set as u64]),
            node => {
                let inputs = inputs.iter().map(|&k| self.ids[k]).collect();
                self.identities.id(node, inputs)
            }
        }
    }
    /// Run `work` for every set of maps of the model, or once without one, and return to
    /// the first. What the sets have in common is made once: until all of them are done,
    /// the maps where the text turns from tiles to the model stay, whatever the budget is.
    pub fn each_set<T, E>(
        &mut self,
        mut work: impl FnMut(&mut Self, usize) -> Result<T, E>,
    ) -> Result<Vec<T>, E> {
        let count = self.model().map_or(1, |model| model.sets().len());
        if count > 1 {
            let common = self.common();
            self.cache.hold(common);
        }
        let mut done = Vec::new();
        for set in 0..count {
            self.use_set(set);
            done.push(work(self, set));
            if done[set].is_err() {
                break;
            }
        }
        self.use_set(0);
        self.cache.hold(HashSet::new());
        done.into_iter().collect()
    }
    /// Contents that are the same for every set and are read by steps that differ, or are
    /// outputs. Nothing behind them is needed a second time.
    fn common(&self) -> HashSet<u64> {
        let nodes = &self.graph.nodes;
        let mut differs = vec![false; nodes.len()];
        let mut common = HashSet::new();
        for (i, stage) in nodes.iter().enumerate() {
            let inputs = || stage.node.inputs().filter_map(|k| self.graph.position(k));
            differs[i] =
                matches!(stage.node.as_ref(), Node::Model(_)) || inputs().any(|k| differs[k]);
            if differs[i] {
                common.extend(inputs().filter(|k| !differs[*k]).map(|k| self.ids[k]));
            }
        }
        let outputs = self
            .definition
            .outputs()
            .iter()
            .filter_map(|k| self.graph.position(k));
        common.extend(outputs.filter(|k| !differs[*k]).map(|k| self.ids[k]));
        common
    }
    pub(crate) fn definition(&self) -> &Definition {
        &self.definition
    }
    /// Inputs, parameters, outputs and tile size of the document as one JSON object.
    pub fn interface_json(&self) -> String {
        self.definition.interface_json(&self.graph)
    }
    /// Validate the final state, allowing forward references and coordinated deletion.
    pub fn edit(&mut self, edits: impl IntoIterator<Item = Edit>) -> Result<(), Error> {
        let mut batch = Vec::new();
        for edit in edits {
            let (name, nodes) = match edit {
                Edit::Set(name, node) => {
                    let stage = Stage::new(&name, node);
                    if let Some(key) = stage.node.inputs().find(|key| key.contains('#')) {
                        return Err(stage.error(Error::Unknown(key.into())));
                    }
                    (name, vec![stage])
                }
                Edit::Remove(name) => (name, vec![]),
            };
            if name.trim().is_empty() {
                return Err(Error::EmptyName);
            }
            if name.contains('#') {
                return Err(Error::Unknown(name));
            }
            batch.push((name, nodes));
        }
        self.commit(batch, false)
    }
    fn commit(&mut self, batch: lang::Batch, replace: bool) -> Result<(), Error> {
        let old = &self.graph;
        let mut instances = if replace {
            HashSet::new()
        } else {
            self.instances.clone()
        };
        let mut touched = HashSet::new();
        for (name, nodes) in &batch {
            if !touched.insert(name.as_str()) {
                return Err(Error::Duplicate(name.clone()));
            }
            if !replace
                && name
                    .split_once('.')
                    .is_some_and(|(owner, _)| self.instances.contains(owner))
            {
                return Err(Error::InvalidParameter("edit the instance, not a port"));
            }
            if !replace
                && let Some((_, kind)) = self.definition.inputs.iter().find(|(k, _)| k == name)
            {
                let [stage] = nodes.as_slice() else {
                    return Err(Error::Duplicate(name.clone()));
                };
                let Node::Bitmap(bitmap) = stage.node.as_ref() else {
                    return Err(Error::Duplicate(name.clone()));
                };
                if bitmap.kind() != *kind {
                    return Err(
                        stage.error(Error::InvalidParameter("bitmap kind does not match input"))
                    );
                }
            } else if !replace && matches!(old.node(name).map(Arc::as_ref), Some(Node::Input(_))) {
                return Err(Error::Duplicate(name.clone()));
            }
            if nodes
                .iter()
                .any(|s| s.name.split_once('.').is_some_and(|(root, _)| root == name))
            {
                instances.insert(name.clone());
            } else {
                instances.remove(name);
            }
            if nodes.is_empty() && old.node(name).is_none() && !self.instances.contains(name) {
                return Err(Error::Unknown(name.clone()));
            }
        }
        // Discard the entire previous expression, including anonymous stages.
        let mut next: BTreeMap<Arc<str>, Stage> = if replace {
            BTreeMap::new()
        } else {
            old.nodes
                .iter()
                .map(|s| (s.name.clone(), s.clone()))
                .collect()
        };
        next.retain(|key, _| {
            let root = key.split('#').next().unwrap();
            !touched.contains(root)
                && !root.split_once('.').is_some_and(|(owner, _)| {
                    self.instances.contains(owner) && touched.contains(owner)
                })
        });
        // A pre-existing Rust binding like "a.extra" must not become a fake port.
        for key in next.keys() {
            if let Some((owner, _)) = key.split_once('.')
                && instances.contains(owner)
                && touched.contains(owner)
            {
                return Err(Error::Duplicate(key.to_string()));
            }
        }
        for (_, nodes) in batch {
            for stage in nodes {
                let key = stage.name.clone();
                if next.insert(key.clone(), stage).is_some() {
                    return Err(Error::Duplicate(key.to_string()));
                }
            }
        }
        if !replace {
            for port in self.definition.outputs() {
                if !next.contains_key(port.as_str()) {
                    return Err(Error::Unknown(port.clone()));
                }
            }
        }
        let graph = build(&next)?;
        // Unchanged nodes keep their id without looking it up again.
        let mut ids = Vec::with_capacity(graph.nodes.len());
        let mut kept = Vec::with_capacity(graph.nodes.len());
        for Stage { name, node, .. } in &graph.nodes {
            let inputs: Vec<_> = node.inputs().filter_map(|k| graph.position(k)).collect();
            let before = old.position(name);
            let id = match (node.as_ref(), before) {
                (Node::Copy(_), _) => ids[inputs[0]],
                // Reading a region through a gray socket is a conversion, not an alias.
                (Node::Socket(k, kind), _) if graph.kind(k) == *kind => ids[inputs[0]],
                (Node::Model(_), _) => self.identities.id(node, vec![old.set as u64]),
                (_, Some(i))
                    if Arc::ptr_eq(&old.nodes[i].node, node) && inputs.iter().all(|&k| kept[k]) =>
                {
                    self.ids[i]
                }
                _ => self
                    .identities
                    .id(node, inputs.iter().map(|&k| ids[k]).collect()),
            };
            kept.push(before.is_some_and(|i| self.ids[i] == id));
            ids.push(id);
        }
        if old
            .nodes
            .iter()
            .any(|s| matches!(s.node.as_ref(), Node::Bitmap(_)))
        {
            self.identities
                .discard_unused_bitmaps(&ids.iter().copied().collect());
        }
        let left = self
            .identities
            .sweep(ids.iter().copied().chain(self.cache.ids()));
        if let Some(left) = left {
            self.cache.forget(|id| left.contains(&id));
        }
        self.ids = ids;
        self.instances = instances;
        let set = self.graph.set;
        self.graph = graph;
        self.graph.set = set;
        self.graph.several = self.graph.nodes.iter().any(|s| match s.node.as_ref() {
            Node::Model(model) => model.sets().len() > 1,
            _ => false,
        });
        Ok(())
    }
}

fn build(nodes: &BTreeMap<Arc<str>, Stage>) -> Result<Graph, Error> {
    let mut graph = Graph::default();
    let mut active = HashSet::new();
    let mut done = HashSet::new();
    for root in nodes.keys() {
        let mut stack = vec![(root.as_ref(), &nodes[root], false)];
        while let Some((name, user, exit)) = stack.pop() {
            if done.contains(name) {
                continue;
            }
            let stage = nodes.get(name).ok_or_else(|| {
                let prefix = format!("{name}.");
                user.error(
                    if nodes
                        .range(Arc::from(prefix.as_str())..)
                        .next()
                        .is_some_and(|(k, _)| k.starts_with(&prefix))
                    {
                        Error::Composite(format!("ambiguous instance {name}: specify .port"))
                    } else {
                        Error::Unknown(name.into())
                    },
                )
            })?;
            if exit {
                graph
                    .insert_stage(stage.clone())
                    .map_err(|e| stage.error(e))?;
                done.insert(name);
                active.remove(name);
            } else {
                if !active.insert(name) {
                    return Err(stage.error(Error::Cycle(name.into())));
                }
                stack.push((name, stage, true));
                stack.extend(stage.node.inputs().map(|key| (key, stage, false)));
            }
        }
    }
    Ok(graph)
}
