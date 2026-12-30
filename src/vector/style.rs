//! Presentation of SVG shapes: attributes, `style` and simple style sheets.
use super::{
    stroke::{Cap, Join},
    trace::Numbers,
    xml::Element,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Paint {
    None,
    /// sRGB bytes.
    Color([u8; 3]),
}

#[derive(Debug, Clone)]
pub(crate) struct Style {
    pub fill: Paint,
    pub fill_opacity: f64,
    pub even_odd: bool,
    pub stroke: Paint,
    pub stroke_opacity: f64,
    pub width: f64,
    pub cap: Cap,
    pub join: Join,
    pub miter: f64,
    pub dashes: Vec<f64>,
    pub offset: f64,
    /// Of this element and all around it.
    pub opacity: f64,
    /// The `color` that `currentColor` means.
    pub current: [u8; 3],
    pub visible: bool,
    /// False for `display:none`, which hides the children too.
    pub shown: bool,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            fill: Paint::Color([0; 3]),
            fill_opacity: 1.,
            even_odd: false,
            stroke: Paint::None,
            stroke_opacity: 1.,
            width: 1.,
            cap: Cap::Butt,
            join: Join::Miter(4.),
            miter: 4.,
            dashes: Vec::new(),
            offset: 0.,
            opacity: 1.,
            current: [0; 3],
            visible: true,
            shown: true,
        }
    }
}

/// A selector of one element without its surroundings, and what it sets.
#[derive(Debug)]
struct Rule {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
    values: Vec<(String, String)>,
}

/// Style sheets and gradients of a file, and things to tell about it.
#[derive(Debug, Default)]
pub(crate) struct Sheet {
    rules: Vec<Rule>,
    /// Average colors of gradients by id.
    gradients: Vec<(String, [u8; 3])>,
    pub notes: Vec<String>,
}

/// Properties that change how a shape looks and are not read here.
const LEFT_OUT: &[(&str, &str)] = &[
    ("filter", "filters"),
    ("mask", "masks"),
    ("clip-path", "clipping"),
    ("marker-start", "markers"),
    ("marker-mid", "markers"),
    ("marker-end", "markers"),
];

fn declarations(text: &str) -> Vec<(String, String)> {
    text.split(';')
        .filter_map(|d| d.split_once(':'))
        .map(|(k, v)| {
            let value = v.trim().trim_end_matches("!important").trim();
            (k.trim().to_ascii_lowercase(), value.to_owned())
        })
        .collect()
}

/// A length in user units. Percentages are of `whole`.
pub(crate) fn length(text: &str, whole: f64) -> Option<f64> {
    let mut numbers = Numbers(text);
    let value = numbers.next()?;
    let unit = match numbers.0.trim() {
        "" | "px" => 1.,
        "pt" => 4. / 3.,
        "pc" | "em" | "rem" => 16.,
        "mm" => 96. / 25.4,
        "cm" => 96. / 2.54,
        "in" => 96.,
        "%" => whole / 100.,
        _ => return None,
    };
    Some(value * unit)
}

fn share(text: &str) -> Option<f64> {
    length(text, 1.).map(|x| x.clamp(0., 1.))
}

impl Sheet {
    pub fn note(&mut self, note: impl Into<String>) {
        let note = note.into();
        if !self.notes.contains(&note) {
            self.notes.push(note);
        }
    }
    /// Collect style sheets and gradients anywhere in the file.
    pub fn gather(&mut self, element: &Element) {
        match element.name.as_str() {
            "style" => self.sheet(&element.text),
            "linearGradient" | "radialGradient" => {
                if let Some(id) = element.get("id") {
                    let stops: Vec<[u8; 3]> = element
                        .children
                        .iter()
                        .filter(|e| e.name == "stop")
                        .filter_map(|stop| {
                            let mut color = None;
                            for (key, value) in self.values(stop) {
                                if key == "stop-color" {
                                    color = named(&value);
                                }
                            }
                            color
                        })
                        .collect();
                    if !stops.is_empty() {
                        let sum = |j: usize| stops.iter().map(|s| u32::from(s[j])).sum::<u32>();
                        let n = stops.len() as u32;
                        let color = [0, 1, 2].map(|j| (sum(j) / n) as u8);
                        self.gradients.push((id.into(), color));
                    } else if let Some(other) =
                        element.get("href").and_then(|h| h.strip_prefix('#'))
                        && let Some(&(_, color)) = self.gradients.iter().find(|(k, _)| k == other)
                    {
                        self.gradients.push((id.into(), color));
                    }
                }
            }
            _ => {}
        }
        element.children.iter().for_each(|child| self.gather(child));
    }
    fn sheet(&mut self, text: &str) {
        let mut text = text.to_owned();
        while let Some(from) = text.find("/*") {
            let end = text[from..].find("*/").map_or(text.len(), |i| from + i + 2);
            text.replace_range(from..end, " ");
        }
        for block in text.split('}') {
            let Some((selectors, body)) = block.split_once('{') else {
                continue;
            };
            let values = declarations(body);
            for selector in selectors.split(',') {
                match simple(selector.trim()) {
                    Some((tag, id, classes)) => self.rules.push(Rule {
                        tag,
                        id,
                        classes,
                        values: values.clone(),
                    }),
                    None => self.note("some rules of its style sheet are too complex and left out"),
                }
            }
        }
        // Later rules win among equals, so a stable sort is all that is needed.
        self.rules
            .sort_by_key(|r| (r.id.is_some(), r.classes.len(), r.tag.is_some()));
    }
    /// Everything that is set on one element, the strongest last.
    fn values(&self, element: &Element) -> Vec<(String, String)> {
        let mut out: Vec<_> = element.attributes.clone();
        let classes: Vec<&str> = element
            .get("class")
            .unwrap_or("")
            .split_whitespace()
            .collect();
        for rule in &self.rules {
            let tag = rule.tag.as_ref().is_none_or(|t| *t == element.name);
            let id = rule.id.is_none() || rule.id.as_deref() == element.get("id");
            if tag && id && rule.classes.iter().all(|c| classes.contains(&c.as_str())) {
                out.extend(rule.values.iter().cloned());
            }
        }
        out.extend(element.get("style").map(declarations).unwrap_or_default());
        out
    }
    /// The style of an element inside `parent`. `diagonal` is what a share of a length means.
    pub fn style(&mut self, element: &Element, parent: &Style, diagonal: f64) -> Style {
        let mut style = parent.clone();
        let values = self.values(element);
        if let Some(color) = values
            .iter()
            .rfind(|(k, _)| k == "color")
            .and_then(|(_, v)| named(v))
        {
            style.current = color;
        }
        for (key, value) in &values {
            let value = value.as_str();
            if value == "inherit" {
                continue;
            }
            let long = |old: f64| length(value, diagonal).unwrap_or(old);
            match key.as_str() {
                "fill" => style.fill = self.paint(value, &style).unwrap_or(style.fill),
                "stroke" => style.stroke = self.paint(value, &style).unwrap_or(style.stroke),
                "fill-opacity" => style.fill_opacity = share(value).unwrap_or(1.),
                "stroke-opacity" => style.stroke_opacity = share(value).unwrap_or(1.),
                "opacity" => {
                    style.opacity = parent.opacity * share(value).unwrap_or(1.);
                }
                "fill-rule" => style.even_odd = value == "evenodd",
                "stroke-width" => style.width = long(style.width).max(0.),
                "stroke-linecap" => {
                    style.cap = match value {
                        "round" => Cap::Round,
                        "square" => Cap::Square,
                        _ => Cap::Butt,
                    }
                }
                "stroke-linejoin" => {
                    style.join = match value {
                        "round" => Join::Round,
                        "bevel" => Join::Bevel,
                        _ => Join::Miter(4.),
                    }
                }
                "stroke-miterlimit" => style.miter = long(style.miter),
                "stroke-dasharray" => {
                    style.dashes = value
                        .split([',', ' '])
                        .filter(|s| !s.is_empty())
                        .filter_map(|s| length(s, diagonal))
                        .collect();
                }
                "stroke-dashoffset" => style.offset = long(style.offset),
                "visibility" => style.visible = value == "visible",
                "display" => style.shown = value != "none",
                _ => {
                    if value != "none"
                        && let Some((_, what)) = LEFT_OUT.iter().find(|(k, _)| k == key)
                    {
                        self.note(format!(
                            "{what} are left out, so the shapes are drawn whole"
                        ));
                    }
                }
            }
        }
        if let Join::Miter(limit) = &mut style.join {
            *limit = style.miter;
        }
        style
    }
    fn paint(&mut self, value: &str, style: &Style) -> Option<Paint> {
        match value {
            "none" | "transparent" => return Some(Paint::None),
            "currentColor" | "currentcolor" => return Some(Paint::Color(style.current)),
            _ => {}
        }
        if let Some(link) = value.strip_prefix("url(") {
            let (id, fallback) = link.split_once(')')?;
            let id = id.trim_matches(['"', '\'', ' ']).strip_prefix('#');
            let found = self.gradients.iter().find(|(k, _)| Some(k.as_str()) == id);
            if let Some(&(_, color)) = found {
                self.note("gradients are painted in their average color");
                return Some(Paint::Color(color));
            }
            if !fallback.trim().is_empty() {
                return self.paint(fallback.trim(), style);
            }
            self.note("patterns are painted in gray");
            return Some(Paint::Color([128; 3]));
        }
        let color = named(value);
        if color.is_none() {
            self.note(format!("unknown color {value}"));
        }
        color.map(Paint::Color)
    }
}

type Simple = (Option<String>, Option<String>, Vec<String>);
/// `tag`, `.class`, `#id` or a combination, for one element.
fn simple(selector: &str) -> Option<Simple> {
    let plain = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '#' | '*');
    if selector.is_empty() || !selector.chars().all(plain) {
        return None;
    }
    let mut out: Simple = Default::default();
    let mut rest = selector;
    while !rest.is_empty() {
        let end = rest[1..].find(['.', '#']).map_or(rest.len(), |i| i + 1);
        let (part, tail) = rest.split_at(end);
        match part.as_bytes()[0] {
            b'.' => out.2.push(part[1..].into()),
            b'#' => out.1 = Some(part[1..].into()),
            b'*' => {}
            _ => out.0 = Some(part.into()),
        }
        rest = tail;
    }
    Some(out)
}

/// `#rgb`, `#rrggbb`, `rgb(...)` or a name of the CSS list. Opacity in a color is dropped.
fn named(value: &str) -> Option<[u8; 3]> {
    let value = value.trim().to_ascii_lowercase();
    if let Some(hex) = value.strip_prefix('#') {
        let digits: Vec<u8> = hex
            .chars()
            .map(|c| c.to_digit(16).map(|d| d as u8))
            .collect::<Option<_>>()?;
        return match digits.as_slice() {
            [r, g, b] | [r, g, b, _] => Some([r * 17, g * 17, b * 17]),
            [a, b, c, d, e, f, ..] if matches!(digits.len(), 6 | 8) => {
                Some([a * 16 + b, c * 16 + d, e * 16 + f])
            }
            _ => None,
        };
    }
    let call = value
        .strip_prefix("rgba(")
        .or_else(|| value.strip_prefix("rgb("));
    if let Some(body) = call.and_then(|v| v.strip_suffix(')')) {
        let mut parts = body
            .split([',', ' ', '/'])
            .filter(|s| !s.is_empty())
            .map(|s| length(s, 255.).map(|x| x.round().clamp(0., 255.) as u8));
        return Some([parts.next()??, parts.next()??, parts.next()??]);
    }
    NAMES
        .split_ascii_whitespace()
        .find_map(|entry| entry.strip_prefix(value.as_str())?.strip_prefix('='))
        .and_then(|hex| named(&format!("#{hex}")))
}

const NAMES: &str = "aliceblue=f0f8ff antiquewhite=faebd7 aqua=00ffff aquamarine=7fffd4 \
azure=f0ffff beige=f5f5dc bisque=ffe4c4 black=000000 blanchedalmond=ffebcd blue=0000ff \
blueviolet=8a2be2 brown=a52a2a burlywood=deb887 cadetblue=5f9ea0 chartreuse=7fff00 \
chocolate=d2691e coral=ff7f50 cornflowerblue=6495ed cornsilk=fff8dc crimson=dc143c \
cyan=00ffff darkblue=00008b darkcyan=008b8b darkgoldenrod=b8860b darkgray=a9a9a9 \
darkgreen=006400 darkgrey=a9a9a9 darkkhaki=bdb76b darkmagenta=8b008b darkolivegreen=556b2f \
darkorange=ff8c00 darkorchid=9932cc darkred=8b0000 darksalmon=e9967a darkseagreen=8fbc8f \
darkslateblue=483d8b darkslategray=2f4f4f darkslategrey=2f4f4f darkturquoise=00ced1 \
darkviolet=9400d3 deeppink=ff1493 deepskyblue=00bfff dimgray=696969 dimgrey=696969 \
dodgerblue=1e90ff firebrick=b22222 floralwhite=fffaf0 forestgreen=228b22 fuchsia=ff00ff \
gainsboro=dcdcdc ghostwhite=f8f8ff gold=ffd700 goldenrod=daa520 gray=808080 green=008000 \
greenyellow=adff2f grey=808080 honeydew=f0fff0 hotpink=ff69b4 indianred=cd5c5c \
indigo=4b0082 ivory=fffff0 khaki=f0e68c lavender=e6e6fa lavenderblush=fff0f5 \
lawngreen=7cfc00 lemonchiffon=fffacd lightblue=add8e6 lightcoral=f08080 lightcyan=e0ffff \
lightgoldenrodyellow=fafad2 lightgray=d3d3d3 lightgreen=90ee90 lightgrey=d3d3d3 \
lightpink=ffb6c1 lightsalmon=ffa07a lightseagreen=20b2aa lightskyblue=87cefa \
lightslategray=778899 lightslategrey=778899 lightsteelblue=b0c4de lightyellow=ffffe0 \
lime=00ff00 limegreen=32cd32 linen=faf0e6 magenta=ff00ff maroon=800000 \
mediumaquamarine=66cdaa mediumblue=0000cd mediumorchid=ba55d3 mediumpurple=9370db \
mediumseagreen=3cb371 mediumslateblue=7b68ee mediumspringgreen=00fa9a \
mediumturquoise=48d1cc mediumvioletred=c71585 midnightblue=191970 mintcream=f5fffa \
mistyrose=ffe4e1 moccasin=ffe4b5 navajowhite=ffdead navy=000080 oldlace=fdf5e6 olive=808000 \
olivedrab=6b8e23 orange=ffa500 orangered=ff4500 orchid=da70d6 palegoldenrod=eee8aa \
palegreen=98fb98 paleturquoise=afeeee palevioletred=db7093 papayawhip=ffefd5 \
peachpuff=ffdab9 peru=cd853f pink=ffc0cb plum=dda0dd powderblue=b0e0e6 purple=800080 \
rebeccapurple=663399 red=ff0000 rosybrown=bc8f8f royalblue=4169e1 saddlebrown=8b4513 \
salmon=fa8072 sandybrown=f4a460 seagreen=2e8b57 seashell=fff5ee sienna=a0522d silver=c0c0c0 \
skyblue=87ceeb slateblue=6a5acd slategray=708090 slategrey=708090 snow=fffafa \
springgreen=00ff7f steelblue=4682b4 tan=d2b48c teal=008080 thistle=d8bfd8 tomato=ff6347 \
turquoise=40e0d0 violet=ee82ee wheat=f5deb3 white=ffffff whitesmoke=f5f5f5 yellow=ffff00 \
yellowgreen=9acd32";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_in_every_way_of_writing() {
        for (text, color) in [
            ("#f80", [255, 136, 0]),
            ("#FF8800", [255, 136, 0]),
            ("#ff880080", [255, 136, 0]),
            ("rgb(255, 136,0)", [255, 136, 0]),
            ("rgb(100% 0% 60%)", [255, 0, 153]),
            ("red", [255, 0, 0]),
            ("Blue", [0, 0, 255]),
            ("yellowgreen", [154, 205, 50]),
        ] {
            assert_eq!(named(text), Some(color), "{text}");
        }
        for text in ["", "re", "#12", "rgb(1,2)", "hsl(1,2,3)"] {
            assert_eq!(named(text), None, "{text}");
        }
    }

    #[test]
    fn the_stronger_rule_wins() {
        let file = super::super::xml::parse(
            "<svg><style>#x{fill:red} .a.b{fill:lime} .a{fill:blue} path{fill:gold} g .a{fill:pink}</style><path class='b a' fill='#111'/><path id='x' class='a'/><path/><path class='a' style='fill:white'/></svg>",
        )
        .unwrap();
        let mut sheet = Sheet::default();
        sheet.gather(&file);
        assert!(sheet.notes[0].contains("too complex"));
        let fills: Vec<_> = file.children[1..]
            .iter()
            .map(|e| sheet.style(e, &Style::default(), 1.).fill)
            .collect();
        let expected = ["lime", "red", "gold", "white"].map(|c| Paint::Color(named(c).unwrap()));
        assert_eq!(fills, expected);
    }
}
