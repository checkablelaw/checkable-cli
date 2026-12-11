//! What PHP's `json_decode` refuses and how its `json_encode` writes, as far as `checkablelaw/vcrs-php` shows either in
//! its answers: the reason it gives for text that is not JSON, and the JSON it prints.

use checkable_seal::Value;
use std::fmt::Write as _;

const SYNTAX: &str = "Syntax error";
const CONTROL: &str = "Control character error, possibly incorrectly encoded";
const UTF8: &str = "Malformed UTF-8 characters, possibly incorrectly encoded";
const UTF16: &str = "Single unpaired UTF-16 surrogate in unicode escape";
const DEPTH: &str = "Maximum stack depth exceeded";
const MISMATCH: &str = "State mismatch (invalid or malformed JSON)";

/// PHP's `json_decode` takes 511 levels of arrays and objects and refuses the 512th.
const MAX_DEPTH: usize = 511;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token {
    Open(u8),
    Close(u8),
    Colon,
    Comma,
    Str,
    Scalar,
    End,
}

/// The reason `json_last_error_msg` gives for the text, or `None` where `json_decode` takes it. PHP reads the text
/// left to right and stops at the first fault, so the reason is that of the first fault.
#[must_use]
pub fn json_error(text: &[u8]) -> Option<&'static str> {
    let mut reader = Reader { text, at: 0 };
    reader.document().err()
}

struct Reader<'a> {
    text: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn document(&mut self) -> Result<(), &'static str> {
        let first = self.token()?;
        self.value(first, 0)?;
        match self.token()? {
            Token::End => Ok(()),
            _ => Err(SYNTAX),
        }
    }

    fn value(&mut self, token: Token, depth: usize) -> Result<(), &'static str> {
        match token {
            Token::Str | Token::Scalar => Ok(()),
            Token::Open(open) => {
                if depth + 1 > MAX_DEPTH {
                    return Err(DEPTH);
                }
                if open == b'[' {
                    self.array(depth + 1)
                } else {
                    self.object(depth + 1)
                }
            }
            _ => Err(SYNTAX),
        }
    }

    /// Where an array may close, a `}` is a state mismatch, and where an object may close, a `]`.
    fn array(&mut self, depth: usize) -> Result<(), &'static str> {
        let mut token = self.token()?;
        match token {
            Token::Close(b']') => return Ok(()),
            Token::Close(_) => return Err(MISMATCH),
            _ => {}
        }
        loop {
            self.value(token, depth)?;
            match self.token()? {
                Token::Comma => token = self.token()?,
                Token::Close(b']') => return Ok(()),
                Token::Close(_) => return Err(MISMATCH),
                _ => return Err(SYNTAX),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<(), &'static str> {
        let mut token = self.token()?;
        match token {
            Token::Close(b'}') => return Ok(()),
            Token::Close(_) => return Err(MISMATCH),
            _ => {}
        }
        loop {
            if token != Token::Str || self.token()? != Token::Colon {
                return Err(SYNTAX);
            }
            let value = self.token()?;
            self.value(value, depth)?;
            match self.token()? {
                Token::Comma => token = self.token()?,
                Token::Close(b'}') => return Ok(()),
                Token::Close(_) => return Err(MISMATCH),
                _ => return Err(SYNTAX),
            }
        }
    }

    fn token(&mut self) -> Result<Token, &'static str> {
        let text = self.text;
        while self.at < text.len() && matches!(text[self.at], b' ' | b'\t' | b'\n' | b'\r') {
            self.at += 1;
        }
        let Some(&byte) = text.get(self.at) else {
            return Ok(Token::End);
        };
        let single = |token| Ok(token);
        self.at += 1;
        match byte {
            b'[' | b'{' => single(Token::Open(byte)),
            b']' | b'}' => single(Token::Close(byte)),
            b':' => single(Token::Colon),
            b',' => single(Token::Comma),
            b'"' => self.string(),
            b'-' | b'0'..=b'9' => {
                self.at -= 1;
                self.number()
            }
            _ => {
                self.at -= 1;
                for literal in [&b"true"[..], b"false", b"null"] {
                    if text[self.at..].starts_with(literal) {
                        self.at += literal.len();
                        return Ok(Token::Scalar);
                    }
                }
                Err(outside(text, self.at))
            }
        }
    }

    /// `-?(0|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?`, the longest that matches. What follows is the next token's.
    fn number(&mut self) -> Result<Token, &'static str> {
        let text = self.text;
        let digit = |at: usize| text.get(at).is_some_and(u8::is_ascii_digit);
        let mut at = self.at + usize::from(text[self.at] == b'-');
        match text.get(at) {
            Some(b'0') => at += 1,
            Some(b'1'..=b'9') => {
                while digit(at) {
                    at += 1;
                }
            }
            _ => return Err(outside(text, self.at)),
        }
        if text.get(at) == Some(&b'.') && digit(at + 1) {
            at += 1;
            while digit(at) {
                at += 1;
            }
        }
        if matches!(text.get(at), Some(b'e' | b'E')) {
            let sign = usize::from(matches!(text.get(at + 1), Some(b'+' | b'-')));
            if digit(at + 1 + sign) {
                at += 1 + sign;
                while digit(at) {
                    at += 1;
                }
            }
        }
        self.at = at;
        Ok(Token::Scalar)
    }

    fn string(&mut self) -> Result<Token, &'static str> {
        let text = self.text;
        loop {
            let Some(&byte) = text.get(self.at) else {
                return Err(CONTROL);
            };
            match byte {
                b'"' => {
                    self.at += 1;
                    return Ok(Token::Str);
                }
                0..0x20 => return Err(CONTROL),
                b'\\' => self.escape()?,
                0x20..0x80 => self.at += 1,
                _ => self.at += utf8_width(text, self.at).ok_or(UTF8)?,
            }
        }
    }

    fn escape(&mut self) -> Result<(), &'static str> {
        let text = self.text;
        match text.get(self.at + 1) {
            Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => {
                self.at += 2;
                Ok(())
            }
            Some(b'u') => {
                let unit = hex4(text, self.at + 2).ok_or(SYNTAX)?;
                match unit {
                    0xD800..=0xDBFF => {
                        let low = (text.get(self.at + 6..self.at + 8) == Some(b"\\u"))
                            .then(|| hex4(text, self.at + 8))
                            .flatten();
                        if !low.is_some_and(|low| (0xDC00..=0xDFFF).contains(&low)) {
                            return Err(UTF16);
                        }
                        self.at += 12;
                    }
                    0xDC00..=0xDFFF => return Err(UTF16),
                    _ => self.at += 6,
                }
                Ok(())
            }
            _ => Err(SYNTAX),
        }
    }
}

/// A byte where no token starts: a control character, a character JSON has no token for, or a byte that starts no
/// UTF-8 character.
fn outside(text: &[u8], at: usize) -> &'static str {
    match text[at] {
        0..0x20 => CONTROL,
        0x20..0x80 => SYNTAX,
        _ if utf8_width(text, at).is_some() => SYNTAX,
        _ => UTF8,
    }
}

fn utf8_width(text: &[u8], at: usize) -> Option<usize> {
    (2..=4).find(|width| {
        text.get(at..at + width)
            .is_some_and(|bytes| std::str::from_utf8(bytes).is_ok())
    })
}

fn hex4(text: &[u8], at: usize) -> Option<u32> {
    let digits = text.get(at..at + 4)?;
    digits
        .iter()
        .try_fold(0, |n, d| char::from(*d).to_digit(16).map(|d| n * 16 + d))
}

/// The value as PHP's `json_encode` writes it after `json_decode` read it, with `JSON_UNESCAPED_SLASHES` and
/// `JSON_UNESCAPED_UNICODE`, and with `JSON_PRETTY_PRINT` where `pretty`.
#[must_use]
pub fn encode(value: &Value, pretty: bool) -> String {
    let mut out = String::new();
    write(value, pretty, 0, &mut out);
    out
}

fn write(value: &Value, pretty: bool, depth: usize, out: &mut String) {
    let (open, close, items): (char, char, Vec<(Option<&str>, &Value)>) = match value {
        Value::Null => return out.push_str("null"),
        Value::Bool(b) => return out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => return out.push_str(&number(n.as_str())),
        Value::String(s) => return string(s, out),
        Value::Array(items) => ('[', ']', items.iter().map(|v| (None, v)).collect()),
        Value::Object(members) => ('{', '}', members.iter().map(|(n, v)| (Some(n.as_str()), v)).collect()),
    };
    out.push(open);
    let indent = |out: &mut String, depth: usize| {
        if pretty {
            out.push('\n');
            out.push_str(&"    ".repeat(depth));
        }
    };
    for (i, (name, item)) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        indent(out, depth + 1);
        if let Some(name) = name {
            string(name, out);
            out.push_str(if pretty { ": " } else { ":" });
        }
        write(item, pretty, depth + 1, out);
    }
    if !items.is_empty() {
        indent(out, depth);
    }
    out.push(close);
}

fn string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0'..'\u{20}' | '\u{2028}' | '\u{2029}' => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            _ => out.push(c),
        }
    }
    out.push('"');
}

/// A number as PHP holds it once decoded: an integer where the text is one that fits 64 bits, else a double, which
/// `json_encode` writes in the fewest digits that read back the same, with an exponent outside 1e-4 to 1e17.
fn number(text: &str) -> String {
    if !text.contains(['.', 'e', 'E'])
        && let Ok(n) = text.parse::<i64>()
    {
        return n.to_string();
    }
    double(text.parse().unwrap_or(f64::NAN))
}

/// What `json_encode` writes for a PHP array with these keys: a list where they are 0 to n-1 in order, else an object.
#[must_use]
pub fn array(members: Vec<(String, Value)>) -> Value {
    if members.iter().enumerate().all(|(i, (key, _))| *key == i.to_string()) {
        return Value::Array(members.into_iter().map(|(_, v)| v).collect());
    }
    Value::Object(members)
}

/// Whether PHP turns this array key into an integer, as it does `"7"` and `"-7"` but not `"07"` or `"-0"`.
#[must_use]
pub fn int_key(key: &str) -> bool {
    let digits = key.strip_prefix('-').unwrap_or(key);
    let canonical = !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && (digits == "0" && digits.len() == key.len() || !digits.starts_with('0'));
    canonical && key.parse::<i64>().is_ok()
}

/// A float as `json_encode` writes it with `JSON_PRESERVE_ZERO_FRACTION`.
#[must_use]
pub fn float(n: f64) -> Value {
    let mut text = double(n);
    if !text.contains(['.', 'e', 'N', 'I']) {
        text.push_str(".0");
    }
    checkable_seal::parse(text.as_bytes()).unwrap_or(Value::Null)
}

/// PHP's `round($value, $places)`: half away from zero, judged on the shortest decimal that reads back as the double,
/// so `round(0.285, 2)` is 0.29.
#[must_use]
pub fn round(value: f64, places: i32) -> f64 {
    if value == 0.0 || !value.is_finite() {
        return value;
    }
    let (digits, exponent) = shortest(value.abs());
    let keep = exponent + 1 + places;
    let Ok(kept) = usize::try_from(keep) else {
        return 0.0_f64.copysign(value);
    };
    if kept >= digits.len() {
        return value;
    }
    let mut number: u128 = if kept == 0 {
        0
    } else {
        digits[..kept].parse().unwrap_or(0)
    };
    if digits.as_bytes()[kept] >= b'5' {
        number += 1;
    }
    let sign = if value < 0.0 { "-" } else { "" };
    format!("{sign}{number}e{}", -places).parse().unwrap_or(value)
}

#[must_use]
pub fn double(n: f64) -> String {
    let sign = if n.is_sign_negative() { "-" } else { "" };
    if n == 0.0 {
        return format!("{sign}0");
    }
    let (digits, exponent) = shortest(n.abs());
    let point = exponent + 1;
    let body = if !(-3..=17).contains(&point) {
        let rest = if digits.len() > 1 { &digits[1..] } else { "0" };
        let e = point - 1;
        format!("{}.{rest}e{}{}", &digits[..1], if e < 0 { '-' } else { '+' }, e.abs())
    } else if point <= 0 {
        format!("0.{}{digits}", "0".repeat(point.unsigned_abs() as usize))
    } else {
        let point = point as usize;
        if digits.len() <= point {
            format!("{digits}{}", "0".repeat(point - digits.len()))
        } else {
            format!("{}.{}", &digits[..point], &digits[point..])
        }
    };
    format!("{sign}{body}")
}

/// The fewest significant digits that read back as `n`, and the exponent of the first. Where two such digit strings
/// lie equally far from `n`, PHP's dtoa takes the one that ends in an even digit, so this does too.
fn shortest(n: f64) -> (String, i32) {
    let split = |written: &str| {
        let (mantissa, exponent) = written.split_once('e').unwrap_or((written, "0"));
        (mantissa.replace('.', ""), exponent.parse::<i32>().unwrap_or(0))
    };
    let (digits, exponent) = split(&format!("{n:e}"));
    let (exact, exact_exponent) = split(&format!("{n:.800e}"));
    let exact = exact.trim_end_matches('0');
    let k = digits.len();
    if exact_exponent != exponent || exact.len() != k + 1 || !exact.ends_with('5') {
        return (digits, exponent);
    }
    let lower = &exact[..k];
    let upper = (lower.parse::<u128>().unwrap_or(0) + 1).to_string();
    let reads_back = |candidate: &str| format!("0.{candidate}e{}", exponent + 1).parse::<f64>() == Ok(n);
    if upper.len() != k || !reads_back(lower) || !reads_back(&upper) {
        return (digits, exponent);
    }
    let even = if lower.ends_with(['0', '2', '4', '6', '8']) {
        lower.to_string()
    } else {
        upper
    };
    (even, exponent)
}
