use crate::{Refused, Why, pointer_token};
use std::collections::HashSet;

/// A JSON value as I-JSON reads it. A number keeps the text it was written as, so a reader can tell `21000` from
/// `21000.0`; an object keeps its members in the order the text gave them, each name once.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(Number),
    String(String),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}

/// A JSON number, kept as the text it was written as. Only the parser and whole numbers make one, so the text is
/// always a JSON number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Number(String);

impl Number {
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for Number {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<i64> for Number {
    fn from(n: i64) -> Self {
        Number(n.to_string())
    }
}

impl From<usize> for Number {
    fn from(n: usize) -> Self {
        Number(n.to_string())
    }
}

impl Value {
    pub fn get(&self, name: &str) -> Option<&Value> {
        match self {
            Value::Object(members) => members.iter().find(|(n, _)| n == name).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn get_mut(&mut self, name: &str) -> Option<&mut Value> {
        match self {
            Value::Object(members) => members.iter_mut().find(|(n, _)| n == name).map(|(_, v)| v),
            _ => None,
        }
    }

    /// Sets a member, in place when it exists and at the end when it doesn't. Does nothing on a value that is not
    /// an object.
    pub fn set(&mut self, name: &str, value: Value) {
        if let Value::Object(members) = self {
            match members.iter_mut().find(|(n, _)| n == name) {
                Some((_, v)) => *v = value,
                None => members.push((name.to_string(), value)),
            }
        }
    }

    pub fn remove(&mut self, name: &str) -> Option<Value> {
        match self {
            Value::Object(members) => {
                let at = members.iter().position(|(n, _)| n == name)?;
                Some(members.remove(at).1)
            }
            _ => None,
        }
    }

    pub fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    /// The member at a path of member names.
    pub fn at(&self, path: &[&str]) -> Option<&Value> {
        path.iter().try_fold(self, |v, name| v.get(name))
    }

    pub fn at_mut(&mut self, path: &[&str]) -> Option<&mut Value> {
        path.iter().try_fold(self, |v, name| v.get_mut(name))
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(items) => Some(items),
            _ => None,
        }
    }

    pub fn as_object(&self) -> Option<&[(String, Value)]> {
        match self {
            Value::Object(members) => Some(members),
            _ => None,
        }
    }

    /// The number as the nearest double, which is how RFC 8785 and most JSON readers hold it.
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Value::Number(n) => n.as_str().parse().ok(),
            _ => None,
        }
    }

    pub fn str(s: &str) -> Value {
        Value::String(s.to_string())
    }

    pub fn int(n: i64) -> Value {
        Value::Number(n.into())
    }
}

/// Reads JSON text as I-JSON (RFC 7493): UTF-8, no member name twice in one object, no half surrogate pair. NaN and
/// the infinities are refused as `not_finite`, since that is what JavaScript and Python write for them.
///
/// # Errors
///
/// `not_json`, `duplicate_name`, `lone_surrogate` or `not_finite`, with the JSON Pointer of the member at fault for
/// a name given twice.
pub fn parse(text: &[u8]) -> Result<Value, Refused> {
    let text = std::str::from_utf8(text).map_err(|_| Refused::new(Why::NotJson, "JSON text is UTF-8."))?;
    let mut reader = Reader {
        text: text.as_bytes(),
        at: 0,
        depth: 0,
    };
    reader.space();
    let value = reader.value()?;
    reader.space();
    if reader.at != reader.text.len() {
        return Err(reader.not_json("text after the value"));
    }
    Ok(value)
}

/// Puts a refusal's pointer under the member or item it came from, as the refusal leaves the value that holds it.
pub(crate) fn under(mut refused: Refused, token: &str) -> Refused {
    if let Some(pointer) = &mut refused.pointer {
        pointer.insert_str(0, &format!("/{token}"));
    }
    refused
}

const MAX_DEPTH: usize = 512;

struct Reader<'a> {
    text: &'a [u8],
    at: usize,
    depth: usize,
}

impl Reader<'_> {
    fn not_json(&self, what: &str) -> Refused {
        Refused::new(
            Why::NotJson,
            format!("The text is not JSON: {what} at byte {}.", self.at),
        )
    }

    fn peek(&self) -> Option<u8> {
        self.text.get(self.at).copied()
    }

    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn eat(&mut self, word: &str) -> bool {
        if self.text[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            true
        } else {
            false
        }
    }

    fn value(&mut self) -> Result<Value, Refused> {
        match self.peek() {
            Some(b'{') => self.object(),
            Some(b'[') => self.array(),
            Some(b'"') => Ok(Value::String(self.string()?)),
            Some(b't') if self.eat("true") => Ok(Value::Bool(true)),
            Some(b'f') if self.eat("false") => Ok(Value::Bool(false)),
            Some(b'n') if self.eat("null") => Ok(Value::Null),
            Some(b'N' | b'I' | b'-') if self.eat("NaN") || self.eat("Infinity") || self.eat("-Infinity") => {
                Err(Refused::new(Why::NotFinite, "JSON has no NaN or infinity."))
            }
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(_) => Err(self.not_json("an unexpected character")),
            None => Err(self.not_json("the end of the text")),
        }
    }

    fn nest(&mut self) -> Result<(), Refused> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.not_json("nesting deeper than 512"));
        }
        self.at += 1;
        self.space();
        Ok(())
    }

    fn object(&mut self) -> Result<Value, Refused> {
        self.nest()?;
        let mut members: Vec<(String, Value)> = Vec::new();
        let mut seen = HashSet::new();
        if self.peek() == Some(b'}') {
            self.at += 1;
            self.depth -= 1;
            return Ok(Value::Object(members));
        }
        loop {
            if self.peek() != Some(b'"') {
                return Err(self.not_json("a member name expected"));
            }
            let name = self.string()?;
            if !seen.insert(name.clone()) {
                return Err(Refused {
                    why: Why::DuplicateName,
                    message: format!("The member '{name}' appears more than once in its object."),
                    pointer: Some(format!("/{}", pointer_token(&name))),
                });
            }
            self.space();
            if self.peek() != Some(b':') {
                return Err(self.not_json("':' expected"));
            }
            self.at += 1;
            self.space();
            let value = self.value().map_err(|e| under(e, &pointer_token(&name)))?;
            members.push((name, value));
            self.space();
            match self.peek() {
                Some(b',') => {
                    self.at += 1;
                    self.space();
                }
                Some(b'}') => {
                    self.at += 1;
                    self.depth -= 1;
                    return Ok(Value::Object(members));
                }
                _ => return Err(self.not_json("',' or '}' expected")),
            }
        }
    }

    fn array(&mut self) -> Result<Value, Refused> {
        self.nest()?;
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.at += 1;
            self.depth -= 1;
            return Ok(Value::Array(items));
        }
        loop {
            let value = self.value().map_err(|e| under(e, &items.len().to_string()))?;
            items.push(value);
            self.space();
            match self.peek() {
                Some(b',') => {
                    self.at += 1;
                    self.space();
                }
                Some(b']') => {
                    self.at += 1;
                    self.depth -= 1;
                    return Ok(Value::Array(items));
                }
                _ => return Err(self.not_json("',' or ']' expected")),
            }
        }
    }

    fn digits(&mut self) -> usize {
        let start = self.at;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.at += 1;
        }
        self.at - start
    }

    fn number(&mut self) -> Result<Value, Refused> {
        let start = self.at;
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        match self.peek() {
            Some(b'0') => self.at += 1,
            Some(b'1'..=b'9') => {
                self.digits();
            }
            _ => return Err(self.not_json("a digit expected")),
        }
        if self.peek() == Some(b'.') {
            self.at += 1;
            if self.digits() == 0 {
                return Err(self.not_json("a digit expected after the point"));
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.at += 1;
            }
            if self.digits() == 0 {
                return Err(self.not_json("a digit expected in the exponent"));
            }
        }
        Ok(Value::Number(Number(
            String::from_utf8_lossy(&self.text[start..self.at]).into_owned(),
        )))
    }

    fn hex4(&mut self) -> Result<u32, Refused> {
        let digits = self
            .text
            .get(self.at..self.at + 4)
            .ok_or_else(|| self.not_json("a short \\u escape"))?;
        let digits = std::str::from_utf8(digits).map_err(|_| self.not_json("a bad \\u escape"))?;
        if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(self.not_json("a bad \\u escape"));
        }
        self.at += 4;
        Ok(u32::from_str_radix(digits, 16).expect("four hex digits"))
    }

    fn string(&mut self) -> Result<String, Refused> {
        self.at += 1;
        let mut out = String::new();
        loop {
            let start = self.at;
            while let Some(b) = self.peek() {
                if b == b'"' || b == b'\\' || b < 0x20 {
                    break;
                }
                self.at += 1;
            }
            out.push_str(std::str::from_utf8(&self.text[start..self.at]).expect("the text is UTF-8"));
            match self.peek() {
                Some(b'"') => {
                    self.at += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.at += 1;
                    let escape = self.peek().ok_or_else(|| self.not_json("the end of the text"))?;
                    self.at += 1;
                    match escape {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => out.push(self.unicode()?),
                        _ => return Err(self.not_json("an unknown escape")),
                    }
                }
                Some(_) => return Err(self.not_json("a control character in a string")),
                None => return Err(self.not_json("an unterminated string")),
            }
        }
    }

    fn unicode(&mut self) -> Result<char, Refused> {
        let lone = || Refused::new(Why::LoneSurrogate, "A string holds half a surrogate pair.");
        let first = self.hex4()?;
        let code = match first {
            0xD800..=0xDBFF => {
                if !self.eat("\\u") {
                    return Err(lone());
                }
                let second = self.hex4()?;
                if !(0xDC00..=0xDFFF).contains(&second) {
                    return Err(lone());
                }
                0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00)
            }
            0xDC00..=0xDFFF => return Err(lone()),
            _ => first,
        };
        Ok(char::from_u32(code).expect("a scalar value"))
    }
}

/// Writes a value as compact JSON, members in the order they are held and numbers as they were written. This is
/// for output; the bytes a fingerprint is taken over come from [`crate::canonical`].
pub fn write(value: &Value) -> String {
    let mut out = String::new();
    write_into(value, &mut out);
    out
}

fn write_into(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(n.as_str()),
        Value::String(s) => write_string(s, out),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_into(item, out);
            }
            out.push(']');
        }
        Value::Object(members) => {
            out.push('{');
            for (i, (name, item)) in members.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_string(name, out);
                out.push(':');
                write_into(item, out);
            }
            out.push('}');
        }
    }
}

/// A string as RFC 8785, section 3.2.2.2, writes it: only what JSON must escape is escaped, the five short escapes in
/// their two-character form, other control characters as `\u` and four lowercase hex digits.
pub(crate) fn write_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{c}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if u32::from(c) < 0x20 => {
                out.push_str("\\u00");
                out.push(crate::HEX[usize::from(c as u8 >> 4)].into());
                out.push(crate::HEX[usize::from(c as u8 & 0xf)].into());
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_object_parses_in_linear_time() {
        let members: Vec<String> = (0..100_000).map(|i| format!(r#""m{i}":{i}"#)).collect();
        let text = format!("{{{}}}", members.join(","));
        let started = std::time::Instant::now();
        assert!(parse(text.as_bytes()).is_ok());
        assert!(started.elapsed().as_secs() < 3, "{:?}", started.elapsed());
    }

    #[test]
    fn a_duplicate_name_is_pointed_at_through_arrays_and_objects() {
        let refused = parse(br#"{"a":[0,{"b~/":{"c":1,"c":2}}]}"#).unwrap_err();
        assert_eq!(refused.why, Why::DuplicateName);
        assert_eq!(refused.pointer.as_deref(), Some("/a/1/b~0~1/c"));
    }
}
