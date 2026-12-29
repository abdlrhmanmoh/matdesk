//! Process-wide searchable DSL index. No filesystem access or texture evaluation.
use crate::{ArgInfo, ArgKind, NodeInfo, Session, builtin, bundled::GENERATORS, catalog};
use std::sync::LazyLock;

#[derive(Debug, PartialEq, Eq)]
pub enum Origin {
    Builtin,
    Catalog,
    Graph,
}

#[derive(Debug)]
pub struct Input {
    pub name: &'static str,
    pub kind: &'static str,
    pub default: Option<&'static str>,
}

#[derive(Debug)]
pub struct Entry {
    /// Canonical DSL spelling without the graph call prefix.
    pub name: &'static str,
    pub origin: Origin,
    pub category: &'static str,
    pub summary: &'static str,
    pub inputs: Vec<Input>,
    /// Repeated trailing group for catalog operations.
    pub repeat: Vec<Input>,
    pub min_repeat: u8,
    /// Result type or named graph ports.
    pub output: String,
    /// Standalone DSL assigning the result to `result`.
    pub example: String,
}

impl Entry {
    pub fn signature(&self, typed: bool) -> String {
        let mut args = self
            .inputs
            .iter()
            .chain(&self.repeat)
            .map(|a| {
                let mut s = a.name.to_owned();
                if typed {
                    s.push(':');
                    s.push_str(a.kind);
                }
                if let Some(value) = a.default {
                    s.push('=');
                    s.push_str(value);
                }
                s
            })
            .collect::<Vec<_>>();
        if !self.repeat.is_empty() {
            args.push("...".into());
        }
        let prefix = if self.origin == Origin::Graph {
            "@"
        } else {
            ""
        };
        format!(
            "{prefix}{}({}) -> {}",
            self.name,
            args.join(", "),
            self.output
        )
    }
}

fn extension(spec: &'static NodeInfo) -> Entry {
    let input = |arg: &ArgInfo| Input {
        name: arg.name,
        default: arg.default,
        kind: match arg.kind {
            ArgKind::Integer if matches!(arg.name, "mode" | "resample") => "integer|name",
            ArgKind::Integer => "integer",
            ArgKind::Number => "number",
            ArgKind::Field => match (spec.name, arg.name) {
                (_, "path") => "path",
                ("grayscale", _) | (_, "color") => "color",
                (_, "mask") => "gray",
                _ if spec.output == "gray|color" => spec.output,
                _ => "gray",
            },
        },
    };
    let args = match spec.name {
        "divide" | "power" | "modulo" | "min" | "max" => "gradient(),.5",
        "smoothstep" | "histogram_range" => "gradient(),.2,.8",
        "histogram_select" => "gradient(),.5,.3",
        "remap" => "gradient(),0,1,.2,.8",
        "quantize" => "gradient(),5",
        "curve" => "gradient(),.3,.1,.7,.9",
        "gradient_stops" => "gradient(),0,rgb(0,0,0),1,rgb(1,.5,0)",
        "grayscale" => "rgb(.3,.5,.7)",
        "transform2d" => "gradient(),.1,0,30,1,1",
        "translate" => "gradient(),.2,0",
        "rotate" => "gradient(),45,resample=nearest",
        "scale" => "gradient(),.5,1",
        "symmetry" | "tile" => "gradient(),3,2",
        "skew" => "gradient(),.3",
        "crop" => "gradient(),.1,.2,.5,.5",
        "path" => "0,0,.1,.2,.9,.8",
        "stroke" => "path(0,0,.1,.2,.9,.8),.05",
        "curve_layout" => "path(0,0,.1,.2,.9,.8),7,10,.05,.1",
        "blend_mode" => "gradient(),mode=overlay,b=.5,mask=1",
        _ => "gradient()",
    };
    Entry {
        name: spec.name,
        category: spec.category,
        summary: spec.summary,
        origin: Origin::Catalog,
        inputs: spec.args.iter().map(input).collect(),
        repeat: spec.repeat.iter().map(input).collect(),
        min_repeat: spec.min_repeat,
        output: spec.output.into(),
        example: format!("result={}({args})", spec.name),
    }
}

static INDEX: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    let mut entries = builtin::entries();
    entries.extend(catalog().iter().map(extension));
    for generator in GENERATORS.iter() {
        let def = &generator.definition;
        let mut session = Session::default();
        session
            .apply(generator.source)
            .expect("invalid bundled graph");
        let output = def
            .outputs()
            .iter()
            .map(|key| format!("{key}:{:?}", session.graph().kind(key)).to_ascii_lowercase())
            .collect::<Vec<_>>()
            .join(", ");
        entries.push(Entry {
            name: &def.name,
            category: generator.category,
            origin: Origin::Graph,
            summary: generator
                .source
                .lines()
                .next()
                .unwrap()
                .trim_start_matches("# "),
            inputs: def
                .defaults
                .iter()
                .map(|(key, value)| Input {
                    name: key,
                    default: Some(value),
                    kind: match key.as_str() {
                        "seed" | "scale" | "repeats" => "integer",
                        _ => "number",
                    },
                })
                .collect(),
            repeat: vec![],
            min_repeat: 0,
            output,
            example: format!("result=@{}()", def.name),
        });
    }
    entries.sort_by_cached_key(|e| e.name.to_ascii_lowercase());
    entries
});

/// ASCII-insensitive substring match on name or category. Empty lists everything.
pub fn nodes(filter: &str) -> impl Iterator<Item = &'static Entry> {
    let query = filter.to_ascii_lowercase();
    INDEX.iter().filter(move |e| {
        if query.is_empty() {
            return true;
        }
        if let Some(name) = query.strip_prefix('@') {
            e.origin == Origin::Graph && e.name.to_ascii_lowercase().contains(name)
        } else {
            e.name.to_ascii_lowercase().contains(&query) || e.category.contains(&query)
        }
    })
}

/// Exact name, ignoring ASCII case; an explicit @ restricts lookup to graphs.
pub fn inspect(name: &str) -> Option<&'static Entry> {
    nodes(name).find(|e| {
        e.name
            .eq_ignore_ascii_case(name.strip_prefix('@').unwrap_or(name))
    })
}
