use crate::{Error, Node, Noise};

pub(crate) type Batch = Vec<(String, Vec<(String, Node)>)>;

pub(crate) fn parse(source: &str) -> Result<Batch, Error> {
    let mut batch = vec![];
    for (i, line) in source.lines().enumerate() {
        for statement in line
            .split('#')
            .next()
            .unwrap()
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let mut p = Parser {
                rest: statement,
                owner: "",
                nodes: vec![],
            };
            batch.push(p.assignment().map_err(|message| Error::Syntax {
                line: i + 1,
                message: format!(
                    "{message} near `{}`",
                    p.rest.chars().take(20).collect::<String>()
                ),
            })?);
        }
    }
    Ok(batch)
}

type Parsed<T> = Result<T, String>;
struct Parser<'a> {
    rest: &'a str,
    owner: &'a str,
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
    fn integer<T: std::str::FromStr>(&mut self) -> Parsed<T> {
        self.take(|c| c.is_ascii_digit())
            .parse()
            .map_err(|_| "expected unsigned integer".into())
    }
    fn number(&mut self) -> Parsed<f32> {
        self.rest = self.rest.trim_start();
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
    fn assignment(&mut self) -> Parsed<(String, Vec<(String, Node)>)> {
        self.owner = self.name()?;
        self.expect("=")?;
        let root = self.expr(0, 0)?;
        if !self.rest.trim().is_empty() {
            return Err("unexpected token".into());
        }
        if let Some((name, _)) = self.nodes.last_mut() {
            *name = self.owner.into()
        } else {
            self.nodes.push((self.owner.into(), Node::Copy(root)))
        }
        Ok((self.owner.into(), std::mem::take(&mut self.nodes)))
    }
    fn expr(&mut self, min: u8, depth: u8) -> Parsed<String> {
        if depth > 64 {
            return Err("nesting limit".into());
        }
        self.rest = self.rest.trim_start();
        let mut lhs = if self.eat("(") {
            let value = self.expr(0, depth + 1)?;
            self.expect(")")?;
            value
        } else if self
            .rest
            .starts_with(|c: char| c.is_ascii_digit() || matches!(c, '.' | '-' | '+'))
        {
            let n = self.number()?;
            self.emit(Node::Constant(n))
        } else {
            let name = self.name()?;
            if self.eat("(") {
                self.call(name, None, depth + 1)?
            } else {
                name.into()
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
    fn call(&mut self, name: &str, pipe: Option<String>, depth: u8) -> Parsed<String> {
        let node = match name {
            "gradient" if pipe.is_none() => Node::Gradient,
            "noise" if pipe.is_none() => {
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
            "invert" | "clamp" | "add" | "subtract" | "multiply" => {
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
