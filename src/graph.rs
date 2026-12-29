use crate::{Error, Field, Noise};
use std::collections::{HashMap, HashSet};

/// All nodes produce grayscale fields. Constants broadcast across the run domain.
#[derive(Debug)]
pub enum Node {
    Constant(f32),
    Noise(Noise),
    Add(String, String),
    Multiply(String, String),
    Clamp { input: String, min: f32, max: f32 },
}

impl Node {
    fn inputs(&self) -> impl Iterator<Item = &str> {
        match self {
            Self::Constant(_) | Self::Noise(_) => [None, None],
            Self::Add(a, b) | Self::Multiply(a, b) => [Some(a.as_str()), Some(b.as_str())],
            Self::Clamp { input, .. } => [Some(input.as_str()), None],
        }
        .into_iter()
        .flatten()
    }
}

#[derive(Default, Debug)]
pub struct Graph {
    nodes: Vec<(String, Node)>,
    indices: HashMap<String, usize>,
}

/// One run retains each requested result and its ancestors in evaluation order.
#[derive(Debug)]
pub struct Run<'a> {
    fields: HashMap<&'a str, Field>,
    order: Vec<&'a str>,
}
impl<'a> Run<'a> {
    pub fn get(&self, name: &str) -> Option<&Field> {
        self.fields.get(name)
    }
    pub fn evaluated(&self) -> &[&'a str] {
        &self.order
    }
}

impl Graph {
    /// Inputs must already exist, so cycles cannot be introduced.
    pub fn insert(&mut self, name: &str, node: Node) -> Result<(), Error> {
        if name.trim().is_empty() {
            return Err(Error::EmptyName);
        }
        if self.indices.contains_key(name) {
            return Err(Error::Duplicate(name.into()));
        }
        match &node {
            Node::Constant(x) if !x.is_finite() => return Err(Error::NonFinite),
            Node::Clamp { min, max, .. } if !min.is_finite() || !max.is_finite() || min > max => {
                return Err(Error::InvalidClamp);
            }
            _ => {}
        }
        for input in node.inputs() {
            self.index(input)?;
        }
        self.indices.insert(name.into(), self.nodes.len());
        self.nodes.push((name.into(), node));
        Ok(())
    }
    fn index(&self, name: &str) -> Result<usize, Error> {
        self.indices
            .get(name)
            .copied()
            .ok_or_else(|| Error::Unknown(name.into()))
    }
    pub fn evaluate(&self, targets: &[&str], width: u32, height: u32) -> Result<Run<'_>, Error> {
        if targets.is_empty() {
            return Err(Error::NoTargets);
        }
        let mut stack = targets
            .iter()
            .map(|name| self.index(name))
            .collect::<Result<Vec<_>, _>>()?;
        let mut needed = HashSet::new();
        while let Some(i) = stack.pop() {
            if needed.insert(i) {
                stack.extend(self.nodes[i].1.inputs().map(|name| self.indices[name]));
            }
        }
        let mut plan: Vec<_> = needed.into_iter().collect();
        plan.sort_unstable();
        let mut run = Run {
            fields: HashMap::new(),
            order: Vec::new(),
        };
        for i in plan {
            let (name, node) = &self.nodes[i];
            let input = |key: &String| run.fields[key.as_str()].pixels();
            let field = match node {
                Node::Noise(noise) => noise.render(width, height)?,
                Node::Constant(x) => Field::generate(width, height, |_| *x)?,
                Node::Add(a, b) | Node::Multiply(a, b) => {
                    let (a, b) = (input(a), input(b));
                    Field::generate(width, height, |i| {
                        if matches!(node, Node::Add(..)) {
                            a[i] + b[i]
                        } else {
                            a[i] * b[i]
                        }
                    })?
                }
                Node::Clamp {
                    input: key,
                    min,
                    max,
                } => {
                    let values = input(key);
                    Field::generate(width, height, |i| values[i].clamp(*min, *max))?
                }
            };
            run.fields.insert(name, field);
            run.order.push(name);
        }
        Ok(run)
    }
}
