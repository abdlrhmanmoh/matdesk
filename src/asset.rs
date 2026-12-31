//! Quoted text in graphs, and the files that some of it names.
use crate::{Mesh, Picture, vector::font, vector::font::Font, vector::svg};
use std::{collections::BTreeMap, path::Path, sync::Arc};

/// Follows quotes through source text. `\"` inside them does not end them.
#[derive(Default, Clone, Copy)]
pub(crate) struct Quotes {
    inside: bool,
    escaped: bool,
}
impl Quotes {
    /// Whether `c` is quoted text or one of its quotes.
    pub fn next(&mut self, c: char) -> bool {
        if self.inside {
            if std::mem::take(&mut self.escaped) {
                return true;
            }
            self.escaped = c == '\\';
            self.inside = c != '"';
            return true;
        }
        self.inside = c == '"';
        self.inside
    }
}

/// The text that a literal at the start stands for, and what follows it. `\n` is a new
/// line, and a backslash before a quote or another backslash keeps that one.
pub(crate) fn unquote(source: &str) -> Option<(String, &str)> {
    let mut out = String::new();
    let mut chars = source.strip_prefix('"')?.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((out, &source[i + 2..])),
            '\\' => match chars.next()?.1 {
                'n' => out.push('\n'),
                c @ ('"' | '\\') => out.push(c),
                c => out.extend(['\\', c]),
            },
            '\n' => return None,
            c => out.push(c),
        }
    }
    None
}
pub(crate) fn quote(text: &str) -> String {
    let text = text
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n");
    format!("\"{text}\"")
}
/// A literal and nothing else.
pub(crate) fn is_quoted(source: &str) -> bool {
    unquote(source).is_some_and(|(_, rest)| rest.trim().is_empty())
}

#[derive(Debug, Clone)]
pub(crate) enum Asset {
    Font(Arc<Font>),
    /// Markup of an SVG file.
    Drawing(Arc<str>),
    Picture(Arc<Picture>),
    Model(Arc<Mesh>),
    /// No file, where one may be left out.
    None,
}
/// By the text that names them. A file that failed says why where it is used.
pub(crate) type Files = BTreeMap<String, Result<Asset, String>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AssetKind {
    Font,
    Drawing,
    Picture,
    Model,
}
impl AssetKind {
    /// What a quoted name with this ending is read as.
    pub fn of(name: &str) -> Option<Self> {
        let ending = name.rsplit_once('.')?.1.to_ascii_lowercase();
        Some(match ending.as_str() {
            "ttf" | "otf" => Self::Font,
            "svg" => Self::Drawing,
            "png" | "jpg" | "jpeg" => Self::Picture,
            "glb" | "gltf" | "obj" => Self::Model,
            _ => return None,
        })
    }
    fn largest(self) -> usize {
        match self {
            Self::Font => font::LARGEST,
            Self::Drawing => svg::LARGEST,
            Self::Picture => 256 << 20,
            Self::Model => crate::model::LARGEST,
        }
    }
    pub fn read(self, path: &Path) -> Result<Asset, String> {
        let io = |e: std::io::Error| e.to_string();
        let size = std::fs::metadata(path).map_err(io)?.len();
        let largest = self.largest();
        if size > largest as u64 {
            return Err(format!("the file is over {} MB", largest >> 20));
        }
        if self == Self::Model {
            return Mesh::read(path).map(|mesh| Asset::Model(Arc::new(mesh)));
        }
        let data = std::fs::read(path).map_err(io)?;
        Ok(match self {
            Self::Font => Asset::Font(Arc::new(Font::parse(data)?)),
            Self::Drawing => {
                let text = String::from_utf8(data).map_err(|_| "the file is not UTF-8 text")?;
                Asset::Drawing(text.into())
            }
            Self::Picture => Asset::Picture(Arc::new(Picture::decode(&data)?)),
            Self::Model => unreachable!("read above"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting_goes_both_ways() {
        for text in ["", "HELLO", "a \"b\" \\ c", "two\nlines", "\\n", "سلام"] {
            let quoted = quote(text);
            assert!(is_quoted(&quoted), "{quoted}");
            assert_eq!(unquote(&quoted), Some((text.to_owned(), "")));
            let mut quotes = Quotes::default();
            assert!(quoted.chars().all(|c| quotes.next(c)));
            assert!(!quotes.next(','));
        }
        assert_eq!(unquote("\"a\", 5"), Some(("a".into(), ", 5")));
        assert_eq!(unquote("\"a"), None);
        assert_eq!(unquote("a"), None);
    }
}
