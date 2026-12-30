//! As much XML as SVG files use. No entity, link or script is ever followed.

const DEEPEST: usize = 100;
const MOST: usize = 200_000;

#[derive(Debug, Default)]
pub(crate) struct Element {
    /// Without a namespace prefix, like the names of attributes.
    pub name: String,
    pub attributes: Vec<(String, String)>,
    pub children: Vec<Element>,
    pub text: String,
}
impl Element {
    pub fn get(&self, name: &str) -> Option<&str> {
        let found = self.attributes.iter().find(|(key, _)| key == name)?;
        Some(&found.1)
    }
}

fn local(name: &str) -> String {
    name.rsplit(':').next().unwrap_or(name).to_owned()
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let known = rest.find(';').filter(|&end| end < 12).and_then(|end| {
            let c = match &rest[1..end] {
                "lt" => '<',
                "gt" => '>',
                "amp" => '&',
                "quot" => '"',
                "apos" => '\'',
                name => {
                    let code = name.strip_prefix('#')?;
                    let code = match code.strip_prefix('x') {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => code.parse().ok()?,
                    };
                    char::from_u32(code)?
                }
            };
            Some((c, end + 1))
        });
        let (c, skip) = known.unwrap_or(('&', 1));
        out.push(c);
        rest = &rest[skip..];
    }
    out + rest
}

pub(crate) fn parse(text: &str) -> Result<Element, String> {
    let mut stack = vec![Element::default()];
    let mut count = 0;
    let mut rest = text;
    let after = |rest: &str, end: &str| {
        rest.find(end)
            .map(|i| i + end.len())
            .ok_or_else(|| format!("no {end} after a <"))
    };
    while let Some(i) = rest.find('<') {
        let top = stack.last_mut().expect("the root stays");
        top.text += &unescape(&rest[..i]);
        rest = &rest[i..];
        if rest.starts_with("<!--") {
            rest = &rest[after(rest, "-->")?..];
        } else if let Some(data) = rest.strip_prefix("<![CDATA[") {
            let end = after(data, "]]>")?;
            top.text += &data[..end - 3];
            rest = &data[end..];
        } else if rest.starts_with("<?") {
            rest = &rest[after(rest, "?>")?..];
        } else if rest.starts_with("<!") {
            let plain = after(rest, ">")?;
            let end = match rest[..plain].contains('[') {
                true => after(rest, "]")? + after(&rest[after(rest, "]")?..], ">")?,
                false => plain,
            };
            rest = &rest[end..];
        } else if let Some(tail) = rest.strip_prefix("</") {
            let end = after(tail, ">")?;
            let name = local(tail[..end - 1].trim());
            let done = stack.pop().expect("the root stays");
            let Some(parent) = stack.last_mut().filter(|_| done.name == name) else {
                return Err(format!("</{name}> closes nothing"));
            };
            parent.children.push(done);
            rest = &tail[end..];
        } else {
            let (element, open, tail) = tag(&rest[1..])?;
            count += 1;
            if count > MOST {
                return Err(format!("over {MOST} elements"));
            }
            if open {
                if stack.len() > DEEPEST {
                    return Err(format!("elements are nested over {DEEPEST} deep"));
                }
                stack.push(element);
            } else {
                top.children.push(element);
            }
            rest = tail;
        }
    }
    if stack.len() > 1 {
        let open = stack.pop().expect("more than one");
        return Err(format!("<{}> is never closed", open.name));
    }
    let root = stack.pop().expect("the root stays");
    root.children
        .into_iter()
        .next()
        .ok_or_else(|| "there is no element in it".into())
}

/// An opening tag from behind its `<`: the element, whether it stays open, the rest.
fn tag(text: &str) -> Result<(Element, bool, &str), String> {
    let stop = |c: char| c.is_whitespace() || matches!(c, '/' | '>' | '=');
    let end = text.find(stop).ok_or("a tag never ends")?;
    let mut element = Element {
        name: local(&text[..end]),
        ..Element::default()
    };
    if element.name.is_empty() {
        return Err("a < without a name".into());
    }
    let mut rest = &text[end..];
    loop {
        rest = rest.trim_start();
        if let Some(tail) = rest.strip_prefix("/>") {
            return Ok((element, false, tail));
        }
        if let Some(tail) = rest.strip_prefix('>') {
            return Ok((element, true, tail));
        }
        let broken = || format!("<{}> has a broken attribute", element.name);
        let end = rest.find(stop).filter(|&i| i > 0).ok_or_else(broken)?;
        let key = local(&rest[..end]);
        let value = rest[end..].trim_start().strip_prefix('=');
        let value = value.ok_or_else(broken)?.trim_start();
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''));
        let quote = quote.ok_or_else(broken)?;
        let end = value[1..].find(quote).ok_or_else(broken)? + 1;
        element.attributes.push((key, unescape(&value[1..end])));
        rest = &value[end + 1..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_editors_write() {
        let root = parse(
            "\u{feff}<?xml version='1.0'?><!DOCTYPE svg [<!ENTITY ns \"http://x\">]>\n<svg:svg xmlns:svg='&ns;' a=\"1 &lt; &#x32;\"><!-- <no> --><style><![CDATA[.a{fill:red}]]></style><g ><path d='M0'/></g></svg:svg>\n",
        )
        .unwrap();
        assert_eq!((root.name.as_str(), root.get("a")), ("svg", Some("1 < 2")));
        assert_eq!(root.children[0].text, ".a{fill:red}");
        assert_eq!(root.children[1].children[0].get("d"), Some("M0"));
    }

    #[test]
    fn broken_files_say_where() {
        for (text, message) in [
            ("", "no element"),
            ("<svg>", "never closed"),
            ("<svg></g>", "closes nothing"),
            ("<svg a></svg>", "broken attribute"),
            ("<svg", "never ends"),
            ("<!--", "no -->"),
            ("</svg>", "closes nothing"),
        ] {
            assert!(parse(text).unwrap_err().contains(message), "{text}");
        }
        let deep = "<g>".repeat(200);
        assert!(parse(&deep).unwrap_err().contains("nested"));
    }
}
