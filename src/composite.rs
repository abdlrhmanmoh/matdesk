//! File-local graph definitions lowered to ordinary session nodes, not runtime kernels.
use crate::graph::{Origin, Stage};
use crate::{Error, Kind, Node, lang, lang::Batch};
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
fn version_header(position: usize, line: usize, text: &str) -> Result<u32, Error> {
    let error = |message: &str| Error::Syntax {
        line,
        message: message.into(),
    };
    if position > 0 {
        return Err(error("the version header must be the first statement"));
    }
    let digits = !text.is_empty() && text.bytes().all(|c| c.is_ascii_digit());
    if !digits {
        return Err(error("expected a version number, e.g. matdesk 1"));
    }
    let version = text.parse().unwrap_or(u32::MAX);
    if !(1..=crate::VERSION).contains(&version) {
        return Err(Error::UnsupportedVersion { line, version });
    }
    Ok(version)
}
fn declared(line: usize, graph: Option<Arc<str>>, name: &str, cause: Error) -> Error {
    let call = None;
    Error::Node(Box::new(Origin { line, call, graph }.error(name, cause)))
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
#[derive(Clone, Debug, Default)]
pub(crate) struct Definition {
    /// As declared by this text alone; `None` reads as version 1 or, in a patch,
    /// as the version of the document.
    pub version: Option<u32>,
    pub name: String,
    pub inputs: Vec<(String, Kind)>,
    pub defaults: Params,
    pub imports: BTreeMap<String, Arc<Definition>>,
    body: Vec<(usize, String)>,
    outputs: Vec<String>,
}
struct Loader<'a> {
    observe: &'a mut dyn FnMut(&Path),
    active: Vec<PathBuf>,
    loaded: HashMap<PathBuf, Arc<Definition>>,
}
impl Loader<'_> {
    fn file(&mut self, path: &Path) -> Result<Arc<Definition>, Error> {
        (self.observe)(path);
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
        let def = Definition::parse(&source, Some((self, key.parent().unwrap()))).map_err(|e| {
            Error::File {
                path: key.clone(),
                cause: Box::new(e),
            }
        })?;
        self.active.pop();
        let def = Arc::new(def);
        self.loaded.insert(key, def.clone());
        Ok(def)
    }
}
// Keep physical newlines in logical statements for argument diagnostics.
fn statements(source: &str) -> Vec<(usize, String)> {
    let mut result = Vec::new();
    let mut current = String::new();
    let mut start = 1;
    let mut depth = 0usize;
    for (i, line) in source.lines().enumerate() {
        let mut quoted = false;
        for c in line.chars() {
            if c == '"' {
                quoted = !quoted;
            }
            if !quoted {
                if c == '#' {
                    break;
                }
                if c == ';' {
                    if !current.is_empty() {
                        result.push((start, std::mem::take(&mut current)));
                    }
                    depth = 0;
                    continue;
                }
                if current.ends_with('\n') && depth == 0 && !c.is_whitespace() && c != '|' {
                    result.push((start, std::mem::take(&mut current)));
                }
                match c {
                    '(' => depth += 1,
                    ')' => depth = depth.saturating_sub(1),
                    _ => {}
                }
            }
            if c.is_whitespace() && (current.is_empty() || current.ends_with('\n')) {
                continue;
            }
            if current.is_empty() {
                start = i + 1;
            }
            current.push(c);
        }
        if !current.is_empty() {
            current.push('\n');
        }
    }
    if !current.is_empty() {
        result.push((start, current));
    }
    result
}

impl Definition {
    pub fn load(path: &Path, observe: &mut dyn FnMut(&Path)) -> Result<Arc<Self>, Error> {
        Loader {
            observe,
            active: Vec::new(),
            loaded: HashMap::new(),
        }
        .file(path)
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
    pub fn version(&self) -> u32 {
        self.version.unwrap_or(1)
    }
    pub fn patch(&self, mut patch: Self) -> Result<Batch, Error> {
        if !patch.outputs.is_empty() {
            return Err(err("declare outputs in a complete graph, not a patch"));
        }
        if patch.version.is_some_and(|v| v != self.version()) {
            return Err(err(format!(
                "patch declares version {}, the document is version {}",
                patch.version(),
                self.version()
            )));
        }
        patch.version = self.version;
        if !patch.imports.is_empty() {
            return Err(err("local definitions require a complete graph"));
        }
        patch.imports = self.imports.clone();
        patch.name = self.name.clone();
        patch.expand("", &self.defaults, &mut 65536)
    }
    fn header(&mut self, header: &str) -> Result<(), Error> {
        let (name, args) = header
            .strip_suffix(')')
            .and_then(|s| s.split_once('('))
            .ok_or_else(|| err("expected Name(input:gray, key=value)"))?;
        self.name = ident(name.trim())?.into();
        let mut seen = HashSet::new();
        if args.trim().is_empty() {
            return Ok(());
        }
        for arg in args.split(',') {
            let (key, value) = arg
                .split_once([':', '='])
                .ok_or_else(|| err("expected input:type or key=value"))?;
            let key = ident(key.trim())?;
            if !seen.insert(key) {
                return Err(Error::Duplicate(key.into()));
            }
            let value = value.trim();
            if arg.contains(':') {
                let kind = match value {
                    "gray" => Kind::Gray,
                    "color" => Kind::Color,
                    "normal" => Kind::Normal,
                    "path" => Kind::Path,
                    "region" => Kind::Region,
                    _ => return Err(err(format!("unknown field type {value}"))),
                };
                self.inputs.push((key.into(), kind));
            } else {
                if !value.parse::<f32>().is_ok_and(f32::is_finite) {
                    return Err(err(format!("expected finite number for {key}")));
                }
                self.defaults.insert(key.into(), value.into());
            }
        }
        Ok(())
    }
    fn parse(source: &str, mut loader: Option<(&mut Loader, &Path)>) -> Result<Self, Error> {
        let mut def = Self::default();
        let mut local: Option<Self> = None;
        for (i, (line, statement)) in statements(source).into_iter().enumerate() {
            let s = statement.trim();
            if let Some(header) = s
                .strip_prefix("local ")
                .filter(|h| !h.trim_start().starts_with('='))
            {
                if local.is_some() {
                    return Err(Error::Syntax {
                        line,
                        message: "nested local graph".into(),
                    });
                }
                let mut child = Self {
                    version: def.version,
                    ..Self::default()
                };
                child.header(header).map_err(|e| Error::Syntax {
                    line,
                    message: e.to_string(),
                })?;
                local = Some(child);
                continue;
            }
            if s == "end"
                && let Some(child) = local.take()
            {
                if child.outputs.is_empty() {
                    return Err(Error::Syntax {
                        line,
                        message: "local graph needs an output".into(),
                    });
                }
                let name = child.name.clone();
                if def.imports.insert(name.clone(), Arc::new(child)).is_some() {
                    return Err(Error::Duplicate(name));
                }
                continue;
            }
            if let Some(version) = statement
                .strip_prefix("matdesk ")
                .filter(|s| !s.trim_start().starts_with('='))
            {
                def.version = Some(version_header(i, line, version.trim())?);
                continue;
            }
            local
                .as_mut()
                .unwrap_or(&mut def)
                .statement(line, &statement, &mut loader)
                .map_err(|e| match e {
                    Error::Composite(message) => Error::Syntax { line, message },
                    Error::Duplicate(name) => {
                        declared(line, None, &name.clone(), Error::Duplicate(name))
                    }
                    e => e,
                })?;
        }
        if local.is_some() {
            return Err(err("missing end for local graph"));
        }
        if !def.name.is_empty() && def.outputs.is_empty() {
            return Err(err(format!("{} has no outputs", def.name)));
        }
        if def.imports.contains_key(&def.name) {
            return Err(Error::Duplicate(def.name));
        }
        Ok(def)
    }
    fn statement(
        &mut self,
        line: usize,
        statement: &str,
        loader: &mut Option<(&mut Loader, &Path)>,
    ) -> Result<(), Error> {
        let def = self;
        let s = statement.trim();
        if let Some(header) = s
            .strip_prefix("graph ")
            .filter(|s| !s.trim_start().starts_with('='))
        {
            if !def.name.is_empty() {
                return Err(err("multiple graph headers"));
            }
            def.header(header)?;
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
                    .ok_or_else(|| err("expected import \"file.matdesk\""))?,
            );
            if path.is_absolute() || path.extension().is_none_or(|x| x != "matdesk") {
                return Err(err("expected relative .matdesk import"));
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
            def.body.push((line, s.into()));
        }
        Ok(())
    }
    pub fn compile(&self) -> Result<Batch, Error> {
        let mut batch = self.expand("", &self.defaults, &mut 65536)?;
        for (key, kind) in &self.inputs {
            batch.push((key.clone(), vec![Stage::new(key, Node::Input(*kind))]));
        }
        Ok(batch)
    }
    pub fn expand(&self, scope: &str, params: &Params, budget: &mut usize) -> Result<Batch, Error> {
        let mut batch = Batch::new();
        // Lines in the root document need no graph name.
        let graph: Option<Arc<str>> = (!scope.is_empty()).then(|| self.name.as_str().into());
        let mut seen: HashSet<_> = self
            .inputs
            .iter()
            .map(|(k, _)| format!("{scope}{k}"))
            .collect();
        for (line, s) in &self.body {
            *budget = budget
                .checked_sub(1)
                .ok_or_else(|| err("expanded statement limit"))?;
            let binding = lang::parse(s, *line, scope, params, self, graph.as_ref(), budget)?;
            if !binding.1.iter().any(|s| *s.name == *binding.0)
                && self
                    .outputs
                    .iter()
                    .any(|port| port == &binding.0[scope.len()..])
            {
                let cause = err("ambiguous instance: export a .port");
                return Err(declared(*line, graph, &binding.0, cause));
            }
            if !seen.insert(binding.0.clone()) {
                let cause = Error::Duplicate(binding.0.clone());
                return Err(declared(*line, graph, &binding.0, cause));
            }
            batch.push(binding);
        }
        Ok(batch)
    }
    pub fn interface(&self, graph: &crate::Graph) -> String {
        let args = self
            .inputs
            .iter()
            .map(|(key, kind)| format!("{key}:{kind:?}"))
            .chain(self.defaults.iter().map(|(k, v)| format!("{k}={v}")))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_keep_the_document_version() {
        let version = |version| Definition {
            version,
            ..Definition::default()
        };
        // Pretend that a later version exists.
        let document = version(Some(2));
        assert!(document.patch(version(None)).is_ok());
        assert!(document.patch(version(Some(2))).is_ok());
        assert!(document.patch(version(Some(1))).is_err());
        assert!(version(None).patch(version(Some(1))).is_ok());
        assert!(version(None).patch(version(Some(2))).is_err());
    }

    #[test]
    fn bundled_graphs_declare_a_version() {
        for generator in crate::bundled::GENERATORS.iter() {
            assert!(generator.definition.version.is_some());
        }
    }
}
