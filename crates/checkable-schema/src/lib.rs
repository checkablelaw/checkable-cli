//! JSON Schema 2020-12, only as far as the standard's schemas use it. A keyword this validator does not implement
//! stops loading with an error that names the keyword and the schema: a keyword skipped in silence would let a new
//! schema pass files it should refuse.

mod opis;

use checkable_seal::{Value, parse, write};
use regex::Regex;
use std::collections::HashMap;

/// A pattern as Unicode reads it, and as PCRE without UCP reads it (`\d` ASCII digits only), where it has that reading.
type Pattern = (Regex, Option<Regex>);

const DRAFT: &str = "https://json-schema.org/draft/2020-12/schema";
const TYPES: &[&str] = &["null", "boolean", "object", "array", "number", "integer", "string"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaError(String);

impl std::fmt::Display for SchemaError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SchemaError {}

pub struct Schemas {
    by_id: HashMap<String, Value>,
    id_of: HashMap<String, String>,
    patterns: HashMap<String, Pattern>,
}

impl std::fmt::Debug for Schemas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Schemas")
            .field("names", &self.names())
            .finish_non_exhaustive()
    }
}

impl Schemas {
    /// Loads schemas by file name. Every schema declares 2020-12 and an `$id`, every `$ref` resolves and every
    /// keyword is one this validator implements, or loading fails.
    ///
    /// # Errors
    ///
    /// The first error, named with its place. Every file is read first, in the order given: one that is not JSON,
    /// lacks `$schema` 2020-12 or `$id`, or repeats a file name or an `$id` fails there. Then each schema is walked in
    /// the same order: a `$ref` that does not resolve or loops without reading into the value, a pattern that does
    /// not compile, or a keyword this validator does not implement.
    pub fn load<N: AsRef<str>, B: AsRef<[u8]>>(files: &[(N, B)]) -> Result<Self, SchemaError> {
        let mut by_id = HashMap::new();
        let mut id_of = HashMap::new();
        let mut ids = Vec::new();
        for (name, bytes) in files {
            let name = name.as_ref();
            let value = parse(bytes.as_ref()).map_err(|r| SchemaError(format!("{name}: {r}")))?;
            if value.get("$schema").and_then(Value::as_str) != Some(DRAFT) {
                return Err(SchemaError(format!("{name}: '$schema' is not {DRAFT}")));
            }
            let id = value
                .get("$id")
                .and_then(Value::as_str)
                .ok_or_else(|| SchemaError(format!("{name}: no '$id'")))?
                .to_string();
            if by_id.insert(id.clone(), value).is_some() {
                return Err(SchemaError(format!("{name}: '$id' {id} is given twice")));
            }
            if id_of.insert(name.to_string(), id.clone()).is_some() {
                return Err(SchemaError(format!("{name} is given twice")));
            }
            ids.push(id);
        }
        let mut schemas = Schemas {
            by_id,
            id_of,
            patterns: HashMap::new(),
        };
        let mut patterns = HashMap::new();
        for id in &ids {
            schemas.walk(&schemas.by_id[id], id, "#", true, &mut patterns)?;
        }
        schemas.patterns = patterns;
        Ok(schemas)
    }

    /// The file names of the loaded schemas, sorted.
    pub fn names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.id_of.keys().map(String::as_str).collect();
        names.sort_unstable();
        names
    }

    /// The `$id` of the schema of that file name.
    #[must_use]
    pub fn id(&self, name: &str) -> Option<&str> {
        self.id_of.get(name).map(String::as_str)
    }

    /// Every error the instance has against the schema of that file name, as `path: message`.
    ///
    /// # Errors
    ///
    /// When no schema of that file name is loaded.
    pub fn validate(&self, name: &str, instance: &Value) -> Result<Vec<String>, SchemaError> {
        let id = self
            .id_of
            .get(name)
            .ok_or_else(|| SchemaError(format!("no schema named {name}")))?;
        let mut errors = Vec::new();
        self.check(&self.by_id[id], id, instance, "", &mut errors);
        Ok(errors)
    }

    fn walk(
        &self,
        schema: &Value,
        id: &str,
        at: &str,
        root: bool,
        patterns: &mut HashMap<String, Pattern>,
    ) -> Result<(), SchemaError> {
        let members = match schema {
            Value::Bool(_) => return Ok(()),
            Value::Object(members) => members,
            _ => return Err(SchemaError(format!("{id}{at}: a schema is an object or a boolean"))),
        };
        let bad = |what: String| SchemaError(format!("{id}{at}: {what}"));
        for (keyword, value) in members {
            let here = format!("{at}/{keyword}");
            match keyword.as_str() {
                "$schema" | "$id" if root => {}
                "title" | "description" | "$comment" | "format" => {
                    value
                        .as_str()
                        .ok_or_else(|| bad(format!("'{keyword}' is not a string")))?;
                }
                "type" => {
                    let named = match value {
                        Value::Array(items) => items.iter().all(|n| n.as_str().is_some_and(|n| TYPES.contains(&n))),
                        one => one.as_str().is_some_and(|n| TYPES.contains(&n)),
                    };
                    if !named {
                        return Err(bad("'type' names an unknown type".into()));
                    }
                }
                "enum" => {
                    value.as_array().ok_or_else(|| bad("'enum' is not an array".into()))?;
                }
                "const" => {}
                "uniqueItems" => {
                    if !matches!(value, Value::Bool(_)) {
                        return Err(bad("'uniqueItems' is not a boolean".into()));
                    }
                }
                "properties" | "$defs" => {
                    let children = value
                        .as_object()
                        .ok_or_else(|| bad(format!("'{keyword}' is not an object")))?;
                    for (name, child) in children {
                        self.walk(child, id, &format!("{here}/{name}"), false, patterns)?;
                    }
                }
                "additionalProperties" | "items" | "contains" | "not" | "if" | "then" | "else" => {
                    self.walk(value, id, &here, false, patterns)?;
                }
                "allOf" | "anyOf" | "oneOf" => {
                    let items = value
                        .as_array()
                        .filter(|items| !items.is_empty())
                        .ok_or_else(|| bad(format!("'{keyword}' is not a non-empty array")))?;
                    for (i, child) in items.iter().enumerate() {
                        self.walk(child, id, &format!("{here}/{i}"), false, patterns)?;
                    }
                }
                "required" => {
                    strings(value).ok_or_else(|| bad("'required' is not an array of strings".into()))?;
                }
                "dependentRequired" => {
                    if !value
                        .as_object()
                        .is_some_and(|m| m.iter().all(|(_, v)| strings(v).is_some()))
                    {
                        return Err(bad("'dependentRequired' is not an object of arrays of strings".into()));
                    }
                }
                "minProperties" | "maxProperties" | "minItems" | "maxItems" | "minLength" | "maxLength" => {
                    count(value).ok_or_else(|| bad(format!("'{keyword}' is not a non-negative integer")))?;
                }
                "minimum" | "maximum" => {
                    value
                        .as_f64()
                        .ok_or_else(|| bad(format!("'{keyword}' is not a number")))?;
                }
                "pattern" => {
                    let pattern = value.as_str().ok_or_else(|| bad("'pattern' is not a string".into()))?;
                    let regex =
                        Regex::new(pattern).map_err(|e| bad(format!("'pattern' {pattern} does not compile: {e}")))?;
                    let ascii = Regex::new(&format!("(?-u){pattern}")).ok();
                    patterns.insert(pattern.to_string(), (regex, ascii));
                }
                "$ref" => {
                    let target = value.as_str().ok_or_else(|| bad("'$ref' is not a string".into()))?;
                    self.resolve(id, target)
                        .ok_or_else(|| bad(format!("'$ref' {target} does not resolve")))?;
                    if self.loops(schema, id, &mut Vec::new()) {
                        return Err(bad(format!(
                            "'$ref' {target} loops back to this schema without reading into the value"
                        )));
                    }
                }
                other => {
                    return Err(bad(format!(
                        "the keyword '{other}' is not implemented by this validator, so the check stops"
                    )));
                }
            }
        }
        Ok(())
    }

    /// Whether applying the schema can come back to a schema on `path` while it still looks at the same value: by
    /// `$ref`, `allOf`, `anyOf`, `oneOf`, `not`, `if`, `then` or `else`. Such a loop never ends, while one that goes
    /// through `properties` or `items` ends with the value.
    fn loops<'a>(&'a self, schema: &'a Value, base: &'a str, path: &mut Vec<&'a Value>) -> bool {
        if path.iter().any(|on| std::ptr::eq(*on, schema)) {
            return true;
        }
        let Some(members) = schema.as_object() else {
            return false;
        };
        path.push(schema);
        let found = members.iter().any(|(keyword, value)| match keyword.as_str() {
            "$ref" => value
                .as_str()
                .and_then(|target| self.resolve(base, target))
                .is_some_and(|(id, target)| self.loops(target, id, path)),
            "allOf" | "anyOf" | "oneOf" => value
                .as_array()
                .unwrap_or_default()
                .iter()
                .any(|child| self.loops(child, base, path)),
            "not" | "if" | "then" | "else" => self.loops(value, base, path),
            _ => false,
        });
        path.pop();
        found
    }

    /// Resolves a `$ref` to a schema `walk` has vetted: the pointer may step only through places that hold schemas, so a
    /// reference into a `const`, an `enum` or a plain name fragment does not resolve.
    fn resolve(&self, base: &str, target: &str) -> Option<(&str, &Value)> {
        let (document, pointer) = target.split_once('#').unwrap_or((target, ""));
        let id = if document.is_empty() {
            base.to_string()
        } else if document.contains("://") {
            document.to_string()
        } else {
            format!("{}{document}", &base[..=base.rfind('/')?])
        };
        let (id, root) = self.by_id.get_key_value(&id)?;
        let mut tokens = pointer.split('/').map(|t| t.replace("~1", "/").replace("~0", "~"));
        if !tokens.next()?.is_empty() {
            return None;
        }
        let mut at = root;
        while let Some(keyword) = tokens.next() {
            let held = at.get(&keyword)?;
            at = match keyword.as_str() {
                "$defs" | "properties" => held.get(&tokens.next()?)?,
                "allOf" | "anyOf" | "oneOf" => held.as_array()?.get(index(&tokens.next()?)?)?,
                "items" | "additionalProperties" | "contains" | "not" | "if" | "then" | "else" => held,
                _ => return None,
            };
        }
        Some((id, at))
    }

    fn valid(&self, schema: &Value, base: &str, instance: &Value) -> bool {
        let mut errors = Vec::new();
        self.check(schema, base, instance, "", &mut errors);
        errors.is_empty()
    }

    fn check(&self, schema: &Value, base: &str, instance: &Value, path: &str, errors: &mut Vec<String>) {
        let members = match schema {
            Value::Object(members) => members,
            Value::Bool(false) => return errors.push(format!("{path}: no value is allowed here")),
            _ => return,
        };
        for (keyword, value) in members {
            if let Some(message) = self.keyword(schema, keyword, value, base, instance, path, errors) {
                errors.push(format!("{path}: {message}"));
            }
        }
    }

    /// Applies one keyword. Keywords that hold subschemas report into `errors` with the path of the member at fault;
    /// the others return their message.
    #[allow(clippy::too_many_arguments)]
    fn keyword(
        &self,
        schema: &Value,
        keyword: &str,
        value: &Value,
        base: &str,
        instance: &Value,
        path: &str,
        errors: &mut Vec<String>,
    ) -> Option<String> {
        let fails = |broken: bool, message: String| broken.then_some(message);
        match keyword {
            "type" => {
                let ok = match value {
                    Value::Array(names) => names.iter().any(|n| n.as_str().is_some_and(|n| is_type(instance, n))),
                    one => one.as_str().is_some_and(|n| is_type(instance, n)),
                };
                fails(!ok, format!("is not of type {}", write(value)))
            }
            "enum" => {
                let ok = value.as_array().unwrap_or_default().iter().any(|v| equal(v, instance));
                fails(!ok, format!("is not one of {}", write(value)))
            }
            "const" => fails(!equal(value, instance), format!("was expected to be {}", write(value))),
            "minLength" | "maxLength" => {
                let Value::String(s) = instance else { return None };
                let (n, limit) = (s.chars().count(), count(value)?);
                fails(
                    if keyword == "minLength" { n < limit } else { n > limit },
                    format!("has {n} characters, {keyword} is {limit}"),
                )
            }
            "pattern" => {
                let Value::String(s) = instance else { return None };
                let pattern = value.as_str()?;
                fails(
                    !self.patterns[pattern].0.is_match(s),
                    format!("does not match {pattern}"),
                )
            }
            "minimum" | "maximum" => {
                let (n, limit) = (instance.as_f64()?, value.as_f64()?);
                fails(
                    if keyword == "minimum" { n < limit } else { n > limit },
                    format!("is past its {keyword} of {limit}"),
                )
            }
            "required" => {
                instance.as_object()?;
                let missing: Vec<&str> = strings(value)?.into_iter().filter(|name| !instance.has(name)).collect();
                fails(
                    !missing.is_empty(),
                    format!("lacks the required {}", missing.join(", ")),
                )
            }
            "dependentRequired" => {
                instance.as_object()?;
                let missing: Vec<String> = value
                    .as_object()?
                    .iter()
                    .filter(|(name, _)| instance.has(name))
                    .flat_map(|(name, needs)| {
                        strings(needs)
                            .unwrap_or_default()
                            .into_iter()
                            .filter(|need| !instance.has(need))
                            .map(move |need| format!("{need} (for {name})"))
                    })
                    .collect();
                fails(!missing.is_empty(), format!("lacks {}", missing.join(", ")))
            }
            "minProperties" | "maxProperties" => {
                let (n, limit) = (instance.as_object()?.len(), count(value)?);
                fails(
                    if keyword == "minProperties" {
                        n < limit
                    } else {
                        n > limit
                    },
                    format!("has {n} properties, {keyword} is {limit}"),
                )
            }
            "minItems" | "maxItems" => {
                let (n, limit) = (instance.as_array()?.len(), count(value)?);
                fails(
                    if keyword == "minItems" { n < limit } else { n > limit },
                    format!("has {n} items, {keyword} is {limit}"),
                )
            }
            "uniqueItems" => {
                let items = instance.as_array()?;
                let repeated = *value == Value::Bool(true)
                    && items
                        .iter()
                        .enumerate()
                        .any(|(i, a)| items[i + 1..].iter().any(|b| equal(a, b)));
                fails(repeated, "has an item twice".into())
            }
            "allOf" => {
                for each in value.as_array()? {
                    self.check(each, base, instance, path, errors);
                }
                None
            }
            "anyOf" | "oneOf" => {
                let all = value.as_array()?;
                let held = all.iter().filter(|each| self.valid(each, base, instance)).count();
                fails(
                    if keyword == "anyOf" { held == 0 } else { held != 1 },
                    format!("{held} of {} schemas in '{keyword}' hold", all.len()),
                )
            }
            "not" => fails(
                self.valid(value, base, instance),
                "is valid under the 'not' schema".into(),
            ),
            "if" => {
                let branch = if self.valid(value, base, instance) {
                    "then"
                } else {
                    "else"
                };
                if let Some(next) = schema.get(branch) {
                    self.check(next, base, instance, path, errors);
                }
                None
            }
            "properties" => {
                let members = instance.as_object()?;
                for (name, child) in value.as_object()? {
                    if let Some((_, member)) = members.iter().find(|(n, _)| n == name) {
                        self.check(child, base, member, &format!("{path}/{name}"), errors);
                    }
                }
                None
            }
            "additionalProperties" => {
                let known = schema.get("properties").and_then(Value::as_object).unwrap_or_default();
                for (name, member) in instance.as_object()? {
                    if !known.iter().any(|(k, _)| k == name) {
                        self.check(value, base, member, &format!("{path}/{name}"), errors);
                    }
                }
                None
            }
            "items" => {
                for (i, item) in instance.as_array()?.iter().enumerate() {
                    self.check(value, base, item, &format!("{path}/{i}"), errors);
                }
                None
            }
            "contains" => {
                let held = instance.as_array()?.iter().any(|item| self.valid(value, base, item));
                fails(!held, "holds no item that matches 'contains'".into())
            }
            "$ref" => {
                let (id, target) = self.resolve(base, value.as_str()?)?;
                self.check(target, id, instance, path, errors);
                None
            }
            "$schema" | "$id" | "title" | "description" | "$comment" | "format" | "$defs" | "then" | "else" => None,
            other => Some(format!(
                "the keyword '{other}' in {base} is not implemented by this validator, so the check stops"
            )),
        }
    }
}

/// An array index as RFC 6901 writes it: digits, and no leading zero unless it is `0`.
fn index(token: &str) -> Option<usize> {
    let canonical = token == "0" || (!token.starts_with('0') && token.bytes().all(|b| b.is_ascii_digit()));
    canonical.then(|| token.parse().ok()).flatten()
}

fn strings(value: &Value) -> Option<Vec<&str>> {
    value.as_array()?.iter().map(Value::as_str).collect()
}

fn count(value: &Value) -> Option<usize> {
    match value {
        Value::Number(n) => n.as_str().parse().ok(),
        _ => None,
    }
}

fn is_type(instance: &Value, name: &str) -> bool {
    match (name, instance) {
        ("null", Value::Null) | ("boolean", Value::Bool(_)) | ("object", Value::Object(_)) => true,
        ("array", Value::Array(_)) | ("string", Value::String(_)) | ("number", Value::Number(_)) => true,
        ("integer", Value::Number(_)) => instance.as_f64().is_some_and(|n| n.is_finite() && n.fract() == 0.0),
        _ => false,
    }
}

/// JSON equality: numbers by value, objects regardless of member order.
pub(crate) fn equal(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(_), Value::Number(_)) => a.as_f64() == b.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| equal(p, q)),
        (Value::Object(x), Value::Object(_)) => {
            x.len() == b.as_object().map_or(0, <[_]>::len)
                && x.iter().all(|(name, v)| b.get(name).is_some_and(|w| equal(v, w)))
        }
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schema(text: &str) -> [(&str, &str); 1] {
        [("t.schema.json", text)]
    }

    #[test]
    fn an_unknown_keyword_stops_the_check_and_is_named() {
        let error = Schemas::load(&schema(
            r#"{"$schema":"https://json-schema.org/draft/2020-12/schema","$id":"https://x.test/t.schema.json",
               "properties":{"a":{"type":"string","maxContains":2}}}"#,
        ))
        .expect_err("an unknown keyword is refused");
        assert!(error.0.contains("'maxContains'"), "{error}");
        assert!(
            error.0.contains("https://x.test/t.schema.json#/properties/a"),
            "{error}"
        );
    }

    #[test]
    fn max_properties_counts_every_member_and_allows_the_limit() {
        let schemas = Schemas::load(&schema(
            r#"{"$schema":"https://json-schema.org/draft/2020-12/schema","$id":"https://x.test/t.schema.json",
               "maxProperties":2}"#,
        ))
        .unwrap();
        let errors = |text: &str| {
            schemas
                .validate("t.schema.json", &parse(text.as_bytes()).unwrap())
                .unwrap()
        };
        assert!(errors(r#"{"a":1,"b":2}"#).is_empty());
        assert_eq!(
            errors(r#"{"a":1,"b":2,"c":3}"#),
            [": has 3 properties, maxProperties is 2"]
        );
        assert!(errors("[1,2,3]").is_empty());
    }

    fn load_error(files: &[(&str, &str)]) -> String {
        Schemas::load(files).expect_err("the schemas are refused").to_string()
    }

    const HEAD: &str = r#""$schema":"https://json-schema.org/draft/2020-12/schema""#;

    #[test]
    fn a_duplicate_id_is_refused() {
        let schema = format!(r#"{{{HEAD},"$id":"https://x.test/t.schema.json"}}"#);
        let error = load_error(&[("a.schema.json", &schema), ("b.schema.json", &schema)]);
        assert!(
            error.contains("b.schema.json") && error.contains("given twice"),
            "{error}"
        );
    }

    #[test]
    fn a_ref_into_a_value_that_is_not_a_schema_is_refused() {
        let error = load_error(&[(
            "t.schema.json",
            &format!(
                r##"{{{HEAD},"$id":"https://x.test/t.schema.json","$ref":"#/$defs/x/const",
                     "$defs":{{"x":{{"const":{{"type":"string","maxContains":1}}}}}}}}"##
            ),
        )]);
        assert!(error.contains("#/$defs/x/const"), "{error}");
    }

    #[test]
    fn a_fragment_that_is_not_a_pointer_is_refused() {
        let error = load_error(&[(
            "t.schema.json",
            &format!(r##"{{{HEAD},"$id":"https://x.test/t.schema.json","$ref":"#foo"}}"##),
        )]);
        assert!(error.contains("'$ref' #foo does not resolve"), "{error}");
    }

    #[test]
    fn the_first_bad_schema_in_file_order_is_named() {
        let bad = |n: u8| format!(r#"{{{HEAD},"$id":"https://x.test/{n}.schema.json","bogus{n}":1}}"#);
        for _ in 0..8 {
            let error = load_error(&[("1.schema.json", &bad(1)), ("2.schema.json", &bad(2))]);
            assert!(error.contains("'bogus1'"), "{error}");
        }
    }

    #[test]
    fn a_ref_that_loops_without_reading_the_value_is_refused() {
        for body in [
            r##""$ref":"#""##,
            r##""allOf":[{"type":"object"},{"$ref":"#"}]"##,
            r##""$ref":"#/$defs/loop","$defs":{"loop":{"$ref":"#/$defs/loop"}}"##,
            r##""properties":{"a":{"$ref":"#/$defs/x"}},"$defs":{"x":{"not":{"$ref":"#/$defs/x"}}}"##,
        ] {
            let error = load_error(&[(
                "t.schema.json",
                &format!(r#"{{{HEAD},"$id":"https://x.test/t.schema.json",{body}}}"#),
            )]);
            assert!(error.contains("loops"), "{body}: {error}");
        }
    }

    #[test]
    fn a_ref_that_reads_into_the_value_may_recurse() {
        let tree = format!(
            r##"{{{HEAD},"$id":"https://x.test/t.schema.json","type":"object",
                 "properties":{{"child":{{"$ref":"#"}}}},"additionalProperties":false}}"##
        );
        let schemas = Schemas::load(&[("t.schema.json", tree.as_str())]).unwrap();
        let ok = parse(br#"{"child":{"child":{}}}"#).unwrap();
        let bad = parse(br#"{"child":{"child":{"x":1}}}"#).unwrap();
        assert!(schemas.validate("t.schema.json", &ok).unwrap().is_empty());
        assert!(!schemas.validate("t.schema.json", &bad).unwrap().is_empty());
    }

    #[test]
    fn a_file_name_given_twice_is_refused() {
        let a = format!(r#"{{{HEAD},"$id":"https://x.test/a.schema.json"}}"#);
        let b = format!(r#"{{{HEAD},"$id":"https://x.test/b.schema.json"}}"#);
        let error = load_error(&[("a.schema.json", &a), ("a.schema.json", &b)]);
        assert!(error.contains("a.schema.json is given twice"), "{error}");
    }

    #[test]
    fn a_ref_steps_through_every_place_that_holds_a_schema() {
        let schema = format!(
            r##"{{{HEAD},"$id":"https://x.test/t.schema.json",
                 "properties":{{"p":{{"type":"string"}}}},"items":{{"type":"integer"}},
                 "allOf":[{{}},{{"type":"boolean"}}],"$defs":{{"a/b":{{"type":"null"}}}}}}"##
        );
        let cases = [
            ("#/properties/p", r#""x""#, "1"),
            ("#/items", "1", r#""x""#),
            ("#/allOf/1", "true", "1"),
            ("#/$defs/a~1b", "null", "1"),
        ];
        let mut files = vec![("t.schema.json".to_string(), schema)];
        for (n, (target, _, _)) in cases.iter().enumerate() {
            files.push((
                format!("r{n}.schema.json"),
                format!(r#"{{{HEAD},"$id":"https://x.test/r{n}.schema.json","$ref":"t.schema.json{target}"}}"#),
            ));
        }
        let schemas = Schemas::load(&files).unwrap();
        for (n, (target, good, wrong)) in cases.iter().enumerate() {
            let name = format!("r{n}.schema.json");
            let errors = |text: &str| schemas.validate(&name, &parse(text.as_bytes()).unwrap()).unwrap();
            assert!(errors(good).is_empty(), "{target} {good}");
            assert!(!errors(wrong).is_empty(), "{target} {wrong}");
        }
    }

    #[test]
    fn an_array_index_in_a_ref_is_written_as_rfc_6901_writes_it() {
        for target in ["#/allOf/+1", "#/allOf/01"] {
            let error = load_error(&[(
                "t.schema.json",
                &format!(
                    r#"{{{HEAD},"$id":"https://x.test/t.schema.json","allOf":[{{}},{{}}],"$defs":{{"r":{{"$ref":"{target}"}}}}}}"#
                ),
            )]);
            assert!(error.contains("does not resolve"), "{target}: {error}");
        }
    }

    fn opis(schema_text: &str, instance: &str) -> Vec<String> {
        let schemas = Schemas::load(&schema(&format!(
            r#"{{{HEAD},"$id":"https://x.test/t.schema.json",{schema_text}}}"#
        )))
        .unwrap();
        schemas
            .errors_as_opis("t.schema.json", &parse(instance.as_bytes()).unwrap())
            .unwrap()
    }

    #[test]
    fn opis_applies_type_before_the_object_keywords_and_stops_at_the_first_that_fails() {
        let schema = r#""required":["a"],"type":"object""#;
        assert_eq!(opis(schema, "[]"), ["/: The data (array) must match the type: object"]);
        assert_eq!(opis(schema, "{}"), ["/: The required properties (a) are missing"]);
        assert_eq!(
            opis(r#""type":["string","null"]"#, "1.0"),
            ["/: The data (integer) must match the type: string, null"]
        );
    }

    #[test]
    fn opis_lists_every_missing_property_in_the_order_required_gives() {
        assert_eq!(
            opis(r#""required":["b","a","c"]"#, r#"{"a":1}"#),
            ["/: The required properties (b, c) are missing"]
        );
    }

    #[test]
    fn opis_checks_a_date_against_the_calendar() {
        let schema = r#""type":"string","format":"date""#;
        assert!(opis(schema, r#""2024-02-29""#).is_empty());
        for wrong in [
            r#""2026-02-30""#,
            r#""0000-01-01""#,
            r#""2026-1-01""#,
            r#""2026-01-01\n""#,
        ] {
            assert_eq!(
                opis(schema, wrong),
                ["/: The data must match the 'date' format"],
                "{wrong}"
            );
        }
        assert!(opis(r#""format":"date""#, "1").is_empty());
    }

    #[test]
    fn opis_reports_the_leaves_of_each_branch_where_no_branch_of_one_of_holds() {
        let schema = r#""oneOf":[{"type":"string"},{"type":"object","required":["x"]}]"#;
        assert_eq!(
            opis(schema, "{}"),
            [
                "/: The data (object) must match the type: string",
                "/: The required properties (x) are missing"
            ]
        );
        assert_eq!(
            opis(r#""oneOf":[{},{"type":"integer"}]"#, "1"),
            ["/: The data should match exactly one schema"]
        );
    }

    #[test]
    fn opis_groups_by_pointer_in_the_order_the_schema_names_its_properties() {
        let schema = r#""properties":{"b":{"type":"string"},"a":{"type":"string","minLength":3}},
                        "additionalProperties":false"#;
        assert_eq!(
            opis(schema, r#"{"a":"x","b":1,"c":2}"#),
            [
                "/b: The data (integer) must match the type: string",
                "/a: Minimum string length is 3, found 1"
            ]
        );
        assert_eq!(
            opis(schema, r#"{"a":"xyz","c":2,"d":3}"#),
            ["/: Additional object properties are not allowed: c, d"]
        );
    }

    #[test]
    fn opis_finds_a_repeated_item_and_stops_at_twenty_errors_in_one_array() {
        assert_eq!(
            opis(r#""uniqueItems":true"#, r#"[1,{"a":[2]},1.0]"#),
            ["/: Array must have unique items"]
        );
        let many = format!("[{}]", vec!["1"; 25].join(","));
        assert_eq!(opis(r#""items":{"type":"string"}"#, &many).len(), 20);
    }

    #[test]
    fn unique_items_refuses_an_item_twice_with_numbers_compared_by_value() {
        let schemas = Schemas::load(&schema(&format!(
            r#"{{{HEAD},"$id":"https://x.test/t.schema.json","uniqueItems":true}}"#
        )))
        .unwrap();
        let errors = |text: &str| {
            schemas
                .validate("t.schema.json", &parse(text.as_bytes()).unwrap())
                .unwrap()
        };
        assert!(errors(r#"[1,"1",{"a":1},{"a":2}]"#).is_empty());
        assert_eq!(errors("[1,2,1.0]"), [": has an item twice"]);
    }

    #[test]
    fn opis_stops_on_a_format_it_does_not_implement() {
        let schemas = Schemas::load(&schema(&format!(
            r#"{{{HEAD},"$id":"https://x.test/t.schema.json","format":"uri"}}"#
        )))
        .unwrap();
        let error = schemas
            .errors_as_opis("t.schema.json", &Value::str("x"))
            .expect_err("an unknown format stops the check");
        assert!(error.to_string().contains("'uri'"), "{error}");
    }

    #[test]
    fn a_pattern_matches_the_whole_value_with_no_trailing_line_feed() {
        let schemas = Schemas::load(&schema(
            r#"{"$schema":"https://json-schema.org/draft/2020-12/schema","$id":"https://x.test/t.schema.json",
               "type":"string","pattern":"^sha256:[0-9a-f]{4}$"}"#,
        ))
        .unwrap();
        assert!(
            schemas
                .validate("t.schema.json", &Value::str("sha256:00ff"))
                .unwrap()
                .is_empty()
        );
        assert!(
            !schemas
                .validate("t.schema.json", &Value::str("sha256:00ff\n"))
                .unwrap()
                .is_empty()
        );
    }
}
