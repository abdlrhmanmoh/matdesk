//! Just enough JSON to read the header of a glTF file.
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Json>),
    Map(BTreeMap<String, Json>),
}
static NOTHING: Json = Json::Null;

impl Json {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut reader = Reader {
            text: text.as_bytes(),
            at: 0,
        };
        let value = reader.value(0)?;
        reader.space();
        match reader.at == reader.text.len() {
            true => Ok(value),
            false => Err(reader.wrong()),
        }
    }
    /// A member, or null.
    pub fn get(&self, key: &str) -> &Json {
        match self {
            Self::Map(map) => map.get(key).unwrap_or(&NOTHING),
            _ => &NOTHING,
        }
    }
    pub fn at(&self, i: usize) -> &Json {
        self.list().get(i).unwrap_or(&NOTHING)
    }
    pub fn list(&self) -> &[Json] {
        match self {
            Self::List(list) => list,
            _ => &[],
        }
    }
    pub fn number(&self) -> Option<f64> {
        match self {
            Self::Number(n) => Some(*n),
            _ => None,
        }
    }
    pub fn index(&self) -> Option<usize> {
        self.number()
            .filter(|n| n.fract() == 0. && (0. ..1e15).contains(n))
            .map(|n| n as usize)
    }
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }
    /// Exactly `N` numbers.
    pub fn numbers<const N: usize>(&self) -> Option<[f64; N]> {
        let numbers: Option<Vec<_>> = self.list().iter().map(Self::number).collect();
        numbers?.try_into().ok()
    }
}

struct Reader<'a> {
    text: &'a [u8],
    at: usize,
}
impl Reader<'_> {
    fn wrong(&self) -> String {
        format!("the header is not valid JSON at byte {}", self.at)
    }
    fn space(&mut self) {
        while self.text.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
    }
    fn eat(&mut self, word: &str) -> bool {
        let found = self.text[self.at..].starts_with(word.as_bytes());
        self.at += if found { word.len() } else { 0 };
        found
    }
    fn value(&mut self, depth: usize) -> Result<Json, String> {
        if depth > 64 {
            return Err(self.wrong());
        }
        self.space();
        match self.text.get(self.at) {
            Some(b'{') => {
                self.at += 1;
                let mut map = BTreeMap::new();
                self.space();
                if self.eat("}") {
                    return Ok(Json::Map(map));
                }
                loop {
                    self.space();
                    let key = self.string()?;
                    self.space();
                    if !self.eat(":") {
                        return Err(self.wrong());
                    }
                    map.insert(key, self.value(depth + 1)?);
                    self.space();
                    if self.eat("}") {
                        return Ok(Json::Map(map));
                    }
                    if !self.eat(",") {
                        return Err(self.wrong());
                    }
                }
            }
            Some(b'[') => {
                self.at += 1;
                let mut list = Vec::new();
                self.space();
                if self.eat("]") {
                    return Ok(Json::List(list));
                }
                loop {
                    list.push(self.value(depth + 1)?);
                    self.space();
                    if self.eat("]") {
                        return Ok(Json::List(list));
                    }
                    if !self.eat(",") {
                        return Err(self.wrong());
                    }
                }
            }
            Some(b'"') => self.string().map(Json::Text),
            _ if self.eat("true") => Ok(Json::Bool(true)),
            _ if self.eat("false") => Ok(Json::Bool(false)),
            _ if self.eat("null") => Ok(Json::Null),
            _ => {
                let rest = &self.text[self.at..];
                let part = |c: &u8| c.is_ascii_digit() || b"+-.eE".contains(c);
                let end = rest.iter().position(|c| !part(c)).unwrap_or(rest.len());
                let number = std::str::from_utf8(&rest[..end]).ok();
                let number = number.and_then(|n| n.parse::<f64>().ok());
                let number = number.filter(|n| n.is_finite()).ok_or(self.wrong())?;
                self.at += end;
                Ok(Json::Number(number))
            }
        }
    }
    fn string(&mut self) -> Result<String, String> {
        if !self.eat("\"") {
            return Err(self.wrong());
        }
        let mut out = Vec::new();
        loop {
            let c = *self.text.get(self.at).ok_or(self.wrong())?;
            self.at += 1;
            match c {
                b'"' => return String::from_utf8(out).map_err(|_| self.wrong()),
                b'\\' => {
                    let c = *self.text.get(self.at).ok_or(self.wrong())?;
                    self.at += 1;
                    let plain = match c {
                        b'n' => '\n',
                        b't' => '\t',
                        b'r' => '\r',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'u' => {
                            let mut code = self.unit()?;
                            if (0xd800..0xdc00).contains(&code) && self.eat("\\u") {
                                let low = self.unit()?;
                                code = 0x10000
                                    + ((code - 0xd800) << 10)
                                    + (low.wrapping_sub(0xdc00) & 0x3ff);
                            }
                            char::from_u32(code).unwrap_or('\u{fffd}')
                        }
                        c => char::from(c),
                    };
                    out.extend(plain.encode_utf8(&mut [0; 4]).bytes());
                }
                c => out.push(c),
            }
        }
    }
    fn unit(&mut self) -> Result<u32, String> {
        let digits = self.text.get(self.at..self.at + 4);
        let digits = digits.and_then(|d| std::str::from_utf8(d).ok());
        let code = digits.and_then(|d| u32::from_str_radix(d, 16).ok());
        self.at += 4;
        code.ok_or_else(|| self.wrong())
    }
}

#[cfg(test)]
mod tests {
    use super::Json;

    #[test]
    fn reads_what_exporters_write() {
        let json = Json::parse(r#" {"a":[1,-2.5e1,true,null],"b":{"c":"\u0633\"\ud83d\ude00"}} "#)
            .unwrap();
        assert_eq!(json.get("a").at(1).number(), Some(-25.));
        assert_eq!(json.get("b").get("c").text(), Some("س\"😀"));
        assert_eq!(json.get("x").get("y").at(3), &Json::Null);
        for bad in [
            "", "{", "[1,", "{\"a\"}", "[1]x", "\"", "\"\\u12", "nan", "[\"\\",
        ] {
            assert!(Json::parse(bad).is_err(), "{bad}");
        }
        assert!(Json::parse(&"[".repeat(9999)).is_err());
    }
}
