//! Model Context Protocol server over stdio, for one folder. Graph files are the only
//! state: every call reads them again, so the person can edit them at any time. Results of
//! steps that are still the same are kept, see `kept`.
use crate::{Options, PictureJob, Result, encode, iteration::Image as Picture, save_all, write};
use matdesk::{
    Depth, ErrorReport, Light, Lighting, NumberRange, discovery,
    export::{self, Depths, Format, Image, Layout, Pack, Request, Target},
    inspect::{MAPS, Relief},
};
use png::{BitDepth, ColorType, Compression};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, BufRead, Read as _, Write as _},
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    path::PathBuf,
    sync::{LazyLock, Mutex, MutexGuard, mpsc},
};

mod figures;
mod finish;
mod folder;
mod json;
mod kept;
mod model;
mod shot;
mod variants;
use folder::Folder;
use json::{Value, object};
use kept::{Held, Kept};
use shot::Shot;

/// The revision without a handshake. Every request names its version.
const CURRENT: &str = "2026-07-28";
/// Revisions that open with `initialize`, newest first.
const HANDSHAKE: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const META_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
const META_CLIENT: &str = "io.modelcontextprotocol/clientCapabilities";
const META_SERVER: &str = "io.modelcontextprotocol/serverInfo";

const LONGEST_MESSAGE: u64 = 4 << 20;
/// Encoded pictures stay below the 1 MB that common clients accept for one result.
const LARGEST_PICTURE: usize = 700_000;
/// Size at which every step is checked. Smaller tiles lose real detail and warn falsely.
const CHECK_SIZE: u32 = 256;

const GUIDE: &str = include_str!("mcp/guide.md");
const INSTRUCTIONS: &str = "Matdesk makes seamless PBR materials from text graphs. \
find_nodes without a query returns the language guide and everything that is ready. write_graph \
saves a graph and lists its warnings, look shows it, also beside a reference picture, and \
export_maps writes the files and names their directory, which the person will want to know.";
static TOOLS: LazyLock<Value> = LazyLock::new(|| {
    Value::parse(include_str!("mcp/tools.json")).expect("the tool list is valid JSON")
});

/// Protocol failures: code, message and optional data.
struct Fault(i32, String, Option<Value>);
fn invalid(message: impl Into<String>) -> Fault {
    Fault(-32602, message.into(), None)
}

enum Incoming {
    Request(Value),
    Broken(&'static str, i32),
}

/// Requests without an answer yet, and whether the client gave up on them.
fn open() -> MutexGuard<'static, BTreeMap<String, bool>> {
    static OPEN: Mutex<BTreeMap<String, bool>> = Mutex::new(BTreeMap::new());
    OPEN.lock().unwrap_or_else(|e| e.into_inner())
}

/// The folder of someone who named none, so that connecting an agent needs one path less.
pub fn serve_at_home(opts: &Options) -> Result<()> {
    let home = std::env::home_dir()
        .filter(|home| home.is_absolute())
        .ok_or("no home folder found; name one: matdesk --mcp FOLDER")?;
    let folder = home.join("matdesk-materials");
    std::fs::create_dir_all(&folder)
        .map_err(|e| format!("cannot make {}: {e}", matdesk::shown(&folder)))?;
    serve(&folder, opts)
}

pub fn serve(folder: &Path, opts: &Options) -> Result<()> {
    if opts.watch
        || opts.compare.is_some()
        || !opts.depths.named.is_empty()
        || opts.depths.every.is_some()
    {
        return Err("--mcp takes only --threads".into());
    }
    if !opts.sets.is_empty() || !opts.bitmaps.is_empty() {
        return Err("--mcp takes only --threads".into());
    }
    let mut server = Server {
        folder: Folder::new(folder)?,
        handshake: false,
        kept: Kept::default(),
        now: None,
    };
    // Bounded, so that a client that never reads answers cannot fill the memory.
    let (sender, receiver) = mpsc::sync_channel(16);
    // Reading goes on during a render, so that a cancelled call is not started.
    std::thread::spawn(move || {
        let mut input = io::stdin().lock();
        while let Ok(Some(message)) = read(&mut input) {
            if let Incoming::Request(m) = &message {
                if m.get("method").and_then(Value::as_str) == Some("notifications/cancelled") {
                    let id = m.get("params").and_then(|p| p.get("requestId"));
                    if let Some(id) = id.map(Value::to_string)
                        && let Some(gone) = open().get_mut(&id)
                    {
                        *gone = true;
                    }
                    continue;
                }
                if let Some(id) = m.get("id") {
                    open().insert(id.to_string(), false);
                }
            }
            if sender.send(message).is_err() {
                return;
            }
        }
    });
    for message in receiver {
        let id = match &message {
            Incoming::Request(m) => m.get("id").map(Value::to_string),
            Incoming::Broken(..) => None,
        };
        let gone = |id: &Option<String>| {
            id.as_ref()
                .is_some_and(|id| open().get(id).copied().unwrap_or(false))
        };
        let answer = if gone(&id) {
            None
        } else {
            server.now.clone_from(&id);
            server.answer(message)
        };
        let answer = answer.filter(|_| !gone(&id));
        server.kept.settle(answer.is_some());
        if let Some(id) = &id {
            open().remove(id);
        }
        if let Some(answer) = answer {
            let mut out = io::stdout().lock();
            // A client that went away is the normal end.
            if writeln!(out, "{answer}")
                .and_then(|()| out.flush())
                .is_err()
            {
                return Ok(());
            }
        }
    }
    Ok(())
}

/// The next message, or nothing at the end of the input.
fn read(input: &mut impl BufRead) -> io::Result<Option<Incoming>> {
    loop {
        let mut line = Vec::new();
        if input
            .by_ref()
            .take(LONGEST_MESSAGE)
            .read_until(b'\n', &mut line)?
            == 0
        {
            return Ok(None);
        }
        if line.len() as u64 == LONGEST_MESSAGE && line.last() != Some(&b'\n') {
            input.skip_until(b'\n')?;
            return Ok(Some(Incoming::Broken(
                "message is larger than 4 MiB",
                -32600,
            )));
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let value = std::str::from_utf8(&line)
            .map_err(|e| e.to_string())
            .and_then(Value::parse);
        return Ok(Some(match value {
            Ok(value @ Value::Object(_)) => Incoming::Request(value),
            Ok(_) => Incoming::Broken("expected one JSON-RPC request per line", -32600),
            Err(_) => Incoming::Broken("message is not valid JSON", -32700),
        }));
    }
}

fn number(n: impl ToString) -> Value {
    Value::Number(n.to_string())
}

struct Server {
    folder: Folder,
    /// The client opened with `initialize`.
    handshake: bool,
    kept: Kept,
    /// The request that is being answered.
    now: Option<String>,
}

impl Server {
    fn answer(&mut self, message: Incoming) -> Option<Value> {
        let respond = |id: Value, result: std::result::Result<Value, Fault>| {
            let (key, value) = match result {
                Ok(value) => ("result", value),
                Err(Fault(code, message, data)) => {
                    let mut error = vec![
                        ("code".to_owned(), number(code)),
                        ("message".to_owned(), message.into()),
                    ];
                    error.extend(data.map(|d| ("data".to_owned(), d)));
                    ("error", Value::Object(error))
                }
            };
            Some(object([
                ("jsonrpc", "2.0".into()),
                ("id", id),
                (key, value),
            ]))
        };
        let request = match message {
            Incoming::Request(request) => request,
            Incoming::Broken(text, code) => {
                return respond(Value::Null, Err(Fault(code, text.into(), None)));
            }
        };
        let method = request.get("method").and_then(Value::as_str);
        let id = match request.get("id") {
            Some(id @ (Value::String(_) | Value::Number(_))) => id.clone(),
            // Notifications and stray responses get no answer.
            None => return None,
            Some(_) => Value::Null,
        };
        let (Some(method), false) = (method, id == Value::Null) else {
            if method.is_none() && (request.get("result").or(request.get("error"))).is_some() {
                return None;
            }
            return respond(
                id,
                Err(Fault(-32600, "expected a JSON-RPC request".into(), None)),
            );
        };
        let none = object([]);
        let params = request.get("params").unwrap_or(&none);
        let result = self.dispatch(method, params);
        respond(id, result)
    }

    fn dispatch(&mut self, method: &str, params: &Value) -> std::result::Result<Value, Fault> {
        let meta = params.get("_meta");
        let version = meta.and_then(|m| m.get(META_VERSION));
        if method == "initialize" {
            return Ok(self.initialize(params));
        }
        let modern = match version {
            Some(version) if version.as_str() == Some(CURRENT) => {
                if !matches!(
                    meta.and_then(|m| m.get(META_CLIENT)),
                    Some(Value::Object(_))
                ) {
                    return Err(invalid(format!("missing {META_CLIENT} in _meta")));
                }
                true
            }
            Some(version) => {
                let data = object([
                    ("supported", Value::Array(vec![CURRENT.into()])),
                    ("requested", version.clone()),
                ]);
                let text = "Unsupported protocol version";
                return Err(Fault(-32022, text.into(), Some(data)));
            }
            None if self.handshake || method == "ping" => false,
            None => {
                return Err(invalid(format!(
                    "send initialize first, or name protocol version {CURRENT} in _meta"
                )));
            }
        };
        let mut result = match method {
            "server/discover" if modern => vec![
                (
                    "supportedVersions".to_owned(),
                    Value::Array(vec![CURRENT.into()]),
                ),
                ("capabilities".into(), object([("tools", object([]))])),
                ("instructions".into(), INSTRUCTIONS.into()),
            ],
            "ping" if !modern => vec![],
            "tools/list" => vec![("tools".to_owned(), TOOLS.clone())],
            "tools/call" => {
                let name = params.get("name").and_then(Value::as_str);
                let known = matches!(&*TOOLS, Value::Array(tools)
                    if tools.iter().any(|t| t.get("name").and_then(Value::as_str) == name));
                let Some(name) = name.filter(|_| known) else {
                    return Err(invalid(format!("Unknown tool: {}", name.unwrap_or("?"))));
                };
                let none = object([]);
                let arguments = match params.get("arguments") {
                    None | Some(Value::Null) => &none,
                    Some(arguments @ Value::Object(_)) => arguments,
                    Some(_) => return Err(invalid("arguments must be an object")),
                };
                let token = meta.and_then(|m| m.get("progressToken"));
                kept::with_signs(token, || self.call(name, arguments))
            }
            _ => return Err(Fault(-32601, format!("Method not found: {method}"), None)),
        };
        if modern {
            result.push(("resultType".into(), "complete".into()));
            if method != "tools/call" {
                result.push(("ttlMs".into(), number(3_600_000)));
                result.push(("cacheScope".into(), "public".into()));
            }
            result.push(("_meta".into(), object([(META_SERVER, identity())])));
        }
        Ok(Value::Object(result))
    }

    fn initialize(&mut self, params: &Value) -> Value {
        self.handshake = true;
        let asked = params.get("protocolVersion").and_then(Value::as_str);
        let version = HANDSHAKE
            .into_iter()
            .find(|v| Some(*v) == asked)
            .unwrap_or(HANDSHAKE[0]);
        object([
            ("protocolVersion", version.into()),
            ("capabilities", object([("tools", object([]))])),
            ("serverInfo", identity()),
            ("instructions", INSTRUCTIONS.into()),
        ])
    }

    /// Mistakes that the agent can fix come back as text, not as protocol errors.
    fn call(&self, name: &str, arguments: &Value) -> Vec<(String, Value)> {
        let run = || -> Result<Answer> {
            let args = Arguments::new(name, arguments)?;
            match name {
                "find_nodes" => Ok(find(args.text("query")?.unwrap_or("").trim()).into()),
                "write_graph" => self.write_graph(&args),
                "look" => self.look(&args),
                _ => self.export_maps(&args),
            }
        };
        let result = catch_unwind(AssertUnwindSafe(run))
            .unwrap_or_else(|_| Err("internal error; the graph files are unchanged".into()));
        let (mut answer, failed) = match result {
            Ok(answer) => (answer, false),
            Err(error) => (self.explain(error, None).into(), true),
        };
        self.kept.remind(&mut answer.text);
        let mut content = vec![object([
            ("type", "text".into()),
            ("text", answer.text.into()),
        ])];
        content.extend(answer.picture.map(|png| {
            object([
                ("type", "image".into()),
                ("data", base64(&png).into()),
                ("mimeType", "image/png".into()),
            ])
        }));
        vec![
            ("content".into(), Value::Array(content)),
            ("isError".into(), Value::Bool(failed)),
        ]
    }

    /// Where an engine error is, with the line it points at and no path outside the folder.
    fn explain(&self, error: Box<dyn std::error::Error>, source: Option<&str>) -> String {
        let Some(report) = error.downcast_ref::<matdesk::Error>().map(|e| e.report()) else {
            return self.relative(&error.to_string());
        };
        let ErrorReport {
            message,
            node,
            call,
            graph,
            line,
            file,
            ..
        } = report;
        let mut text = file.map_or(String::new(), |f| self.relative(&f) + ": ");
        if let Some(graph) = &graph {
            text += &format!("@{graph} ");
        }
        if let Some(line) = line {
            text += &format!("line {line}, ");
        }
        text += &node.unwrap_or_default();
        if let Some(call) = &call {
            text += &format!(" ({call})");
        }
        text = text.trim_end_matches([' ', ',', ':']).to_owned();
        text += if text.is_empty() { "" } else { ": " };
        text += &self.relative(&message);
        let quoted = source
            .filter(|_| graph.is_none())
            .and_then(|s| s.lines().nth(line?.checked_sub(1)?));
        if let Some(quoted) = quoted {
            text += &format!("\n  {}", quoted.trim());
        }
        if let Some(entry) = call.as_deref().and_then(discovery::inspect) {
            text += &format!("\n  {}", entry.signature(true));
        }
        text
    }
    fn relative(&self, text: &str) -> String {
        let root = matdesk::shown(self.folder.root());
        text.replace(&format!("{root}/"), "")
            .replace(&root, "the folder")
    }

    fn load(&self, path: &str, set: &[(String, String)]) -> Result<Held<'_>> {
        Ok(self.load_files(path, set)?.0)
    }
    /// The graph and every file that it reads.
    fn load_files(&self, path: &str, set: &[(String, String)]) -> Result<(Held<'_>, Vec<PathBuf>)> {
        let source = self.folder.read(path)?;
        let mut session = self.kept.session();
        let files = session
            .load_within(self.folder.root(), path, None, set)
            .map_err(|e| self.explain(e.into(), Some(&source)))?;
        Ok((session, files))
    }

    /// Refuse a graph that waits for a model, and say what there is.
    fn has_model(&self, session: &matdesk::Session) -> Result<()> {
        let Some(name) = session.wants_model() else {
            return Ok(());
        };
        let files = self.folder.list();
        let mut models: Vec<_> = files
            .into_iter()
            .filter(|f| matdesk::Model::knows(f))
            .collect();
        models.truncate(12);
        Err(match models.as_slice() {
            [] => format!("{name} is a model that has to be given, and the folder holds none. Put a .glb, .gltf or .obj file there"),
            [first, ..] => format!(
                "{name} is a model that has to be given: set {{\"{name}\":\"{first}\"}}. The folder has {}",
                models.join(", ")
            ),
        }
        .into())
    }

    fn write_graph(&self, args: &Arguments) -> Result<Answer> {
        let path = args.required("path")?;
        let exists = self.folder.exists(path)?;
        let text = match (args.text("source")?, args.get("edits")) {
            (Some(source), None) => {
                if exists && !args.flag("replace")? {
                    return Err(format!(
                        "{path} exists. Use edits to change part of it, or replace=true to replace all of it"
                    )
                    .into());
                }
                source.to_owned()
            }
            (None, Some(edits)) => edit(self.folder.read(path)?, edits)?,
            _ => return Err("give either source or edits".into()),
        };
        self.folder.prepare(path)?;
        let mut added = vec![];
        for (name, bytes) in PARTS {
            if text.contains(&format!("\"{name}\"")) && self.folder.supply(path, name, bytes)? {
                added.push(*name);
            }
        }
        // Ranges before the change, when the old graph rendered.
        let before = match exists {
            true => self
                .load(path, &[])
                .and_then(|mut s| Ok(s.steps(CHECK_SIZE, CHECK_SIZE)?.steps))
                .unwrap_or_default(),
            false => vec![],
        };
        let mut session = self.kept.session();
        session
            .load_within(self.folder.root(), path, Some(&text), &[])
            .map_err(|e| format!("Not saved. {}", self.explain(e.into(), Some(&text))))?;
        self.folder.write(path, &text)?;
        let mut answer = format!("Saved {path}.\n{}\n", session.interface());
        if let Some(name) = session.wants_model().map(str::to_owned) {
            session.set_parameters(&[(name.clone(), "block".into())])?;
            answer += &format!(
                "It works on any model: {{\"{name}\":\"drum.glb\"}} in set chooses one for look and export_maps, models in export_maps takes many. The check below is on a plain block.\n"
            );
        }
        if !added.is_empty() {
            answer += &format!("Added {}, which it reads.\n", added.join(", "));
        }
        if let Some(model) = session.model() {
            answer += &model.brief();
        }
        match session.steps(CHECK_SIZE, CHECK_SIZE) {
            Ok(mut steps) => {
                let missing = missing(&steps);
                if session.is_sprite() {
                    answer += &format!(
                        "A sprite: base_color cut out by opacity. As a material it still misses {missing}\n"
                    );
                } else if !missing.is_empty() && missing != MAPS.join(", ") {
                    answer += &format!("Still missing for a material: {missing}\n");
                }
                let all = steps.steps.len();
                steps.steps.retain(|s| {
                    !before
                        .iter()
                        .any(|b| b.name == s.name && (b.kind, b.values) == (s.kind, s.values))
                });
                answer += &format!("{steps}");
                if steps.steps.len() < all {
                    let same = all - steps.steps.len();
                    answer += &format!("{same} steps kept their range.\n");
                }
            }
            Err(e) => {
                answer += &format!(
                    "It does not render yet: {}\n",
                    self.explain(e.into(), Some(&text))
                )
            }
        }
        Ok(answer.into())
    }

    fn look(&self, args: &Arguments) -> Result<Answer> {
        let Some(path) = args.text("path")? else {
            let files = self.folder.list();
            return Ok(match files.as_slice() {
                [] => "The folder has no graphs yet. Create one with write_graph.".to_owned(),
                files => files.join("\n"),
            }
            .into());
        };
        let ending = path.rsplit('.').next().map(str::to_ascii_lowercase);
        if matches!(ending.as_deref(), Some("png" | "jpg" | "jpeg")) {
            return self.look_at_photo(path, args);
        }
        if matdesk::Model::knows(path) {
            return self.look_at_model(path, args);
        }
        if args.get("colors").is_some() {
            return Err("colors works when path is a picture".into());
        }
        if args.get("parts").is_some() {
            return Err("parts works when path is a model file; in a graph write model(\"cup.glb\",parts=\"Cup\")".into());
        }
        let (view, step) = (args.text("view")?, args.text("step")?);
        if view.is_some() && step.is_some() {
            return Err("give either view or step".into());
        }
        if view == Some("source") {
            return Ok(self.folder.read(path)?.into());
        }
        let mut set = args.set()?;
        let variants = match args.get("variants") {
            Some(names) => Some(variants::Variants::parse(names)?),
            None => None,
        };
        if let Some(first) = variants.as_ref().and_then(|v| v.first_model()) {
            set.push(first);
        }
        let mut session = match self.folder.file(path) {
            Err(_) if ready().any(|(m, _)| *m == library(path)) => {
                let mut session = self.kept.session();
                kept::show_ready(&mut session, library(path), &set)?;
                session
            }
            _ => self.load(path, &set)?,
        };
        self.has_model(&session)?;
        let shaped = session.model().is_some();
        if view == Some("final") || (view.is_none() && args.get("final").is_some()) {
            if step.is_some() {
                return Err("final shows the whole material, not a step".into());
            }
            return self.look_finished(args, &mut session);
        }
        if args.get("final").is_some() {
            return Err("final works with view=final".into());
        }
        let view = view.unwrap_or(match (shaped, session.is_sprite()) {
            (true, _) => "model",
            (false, true) => "sprite",
            (false, false) => "quad",
        });
        if shaped && !matches!(view, "model" | "flat" | "steps") {
            return Err(format!(
                "view={view} shows a tile, and these maps fit a model. Use view=model, flat, steps or a step"
            )
            .into());
        }
        if !shaped && view == "model" {
            return Err(
                "view=model needs a graph that reads a model, as model(\"crate.glb\") does".into(),
            );
        }
        let zoom = args.zoom()?;
        if zoom > 1. && step.is_none() && !matches!(view, "flat" | "sprite" | "model") {
            return Err("zoom works with step or with view=flat, sprite and model".into());
        }
        let round = step.is_none() && matches!(view, "quad" | "sphere" | "cube" | "tiled");
        let relief = |name: &str, range: NumberRange| -> Result<Option<f64>> {
            match args.number(name)? {
                Some(_) if !round => {
                    Err(format!("{name} works with view=quad, sphere, cube or tiled").into())
                }
                Some(x) if !range.contains(x) => Err(format!("{name} is {range}").into()),
                x => Ok(x),
            }
        };
        let light = match (args.text("light")?, args.number("exposure")?) {
            (None, None) => None,
            _ if step.is_some() || matches!(view, "steps" | "sprite") => {
                return Err("light and exposure work with a view of the material".into());
            }
            (name, stops) => {
                let light = Light::parse(name.unwrap_or("front"));
                let light = light.ok_or_else(|| format!("light is {}", Light::NAMES))?;
                let stops = stops.unwrap_or(0.);
                if !Lighting::STOPS.contains(&stops) {
                    return Err("exposure is -6 to 6 stops".into());
                }
                Some(Lighting::new(light, stops))
            }
        };
        let displacement = relief("displacement", Relief::SCALE)?;
        let detail = relief("detail", Relief::DETAIL)?;
        let center = args.center()?;
        let size = args.size("size", 128, 1024)?;
        let four = step.is_none() && view == "model";
        let size = size.unwrap_or(match args.get("variants").is_some() || four {
            true => 960,
            false => 512,
        });
        let mut text = String::new();
        if let Some(slot) = args.text("slot")? {
            if view == "model" && step.is_none() {
                return Err("slot chooses the maps for a step, view=flat or view=steps; view=model shows all".into());
            }
            text += &model::choose(&mut session, slot)?;
        }
        let camera = match step.is_none() && view == "model" {
            true => model::camera(args, zoom, center)?,
            false if args.get("yaw").or(args.get("pitch")).is_some() => {
                return Err("yaw and pitch work with view=model".into());
            }
            false => None,
        };
        let steps = session.steps(CHECK_SIZE, CHECK_SIZE)?;
        let affordable = self.kept.affordable(&session);
        // Zooming renders the whole tile finer and cuts out the part.
        let wanted = ((f64::from(size) * zoom).round() as u32).min(4096);
        let fine = wanted.min(affordable.max(size));
        let shot = Shot {
            view,
            step,
            light,
            displacement,
            detail,
            zoom,
            center,
            camera,
            affordable,
        };
        let mut subject = None;
        let image = if let Some(variants) = variants {
            if view == "steps" {
                return Err("variants work with step or with a view of the material".into());
            }
            let (image, notes) = variants.sheet(&mut session, shot, size)?;
            text += &notes;
            return self.finish(args, image, None, text, &[]);
        } else if view == "steps" && step.is_none() {
            text += "Every step, in the order of the text. A colored frame marks a warning. Steps with little contrast are stretched to black and white; the caption gives the real range.";
            let tile = (size / 4).clamp(96, 256);
            let sheet = session.steps(tile, tile)?.sheet();
            sheet.ok_or("no step has a picture")?
        } else {
            let taken = shot.take(&mut session, &steps, size, fine)?;
            text += &format!("{}\n{}", taken.text, taken.figures);
            subject = Some(match taken.subject {
                Some(map) => ("base_color", map),
                None => ("yours", taken.image.clone()),
            });
            taken.image
        };
        let whole = step.is_none() && view == "model";
        if fine < wanted && !whole {
            text += &format!(
                " This graph is heavy, so it was rendered at {fine} instead of {wanted} pixels to answer in time. For the full detail look at one step, or export the maps and crop them."
            );
        }
        if zoom > 1. && !whole {
            text += &format!(
                " Zoomed {zoom} times around {center:?}, at the detail of a {fine} pixel map."
            );
        }
        self.finish(args, image, subject, text, &steps.warnings)
    }

    /// Put the reference beside a picture and make it small enough to send.
    fn finish(
        &self,
        args: &Arguments,
        image: Image,
        subject: Option<(&str, Image)>,
        mut text: String,
        warnings: &[matdesk::Warning],
    ) -> Result<Answer> {
        let image = match args.text("reference")? {
            None => image,
            Some(name) => {
                let reference = self.reference(name)?;
                text += "\nYours is on the left, the reference on the right.\n";
                if let Some((name, subject)) = subject {
                    text += &figures::against(name, &subject, &reference);
                }
                beside(image, &reference)
            }
        };
        if !text.ends_with('\n') {
            text += "\n";
        }
        for warning in warnings {
            text += &format!("warning: {warning}\n");
        }
        let full = image.dimensions;
        let (png, shown) = small_enough(&image)?;
        if shown != full {
            text += &format!(
                "Reduced from {}x{} to {}x{} because results have a size limit.\n",
                full[0], full[1], shown[0], shown[1]
            );
        }
        Ok(Answer {
            text,
            picture: Some(png),
        })
    }

    /// A picture of the folder with its figures and main colors, or a part of it.
    fn look_at_photo(&self, path: &str, args: &Arguments) -> Result<Answer> {
        args.only(
            &["path", "zoom", "center", "size", "colors"],
            "graphs; a picture takes",
        )?;
        let zoom = args.zoom()?;
        let count = args.size("colors", 2, 12)?.unwrap_or(6);
        let size = args.size("size", 128, 1024)?.unwrap_or(512) as f64;
        let photo = self.reference(path)?;
        let whole = Image {
            dimensions: [photo.w as u32, photo.h as u32],
            format: Format::Rgb8,
            bytes: photo.rgb,
        };
        let part = whole
            .dimensions
            .map(|n| (f64::from(n) / zoom).round().max(1.) as u32);
        let mut image = crop(whole, part, args.center()?);
        let mut text = figures::of_photo(&image, count as usize);
        let from = image.dimensions.map(|n| n as usize);
        let share = (size / from[0].max(from[1]) as f64).min(1.);
        if share < 1. {
            let to = from.map(|n| ((n as f64 * share).round() as usize).max(1));
            image.bytes = resize(from, &image.bytes, to);
            image.dimensions = to.map(|n| n as u32);
        }
        text += "\n";
        let (png, _) = small_enough(&image)?;
        Ok(Answer {
            text,
            picture: Some(png),
        })
    }

    fn reference(&self, name: &str) -> Result<Picture> {
        let file = self.folder.file(name)?;
        Picture::read(&file).map_err(|e| {
            format!("reference {name}: {e}. References are opaque PNG or JPEG files").into()
        })
    }

    /// One export, or one for each of several models. One that fails does not stop the rest.
    fn export_maps(&self, args: &Arguments) -> Result<Answer> {
        let models = args.models()?;
        if models.is_empty() {
            let text = self.export(args, None)?;
            self.kept.exported.replace(Some(text.clone()));
            return Ok(text.into());
        }
        let (mut text, mut failed) = (String::new(), vec![]);
        let mut said = std::collections::HashSet::new();
        for model in &models {
            match self.export(args, Some(model)) {
                Ok(one) => {
                    text += &format!("{model}\n");
                    // What holds for all of them is said once.
                    for line in one.lines().filter(|line| said.insert((*line).to_owned())) {
                        text += &format!("{line}\n");
                    }
                }
                Err(e) => failed.push(format!("{model}: {e}")),
            }
        }
        if failed.len() == models.len() {
            failed.dedup_by_key(|f| f.split_once(": ").map(|(_, why)| why.to_owned()));
            return Err(failed.join("\n").into());
        }
        if !failed.is_empty() {
            text += &format!(
                "{} of {} models failed:\n{}\n",
                failed.len(),
                models.len(),
                failed.join("\n")
            );
        }
        self.kept.exported.replace(Some(text.clone()));
        Ok(text.into())
    }
    fn export(&self, args: &Arguments, on: Option<&str>) -> Result<String> {
        let path = args.required("path")?;
        if args.text("target")? == Some("final") {
            return self.export_finished(args, path, on);
        }
        if args.get("final").is_some() {
            return Err("final works with target=final".into());
        }
        let source = self.folder.read(path)?;
        let mut set = args.set()?;
        let on_name = on.map(matdesk::choice_name);
        if let Some(model) = on {
            set.push(("model".into(), model.into()));
        }
        let (mut session, sources) = self.load_files(path, &set)?;
        self.has_model(&session)?;
        let steps = session.steps(CHECK_SIZE, CHECK_SIZE)?;
        let extra = args.steps(&steps)?;
        let missing = missing(&steps);
        let sprite = args.sprite(session.is_sprite() && extra.is_empty())?;
        let usual = if sprite.is_some() { 1024 } else { 2048 };
        let width = args.size("size", 16, 8192)?.unwrap_or(usual);
        // A picture keeps its proportions, a tile is square unless somebody says otherwise.
        let aspect = session.surface().filter(|_| sprite.is_some());
        let aspect = aspect.map_or(1., |surface| surface.aspect());
        let height = (f64::from(width) / aspect).round().clamp(16., 8192.) as u32;
        let height = args.size("height", 16, 8192)?.unwrap_or(height);
        if sprite.is_some() && session.model().is_some() {
            return Err("a graph made for a model has no sprite".into());
        }
        // Without the maps of a material, chosen steps are saved alone.
        let maps = match missing.is_empty() {
            _ if sprite.is_some() => vec![],
            true => session.maps(),
            false if !extra.is_empty() || args.get("pack").is_some() => vec![],
            false => {
                return Err(format!(
                    "not a complete material: it misses {missing}. Name steps to save those alone"
                )
                .into());
            }
        };
        let extra: Vec<_> = extra
            .into_iter()
            .filter(|step| !maps.contains(step))
            .collect();
        if let Some(name) = ["preview", "preview_backlit"]
            .into_iter()
            .find(|name| !maps.is_empty() && extra.contains(name))
        {
            return Err(format!(
                "{name} is the name of a lit picture; rename that step to save it"
            )
            .into());
        }
        let request = match sprite {
            Some(_) => Request::default(),
            None => args.request()?,
        };
        if maps.is_empty() && request.target != Target::Maps {
            return Err(
                format!("a target needs a complete material; this one misses {missing}").into(),
            );
        }
        let stem = Path::new(path).file_stem().and_then(|s| s.to_str());
        let name = session.name().or(stem).unwrap_or("material");
        let layout = match sprite {
            Some(premultiplied) => Layout::sprite(name, premultiplied),
            None => Layout::new(&request, name, &maps)?,
        };
        let taken = |step: &&&str| layout.files.iter().any(|f| f.stem == ***step);
        if let Some(step) = extra.iter().find(taken) {
            return Err(format!("pack {step}: a step of that name is saved too").into());
        }
        let depths = args
            .depths(|name| extra.contains(&name) || layout.files.iter().any(|f| f.role == name))?;
        let mut targets: Vec<_> = maps.iter().chain(&extra).copied().collect();
        if sprite.is_some() {
            let has = |name: &&str| session.graph().contains(name) && !targets.contains(name);
            let own: Vec<_> = ["base_color", "opacity"].into_iter().filter(has).collect();
            targets.extend(own);
            if !targets.contains(&"base_color") {
                return Err("a sprite needs out base_color, and out opacity to cut it out".into());
            }
        }
        for source in request.packs.iter().flat_map(|p| p.sources()) {
            if session.graph().contains(source) && !targets.contains(&source) {
                targets.push(source);
            }
        }
        if targets.is_empty() {
            return Err("the graph has none of the steps to pack".into());
        }
        let volume = session.volume();
        // A model may need several sets of maps, each in a directory of its own.
        let model = session.model();
        let sets: Vec<String> = match &model {
            Some(model) => model.sets().iter().map(|set| set.folder()).collect(),
            None => vec![String::new()],
        };
        crate::one_folder_each(&sets)?;
        let (mut dir, mut name) = (PathBuf::new(), String::new());
        let mut notes = String::new();
        let mut files: Vec<(String, u32)> = vec![];
        let mut manifests = vec![];
        // Large maps would push out what the next look needs, and nobody asks for them twice.
        let result = session.aside(|session| -> Result<()> {
            let waits = matdesk::Dressed::waits(sets.len(), [width, height]);
            let waits = waits && model.is_some() && !maps.is_empty();
            let mut runs = vec![];
            session.each_set(|session, set| -> Result<()> {
                let manifest = session.manifest(width, height, &depths, &layout);
                let run = session.evaluate_outputs(&targets, width, height)?;
                if waits {
                    runs.push(run.only(&maps));
                }
                // Every image is ready to compute before anything is written.
                let material = match maps.is_empty() {
                    true => None,
                    false => Some(export::Material::new(&run)?.with_volume(volume)),
                };
                if set == 0 {
                    (dir, name) = self.folder.export(path, on_name.as_deref())?;
                }
                let place = match sets[set].as_str() {
                    "" => String::new(),
                    folder => {
                        fs::create_dir(dir.join(folder))?;
                        format!("{folder}/")
                    }
                };
                manifests.push((format!("{place}material.json"), manifest));
                let mut pictures: Vec<PictureJob> = vec![];
                for file in &layout.files {
                    let make = || file.image(&run, material.as_ref(), [width, height], &depths);
                    pictures.push((format!("{place}{}", file.stem), Box::new(make)));
                }
                if let Some(material) = material.as_ref().filter(|_| model.is_none()) {
                    let preview = || Ok((material.preview(), vec![]));
                    pictures.push(("preview".into(), Box::new(preview)));
                    if maps.contains(&"transmission") {
                        let backlit = || Ok((material.backlit(), vec![]));
                        pictures.push(("preview_backlit".into(), Box::new(backlit)));
                    }
                }
                for step in extra.iter().copied() {
                    let make = || {
                        let image = export::field(&run, step, depths.of(step, run.depth(step)));
                        Ok((image.map_err(|e| e.to_string())?, vec![]))
                    };
                    pictures.push((format!("{place}{step}"), Box::new(make)));
                }
                // Named before they are written, so that a failure removes them all.
                let start = files.len();
                files.extend(pictures.iter().map(|(stem, _)| (format!("{stem}.png"), 0)));
                let saved: std::result::Result<Vec<_>, _> =
                    save_all(&dir, pictures).into_iter().collect();
                let mut saved = saved?;
                files.truncate(start);
                files.extend(saved.iter().map(|s| (s.file.clone(), s.bits)));
                if set > 0 {
                    return Ok(());
                }
                for (file, saved) in layout.files.iter().zip(&mut saved) {
                    if let Some(channels) = file.summary() {
                        notes += &format!("{}.png: {channels}\n", file.stem);
                    }
                    for note in std::mem::take(&mut saved.notes) {
                        notes += &format!("{note}\n");
                    }
                }
                Ok(())
            })?;
            if model.is_some() && !maps.is_empty() {
                let front = matdesk::Light::Front.into();
                let image = match waits {
                    true => model::all_round(&session.dress_in(runs)?, 1280)?,
                    false => model::dressed(session, None, front, 1280, width.max(height))?.1,
                };
                files.push(("preview.png".into(), 8));
                write(&dir.join("preview.png"), image)?;
            }
            fs::write(dir.join("source.matdesk"), &source)?;
            if sources.len() > 1 {
                // The same places as in the folder, so that every import finds its file.
                for file in &sources {
                    let copy = dir
                        .join("source")
                        .join(file.strip_prefix(self.folder.root())?);
                    fs::create_dir_all(copy.parent().expect("inside the export"))?;
                    fs::copy(file, copy)?;
                }
            }
            if !maps.is_empty() {
                // Last, so that it marks a complete export.
                for (file, manifest) in &manifests {
                    fs::write(dir.join(file), manifest)?;
                }
            }
            Ok(())
        });
        if let Err(e) = result {
            if name.is_empty() {
                return Err(e);
            }
            // Only what this call made. The directory is new and nobody else knows it yet.
            let made = files.iter().map(|(file, _)| file.as_str());
            let listed = manifests.iter().map(|(file, _)| file.as_str());
            for file in made.chain(["source.matdesk"]).chain(listed) {
                let _ = fs::remove_file(dir.join(file));
            }
            for folder in sets.iter().filter(|f| !f.is_empty()) {
                let _ = fs::remove_dir(dir.join(folder));
            }
            if sources.len() > 1 {
                let _ = fs::remove_dir_all(dir.join("source"));
            }
            let _ = fs::remove_dir(&dir);
            return Err(format!("export failed, nothing was kept: {e}").into());
        }
        let list: Vec<_> = files
            .iter()
            .map(|(file, bits)| format!("{file} ({bits}-bit)"))
            .collect();
        let mut text = format!(
            "Exported {width}x{height} to {name}\nFull path: {}\n{}, source.matdesk{}\n",
            matdesk::shown(&dir),
            list.join(", "),
            if maps.is_empty() {
                ""
            } else {
                ", material.json"
            },
        );
        if sources.len() > 1 {
            text += &format!(
                "The graph needs other files: source/{path} is the copy that opens, with all {} beside it.\n",
                sources.len() - 1
            );
        }
        if !maps.is_empty() {
            let colors = layout.files.iter().filter(|f| f.is_color());
            let colors: Vec<_> = colors.map(|f| f.stem.as_str()).collect();
            text += &format!(
                "Normal map: {}. Load every map except {} and preview as non-color data.\n",
                layout.normals(),
                colors.join(", ")
            );
            text += match &model {
                Some(_) => {
                    "Tangents of the normal map: MikkTSpace. preview.png is the model with the maps on, from four sides.\n"
                }
                None => "preview.png is the lit tile seen straight on, at the size of the maps.\n",
            };
            if model.is_none() && maps.contains(&"transmission") {
                text += "preview_backlit.png is the same with a bright sky behind the glass.\n";
            }
        }
        if let Some(model) = &model {
            text += &where_to(model);
        }
        text += &notes;
        for warning in &steps.warnings {
            // One picture does not repeat.
            if sprite.is_none() || !matches!(warning.kind, "seam" | "sparse" | "weak") {
                text += &format!("warning: {warning}\n");
            }
        }
        Ok(text)
    }
}

/// Which directory belongs to which material slot.
fn where_to(model: &matdesk::Model) -> String {
    let sets = model.sets();
    if sets.len() < 2 {
        return "One set of maps for all material slots of the model.\n".into();
    }
    let lines = sets.iter().map(|set| {
        let slots = model.slots_of(set).join(", ");
        format!("{}/ goes on: {slots}\n", set.folder())
    });
    lines.collect()
}

/// A ready material by the name that find_nodes gives, with or without its ending.
fn library(path: &str) -> &str {
    path.strip_suffix(".matdesk").unwrap_or(path)
}
/// Required maps that the graph does not have yet.
fn missing(steps: &matdesk::Steps) -> String {
    let lacks = |map: &&str| !steps.steps.iter().any(|s| s.name == **map);
    MAPS.into_iter()
        .filter(lacks)
        .collect::<Vec<_>>()
        .join(", ")
}

fn identity() -> Value {
    object([
        ("name", env!("CARGO_PKG_NAME").into()),
        ("version", env!("CARGO_PKG_VERSION").into()),
    ])
}

struct Answer {
    text: String,
    /// PNG file.
    picture: Option<Vec<u8>>,
}
impl From<String> for Answer {
    fn from(text: String) -> Self {
        Self {
            text,
            picture: None,
        }
    }
}

/// Arguments of one call, checked against the names in the tool list.
struct Arguments<'a>(&'a Value);
impl<'a> Arguments<'a> {
    fn new(tool: &str, value: &'a Value) -> Result<Self> {
        let schema = match &*TOOLS {
            Value::Array(tools) => tools
                .iter()
                .find(|t| t.get("name").and_then(Value::as_str) == Some(tool))
                .and_then(|t| t.get("inputSchema")?.get("properties")),
            _ => None,
        };
        let (Some(Value::Object(known)), Value::Object(given)) = (schema, value) else {
            return Err("expected arguments".into());
        };
        for (key, _) in given {
            if !known.iter().any(|(k, _)| k == key) {
                let names: Vec<_> = known.iter().map(|(k, _)| k.as_str()).collect();
                return Err(
                    format!("unknown argument {key}; expected {}", names.join(", ")).into(),
                );
            }
        }
        Ok(Self(value))
    }
    fn get(&self, key: &str) -> Option<&'a Value> {
        self.0.get(key).filter(|v| **v != Value::Null)
    }
    fn text(&self, key: &str) -> Result<Option<&'a str>> {
        self.get(key)
            .map(|v| {
                v.as_str()
                    .ok_or_else(|| format!("{key} is a string").into())
            })
            .transpose()
    }
    fn required(&self, key: &str) -> Result<&'a str> {
        self.text(key)?
            .ok_or_else(|| format!("{key} is required").into())
    }
    fn flag(&self, key: &str) -> Result<bool> {
        match self.get(key) {
            None => Ok(false),
            Some(Value::Bool(on)) => Ok(*on),
            Some(_) => Err(format!("{key} is true or false").into()),
        }
    }
    fn number(&self, key: &str) -> Result<Option<f64>> {
        self.get(key)
            .map(|v| {
                v.as_f64()
                    .ok_or_else(|| format!("{key} is a number").into())
            })
            .transpose()
    }
    fn size(&self, key: &str, low: u32, high: u32) -> Result<Option<u32>> {
        match self.number(key)? {
            None => Ok(None),
            Some(n) if n.fract() == 0. && (f64::from(low)..=f64::from(high)).contains(&n) => {
                Ok(Some(n as u32))
            }
            Some(_) => Err(format!("{key} is a whole number from {low} to {high}").into()),
        }
    }
    /// Refuse arguments of `look` that say nothing about this kind of file.
    fn only(&self, used: &[&str], kind: &str) -> Result<()> {
        match self.0 {
            Value::Object(given) => match given.iter().find(|(k, _)| !used.contains(&k.as_str())) {
                Some((key, _)) => {
                    Err(format!("{key} works with {kind} {}", used.join(", ")).into())
                }
                None => Ok(()),
            },
            _ => Ok(()),
        }
    }
    fn zoom(&self) -> Result<f64> {
        let zoom = self.number("zoom")?.unwrap_or(1.);
        match (1. ..=16.).contains(&zoom) {
            true => Ok(zoom),
            false => Err("zoom is 1 to 16".into()),
        }
    }
    fn center(&self) -> Result<[f64; 2]> {
        let Some(center) = self.get("center") else {
            return Ok([0.5; 2]);
        };
        let at = |v: &Value| v.as_f64().filter(|n| (0. ..=1.).contains(n));
        match center {
            Value::Array(items) => match items.as_slice() {
                [x, y] => at(x).zip(at(y)).map(|(x, y)| [x, y]),
                _ => None,
            },
            _ => None,
        }
        .ok_or_else(|| "center is [x, y] with both from 0 to 1".into())
    }
    fn steps<'s>(&'s self, known: &matdesk::Steps) -> Result<Vec<&'s str>> {
        let Some(list) = self.get("steps") else {
            return Ok(vec![]);
        };
        let Value::Array(list) = list else {
            return Err("steps is a list of names".into());
        };
        let mut names: Vec<&str> = vec![];
        for name in list {
            let name = name.as_str().ok_or("steps is a list of names")?;
            if !known
                .steps
                .iter()
                .any(|s| s.name == name && s.values.is_some())
            {
                return Err(format!("no step {name} that can be saved as a picture").into());
            }
            if !names.contains(&name) {
                names.push(name);
            }
        }
        Ok(names)
    }
    /// Whether to save one picture with alpha, `usual` when no target is named, and then
    /// whether its color is premultiplied.
    fn sprite(&self, usual: bool) -> Result<Option<bool>> {
        let premultiplied = self.flag("premultiplied")?;
        let sprite = match self.text("target")? {
            Some(target) => target == "sprite",
            None => usual && self.get("pack").is_none(),
        };
        let other = ["normals", "glossiness", "pack"];
        match other.into_iter().find(|key| self.get(key).is_some()) {
            Some(key) if sprite => Err(format!("{key} works with the maps of a material").into()),
            _ if premultiplied && !sprite => Err("premultiplied works with target=sprite".into()),
            _ => Ok(sprite.then_some(premultiplied)),
        }
    }
    fn request(&self) -> Result<Request> {
        let target = match self.text("target")? {
            None => Target::Maps,
            Some(name) => Target::parse(name).ok_or_else(|| {
                format!(
                    "target is sprite, final or one of {}",
                    Target::NAMES.join(", ")
                )
            })?,
        };
        let normals_down = match self.text("normals")? {
            None => None,
            Some("opengl") => Some(false),
            Some("directx") => Some(true),
            Some(_) => return Err("normals is opengl or directx".into()),
        };
        Ok(Request {
            target,
            normals_down,
            glossiness: self.flag("glossiness")?,
            packs: self.packs()?,
        })
    }
    /// `"orm"`, or an object such as `{"mask": ["height", 0, "roughness"]}`.
    fn packs(&self) -> Result<Vec<Pack>> {
        const EXPECTED: &str =
            "pack is \"orm\" or an object such as {\"mask\": [\"height\", 0, \"roughness\"]}";
        Ok(match self.get("pack") {
            None => vec![],
            Some(Value::Object(members)) => members
                .iter()
                .map(|(name, channels)| {
                    let Value::Array(channels) = channels else {
                        return Err(EXPECTED.into());
                    };
                    let channel = |c: &Value| match c {
                        Value::Number(level) => Ok(level.clone()),
                        c => c.as_str().map(String::from).ok_or(EXPECTED),
                    };
                    let channels = channels
                        .iter()
                        .map(channel)
                        .collect::<std::result::Result<Vec<_>, _>>()?;
                    Ok(Pack::parse(&format!("{name}={}", channels.join(",")))?)
                })
                .collect::<Result<_>>()?,
            Some(value) => vec![Pack::parse(value.as_str().ok_or(EXPECTED)?)?],
        })
    }
    fn depths(&self, saved: impl Fn(&str) -> bool) -> Result<Depths> {
        let depth = |key: &str, value: &Value| {
            value
                .as_f64()
                .filter(|bits| [8., 16.].contains(bits))
                .and_then(|bits| Depth::new(bits as u64))
                .ok_or_else(|| format!("{key}: PNG files have 8 or 16 bits"))
        };
        let mut depths = Depths {
            fine_normals: true,
            ..Depths::default()
        };
        if let Some(value) = self.get("bits") {
            depths.every = Some(depth("bits", value)?);
        }
        match self.get("map_bits") {
            None => (),
            Some(Value::Object(members)) => {
                for (name, value) in members {
                    if !saved(name) {
                        return Err(format!("map_bits: this export has no {name}").into());
                    }
                    depths.named.insert(name.clone(), depth(name, value)?);
                }
            }
            Some(_) => return Err("map_bits is an object such as {\"roughness\": 16}".into()),
        }
        Ok(depths)
    }
    fn models(&self) -> Result<Vec<&'a str>> {
        let expected = "models is a list such as [\"drum.glb\", \"crate.glb,Metal=Steel\"]";
        match self.get("models") {
            None => Ok(vec![]),
            Some(Value::Array(list)) if !list.is_empty() => {
                let read = |v: &'a Value| v.as_str().filter(|s| matdesk::chooses_model(s));
                let list: Option<Vec<_>> = list.iter().map(read).collect();
                list.ok_or_else(|| expected.into())
            }
            Some(_) => Err(expected.into()),
        }
    }
    fn set(&self) -> Result<Vec<(String, String)>> {
        match self.get("set") {
            None => Ok(vec![]),
            Some(Value::Object(members)) => members
                .iter()
                .map(|(key, value)| Ok((key.clone(), setting("set", key, value)?)))
                .collect(),
            Some(_) => Err("set is an object of parameter values".into()),
        }
    }
}

/// A parameter value as the graph language writes it.
fn setting(argument: &str, key: &str, value: &Value) -> Result<String> {
    match value {
        Value::Number(text) => Ok(text.clone()),
        Value::String(text) if text.contains('(') => Ok(text.clone()),
        // In quotes, so that a number written as text stays a mistake.
        Value::String(text) => {
            let text = text.replace('"', "\\\"").replace('\n', "\\n");
            Ok(format!("\"{text}\""))
        }
        _ => Err(format!(
            "{argument} {key}: expected a number, a color such as \"srgb(180,105,75)\", or words"
        )
        .into()),
    }
}

fn edit(mut text: String, edits: &Value) -> Result<String> {
    let Value::Array(edits) = edits else {
        return Err("edits is a list of {old, new}".into());
    };
    for (i, edit) in edits.iter().enumerate() {
        let part = |key| edit.get(key).and_then(Value::as_str);
        let (Some(old), Some(new)) = (part("old"), part("new")) else {
            return Err(format!("edit {}: expected old and new", i + 1).into());
        };
        let found = if old.is_empty() {
            0
        } else {
            text.matches(old).count()
        };
        if found != 1 {
            return Err(format!(
                "Not saved. Edit {}: old text occurs {found} times and must occur once. view=source shows the current text",
                i + 1
            )
            .into());
        }
        text = text.replacen(old, new, 1);
    }
    Ok(text)
}

/// Complete materials an agent can start from, as name and text: by subject, and in each
/// the best first.
const MATERIALS: &[(&str, &str)] = &[
    (
        "brick_wall",
        include_str!("../examples/brick_wall/wall.matdesk"),
    ),
    ("old_brick", include_str!("../examples/old_brick.matdesk")),
    ("mossy_wall", include_str!("../examples/mossy_wall.matdesk")),
    (
        "mossy_brick",
        include_str!("../examples/mossy_brick.matdesk"),
    ),
    (
        "broken_plaster",
        include_str!("../examples/broken_plaster.matdesk"),
    ),
    (
        "sandstone_wall",
        include_str!("../examples/agent/sandstone_wall.matdesk"),
    ),
    (
        "weathered_concrete",
        include_str!("../examples/weathered_concrete.matdesk"),
    ),
    (
        "washed_concrete",
        include_str!("../examples/washed_concrete.matdesk"),
    ),
    (
        "terracotta_floor",
        include_str!("../examples/terracotta/floor.matdesk"),
    ),
    (
        "quarry_tiles",
        include_str!("../examples/quarry_tiles.matdesk"),
    ),
    (
        "dusty_floor",
        include_str!("../examples/dusty_floor.matdesk"),
    ),
    (
        "dusty_tiles",
        include_str!("../examples/dusty_tiles.matdesk"),
    ),
    (
        "marble_floor",
        include_str!("../examples/marble_floor.matdesk"),
    ),
    (
        "glazed_tiles",
        include_str!("../examples/glazed_tiles.matdesk"),
    ),
    (
        "broken_tiles",
        include_str!("../examples/agent/broken_tiles.matdesk"),
    ),
    (
        "chipped_tiles",
        include_str!("../examples/chipped_tiles.matdesk"),
    ),
    (
        "terrazzo_tiles",
        include_str!("../examples/terrazzo_tiles.matdesk"),
    ),
    (
        "limestone_paving",
        include_str!("../examples/limestone_paving.matdesk"),
    ),
    ("oak_floor", include_str!("../examples/oak_floor.matdesk")),
    ("oak_boards", include_str!("../examples/oak_boards.matdesk")),
    (
        "painted_parquet",
        include_str!("../examples/painted_parquet.matdesk"),
    ),
    (
        "walnut_parquet",
        include_str!("../examples/agent/walnut_parquet.matdesk"),
    ),
    ("barn_wood", include_str!("../examples/barn_wood.matdesk")),
    (
        "cobbled_street",
        include_str!("../examples/cobbled_street.matdesk"),
    ),
    (
        "rainy_street",
        include_str!("../examples/rainy_street.matdesk"),
    ),
    (
        "wet_cobbles",
        include_str!("../examples/wet_cobbles.matdesk"),
    ),
    (
        "snowy_street",
        include_str!("../examples/snowy_street.matdesk"),
    ),
    (
        "snowy_cobbles",
        include_str!("../examples/snowy_cobbles.matdesk"),
    ),
    (
        "crazy_paving",
        include_str!("../examples/crazy_paving.matdesk"),
    ),
    (
        "asphalt_road",
        include_str!("../examples/asphalt_road.matdesk"),
    ),
    ("rainy_road", include_str!("../examples/rainy_road.matdesk")),
    (
        "wet_asphalt",
        include_str!("../examples/wet_asphalt.matdesk"),
    ),
    (
        "weathered_steel",
        include_str!("../examples/weathered_steel.matdesk"),
    ),
    (
        "steel_plate",
        include_str!("../examples/steel_plate.matdesk"),
    ),
    (
        "rusting_paint",
        include_str!("../examples/rusting_paint.matdesk"),
    ),
    ("rusty_roof", include_str!("../examples/rusty_roof.matdesk")),
    ("tin_roof", include_str!("../examples/tin_roof.matdesk")),
    (
        "brass_hatch",
        include_str!("../examples/agent/brass_hatch.matdesk"),
    ),
    (
        "marked_crate",
        include_str!("../examples/marked_crate.matdesk"),
    ),
    (
        "arabic_sign",
        include_str!("../examples/agent/arabic_sign.matdesk"),
    ),
    (
        "workshop_bolts",
        include_str!("../examples/workshop_bolts.matdesk"),
    ),
    (
        "painted_steel",
        include_str!("../examples/painted_steel.matdesk"),
    ),
    (
        "extinguisher",
        include_str!("../examples/models/extinguisher.matdesk"),
    ),
    ("beeswax", include_str!("../examples/beeswax.matdesk")),
    (
        "carbon_fiber",
        include_str!("../examples/carbon_fiber.matdesk"),
    ),
    (
        "labradorite",
        include_str!("../examples/labradorite.matdesk"),
    ),
    ("suede", include_str!("../examples/suede.matdesk")),
    (
        "exposed_aggregate",
        include_str!("../examples/exposed_aggregate.matdesk"),
    ),
    (
        "brushed_steel",
        include_str!("../examples/brushed_steel.matdesk"),
    ),
    (
        "hammered_window",
        include_str!("../examples/hammered_window.matdesk"),
    ),
    (
        "herringbone_tweed",
        include_str!("../examples/herringbone_tweed.matdesk"),
    ),
    ("pine_bark", include_str!("../examples/pine_bark.matdesk")),
    (
        "pressed_cork",
        include_str!("../examples/pressed_cork.matdesk"),
    ),
    (
        "quartersawn_oak",
        include_str!("../examples/quartersawn_oak.matdesk"),
    ),
    ("raw_denim", include_str!("../examples/raw_denim.matdesk")),
    (
        "strand_board",
        include_str!("../examples/strand_board.matdesk"),
    ),
    (
        "sunbaked_mud",
        include_str!("../examples/sunbaked_mud.matdesk"),
    ),
    (
        "weathered_board",
        include_str!("../examples/weathered_board.matdesk"),
    ),
    (
        "river_stones",
        include_str!("../examples/river_stones.matdesk"),
    ),
    ("rock_cliff", include_str!("../examples/rock_cliff.matdesk")),
    (
        "cooling_lava",
        include_str!("../examples/cooling_lava.matdesk"),
    ),
    (
        "crushed_stone",
        include_str!("../examples/crushed_stone.matdesk"),
    ),
    (
        "stone_chippings",
        include_str!("../examples/stone_chippings.matdesk"),
    ),
    (
        "cracked_mud",
        include_str!("../examples/cracked_mud.matdesk"),
    ),
    (
        "desert_sand",
        include_str!("../examples/desert_sand.matdesk"),
    ),
    (
        "woodland_floor",
        include_str!("../examples/woodland_floor.matdesk"),
    ),
    (
        "autumn_leaves",
        include_str!("../examples/autumn_leaves.matdesk"),
    ),
    ("bark_mulch", include_str!("../examples/bark_mulch.matdesk")),
    ("mown_lawn", include_str!("../examples/mown_lawn.matdesk")),
    ("straw_bed", include_str!("../examples/straw_bed.matdesk")),
    (
        "forest_moss",
        include_str!("../examples/forest_moss.matdesk"),
    ),
    (
        "settled_snow",
        include_str!("../examples/settled_snow.matdesk"),
    ),
    ("fresh_snow", include_str!("../examples/fresh_snow.matdesk")),
    (
        "water_surface",
        include_str!("../examples/water_surface.matdesk"),
    ),
    (
        "cable_sweater",
        include_str!("../examples/cable_sweater.matdesk"),
    ),
    (
        "woolly_sweater",
        include_str!("../examples/woolly_sweater.matdesk"),
    ),
    (
        "aran_sweater",
        include_str!("../examples/aran_sweater.matdesk"),
    ),
    (
        "wool_blanket",
        include_str!("../examples/agent/wool_blanket.matdesk"),
    ),
    ("blue_denim", include_str!("../examples/blue_denim.matdesk")),
    ("wool_felt", include_str!("../examples/wool_felt.matdesk")),
    ("cut_carpet", include_str!("../examples/cut_carpet.matdesk")),
    ("short_fur", include_str!("../examples/short_fur.matdesk")),
    (
        "saddle_leather",
        include_str!("../examples/saddle_leather.matdesk"),
    ),
    ("snake_skin", include_str!("../examples/snake_skin.matdesk")),
    (
        "star_window",
        include_str!("../examples/agent/star_window.matdesk"),
    ),
    ("star_glass", include_str!("../examples/star_glass.matdesk")),
    (
        "reeded_glass",
        include_str!("../examples/reeded_glass.matdesk"),
    ),
    (
        "frosted_glass",
        include_str!("../examples/frosted_glass.matdesk"),
    ),
    (
        "dirty_glass",
        include_str!("../examples/dirty_glass.matdesk"),
    ),
    ("wet_window", include_str!("../examples/wet_window.matdesk")),
    (
        "stained_glass",
        include_str!("../examples/stained_glass.matdesk"),
    ),
];

/// What some of them read besides each other, under the names they use.
const PARTS: &[(&str, &[u8])] = &[
    (
        "extinguisher.glb",
        include_bytes!("../examples/models/extinguisher.glb"),
    ),
    (
        "tile_crack.matdesk",
        include_bytes!("../examples/agent/tile_crack.matdesk"),
    ),
    (
        "materials/mineral_veins.matdesk",
        include_bytes!("../examples/materials/mineral_veins.matdesk"),
    ),
    (
        "art/handling.svg",
        include_bytes!("../examples/art/handling.svg"),
    ),
];

/// What a graph is, where its text does not open with that.
const ABOUT: [(&str, &str); 6] = [
    (
        "arabic_sign",
        "Enamel street sign in Arabic and English on a folded steel plate, chipped and rusting at the screws.",
    ),
    (
        "brass_hatch",
        "Worn brass tread plate with screwed strips, polished where feet pass and green in the low parts.",
    ),
    (
        "sandstone_wall",
        "Wall of rough warm sandstone blocks with worn joints.",
    ),
    (
        "star_window",
        "Window of colored glass in lead, a planned pattern of eight-pointed stars.",
    ),
    (
        "walnut_parquet",
        "Black walnut parquet, sawn blocks with eased edges and a rubbed satin finish.",
    ),
    (
        "wool_blanket",
        "Cream wool blanket with red and green stripes, thick yarn.",
    ),
];

/// Materials that look painted by hand. They stay apart from the realistic ones, so that
/// nobody gets one for the other.
const STYLIZED: &[(&str, &str)] = &[
    (
        "stylized_planks",
        include_str!("../examples/stylized_planks.matdesk"),
    ),
    (
        "stylized_bricks",
        include_str!("../examples/stylized_bricks.matdesk"),
    ),
    (
        "stylized_grass",
        include_str!("../examples/stylized_grass.matdesk"),
    ),
    (
        "stylized_stone_blocks",
        include_str!("../examples/stylized_stone_blocks.matdesk"),
    ),
    (
        "stylized_roof_tiles",
        include_str!("../examples/stylized_roof_tiles.matdesk"),
    ),
    (
        "stylized_cobbles",
        include_str!("../examples/stylized_cobbles.matdesk"),
    ),
    (
        "stylized_plaster",
        include_str!("../examples/stylized_plaster.matdesk"),
    ),
    (
        "stylized_cliff",
        include_str!("../examples/stylized_cliff.matdesk"),
    ),
    (
        "stylized_dirt_path",
        include_str!("../examples/stylized_dirt_path.matdesk"),
    ),
];

/// Finished sprites, for effects and interfaces. They are few and stay apart from the
/// materials.
const SPRITES: &[(&str, &str)] = &[
    (
        "spell_circle",
        include_str!("../examples/spell_circle.matdesk"),
    ),
    (
        "smoke_burst",
        include_str!("../examples/smoke_burst.matdesk"),
    ),
    ("game_panel", include_str!("../examples/game_panel.matdesk")),
];
/// Everything that is ready, as name and text.
fn ready() -> impl Iterator<Item = &'static (&'static str, &'static str)> {
    MATERIALS.iter().chain(STYLIZED).chain(SPRITES)
}

/// The comment that opens every one of them.
fn about(name: &str, source: &'static str) -> &'static str {
    if let Some((_, about)) = ABOUT.iter().find(|(n, _)| *n == name) {
        return about;
    }
    source.lines().next().unwrap_or("").trim_start_matches("# ")
}

fn plain(name: &str) -> String {
    name.to_lowercase().replace(['_', '@'], "")
}

/// Where a search fits both alike, the first of these comes after the second.
const SECOND: [(&str, &str); 2] = [("AranKnit", "CableKnit"), ("knit_loops", "KnitStitches")];

fn find(query: &str) -> String {
    let line = |e: &discovery::Entry| {
        let first = e.summary.split_inclusive(". ").next().unwrap_or("");
        format!("{} [{}] {}\n", e.signature(false), e.category, first.trim())
    };
    if query.is_empty() {
        let mut entries: Vec<_> = discovery::nodes("").collect();
        entries.sort_by_key(|e| e.category);
        let list = |ready: &[(&str, &'static str)]| {
            let lines = ready.iter();
            let lines = lines.map(|(name, source)| format!("- {name}: {}", about(name, source)));
            lines.collect::<Vec<_>>().join("\n")
        };
        let guide = GUIDE.replace("{MATERIALS}", &list(MATERIALS));
        let guide = guide.replace("{STYLIZED}", &list(STYLIZED));
        let guide = guide.replace("{SPRITES}", &list(SPRITES));
        let mut out = format!("{guide}\n# Everything there is, by category\n");
        let mut category = "";
        for e in entries {
            if e.category != category {
                category = e.category;
                out += &format!("\n{category}\n");
            }
            out += &format!("  {}\n", e.signature(false));
        }
        return out
            + "\nAsk find_nodes for names, several at once, to get their meaning, limits and an example.\n";
    }
    let mut out = String::new();
    // Several exact names at once save the agent a round trip each.
    let exact = |name: &str| {
        let found = ready().find(|(m, _)| plain(m) == plain(name));
        match found {
            Some((name, source)) => {
                let among = |list: &[(&str, &str)]| list.iter().any(|(m, _)| m == name);
                let kind = match (among(SPRITES), among(STYLIZED)) {
                    (true, _) => "sprite",
                    (_, true) => "stylized material",
                    _ => "material",
                };
                Some(format!("{name}.matdesk, a complete {kind}:\n{source}"))
            }
            None => discovery::inspect(name).map(|e| e.documentation()),
        }
    };
    let names = query.split([',', ' ']).filter(|w| !w.is_empty());
    let found: Option<Vec<_>> = names.map(exact).collect();
    let words: Vec<_> = query
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| w.len() > 2)
        .map(str::to_owned)
        .collect();
    let mut hits: Vec<_> = discovery::nodes("")
        .filter_map(|e| {
            let name = e.name.to_lowercase();
            let text = format!("{name} {} {}", e.category, e.summary).to_lowercase();
            let score: usize = words
                .iter()
                .map(|w| 3 * usize::from(name.contains(w)) + 2 * usize::from(text.contains(w)))
                .sum();
            (score > 0).then_some((score, e))
        })
        .collect();
    hits.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    for (second, first) in SECOND {
        let at = |name| hits.iter().position(|(_, e)| plain(e.name) == plain(name));
        if let (Some(from), Some(to)) = (at(second), at(first))
            && from < to
            && hits[from].0 == hits[to].0
        {
            hits[from..=to].rotate_left(1);
        }
    }
    let mut whole: Vec<_> = ready()
        .filter_map(|(name, source)| {
            let text = format!("{name} {}", source.to_lowercase());
            let score = words.iter().filter(|w| text.contains(*w)).count();
            (score > 0).then_some((score, name, about(name, source)))
        })
        .collect();
    whole.sort_by_key(|(score, ..)| std::cmp::Reverse(*score));
    let mut materials = String::new();
    for (_, name, about) in whole.iter().take(5) {
        materials += &format!("  {name}: {about}\n");
    }
    if !materials.is_empty() {
        materials.insert_str(
            0,
            "Complete materials to start from, ask for the name to get the text:\n",
        );
    }
    if let Some(found) = found {
        for text in &found {
            out += text;
            out += "\n";
        }
        // One plain word such as rust may mean more than the node of that name.
        let material = ready().any(|(m, _)| plain(m) == plain(query.trim()));
        if found.len() == 1 && !words.is_empty() && !material {
            for (_, e) in (hits.iter())
                .filter(|(_, e)| e.name.to_lowercase().contains(&words[0]))
                .filter(|(_, e)| plain(e.name) != plain(query.trim()))
                .take(5)
            {
                out += &format!("See also {}", line(e));
            }
            for (_, name, about) in &whole {
                if name.contains(&words[0]) || about.to_lowercase().contains(&words[0]) {
                    out += &format!("Complete material {name}: {about}\n");
                }
            }
        }
        return out;
    }
    for (_, entry) in hits.iter().take(20) {
        out += &line(entry);
    }
    match hits.len() {
        0 if !materials.is_empty() => materials,
        0 => format!(
            "Nothing matches {query:?}. Call find_nodes without a query for the full list.\n"
        ),
        1..=20 => out + &materials,
        n => out + &format!("and {} more; add a word\n", n - 20) + &materials,
    }
}

/// Any export format as RGB8.
fn color(image: Image) -> Image {
    let bytes = match image.format {
        Format::Rgb8 => return image,
        Format::Gray8 => image.bytes.iter().flat_map(|v| [*v; 3]).collect(),
        Format::Gray16 => (image.bytes.iter().step_by(2))
            .flat_map(|v| [*v; 3])
            .collect(),
        Format::Rgb16 => image.bytes.iter().step_by(2).copied().collect(),
        Format::Rgba8 | Format::Rgba16 => unreachable!("pictures to look at have no alpha"),
    };
    Image {
        format: Format::Rgb8,
        bytes,
        ..image
    }
}

/// A part of `size` pixels around `center`, across the seam where needed.
fn crop(image: Image, size: [u32; 2], center: [f64; 2]) -> Image {
    let [w, h] = image.dimensions.map(|n| n as usize);
    let cut = [
        (size[0] as usize).clamp(1, w),
        (size[1] as usize).clamp(1, h),
    ];
    if cut == [w, h] {
        return image;
    }
    let start = |n: usize, c: f64, part: usize| ((c * n as f64) as usize + n - part / 2) % n;
    let (x, y) = (start(w, center[0], cut[0]), start(h, center[1], cut[1]));
    let mut bytes = Vec::with_capacity(3 * cut[0] * cut[1]);
    for row in 0..cut[1] {
        for col in 0..cut[0] {
            let i = 3 * ((y + row) % h * w + (x + col) % w);
            bytes.extend(&image.bytes[i..i + 3]);
        }
    }
    Image {
        dimensions: cut.map(|n| n as u32),
        format: Format::Rgb8,
        bytes,
    }
}

/// A sprite on a checkerboard, and at half the size on black and on white. `part` cuts out
/// what is shown.
pub(crate) fn on_grounds(sprite: &export::Sprite, part: impl Fn(Image) -> Image) -> Image {
    use export::Ground::{Black, Board, White};
    const GAP: usize = 6;
    let large = part(sprite.over(Board));
    let [w, h] = large.dimensions.map(|n| n as usize);
    let small = [w.div_ceil(2), h.div_ceil(2)];
    let size = [w + GAP + small[0], h.max(2 * small[1] + GAP)];
    let mut rgb = [28, 28, 30].repeat(size[0] * size[1]);
    let mut put = |[x, y]: [usize; 2], [w, h]: [usize; 2], from: &[u8]| {
        for (row, line) in from.chunks_exact(3 * w).take(h).enumerate() {
            rgb[3 * ((y + row) * size[0] + x)..][..3 * w].copy_from_slice(line);
        }
    };
    put([0, 0], [w, h], &large.bytes);
    for (i, ground) in [Black, White].into_iter().enumerate() {
        let shown = resize([w, h], &part(sprite.over(ground)).bytes, small);
        put([w + GAP, i * (small[1] + GAP)], small, &shown);
    }
    Image {
        dimensions: size.map(|n| n as u32),
        format: Format::Rgb8,
        bytes: rgb,
    }
}

/// Average the exact source area behind every target pixel.
fn resize([w, h]: [usize; 2], rgb: &[u8], [tw, th]: [usize; 2]) -> Vec<u8> {
    // Source texels and their shares for each target pixel along one axis.
    let shares = |from: usize, to: usize| -> Vec<Vec<(usize, f32)>> {
        let step = from as f64 / to as f64;
        let cover = |i: usize| {
            let (start, end) = (i as f64 * step, (i + 1) as f64 * step);
            (start as usize..(end.ceil() as usize).min(from))
                .map(|k| {
                    let part = end.min(k as f64 + 1.) - start.max(k as f64);
                    (k, (part / step) as f32)
                })
                .collect()
        };
        (0..to).map(cover).collect()
    };
    let (columns, rows) = (shares(w, tw), shares(h, th));
    let mut out = Vec::with_capacity(3 * tw * th);
    for row in &rows {
        let mut line = vec![0f32; 3 * w];
        for &(y, share) in row {
            for (sum, v) in line.iter_mut().zip(&rgb[3 * w * y..][..3 * w]) {
                *sum += share * f32::from(*v);
            }
        }
        for column in &columns {
            for c in 0..3 {
                let sum: f32 = column
                    .iter()
                    .map(|(x, share)| share * line[3 * x + c])
                    .sum();
                out.push(sum.round() as u8);
            }
        }
    }
    out
}

/// The reference at the same height on the right, keeping its proportions.
fn beside(image: Image, reference: &Picture) -> Image {
    const GAP: usize = 8;
    let [w, h] = image.dimensions.map(|n| n as usize);
    let width = (reference.w * h / reference.h).clamp(1, 2 * h);
    let right = resize([reference.w, reference.h], &reference.rgb, [width, h]);
    let mut bytes = Vec::with_capacity(3 * (w + GAP + width) * h);
    for (a, b) in image
        .bytes
        .chunks_exact(3 * w)
        .zip(right.chunks_exact(3 * width))
    {
        bytes.extend(a);
        bytes.extend([255; 3 * GAP]);
        bytes.extend(b);
    }
    Image {
        dimensions: [(w + GAP + width) as u32, h as u32],
        format: Format::Rgb8,
        bytes,
    }
}

/// PNG below the size limit, reduced as little as that takes.
fn small_enough(image: &Image) -> Result<(Vec<u8>, [u32; 2])> {
    let [w, h] = image.dimensions.map(|n| n as usize);
    let mut scale = 1f64;
    loop {
        let size = [w, h].map(|n| ((n as f64 * scale) as usize).max(1));
        let reduced = match scale {
            1. => None,
            _ => Some(resize([w, h], &image.bytes, size)),
        };
        let mut out = vec![];
        encode(
            &mut out,
            size.map(|n| n as u32),
            ColorType::Rgb,
            BitDepth::Eight,
            Compression::Balanced,
            reduced.as_ref().unwrap_or(&image.bytes),
        )?;
        if out.len() <= LARGEST_PICTURE || size[0].min(size[1]) < 64 {
            return Ok((out, size.map(|n| n as u32)));
        }
        // File size follows the number of pixels.
        scale *= 0.96 * (LARGEST_PICTURE as f64 / out.len() as f64).sqrt();
    }
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - chunk.len()));
        for i in 0..4 {
            out.push(match i <= chunk.len() {
                true => ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char,
                false => '=',
            });
        }
    }
    out
}

#[test]
fn base64_pads_short_ends() {
    for (bytes, text) in [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
    ] {
        assert_eq!(base64(bytes.as_bytes()), text);
    }
    assert_eq!(base64(&[255, 254, 253]), "//79");
}

#[test]
fn the_guide_examples_render_without_warnings() {
    let examples: Vec<_> = GUIDE.split("```text\n").skip(1).collect();
    assert_eq!(examples.len(), 4);
    for (i, example) in examples.iter().enumerate() {
        let mut session = matdesk::Session::default();
        let text = example.split("```").next().unwrap();
        if text.contains("model(") {
            // It names files that stand beside it.
            let dir = std::env::temp_dir().join(format!("matdesk-guide-{}", std::process::id()));
            fs::create_dir_all(&dir).unwrap();
            for file in [
                "models/crate.glb",
                "barn_wood.matdesk",
                "rusting_paint.matdesk",
            ] {
                let name = file.rsplit('/').next().unwrap();
                fs::copy(Path::new("examples").join(file), dir.join(name)).unwrap();
            }
            session
                .load_within(&dir, "a.matdesk", Some(text), &[])
                .unwrap();
            fs::remove_dir_all(dir).unwrap();
            let steps = session.steps(CHECK_SIZE, CHECK_SIZE).unwrap();
            assert!(steps.warnings.is_empty(), "{:?}", steps.warnings);
            assert!(missing(&steps).is_empty());
            continue;
        }
        session.replace_inline(text, &[]).unwrap_or_else(|_| {
            session.apply(text).unwrap();
        });
        let steps = session.steps(CHECK_SIZE, CHECK_SIZE).unwrap();
        assert!(steps.warnings.is_empty(), "{:?}", steps.warnings);
        assert!(i > 0 || missing(&steps).is_empty());
    }
}

#[test]
fn crops_wrap_and_pictures_shrink_to_fit() {
    let image = Image {
        dimensions: [4, 4],
        format: Format::Rgb8,
        bytes: (0..16).flat_map(|i| [i; 3]).collect(),
    };
    let part = crop(image, [2, 2], [0., 0.]);
    assert_eq!(part.dimensions, [2, 2]);
    assert_eq!(
        part.bytes.chunks(3).map(|p| p[0]).collect::<Vec<_>>(),
        [15, 12, 3, 0]
    );
    assert_eq!(resize([2, 2], &part.bytes, [1, 1]), [8; 3]);
    // Noise does not compress.
    let mut seed = 1u32;
    let mut noise = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 24) as u8
    };
    let image = Image {
        dimensions: [700, 500],
        format: Format::Rgb8,
        bytes: (0..700 * 500 * 3).map(|_| noise()).collect(),
    };
    let (png, [w, h]) = small_enough(&image).unwrap();
    assert!(
        (450..600).contains(&w) && (320..430).contains(&h),
        "{w}x{h}"
    );
    assert!((LARGEST_PICTURE / 2..=LARGEST_PICTURE).contains(&png.len()));
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_readme_counts_the_ready_materials() {
        let page = include_str!("../README.md");
        let text = format!("**{} complete materials**", super::MATERIALS.len());
        assert!(page.contains(&text), "README.md does not say {text}");
    }
}
