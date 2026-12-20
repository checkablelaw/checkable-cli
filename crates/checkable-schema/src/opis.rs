//! The errors opis/json-schema 2 reports, the validator `checkablelaw/vcrs-php` runs: its keywords in its order, stopping
//! at the first keyword that fails in each schema, and the messages its error formatter gives at 20 errors.

use crate::{SchemaError, Schemas, count, equal, strings};
use checkable_seal::{Value, write};

const MAX_ERRORS: usize = 20;
const BEFORE: [&str; 4] = ["type", "const", "enum", "format"];
const AFTER: [&str; 6] = ["if", "anyOf", "allOf", "oneOf", "not", "$ref"];

type Leaves = Vec<(String, String)>;

impl Schemas {
    /// Every error the instance has against the schema of that file name, as opis/json-schema 2 reports them with
    /// its error formatter at 20 errors: `pointer: message`, grouped by pointer in the order each first appears.
    ///
    /// # Errors
    ///
    /// When no schema of that file name is loaded, or the check meets a `format` other than `date`, a `contains`, or
    /// a pattern that has no ASCII reading: keywords whose opis messages or semantics this validator doesn't follow.
    pub fn errors_as_opis(&self, name: &str, instance: &Value) -> Result<Vec<String>, SchemaError> {
        let id = self
            .id_of
            .get(name)
            .ok_or_else(|| SchemaError(format!("no schema named {name}")))?;
        let mut leaves = Vec::new();
        self.opis(&self.by_id[id], id, instance, "", &mut leaves)?;
        let mut pointers: Vec<&str> = Vec::new();
        for (pointer, _) in &leaves {
            if !pointers.contains(&pointer.as_str()) {
                pointers.push(pointer);
            }
        }
        let mut errors = Vec::new();
        for pointer in pointers {
            for (_, message) in leaves.iter().filter(|(at, _)| at == pointer) {
                errors.push(format!("{}: {message}", if pointer.is_empty() { "/" } else { pointer }));
            }
        }
        Ok(errors)
    }

    /// Whether the instance fails the schema. The messages of the errors without errors under them go to `leaves`.
    fn opis(
        &self,
        schema: &Value,
        base: &str,
        instance: &Value,
        path: &str,
        leaves: &mut Leaves,
    ) -> Result<bool, SchemaError> {
        if *schema == Value::Bool(false) {
            return fail(leaves, path, "Data not allowed".into());
        }
        if schema.as_object().is_none() {
            return Ok(false);
        }
        for keyword in BEFORE {
            if let Some(value) = schema.get(keyword)
                && let Some(message) = before(keyword, value, instance)?
            {
                return fail(leaves, path, message);
            }
        }
        let typed: &[&str] = match instance {
            Value::String(_) => &["minLength", "maxLength", "pattern"],
            Value::Number(_) => &["minimum", "maximum"],
            Value::Array(_) => &["minItems", "maxItems", "uniqueItems", "contains", "items"],
            Value::Object(_) => &[
                "minProperties",
                "maxProperties",
                "required",
                "dependentRequired",
                "properties",
                "additionalProperties",
            ],
            _ => &[],
        };
        for &keyword in typed.iter().chain(AFTER.iter()) {
            if let Some(value) = schema.get(keyword)
                && self.opis_keyword(schema, keyword, value, base, instance, path, leaves)?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn passes(&self, schema: &Value, base: &str, instance: &Value) -> Result<bool, SchemaError> {
        Ok(!self.opis(schema, base, instance, "", &mut Vec::new())?)
    }

    #[allow(clippy::too_many_arguments)]
    fn opis_keyword(
        &self,
        schema: &Value,
        keyword: &str,
        value: &Value,
        base: &str,
        instance: &Value,
        path: &str,
        leaves: &mut Leaves,
    ) -> Result<bool, SchemaError> {
        let message = match keyword {
            "minLength" | "maxLength" => {
                let (Value::String(s), Some(limit)) = (instance, count(value)) else {
                    return Ok(false);
                };
                let n = s.chars().count();
                match keyword {
                    "minLength" if n < limit => format!("Minimum string length is {limit}, found {n}"),
                    "maxLength" if n > limit => format!("Maximum string length is {limit}, found {n}"),
                    _ => return Ok(false),
                }
            }
            "pattern" => {
                let (Value::String(s), Some(pattern)) = (instance, value.as_str()) else {
                    return Ok(false);
                };
                let ascii = self.patterns[pattern].1.as_ref().ok_or_else(|| {
                    SchemaError(format!(
                        "the pattern {pattern} has no ASCII reading, as PCRE gives it, so the check stops"
                    ))
                })?;
                if ascii.is_match(s) {
                    return Ok(false);
                }
                format!("The string should match pattern: {pattern}")
            }
            "minimum" | "maximum" => {
                let (Some(n), Some(limit)) = (instance.as_f64(), value.as_f64()) else {
                    return Ok(false);
                };
                match keyword {
                    "minimum" if n < limit => format!("Number must be greater than or equal to {}", write(value)),
                    "maximum" if n > limit => format!("Number must be lower than or equal to {}", write(value)),
                    _ => return Ok(false),
                }
            }
            "minItems" | "maxItems" => {
                let (Some(items), Some(limit)) = (instance.as_array(), count(value)) else {
                    return Ok(false);
                };
                let n = items.len();
                match keyword {
                    "minItems" if n < limit => format!("Array should have at least {limit} items, {n} found"),
                    "maxItems" if n > limit => format!("Array should have at most {limit} items, {n} found"),
                    _ => return Ok(false),
                }
            }
            "uniqueItems" => {
                let items = instance.as_array().unwrap_or_default();
                let repeated = *value == Value::Bool(true)
                    && items
                        .iter()
                        .enumerate()
                        .any(|(i, a)| items[i + 1..].iter().any(|b| equal(a, b)));
                if !repeated {
                    return Ok(false);
                }
                "Array must have unique items".into()
            }
            "contains" => {
                return Err(SchemaError(
                    "'contains' is not checked here as opis/json-schema checks it, so the check stops".into(),
                ));
            }
            "items" => match value {
                Value::Bool(true) => return Ok(false),
                Value::Bool(false) if instance.as_array().is_some_and(|a| !a.is_empty()) => {
                    "Array must be empty".into()
                }
                Value::Bool(false) => return Ok(false),
                _ => {
                    let items = instance.as_array().unwrap_or_default();
                    let children = items.iter().enumerate().map(|(i, item)| (i.to_string(), item));
                    return self.each(children, value, base, path, leaves);
                }
            },
            "minProperties" | "maxProperties" => {
                let (Some(members), Some(limit)) = (instance.as_object(), count(value)) else {
                    return Ok(false);
                };
                let n = members.len();
                match keyword {
                    "minProperties" if n < limit => format!("Object must have at least {limit} properties, {n} found"),
                    "maxProperties" if n > limit => format!("Object must have at most {limit} properties, {n} found"),
                    _ => return Ok(false),
                }
            }
            "required" => {
                let missing: Vec<&str> = strings(value)
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|name| !instance.has(name))
                    .collect();
                if missing.is_empty() {
                    return Ok(false);
                }
                format!("The required properties ({}) are missing", missing.join(", "))
            }
            "dependentRequired" => {
                let missing = value.as_object().unwrap_or_default().iter().find_map(|(name, needs)| {
                    let need = instance.has(name).then(|| {
                        strings(needs)
                            .unwrap_or_default()
                            .into_iter()
                            .find(|need| !instance.has(need))
                    });
                    need.flatten().map(|need| (name, need))
                });
                let Some((name, need)) = missing else {
                    return Ok(false);
                };
                format!("'{need}' property is required by '{name}' property")
            }
            "properties" => {
                let members = instance.as_object().unwrap_or_default();
                let mut failed = 0;
                for (name, child) in value.as_object().unwrap_or_default() {
                    let Some((_, member)) = members.iter().find(|(n, _)| n == name) else {
                        continue;
                    };
                    if *child == Value::Bool(false) {
                        return fail(leaves, path, format!("Property '{name}' is not allowed"));
                    }
                    failed += usize::from(self.opis(child, base, member, &child_path(path, name), leaves)?);
                    if failed >= MAX_ERRORS {
                        break;
                    }
                }
                return Ok(failed > 0);
            }
            "additionalProperties" => {
                let known = schema.get("properties").and_then(Value::as_object).unwrap_or_default();
                let extra: Vec<&(String, Value)> = instance
                    .as_object()
                    .unwrap_or_default()
                    .iter()
                    .filter(|(name, _)| !known.iter().any(|(k, _)| k == name))
                    .collect();
                match value {
                    Value::Bool(true) => return Ok(false),
                    _ if extra.is_empty() => return Ok(false),
                    Value::Bool(false) => {
                        let names: Vec<&str> = extra.iter().map(|(name, _)| name.as_str()).collect();
                        format!("Additional object properties are not allowed: {}", names.join(", "))
                    }
                    _ => {
                        let children = extra.iter().map(|(name, member)| (name.clone(), member));
                        return self.each(children, value, base, path, leaves);
                    }
                }
            }
            "if" => {
                let branch = if self.passes(value, base, instance)? {
                    "then"
                } else {
                    "else"
                };
                return match schema.get(branch) {
                    Some(next) => self.opis(next, base, instance, path, leaves),
                    None => Ok(false),
                };
            }
            "allOf" => {
                for each in value.as_array().unwrap_or_default() {
                    if *each == Value::Bool(false) {
                        return fail(leaves, path, "The data should match all schemas".into());
                    }
                    let mut own = Vec::new();
                    if self.opis(each, base, instance, path, &mut own)? {
                        leaves.extend(own);
                        return Ok(true);
                    }
                }
                return Ok(false);
            }
            "anyOf" | "oneOf" => {
                let mut matched = 0;
                let mut tried = Vec::new();
                for each in value.as_array().unwrap_or_default() {
                    if *each == Value::Bool(false) {
                        continue;
                    }
                    let mut own = Vec::new();
                    if self.opis(each, base, instance, path, &mut own)? {
                        tried.extend(own);
                        continue;
                    }
                    matched += 1;
                    if keyword == "anyOf" {
                        return Ok(false);
                    }
                    if matched > 1 {
                        return fail(leaves, path, "The data should match exactly one schema".into());
                    }
                }
                if matched == 1 {
                    return Ok(false);
                }
                if tried.is_empty() {
                    return fail(leaves, path, one_of_message(keyword).into());
                }
                leaves.extend(tried);
                return Ok(true);
            }
            "not" => {
                if !self.passes(value, base, instance)? {
                    return Ok(false);
                }
                "The data must not match schema".into()
            }
            "$ref" => {
                let Some((id, target)) = value.as_str().and_then(|target| self.resolve(base, target)) else {
                    return Ok(false);
                };
                return self.opis(target, id, instance, path, leaves);
            }
            _ => return Ok(false),
        };
        fail(leaves, path, message)
    }

    fn each<'v>(
        &self,
        children: impl IntoIterator<Item = (String, &'v Value)>,
        schema: &Value,
        base: &str,
        path: &str,
        leaves: &mut Leaves,
    ) -> Result<bool, SchemaError> {
        let mut failed = 0;
        for (token, child) in children {
            failed += usize::from(self.opis(schema, base, child, &child_path(path, &token), leaves)?);
            if failed >= MAX_ERRORS {
                break;
            }
        }
        Ok(failed > 0)
    }
}

fn before(keyword: &str, value: &Value, instance: &Value) -> Result<Option<String>, SchemaError> {
    Ok(match keyword {
        "type" => {
            let names: Vec<&str> = match value {
                Value::Array(names) => names.iter().filter_map(Value::as_str).collect(),
                one => one.as_str().into_iter().collect(),
            };
            let data = data_type(instance);
            let held = names
                .iter()
                .any(|n| *n == data || (*n == "number" && data == "integer"));
            (!held).then(|| format!("The data ({data}) must match the type: {}", names.join(", ")))
        }
        "const" => (!equal(value, instance)).then(|| "The data must match the const value".into()),
        "enum" => {
            let held = value.as_array().unwrap_or_default().iter().any(|v| equal(v, instance));
            (!held).then(|| "The data should match one item from enum".into())
        }
        _ => {
            let format = value.as_str().unwrap_or_default();
            if format != "date" {
                return Err(SchemaError(format!(
                    "the format '{format}' is not checked here as opis/json-schema checks it, so the check stops"
                )));
            }
            match instance {
                Value::String(s) if !is_date(s) => Some("The data must match the 'date' format".into()),
                _ => None,
            }
        }
    })
}

#[allow(clippy::unnecessary_wraps)]
fn fail(leaves: &mut Leaves, path: &str, message: String) -> Result<bool, SchemaError> {
    leaves.push((path.to_string(), message));
    Ok(true)
}

fn one_of_message(keyword: &str) -> &'static str {
    if keyword == "anyOf" {
        "The data should match at least one schema"
    } else {
        "The data should match exactly one schema"
    }
}

fn child_path(path: &str, token: &str) -> String {
    format!("{path}/{}", token.replace('~', "~0").replace('/', "~1"))
}

/// A whole number is an `integer` to opis, written `1.0` or not.
fn data_type(instance: &Value) -> &'static str {
    match instance {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
        Value::Number(_) => {
            if instance.as_f64().is_some_and(|n| n.is_finite() && n.fract() == 0.0) {
                "integer"
            } else {
                "number"
            }
        }
    }
}

/// `YYYY-MM-DD` on the calendar, as PHP's `checkdate` reads it: years 1 onwards.
fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let number = |range: std::ops::Range<usize>| {
        b[range]
            .iter()
            .try_fold(0u32, |n, c| c.is_ascii_digit().then(|| n * 10 + u32::from(c - b'0')))
    };
    let (Some(year), Some(month), Some(day)) = (number(0..4), number(5..7), number(8..10)) else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    year >= 1 && (1..=days).contains(&day)
}
