//! A small JSON reader and writer that behaves like Python's `json` module where it matters here:
//! a key repeated in one object is an error, NaN / Infinity are read (as numbers that are not whole),
//! whole numbers and other numbers are told apart, and the writer is `json.dumps(ensure_ascii=False, indent=1)`.
//! Python の json と同じ動きの小さな読み書き。同じキーの繰り返しは誤り、整数と小数は別、書き出しは indent=1。
//!
//! 目次: Value / 読む(Parser) / 書く(dumps)

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    /// a whole number (Python int)
    Int(i128),
    /// any other number (Python float; a whole number too big for i128 is kept here, so it is never taken as a count)
    Float(f64),
    Str(String),
    Arr(Vec<Value>),
    Obj(Vec<(String, Value)>),
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Obj(v) => v.iter().find(|(k, _)| k == key).map(|(_, x)| x),
            _ => None,
        }
    }
    pub fn is_obj(&self) -> bool {
        matches!(self, Value::Obj(_))
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_arr(&self) -> Option<&Vec<Value>> {
        match self {
            Value::Arr(a) => Some(a),
            _ => None,
        }
    }
    /// Python truthiness (for `bool(x)`)
    pub fn truthy(&self) -> bool {
        match self {
            Value::Null => false,
            Value::Bool(b) => *b,
            Value::Int(i) => *i != 0,
            Value::Float(f) => *f != 0.0,
            Value::Str(s) => !s.is_empty(),
            Value::Arr(a) => !a.is_empty(),
            Value::Obj(o) => !o.is_empty(),
        }
    }
    /// `isinstance(v, int) and not bool and v >= 0`
    pub fn as_count(&self) -> Option<i128> {
        match self {
            Value::Int(i) if *i >= 0 => Some(*i),
            _ => None,
        }
    }
    /// `isinstance(v, int) and not bool`
    pub fn as_int(&self) -> Option<i128> {
        match self {
            Value::Int(i) => Some(*i),
            _ => None,
        }
    }
}

/// Short builders, for tests and for writing the output
pub fn obj(items: Vec<(&str, Value)>) -> Value {
    Value::Obj(items.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}
pub fn s(x: &str) -> Value {
    Value::Str(x.to_string())
}
pub fn n(x: i128) -> Value {
    Value::Int(x)
}

// ── 読む ──────────────────────────────────────────────
/// What went wrong, named like the Python exception (shown in "cannot read JSON ...: <name>")
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseFail {
    Decode,
    Recursion,
    Repeated,
}

impl ParseFail {
    pub fn name(self) -> &'static str {
        match self {
            ParseFail::Decode => "JSONDecodeError",
            ParseFail::Recursion => "RecursionError",
            ParseFail::Repeated => "ValueError",
        }
    }
}

const MAX_DEPTH: usize = 800;

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
    lossy: bool,
}

/// Parse a JSON text. The flag says that a text had a lone surrogate (`"\ud800"`): Python keeps it and fails when it
/// writes the text as UTF-8; here the text is kept with U+FFFD and the caller must refuse to write.
/// JSON の文章を読む。真偽値は、孤立したサロゲート(`"\ud800"`)があったことを示す(書く時に断る)。
pub fn parse(text: &str) -> Result<(Value, bool), ParseFail> {
    let mut p = Parser {
        b: text.as_bytes(),
        i: 0,
        lossy: false,
    };
    p.ws();
    let v = p.value(0)?;
    p.ws();
    if p.i != p.b.len() {
        return Err(ParseFail::Decode);
    }
    Ok((v, p.lossy))
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }
    fn eat(&mut self, lit: &str) -> bool {
        if self.b[self.i..].starts_with(lit.as_bytes()) {
            self.i += lit.len();
            true
        } else {
            false
        }
    }
    fn value(&mut self, depth: usize) -> Result<Value, ParseFail> {
        let Some(&c) = self.b.get(self.i) else { return Err(ParseFail::Decode) };
        match c {
            b'"' => Ok(Value::Str(self.string()?)),
            b'{' => {
                if depth >= MAX_DEPTH {
                    return Err(ParseFail::Recursion);
                }
                self.i += 1;
                let mut items: Vec<(String, Value)> = Vec::new();
                self.ws();
                if self.b.get(self.i) == Some(&b'}') {
                    self.i += 1;
                    return Ok(Value::Obj(items));
                }
                loop {
                    self.ws();
                    if self.b.get(self.i) != Some(&b'"') {
                        return Err(ParseFail::Decode);
                    }
                    let k = self.string()?;
                    self.ws();
                    if self.b.get(self.i) != Some(&b':') {
                        return Err(ParseFail::Decode);
                    }
                    self.i += 1;
                    self.ws();
                    let v = self.value(depth + 1)?;
                    if items.iter().any(|(x, _)| *x == k) {
                        return Err(ParseFail::Repeated);
                    }
                    items.push((k, v));
                    self.ws();
                    match self.b.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            return Ok(Value::Obj(items));
                        }
                        _ => return Err(ParseFail::Decode),
                    }
                }
            }
            b'[' => {
                if depth >= MAX_DEPTH {
                    return Err(ParseFail::Recursion);
                }
                self.i += 1;
                let mut items = Vec::new();
                self.ws();
                if self.b.get(self.i) == Some(&b']') {
                    self.i += 1;
                    return Ok(Value::Arr(items));
                }
                loop {
                    self.ws();
                    items.push(self.value(depth + 1)?);
                    self.ws();
                    match self.b.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            return Ok(Value::Arr(items));
                        }
                        _ => return Err(ParseFail::Decode),
                    }
                }
            }
            b'n' if self.eat("null") => Ok(Value::Null),
            b't' if self.eat("true") => Ok(Value::Bool(true)),
            b'f' if self.eat("false") => Ok(Value::Bool(false)),
            b'N' if self.eat("NaN") => Ok(Value::Float(f64::NAN)),
            b'I' if self.eat("Infinity") => Ok(Value::Float(f64::INFINITY)),
            b'-' if self.eat("-Infinity") => Ok(Value::Float(f64::NEG_INFINITY)),
            b'-' | b'0'..=b'9' => self.number(),
            _ => Err(ParseFail::Decode),
        }
    }
    fn digits(&mut self) -> usize {
        let st = self.i;
        while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
            self.i += 1;
        }
        self.i - st
    }
    fn number(&mut self) -> Result<Value, ParseFail> {
        let st = self.i;
        if self.b[self.i] == b'-' {
            self.i += 1;
        }
        match self.b.get(self.i) {
            Some(b'0') => self.i += 1,
            Some(b'1'..=b'9') => {
                self.digits();
            }
            _ => return Err(ParseFail::Decode),
        }
        let int_end = self.i;
        let mut is_float = false;
        if self.b.get(self.i) == Some(&b'.') {
            let save = self.i;
            self.i += 1;
            if self.digits() == 0 {
                self.i = save;
            } else {
                is_float = true;
            }
        }
        if matches!(self.b.get(self.i), Some(b'e' | b'E')) {
            let save = self.i;
            self.i += 1;
            if matches!(self.b.get(self.i), Some(b'+' | b'-')) {
                self.i += 1;
            }
            if self.digits() == 0 {
                self.i = save;
            } else {
                is_float = true;
            }
        }
        let txt = std::str::from_utf8(&self.b[st..self.i]).map_err(|_| ParseFail::Decode)?;
        if !is_float {
            debug_assert_eq!(int_end, self.i);
            return Ok(match txt.parse::<i128>() {
                Ok(v) => Value::Int(v),
                Err(_) => Value::Float(txt.parse::<f64>().unwrap_or(f64::INFINITY)),
            });
        }
        Ok(Value::Float(txt.parse::<f64>().map_err(|_| ParseFail::Decode)?))
    }
    fn hex4(&mut self) -> Result<u32, ParseFail> {
        if self.i + 4 > self.b.len() {
            return Err(ParseFail::Decode);
        }
        let h = std::str::from_utf8(&self.b[self.i..self.i + 4]).map_err(|_| ParseFail::Decode)?;
        if !h.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(ParseFail::Decode);
        }
        self.i += 4;
        u32::from_str_radix(h, 16).map_err(|_| ParseFail::Decode)
    }
    fn string(&mut self) -> Result<String, ParseFail> {
        self.i += 1; // opening quote
        let mut out: Vec<u8> = Vec::new();
        loop {
            let Some(&c) = self.b.get(self.i) else { return Err(ParseFail::Decode) };
            match c {
                b'"' => {
                    self.i += 1;
                    return String::from_utf8(out).map_err(|_| ParseFail::Decode);
                }
                b'\\' => {
                    self.i += 1;
                    let Some(&e) = self.b.get(self.i) else { return Err(ParseFail::Decode) };
                    self.i += 1;
                    let ch = match e {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let u = self.hex4()?;
                            if (0xD800..0xDC00).contains(&u) && self.b[self.i..].starts_with(b"\\u") {
                                let save = self.i;
                                self.i += 2;
                                let lo = self.hex4()?;
                                if (0xDC00..0xE000).contains(&lo) {
                                    char::from_u32(0x10000 + ((u - 0xD800) << 10) + (lo - 0xDC00)).unwrap_or('\u{fffd}')
                                } else {
                                    self.i = save;
                                    self.lossy = true;
                                    '\u{fffd}'
                                }
                            } else if (0xD800..0xE000).contains(&u) {
                                self.lossy = true;
                                '\u{fffd}'
                            } else {
                                char::from_u32(u).unwrap_or('\u{fffd}')
                            }
                        }
                        _ => return Err(ParseFail::Decode),
                    };
                    let mut buf = [0u8; 4];
                    out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                }
                0..=0x1f => return Err(ParseFail::Decode),
                _ => {
                    out.push(c);
                    self.i += 1;
                }
            }
        }
    }
}

// ── 書く ──────────────────────────────────────────────
/// json.dumps(v, ensure_ascii=False, indent=1)
pub fn dumps(v: &Value) -> String {
    let mut o = String::new();
    write_value(v, 0, &mut o);
    o
}

fn write_str(s: &str, o: &mut String) {
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            '\u{8}' => o.push_str("\\b"),
            '\u{c}' => o.push_str("\\f"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
}

fn write_value(v: &Value, lvl: usize, o: &mut String) {
    match v {
        Value::Null => o.push_str("null"),
        Value::Bool(b) => o.push_str(if *b { "true" } else { "false" }),
        Value::Int(i) => o.push_str(&i.to_string()),
        Value::Float(f) => {
            if f.is_nan() {
                o.push_str("NaN")
            } else if f.is_infinite() {
                o.push_str(if *f > 0.0 { "Infinity" } else { "-Infinity" })
            } else {
                o.push_str(&format!("{f:?}"))
            }
        }
        Value::Str(s) => write_str(s, o),
        Value::Arr(a) => {
            if a.is_empty() {
                o.push_str("[]");
                return;
            }
            o.push_str("[\n");
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    o.push_str(",\n");
                }
                o.push_str(&" ".repeat(lvl + 1));
                write_value(x, lvl + 1, o);
            }
            o.push('\n');
            o.push_str(&" ".repeat(lvl));
            o.push(']');
        }
        Value::Obj(m) => {
            if m.is_empty() {
                o.push_str("{}");
                return;
            }
            o.push_str("{\n");
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 {
                    o.push_str(",\n");
                }
                o.push_str(&" ".repeat(lvl + 1));
                write_str(k, o);
                o.push_str(": ");
                write_value(x, lvl + 1, o);
            }
            o.push('\n');
            o.push_str(&" ".repeat(lvl));
            o.push('}');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_basics() {
        let (v, l) = parse(r#" {"a": [1, 2.5, "x\u00e9\ud83d\ude00", null, true], "b": {}} "#).unwrap();
        assert!(!l);
        assert_eq!(v.get("a").unwrap().as_arr().unwrap().len(), 5);
        assert_eq!(parse(r#"{"a":1,"a":2}"#), Err(ParseFail::Repeated));
        assert_eq!(parse("[01]"), Err(ParseFail::Decode));
        assert_eq!(parse("[1,]"), Err(ParseFail::Decode));
        assert_eq!(parse(&("[".repeat(5000) + &"]".repeat(5000))), Err(ParseFail::Recursion));
        assert!(parse("\"\\ud800\"").unwrap().1);
        assert_eq!(parse("5.0").unwrap().0, Value::Float(5.0));
        assert_eq!(parse("NaN").unwrap().0.as_int(), None);
    }

    #[test]
    fn dumps_like_python() {
        let v = obj(vec![("a", Value::Arr(vec![n(1), s("é\n")])), ("b", Value::Arr(vec![])), ("c", obj(vec![]))]);
        assert_eq!(dumps(&v), "{\n \"a\": [\n  1,\n  \"é\\n\"\n ],\n \"b\": [],\n \"c\": {}\n}");
    }
}
