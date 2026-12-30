//! Declared parameters of a graph: what a caller may set and what it means.
use crate::{Error, Node, NumberRange, asset, json};
use std::fmt::{self, Write as _};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParameterKind {
    /// Unsigned whole number, exact over all of u64.
    Integer,
    Number,
    /// A color for the whole tile unless the caller supplies a colored field.
    Color,
    /// A value for the whole tile unless the caller supplies a gray field.
    Gray,
    /// Words in quotes.
    Text,
}

impl ParameterKind {
    /// Whether a field can stand in for the value.
    pub(crate) fn is_field(self) -> bool {
        matches!(self, Self::Color | Self::Gray)
    }
}

impl fmt::Display for ParameterKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Integer => "integer",
            Self::Number => "number",
            Self::Color => "color",
            Self::Gray => "gray",
            Self::Text => "text",
        })
    }
}

/// The value behind the default of a field: a number, `u()`, `v()`, or `srgb(r,g,b)` with bytes or
/// `rgb(r,g,b)` with linear numbers, as in any expression.
pub(crate) fn constant(kind: ParameterKind, text: &str) -> Option<Node> {
    let text = text.trim();
    if kind == ParameterKind::Gray {
        // Ways across and down the tile, for graphs that draw along a field.
        match text {
            "u()" => return Some(Node::Gradient),
            "v()" => return Some(Node::Vertical),
            _ => {}
        }
        return finite(text).then(|| text.parse().map(Node::Constant).ok())?;
    }
    let (name, tail) = text.split_once('(')?;
    let values: Vec<_> = tail.strip_suffix(')')?.split(',').map(str::trim).collect();
    let values: [&str; 3] = values.try_into().ok()?;
    let color = match name.trim_end() {
        "srgb" => values.map(|v| v.parse::<u8>().ok().map(crate::srgb_byte)),
        "rgb" => values.map(|v| v.parse().ok().filter(|v: &f32| v.is_finite())),
        _ => return None,
    };
    let [r, g, b] = color;
    Some(Node::Rgb([r?, g?, b?]))
}

/// One `key=value` or `key: type range = value "description"` of a graph header.
#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub name: String,
    /// `None` for a plain `key=value`, which accepts any finite number.
    pub kind: Option<ParameterKind>,
    /// Inclusive limits, enforced for the default, overrides and calls.
    pub range: Option<NumberRange>,
    /// DSL text. Integers can exceed what a float holds.
    pub default: String,
    pub description: String,
}

impl Parameter {
    /// Parse what follows the name. `typed` tells `name: ...` from `name=...`.
    pub(crate) fn parse(name: &str, typed: bool, text: &str) -> Result<Self, String> {
        let described = |text| {
            describe(text)
                .ok_or_else(|| format!("expected one closing quoted description for {name}"))
        };
        if typed
            && let Some(rest) = text.trim_start().strip_prefix("text")
            && let Some(value) = rest.trim_start().strip_prefix('=')
        {
            let value = value.trim_start();
            let rest = asset::unquote(value).map(|(_, rest)| rest);
            let rest = rest.ok_or_else(|| {
                format!("expected words in quotes for {name}, e.g. {name}: text = \"HELLO\"")
            })?;
            let (stray, description) = described(rest)?;
            if !stray.trim().is_empty() {
                return Err(format!("unexpected {} for {name}", stray.trim()));
            }
            return Ok(Self {
                name: name.into(),
                kind: Some(ParameterKind::Text),
                range: None,
                default: value[..value.len() - rest.len()].into(),
                description: description.into(),
            });
        }
        let (text, description) = described(text)?;
        let mut parameter = Self {
            name: name.into(),
            kind: None,
            range: None,
            default: String::new(),
            description: description.into(),
        };
        let value = if typed {
            let (declared, value) = text
                .split_once('=')
                .ok_or_else(|| format!("expected a default for {name}, e.g. {name}: number = 1"))?;
            let declared = declared.trim();
            let (kind, range) = declared
                .split_once(char::is_whitespace)
                .unwrap_or((declared, ""));
            parameter.kind = Some(match kind {
                "int" => ParameterKind::Integer,
                "number" => ParameterKind::Number,
                "color" => ParameterKind::Color,
                "gray" => ParameterKind::Gray,
                _ => {
                    return Err(format!(
                        "unknown parameter type {kind}; use int, number, color, gray or text"
                    ));
                }
            });
            if !range.trim().is_empty() {
                if parameter.is_field() {
                    return Err(format!("{name} is a field and takes no range"));
                }
                parameter.range = Some(limits(range).ok_or_else(|| {
                    format!("expected a range such as 0..1 for {name}, got `{range}`")
                })?);
            }
            value
        } else {
            text
        };
        value.trim().clone_into(&mut parameter.default);
        if !parameter.is_field() && !finite(&parameter.default) {
            return Err(format!("expected finite number for {name}"));
        }
        parameter
            .check(&parameter.default)
            .map_err(|e| format!("default {e}"))?;
        Ok(parameter)
    }

    pub(crate) fn is_field(&self) -> bool {
        self.kind.is_some_and(ParameterKind::is_field)
    }
    pub(crate) fn is_text(&self) -> bool {
        self.kind == Some(ParameterKind::Text)
    }

    /// Accept or refuse a literal, keeping its spelling out of any float conversion.
    pub(crate) fn check(&self, value: &str) -> Result<(), Error> {
        let fits = match self.kind {
            Some(kind) if kind.is_field() => constant(kind, value).is_some(),
            Some(ParameterKind::Text) => asset::is_quoted(value),
            Some(ParameterKind::Integer) if value.parse::<u64>().is_err() => false,
            // Limits and literals both parse as f64, so a value equal to a limit fits.
            _ => self
                .range
                .is_none_or(|range| value.parse().is_ok_and(|x| range.contains(x))),
        };
        if fits {
            return Ok(());
        }
        Err(Error::Argument {
            name: self.name.clone(),
            value: value.into(),
            expected: self.accepts(),
        })
    }

    /// `integer 1..=64`, `number`, or empty when undeclared.
    pub fn accepts(&self) -> String {
        match (self.kind, self.range) {
            (Some(ParameterKind::Color), _) => "color, srgb(180,105,75) or rgb(.45,.14,.07)".into(),
            (Some(ParameterKind::Gray), _) => "gray, a number, u() or v()".into(),
            (Some(ParameterKind::Text), _) => "text in quotes".into(),
            (Some(kind), Some(range)) => format!("{kind} {range}"),
            (Some(kind), None) => kind.to_string(),
            _ => String::new(),
        }
    }
}

/// Shared by graph interfaces and node discovery. Defaults are DSL text in both.
pub(crate) fn write_json(
    out: &mut String,
    name: &str,
    kind: Option<&str>,
    range: Option<NumberRange>,
    default: Option<&str>,
    description: &str,
) {
    out.push_str("{\"name\":");
    json::string(out, name);
    out.push_str(",\"type\":");
    json::optional(out, kind);
    for (key, end) in [
        ("min", range.and_then(|r| r.min())),
        ("max", range.and_then(|r| r.max())),
    ] {
        match end {
            Some((value, inclusive)) => {
                write!(out, ",\"{key}\":{value},\"exclusive_{key}\":{}", !inclusive)
            }
            None => write!(out, ",\"{key}\":null,\"exclusive_{key}\":false"),
        }
        .expect("string write");
    }
    out.push_str(",\"default\":");
    json::optional(out, default);
    out.push_str(",\"description\":");
    json::string(out, description);
    out.push('}');
}

pub(crate) fn finite(value: &str) -> bool {
    value.parse::<f32>().is_ok_and(f32::is_finite)
}

/// Split a trailing `"description"` off. `None` for stray or multiline quotes.
fn describe(text: &str) -> Option<(&str, &str)> {
    let text = text.trim();
    let Some((value, quoted)) = text.split_once('"') else {
        return Some((text, ""));
    };
    let description = quoted.strip_suffix('"')?;
    (!description.contains(['"', '\n'])).then_some((value, description.trim()))
}

/// `a..b`, `a..` or `..b`, inclusive.
fn limits(text: &str) -> Option<NumberRange> {
    let (low, high) = text.trim().split_once("..")?;
    let end = |s: &str| {
        let s = s.trim();
        if s.is_empty() {
            return Some(None);
        }
        finite(s).then(|| s.parse::<f64>().ok())
    };
    match (end(low)?, end(high)?) {
        (Some(low), Some(high)) if low <= high => Some(NumberRange::between(low, high)),
        (Some(low), None) => Some(NumberRange::at_least(low)),
        (None, Some(high)) => Some(NumberRange::at_most(high)),
        _ => None,
    }
}
