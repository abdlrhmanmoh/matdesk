use crate::composite::Definition;
use crate::{Error, Graph, Node, Run, graph::Stage, lang, pbr::Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
};

#[derive(Debug)]
pub enum Edit {
    Set(String, Node),
    Remove(String),
}

/// Entry weights count owned buffers, conservatively charging aliases separately.
#[derive(Clone, Debug)]
pub(crate) struct Cache {
    entries: HashMap<String, (Arc<Value>, u64)>,
    age: BTreeMap<u64, String>,
    clock: u64,
    bytes: usize,
    budget: usize,
}

impl Default for Cache {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            age: BTreeMap::new(),
            clock: 0,
            bytes: 0,
            budget: 512 * 1024 * 1024,
        }
    }
}

impl Cache {
    pub(crate) fn get(&self, name: &str) -> Option<&Arc<Value>> {
        self.entries.get(name).map(|e| &e.0)
    }

    fn retain(&mut self, mut keep: impl FnMut(&str, &Value) -> bool) {
        self.entries.retain(|name, (value, age)| {
            if keep(name, value) {
                return true;
            }
            self.bytes -= value.buffer_bytes();
            self.age.remove(age);
            false
        });
    }

    pub(crate) fn resize(&mut self, dims: [u32; 2]) {
        self.retain(|_, value| value.fits(dims));
    }

    fn trim(&mut self) {
        while self.bytes > self.budget {
            let (_, name) = self.age.pop_first().unwrap();
            self.bytes -= self.entries.remove(&name).unwrap().0.buffer_bytes();
        }
    }

    pub(crate) fn record(&mut self, name: &str, value: &Arc<Value>) {
        let weight = value.buffer_bytes();
        if weight > self.budget || self.budget == 0 {
            return;
        }
        self.clock += 1;
        if let Some((_, stamp)) = self.entries.get_mut(name) {
            self.age.remove(stamp);
            *stamp = self.clock;
        } else {
            self.entries
                .insert(name.into(), (Arc::clone(value), self.clock));
            self.bytes += weight;
        }
        self.age.insert(self.clock, name.into());
        self.trim();
    }
}

/// A named graph and a byte-bounded cache of successful results.
#[derive(Default, Debug)]
pub struct Session {
    definition: Arc<Definition>,
    instances: HashSet<String>,
    graph: Graph,
    cache: Cache,
}

impl Session {
    pub fn graph(&self) -> &Graph {
        &self.graph
    }
    pub fn clear_cache(&mut self) {
        self.cache.retain(|_, _| false)
    }
    /// Limit cached buffer bytes (default 512 MiB); zero disables caching.
    pub fn set_cache_budget(&mut self, bytes: usize) {
        self.cache.budget = bytes;
        self.cache.trim();
    }
    /// Buffer capacity charged to cached entries, including aliases.
    pub fn cache_bytes(&self) -> usize {
        self.cache.bytes
    }
    pub fn evaluate(
        &mut self,
        targets: &[&str],
        width: u32,
        height: u32,
    ) -> Result<Run<'_>, Error> {
        self.graph
            .run(targets, width, height, Some(&mut self.cache), false)
    }
    /// Like evaluate, but release non-target fields after their last use unless cached.
    pub fn evaluate_outputs(
        &mut self,
        targets: &[&str],
        width: u32,
        height: u32,
    ) -> Result<Run<'_>, Error> {
        self.graph
            .run(targets, width, height, Some(&mut self.cache), true)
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
        let path = path.as_ref();
        let definition = Definition::load(path)?;
        self.replace(definition).map_err(|e| Error::File {
            path: path.into(),
            cause: Box::new(e),
        })
    }
    fn replace(&mut self, definition: Arc<Definition>) -> Result<(), Error> {
        self.commit(definition.compile()?, true)?;
        self.definition = definition;
        Ok(())
    }
    pub fn interface(&self) -> String {
        self.definition.interface(&self.graph)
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
            if !replace && matches!(old.node(name).map(Arc::as_ref), Some(Node::Input(_))) {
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
        let mut next = if replace {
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
                return Err(Error::Duplicate(key.clone()));
            }
        }
        for (_, nodes) in batch {
            for stage in nodes {
                let key = stage.name.clone();
                if next.insert(key.clone(), stage).is_some() {
                    return Err(Error::Duplicate(key));
                }
            }
        }
        if !replace {
            for port in self.definition.outputs() {
                if !next.contains_key(port) {
                    return Err(Error::Unknown(port.clone()));
                }
            }
        }
        let graph = build(&next)?;
        // Topological order propagates dirtiness even through uncached nodes.
        let mut dirty = HashSet::new();
        for Stage { name, node, .. } in &graph.nodes {
            if !old
                .node(name)
                .is_some_and(|before| Arc::ptr_eq(before, node) || same(before, node))
                || node.inputs().any(|k| dirty.contains(k))
            {
                dirty.insert(name.as_str());
            }
        }
        self.cache
            .retain(|name, _| next.contains_key(name) && !dirty.contains(name));
        self.instances = instances;
        self.graph = graph;
        Ok(())
    }
}

// f32 equality alone would incorrectly reuse pixels after a signed-zero edit.
fn same(a: &Node, b: &Node) -> bool {
    a == b
        && a.parameters()
            .into_iter()
            .map(f32::to_bits)
            .eq(b.parameters().into_iter().map(f32::to_bits))
}

fn build(nodes: &BTreeMap<String, Stage>) -> Result<Graph, Error> {
    let mut graph = Graph::default();
    let mut active = HashSet::new();
    let mut done = HashSet::new();
    for root in nodes.keys() {
        let mut stack = vec![(root.as_str(), &nodes[root], false)];
        while let Some((name, user, exit)) = stack.pop() {
            if done.contains(name) {
                continue;
            }
            let stage = nodes.get(name).ok_or_else(|| {
                let prefix = format!("{name}.");
                user.error(
                    if nodes
                        .range(prefix.clone()..)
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
