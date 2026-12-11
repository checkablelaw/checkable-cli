use crate::json::{Value, parse};
use crate::{Fingerprint, Refused, Why, canonical, pointer_token};

/// What a reference's fingerprint was taken over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Over {
    /// The bytes of a file, as they are.
    Bytes,
    /// The RFC 8785 canonical bytes of a JSON value.
    Rfc8785,
    /// A thing of another form, by that form's name.
    Form(String),
}

impl std::fmt::Display for Over {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Over::Bytes => "bytes",
            Over::Rfc8785 => "rfc8785",
            Over::Form(name) => name,
        })
    }
}

/// How a statement points at something: a fingerprint and what it was taken over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reference {
    fingerprint: Fingerprint,
    over: Over,
}

impl Reference {
    #[must_use]
    pub fn fingerprint(&self) -> Fingerprint {
        self.fingerprint
    }

    #[must_use]
    pub fn over(&self) -> &Over {
        &self.over
    }
}

/// What a seal stamps: one JSON object that names its form and points at other things with references. Its RFC 8785
/// bytes are fingerprinted and kept.
#[derive(Debug, Clone)]
pub struct Statement {
    value: Value,
    form: String,
    bytes: String,
}

impl Statement {
    /// Reads a statement from JSON text.
    ///
    /// # Errors
    ///
    /// Any refusal of [`parse`], then the first rule the statement breaks, as [`Statement::of`] gives it.
    pub fn read(json: &[u8]) -> Result<Self, Refused> {
        Self::of(parse(json)?)
    }

    /// Takes a value as a statement once it keeps every rule of Seal 1.0, section 3.
    ///
    /// # Errors
    ///
    /// The first of [`Statement::problems`], in sorted order, with all of them in the message and the pointer of the
    /// first member that breaks it.
    pub fn of(value: Value) -> Result<Self, Refused> {
        let breaches = breaches(&value);
        let problems = codes(&breaches);
        if let Some(&first) = problems.first() {
            let all: Vec<&str> = problems.iter().map(|w| w.as_str()).collect();
            return Err(Refused {
                why: first,
                message: format!("The statement breaks the statement rules: {}.", all.join(", ")),
                pointer: breaches
                    .into_iter()
                    .find(|(why, _)| *why == first)
                    .and_then(|(_, pointer)| pointer),
            });
        }
        let Some(form) = value.get("form").and_then(Value::as_str).map(str::to_string) else {
            return Err(Refused::new(Why::MissingForm, "The statement has no form."));
        };
        let bytes = canonical(&value)?;
        Ok(Statement { value, form, bytes })
    }

    /// Every rule the value breaks, sorted, each once.
    pub fn problems(value: &Value) -> Vec<Why> {
        codes(&breaches(value))
    }

    pub fn bytes(&self) -> &str {
        &self.bytes
    }

    pub fn fingerprint(&self) -> Fingerprint {
        Fingerprint::of(self.bytes.as_bytes())
    }

    pub fn form(&self) -> &str {
        &self.form
    }

    /// Every reference, by its RFC 6901 JSON Pointer, in the order the statement holds them.
    pub fn references(&self) -> Vec<(String, Reference)> {
        let mut found = Vec::new();
        collect(&self.value, "", &mut found);
        found
    }
}

/// A rule broken, with the pointer of the member that breaks it, where one member does.
type Breach = (Why, Option<String>);

/// Every rule the value breaks, in the order the walk finds them.
fn breaches(value: &Value) -> Vec<Breach> {
    let Value::Object(_) = value else {
        return vec![(Why::NotAnObject, None)];
    };
    let mut found = Vec::new();
    let mut breach = |why, at: &str| found.push((why, Some(at.to_string())));
    match value.get("form") {
        None => breach(Why::MissingForm, "/form"),
        Some(form) if !form.as_str().is_some_and(is_form) => breach(Why::FormPattern, "/form"),
        Some(_) => {}
    }
    if value
        .get("stated_at")
        .is_some_and(|at| !at.as_str().is_some_and(is_utc_second))
    {
        breach(Why::TimeNotUtc, "/stated_at");
    }
    walk(value, "", &mut found);
    found
}

fn codes(breaches: &[Breach]) -> Vec<Why> {
    let mut codes: Vec<Why> = breaches.iter().map(|(why, _)| *why).collect();
    codes.sort_unstable();
    codes.dedup();
    codes
}

fn walk(value: &Value, at: &str, found: &mut Vec<Breach>) {
    let mut breach = |why| found.push((why, Some(at.to_string())));
    match value {
        Value::Object(members) => {
            if value.has("fingerprint") {
                reference(value, at, found);
                return;
            }
            for (name, member) in members {
                let here = format!("{at}/{}", pointer_token(name));
                if name.starts_with('\0') {
                    found.push((Why::NameStartsWithNul, Some(here.clone())));
                }
                walk(member, &here, found);
            }
        }
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                walk(item, &format!("{at}/{i}"), found);
            }
        }
        Value::Number(n) => match whole(n.as_str()) {
            Some(n) if n.unsigned_abs() > 1u64 << 53 => breach(Why::NumberTooLarge),
            Some(_) => {}
            None => breach(Why::FractionInStatement),
        },
        Value::String(s) if is_plain_fingerprint(s) => breach(Why::FingerprintOutsideReference),
        _ => {}
    }
}

/// The number as a whole number, where JSON's readers hold it as one: written with no point and no exponent, and
/// inside 64 bits. Anything else they hold as a double, so a statement refuses it as a fraction.
fn whole(text: &str) -> Option<i64> {
    if text.contains(['.', 'e', 'E']) {
        return None;
    }
    text.parse().ok()
}

fn reference(value: &Value, at: &str, found: &mut Vec<Breach>) {
    let mut breach = |why| found.push((why, Some(at.to_string())));
    if !is_reference(value) {
        breach(Why::ReferenceShape);
        return;
    }
    let fingerprint = value.get("fingerprint").and_then(Value::as_str);
    if !fingerprint.is_some_and(|f| f.strip_prefix("sha256:").is_some_and(is_lower_hex64)) {
        breach(Why::FingerprintSpelling);
    }
    if !value.get("over").and_then(Value::as_str).is_some_and(names) {
        breach(Why::OverPattern);
    }
}

fn collect(value: &Value, pointer: &str, found: &mut Vec<(String, Reference)>) {
    match value {
        Value::Object(members) => {
            if is_reference(value) {
                let fingerprint = value
                    .get("fingerprint")
                    .and_then(Value::as_str)
                    .and_then(|f| Fingerprint::read(f).ok());
                let over = value.get("over").and_then(Value::as_str);
                if let (Some(fingerprint), Some(over)) = (fingerprint, over) {
                    let over = match over {
                        "bytes" => Over::Bytes,
                        "rfc8785" => Over::Rfc8785,
                        form => Over::Form(form.to_string()),
                    };
                    found.push((pointer.to_string(), Reference { fingerprint, over }));
                }
                return;
            }
            for (name, member) in members {
                collect(member, &format!("{pointer}/{}", pointer_token(name)), found);
            }
        }
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                collect(item, &format!("{pointer}/{i}"), found);
            }
        }
        _ => {}
    }
}

fn is_reference(value: &Value) -> bool {
    let Some(members) = value.as_object() else { return false };
    let mut names: Vec<&str> = members.iter().map(|(n, _)| n.as_str()).collect();
    names.sort_unstable();
    names == ["fingerprint", "over"]
}

fn is_lower_hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn is_plain_fingerprint(s: &str) -> bool {
    let hex = s.strip_prefix("sha256:").unwrap_or(s);
    hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `bytes`, `rfc8785` or a form name.
pub(crate) fn names(over: &str) -> bool {
    over == "bytes" || over == "rfc8785" || is_form(over)
}

/// `issuer.thing/version`: `[a-z][a-z0-9-]*` twice, joined by a point, then `/` and a version from 1 without a
/// leading zero. The whole value matches; a trailing line feed does not.
pub(crate) fn is_form(s: &str) -> bool {
    fn name(part: &str) -> bool {
        let mut bytes = part.bytes();
        bytes.next().is_some_and(|b| b.is_ascii_lowercase())
            && bytes.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    }
    let Some((issuer_thing, version)) = s.split_once('/') else {
        return false;
    };
    let Some((issuer, thing)) = issuer_thing.split_once('.') else {
        return false;
    };
    name(issuer)
        && name(thing)
        && version.bytes().next().is_some_and(|b| (b'1'..=b'9').contains(&b))
        && version.bytes().all(|b| b.is_ascii_digit())
}

/// UTC to the second, ending in `Z`: `YYYY-MM-DDTHH:MM:SSZ` in ASCII digits.
fn is_utc_second(s: &str) -> bool {
    const SHAPE: &[u8] = b"dddd-dd-ddTdd:dd:ddZ";
    s.len() == SHAPE.len()
        && s.bytes()
            .zip(SHAPE)
            .all(|(b, &want)| if want == b'd' { b.is_ascii_digit() } else { b == want })
}
