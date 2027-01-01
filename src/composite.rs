//! File-local graph definitions lowered to ordinary session nodes, not runtime kernels.
use crate::asset::{self, Asset, AssetKind, Files, Quotes};
use crate::choice::Chosen;
use crate::files::{rooted, shown};
use crate::graph::{Origin, Stage};
use crate::surface::{Declaration, Surface};
use crate::{Error, Kind, Node, Parameter, ParameterKind, json, lang, lang::Batch, parameter};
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
    /// Fields from the caller. Those with an entry in `defaults` can be left out.
    pub inputs: Vec<(String, Kind)>,
    pub defaults: Params,
    /// Declarations behind `defaults`, in header order.
    pub parameters: Vec<Parameter>,
    /// Physical size of one tile, if the graph states it.
    pub surface: Option<Declaration>,
    pub imports: BTreeMap<String, Arc<Definition>>,
    /// Pictures, drawings and fonts that the text names.
    pub files: Files,
    /// Stands in for the model of the text, or for one that the header asks for.
    pub chosen: Option<Chosen>,
    body: Vec<(usize, String)>,
    outputs: Vec<String>,
}
/// What the statements of one document share while they become steps.
pub(crate) struct Expansion {
    /// Statements that may still follow.
    left: usize,
    pub model: Option<Arc<crate::Model>>,
}
/// Header arguments. Commas inside a quoted description or a color do not separate.
fn arguments(text: &str) -> impl Iterator<Item = &str> {
    let mut quotes = Quotes::default();
    let mut depth = 0;
    text.split(move |c| {
        let quoted = quotes.next(c);
        match c {
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth -= 1,
            _ => {}
        }
        c == ',' && !quoted && depth == 0
    })
}
pub(crate) struct Loader<'a> {
    observe: &'a mut dyn FnMut(&Path),
    /// Canonical directory that every file must lie in.
    root: Option<PathBuf>,
    /// Text that stands in for one file, by canonical path.
    draft: Option<(PathBuf, &'a str)>,
    active: Vec<PathBuf>,
    loaded: HashMap<PathBuf, Arc<Definition>>,
    assets: HashMap<PathBuf, Result<Asset, String>>,
}
impl<'a> Loader<'a> {
    pub fn new(root: Option<PathBuf>, observe: &'a mut dyn FnMut(&Path)) -> Self {
        Self {
            observe,
            root,
            draft: None,
            active: Vec::new(),
            loaded: HashMap::new(),
            assets: HashMap::new(),
        }
    }
    /// The files that were read so far, and those that a model needed besides.
    pub fn read(self) -> Vec<PathBuf> {
        let further = self.assets.values().filter_map(|asset| match asset {
            Ok(Asset::Model(mesh)) => Some(mesh.files.clone()),
            _ => None,
        });
        let further: Vec<PathBuf> = further.flatten().collect();
        let assets = self.assets.into_keys().chain(further);
        self.loaded.into_keys().chain(assets).collect()
    }
    fn file(&mut self, path: &Path) -> Result<Arc<Definition>, Error> {
        (self.observe)(path);
        let io = |e| err(format!("{}: {e}", shown(path)));
        let draft = self.draft.as_ref().filter(|(key, _)| key == path);
        let key = match (&self.root, draft) {
            (_, Some((key, _))) => key.clone(),
            (None, None) => path.canonicalize().map_err(io)?,
            // One answer for missing and forbidden, so that a graph cannot probe the disk.
            (Some(root), None) => path
                .canonicalize()
                .ok()
                .filter(|key| key.starts_with(root) && key.is_file())
                .ok_or_else(|| {
                    let name = path.strip_prefix(root).unwrap_or(path);
                    err(format!("{}: no such graph in the folder", shown(name)))
                })?,
        };
        if let Some(def) = self.loaded.get(&key) {
            return Ok(def.clone());
        }
        if self.active.contains(&key) {
            return Err(err(format!(
                "recursive import cycle: {:?} -> {}",
                self.active,
                shown(&key)
            )));
        }
        if self.active.len() >= 32 {
            return Err(err("import depth limit"));
        }
        self.active.push(key.clone());
        let source = match &self.draft {
            Some((draft, text)) if *draft == key => (*text).to_owned(),
            _ => fs::read_to_string(&key).map_err(io)?,
        };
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
    /// A picture, drawing or font next to a graph, under the same limits as an import.
    pub fn asset(&mut self, dir: &Path, name: &str, kind: AssetKind) -> Result<Asset, String> {
        if rooted(Path::new(name)) || name.contains(':') {
            return Err(
                "copy the file into its folder and use a path relative to the graph".into(),
            );
        }
        let path = dir.join(name);
        (self.observe)(&path);
        let inside = |key: &PathBuf| self.root.as_ref().is_none_or(|root| key.starts_with(root));
        let key = path
            .canonicalize()
            .ok()
            .filter(|key| inside(key) && key.is_file())
            .ok_or_else(|| {
                let near = beside(dir, name);
                format!("no such file in the folder of the graph{near}")
            })?;
        if let Some(asset) = self.assets.get(&key) {
            return asset.clone();
        }
        let asset = kind.read(&key);
        self.assets.insert(key, asset.clone());
        asset
    }
}
/// Files of the same kind next to a graph, for a message about a missing one.
fn beside(dir: &Path, name: &str) -> String {
    let kind = AssetKind::of(name);
    let mut names: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| AssetKind::of(name) == kind)
        .collect();
    names.sort_unstable();
    names.truncate(8);
    match names.is_empty() {
        true => String::new(),
        false => format!("; it has {}", names.join(", ")),
    }
}
/// Every quoted text of a statement.
fn quoted(mut text: &str) -> impl Iterator<Item = String> {
    std::iter::from_fn(move || {
        let (literal, rest) = asset::unquote(&text[text.find('"')?..])?;
        text = rest;
        Some(literal)
    })
}
// Keep physical newlines in logical statements for argument diagnostics.
fn statements(source: &str) -> Vec<(usize, String)> {
    let mut result = Vec::new();
    let mut current = String::new();
    let mut start = 1;
    let mut depth = 0usize;
    // Editors on Windows may mark a text as UTF-8 at its start.
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    for (i, line) in source.lines().enumerate() {
        let mut quotes = Quotes::default();
        for c in line.chars() {
            if !quotes.next(c) {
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
        Loader::new(None, observe).file(path)
    }
    /// Load `path` below the canonical `root`, refusing files outside it. `draft` replaces
    /// the text of the file, which need not exist yet.
    /// The graph and every file that it reads, itself included, sorted.
    pub fn load_within(
        root: &Path,
        path: &Path,
        draft: Option<&str>,
    ) -> Result<(Arc<Self>, Vec<PathBuf>), Error> {
        let path = root.join(path);
        let draft = match (draft, path.parent(), path.file_name()) {
            (Some(text), Some(dir), Some(name)) => {
                let dir = dir
                    .canonicalize()
                    .map_err(|e| err(format!("{}: {e}", shown(dir))))?;
                if !dir.starts_with(root) {
                    return Err(err("expected a file inside the folder"));
                }
                Some((dir.join(name), text))
            }
            _ => None,
        };
        let path = draft.as_ref().map_or(path, |(key, _)| key.clone());
        let mut ignore = |_: &Path| {};
        let mut loader = Loader::new(Some(root.into()), &mut ignore);
        loader.draft = draft;
        let definition = loader.file(&path)?;
        let mut files = loader.read();
        files.sort_unstable();
        files.dedup();
        Ok((definition, files))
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
        if patch.surface.is_some() {
            return Err(err("declare surface in a complete graph, not a patch"));
        }
        patch.surface = self.surface.clone();
        patch.imports = self.imports.clone();
        // Numbers that the document fixed are there for its patches as well.
        let fixed = |(_, s): &&(usize, String)| {
            s.strip_prefix("let ")
                .is_some_and(|rest| !rest.trim_start().starts_with('='))
        };
        let fixed: Vec<_> = self.body.iter().filter(fixed).cloned().collect();
        let mut known = self.surface.as_ref().map(|s| s.extend(&self.defaults));
        let mut params = match known.take() {
            Some(params) => params?,
            None => self.defaults.clone(),
        };
        let mut budget = self.expansion();
        for (line, s) in &fixed {
            // One that reads the size of a called material has to wait for the whole text.
            let mut found = Vec::new();
            let read = lang::parse((s, *line), "", &params, self, None, &mut budget, &mut found);
            if read.is_ok() {
                params.extend(found);
            }
        }
        patch.files = self.files.clone();
        patch.name = self.name.clone();
        patch.expand("", &params, &mut budget)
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
        for arg in arguments(args) {
            let split = arg
                .find([':', '='])
                .ok_or_else(|| err("expected input:type or key=value"))?;
            let (key, value) = (ident(arg[..split].trim())?, arg[split + 1..].trim());
            if !seen.insert(key) {
                return Err(Error::Duplicate(key.into()));
            }
            let typed = arg[split..].starts_with(':');
            // A field type stands alone; a parameter always carries its default.
            if typed && !value.contains('=') {
                let kind = match value {
                    "gray" => Kind::Gray,
                    "color" => Kind::Color,
                    "normal" => Kind::Normal,
                    "path" => Kind::Path,
                    "region" => Kind::Region,
                    "model" => Kind::Model,
                    _ if value.starts_with("int") || value.starts_with("number") => {
                        return Err(err(format!(
                            "expected a default for {key}, e.g. {key}: number = 1"
                        )));
                    }
                    _ => return Err(err(format!("unknown field type {value}"))),
                };
                self.inputs.push((key.into(), kind));
            } else {
                let parameter = Parameter::parse(key, typed, value).map_err(err)?;
                match parameter.kind {
                    Some(ParameterKind::Color) => self.inputs.push((key.into(), Kind::Color)),
                    Some(ParameterKind::Gray) => self.inputs.push((key.into(), Kind::Gray)),
                    _ => {}
                }
                self.defaults.insert(key.into(), parameter.default.clone());
                self.parameters.push(parameter);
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
            if rooted(path) || path.extension().is_none_or(|x| x != "matdesk") {
                return Err(err("expected relative .matdesk import"));
            }
            let child = loader.file(&dir.join(path))?;
            if child.name.is_empty() {
                return Err(err(format!("missing graph header in {}", shown(path))));
            }
            let name = child.name.clone();
            if def.imports.insert(name.clone(), child).is_some() {
                return Err(Error::Duplicate(name));
            }
        } else if let Some(args) = s.strip_prefix("surface(").and_then(|s| s.strip_suffix(')')) {
            let surface = Declaration::parse(line, args).map_err(err)?;
            if def.surface.replace(surface).is_some() {
                return Err(err("surface is already declared"));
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
            let named = quoted(s).filter_map(|name| Some((AssetKind::of(&name)?, name)));
            for (kind, name) in named {
                if let Some((loader, dir)) = loader.as_mut()
                    && !def.files.contains_key(&name)
                {
                    let file = loader.asset(dir, &name, kind);
                    def.files.insert(name, file);
                }
            }
            def.body.push((line, s.into()));
        }
        Ok(())
    }
    pub fn compile(&self) -> Result<Batch, Error> {
        let mut batch = self.expand("", &self.defaults, &mut self.expansion())?;
        for (key, kind) in &self.inputs {
            let node = match &self.chosen {
                Some(chosen) if *kind == Kind::Model => Node::Model(Arc::clone(&chosen.model)),
                _ => self.fallback(key).unwrap_or(Node::Input(*kind)),
            };
            batch.push((key.clone(), vec![Stage::new(key, node)]));
        }
        Ok(batch)
    }
    fn expansion(&self) -> Expansion {
        Expansion {
            left: 65536,
            model: self.chosen.as_ref().map(|c| Arc::clone(&c.model)),
        }
    }
    pub fn expand(
        &self,
        scope: &str,
        params: &Params,
        budget: &mut Expansion,
    ) -> Result<Batch, Error> {
        let mut batch = Batch::new();
        let sized = self
            .surface
            .as_ref()
            .map(|s| s.extend(params))
            .transpose()?;
        let mut params = sized.unwrap_or_else(|| params.clone());
        // Lines in the root document need no graph name.
        let graph: Option<Arc<str>> = (!scope.is_empty()).then(|| self.name.as_str().into());
        let mut seen: HashSet<_> = self
            .inputs
            .iter()
            .map(|(k, _)| format!("{scope}{k}"))
            .collect();
        for (line, s) in &self.body {
            budget.left = budget
                .left
                .checked_sub(1)
                .ok_or_else(|| err("expanded statement limit"))?;
            let mut sizes = Vec::new();
            let binding = lang::parse(
                (s, *line),
                scope,
                &params,
                self,
                graph.as_ref(),
                budget,
                &mut sizes,
            )?;
            params.extend(sizes);
            let Some(binding) = binding else { continue };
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
    /// Fields that a caller has to supply.
    pub fn required(&self) -> impl Iterator<Item = &(String, Kind)> {
        self.inputs
            .iter()
            .filter(|(key, _)| !self.defaults.contains_key(key))
    }
    /// What a field input holds when nothing is supplied.
    pub fn fallback(&self, key: &str) -> Option<Node> {
        let parameter = self.parameters.iter().find(|p| p.name == key)?;
        parameter::constant(parameter.kind?, &parameter.default)
    }
    /// Whether a setting of this name chooses the model: one that the header asks for, or
    /// `model` for whichever one the graph reads.
    pub fn takes_model(&self, key: &str) -> bool {
        let asked = |(name, kind): &(String, Kind)| name == key && *kind == Kind::Model;
        self.inputs.iter().any(asked)
            || key == "model"
                && !self.defaults.contains_key(key)
                && self.inputs.iter().all(|(name, _)| name != key)
    }
    /// The declared tile size with the document's own parameter values.
    pub fn sized(&self) -> Option<Surface> {
        self.surface.as_ref()?.resolve(&self.defaults).ok()
    }
    pub fn volume(&self) -> crate::Volume {
        let declared = self.surface.as_ref();
        declared
            .and_then(|s| s.volume(&self.defaults).ok())
            .unwrap_or_default()
    }
    /// Refuse a literal outside the declared type or range of a parameter.
    pub fn check(&self, key: &str, value: &str) -> Result<(), Error> {
        match self.parameters.iter().find(|p| p.name == key) {
            Some(parameter) => parameter.check(value),
            None => Ok(()),
        }
    }
    /// Whether a value turns a parameter fully off or up, other than by its default.
    pub fn is_end(&self, key: &str, value: &str) -> bool {
        let parameter = self.parameters.iter().find(|p| p.name == key);
        let ends = parameter.and_then(|p| Some((p.range?, p.default.parse::<f64>().ok()?)));
        ends.zip(value.parse::<f64>().ok())
            .is_some_and(|((range, usual), x)| {
                let end = |e: Option<(f64, bool)>| e.is_some_and(|(e, _)| e == x);
                x != usual && (end(range.min()) || end(range.max()))
            })
    }
    /// Override one default, keeping its spelling: integers can exceed f32 precision.
    pub fn set(&mut self, key: &str, value: &str) -> Result<(), Error> {
        let parameter = self
            .parameters
            .iter_mut()
            .find(|p| p.name == key)
            .ok_or_else(|| err(format!("unknown parameter {key}")))?;
        let quoted;
        let value = if parameter.kind == Some(ParameterKind::Text) && !asset::is_quoted(value) {
            // As a person types it, without quotes; `\n` still starts a new line.
            quoted = asset::quote(&value.replace("\\n", "\n"));
            &quoted
        } else {
            value
        };
        if !parameter.is_field() && !parameter.is_text() && !parameter::finite(value) {
            return Err(err(format!("expected finite number for {key}")));
        }
        parameter.check(value)?;
        parameter.default = value.into();
        self.defaults.insert(key.into(), value.into());
        Ok(())
    }
    /// One JSON object with a fixed field order. Undeclared types are null.
    pub fn interface_json(&self, graph: &crate::Graph) -> String {
        let port = |out: &mut String, name: &str, kind: Kind| {
            out.push_str("{\"name\":");
            json::string(out, name);
            out.push_str(",\"type\":");
            json::string(out, &format!("{kind:?}").to_ascii_lowercase());
            out.push('}');
        };
        let mut out = String::from("{\"name\":");
        json::optional(&mut out, self.named().then_some(self.name.as_str()));
        out.push_str(",\"inputs\":");
        json::array(&mut out, self.required(), |out, (name, kind)| {
            port(out, name, *kind);
        });
        out.push_str(",\"parameters\":");
        json::array(&mut out, &self.parameters, |out, p| {
            let kind = p.kind.map(|kind| kind.to_string());
            parameter::write_json(
                out,
                &p.name,
                kind.as_deref(),
                p.range,
                Some(&p.default),
                &p.description,
            );
        });
        out.push_str(",\"outputs\":");
        json::array(&mut out, &self.outputs, |out, name| {
            port(out, name, graph.kind(name));
        });
        out.push_str(",\"surface\":");
        Surface::write_json(self.sized(), &mut out);
        out.push('}');
        out
    }
    pub fn interface(&self, graph: &crate::Graph) -> String {
        let args = self
            .required()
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
