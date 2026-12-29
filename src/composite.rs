//! File-local graph definitions lowered to ordinary session nodes, not runtime kernels.
use crate::{Error, Node, lang, lang::Batch};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

// Preserve the literal until its use site: u64 seeds must never round through f32.
pub(crate) type Params = BTreeMap<String, String>;
fn err(message: impl Into<String>) -> Error {
    Error::Composite(message.into())
}
fn ident(s: &str) -> Result<&str, Error> {
    if s.is_empty()
        || s.as_bytes()[0].is_ascii_digit()
        || !s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Err(err(format!("invalid name `{s}`")));
    }
    Ok(s)
}
fn signature<'a>(s: &'a str, parent: &Params) -> Result<(&'a str, Params), Error> {
    let (name, args) = s
        .strip_suffix(')')
        .and_then(|s| s.split_once('('))
        .ok_or_else(|| err("expected Name(key=value, ...)"))?;
    let mut values = Params::new();
    if !args.trim().is_empty() {
        for arg in args.split(',') {
            let (key, value) = arg
                .split_once('=')
                .ok_or_else(|| err("expected key=value"))?;
            let key = ident(key.trim())?;
            let value = value.trim();
            let value = if let Some(k) = value.strip_prefix('$') {
                parent
                    .get(k)
                    .ok_or_else(|| err(format!("unknown parameter ${k}")))?
            } else {
                value
            };
            if !value.parse::<f32>().is_ok_and(f32::is_finite) {
                return Err(err(format!("expected finite number for {key}")));
            }
            if values.insert(key.into(), value.into()).is_some() {
                return Err(Error::Duplicate(key.into()));
            }
        }
    }
    Ok((ident(name.trim())?, values))
}

#[derive(Debug, Default)]
pub(crate) struct Definition {
    name: String,
    defaults: Params,
    imports: BTreeMap<String, Arc<Definition>>,
    body: Vec<(usize, String)>,
    outputs: Vec<String>,
}
#[derive(Default)]
struct Loader {
    active: Vec<PathBuf>,
    loaded: HashMap<PathBuf, Arc<Definition>>,
}
impl Loader {
    fn file(&mut self, path: &Path) -> Result<Arc<Definition>, Error> {
        let io = |e| err(format!("{}: {e}", path.display()));
        let key = path.canonicalize().map_err(io)?;
        if let Some(def) = self.loaded.get(&key) {
            return Ok(def.clone());
        }
        if self.active.contains(&key) {
            return Err(err(format!(
                "recursive import cycle: {:?} -> {}",
                self.active,
                key.display()
            )));
        }
        if self.active.len() >= 32 {
            return Err(err("import depth limit"));
        }
        self.active.push(key.clone());
        let source = fs::read_to_string(&key).map_err(io)?;
        let def = Definition::parse(&source, Some((self, key.parent().unwrap())))
            .map_err(|e| err(format!("{}: {e}", key.display())))?;
        self.active.pop();
        let def = Arc::new(def);
        self.loaded.insert(key, def.clone());
        Ok(def)
    }
}
impl Definition {
    pub fn load(path: &Path) -> Result<Arc<Self>, Error> {
        Loader::default().file(path)
    }
    pub fn inline(source: &str) -> Result<Self, Error> {
        Self::parse(source, None)
    }
    pub fn named(&self) -> bool {
        !self.name.is_empty()
    }
    pub fn outputs(&self) -> &[String] {
        &self.outputs
    }
    pub fn patch(&self, mut patch: Self) -> Result<Batch, Error> {
        if !patch.outputs.is_empty() {
            return Err(err("declare outputs in a complete graph, not a patch"));
        }
        patch.imports = self.imports.clone();
        patch.name = self.name.clone();
        patch.expand("", &self.defaults, &mut 65536)
    }
    fn parse(source: &str, mut loader: Option<(&mut Loader, &Path)>) -> Result<Self, Error> {
        let mut def = Self::default();
        for (i, line) in source.lines().enumerate() {
            for s in line
                .split('#')
                .next()
                .unwrap()
                .split(';')
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                if let Some(header) = s
                    .strip_prefix("graph ")
                    .filter(|s| !s.trim_start().starts_with('='))
                {
                    if !def.name.is_empty() {
                        return Err(err("multiple graph headers"));
                    }
                    let (name, defaults) = signature(header, &Params::new())?;
                    def.name = name.into();
                    def.defaults = defaults;
                } else if let Some(import) = s
                    .strip_prefix("import ")
                    .filter(|s| !s.trim_start().starts_with('='))
                {
                    let (loader, dir) = loader
                        .as_mut()
                        .ok_or_else(|| err("imports require Session::load"))?;
                    let path = Path::new(
                        import
                            .trim()
                            .strip_prefix('"')
                            .and_then(|s| s.strip_suffix('"'))
                            .ok_or_else(|| err("expected import \"file.strata\""))?,
                    );
                    if path.is_absolute() || path.extension().is_none_or(|x| x != "strata") {
                        return Err(err("expected relative .strata import"));
                    }
                    let child = loader.file(&dir.join(path))?;
                    if child.name.is_empty() {
                        return Err(err(format!("missing graph header in {}", path.display())));
                    }
                    let name = child.name.clone();
                    if def.imports.insert(name.clone(), child).is_some() {
                        return Err(Error::Duplicate(name));
                    }
                } else {
                    let s = if let Some(out) = s
                        .strip_prefix("out ")
                        .filter(|s| !s.trim_start().starts_with('='))
                    {
                        let (key, _) = out
                            .split_once('=')
                            .ok_or_else(|| err("expected out name = expression"))?;
                        def.outputs.push(ident(key.trim())?.into());
                        out
                    } else {
                        s
                    };
                    def.body.push((i + 1, s.into()));
                }
            }
        }
        if !def.name.is_empty() && def.outputs.is_empty() {
            return Err(err(format!("{} has no outputs", def.name)));
        }
        if def.imports.contains_key(&def.name) {
            return Err(Error::Duplicate(def.name));
        }
        Ok(def)
    }
    pub fn compile(&self) -> Result<Batch, Error> {
        self.expand("", &self.defaults, &mut 65536)
    }
    fn expand(&self, scope: &str, params: &Params, budget: &mut usize) -> Result<Batch, Error> {
        let mut batch = Batch::new();
        let mut seen = HashSet::new();
        for (line, s) in &self.body {
            *budget = budget
                .checked_sub(1)
                .ok_or_else(|| err("expanded statement limit"))?;
            let binding = if let Some((key, call)) = s
                .split_once('=')
                .and_then(|(k, v)| Some((k.trim(), v.trim().strip_prefix('@')?)))
            {
                let owner = format!("{scope}{}", ident(key)?);
                if self.outputs.iter().any(|k| k == key) {
                    return Err(err("export an instance.port, not a whole instance"));
                }
                let (name, args) = signature(call, params)?;
                if name == self.name {
                    return Err(err(format!("recursive graph {name} at {owner}")));
                }
                let child = self
                    .imports
                    .get(name)
                    .ok_or_else(|| err(format!("unknown graph {name} at {owner}")))?;
                let mut values = child.defaults.clone();
                for (k, v) in args {
                    *values
                        .get_mut(&k)
                        .ok_or_else(|| err(format!("unknown parameter {owner}.{k}")))? = v;
                }
                // '#' is reserved by Session for owned stages; only aliases cross the boundary.
                let inner = format!("{owner}#");
                let mut nodes: Vec<_> = child
                    .expand(&inner, &values, budget)
                    .map_err(|e| err(format!("{owner} @{name}: {e}")))?
                    .into_iter()
                    .flat_map(|(_, nodes)| nodes)
                    .collect();
                for port in &child.outputs {
                    nodes.push((
                        format!("{owner}.{port}"),
                        Node::Copy(format!("{inner}{port}")),
                    ))
                }
                (owner, nodes)
            } else {
                lang::parse(s, *line, scope, params)?
            };
            if !seen.insert(binding.0.clone()) {
                return Err(Error::Duplicate(binding.0));
            }
            batch.push(binding);
        }
        Ok(batch)
    }
    pub fn interface(&self, graph: &crate::Graph) -> String {
        let args = self
            .defaults
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "{}({args}) -> {}",
            if self.name.is_empty() {
                "<root>"
            } else {
                &self.name
            },
            self.outputs
                .iter()
                .map(|port| format!("{port}:{:?}", graph.kind(port)))
                .collect::<Vec<_>>()
                .join(", ")
        )
    }
}
