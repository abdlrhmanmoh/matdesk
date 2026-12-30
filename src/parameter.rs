//! Declared numeric parameters of a graph: what a caller may set and what it means.
use crate::{Error, NumberRange, json};
use std::fmt::{self, Write as _};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParameterKind {
    /// Unsigned whole number, exact over all of u64.
    Integer,
    Number,
}

impl fmt::Display for ParameterKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Integer => "integer",
            Self::Number => "number",
        })
    }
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
        let (text, description) = describe(text)
            .ok_or_else(|| format!("expected one closing quoted description for {name}"))?;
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
                _ => return Err(format!("unknown parameter type {kind}; use int or number")),
            });
            if !range.trim().is_empty() {
                parameter.range = Some(limits(range).ok_or_else(|| {
                    format!("expected a range such as 0..1 for {name}, got `{range}`")
                })?);
            }
            value
        } else {
            text
        };
        value.trim().clone_into(&mut parameter.default);
        if !finite(&parameter.default) {
            return Err(format!("expected finite number for {name}"));
        }
        parameter
            .check(&parameter.default)
            .map_err(|e| format!("default {e}"))?;
        Ok(parameter)
    }

    /// Accept or refuse a literal, keeping its spelling out of any float conversion.
    pub(crate) fn check(&self, value: &str) -> Result<(), Error> {
        let fits = match self.kind {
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
