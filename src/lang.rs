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
        // Even during reordered lowering, rest is a subslice of this statement.
        line: line
            + statement[..p.rest.as_ptr() as usize - statement.as_ptr() as usize]
                .matches('\n')
                .count(),
        message: format!(
            "{message} near `{}`",
            p.rest
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(20)
                .collect::<String>()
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
    // Calls contain no string literals. Only a delimiter at this level ends a value.
    fn argument(&mut self) -> Parsed<&'a str> {
        self.rest = self.rest.trim_start();
        let mut nesting = 0usize;
        let end = self
            .rest
            .find(|c| {
                match c {
                    ',' | ')' if nesting == 0 => return true,
                    '(' => nesting += 1,
                    ')' => nesting -= 1,
                    _ => {}
                }
                false
            })
            .ok_or("expected )")?;
        let (value, tail) = self.rest.split_at(end);
        if value.is_empty() {
            return Err("missing argument value".into());
        }

        self.rest = tail;
        Ok(value)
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
        let mut sources = HashMap::new();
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
                    sources.insert(key, self.argument()?);
                } else {
                    return Err(format!("unknown argument {name}.{key}"));
                }
                if self.eat(")") {
                    break;
                }
                self.expect(",")?;
            }
        }
        let tail = self.rest;
        let mut fields = HashMap::new();
        for (key, _) in &child.inputs {
            if let Some(source) = sources.remove(key.as_str()) {
                self.rest = source;
                fields.insert(key.as_str(), self.expr(0, depth + 1)?);
                if !self.rest.trim().is_empty() {
                    return Err(format!("unexpected token in {name}.{key}"));
                }
            }
        }
        self.rest = tail;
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
    // Bind source slices first. Lowering in signature order keeps anonymous node
    // names (and warm caches) independent of the order of named arguments.
    fn call(&mut self, name: &str, pipe: Option<String>, depth: u8) -> Parsed<String> {
        use crate::builtin::Builtin;
        let builtin = Builtin::parse(name);
        let catalog = crate::catalog::spec(name);
        let (fixed, repeat, minimum) = if let Some(spec) = catalog {
            (spec.args, spec.repeat, spec.min_repeat as usize)
        } else if let Some(op) = &builtin {
            let native = op.args();
            let split = if matches!(op, Builtin::splatter) {
                2
            } else {
                native.len()
            };
            (
                &native[..split],
                &native[split..],
                usize::from(split != native.len()),
            )
        } else {
            return Err(format!("invalid operation {name}"));
        };
        if pipe.is_some() && !fixed.first().is_some_and(|a| a.kind == ArgKind::Field) {
            return Err(format!("{name} takes no piped input"));
        }
        let first = usize::from(pipe.is_some());
        let (slots, groups) = self.bind(name, fixed, repeat, first)?;
        let tail = self.rest;
        if groups < minimum {
            return Err(format!("{name} needs at least {minimum} repeated groups"));
        }
        let mut args = Vec::new();
        let mut repeated = Vec::new();
        if let Some(key) = pipe {
            args.push(ParsedArg::Field(key));
        }
        for (i, slot) in slots.into_iter().enumerate().skip(first) {
            let arg = if i < fixed.len() {
                &fixed[i]
            } else {
                let j = (i - fixed.len()) % repeat.len();
                if j == 0 {
                    repeated.push(Vec::new());
                }
                &repeat[j]
            };
            // Fill skipped bevel controls in signature order; an absent map
            // stays implicit rather than allocating a constant field.
            let slot = if name == "bevel" && arg.kind != ArgKind::Field {
                slot.or(arg.default)
            } else {
                slot
            };
            let value = if let Some(source) = slot {
                self.rest = source;
                let value = match arg.kind {
                    ArgKind::Field => ParsedArg::Field(self.expr(0, depth)?),
                    ArgKind::Number => ParsedArg::Number(self.number()?),
                    ArgKind::Integer => ParsedArg::Integer(self.choice(name, arg.name)?),
                };
                if !self.rest.trim().is_empty() {
                    return Err(format!("unexpected token in {name}.{}", arg.name));
                }
                self.rest = tail;
                value
            } else if arg.default.is_none() || (i >= fixed.len() && groups > 1) {
                return Err(format!("missing argument {name}.{}", arg.name));
            } else if builtin.is_some() {
                // Native trailing defaults include derived y=x and absent masks.
                continue;
            } else {
                default_value(arg)?
            };
            if let Some(group) = repeated.last_mut() {
                group.push(value);
            } else {
                args.push(value);
            }
        }
        let node = match (catalog, builtin) {
            (Some(spec), _) => build_catalog_node(spec, &args, &repeated)?,
            (_, Some(op)) => build_builtin(op, &args, &repeated)?,
            _ => unreachable!(),
        };
        Ok(self.emit(node))
    }
    fn bind(
        &mut self,
        name: &str,
        fixed: &[ArgInfo],
        repeat: &[ArgInfo],
        first: usize,
    ) -> Parsed<(Vec<Option<&'a str>>, usize)> {
        // Repeat labels address the current pair until both slots are filled.
        let mut slots = vec![None; fixed.len()];
        let mut reordered = false;
        let mut groups = 0;
        if !self.eat(")") {
            // An in-order label leaves the positional cursor unambiguous.
            // After a jump, require labels for the remainder of the call.
            for cursor in first.. {
                let start = self.rest.trim_start();
                let label = if let Ok(key) = self.name()
                    && self.eat("=")
                {
                    Some(key)
                } else {
                    self.rest = start;
                    None
                };
                let index = if let Some(key) = label {
                    if let Some(i) = fixed.iter().position(|a| a.name == key) {
                        i
                    } else if let Some(i) = repeat.iter().position(|a| a.name == key) {
                        let base = if groups == 0
                            || slots[slots.len() - repeat.len()..]
                                .iter()
                                .all(Option::is_some)
                        {
                            slots.len()
                        } else {
                            slots.len() - repeat.len()
                        };
                        base + i
                    } else {
                        return Err(format!("unknown argument {name}.{key}"));
                    }
                } else {
                    if reordered {
                        return Err(format!("ambiguous positional argument in {name}"));
                    }
                    cursor
                };
                if index >= slots.len() {
                    if repeat.is_empty() {
                        return Err(format!("too many arguments for {name}"));
                    }
                    groups += 1;
                    if groups > 64 {
                        return Err("too many repeated arguments".into());
                    }
                    slots.resize(slots.len() + repeat.len(), None);
                }
                if index < first || slots[index].is_some() {
                    return Err(format!("duplicate {name}.{}", label.unwrap_or("argument")));
                }
                reordered |= index != cursor;
                slots[index] = Some(self.argument()?);
                if self.eat(")") {
                    break;
                }
                self.expect(",")?;
            }
        }

        Ok((slots, groups))
    }
    fn choice(&mut self, name: &str, arg: &str) -> Parsed<u64> {
        let options: &[&str] = match (name, arg) {
            ("bevel", "side") => &["inward", "outward"],
            ("bevel", "profile") => &["linear", "round", "smooth", "concave", "convex"],
            ("slope_blur", "mode") => &["blur", "min", "max"],
            ("blend_mode", "mode") => &[
                "normal",
                "multiply",
                "screen",
                "overlay",
                "darken",
                "lighten",
                "add",
                "subtract",
                "difference",
                "exclusion",
                "soft_light",
                "hard_light",
            ],
            (_, "resample") => &["bilinear", "nearest", "bicubic"],
            _ => return self.integer(),
        };
        if !matches!(name, "slope_blur" | "bevel")
            && self
                .rest
                .starts_with(|c: char| c.is_ascii_digit() || c == '$')
        {
            return self.integer();
        }
        let key = self.name()?;
        options
            .iter()
            .position(|&v| v == key)
            .map(|i| i as u64)
            .ok_or_else(|| format!("unknown {name}.{arg} {key}"))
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

fn build_builtin(
    op: crate::builtin::Builtin,
    args: &[ParsedArg],
    repeat: &[Vec<ParsedArg>],
) -> Parsed<Node> {
    use crate::builtin::Builtin as B;
    let field = |i| field_arg(args, i);
    let number = |i| number_arg(args, i);
    let seed = || integer_arg(args, 0);
    let periods = || -> Parsed<_> {
        let x = u32_arg(args, 1)?;
        Ok([
            x,
            if args.len() == 2 {
                x
            } else {
                u32_arg(args, 2)?
            },
        ])
    };
    Ok(match op {
        B::gradient => Node::Gradient,
        B::noise => Node::Noise(Noise::new(seed()?, periods()?).map_err(|e| e.to_string())?),
        B::fbm => Node::Fbm {
            seed: seed()?,
            periods: periods()?,
            octaves: u8_arg(args, 3)?,
        },
        B::cells => Node::Cells {
            seed: seed()?,
            periods: periods()?,
            jitter: number(3)?,
        },
        B::circle => Node::Circle {
            center: [number(0)?, number(1)?],
            radius: number(2)?,
        },
        B::rounded_box => Node::RoundedBox {
            center: [number(0)?, number(1)?],
            size: [number(2)?, number(3)?],
            radius: number(4)?,
        },
        B::add => Node::Add(field(0)?, field(1)?),
        B::multiply => Node::Multiply(field(0)?, field(1)?),
        B::subtract => Node::Subtract(field(0)?, field(1)?),
        B::invert => Node::Invert(field(0)?),
        B::clamp => Node::Clamp {
            input: field(0)?,
            min: number(1)?,
            max: number(2)?,
        },
        B::levels => Node::Levels {
            input: field(0)?,
            black: number(1)?,
            white: number(2)?,
            gamma: number(3)?,
        },
        B::histogram_scan => Node::HistogramScan {
            input: field(0)?,
            position: number(1)?,
            width: number(2)?,
        },
        B::edge_detect => Node::EdgeDetect { input: field(0)? },
        B::blur => Node::Blur {
            input: field(0)?,
            sigma: number(1)?,
        },
        B::slope_blur => {
            let input = field(0)?;
            let guide = field(1)?;
            let radius = number(2)?;
            let samples = u8_arg(args, 3)?;
            match args.get(4) {
                None | Some(ParsedArg::Integer(0)) => Node::SlopeBlur {
                    input,
                    guide,
                    radius,
                    samples,
                },
                _ => Node::SlopeExtrema {
                    input,
                    guide,
                    radius,
                    samples,
                    mode: if integer_arg(args, 4)? == 1 {
                        crate::Extremum::Min
                    } else {
                        crate::Extremum::Max
                    },
                },
            }
        }
        B::slope_warp => Node::SlopeWarp {
            input: field(0)?,
            guide: field(1)?,
            amount: number(2)?,
        },
        B::nearest_source => Node::NearestSource {
            mask: field(0)?,
            source: field(1)?,
        },
        B::distance => Node::Distance {
            input: field(0)?,
            cap: number(1)?,
        },
        B::bevel => {
            use crate::{BevelProfile::*, BevelSide::*};
            let input = field(0)?;
            let radius = number(1)?;
            let side = [Inward, Outward][integer_arg(args, 2)? as usize];
            let profile = [Linear, Round, Smooth, Concave, Convex][integer_arg(args, 3)? as usize];
            let smoothing = number(4)?;
            let width_map = args.get(5).map(|_| field(5)).transpose()?;
            if side == Inward && profile == Smooth && smoothing == 0. && width_map.is_none() {
                Node::Bevel { input, radius }
            } else {
                Node::AdvancedBevel {
                    input,
                    radius,
                    side,
                    profile,
                    smoothing,
                    width_map,
                }
            }
        }
        B::flood_fill => Node::FloodFill { input: field(0)? },
        B::region_random => Node::RegionRandom {
            input: field(0)?,
            seed: integer_arg(args, 1)?,
        },
        B::warp => Node::Warp {
            input: field(0)?,
            x: field(1)?,
            y: field(2)?,
            amount: number(3)?,
        },
        B::directional_warp => Node::DirectionalWarp {
            input: field(0)?,
            map: field(1)?,
            amount: number(2)?,
            degrees: number(3)?,
        },
        B::rgb => Node::Rgb([number(0)?, number(1)?, number(2)?]),
        B::gradient_map => Node::GradientMap {
            input: field(0)?,
            low: field(1)?,
            high: field(2)?,
        },
        B::blend => Node::Blend {
            a: field(0)?,
            b: field(1)?,
            mask: field(2)?,
        },
        B::normal => Node::Normal {
            input: field(0)?,
            scale: number(1)?,
        },
        B::ao => Node::Ao {
            input: field(0)?,
            scale: number(1)?,
        },
        B::curvature => Node::Curvature {
            input: field(0)?,
            scale: number(1)?,
        },
        B::scatter_layout => Node::ScatterLayout {
            seed: seed()?,
            count: u32_arg(args, 1)?,
            min: number(2)?,
            max: number(3)?,
            degrees: number(4)?,
            density: args.get(5).map(|_| field(5)).transpose()?,
        },
        B::splatter => Node::Splatter {
            layout: field(0)?,
            background: field(1)?,
            patterns: repeat
                .iter()
                .map(|pair| {
                    Ok((
                        field_arg(pair, 0)?,
                        pair.get(1).map(|_| field_arg(pair, 1)).transpose()?,
                    ))
                })
                .collect::<Parsed<_>>()?,
        },
    })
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
