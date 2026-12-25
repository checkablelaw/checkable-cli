//! The check of a standard's folder: its vectors against its schemas, every citation re-hashed from the publisher's
//! bytes, every resolution replayed, the fault rows and the controls. It does what `checker/check.py` in
//! `checkablelaw/vlrs` does, with the same labels, so the two outputs compare line by line.

use crate::WITHOUT_RULES;
use crate::replay::{Replayed, ended_on, replay};
use crate::rules::{Broken, end_rules, flat, id_rules, rules};
use crate::tag::{number_in_words, words};
use checkable_schema::Schemas;
use checkable_seal::{Fingerprint, Value, parse};
use std::collections::HashMap;
use std::fmt::Write as _;

/// Where the publisher's bytes come from: a cache on disk, the publisher itself, or nothing.
pub trait Publisher {
    /// The document whose fingerprint is `fingerprint`, as served at `url`.
    ///
    /// # Errors
    ///
    /// When the bytes are not at hand and may not or could not be fetched.
    fn document(&mut self, fingerprint: &str, url: &str) -> Result<Vec<u8>, String>;

    /// A regulation's manifest, as served at `url` when it was first read.
    ///
    /// # Errors
    ///
    /// When the bytes are not at hand and may not or could not be fetched.
    fn manifest(&mut self, regulation: &str, url: &str) -> Result<Vec<u8>, String>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    Fail,
    /// A manifest the publisher has since served anew: not checkable, and no failure (core 4.4).
    Skip,
    /// A heading or a remark: neither a pass nor a failure.
    Note,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub status: Status,
    pub label: String,
    pub problems: Vec<String>,
}

#[derive(Debug, Default)]
pub struct Report {
    pub lines: Vec<Line>,
    pub vectors: usize,
    pub rows: Vec<Value>,
}

impl Report {
    pub fn report(&mut self, label: impl Into<String>, problems: Vec<String>) {
        let status = if problems.is_empty() { Status::Ok } else { Status::Fail };
        self.lines.push(Line {
            status,
            label: label.into(),
            problems,
        });
    }

    fn refused(&mut self, label: &str, errors: &[String]) {
        self.report(
            format!("  refused: {label}"),
            if errors.is_empty() {
                vec!["accepted".into()]
            } else {
                vec![]
            },
        );
    }

    pub fn note(&mut self, label: impl Into<String>) {
        self.lines.push(Line {
            status: Status::Note,
            label: label.into(),
            problems: vec![],
        });
    }

    #[must_use]
    pub fn failures(&self) -> usize {
        self.lines.iter().filter(|l| l.status == Status::Fail).count()
    }

    #[must_use]
    pub fn skips(&self) -> usize {
        self.lines.iter().filter(|l| l.status == Status::Skip).count()
    }

    #[must_use]
    pub fn passed(&self) -> bool {
        self.failures() == 0
    }
}

/// Checks vectors against the schemas and the publisher's bytes. `documents` maps a document's fingerprint to the
/// address the vectors give for it.
pub struct Vectors<'a> {
    schemas: &'a Schemas,
    version: &'a str,
    documents: HashMap<String, String>,
}

impl std::fmt::Debug for Vectors<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vectors")
            .field("version", &self.version)
            .field("documents", &self.documents.len())
            .finish_non_exhaustive()
    }
}

impl<'a> Vectors<'a> {
    /// A checker against `schemas` of the standard's `version`, which every file's `standard` must name (core 9).
    #[must_use]
    pub fn new(schemas: &'a Schemas, version: &'a str, vectors: &[(String, Value)]) -> Self {
        let documents = vectors
            .iter()
            .flat_map(|(_, v)| v.get("sources").and_then(Value::as_array).unwrap_or_default())
            .filter(|s| s.get("role").and_then(Value::as_str) == Some("document"))
            .filter_map(|s| Some((text(s, "fingerprint")?.to_string(), text(s, "url")?.to_string())))
            .collect();
        Vectors {
            schemas,
            version,
            documents,
        }
    }

    /// Reports whether the version at `path` in `doc` is the version checked against (core 9). The schemas accept any
    /// version's number, so this line is what fails a file made under another. A file that names no version, where its
    /// schema allows that, names no other one and gets no line.
    pub fn check_version(&self, label: &str, doc: &Value, path: &[&str], report: &mut Report) {
        if doc.at(path).is_some() {
            report.report(
                format!("{label} names the version checked, {}", self.version),
                self.other_version(doc, path),
            );
        }
    }

    /// Whether the version checked against has the rules of core 10.5: 0.1.0-beta.2 and later (core 9).
    #[must_use]
    pub fn has_rules(&self) -> bool {
        !WITHOUT_RULES.contains(&self.version)
    }

    /// Reports the rules of 10.5 a row in fault-row columns breaks, on one line, where the version has them.
    pub fn check_rules(&self, label: &str, row: &Value, report: &mut Report) {
        if self.has_rules() {
            report.report(format!("{label} meets the rules of 10.5"), broken(rules(row)));
        }
    }

    fn other_version(&self, doc: &Value, path: &[&str]) -> Vec<String> {
        match doc.at(path).map(Value::as_str) {
            Some(Some(v)) if v == self.version => vec![],
            Some(Some(v)) => vec![format!("names {v}, not {}", self.version)],
            Some(None) => vec!["its standard is not a string".into()],
            None => vec!["names no version".into()],
        }
    }

    fn errors(&self, schema: &str, doc: &Value) -> Vec<String> {
        self.schemas
            .validate(schema, doc)
            .unwrap_or_else(|e| vec![e.to_string()])
    }

    /// Checks one vector and returns the fault row it gives, where its resolution is a fault.
    pub fn check(&self, name: &str, v: &Value, publisher: &mut dyn Publisher, report: &mut Report) -> Option<Value> {
        report.report(
            format!("{name} against vector.schema.json"),
            self.errors("vector.schema.json", v),
        );
        self.check_version(name, v, &["standard"], report);
        let expected = v.get("expected");
        if let Some(rows) = expected.and_then(|e| e.get("rows")) {
            self.rows_vector(name, rows, expected.and_then(|e| e.get("fails")), report);
            return None;
        }
        let mut cites: Vec<&Value> = expected.and_then(|e| e.get("citation")).into_iter().collect();
        cites.extend(
            expected
                .and_then(|e| e.get("citations"))
                .and_then(Value::as_array)
                .unwrap_or_default(),
        );
        let mut problems = Vec::new();
        let mut row = None;

        if let Some(reference) = expected.and_then(|e| e.get("reference")) {
            report.report(
                self.replay_label(name, reference),
                self.replay_problems(reference, publisher),
            );
            self.ended_on_line(name, reference, report);
            self.tag_check_line(name, reference, publisher, report);
            self.check_rules(name, &flat(reference), report);
            cites.extend(reference.get("source"));
            cites.extend(reference.at(&["resolution", "target_citation"]));
            if matches!(
                reference.at(&["resolution", "result"]).and_then(Value::as_str),
                Some("dangling" | "resolved_at_other_date")
            ) {
                match fault_row(v) {
                    Ok(r) => row = Some(r),
                    Err(e) => problems.push(format!("fault row: {e}")),
                }
            }
        }
        for c in &cites {
            if let Err(e) = self.citation(c, publisher) {
                problems.push(e);
            }
        }
        for s in v.get("sources").and_then(Value::as_array).unwrap_or_default() {
            self.source(name, s, publisher, report, &mut problems);
        }
        report.report(
            format!(
                "{name} {} citation(s): fingerprint and span re-hashed from the publisher bytes",
                cites.len()
            ),
            problems,
        );
        row
    }

    /// Checks that a vector of rows breaks exactly the rules of 10.5 it lists in `fails`, over its rows together
    /// (11.2).
    fn rows_vector(&self, name: &str, rows: &Value, fails: Option<&Value>, report: &mut Report) {
        let rows = rows.as_array().unwrap_or_default();
        let ids: Vec<Option<&Value>> = rows.iter().map(|r| r.get("id")).collect();
        let mut found: Vec<u8> = rows
            .iter()
            .flat_map(rules)
            .chain(id_rules(&ids))
            .chain(end_rules(rows))
            .map(|(n, _)| n)
            .collect();
        found.sort_unstable();
        found.dedup();
        let listed: Vec<String> = fails
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .map(|n| match n {
                Value::Number(n) => n.to_string(),
                other => checkable_seal::write(other),
            })
            .collect();
        let mut wanted: Vec<f64> = fails
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_f64)
            .collect();
        wanted.sort_by(f64::total_cmp);
        let same = wanted.len() == listed.len()
            && wanted.len() == found.len()
            && wanted.iter().zip(&found).all(|(w, f)| *w == f64::from(*f));
        let label = if listed.is_empty() {
            format!("{name} breaks no rule of 10.5")
        } else {
            format!("{name} breaks rule(s) {} of 10.5", listed.join(", "))
        };
        let found: Vec<String> = found.iter().map(u8::to_string).collect();
        report.report(
            label,
            if same {
                vec![]
            } else {
                vec![format!("breaks [{}]", found.join(", "))]
            },
        );
    }

    /// Checks a document against one of the schemas and nothing else.
    pub fn check_schema(&self, name: &str, schema: &str, doc: &Value, report: &mut Report) {
        report.report(format!("{name} against {schema}"), self.errors(schema, doc));
    }

    /// Checks a citation: its schema, then the check of core 5.4 against the publisher's bytes.
    pub fn check_citation(&self, name: &str, c: &Value, publisher: &mut dyn Publisher, report: &mut Report) {
        self.check_schema(name, "citation.schema.json", c, report);
        let rehashed = self.citation(c, publisher).err().into_iter().collect();
        report.report(
            format!("{name}: fingerprint and span re-hashed from the publisher bytes"),
            rehashed,
        );
    }

    /// Checks a reference: its schema, the replay of its resolution where it has one, and every citation it rests on.
    pub fn check_reference(&self, name: &str, reference: &Value, publisher: &mut dyn Publisher, report: &mut Report) {
        self.check_schema(name, "reference.schema.json", reference, report);
        if reference.has("resolution") {
            report.report(
                self.replay_label(name, reference),
                self.replay_problems(reference, publisher),
            );
        }
        let cites: Vec<&Value> = reference
            .get("source")
            .into_iter()
            .chain(reference.at(&["resolution", "target_citation"]))
            .collect();
        let problems = cites.iter().filter_map(|c| self.citation(c, publisher).err()).collect();
        report.report(
            format!(
                "{name} {} citation(s): fingerprint and span re-hashed from the publisher bytes",
                cites.len()
            ),
            problems,
        );
    }

    fn replay_label(&self, name: &str, reference: &Value) -> String {
        let got = reference.get("resolution").map(replay);
        match got {
            Some(Ok((result, detail))) => format!("{name} replay 6.5 -> {result} {}", detail.unwrap_or(""))
                .trim_end()
                .to_string(),
            _ => format!("{name} replay 6.5"),
        }
    }

    fn replay_problems(&self, reference: &Value, publisher: &mut dyn Publisher) -> Vec<String> {
        let Some(resolution) = reference.get("resolution") else {
            return vec!["the reference has no resolution".into()];
        };
        let tag = self.names_target(reference, publisher);
        let want = (
            resolution.get("result").and_then(Value::as_str).unwrap_or(""),
            resolution
                .get("case")
                .or_else(|| resolution.get("because"))
                .and_then(Value::as_str),
        );
        match (replay(resolution), tag) {
            (Ok(got), Ok(true)) if same(got, want) => vec![],
            (Ok(_), Ok(tag)) => vec![format!("want {want:?}, tag ok {tag}")],
            (Err(e), _) | (_, Err(e)) => vec![e],
        }
    }

    /// Where the case states `target_ended_on` from P, checks that it is the day after P ends (core 6.5).
    fn ended_on_line(&self, name: &str, reference: &Value, report: &mut Report) {
        let Some(resolution) = reference.get("resolution") else {
            return;
        };
        let stated = matches!(
            text(resolution, "case"),
            Some("ended_after_source" | "ended_on_source_date" | "ended_before_source")
        );
        if stated {
            let day = ended_on(resolution);
            let problems = if day.is_some() && day.as_deref() == text(resolution, "target_ended_on") {
                vec![]
            } else {
                vec![day.unwrap_or_else(|| "P has no last day".into())]
            };
            report.report(format!("{name} target_ended_on is the day after P ends"), problems);
        }
    }

    /// Where the reference carries a `tag_check`, recomputes it from the words its tag encloses (core 6.2).
    fn tag_check_line(&self, name: &str, reference: &Value, publisher: &mut dyn Publisher, report: &mut Report) {
        let Some(stated) = reference.get("tag_check") else {
            return;
        };
        let number = reference.at(&["target", "unit", "number"]).and_then(Value::as_str);
        let (label, problems) = match (self.tag(reference, publisher).and_then(|t| words(&t)), number) {
            (Ok(w), Some(number)) => {
                let same = stated.get("number_in_words") == Some(&Value::Bool(number_in_words(&w, number)));
                (repr(&w), if same { vec![] } else { vec!["differs".into()] })
            }
            (Ok(w), None) => (repr(&w), vec!["the target unit has no number".into()]),
            (Err(e), _) => ("?".into(), vec![e]),
        };
        report.report(
            format!("{name} tag_check recomputed from the tag's words {label}"),
            problems,
        );
    }

    /// The bytes the reference span cuts from the source document.
    fn tag(&self, reference: &Value, publisher: &mut dyn Publisher) -> Result<Vec<u8>, String> {
        let source = reference.get("source").ok_or("the reference has no source")?;
        let bytes = self.citation(source, publisher)?;
        let reference_span = reference
            .get("reference_span")
            .ok_or("the reference has no reference_span")?;
        Ok(bytes[span(reference_span, bytes.len())?].to_vec())
    }

    /// Whether the reference span cuts an `<extref>` that names the target regulation, and holds the fingerprint the
    /// span states, where it states one.
    fn names_target(&self, reference: &Value, publisher: &mut dyn Publisher) -> Result<bool, String> {
        let tag = &self.tag(reference, publisher)?;
        let reference_span = reference
            .get("reference_span")
            .ok_or("the reference has no reference_span")?;
        let target = reference
            .at(&["target", "regulation"])
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
            .ok_or("the target has no regulation")?;
        let fingerprint_holds =
            text(reference_span, "fingerprint").is_none_or(|want| Fingerprint::of(tag).to_string() == want);
        Ok(tag.starts_with(b"<extref")
            && tag.windows(target.len()).any(|w| w == target.as_bytes())
            && fingerprint_holds)
    }

    /// Fetches a citation's document, then checks its fingerprint and the fingerprint of its span (core 5.4).
    fn citation(&self, c: &Value, publisher: &mut dyn Publisher) -> Result<Vec<u8>, String> {
        let fingerprint = text(c, "fingerprint").ok_or("a citation has no fingerprint")?;
        let url = self
            .documents
            .get(fingerprint)
            .map(String::as_str)
            .or_else(|| text(c, "publisher_url"))
            .ok_or_else(|| format!("no source and no publisher_url names the document {fingerprint}"))?;
        let bytes = publisher.document(fingerprint, url)?;
        if Fingerprint::of(&bytes).to_string() != fingerprint {
            return Err(format!("the bytes at hand for {url} are not {fingerprint}"));
        }
        let cut = c.get("span").ok_or("a citation has no span")?;
        if let Some(want) = text(cut, "fingerprint")
            && Fingerprint::of(&bytes[span(cut, bytes.len())?]).to_string() != want
        {
            return Err(format!("the span of {fingerprint} is not {want}"));
        }
        Ok(bytes)
    }

    fn source(
        &self,
        name: &str,
        s: &Value,
        publisher: &mut dyn Publisher,
        report: &mut Report,
        problems: &mut Vec<String>,
    ) {
        let (Some(url), Some(want)) = (text(s, "url"), text(s, "fingerprint")) else {
            return;
        };
        if text(s, "role") == Some("document") {
            match publisher.document(want, url) {
                Ok(bytes) if Fingerprint::of(&bytes).to_string() == want => {}
                Ok(_) => report.report(format!("{name} source {url}"), vec!["fingerprint differs".into()]),
                Err(e) => problems.push(e),
            }
            return;
        }
        let regulation = text(s, "regulation").unwrap_or_default();
        match publisher.manifest(regulation, url) {
            Ok(bytes) if Fingerprint::of(&bytes).to_string() == want => {}
            Ok(_) => report.lines.push(Line {
                status: Status::Skip,
                label: format!(
                    "{name} manifest {regulation}: the publisher now serves another manifest than the one read on {}",
                    text(s, "retrieved").unwrap_or("?")
                ),
                problems: vec![],
            }),
            Err(e) => problems.push(e),
        }
    }
}

fn broken(rules: Vec<Broken>) -> Vec<String> {
    rules.into_iter().map(|(n, p)| format!("rule {n}: {p}")).collect()
}

/// The lines of rules 6 and 9 of 10.5 over a run's folder: `ids` of every row of its three files, `results` the rows
/// of its results files in fault-row columns.
pub fn folder_rules(checker: &Vectors, ids: &[Option<&Value>], results: &[Value], report: &mut Report) {
    if checker.has_rules() {
        report.report(
            "every id once in the three files, rule 6 of 10.5",
            broken(id_rules(ids)),
        );
        report.report(
            "one end for each target in the results, rule 9 of 10.5",
            broken(end_rules(results)),
        );
    }
}

fn same(got: Replayed, want: (&str, Option<&str>)) -> bool {
    got.0 == want.0 && got.1 == want.1
}

/// A string as Python's `repr` writes it, so a label that quotes text matches check.py's.
///
/// It escapes control characters, whitespace other than the space, the soft hyphen and the zero-width characters.
/// Python also escapes a few rarer unprintable characters this leaves as they are.
fn repr(s: &str) -> String {
    let quote = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(quote);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == quote => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_control()
                || (c.is_whitespace() && c != ' ')
                || matches!(c, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}') =>
            {
                let n = u32::from(c);
                let (prefix, width) = match n {
                    0..=0xff => ('x', 2),
                    0x100..=0xffff => ('u', 4),
                    _ => ('U', 8),
                };
                write!(out, "\\{prefix}{n:0width$x}").expect("writing to a String never fails");
            }
            c => out.push(c),
        }
    }
    out.push(quote);
    out
}

fn text<'v>(v: &'v Value, name: &str) -> Option<&'v str> {
    v.get(name).and_then(Value::as_str)
}

fn span(s: &Value, length: usize) -> Result<std::ops::Range<usize>, String> {
    let bound = |name: &str| {
        s.get(name)
            .and_then(Value::as_f64)
            .filter(|n| n.fract() == 0.0 && *n >= 0.0)
    };
    let (Some(start), Some(end)) = (bound("start"), bound("end")) else {
        return Err("a span has no whole start and end".into());
    };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (start, end) = (start as usize, end as usize);
    if start > end || end > length {
        return Err(format!(
            "the span {start}..{end} lies outside the document of {length} bytes"
        ));
    }
    Ok(start..end)
}

fn unit(u: &Value) -> Result<String, String> {
    let kind = text(u, "kind").ok_or("a unit has no kind")?;
    let at = match u.get("number").or_else(|| u.get("position")) {
        Some(Value::String(n)) => n.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => return Err("a unit has no number or position".into()),
    };
    Ok(format!("{kind} {at}"))
}

/// The fault row a fault vector gives, with the shared standards' columns and the ones core 10.2 adds.
///
/// # Errors
///
/// When the vector lacks a member the row is built from.
pub fn fault_row(v: &Value) -> Result<Value, String> {
    let get = |at: &[&str]| v.at(at).ok_or_else(|| format!("no {}", at.join(".")));
    let reference = get(&["expected", "reference"])?;
    let (r, s) = (
        get(&["expected", "reference", "resolution"])?,
        get(&["expected", "reference", "source"])?,
    );
    let string = |of: &Value, at: &[&str]| of.at(at).cloned().ok_or_else(|| format!("no {}", at.join(".")));
    let result = text(r, "result").unwrap_or_default();
    let source_unit = unit(s.get("unit").ok_or("no source unit")?)?;
    let mut row = vec![
        ("id", string(v, &["name"])?),
        ("family", Value::str("reference")),
        (
            "kind",
            Value::str(if result == "dangling" {
                "danglingRef"
            } else {
                "refToInactive"
            }),
        ),
        ("basis", string(r, &["basis"])?),
        (
            "citation",
            Value::String(format!("{} {source_unit}", text(s, "regulation").unwrap_or_default())),
        ),
        ("official_url", string(s, &["publisher_url"])?),
        ("words", Value::str("")),
        (
            "target_citation",
            Value::String(format!(
                "{} artikel {}",
                reference
                    .at(&["target", "regulation"])
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
                reference
                    .at(&["target", "unit", "number"])
                    .and_then(Value::as_str)
                    .unwrap_or_default()
            )),
        ),
        ("explanation", string(v, &["description"])?),
        ("lean_decl", Value::str("")),
        ("as_of", string(r, &["as_of"])?),
        ("as_known_on", string(r, &["as_known_on"])?),
        ("register", string(s, &["register"])?),
        ("jurisdiction", string(s, &["jurisdiction"])?),
        ("source_regulation", string(s, &["regulation"])?),
        ("source_rendition", string(s, &["rendition"])?),
        ("source_unit", Value::String(source_unit)),
        ("source_fingerprint", string(s, &["fingerprint"])?),
        ("source_span_start", string(s, &["span", "start"])?),
        ("source_span_end", string(s, &["span", "end"])?),
        ("reference_span_start", string(reference, &["reference_span", "start"])?),
        ("reference_span_end", string(reference, &["reference_span", "end"])?),
        ("target_regulation", string(reference, &["target", "regulation"])?),
        (
            "target_unit",
            Value::String(unit(reference.at(&["target", "unit"]).ok_or("no target unit")?)?),
        ),
        ("coverage_from", string(r, &["coverage", "from"])?),
        ("resolution", Value::str(result)),
        ("asserted", string(reference, &["asserted"])?),
        ("standard", string(v, &["standard"])?),
    ];
    for name in [
        "source_in_force_from",
        "target_last_rendition",
        "target_ended_on",
        "target_marker_rendition",
    ] {
        if let Some(value) = r.get(name) {
            row.push((name, value.clone()));
        }
    }
    if let Some(case) = r.get("case") {
        row.push(("resolution_case", case.clone()));
    }
    if let Some(held) = r.get("held") {
        row.push(("held_from", string(held, &["from"])?));
        row.push((
            "held_until",
            held.get("until")
                .or_else(|| r.get("as_of"))
                .cloned()
                .unwrap_or(Value::Null),
        ));
    }
    if let Some(broken) = r.get("broken_by") {
        row.push(("broken_by", string(broken, &["acts"])?));
        row.push(("broken_by_basis", string(broken, &["basis"])?));
    }
    if let Some(caveats) = r.get("caveats") {
        row.push(("caveats", caveats.clone()));
    }
    Ok(Value::Object(
        row.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
    ))
}

/// The version a standard's `core.md` names on its third line, which `checker/check.py` takes as the version it
/// checks against.
///
/// # Panics
///
/// Never: the pattern is a constant that compiles.
#[must_use]
pub fn version_in_core(core: &str) -> Option<&str> {
    let line = core.split('\n').nth(2)?;
    let pattern = regex::Regex::new(r"^VLRS (\d+\.\d+\.\d+(?:-[0-9A-Za-z.]+?)?),").expect("the pattern compiles");
    Some(pattern.captures(line)?.get(1)?.as_str())
}

/// Checks a standard's folder as the reference checker does: every vector, the fault rows, the example
/// `formalisation.json`, and the negative and positive controls.
pub fn check_standard(
    schemas: &Schemas,
    version: &str,
    vectors: &[(String, Value)],
    publisher: &mut dyn Publisher,
) -> Report {
    let checker = Vectors::new(schemas, version, vectors);
    let mut report = Report {
        vectors: vectors.len(),
        ..Report::default()
    };
    // The files of 0.1.0-beta.1 name vlrs.org and stay as released; its own checker doesn't test their `$id`s.
    if version != "0.1.0-beta.1" {
        let mut names = schemas.names();
        names.sort_unstable();
        for name in names {
            let address = format!("https://checkablelaw.org/standards/vlrs/schema/{version}/{name}");
            let id = schemas.id(name).unwrap_or_default();
            report.report(
                format!("schema/{name} is identified by {address}"),
                if id == address {
                    vec![]
                } else {
                    vec![format!("its $id is {id}")]
                },
            );
        }
    }
    for (name, v) in vectors {
        if let Some(row) = checker.check(name, v, publisher, &mut report) {
            report.rows.push(row);
        }
    }
    let rows = report.rows.clone();
    for row in &rows {
        let id = text(row, "id").unwrap_or_default();
        report.report(
            format!("fault row {id} against fault-row.schema.json"),
            checker.errors("fault-row.schema.json", row),
        );
        checker.check_version(&format!("fault row {id}"), row, &["standard"], &mut report);
        checker.check_rules(&format!("fault row {id}"), row, &mut report);
    }
    let example = example_formalisation(version);
    report.report(
        "example formalisation.json against formalisation.schema.json",
        checker.errors("formalisation.schema.json", &example),
    );
    checker.check_version(
        "example formalisation.json",
        &example,
        &["conformance", "standard"],
        &mut report,
    );
    controls(&checker, vectors, &mut report);
    report
}

fn example_formalisation(version: &str) -> Value {
    let zero = format!("sha256:{}", "0".repeat(64));
    parse(
        format!(
            r#"{{"jurisdiction":"NL","scope":["statutes","regulations"],"as_of":"2026-12-10","as_known_on":"2026-12-10",
            "conformance":{{"standard":"{version}","level":3,"register":"bwb","checked_on":"2026-12-10","checked_by":"example"}},
            "sources":[{{"url":"https://repository.officiele-overheidspublicaties.nl/bwb/BWBR0001854/manifest.xml","retrieved":"2026-12-10","sha256":"{zero}","register":"bwb",
              "manifest":{{"regulation":"BWBR0001854","fingerprint":"{zero}","retrieved":"2026-12-10"}}}}],
            "coverage":[{{"regulation":"BWBR0001854","from":"2002-04-01","held":126,"named":126}}],"register_starts":"2002-05-01"}}"#
        )
        .as_bytes(),
    )
    .expect("the example is JSON")
}

fn json(text: &str) -> Value {
    parse(text.as_bytes()).expect("a control's value is JSON")
}

/// A copy of `v` with `change` applied to the member at `path`.
fn changed(v: &Value, path: &[&str], change: impl FnOnce(&mut Value)) -> Value {
    let mut copy = v.clone();
    if let Some(at) = copy.at_mut(path) {
        change(at);
    }
    copy
}

const RESOLUTION: &[&str] = &["expected", "reference", "resolution"];
const REFERENCE: &[&str] = &["expected", "reference"];
const SOURCE: &[&str] = &["expected", "reference", "source"];

fn controls(checker: &Vectors, vectors: &[(String, Value)], report: &mut Report) {
    let find = |name: &str| vectors.iter().find(|(n, _)| n == name).map(|(_, v)| v);
    let (Some(v0), Some(u), Some(m)) = (
        find("vectors/nl/ended-before-source.json"),
        find("vectors/nl/undetermined.json"),
        find("vectors/nl/ended-before-coverage.json"),
    ) else {
        report.report(
            "controls",
            vec!["the controls rest on three vectors of vectors/nl, and one is missing".into()],
        );
        return;
    };
    let vector = |doc: &Value| checker.errors("vector.schema.json", doc);
    // 0.1.0-beta.1 has no `read_by`, so its schema refuses a words_check that carries one, whatever else it holds.
    let words_check = |text: &str| {
        let mut check = json(text);
        if checker.has_rules() {
            check.set("read_by", json(r#"{"kind":"model"}"#));
        }
        check
    };

    report.note("negative controls, each must be refused:");
    let d = v0
        .at(&["expected", "reference", "source", "fingerprint"])
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let hex = d.strip_prefix("sha256:").unwrap_or(&d).to_string();
    let negative: Vec<(&str, Value)> = vec![
        (
            "dangling with printed days",
            changed(v0, RESOLUTION, |r| r.set("result", Value::str("dangling"))),
        ),
        (
            "other date without case",
            changed(v0, RESOLUTION, |r| drop(r.remove("case"))),
        ),
        (
            "inferred act without act_inferred",
            changed(v0, RESOLUTION, |r| {
                r.set("caveats", json(r#"[{"kind":"truncated","window":5}]"#))
            }),
        ),
        (
            "basis proved",
            changed(v0, SOURCE, |s| s.set("basis", Value::str("proved"))),
        ),
        (
            "bare hex fingerprint",
            changed(v0, SOURCE, |s| s.set("fingerprint", Value::str(&hex))),
        ),
        (
            "uppercase fingerprint",
            changed(v0, SOURCE, |s| {
                s.set("fingerprint", Value::String(format!("sha256:{}", hex.to_uppercase())))
            }),
        ),
        (
            "uppercase prefix and fingerprint",
            changed(v0, SOURCE, |s| s.set("fingerprint", Value::String(d.to_uppercase()))),
        ),
        (
            "the old member name digest",
            changed(v0, SOURCE, |s| {
                if let Some(f) = s.remove("fingerprint") {
                    s.set("digest", f);
                }
            }),
        ),
        (
            "caveat outside the closed list",
            changed(v0, &[SOURCE, &["caveats"]].concat(), |c| {
                push(c, json(r#"{"kind":"made_up"}"#))
            }),
        ),
        (
            "as_of without as_known_on",
            changed(v0, SOURCE, |s| drop(s.remove("as_known_on"))),
        ),
        (
            "because outside the closed list",
            changed(u, RESOLUTION, |r| r.set("because", Value::str("source_unread"))),
        ),
        (
            "no source with because source_before_coverage",
            changed(u, REFERENCE, |r| drop(r.remove("source"))),
        ),
        (
            "no coverage with because source_before_coverage",
            changed(u, RESOLUTION, |r| drop(r.remove("coverage"))),
        ),
        (
            "source citation with because source_outside_units",
            changed(u, RESOLUTION, |r| r.set("because", Value::str("source_outside_units"))),
        ),
        (
            "target_text_in_force_from not a date",
            changed(u, RESOLUTION, |r| {
                r.set("target_text_in_force_from", Value::str("1999-1-1"))
            }),
        ),
        (
            "ended_before_coverage with printed days",
            changed(m, RESOLUTION, |r| {
                r.set("printed", json(r#"[{"from":"2002-03-08","until":"2022-09-30"}]"#))
            }),
        ),
        (
            "ended_before_coverage without the marker rendition",
            changed(m, RESOLUTION, |r| drop(r.remove("target_marker_rendition"))),
        ),
        (
            "ended_before_coverage with an inferred act",
            changed(m, RESOLUTION, |r| {
                if let Some(b) = r.get_mut("broken_by") {
                    b.set("basis", Value::str("inferred"));
                }
                r.set("caveats", json(r#"[{"kind":"act_inferred","acts":["stb-1995-254"]}]"#));
            }),
        ),
        (
            "dangling with a marker rendition",
            changed(m, RESOLUTION, |r| {
                r.set("result", Value::str("dangling"));
                for name in ["case", "target_ended_on", "broken_by"] {
                    r.remove(name);
                }
            }),
        ),
        (
            "words that do not cite the target, with a resolution",
            changed(m, REFERENCE, |r| {
                r.set(
                    "words_check",
                    words_check(r#"{"cites_target":false,"basis":"reading","by":"example","on":"2026-12-10"}"#),
                )
            }),
        ),
        (
            "words_check with basis mechanical",
            changed(m, REFERENCE, |r| {
                r.set(
                    "words_check",
                    words_check(r#"{"cites_target":true,"basis":"mechanical","by":"example","on":"2026-12-10"}"#),
                )
            }),
        ),
    ];
    for (label, doc) in &negative {
        report.refused(label, &vector(doc));
    }

    report.note("positive controls, each must be accepted:");
    report.report(
        format!(
            "  accepted: fingerprint written sha256: and lowercase hex, {}...",
            d.get(..15).unwrap_or(&d)
        ),
        vector(v0),
    );
    let mut words = m.at(REFERENCE).cloned().unwrap_or(Value::Null);
    words.remove("resolution");
    words.set(
        "words_check",
        words_check(
            r#"{"cites_target":false,"basis":"reading","by":"example","on":"2026-12-10","note":"The words cite another article."}"#,
        ),
    );
    report.report(
        "  accepted: reference whose words do not cite the target, with no resolution",
        checker.errors("reference.schema.json", &words),
    );
    let not_authentic = || json(r#"[{"kind":"not_authentic","authentic_in":["Staatsblad"]}]"#);
    let outside = changed(&changed(u, REFERENCE, |r| drop(r.remove("source"))), RESOLUTION, |r| {
        r.remove("source_in_force_from");
        r.set("because", Value::str("source_outside_units"));
        r.set("caveats", not_authentic());
    });
    report.report(
        "  accepted: no source with because source_outside_units",
        vector(&outside),
    );
    let unread = changed(u, RESOLUTION, |r| {
        r.remove("coverage");
        r.set("because", Value::str("target_regulation_unread"));
        r.set("printed", Value::Array(vec![]));
        r.set("caveats", not_authentic());
    });
    report.report(
        "  accepted: no coverage with because target_regulation_unread",
        vector(&unread),
    );

    report.note("fault-row controls and replay:");
    fault_row_controls(checker, report);
    let marker_removed = changed(m, RESOLUTION, |r| drop(r.remove("target_marker_rendition")));
    let got = marker_removed.at(RESOLUTION).map(replay);
    report.report(
        "  replay gives dangling when the marker is removed",
        if got == Some(Ok(("dangling", None))) {
            vec![]
        } else {
            vec![format!("{got:?}")]
        },
    );
    let moved = changed(v0, RESOLUTION, |r| {
        r.set("printed", json(r#"[{"from":"2017-03-01","until":"2025-01-01"}]"#))
    });
    let got = moved.at(RESOLUTION).map(replay);
    report.report(
        "  replay differs when P is changed to hold S",
        if got == Some(Ok(("resolved_at_other_date", Some("ended_before_source")))) {
            vec!["same".into()]
        } else {
            vec![]
        },
    );
    let wanted = |label: String, got: Option<Result<Replayed, String>>, want: Replayed| {
        let problems = if got == Some(Ok(want)) {
            vec![]
        } else {
            vec![format!("{got:?}")]
        };
        (label, problems)
    };
    match find("vectors/nl/resolved.json") {
        Some(resolved) => {
            for because in ["renditions_unread", "source_outside_units"] {
                let r = changed(resolved, RESOLUTION, |r| r.set("because", Value::str(because)));
                let (label, problems) = wanted(
                    format!("  replay gives resolved when P holds D, whatever because {because} says"),
                    r.at(RESOLUTION).map(replay),
                    ("resolved", None),
                );
                report.report(label, problems);
            }
        }
        None => report.report(
            "  replay gives resolved when P holds D",
            vec!["vectors/nl/resolved.json is missing".into()],
        ),
    }
    let no_source = changed(v0, RESOLUTION, |r| drop(r.remove("source_in_force_from")));
    let got = no_source.at(RESOLUTION).map(replay);
    report.report(
        "  replay refuses a resolution that needs S and has none",
        match &got {
            Some(Err(e)) if e.starts_with("source_in_force_from_missing:") => vec![],
            _ => vec![format!("{got:?}")],
        },
    );
    let unknown = changed(&no_source, RESOLUTION, |r| {
        r.set("because", Value::str("source_date_unknown"))
    });
    let (label, problems) = wanted(
        "  replay gives source_date_unknown when the source has no S".into(),
        unknown.at(RESOLUTION).map(replay),
        ("undetermined", Some("source_date_unknown")),
    );
    report.report(label, problems);
    let early = changed(u, RESOLUTION, |r| r.set("as_of", Value::str("2000-01-01")));
    let (label, problems) = wanted(
        "  replay gives source_before_coverage when S and D are both before C".into(),
        early.at(RESOLUTION).map(replay),
        ("undetermined", Some("source_before_coverage")),
    );
    report.report(label, problems);

    report.note("the source day as a boundary (6.5):");
    for (until, want, how) in [
        ("2023-12-31", "ended_on_source_date", "the day before S"),
        ("2023-12-30", "ended_before_source", "two days before S"),
        ("2024-01-01", "ended_after_source", "on S"),
    ] {
        let ending = changed(v0, RESOLUTION, |r| {
            r.set(
                "printed",
                json(&format!(r#"[{{"from":"2017-03-01","until":"{until}"}}]"#)),
            );
        });
        let (label, problems) = wanted(
            format!("  replay gives {want} when P ends {how}"),
            ending.at(RESOLUTION).map(replay),
            ("resolved_at_other_date", Some(want)),
        );
        report.report(label, problems);
    }
    report.refused(
        "ended_on_source_date without target_ended_on",
        &vector(&changed(v0, RESOLUTION, |r| {
            r.set("case", Value::str("ended_on_source_date"));
            r.remove("target_ended_on");
        })),
    );
    report.refused(
        "printed_in_future_text without its url",
        &vector(&changed(v0, &["expected", "reference", "resolution", "caveats"], |c| {
            push(c, json(r#"{"kind":"printed_in_future_text","from":"2027-01-01"}"#));
        })),
    );

    report.note("the tag check (6.2):");
    for (words, number, want) in [
        ("art. 22b Sr", "22", false),
        ("artikel 30a, derde lid", "30a", true),
        ("Part XV, section 2, of the Convention", "2", true),
        ("TRIPs-overeenkomst", "1C", false),
        ("artikelen 107b.", "107B", true),
        ("Part II thereof", "II", true),
        ("artikel 7:11", "11", false),
    ] {
        let got = number_in_words(words, number);
        let python = |b: bool| if b { "True" } else { "False" };
        report.report(
            format!("  {} in {} is {}", repr(number), repr(words), python(want)),
            if got == want { vec![] } else { vec![python(got).into()] },
        );
    }
    let tag_check = |check: &str| changed(v0, REFERENCE, |r| r.set("tag_check", json(check)));
    report.refused(
        "tag_check with basis reading",
        &vector(&tag_check(
            r#"{"number_in_words":true,"basis":"reading","on":"2026-12-11"}"#,
        )),
    );
    report.refused(
        "tag_check with a string for a boolean",
        &vector(&tag_check(
            r#"{"number_in_words":"true","basis":"mechanical","on":"2026-12-11"}"#,
        )),
    );
    report.report(
        "  accepted: tag_check false beside a resolution",
        vector(&tag_check(
            r#"{"number_in_words":false,"basis":"mechanical","on":"2026-12-11"}"#,
        )),
    );
    match report.rows.first().cloned() {
        Some(row) => report.refused(
            "fault row with tag_number_in_words as a string",
            &checker.errors(
                "fault-row.schema.json",
                &changed(&row, &[], |r| r.set("tag_number_in_words", Value::str("false"))),
            ),
        ),
        None => report.report(
            "  refused: fault row with tag_number_in_words as a string",
            vec!["no fault row to build the control from".into()],
        ),
    }

    report.note("a value with a trailing line feed, each must be refused:");
    for (label, path, name) in [
        ("fingerprint", SOURCE, "fingerprint"),
        ("date", RESOLUTION, "as_of"),
        ("jurisdiction code", SOURCE, "jurisdiction"),
    ] {
        let doc = changed(v0, path, |o| {
            if let Some(Value::String(s)) = o.get_mut(name) {
                s.push('\n');
            }
        });
        report.refused(&format!("{label} ending in a line feed"), &vector(&doc));
    }
    report.refused(
        "source_before_coverage without S",
        &vector(&changed(u, RESOLUTION, |r| drop(r.remove("source_in_force_from")))),
    );

    report.note(format!(
        "another version than {}: the schemas accept it, the version line fails it:",
        checker.version
    ));
    let alpha = || Value::str("0.1.0-alpha.1");
    let form = changed(&example_formalisation(checker.version), &["conformance"], |c| {
        c.set("standard", alpha())
    });
    let row = report
        .rows
        .first()
        .map(|r| changed(r, &[], |r| r.set("standard", alpha())));
    let v = changed(v0, &[], |v| v.set("standard", alpha()));
    let cases = [
        (
            "formalisation.json",
            "formalisation.schema.json",
            Some(form),
            &["conformance", "standard"][..],
        ),
        ("fault row", "fault-row.schema.json", row, &["standard"][..]),
        ("vector", "vector.schema.json", Some(v), &["standard"][..]),
    ];
    for (label, schema, doc, path) in cases {
        let problems = match doc {
            Some(doc) => {
                let mut problems = checker.errors(schema, &doc);
                if checker.other_version(&doc, path).is_empty() {
                    problems.push("version line passed".into());
                }
                problems
            }
            None => vec!["no fault row to build the control from".into()],
        };
        report.report(
            format!("  {label} naming 0.1.0-alpha.1: passes its schema, fails the version line"),
            problems,
        );
    }
}

fn fault_row_controls(checker: &Vectors, report: &mut Report) {
    let rows = report.rows.clone();
    let rows_schema = |row: &Value| checker.errors("fault-row.schema.json", row);
    let Some(first) = rows.first() else {
        report.report(
            "fault-row controls",
            vec!["no fault row to build the controls from".into()],
        );
        return;
    };
    report.refused(
        "fault row dangling with kind wrongReference",
        &rows_schema(&changed(first, &[], |r| r.set("kind", Value::str("wrongReference")))),
    );
    report.refused(
        "fault row with undetermined_because outside the closed list",
        &rows_schema(&changed(first, &[], |r| {
            r.set("undetermined_because", Value::str("source_unread"))
        })),
    );
    match rows
        .iter()
        .find(|r| text(r, "resolution_case") == Some("ended_before_coverage"))
    {
        Some(row) => report.refused(
            "fault row ended_before_coverage without the marker rendition",
            &rows_schema(&changed(row, &[], |r| drop(r.remove("target_marker_rendition")))),
        ),
        None => report.report(
            "  refused: fault row ended_before_coverage without the marker rendition",
            vec!["no such row".into()],
        ),
    }
}

fn push(list: &mut Value, item: Value) {
    if let Value::Array(items) = list {
        items.push(item);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DRAFT, EMBEDDED_SCHEMAS};

    struct Served(Vec<u8>);

    impl Publisher for Served {
        fn document(&mut self, _: &str, _: &str) -> Result<Vec<u8>, String> {
            Ok(self.0.clone())
        }

        fn manifest(&mut self, _: &str, _: &str) -> Result<Vec<u8>, String> {
            Err("no manifest".into())
        }
    }

    #[test]
    fn the_version_is_read_from_cores_third_line_only() {
        let core =
            |third: &str| format!("# Verified Legal Reference Standard: core\n\n{third}\n\nVLRS 7.7.7, elsewhere\n");
        let named = core("VLRS 0.1.0-beta.1, core. Draft for consultation. Not legal advice.");
        assert_eq!(version_in_core(&named), Some("0.1.0-beta.1"));
        assert_eq!(version_in_core(&core("VLRS 2.0.0, core.")), Some("2.0.0"));
        assert_eq!(version_in_core(&core("VLRS 2.0, core.")), None);
        assert_eq!(version_in_core(&core("VLRS 2.0.0 core, no comma.")), None);
        assert_eq!(version_in_core(&core("The VLRS 2.0.0, not at the start.")), None);
        assert_eq!(
            version_in_core(&core(
                "Verified Legal Reference Standard (VLRS), version 0.1.0-beta.1, core."
            )),
            None
        );
        assert_eq!(version_in_core("VLRS 1.0.0, on the first line"), None);
    }

    #[test]
    fn repr_writes_a_string_as_python_does() {
        for (s, python) in [
            ("artikel 2.19", r"'artikel 2.19'"),
            ("it's", r#""it's""#),
            ("it's \"x\"", r#"'it\'s "x"'"#),
            ("a\\b", r"'a\\b'"),
            ("a\u{a0}b\u{ad}c\u{200b}d\n\u{7f}", r"'a\xa0b\xadc\u200bd\n\x7f'"),
            ("é€", "'é€'"),
            ("\u{2028}", r"'\u2028'"),
        ] {
            assert_eq!(repr(s), python);
        }
    }

    #[test]
    fn an_empty_target_regulation_fails_the_replay_line_and_never_panics() {
        let document = br#"<al>see <extref doc="BWBR0001854">article 1</extref></al>"#.to_vec();
        let fingerprint = Fingerprint::of(&document);
        let reference = json(&format!(
            r#"{{"source":{{"fingerprint":"{fingerprint}","publisher_url":"https://x.test/doc.xml",
                 "span":{{"start":0,"end":{}}}}},
                 "reference_span":{{"start":8,"end":34}},"target":{{"regulation":""}},
                 "resolution":{{"as_of":"2026-12-10","printed":[{{"from":"2002-01-01"}}],"result":"resolved"}}}}"#,
            document.len()
        ));
        let draft = EMBEDDED_SCHEMAS.iter().find(|(v, _)| *v == DRAFT).unwrap().1;
        let schemas = Schemas::load(draft).unwrap();
        let mut report = Report::default();
        Vectors::new(&schemas, DRAFT, &[]).check_reference("r", &reference, &mut Served(document), &mut report);
        let replay = report.lines.iter().find(|l| l.label.starts_with("r replay")).unwrap();
        assert_eq!(replay.status, Status::Fail);
        assert_eq!(replay.problems, ["the target has no regulation"]);
    }
}
