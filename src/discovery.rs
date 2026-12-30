//! Process-wide searchable DSL index. No filesystem access or texture evaluation.
use crate::{
    ArgInfo, NodeInfo, NumberRange, Session, builtin, bundled::GENERATORS, catalog, catalog::Op,
};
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
    /// Bounds enforced for this numeric argument, when constrained.
    pub range: Option<NumberRange>,
}

#[derive(Debug)]
pub struct Entry {
    /// Canonical DSL spelling without the graph call prefix.
    pub name: &'static str,
    pub origin: Origin,
    pub category: &'static str,
    pub summary: &'static str,
    pub inputs: Vec<Input>,
    /// Repeated trailing group.
    pub repeat: Vec<Input>,
    pub min_repeat: u8,
    /// Result type or named graph ports.
    pub output: String,
    /// Cross-argument or count constraints that are not single-argument ranges.
    pub rules: &'static str,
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
    /// Every constrained argument with its accepted range.
    pub fn ranges(&self) -> impl Iterator<Item = (&'static str, NumberRange)> + '_ {
        self.inputs
            .iter()
            .chain(&self.repeat)
            .filter_map(|input| Some((input.name, input.range?)))
    }
    /// Text printed by `--inspect`: signature, summary, constraints and example.
    pub fn documentation(&self) -> String {
        use std::fmt::Write as _;
        let mut out = format!(
            "{} [{}]\n{}\n",
            self.signature(true),
            self.category,
            self.summary
        );
        let ranges = self
            .ranges()
            .map(|(name, range)| format!("{name} {range}"))
            .collect::<Vec<_>>();
        if !ranges.is_empty() {
            writeln!(out, "Ranges: {}", ranges.join(", ")).expect("string write");
        }
        if !self.rules.is_empty() {
            writeln!(out, "Rules: {}", self.rules).expect("string write");
        }
        writeln!(out, "{}", self.example).expect("string write");
        out
    }
}

fn entry(origin: Origin, op: &'static Op) -> Entry {
    let NodeInfo {
        name,
        category,
        summary,
        output,
        args,
        repeat,
        min_repeat,
    } = op.info;
    let input = |arg: &ArgInfo| Input {
        name: arg.name,
        default: arg.default,
        kind: arg.accepts,
        range: arg.range,
    };
    Entry {
        name,
        origin,
        category,
        summary,
        inputs: args.iter().map(input).collect(),
        repeat: repeat.iter().map(input).collect(),
        min_repeat,
        output: output.into(),
        rules: op.info.rules(),
        example: format!("result={name}({})", op.example),
    }
}

static INDEX: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    let native = builtin::OPS.iter().map(|op| entry(Origin::Builtin, op));
    let extensions = catalog::OPS.iter().map(|op| entry(Origin::Catalog, op));
    let mut entries: Vec<_> = native.chain(extensions).collect();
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
                    range: None,
                })
                .collect(),
            repeat: vec![],
            min_repeat: 0,
            output,
            rules: "",
            example: if def.outputs().len() == 1 {
                format!("result=@{}()", def.name)
            } else {
                format!("layout=@{}(); result=layout.{}", def.name, def.outputs()[0])
            },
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
