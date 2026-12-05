//! A small JSON reader and writer that keeps key order and the int/float
//! difference, so that reports print numbers the same way as the original.

/// One JSON value. Objects keep their key order.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    /// An integer, kept as its decimal text (no size limit).
    Int(String),
    Float(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

impl Json {
    /// Return the value of a key in an object.
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    /// Return the number as f64. Booleans are not numbers.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Int(text) => text.parse::<f64>().ok(),
            Json::Float(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&Vec<Json>> {
        match self {
            Json::Arr(items) => Some(items),
            _ => None,
        }
    }

    pub fn is_object(&self) -> bool {
        matches!(self, Json::Obj(_))
    }

    /// Truth value with the same rules as Python.
    pub fn truthy(&self) -> bool {
        match self {
            Json::Null => false,
            Json::Bool(b) => *b,
            Json::Int(text) => text != "0",
            Json::Float(v) => *v != 0.0,
            Json::Str(s) => !s.is_empty(),
            Json::Arr(items) => !items.is_empty(),
            Json::Obj(pairs) => !pairs.is_empty(),
        }
    }

    /// The text that Python str() gives for this value.
    pub fn py_str(&self) -> String {
        match self {
            Json::Str(s) => s.clone(),
            _ => self.py_repr(),
        }
    }

    /// The text that Python repr() gives for this value.
    pub fn py_repr(&self) -> String {
        match self {
            Json::Null => "None".to_string(),
            Json::Bool(true) => "True".to_string(),
            Json::Bool(false) => "False".to_string(),
            Json::Int(text) => text.clone(),
            Json::Float(v) => py_float(*v),
            Json::Str(s) => py_repr_str(s),
            Json::Arr(items) => {
                let parts: Vec<String> = items.iter().map(|v| v.py_repr()).collect();
                format!("[{}]", parts.join(", "))
            }
            Json::Obj(pairs) => {
                let parts: Vec<String> = pairs
                    .iter()
                    .map(|(k, v)| format!("{}: {}", py_repr_str(k), v.py_repr()))
                    .collect();
                format!("{{{}}}", parts.join(", "))
            }
        }
    }

    /// Write the value as Python json.dumps(value, indent=2) does.
    pub fn dump(&self) -> String {
        let mut out = String::new();
        self.dump_into(&mut out, 0);
        out
    }

    fn dump_into(&self, out: &mut String, level: usize) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(true) => out.push_str("true"),
            Json::Bool(false) => out.push_str("false"),
            Json::Int(text) => out.push_str(text),
            Json::Float(v) => out.push_str(&json_float(*v)),
            Json::Str(s) => out.push_str(&json_str(s)),
            Json::Arr(items) => {
                if items.is_empty() {
                    out.push_str("[]");
                    return;
                }
                out.push('[');
                for (n, item) in items.iter().enumerate() {
                    if n > 0 {
                        out.push(',');
                    }
                    out.push('\n');
                    out.push_str(&"  ".repeat(level + 1));
                    item.dump_into(out, level + 1);
                }
                out.push('\n');
                out.push_str(&"  ".repeat(level));
                out.push(']');
            }
            Json::Obj(pairs) => {
                if pairs.is_empty() {
                    out.push_str("{}");
                    return;
                }
                out.push('{');
                for (n, (key, value)) in pairs.iter().enumerate() {
                    if n > 0 {
                        out.push(',');
                    }
                    out.push('\n');
                    out.push_str(&"  ".repeat(level + 1));
                    out.push_str(&json_str(key));
                    out.push_str(": ");
                    value.dump_into(out, level + 1);
                }
                out.push('\n');
                out.push_str(&"  ".repeat(level));
                out.push('}');
            }
        }
    }
}

/// Python repr() of a float: shortest text that reads back to the same value.
pub fn py_float(v: f64) -> String {
    if v.is_nan() {
        return "nan".to_string();
    }
    if v.is_infinite() {
        return if v > 0.0 { "inf".to_string() } else { "-inf".to_string() };
    }
    // Debug output is the shortest round-trip text, with ".0" on whole numbers.
    let text = format!("{:?}", v);
    match text.find('e') {
        None => text,
        Some(pos) => {
            let mantissa = &text[..pos];
            let exp = &text[pos + 1..];
            let (sign, digits) = if let Some(rest) = exp.strip_prefix('-') {
                ("-", rest)
            } else {
                ("+", exp)
            };
            let digits = if digits.len() < 2 {
                format!("0{}", digits)
            } else {
                digits.to_string()
            };
            format!("{}e{}{}", mantissa, sign, digits)
        }
    }
}

fn json_float(v: f64) -> String {
    if v.is_nan() {
        "NaN".to_string()
    } else if v.is_infinite() {
        if v > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        }
    } else {
        py_float(v)
    }
}

/// A JSON string with only ASCII characters, as Python json.dumps writes it.
pub fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            ' '..='~' => out.push(c),
            _ => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units).iter() {
                    out.push_str(&format!("\\u{:04x}", unit));
                }
            }
        }
    }
    out.push('"');
    out
}

/// Python repr() of a string.
pub fn py_repr_str(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(quote);
    for c in s.chars() {
        if c == quote || c == '\\' {
            out.push('\\');
            out.push(c);
        } else if c == '\n' {
            out.push_str("\\n");
        } else if c == '\r' {
            out.push_str("\\r");
        } else if c == '\t' {
            out.push_str("\\t");
        } else if c == ' ' || !(c.is_control() || c.is_whitespace()) {
            out.push(c);
        } else {
            let n = c as u32;
            if n <= 0xff {
                out.push_str(&format!("\\x{:02x}", n));
            } else if n <= 0xffff {
                out.push_str(&format!("\\u{:04x}", n));
            } else {
                out.push_str(&format!("\\U{:08x}", n));
            }
        }
    }
    out.push(quote);
    out
}

/// Parse a JSON text. The error text gives the line and column.
pub fn parse(text: &str) -> Result<Json, String> {
    let mut p = Parser {
        chars: text.chars().collect(),
        pos: 0,
    };
    p.skip_ws();
    let value = p.value()?;
    p.skip_ws();
    if p.pos < p.chars.len() {
        return Err(p.err("Extra data"));
    }
    Ok(value)
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn err(&self, what: &str) -> String {
        let mut line = 1;
        let mut col = 1;
        for c in self.chars.iter().take(self.pos) {
            if *c == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }
        format!("{}: line {} column {} (char {})", what, line, col, self.pos)
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c == ' ' || c == '\t' || c == '\n' || c == '\r' {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn word(&mut self, w: &str) -> bool {
        let n = w.chars().count();
        if self.pos + n > self.chars.len() {
            return false;
        }
        let found: String = self.chars[self.pos..self.pos + n].iter().collect();
        if found == w {
            self.pos += n;
            true
        } else {
            false
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        match self.peek() {
            Some('{') => self.object(),
            Some('[') => self.array(),
            Some('"') => Ok(Json::Str(self.string()?)),
            Some(c) if c == '-' || c.is_ascii_digit() => self.number(),
            Some(_) => {
                if self.word("null") {
                    Ok(Json::Null)
                } else if self.word("true") {
                    Ok(Json::Bool(true))
                } else if self.word("false") {
                    Ok(Json::Bool(false))
                } else if self.word("NaN") {
                    Ok(Json::Float(f64::NAN))
                } else if self.word("Infinity") {
                    Ok(Json::Float(f64::INFINITY))
                } else {
                    Err(self.err("Expecting value"))
                }
            }
            None => Err(self.err("Expecting value")),
        }
    }

    fn object(&mut self) -> Result<Json, String> {
        self.pos += 1; // skip '{'
        let mut pairs: Vec<(String, Json)> = Vec::new();
        self.skip_ws();
        if self.peek() == Some('}') {
            self.pos += 1;
            return Ok(Json::Obj(pairs));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some('"') {
                return Err(self.err("Expecting property name enclosed in double quotes"));
            }
            let key = self.string()?;
            self.skip_ws();
            if self.peek() != Some(':') {
                return Err(self.err("Expecting ':' delimiter"));
            }
            self.pos += 1;
            self.skip_ws();
            let value = self.value()?;
            // A repeated key keeps its first place and takes the last value.
            match pairs.iter().position(|(k, _)| *k == key) {
                Some(i) => pairs[i].1 = value,
                None => pairs.push((key, value)),
            }
            self.skip_ws();
            match self.peek() {
                Some(',') => self.pos += 1,
                Some('}') => {
                    self.pos += 1;
                    return Ok(Json::Obj(pairs));
                }
                _ => return Err(self.err("Expecting ',' delimiter")),
            }
        }
    }

    fn array(&mut self) -> Result<Json, String> {
        self.pos += 1; // skip '['
        let mut items: Vec<Json> = Vec::new();
        self.skip_ws();
        if self.peek() == Some(']') {
            self.pos += 1;
            return Ok(Json::Arr(items));
        }
        loop {
            self.skip_ws();
            items.push(self.value()?);
            self.skip_ws();
            match self.peek() {
                Some(',') => self.pos += 1,
                Some(']') => {
                    self.pos += 1;
                    return Ok(Json::Arr(items));
                }
                _ => return Err(self.err("Expecting ',' delimiter")),
            }
        }
    }

    fn hex4(&mut self) -> Result<u32, String> {
        if self.pos + 4 > self.chars.len() {
            return Err(self.err("Invalid \\uXXXX escape"));
        }
        let mut n: u32 = 0;
        for k in 0..4 {
            match self.chars[self.pos + k].to_digit(16) {
                Some(d) => n = n * 16 + d,
                None => return Err(self.err("Invalid \\uXXXX escape")),
            }
        }
        self.pos += 4;
        Ok(n)
    }

    fn string(&mut self) -> Result<String, String> {
        self.pos += 1; // skip the opening quote
        let mut out = String::new();
        loop {
            let c = match self.peek() {
                Some(c) => c,
                None => return Err(self.err("Unterminated string starting at")),
            };
            self.pos += 1;
            if c == '"' {
                return Ok(out);
            }
            if (c as u32) < 0x20 {
                self.pos -= 1;
                return Err(self.err("Invalid control character at"));
            }
            if c != '\\' {
                out.push(c);
                continue;
            }
            let e = match self.peek() {
                Some(e) => e,
                None => return Err(self.err("Unterminated string starting at")),
            };
            self.pos += 1;
            match e {
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                '/' => out.push('/'),
                'b' => out.push('\u{8}'),
                'f' => out.push('\u{c}'),
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let first = self.hex4()?;
                    let mut code = first;
                    // Join a surrogate pair into one character.
                    if (0xd800..0xdc00).contains(&first)
                        && self.peek() == Some('\\')
                        && self.chars.get(self.pos + 1) == Some(&'u')
                    {
                        let save = self.pos;
                        self.pos += 2;
                        let second = self.hex4()?;
                        if (0xdc00..0xe000).contains(&second) {
                            code = 0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00);
                        } else {
                            self.pos = save;
                        }
                    }
                    out.push(char::from_u32(code).unwrap_or('\u{fffd}'));
                }
                _ => {
                    self.pos -= 2;
                    return Err(self.err("Invalid \\escape"));
                }
            }
        }
    }

    fn number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.peek() == Some('-') {
            self.pos += 1;
            if self.word("Infinity") {
                return Ok(Json::Float(f64::NEG_INFINITY));
            }
        }
        match self.peek() {
            Some('0') => self.pos += 1,
            Some(c) if c.is_ascii_digit() => {
                while self.peek().map_or(false, |c| c.is_ascii_digit()) {
                    self.pos += 1;
                }
            }
            _ => {
                self.pos = start;
                return Err(self.err("Expecting value"));
            }
        }
        let mut is_float = false;
        // A fraction needs a digit after the dot.
        if self.peek() == Some('.')
            && self.chars.get(self.pos + 1).map_or(false, |c| c.is_ascii_digit())
        {
            is_float = true;
            self.pos += 1;
            while self.peek().map_or(false, |c| c.is_ascii_digit()) {
                self.pos += 1;
            }
        }
        if self.peek() == Some('e') || self.peek() == Some('E') {
            let save = self.pos;
            self.pos += 1;
            if self.peek() == Some('+') || self.peek() == Some('-') {
                self.pos += 1;
            }
            if self.peek().map_or(false, |c| c.is_ascii_digit()) {
                is_float = true;
                while self.peek().map_or(false, |c| c.is_ascii_digit()) {
                    self.pos += 1;
                }
            } else {
                self.pos = save;
            }
        }
        let text: String = self.chars[start..self.pos].iter().collect();
        if is_float {
            match text.parse::<f64>() {
                Ok(v) => Ok(Json::Float(v)),
                Err(_) => Err(self.err("Expecting value")),
            }
        } else if text == "-0" {
            Ok(Json::Int("0".to_string()))
        } else {
            Ok(Json::Int(text))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_keeps_order_and_number_kinds() {
        let v = parse("{\"b\": 2, \"a\": 2.0, \"c\": [true, null]}").unwrap();
        match &v {
            Json::Obj(pairs) => {
                let keys: Vec<&str> = pairs.iter().map(|(k, _)| k.as_str()).collect();
                assert_eq!(keys, vec!["b", "a", "c"]);
            }
            _ => panic!("not an object"),
        }
        assert_eq!(v.get("b").unwrap().py_str(), "2");
        assert_eq!(v.get("a").unwrap().py_str(), "2.0");
        assert_eq!(v.get("c").unwrap().py_repr(), "[True, None]");
    }

    #[test]
    fn parse_errors() {
        assert!(parse("").is_err());
        assert!(parse("{not json").is_err());
        assert!(parse("[1, 2").is_err());
        assert!(parse("\"a\\qb\"").is_err());
        assert!(parse("1 2").is_err());
    }

    #[test]
    fn float_text_matches_python() {
        assert_eq!(py_float(2.0), "2.0");
        assert_eq!(py_float(1.95), "1.95");
        assert_eq!(py_float(1e16), "1e+16");
        assert_eq!(py_float(1.5e-5), "1.5e-05");
        assert_eq!(py_float(0.0001), "0.0001");
    }

    #[test]
    fn string_escapes_match_python() {
        assert_eq!(json_str("\u{c9}\"x"), "\"\\u00c9\\\"x\"");
        assert_eq!(py_repr_str("it's \"x\"\ttab"), "'it\\'s \"x\"\\ttab'");
        assert_eq!(py_repr_str("it's"), "\"it's\"");
        assert_eq!(parse("\"\\ud83d\\ude00\"").unwrap(), Json::Str("\u{1f600}".to_string()));
    }

    #[test]
    fn dump_matches_python_indent() {
        let v = parse("{\"a\": [], \"b\": {}, \"c\": [1, \"x\"]}").unwrap();
        assert_eq!(v.dump(), "{\n  \"a\": [],\n  \"b\": {},\n  \"c\": [\n    1,\n    \"x\"\n  ]\n}");
    }
}
