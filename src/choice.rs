//! A model chosen from outside for a graph: `drum.glb`, or `drum.glb,Metal=Steel+Bolts`.
use crate::asset::{self, AssetKind, Files};
use crate::composite::{Definition, Loader};
use crate::{Error, Model, Node};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

/// Settings of `model` that a choice can carry; every other name is a part of the graph.
const OPTIONS: [&str; 6] = ["uv", "sets", "parts", "high", "distance", "pairs"];

#[derive(Clone, Debug)]
pub(crate) struct Chosen {
    pub model: Arc<Model>,
    /// The choice as it was written, with the names of its files alone.
    pub text: String,
}

/// The file at the start of a choice, and the settings after it. A file name may hold
/// commas itself.
fn split(text: &str) -> (&str, &str) {
    for (at, _) in text.match_indices(',') {
        if text[..at].trim() == "block"
            || AssetKind::of(text[..at].trim()) == Some(AssetKind::Model)
        {
            return (text[..at].trim(), &text[at + 1..]);
        }
    }
    (text.trim(), "")
}
/// Whether a word of a command line chooses a model.
pub fn chooses_model(text: &str) -> bool {
    let (file, _) = split(text);
    AssetKind::of(file) == Some(AssetKind::Model)
}
/// A short name for the maps of a choice: its file without folders and ending, and the parts
/// that it takes.
pub fn choice_name(text: &str) -> String {
    let (file, settings) = split(text);
    let file = last(file);
    let mut name = file
        .rsplit_once('.')
        .map_or(file, |(stem, _)| stem)
        .to_owned();
    for (key, value) in pairs(settings).flatten() {
        if key == "parts" {
            name = format!("{name}-{value}");
        }
    }
    name
}
fn last(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}
/// `NAME=VALUE` between commas.
fn pairs(settings: &str) -> impl Iterator<Item = Result<(&str, &str), String>> {
    let given = settings.split(',').map(str::trim).filter(|s| !s.is_empty());
    given.map(|pair| {
        let (key, value) = pair.split_once('=').ok_or_else(|| {
            format!("{pair}: after the model come settings such as Metal=Steel, where Metal is the name in the graph and Steel the one in the model")
        })?;
        Ok((key.trim(), value.trim()))
    })
}

/// A message about the call that nobody wrote, without its place.
fn plain(message: &str) -> String {
    let message = message.strip_prefix("chosen: ").unwrap_or(message);
    let end = message.rfind(" near `").unwrap_or(message.len());
    message[..end].into()
}

impl Chosen {
    /// Open the model. Below `root` its path counts from there, and nothing outside is read;
    /// without one it is a path like any other. Gives the files that were read too.
    pub fn open(
        text: &str,
        root: Option<&Path>,
        observe: &mut dyn FnMut(&Path),
    ) -> Result<(Self, Vec<PathBuf>), Error> {
        let unquoted = match asset::unquote(text.trim()) {
            Some((inner, rest)) if rest.trim().is_empty() => inner,
            _ => text.trim().to_owned(),
        };
        let (file, settings) = split(&unquoted);
        let at = |e: String| match e.starts_with(&format!("{file}: ")) {
            true => Error::Composite(e),
            false => Error::Composite(format!("{file}: {e}")),
        };
        let mut loader = Loader::new(root.map(Into::into), observe);
        let mut files = Files::new();
        let mut open = |name: &str| {
            let path = Path::new(name);
            let read = match (
                root,
                path.parent(),
                path.file_name().and_then(|n| n.to_str()),
            ) {
                (Some(root), ..) => loader.asset(root, name, AssetKind::Model),
                (None, Some(dir), Some(name)) => {
                    let dir = if dir.as_os_str().is_empty() {
                        Path::new(".")
                    } else {
                        dir
                    };
                    loader.asset(dir, name, AssetKind::Model)
                }
                _ => Err("expected a file".into()),
            };
            // Whoever chooses knows no folder of the graph.
            let read = read.map_err(|e| e.replace(" in the folder of the graph", ""));
            files.insert(name.into(), read);
        };
        let quote = asset::quote;
        let mut call = match file {
            "block" => "chosen=model(block".to_owned(),
            _ => {
                open(file);
                format!("chosen=model({}", quote(file))
            }
        };
        let mut shown = last(file).to_owned();
        let mut names = vec![];
        for pair in pairs(settings) {
            let (key, value) = pair.map_err(at)?;
            if !OPTIONS.contains(&key) {
                names.push(format!("{key}={value}"));
                shown += &format!(",{key}={value}");
                continue;
            }
            shown += &format!(",{key}={}", last(value));
            call += &match key {
                "parts" => format!(",parts={}", quote(&value.replace('+', ","))),
                "high" if value != "block" => {
                    open(value);
                    format!(",high={}", quote(value))
                }
                _ => format!(",{key}={value}"),
            };
        }
        if !names.is_empty() {
            call += &format!(",names={}", quote(&names.join(",")));
        }
        let mut one = Definition::inline(&(call + ")"))?;
        one.files = files;
        let batch = one.compile().map_err(|e| at(plain(&e.report().message)))?;
        let nodes = batch.iter().flat_map(|(_, stages)| stages);
        let model = nodes.map(|s| s.node.as_ref()).find_map(|node| match node {
            Node::Model(model) => Some(Arc::clone(model)),
            _ => None,
        });
        let model = model.ok_or_else(|| at("expected one model".into()))?;
        Ok((Self { model, text: shown }, loader.read()))
    }
}

#[test]
fn files_come_before_settings() {
    assert_eq!(split("a.glb"), ("a.glb", ""));
    assert_eq!(split("a, b.glb, X=Y,Z="), ("a, b.glb", " X=Y,Z="));
    assert_eq!(split("block,X=Y"), ("block", "X=Y"));
    assert!(chooses_model("C:\\a b\\c.GLB,Metal=x.png") && !chooses_model("a.png"));
    assert_eq!(
        choice_name("x/cup.v2.glb,parts=Cup+Lid,A=B"),
        "cup.v2-Cup+Lid"
    );
}
