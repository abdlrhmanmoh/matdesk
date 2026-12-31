//! Process-wide searchable DSL index. No filesystem access or texture evaluation.
use crate::{
    ArgInfo, Kind, NodeInfo, NumberRange, ParameterKind, Session, builtin, bundled::GENERATORS,
    catalog, catalog::Op, json, parameter,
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
    /// What a graph parameter does; native arguments are covered by the summary.
    pub description: &'static str,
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
    /// Settings given by name only.
    pub options: Vec<Input>,
    /// Result type or named graph ports.
    pub output: String,
    /// Cross-argument or count constraints that are not single-argument ranges.
    pub rules: &'static str,
    /// Standalone DSL assigning the result to `result`.
    pub example: String,
}

impl Entry {
    pub fn signature(&self, typed: bool) -> String {
        let argument = |a: &Input| {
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
        };
        let fixed = self.inputs.iter().chain(&self.repeat);
        let mut args = fixed.map(argument).collect::<Vec<_>>();
        if !self.repeat.is_empty() {
            args.push("...".into());
        }
        args.extend(self.options.iter().map(argument));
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
    /// Every constrained number with its accepted range. Codes behind names are left out.
    pub fn ranges(&self) -> impl Iterator<Item = (&'static str, NumberRange)> + '_ {
        self.inputs
            .iter()
            .chain(&self.repeat)
            .chain(&self.options)
            .filter(|input| input.kind.starts_with("number") || input.kind.starts_with("integer"))
            .filter_map(|input| Some((input.name, input.range?)))
    }
    /// Whether the call takes `bits=8|16|32`, the depth of its result. Everything does that
    /// returns one gray, color or normal field.
    pub fn takes_bits(&self) -> bool {
        let kind = self.output.rsplit(':').next().unwrap_or_default();
        !self.output.contains(", ")
            && kind
                .split('|')
                .all(|k| ["gray", "color", "normal"].contains(&k))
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
        for input in self.inputs.iter().filter(|i| !i.description.is_empty()) {
            writeln!(out, "  {}: {}", input.name, input.description).expect("string write");
        }
        if self.takes_bits() {
            out.push_str("Also takes bits=8, 16 or 32, the depth of the result; 32 by default.\n");
        }
        writeln!(out, "{}", self.example).expect("string write");
        out
    }
    /// The same facts as one JSON object with a fixed field order. `repeat` lists the
    /// arguments of a trailing group and `options` those given by name only; defaults are DSL text.
    pub fn to_json(&self) -> String {
        let mut out = String::from("{\"name\":");
        json::string(&mut out, self.name);
        for (key, value) in [
            (
                "origin",
                match self.origin {
                    Origin::Builtin => "builtin",
                    Origin::Catalog => "catalog",
                    Origin::Graph => "graph",
                },
            ),
            ("category", self.category),
            ("summary", self.summary),
            ("output", &self.output),
        ] {
            out.push_str(&format!(",\"{key}\":"));
            json::string(&mut out, value);
        }
        for (key, inputs) in [
            ("parameters", &self.inputs),
            ("repeat", &self.repeat),
            ("options", &self.options),
        ] {
            out.push_str(&format!(",\"{key}\":"));
            json::array(&mut out, inputs, |out, i| {
                parameter::write_json(out, i.name, Some(i.kind), i.range, i.default, i.description);
            });
        }
        out.push_str(&format!(
            ",\"min_repeat\":{},\"takes_bits\":{}",
            self.min_repeat,
            self.takes_bits()
        ));
        for (key, value) in [("rules", self.rules), ("example", &self.example)] {
            out.push_str(&format!(",\"{key}\":"));
            json::string(&mut out, value);
        }
        out.push('}');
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
        options,
    } = op.info;
    let input = |arg: &ArgInfo| Input {
        name: arg.name,
        default: arg.default,
        kind: arg.accepts,
        range: arg.range,
        description: "",
    };
    Entry {
        name,
        origin,
        category,
        summary,
        inputs: args.iter().map(input).collect(),
        repeat: repeat.iter().map(input).collect(),
        min_repeat,
        options: options.iter().map(input).collect(),
        output: output.into(),
        rules: op.info.rules(),
        example: format!("result={name}({})", op.example),
    }
}

/// Kind of a bundled graph's field input, and something to show it with.
fn socket(kind: Kind) -> (&'static str, &'static str) {
    match kind {
        Kind::Gray => ("gray", "noise(7,4)"),
        Kind::Color => ("color", "rgb(.6,.3,.1)"),
        Kind::Model => ("model", "model(block)"),
        Kind::Path => ("path", "path(0,1,0,.5,.3,.3,.7,.7,1,.5)"),
        _ => panic!("bundled graphs take gray, color and path inputs only"),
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
                .required()
                .map(|(name, kind)| Input {
                    name,
                    default: None,
                    kind: socket(*kind).0,
                    range: None,
                    description: "",
                })
                .chain(def.parameters.iter().map(|p| Input {
                    name: &p.name,
                    default: Some(&p.default),
                    kind: match p.kind {
                        Some(ParameterKind::Integer) => "integer",
                        Some(ParameterKind::Color) => "color",
                        Some(ParameterKind::Gray) => "gray",
                        Some(ParameterKind::Text) => "text",
                        _ => "number",
                    },
                    range: p.range,
                    description: &p.description,
                }))
                .collect(),
            repeat: vec![],
            min_repeat: 0,
            options: vec![],
            output,
            rules: "",
            example: {
                let args: Vec<_> = def
                    .required()
                    .map(|(name, kind)| format!("{name}={}", socket(*kind).1))
                    .collect();
                let call = format!("@{}({})", def.name, args.join(","));
                if def.outputs().len() == 1 {
                    format!("result={call}")
                } else {
                    format!("layout={call}; result=layout.{}", def.outputs()[0])
                }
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
