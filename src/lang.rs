use crate::catalog::{ArgInfo, ArgKind, NodeInfo};
use crate::{BinaryOp, Error, Node, Noise, UnaryOp};

use crate::composite::{Definition, Params};
use std::collections::{HashMap, HashSet};

pub(crate) type Binding = (String, Vec<(String, Node)>);
pub(crate) type Batch = Vec<Binding>;

pub(crate) fn parse(
    statement: &str,
    line: usize,
    scope: &str,
    params: &Params,
    definition: &Definition,
    budget: &mut usize,
) -> Result<Binding, Error> {
    let mut p = Parser {
        rest: statement,
        owner: String::new(),
        scope,
        params,
        definition,
        budget,
        nodes: vec![],
    };
    p.assignment().map_err(|message| Error::Syntax {
        line,
        message: format!(
            "{message} near `{}`",
            p.rest.chars().take(20).collect::<String>()
        ),
    })
}

type Parsed<T> = Result<T, String>;
struct Parser<'a> {
    rest: &'a str,
    owner: String,
    scope: &'a str,
    params: &'a Params,
    definition: &'a Definition,
    budget: &'a mut usize,
    nodes: Vec<(String, Node)>,
}
impl<'a> Parser<'a> {
    fn eat(&mut self, s: &str) -> bool {
        self.rest = self.rest.trim_start();
        if let Some(tail) = self.rest.strip_prefix(s) {
            self.rest = tail;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, s: &str) -> Parsed<()> {
        if self.eat(s) {
            Ok(())
        } else {
            Err(format!("expected {s}"))
        }
    }
    fn take(&mut self, p: impl Fn(char) -> bool) -> &'a str {
        self.rest = self.rest.trim_start();
        let end = self.rest.find(|c| !p(c)).unwrap_or(self.rest.len());
        let (word, tail) = self.rest.split_at(end);
        self.rest = tail;
        word
    }
    fn name(&mut self) -> Parsed<&'a str> {
        let word = self.take(|c| c.is_ascii_alphanumeric() || c == '_');
        if word.is_empty() || word.as_bytes()[0].is_ascii_digit() {
            Err("expected name".into())
        } else {
            Ok(word)
        }
    }
    fn parameter(&mut self) -> Parsed<&'a str> {
        let key = self.name()?;
        self.params
            .get(key)
            .map(String::as_str)
            .ok_or_else(|| format!("unknown parameter ${key}"))
    }
    fn integer<T: std::str::FromStr>(&mut self) -> Parsed<T> {
        (if self.eat("$") {
            self.parameter()?
        } else {
            self.take(|c| c.is_ascii_digit())
        })
        .parse()
        .map_err(|_| "expected unsigned integer".into())
    }
    fn number(&mut self) -> Parsed<f32> {
        self.rest = self.rest.trim_start();
        if self.eat("$") {
            return self
                .parameter()?
                .parse()
                .map_err(|_| "expected numeric parameter".into());
        }
        let start = self.rest;
        let mut end = 0;
        for (i, c) in start.char_indices() {
            if !(c.is_ascii_digit()
                || matches!(c, '.' | 'e' | 'E')
                || (matches!(c, '-' | '+') && (i == 0 || start[..i].ends_with(['e', 'E']))))
            {
                break;
            }
            end = i + 1;
        }
        let n = start[..end].parse::<f32>().map_err(|_| "expected number")?;
        if !n.is_finite() {
            return Err("nonfinite number".into());
        }
        self.rest = &start[end..];
        Ok(n)
    }
    fn emit(&mut self, node: Node) -> String {
        let key = format!("{}#{}", self.owner, self.nodes.len());
        self.nodes.push((key.clone(), node));
        key
    }
    fn assignment(&mut self) -> Parsed<Binding> {
        let name = self.name()?;
        self.owner = format!("{}{name}", self.scope);
        self.expect("=")?;
        let root = self.expr(0, 0)?;
        if !self.rest.trim().is_empty() {
            return Err("unexpected token".into());
        }
        // A terminal instance already emitted its public ports and optional value.
        if root == self.owner && !self.nodes.is_empty() {
            return Ok((root, std::mem::take(&mut self.nodes)));
        }
        if let Some((name, _)) = self.nodes.last_mut().filter(|(key, _)| key == &root) {
            *name = self.owner.clone()
        } else {
            self.nodes.push((self.owner.clone(), Node::Copy(root)))
        }
        Ok((self.owner.clone(), std::mem::take(&mut self.nodes)))
    }
    fn expr(&mut self, min: u8, depth: u8) -> Parsed<String> {
        if depth > 64 {
            return Err("nesting limit".into());
        }
        self.rest = self.rest.trim_start();
        let mut lhs = if self.eat("@") {
            self.instance(None, depth)?
        } else if self.eat("(") {
            let value = self.expr(0, depth + 1)?;
            self.expect(")")?;
            value
        } else if self
            .rest
            .starts_with(|c: char| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | '$'))
        {
            let n = self.number()?;
            self.emit(Node::Constant(n))
        } else {
            let name = self.name()?;
            if self.eat("(") {
                self.call(name, None, depth + 1)?
            } else {
                let mut key = format!("{}{name}", self.scope);
                if self.eat(".") {
                    key.push('.');
                    key.push_str(self.name()?);
                }
                key
            }
        };
        loop {
            let op = if min <= 3 && self.eat("*") {
                '*'
            } else if min <= 2 && self.eat("+") {
                '+'
            } else if min <= 2 && self.eat("-") {
                '-'
            } else if min == 0 && self.eat("|") {
                self.eat(">");
                if self.eat("@") {
                    lhs = self.instance(Some(lhs), depth)?;
                    continue;
                }
                let name = self.name()?;
                self.expect("(")?;
                lhs = self.call(name, Some(lhs), depth + 1)?;
                continue;
            } else {
                break;
            };
            let rhs = self.expr(if op == '*' { 4 } else { 3 }, depth + 1)?;
            lhs = self.emit(match op {
                '*' => Node::Multiply(lhs, rhs),
                '+' => Node::Add(lhs, rhs),
                _ => Node::Subtract(lhs, rhs),
            });
        }
        Ok(lhs)
    }
    fn instance(&mut self, pipe: Option<String>, depth: u8) -> Parsed<String> {
        let name = self.name()?;
        if name == self.definition.name {
            return Err(format!("recursive graph {name}"));
        }
        let child = self
            .definition
            .imports
            .get(name)
            .map(AsRef::as_ref)
            .or_else(|| crate::bundled::resolve(name))
            .ok_or_else(|| format!("unknown graph {name}"))?;
        self.expect("(")?;
        let mut params = child.defaults.clone();
        let mut fields = HashMap::new();
        let mut seen = HashSet::new();
        if !self.eat(")") {
            loop {
                let key = self.name()?;
                if !seen.insert(key) {
                    return Err(format!("duplicate {name}.{key}"));
                }
                self.expect("=")?;
                if let Some(value) = params.get_mut(key) {
                    let literal = if self.eat("$") {
                        self.parameter()?
                    } else {
                        let start = self.rest;
                        self.number()?;
                        &start[..start.len() - self.rest.len()]
                    };
                    *value = literal.into();
                } else if child.inputs.iter().any(|(k, _)| k == key) {
                    fields.insert(key, self.expr(0, depth + 1)?);
                } else {
                    return Err(format!("unknown argument {name}.{key}"));
                }
                if self.eat(")") {
                    break;
                }
                self.expect(",")?;
            }
        }
        // Every field is required: exactly one socket must remain for the pipe.
        if let Some(source) = pipe {
            let mut open = child
                .inputs
                .iter()
                .filter(|(k, _)| !fields.contains_key(k.as_str()));
            let (key, _) = open
                .next()
                .ok_or_else(|| format!("no free input for pipe into {name}"))?;
            if open.next().is_some() {
                return Err(format!("ambiguous pipe into {name}: name all other inputs"));
            }
            fields.insert(key.as_str(), source);
        }
        let direct = depth == 0 && self.rest.trim().is_empty();
        let owner = if direct {
            self.owner.clone()
        } else {
            format!("{}#@{}", self.owner, self.nodes.len())
        };
        let inner = format!("{owner}#");
        for (key, kind) in &child.inputs {
            let source = fields
                .remove(key.as_str())
                .ok_or_else(|| format!("missing input {name}.{key}"))?;
            self.nodes
                .push((format!("{inner}{key}"), Node::Socket(source, *kind)));
        }
        let batch = child
            .expand(&inner, &params, self.budget)
            .map_err(|e| format!("{owner} @{name}: {e}"))?;
        self.nodes
            .extend(batch.into_iter().flat_map(|(_, nodes)| nodes));
        for port in child.outputs() {
            self.nodes.push((
                format!("{owner}.{port}"),
                Node::Copy(format!("{inner}{port}")),
            ));
        }
        if !direct && self.eat(".") {
            return Ok(format!("{owner}.{}", self.name()?));
        }
        if let [port] = child.outputs() {
            self.nodes
                .push((owner.clone(), Node::Copy(format!("{owner}.{port}"))));
        } else if !direct {
            return Err(format!("ambiguous {name}: specify .port"));
        }
        Ok(owner)
    }
    // Optional labels are checked in signature order. A bare name is still a reference.
    fn label(&mut self, expected: &str) -> Parsed<()> {
        let saved = self.rest;
        if let Ok(name) = self.name()
            && self.eat("=")
        {
            if name != expected {
                return Err(format!("expected {expected}="));
            }
        } else {
            self.rest = saved
        }
        Ok(())
    }
    fn scalar(&mut self, label: &str) -> Parsed<f32> {
        self.label(label)?;
        self.number()
    }
    fn next_scalar(&mut self, label: &str) -> Parsed<f32> {
        self.expect(",")?;
        self.scalar(label)
    }
    fn next_field(&mut self, label: &str, depth: u8) -> Parsed<String> {
        self.expect(",")?;
        self.label(label)?;
        self.expr(0, depth)
    }
    fn catalog_call(&mut self, spec: &NodeInfo, pipe: Option<String>, depth: u8) -> Parsed<Node> {
        let mut args = Vec::new();
        let mut index = 0usize;
        for arg in spec.args {
            if index == 0
                && let Some(key) = pipe.as_ref()
            {
                if arg.kind != ArgKind::Field {
                    return Err(format!("{} takes no piped input", spec.name));
                }
                args.push(ParsedArg::Field(key.clone()));
                index += 1;
                continue;
            }
            if index > 0 && arg.default.is_some() && self.rest.trim_start().starts_with(')') {
                args.push(default_value(arg)?);
                index += 1;
                continue;
            }
            if index > 0 && !(index == 1 && pipe.is_some()) {
                self.expect(",")?;
            }
            self.label(arg.name)?;
            args.push(self.parsed_arg(arg.kind, depth)?);
            index += 1;
        }
        let mut repeat = Vec::new();
        if !spec.repeat.is_empty() {
            loop {
                let mut group = Vec::new();
                for arg in spec.repeat {
                    if !(index == 1 && pipe.is_some()) {
                        self.expect(",")?;
                    }
                    self.label(arg.name)?;
                    group.push(self.parsed_arg(arg.kind, depth)?);
                    index += 1;
                }
                repeat.push(group);
                if repeat.len() > 64 {
                    return Err("too many repeated arguments".into());
                }
                if self.rest.trim_start().starts_with(')') {
                    break;
                }
            }
            if repeat.len() < spec.min_repeat as usize {
                return Err(format!(
                    "{} needs at least {} repeated groups",
                    spec.name, spec.min_repeat
                ));
            }
        }
        build_catalog_node(spec, &args, &repeat)
    }
    fn parsed_arg(&mut self, kind: ArgKind, depth: u8) -> Parsed<ParsedArg> {
        Ok(match kind {
            ArgKind::Field => ParsedArg::Field(self.expr(0, depth)?),
            ArgKind::Number => ParsedArg::Number(self.number()?),
            ArgKind::Integer => ParsedArg::Integer(self.integer()?),
        })
    }
    fn call(&mut self, name: &str, pipe: Option<String>, depth: u8) -> Parsed<String> {
        if let Some(spec) = crate::catalog::spec(name) {
            let node = self.catalog_call(spec, pipe, depth)?;
            self.expect(")")?;
            return Ok(self.emit(node));
        }
        use crate::builtin::Builtin as B;
        let op = B::parse(name).ok_or_else(|| format!("invalid operation {name}"))?;
        let node = match op {
            B::scatter_layout if pipe.is_none() => {
                self.label("seed")?;
                let seed = self.integer()?;
                self.expect(",")?;
                self.label("count")?;
                Node::ScatterLayout {
                    seed,
                    count: self.integer()?,
                    min: self.next_scalar("min")?,
                    max: self.next_scalar("max")?,
                    degrees: self.next_scalar("degrees")?,
                    density: if self.eat(",") {
                        self.label("density")?;
                        Some(self.expr(0, depth)?)
                    } else {
                        None
                    },
                }
            }
            B::splatter => {
                let layout = if let Some(key) = pipe {
                    key
                } else {
                    self.label("layout")?;
                    let key = self.expr(0, depth)?;
                    self.expect(",")?;
                    key
                };
                self.label("background")?;
                let background = self.expr(0, depth)?;
                let mut patterns = Vec::new();
                loop {
                    let pattern = self.next_field("pattern", depth)?;
                    let mask = if self.eat(",") {
                        self.label("mask")?;
                        Some(self.expr(0, depth)?)
                    } else if patterns.is_empty() {
                        None
                    } else {
                        return Err("expected mask for each variant".into());
                    };
                    patterns.push((pattern, mask));
                    if !self.rest.trim_start().starts_with(',') {
                        break;
                    }
                }
                Node::Splatter {
                    layout,
                    background,
                    patterns,
                }
            }
            B::circle | B::rounded_box if pipe.is_none() => {
                let center = [self.scalar("x")?, self.next_scalar("y")?];
                if name == "circle" {
                    Node::Circle {
                        center,
                        radius: self.next_scalar("radius")?,
                    }
                } else {
                    Node::RoundedBox {
                        center,
                        size: [self.next_scalar("width")?, self.next_scalar("height")?],
                        radius: self.next_scalar("radius")?,
                    }
                }
            }
            B::fbm | B::cells if pipe.is_none() => {
                self.label("seed")?;
                let seed = self.integer()?;
                self.expect(",")?;
                self.label("x")?;
                let x = self.integer()?;
                self.expect(",")?;
                self.label("y")?;
                let y = self.integer()?;
                self.expect(",")?;
                if name == "cells" {
                    Node::Cells {
                        seed,
                        periods: [x, y],
                        jitter: self.scalar("jitter")?,
                    }
                } else {
                    self.label("octaves")?;
                    Node::Fbm {
                        seed,
                        periods: [x, y],
                        octaves: self.integer()?,
                    }
                }
            }
            B::edge_detect | B::flood_fill => {
                let input = if let Some(key) = pipe {
                    key
                } else {
                    self.label("input")?;
                    self.expr(0, depth)?
                };
                if name == "edge_detect" {
                    Node::EdgeDetect { input }
                } else {
                    Node::FloodFill { input }
                }
            }
            B::rgb if pipe.is_none() => Node::Rgb([
                self.scalar("r")?,
                self.next_scalar("g")?,
                self.next_scalar("b")?,
            ]),
            B::normal
            | B::ao
            | B::curvature
            | B::gradient_map
            | B::distance
            | B::bevel
            | B::histogram_scan
            | B::slope_warp
            | B::slope_blur
            | B::region_random
            | B::levels
            | B::blur
            | B::blend
            | B::warp
            | B::directional_warp => {
                let piped = pipe.is_some();
                let input = if let Some(key) = pipe {
                    key
                } else {
                    self.label(if name == "blend" { "a" } else { "input" })?;
                    self.expr(0, depth)?
                };
                if !piped {
                    self.expect(",")?;
                }
                match name {
                    "normal" => Node::Normal {
                        input,
                        scale: self.scalar("scale")?,
                    },
                    "ao" => Node::Ao {
                        input,
                        scale: self.scalar("scale")?,
                    },
                    "curvature" => Node::Curvature {
                        input,
                        scale: self.scalar("scale")?,
                    },
                    "gradient_map" => {
                        self.label("low")?;
                        Node::GradientMap {
                            input,
                            low: self.expr(0, depth)?,
                            high: self.next_field("high", depth)?,
                        }
                    }
                    "distance" => Node::Distance {
                        input,
                        cap: self.scalar("cap")?,
                    },
                    "bevel" => Node::Bevel {
                        input,
                        radius: self.scalar("radius")?,
                    },
                    "histogram_scan" => Node::HistogramScan {
                        input,
                        position: self.scalar("position")?,
                        width: self.next_scalar("width")?,
                    },
                    "region_random" => {
                        self.label("seed")?;
                        Node::RegionRandom {
                            input,
                            seed: self.integer()?,
                        }
                    }
                    "slope_warp" => {
                        self.label("guide")?;
                        Node::SlopeWarp {
                            input,
                            guide: self.expr(0, depth)?,
                            amount: self.next_scalar("amount")?,
                        }
                    }
                    "slope_blur" => {
                        self.label("guide")?;
                        let guide = self.expr(0, depth)?;
                        let radius = self.next_scalar("radius")?;
                        self.expect(",")?;
                        self.label("samples")?;
                        let samples = self.integer()?;
                        let mode = if self.eat(",") {
                            self.label("mode")?;
                            match self.name()? {
                                "blur" => None,
                                "min" => Some(crate::Extremum::Min),
                                "max" => Some(crate::Extremum::Max),
                                _ => return Err("expected slope mode blur, min or max".into()),
                            }
                        } else {
                            None
                        };
                        match mode {
                            None => Node::SlopeBlur {
                                input,
                                guide,
                                radius,
                                samples,
                            },
                            Some(mode) => Node::SlopeExtrema {
                                input,
                                guide,
                                radius,
                                samples,
                                mode,
                            },
                        }
                    }
                    "levels" => Node::Levels {
                        input,
                        black: self.scalar("black")?,
                        white: self.next_scalar("white")?,
                        gamma: self.next_scalar("gamma")?,
                    },
                    "blur" => Node::Blur {
                        input,
                        sigma: self.scalar("sigma")?,
                    },
                    "blend" => {
                        self.label("b")?;
                        Node::Blend {
                            a: input,
                            b: self.expr(0, depth)?,
                            mask: self.next_field("mask", depth)?,
                        }
                    }
                    "warp" => {
                        self.label("x")?;
                        Node::Warp {
                            input,
                            x: self.expr(0, depth)?,
                            y: self.next_field("y", depth)?,
                            amount: self.next_scalar("amount")?,
                        }
                    }
                    _ => {
                        self.label("map")?;
                        Node::DirectionalWarp {
                            input,
                            map: self.expr(0, depth)?,
                            amount: self.next_scalar("amount")?,
                            degrees: self.next_scalar("degrees")?,
                        }
                    }
                }
            }
            B::gradient if pipe.is_none() => Node::Gradient,
            B::noise if pipe.is_none() => {
                self.label("seed")?;
                let seed = self.integer()?;
                self.expect(",")?;
                self.label("x")?;
                let x = self.integer()?;
                let y = if self.eat(",") {
                    self.label("y")?;
                    self.integer()?
                } else {
                    x
                };
                Node::Noise(Noise::new(seed, [x, y]).map_err(|e| e.to_string())?)
            }
            B::invert | B::clamp | B::add | B::subtract | B::multiply => {
                let a = if let Some(key) = pipe {
                    key
                } else {
                    self.label(if matches!(name, "invert" | "clamp") {
                        "input"
                    } else {
                        "a"
                    })?;
                    let key = self.expr(0, depth)?;
                    if name != "invert" {
                        self.expect(",")?
                    }
                    key
                };
                if !matches!(name, "invert" | "clamp") {
                    self.label("b")?;
                }
                match name {
                    "invert" => Node::Invert(a),
                    "clamp" => {
                        self.label("min")?;
                        let min = self.number()?;
                        self.expect(",")?;
                        self.label("max")?;
                        Node::Clamp {
                            input: a,
                            min,
                            max: self.number()?,
                        }
                    }
                    "add" => Node::Add(a, self.expr(0, depth)?),
                    "subtract" => Node::Subtract(a, self.expr(0, depth)?),
                    _ => Node::Multiply(a, self.expr(0, depth)?),
                }
            }
            _ => return Err(format!("invalid operation {name}")),
        };
        self.expect(")")?;
        Ok(self.emit(node))
    }
}

#[derive(Debug)]
enum ParsedArg {
    Field(String),
    Number(f32),
    Integer(u64),
}

fn default_value(arg: &ArgInfo) -> Parsed<ParsedArg> {
    let text = arg.default.ok_or("missing default value")?;
    match arg.kind {
        ArgKind::Number => text
            .parse::<f32>()
            .map(ParsedArg::Number)
            .map_err(|_| "invalid numeric default".into()),
        ArgKind::Integer => text
            .parse::<u64>()
            .map(ParsedArg::Integer)
            .map_err(|_| "invalid integer default".into()),
        ArgKind::Field => Err("field arguments cannot have defaults".into()),
    }
}

fn field_arg(args: &[ParsedArg], i: usize) -> Parsed<String> {
    match args.get(i) {
        Some(ParsedArg::Field(value)) => Ok(value.clone()),
        _ => Err(format!("expected field argument {}", i + 1)),
    }
}
fn number_arg(args: &[ParsedArg], i: usize) -> Parsed<f32> {
    match args.get(i) {
        Some(ParsedArg::Number(value)) => Ok(*value),
        _ => Err(format!("expected numeric argument {}", i + 1)),
    }
}
fn integer_arg(args: &[ParsedArg], i: usize) -> Parsed<u64> {
    match args.get(i) {
        Some(ParsedArg::Integer(value)) => Ok(*value),
        _ => Err(format!("expected integer argument {}", i + 1)),
    }
}
fn u32_arg(args: &[ParsedArg], i: usize) -> Parsed<u32> {
    u32::try_from(integer_arg(args, i)?).map_err(|_| format!("argument {} out of range", i + 1))
}
fn u8_arg(args: &[ParsedArg], i: usize) -> Parsed<u8> {
    u8::try_from(integer_arg(args, i)?).map_err(|_| format!("argument {} out of range", i + 1))
}

fn build_catalog_node(
    spec: &NodeInfo,
    args: &[ParsedArg],
    repeat: &[Vec<ParsedArg>],
) -> Parsed<Node> {
    let field = |i| field_arg(args, i);
    let number = |i| number_arg(args, i);
    let node = match spec.name {
        "divide" => Node::Binary {
            op: BinaryOp::Divide,
            a: field(0)?,
            b: field(1)?,
        },
        "power" => Node::Binary {
            op: BinaryOp::Power,
            a: field(0)?,
            b: field(1)?,
        },
        "min" => Node::Binary {
            op: BinaryOp::Min,
            a: field(0)?,
            b: field(1)?,
        },
        "max" => Node::Binary {
            op: BinaryOp::Max,
            a: field(0)?,
            b: field(1)?,
        },
        "modulo" => Node::Binary {
            op: BinaryOp::Modulo,
            a: field(0)?,
            b: field(1)?,
        },
        "abs" => Node::Unary {
            op: UnaryOp::Abs,
            input: field(0)?,
        },
        "sqrt" => Node::Unary {
            op: UnaryOp::Sqrt,
            input: field(0)?,
        },
        "fract" => Node::Unary {
            op: UnaryOp::Fract,
            input: field(0)?,
        },
        "floor" => Node::Unary {
            op: UnaryOp::Floor,
            input: field(0)?,
        },
        "ceil" => Node::Unary {
            op: UnaryOp::Ceil,
            input: field(0)?,
        },
        "round" => Node::Unary {
            op: UnaryOp::Round,
            input: field(0)?,
        },
        "smoothstep" => Node::Smoothstep {
            input: field(0)?,
            low: number(1)?,
            high: number(2)?,
        },
        "remap" => Node::Remap {
            input: field(0)?,
            from_min: number(1)?,
            from_max: number(2)?,
            to_min: number(3)?,
            to_max: number(4)?,
        },
        "quantize" => Node::Quantize {
            input: field(0)?,
            steps: u32_arg(args, 1)?,
        },
        "auto_levels" => Node::AutoLevels { input: field(0)? },
        "histogram_range" => Node::HistogramRange {
            input: field(0)?,
            low: number(1)?,
            high: number(2)?,
        },
        "histogram_select" => Node::HistogramSelect {
            input: field(0)?,
            position: number(1)?,
            width: number(2)?,
        },
        "curve" => Node::Curve {
            input: field(0)?,
            points: [number(1)?, number(2)?, number(3)?, number(4)?],
        },
        "gradient_stops" => {
            let mut stops = Vec::with_capacity(repeat.len());
            for pair in repeat {
                stops.push((number_arg(pair, 0)?, field_arg(pair, 1)?));
            }
            Node::GradientStops {
                input: field(0)?,
                stops,
            }
        }
        "path" => Node::Path {
            closed: u8_arg(args, 0)?,
            smooth: u8_arg(args, 1)?,
            points: repeat
                .iter()
                .map(|pair| Ok([number_arg(pair, 0)?, number_arg(pair, 1)?]))
                .collect::<Parsed<_>>()?,
        },
        "stroke" => Node::Stroke {
            path: field(0)?,
            width: number(1)?,
        },
        "curve_layout" => Node::CurveLayout {
            path: field(0)?,
            seed: integer_arg(args, 1)?,
            count: u32_arg(args, 2)?,
            min: number(3)?,
            max: number(4)?,
            align: u8_arg(args, 5)?,
        },
        "grayscale" => Node::Grayscale { input: field(0)? },
        "transform2d" => Node::Transform2D {
            input: field(0)?,
            tx: number(1)?,
            ty: number(2)?,
            degrees: number(3)?,
            sx: number(4)?,
            sy: number(5)?,
            resample: u8_arg(args, 6)?,
        },
        "translate" => Node::Translate {
            input: field(0)?,
            x: number(1)?,
            y: number(2)?,
            resample: u8_arg(args, 3)?,
        },
        "rotate" => Node::Rotate {
            input: field(0)?,
            degrees: number(1)?,
            center: [number(2)?, number(3)?],
            resample: u8_arg(args, 4)?,
        },
        "scale" => Node::Scale {
            input: field(0)?,
            factor: [number(1)?, number(2)?],
            center: [number(3)?, number(4)?],
            resample: u8_arg(args, 5)?,
        },
        "mirror" => Node::Mirror {
            input: field(0)?,
            axis: u8_arg(args, 1)?,
            resample: u8_arg(args, 2)?,
        },
        "symmetry" => Node::Symmetry {
            input: field(0)?,
            repeats: [u32_arg(args, 1)?, u32_arg(args, 2)?],
            resample: u8_arg(args, 3)?,
        },
        "skew" => Node::Skew {
            input: field(0)?,
            amount: number(1)?,
            axis: u8_arg(args, 2)?,
            resample: u8_arg(args, 3)?,
        },
        "polar" => Node::Polar {
            input: field(0)?,
            center: [number(1)?, number(2)?],
            resample: u8_arg(args, 3)?,
        },
        "cartesian" => Node::Cartesian {
            input: field(0)?,
            center: [number(1)?, number(2)?],
            resample: u8_arg(args, 3)?,
        },
        "tile" => Node::Tile {
            input: field(0)?,
            repeats: [u32_arg(args, 1)?, u32_arg(args, 2)?],
            offset: [number(3)?, number(4)?],
            resample: u8_arg(args, 5)?,
        },
        "crop" => Node::Crop {
            input: field(0)?,
            origin: [number(1)?, number(2)?],
            size: [number(3)?, number(4)?],
            resample: u8_arg(args, 5)?,
        },
        "blend_mode" => Node::BlendMode {
            a: field(0)?,
            b: field(1)?,
            mask: field(2)?,
            mode: u8_arg(args, 3)?,
        },
        _ => return Err(format!("unimplemented catalog operation {}", spec.name)),
    };
    Ok(node)
}
