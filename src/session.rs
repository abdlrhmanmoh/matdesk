use crate::composite::Definition;
use crate::{Error, Graph, Node, Run, lang, pbr::Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
};

#[derive(Debug)]
pub enum Edit {
    Set(String, Node),
    Remove(String),
}

/// A named graph and the most recent successful field per node.
#[derive(Default, Debug)]
pub struct Session {
    definition: Arc<Definition>,
    instances: HashSet<String>,
    graph: Graph,
    cache: HashMap<String, Arc<Value>>,
}

impl Session {
    pub fn graph(&self) -> &Graph {
        &self.graph
    }
    pub fn clear_cache(&mut self) {
        self.cache.clear()
    }
    pub fn evaluate(
        &mut self,
        targets: &[&str],
        width: u32,
        height: u32,
    ) -> Result<Run<'_>, Error> {
        self.graph
            .run(targets, width, height, Some(&mut self.cache))
    }
    /// Apply a binding patch, or replace the entire document with a named graph.
    pub fn apply(&mut self, source: &str) -> Result<(), Error> {
        let input = Definition::inline(source)?;
        if input.named() {
            return self.replace(Arc::new(input));
        }
        self.commit(self.definition.patch(input)?, false)
    }
    /// Replace the document and its imports atomically, retaining clean cached fields.
    pub fn load(&mut self, path: impl AsRef<std::path::Path>) -> Result<(), Error> {
        let path = path.as_ref();
        let definition = Definition::load(path)?;
        self.replace(definition)
            .map_err(|e| Error::Composite(format!("{}: {e}", path.display())))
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
                    if let Some(key) = node.inputs().find(|key| key.contains('#')) {
                        return Err(Error::Unknown(key.into()));
                    }
                    (name.clone(), vec![(name, node)])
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
        let old: BTreeMap<_, _> = self.graph.nodes.iter().cloned().collect();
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
            if !replace && matches!(old.get(name), Some(Node::Input(_))) {
                return Err(Error::Duplicate(name.clone()));
            }
            if nodes
                .iter()
                .any(|(key, _)| key.split_once('.').is_some_and(|(root, _)| root == name))
            {
                instances.insert(name.clone());
            } else {
                instances.remove(name);
            }
            if nodes.is_empty() && !old.contains_key(name) && !self.instances.contains(name) {
                return Err(Error::Unknown(name.clone()));
            }
        }
        // Discard the entire previous expression, including anonymous stages.
        let mut next = if replace {
            BTreeMap::new()
        } else {
            old.clone()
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
            for (key, node) in nodes {
                if next.insert(key.clone(), node).is_some() {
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
        for (name, node) in &graph.nodes {
            if !old.get(name).is_some_and(|before| same(before, node))
                || node.inputs().any(|k| dirty.contains(k))
            {
                dirty.insert(name.as_str());
            }
        }
        self.cache
            .retain(|name, _| next.contains_key(name) && !dirty.contains(name.as_str()));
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

fn build(nodes: &BTreeMap<String, Node>) -> Result<Graph, Error> {
    let mut graph = Graph::default();
    let mut active = HashSet::new();
    let mut done = HashSet::new();
    for root in nodes.keys() {
        let mut stack = vec![(root.as_str(), false)];
        while let Some((name, exit)) = stack.pop() {
            if done.contains(name) {
                continue;
            }
            let node = nodes.get(name).ok_or_else(|| {
                let prefix = format!("{name}.");
                if nodes
                    .range(prefix.clone()..)
                    .next()
                    .is_some_and(|(k, _)| k.starts_with(&prefix))
                {
                    Error::Composite(format!("ambiguous instance {name}: specify .port"))
                } else {
                    Error::Unknown(name.into())
                }
            })?;
            if exit {
                graph.insert(name, node.clone())?;
                done.insert(name);
                active.remove(name);
            } else {
                if !active.insert(name) {
                    return Err(Error::Cycle(name.into()));
                }
                stack.push((name, true));
                stack.extend(node.inputs().map(|key| (key, false)));
            }
        }
    }
    Ok(graph)
}
