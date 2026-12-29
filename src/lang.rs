use crate::{Error, Node, Noise};

use crate::composite::Params;

pub(crate) type Binding = (String, Vec<(String, Node)>);
pub(crate) type Batch = Vec<Binding>;

pub(crate) fn parse(
    statement: &str,
    line: usize,
    scope: &str,
    params: &Params,
) -> Result<Binding, Error> {
    let mut p = Parser {
        rest: statement,
        owner: String::new(),
        scope,
        params,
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
        if let Some((name, _)) = self.nodes.last_mut() {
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
        let mut lhs = if self.eat("(") {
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
    fn call(&mut self, name: &str, pipe: Option<String>, depth: u8) -> Parsed<String> {
        let node = match name {
            "circle" | "rounded_box" if pipe.is_none() => {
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
            "fbm" | "cells" if pipe.is_none() => {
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
            "edge_detect" | "flood_fill" => {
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
            "rgb" if pipe.is_none() => Node::Rgb([
                self.scalar("r")?,
                self.next_scalar("g")?,
                self.next_scalar("b")?,
            ]),
            "normal" | "ao" | "curvature" | "gradient_map" | "distance" | "bevel"
            | "histogram_scan" | "slope_blur" | "region_random" | "levels" | "blur" | "blend"
            | "warp" | "directional_warp" => {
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
                    "slope_blur" => {
                        self.label("guide")?;
                        let guide = self.expr(0, depth)?;
                        let radius = self.next_scalar("radius")?;
                        self.expect(",")?;
                        self.label("samples")?;
                        Node::SlopeBlur {
                            input,
                            guide,
                            radius,
                            samples: self.integer()?,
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
