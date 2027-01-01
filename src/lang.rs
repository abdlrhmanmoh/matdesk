use crate::asset::{self, Asset, AssetKind, Quotes};
use crate::catalog::{ArgInfo, ArgKind, Args, NodeInfo, Parsed, Value};
use crate::{Depth, Error, Node, Picture, vector};

use crate::composite::{Definition, Expansion, Params};
use crate::graph::{Origin, Stage};
use crate::surface::Surface;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Sources of the arguments of one call.
struct Bound<'a> {
    slots: Vec<Option<&'a str>>,
    /// Those given by name only.
    options: Vec<Option<&'a str>>,
    groups: usize,
    /// Every call takes this one. See `Parser::precision`.
    bits: Option<&'a str>,
}
/// Setting of every call, unless an operation or a graph has its own of that name.
const BITS: &str = "bits";
/// Setting of every operation that reads its input between texels.
const RESAMPLE: &str = "resample";

pub(crate) type Binding = (String, Vec<Stage>);
pub(crate) type Batch = Vec<Binding>;

/// Read one statement. `let name = ...` only adds to `sizes`.
pub(crate) fn parse(
    (statement, line): (&str, usize),
    scope: &str,
    params: &Params,
    definition: &Definition,
    graph: Option<&Arc<str>>,
    budget: &mut Expansion,
    sizes: &mut Vec<(String, String)>,
) -> Result<Option<Binding>, Error> {
    let mut p = Parser {
        statement,
        line,
        graph,
        failure: None,
        rest: statement,
        owner: String::new(),
        scope,
        params,
        definition,
        budget,
        sizes,
        nodes: vec![],
    };
    let fixed = (statement.strip_prefix("let ")).filter(|rest| !rest.trim_start().starts_with('='));
    let read = match fixed {
        Some(rest) => {
            p.rest = rest;
            p.constant().map(|pair| {
                p.sizes.push(pair);
                None
            })
        }
        None => p.assignment().map(Some),
    };
    read.map_err(|message| {
        p.failure.take().unwrap_or_else(|| Error::Syntax {
            // Even during reordered lowering, rest is a subslice of this statement.
            line: p.line(p.rest),
            message: format!(
                "{}{}{message} near `{}`",
                p.owner,
                if p.owner.is_empty() { "" } else { ": " },
                p.rest
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .take(20)
                    .collect::<String>()
            ),
        })
    })
}

/// Numbers that a graph can calculate with before it renders.
trait Calculate: Copy {
    fn apply(self, op: char, other: Self) -> Parsed<Self>;
    /// `round(...)` and the like, up to the closing parenthesis.
    fn function(p: &mut Parser, name: &str) -> Parsed<Self>;
}
/// What `Calculate::function` knows.
const FUNCTIONS: [&str; 7] = ["round", "floor", "ceil", "even", "min", "max", "sqrt"];
/// To a whole number, for the functions that do so.
fn whole(name: &str, x: f64) -> Option<f64> {
    Some(match name {
        "round" => x.round(),
        "floor" => x.floor(),
        "ceil" => x.ceil(),
        // A count of rows that come in pairs.
        "even" => ((x / 2.).round() * 2.).max(2.),
        _ => return None,
    })
}
impl Calculate for f64 {
    fn apply(self, op: char, other: Self) -> Parsed<Self> {
        Ok(match op {
            '+' => self + other,
            '-' => self - other,
            '*' => self * other,
            _ => self / other,
        })
    }
    fn function(p: &mut Parser, name: &str) -> Parsed<Self> {
        let number: &dyn Fn(&mut Parser) -> Parsed<f64> = &|p| p.number().map(f64::from);
        let mut value = p.sum(number)?;
        if let Some(whole) = whole(name, value) {
            value = whole;
        } else if name == "sqrt" {
            value = value.max(0.).sqrt();
        } else {
            while p.eat(",") {
                let next = p.sum(number)?;
                value = if name == "min" {
                    value.min(next)
                } else {
                    value.max(next)
                };
            }
        }
        p.expect(")")?;
        Ok(value)
    }
}
impl Calculate for i128 {
    fn apply(self, op: char, other: Self) -> Parsed<Self> {
        match op {
            '+' => self.checked_add(other),
            '-' => self.checked_sub(other),
            '*' => self.checked_mul(other),
            _ => return Err("whole numbers take + - and *, not /".into()),
        }
        .ok_or_else(|| "number out of range".into())
    }
    fn function(p: &mut Parser, name: &str) -> Parsed<Self> {
        if ["round", "floor", "ceil", "even"].contains(&name) {
            let value = f64::function(p, name)?;
            return match value.abs() < 1e18 {
                true => Ok(value as i128),
                false => Err("number out of range".into()),
            };
        }
        if name == "sqrt" {
            return Err("a whole number is needed here: round(sqrt(...))".into());
        }
        let count: &dyn Fn(&mut Parser) -> Parsed<i128> = &|p| p.integer::<u64>().map(i128::from);
        let mut value = p.sum(count)?;
        while p.eat(",") {
            let next = p.sum(count)?;
            value = if name == "min" {
                value.min(next)
            } else {
                value.max(next)
            };
        }
        p.expect(")")?;
        Ok(value)
    }
}

struct Parser<'a> {
    statement: &'a str,
    line: usize,
    /// Name of the enclosing graph, except in the root document.
    graph: Option<&'a Arc<str>>,
    /// Typed error from inside an instance, reported instead of the message.
    failure: Option<Error>,
    rest: &'a str,
    owner: String,
    scope: &'a str,
    params: &'a Params,
    definition: &'a Definition,
    budget: &'a mut Expansion,
    /// Parameters that a called material adds for the statements after it.
    sizes: &'a mut Vec<(String, String)>,
    nodes: Vec<Stage>,
}
impl<'a> Parser<'a> {
    /// Line of a subslice of the statement.
    fn line(&self, at: &str) -> usize {
        let end = at.as_ptr() as usize - self.statement.as_ptr() as usize;
        self.line + self.statement[..end].matches('\n').count()
    }
    fn push(&mut self, name: String, node: Node, at: &str, call: Option<&'static str>) {
        let origin = Origin {
            line: self.line(at),
            call,
            graph: self.graph.cloned(),
        };
        self.nodes.push(Stage {
            name: name.into(),
            node: Arc::new(node),
            origin: Some(origin),
        });
    }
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
        let start = self.rest.trim_start();
        let mut key = self.name()?;
        if key != "surface" && self.rest.starts_with(".surface.") {
            let owner = key;
            self.rest = &self.rest[".surface.".len()..];
            let field = self.name()?;
            key = &start[..owner.len() + ".surface.".len() + field.len()];
            return self.params.get(key).map(String::as_str).ok_or_else(|| {
                let known = Surface::FIELDS.contains(&field);
                if !known && !matches!(field, "across" | "down") {
                    return format!("unknown ${key}; use scale, aspect, width, height, depth, across or down");
                }
                if self.params.contains_key(&format!("{owner}.surface.scale")) {
                    return format!("${key} needs surface(width=1, height=1, depth=.01) in this graph");
                }
                format!("${key} needs a material called before as {owner} = @Name(...) that states its surface")
            });
        }
        if key == "surface" && self.rest.starts_with('.') {
            self.rest = &self.rest[1..];
            let field = self.name()?;
            key = &start[..key.len() + 1 + field.len()];
            if !Surface::FIELDS.contains(&field) {
                return Err(format!(
                    "unknown ${key}; use $surface.scale, aspect, width, height or depth"
                ));
            }
            if !self.params.contains_key(key) {
                return Err(format!(
                    "${key} needs surface(width=1, height=1, depth=.01)"
                ));
            }
        }
        if self.definition.inputs.iter().any(|(k, _)| k == key) {
            return Err(format!("{key} is a field: write it without $"));
        }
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
    /// A number where no field can stand: a literal, a parameter, or a sum or product of
    /// both. The whole rest belongs to it.
    fn quantity(&mut self) -> Parsed<f32> {
        let start = self.rest;
        let single = self.number();
        if single.is_ok() && self.rest.trim().is_empty() {
            return single;
        }
        self.rest = start;
        let field = |c: char| c.is_ascii_alphabetic();
        let sum = self.sum(&|p| p.number().map(f64::from)).map_err(|e| {
            match self.rest.trim_start().starts_with(field) {
                true => "expected number: no field can stand here, only numbers, $parameters, + - * / between them and round, floor, ceil, even, min, max or sqrt of them".into(),
                false => e,
            }
        })?;
        let value = sum as f32;
        let finite = value.is_finite().then_some(value);
        finite.ok_or_else(|| "this calculation has no finite result".into())
    }
    /// The same for whole numbers, exact over all of u64, as in `$seed+1`.
    fn count(&mut self) -> Parsed<u64> {
        let start = self.rest;
        let single = self.integer();
        if self.rest.trim().is_empty() {
            return single;
        }
        self.rest = start;
        let sum = self.sum(&|p| p.integer::<u64>().map(i128::from))?;
        // Seeds may run over the end; what is out of range for a count is refused later.
        u64::try_from(sum).or_else(|_| match sum > 0 {
            true => Ok(sum as u64),
            false => Err("expected unsigned integer, this calculation is negative".into()),
        })
    }
    fn sum<T: Calculate>(&mut self, term: &dyn Fn(&mut Self) -> Parsed<T>) -> Parsed<T> {
        let mut total = self.product(term)?;
        loop {
            total = if self.eat("+") {
                total.apply('+', self.product(term)?)?
            } else if self.eat("-") {
                total.apply('-', self.product(term)?)?
            } else {
                return Ok(total);
            };
        }
    }
    fn product<T: Calculate>(&mut self, term: &dyn Fn(&mut Self) -> Parsed<T>) -> Parsed<T> {
        let mut total = self.factor(term)?;
        loop {
            total = if self.eat("*") {
                total.apply('*', self.factor(term)?)?
            } else if self.eat("/") {
                total.apply('/', self.factor(term)?)?
            } else {
                return Ok(total);
            };
        }
    }
    fn factor<T: Calculate>(&mut self, term: &dyn Fn(&mut Self) -> Parsed<T>) -> Parsed<T> {
        if self.eat("(") {
            let value = self.sum(term)?;
            self.expect(")")?;
            return Ok(value);
        }
        let start = self.rest;
        if let Ok(name) = self.name()
            && FUNCTIONS.contains(&name)
            && self.eat("(")
        {
            return T::function(self, name);
        }
        self.rest = start;
        term(self)
    }
    /// What `let name = ...` says, and its name.
    fn constant(&mut self) -> Parsed<(String, String)> {
        let name = self.name()?;
        self.owner = name.into();
        if name == "surface" || self.params.contains_key(name) {
            return Err(format!("${name} is there already"));
        }
        self.expect("=")?;
        let start = self.rest;
        // A whole number stays exact and can be a count.
        if let Ok(value) = self.sum(&|p| p.integer::<u64>().map(i128::from))
            && self.rest.trim().is_empty()
        {
            return Ok((name.into(), value.to_string()));
        }
        self.rest = start;
        let value = self.quantity()?;
        if !self.rest.trim().is_empty() {
            return Err("unexpected token".into());
        }
        Ok((name.into(), value.to_string()))
    }
    fn emit(&mut self, node: Node, at: &str, call: Option<&'static str>) -> String {
        let key = format!("{}#{}", self.owner, self.nodes.len());
        self.push(key.clone(), node, at, call);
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
        if let Some(stage) = self.nodes.last_mut().filter(|s| *s.name == *root) {
            stage.name = self.owner.as_str().into()
        } else {
            self.push(self.owner.clone(), Node::Copy(root), self.statement, None)
        }
        Ok((self.owner.clone(), std::mem::take(&mut self.nodes)))
    }
    fn expr(&mut self, min: u8, depth: u8) -> Parsed<String> {
        if depth > 64 {
            return Err("nesting limit".into());
        }
        self.rest = self.rest.trim_start();
        let at = self.rest;
        let mut lhs = if self
            .rest
            .strip_prefix('-')
            .is_some_and(|tail| !tail.starts_with(|c: char| c.is_ascii_digit() || c == '.'))
        {
            self.eat("-");
            let zero = self.emit(Node::Constant(0.), at, None);
            let rhs = self.expr(4, depth + 1)?;
            self.emit(Node::Subtract(zero, rhs), at, Some("-"))
        } else if self.eat("@") {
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
            // Remember that a parameter gave the number.
            self.emit(Node::Constant(n), at, at.starts_with('$').then_some("$"))
        } else {
            let name = self.name()?;
            if self.eat("(") {
                self.call(name, None, depth + 1)?
            } else {
                let mut key = format!("{}{name}", self.scope);
                if self.eat(".") {
                    let port = self.name()?;
                    let ratio = self.params.get(&format!("{name}.{port}"));
                    if port == "relief"
                        && let Some(ratio) = ratio
                    {
                        // The height of a called material in the depth of this graph.
                        let ratio = ratio.parse().map_err(|_| "expected a depth")?;
                        let ratio = self.emit(Node::Constant(ratio), at, None);
                        self.emit(Node::Multiply(format!("{key}.height"), ratio), at, None)
                    } else {
                        key.push('.');
                        key.push_str(port);
                        key
                    }
                } else {
                    key
                }
            }
        };
        loop {
            self.rest = self.rest.trim_start();
            let at = self.rest;
            let op = if min <= 3 && self.eat("*") {
                '*'
            } else if min <= 3 && self.eat("/") {
                '/'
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
            let rhs = self.expr(if matches!(op, '*' | '/') { 4 } else { 3 }, depth + 1)?;
            let (node, call) = match op {
                '/' => (
                    Node::Binary {
                        op: crate::BinaryOp::Divide,
                        a: lhs,
                        b: rhs,
                    },
                    "/",
                ),
                '*' => (Node::Multiply(lhs, rhs), "*"),
                '+' => (Node::Add(lhs, rhs), "+"),
                _ => (Node::Subtract(lhs, rhs), "-"),
            };
            lhs = self.emit(node, at, Some(call));
        }
        Ok(lhs)
    }
    // Only a delimiter at this level and outside quotes ends a value.
    fn argument(&mut self) -> Parsed<&'a str> {
        self.rest = self.rest.trim_start();
        let mut nesting = 0usize;
        let mut quotes = Quotes::default();
        let end = self
            .rest
            .find(|c| {
                if quotes.next(c) {
                    return false;
                }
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
        let mut bits = None;
        if !self.eat(")") {
            loop {
                let key = self.name()?;
                if !seen.insert(key) {
                    return Err(format!("duplicate {name}.{key}"));
                }
                self.expect("=")?;
                if child.inputs.iter().any(|(k, _)| k == key) {
                    sources.insert(key, self.argument()?);
                } else if let Some(value) = params.get_mut(key) {
                    let source = self.argument()?.trim_end();
                    let after = std::mem::replace(&mut self.rest, source);
                    let kind = child.parameters.iter().find(|p| p.name == key);
                    let whole = kind.is_some_and(|p| p.kind == Some(crate::ParameterKind::Integer));
                    let result;
                    let literal = if self.eat("$")
                        && let Ok(value) = self.parameter()
                        && self.rest.trim().is_empty()
                    {
                        value
                    } else if child
                        .parameters
                        .iter()
                        .any(|p| p.name == key && p.is_text())
                    {
                        source
                    } else {
                        self.rest = source;
                        // A plain literal keeps its spelling, so that integers stay exact.
                        match self.number() {
                            Ok(_) if self.rest.trim().is_empty() => source,
                            _ => {
                                self.rest = source;
                                result = match whole {
                                    true => self.count()?.to_string(),
                                    false => self.quantity()?.to_string(),
                                };
                                &result
                            }
                        }
                    };
                    self.rest = after;
                    if let Err(cause) = child.check(key, literal) {
                        let origin = Origin {
                            line: self.line(name),
                            call: None,
                            graph: self.graph.cloned(),
                        };
                        let mut e = origin.error(&self.owner, cause);
                        e.call = Some(format!("@{name}"));
                        self.failure = Some(Error::Node(Box::new(e)));
                        return Err(String::new());
                    }
                    *value = literal.into();
                } else if key == BITS {
                    bits = Some(self.argument()?);
                } else if key == RESAMPLE {
                    return Err(format!(
                        "a whole graph has no {RESAMPLE}: set it on a step inside {name}, or on the step that moves its result"
                    ));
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
        // One socket must remain for the pipe. A required one comes first.
        if let Some(source) = pipe {
            let free = |(k, _): &&(String, crate::Kind)| !fields.contains_key(k.as_str());
            let required: Vec<_> = child.required().filter(free).collect();
            let open = match required.as_slice() {
                [] => child.inputs.iter().filter(free).collect(),
                _ => required,
            };
            let (key, _) = open
                .first()
                .ok_or_else(|| format!("no free input for pipe into {name}"))?;
            if open.len() > 1 {
                return Err(format!("ambiguous pipe into {name}: name all other inputs"));
            }
            fields.insert(key.as_str(), source);
        }
        let direct = depth == 0 && self.rest.trim().is_empty();
        let owner = if direct {
            self.owner.clone()
        } else {
            format!("{}#{name}@{}", self.owner, self.nodes.len())
        };
        let inner = format!("{owner}#");
        if direct && let Some(declared) = &child.surface {
            let surface = declared.resolve(&params)?;
            let mut seen = surface.seen_from(&owner[self.scope.len()..], self.params);
            let has = |port: &str| child.outputs().iter().any(|o| o == port);
            if has("relief") || !has("height") {
                seen.retain(|(key, _)| !key.ends_with(".relief"));
            }
            self.sizes.extend(seen);
        }
        for (key, kind) in &child.inputs {
            let node = match fields.remove(key.as_str()) {
                Some(source) => Node::Socket(source, *kind),
                None => child
                    .fallback(key)
                    .ok_or_else(|| format!("missing input {name}.{key}"))?,
            };
            self.push(format!("{inner}{key}"), node, name, None);
        }
        let batch = child
            .expand(&inner, &params, self.budget)
            .map_err(|cause| {
                let origin = Origin {
                    line: self.line(name),
                    call: None,
                    graph: self.graph.cloned(),
                };
                let mut e = origin.error(&owner, cause);
                e.call = Some(format!("@{name}"));
                self.failure = Some(Error::Node(Box::new(e)));
                String::new()
            })?;
        self.nodes
            .extend(batch.into_iter().flat_map(|(_, nodes)| nodes));
        let single = child.outputs().len() == 1;
        for port in child.outputs() {
            let mut source = format!("{inner}{port}");
            if single && let Some(bits) = bits {
                source = self.precision(source, bits, name, None, false)?;
            }
            self.push(format!("{owner}.{port}"), Node::Copy(source), name, None);
        }
        if !direct && self.eat(".") {
            let port = format!("{owner}.{}", self.name()?);
            return match bits.filter(|_| !single) {
                Some(bits) => self.precision(port, bits, name, None, false),
                None => Ok(port),
            };
        }
        if bits.is_some() && !single {
            return Err(format!(
                "{name} has several outputs, some of them not pictures. Set bits on one: port | bits(16)"
            ));
        }
        if let [port] = child.outputs() {
            let node = Node::Copy(format!("{owner}.{port}"));
            self.push(owner.clone(), node, name, None);
        } else if !direct {
            return Err(format!("ambiguous {name}: specify .port"));
        }
        Ok(owner)
    }
    // Bind source slices first. Lowering in signature order keeps anonymous node
    // names (and warm caches) independent of the order of named arguments.
    fn call(&mut self, name: &'a str, pipe: Option<String>, depth: u8) -> Parsed<String> {
        let op = crate::catalog::op(name).ok_or_else(|| format!("invalid operation {name}"))?;
        let (fixed, repeat) = (op.info.args, op.info.repeat);
        if pipe.is_some() && !fixed.first().is_some_and(|a| a.kind == ArgKind::Field) {
            return Err(format!("{name} takes no piped input"));
        }
        let first = usize::from(pipe.is_some());
        let Bound {
            slots,
            options,
            groups,
            bits,
        } = self.bind(name, &op.info, first)?;
        if name == "model"
            && let Some(model) = &self.budget.model
        {
            // Another one was chosen from outside; the whole call belongs to its own.
            let node = Node::Model(Arc::clone(model));
            return Ok(self.emit(node, name, Some(op.info.name)));
        }
        let tail = self.rest;
        let minimum = usize::from(op.info.min_repeat);
        if groups < minimum {
            return Err(format!("{name} needs at least {minimum} repeated groups"));
        }
        let mut args = Args::default();
        args.values.extend(pipe.map(|key| Some(Value::Field(key))));
        for (i, slot) in slots.into_iter().enumerate().skip(first) {
            let (arg, required) = if let Some(arg) = fixed.get(i) {
                (arg, false)
            } else {
                let j = (i - fixed.len()) % repeat.len();
                if j == 0 {
                    args.repeat.push(Args::default());
                }
                (&repeat[j], groups > 1)
            };
            let value = if let Some(source) = slot {
                self.rest = source;
                let value = self.value(name, arg, depth)?;
                if !self.rest.trim().is_empty() {
                    return Err(format!("unexpected token in {name}.{}", arg.name));
                }
                Some(value)
            } else {
                let default = arg
                    .default
                    .filter(|_| !required)
                    .ok_or_else(|| format!("missing argument {name}.{}", arg.name))?;
                if arg.kind == ArgKind::Field {
                    // Stay implicit instead of allocating a constant field.
                    None
                } else if let Some(j) = fixed[..i.min(fixed.len())]
                    .iter()
                    .position(|a| a.name == default)
                {
                    args.values[j].clone()
                } else {
                    self.rest = default;
                    Some(self.value(name, arg, depth)?)
                }
            };
            self.rest = tail;
            if let Some(group) = args.repeat.last_mut() {
                group.values.push(value);
            } else {
                args.values.push(value);
            }
        }
        for (source, arg) in options.into_iter().zip(op.info.options) {
            if source.is_none() && arg.kind == ArgKind::Field {
                // Implicit, as for fixed arguments.
                args.options.push(None);
                continue;
            }
            self.rest = source.or(arg.default).expect("options have defaults");
            args.options.push(Some(self.value(name, arg, depth)?));
            if !self.rest.trim().is_empty() {
                return Err(format!("unexpected token in {name}.{}", arg.name));
            }
            self.rest = tail;
        }
        // One level that is a field makes fields of the others.
        let level = |i: usize| fixed.get(i).is_some_and(|a| a.kind == ArgKind::Level);
        let varied =
            |(i, v): (usize, &Option<Value>)| level(i) && matches!(v, Some(Value::Field(_)));
        if args.values.iter().enumerate().any(varied) {
            for (i, value) in args.values.iter_mut().enumerate() {
                if let (true, Some(Value::Number(n))) = (level(i), &value) {
                    let constant = self.emit(Node::Constant(*n), name, None);
                    *value = Some(Value::Field(constant));
                }
            }
        }
        let mut node = (op.build)(&args)?;
        // Fold additional extrema inputs into ordinary two-input nodes.
        if let Node::Binary { op: binary, .. } = node {
            for group in args.repeat {
                let a = self.emit(node, name, Some(op.info.name));
                node = Node::Binary {
                    op: binary,
                    a,
                    b: group.field(0)?,
                };
            }
        }
        let result = self.emit(node, name, Some(op.info.name));
        // Packed values are not colors to look at, so they round as they are.
        let data = matches!(op.info.name, "rgb_channels" | "normal_encode");
        match bits {
            Some(source) => self.precision(result, source, name, Some(op.info.name), data),
            None => Ok(result),
        }
    }
    /// `bits=8|16|32` of any call: one more stage behind its result.
    fn precision(
        &mut self,
        input: String,
        source: &'a str,
        at: &str,
        call: Option<&'static str>,
        data: bool,
    ) -> Parsed<String> {
        let tail = std::mem::replace(&mut self.rest, source);
        let depth = self.integer().ok().and_then(Depth::new);
        let depth = depth.filter(|_| self.rest.trim().is_empty());
        self.rest = tail;
        let depth = depth.ok_or("bits is 8, 16 or 32")?;
        Ok(self.emit(Node::Precision { input, depth, data }, at, call))
    }
    fn value(&mut self, name: &str, arg: &ArgInfo, depth: u8) -> Parsed<Value> {
        Ok(match arg.kind {
            ArgKind::Field => Value::Field(self.expr(0, depth)?),
            ArgKind::Number => Value::Number(self.quantity()?),
            ArgKind::Level => {
                let source = self.rest;
                match self.quantity() {
                    Ok(number) if self.rest.trim().is_empty() => Value::Number(number),
                    // Numbers to the end, but wrong ones.
                    Err(e) if self.rest.trim().is_empty() => return Err(e),
                    _ => {
                        self.rest = source;
                        Value::Field(self.expr(0, depth)?)
                    }
                }
            }
            ArgKind::Integer => Value::Integer(self.choice(name, arg)?),
            ArgKind::Text => Value::Text(self.literal()?),
            ArgKind::File => Value::File(self.file(arg)?),
        })
    }
    /// Quoted text, or a parameter that holds some.
    fn literal(&mut self) -> Parsed<String> {
        if self.eat("$") {
            let value = self.parameter()?;
            let text = asset::unquote(value).map(|(text, _)| text);
            return text.ok_or_else(|| "expected a parameter declared as text".into());
        }
        self.rest = self.rest.trim_start();
        let (text, rest) = asset::unquote(self.rest).ok_or("expected text in quotes")?;
        self.rest = rest;
        Ok(text)
    }
    /// A file of the graph's folder, something built in, or markup written in place.
    fn file(&mut self, arg: &ArgInfo) -> Parsed<Asset> {
        self.rest = self.rest.trim_start();
        let kind = match arg.accepts {
            "font" => AssetKind::Font,
            "svg" => AssetKind::Drawing,
            "glb" => AssetKind::Model,
            _ => AssetKind::Picture,
        };
        if !self.rest.starts_with('"') {
            if self.eat("$") {
                return Err("a file is named where it is used, not by a parameter".into());
            }
            let name = self.name()?;
            return match kind {
                AssetKind::Font => vector::layout::built_in(name).map(Asset::Font),
                AssetKind::Picture => (name == "board").then(|| Asset::Picture(Picture::board())),
                AssetKind::Model => match name {
                    "block" => Some(Asset::Model(crate::Mesh::block())),
                    "none" if arg.default == Some("none") => Some(Asset::None),
                    _ => None,
                },
                AssetKind::Drawing => None,
            }
            .ok_or_else(|| match kind {
                AssetKind::Font => {
                    let known = vector::layout::FONTS.join(", ");
                    format!(
                        "no font {name}; there are {known}, or copy any .ttf next to the graph and write \"name.ttf\" in quotes"
                    )
                }
                _ => format!(
                    "write the name of the file in quotes, such as \"{name}.{}\"",
                    arg.accepts
                ),
            });
        }
        let name = self.literal()?;
        if kind == AssetKind::Drawing && name.trim_start().starts_with('<') {
            return Ok(Asset::Drawing(name.into()));
        }
        if AssetKind::of(&name) != Some(kind) {
            let ending = match kind {
                AssetKind::Font => {
                    return Err(format!(
                        "{name}: expected a .ttf file; copy one from this computer or elsewhere next to the graph and write \"name.ttf\""
                    ));
                }
                AssetKind::Model => {
                    return Err(format!(
                        "{name}: expected a .glb, .gltf or .obj file. Export the model from its program as glTF, in Blender with File, Export, glTF 2.0; .blend and .fbx are not read"
                    ));
                }
                AssetKind::Drawing => ".svg",
                AssetKind::Picture => ".png",
            };
            return Err(format!("{name}: expected a {ending} file"));
        }
        match self.definition.files.get(&name) {
            Some(Ok(asset)) => Ok(asset.clone()),
            Some(Err(message)) => Err(format!("{name}: {message}")),
            None => Err(format!(
                "{name}: files need a graph that is loaded from a folder"
            )),
        }
    }
    fn bind(&mut self, name: &str, info: &NodeInfo, first: usize) -> Parsed<Bound<'a>> {
        let (fixed, repeat) = (info.args, info.repeat);
        // Repeat labels address the current pair until both slots are filled.
        let mut slots = vec![None; fixed.len()];
        let mut reordered = false;
        let mut groups = 0;
        let mut options = vec![None; info.options.len()];
        let mut bits = None;
        let mut cursor = first;
        if !self.eat(")") {
            // An in-order label leaves the positional cursor unambiguous.
            // After a jump, require labels for the remainder of the call.
            loop {
                let start = self.rest.trim_start();
                let label = if let Ok(key) = self.name()
                    && self.eat("=")
                {
                    Some(key)
                } else {
                    self.rest = start;
                    None
                };
                // The settings of stamps were once called `filter`.
                let written = label;
                let label = match label {
                    Some("filter") if info.options.iter().any(|a| a.choices.contains(&"area")) => {
                        Some(RESAMPLE)
                    }
                    label => label,
                };
                if let Some(key) = label
                    && let Some(i) = info.options.iter().position(|a| a.name == key)
                {
                    if options[i].replace(self.argument()?).is_some() {
                        return Err(format!("duplicate {name}.{}", written.unwrap_or(key)));
                    }
                    if self.eat(")") {
                        break;
                    }
                    self.expect(",")?;
                    continue;
                }
                if label == Some(BITS) && fixed.iter().chain(repeat).all(|a| a.name != BITS) {
                    if bits.replace(self.argument()?).is_some() {
                        return Err(format!("duplicate {name}.{BITS}"));
                    }
                    if self.eat(")") {
                        break;
                    }
                    self.expect(",")?;
                    continue;
                }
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
                    } else if key == RESAMPLE {
                        return Err(format!(
                            "{name} has no {RESAMPLE}: it is for steps that move, scale, bend or stamp a picture. Set it on the step that does"
                        ));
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
                cursor += 1;
            }
        }

        Ok(Bound {
            slots,
            options,
            groups,
            bits,
        })
    }
    fn choice(&mut self, name: &str, arg: &ArgInfo) -> Parsed<u64> {
        // A range on a choice covers the codes that stand for its names.
        let numeric = arg.range.is_some();
        if arg.choices.is_empty()
            || numeric
                && self
                    .rest
                    .starts_with(|c: char| c.is_ascii_digit() || matches!(c, '$' | '('))
        {
            return self.count();
        }
        let key = self.name()?;
        arg.choices
            .iter()
            .position(|&v| v == key)
            .map(|i| i as u64)
            .ok_or_else(|| {
                let (arg, known) = (arg.name, arg.choices.join(", "));
                format!("unknown {name}.{arg} {key}; it takes {known}")
            })
    }
}
