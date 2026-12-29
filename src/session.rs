use crate::{Error, Field, Graph, Node, Run, lang};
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
    graph: Graph,
    cache: HashMap<String, Arc<Field>>,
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
    /// Parse and commit a patch, retaining unmentioned bindings.
    pub fn apply(&mut self, source: &str) -> Result<(), Error> {
        self.commit(lang::parse(source)?)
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
        self.commit(batch)
    }
    fn commit(&mut self, batch: lang::Batch) -> Result<(), Error> {
        let old: BTreeMap<_, _> = self.graph.nodes.iter().cloned().collect();
        let mut touched = HashSet::new();
        for (name, nodes) in &batch {
            if !touched.insert(name.as_str()) {
                return Err(Error::Duplicate(name.clone()));
            }
            if nodes.is_empty() && !old.contains_key(name) {
                return Err(Error::Unknown(name.clone()));
            }
        }
        // Discard the entire previous expression, including anonymous stages.
        let mut next = old.clone();
        next.retain(|key, _| !touched.contains(key.split('#').next().unwrap()));
        for (_, nodes) in batch {
            next.extend(nodes)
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
        self.graph = graph;
        Ok(())
    }
}

// f32 equality alone would incorrectly reuse pixels after a signed-zero edit.
fn same(a: &Node, b: &Node) -> bool {
    match (a, b) {
        (Node::Constant(x), Node::Constant(y)) => x.to_bits() == y.to_bits(),
        (Node::Clamp { min: x, max: y, .. }, Node::Clamp { min: u, max: v, .. }) => {
            a == b && x.to_bits() == u.to_bits() && y.to_bits() == v.to_bits()
        }
        _ => a == b,
    }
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
            let node = nodes.get(name).ok_or_else(|| Error::Unknown(name.into()))?;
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
