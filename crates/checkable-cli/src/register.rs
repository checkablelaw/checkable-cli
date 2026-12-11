//! `check register`: the commands of checkablelaw/vcrs-php's `bin/vcrs`, with their output, under check's exit codes. 0
//! where a level's conditions hold, 1 where the register fails a check, 2 where check could not run.

use crate::Args;
use crate::output::{Outcome, Usage};
use checkable_seal::Value;
use checkable_vcrs::{Level, Report, STANDARD_VERSION, php, snapshot};
use std::collections::BTreeMap;

/// The `--name=value` options `bin/vcrs` takes.
const OPTIONS: [&str; 11] = [
    "records",
    "expect",
    "level",
    "auditor-firm",
    "auditor-standard",
    "auditor-engagement",
    "auditor-date",
    "issued-on",
    "record",
    "root",
    "manifest",
];

/// Whether the word is one of `check register`'s options with its value.
pub fn takes(word: &str) -> bool {
    word.strip_prefix("--")
        .and_then(|w| w.split_once('='))
        .is_some_and(|(name, _)| OPTIONS.contains(&name))
}

fn printed(out: String, err: String, code: u8) -> Outcome {
    Outcome::Printed { out, err, code }
}

fn file(path: &str) -> Option<Vec<u8>> {
    std::fs::metadata(path)
        .ok()
        .filter(std::fs::Metadata::is_file)
        .and_then(|_| std::fs::read(path).ok())
}

fn invalid(invalid: &checkable_vcrs::Invalid) -> Outcome {
    printed(
        String::new(),
        format!("The input is not valid:\n  {}\n", invalid.0.join("\n  ")),
        1,
    )
}

fn failed(why: &impl std::fmt::Display) -> Outcome {
    printed(String::new(), format!("The validator failed: {why}\n"), 2)
}

pub fn run(words: &[&str], args: &Args) -> Result<Outcome, Usage> {
    if args.standard.is_some() || args.cache.is_some() || args.fetch {
        return Err(Usage(
            "check register takes the schemas and annexes built in, and reads no cache".into(),
        ));
    }
    let mut options = BTreeMap::new();
    let mut positional = Vec::new();
    for word in words {
        match word.strip_prefix("--").and_then(|w| w.split_once('=')) {
            Some((name, value)) => {
                options.insert(name, value);
            }
            None => positional.push(*word),
        }
    }
    let (command, path) = match positional.as_slice() {
        [path] => ("check", *path),
        [
            command @ ("export" | "statement" | "manifest" | "proof" | "verify"),
            path,
        ] => (*command, *path),
        _ => {
            return Err(Usage(
                "check register takes a register, or export, statement, manifest, proof or verify and a file".into(),
            ));
        }
    };
    if command == "verify" {
        return verify(path, &options);
    }
    let schemas =
        checkable_schema::Schemas::load(checkable_vcrs::EMBEDDED_SCHEMAS).map_err(|e| Usage(e.to_string()))?;
    let export = match read(path, options.get("records").copied(), &schemas) {
        Ok(export) => export,
        Err(outcome) => return Ok(outcome),
    };
    if command == "export" {
        return Ok(printed(format!("{}\n", php::encode(&export, true)), String::new(), 0));
    }
    let code = export.get("annex").and_then(Value::as_str).unwrap_or_default();
    let annex = match checkable_vcrs::Annex::load(code) {
        Ok(annex) => annex,
        Err(e) => return Ok(invalid(&e)),
    };
    let report = match checkable_vcrs::check(&export, &annex) {
        Ok(report) => report,
        Err(refused) => return Ok(failed(&refused)),
    };
    match command {
        "check" => Ok(check(&report, args.json, options.get("expect").copied())),
        "statement" => statement(&report, &options),
        "manifest" => Ok(manifest(&report, args.json)),
        _ => proof(&report, &options),
    }
}

/// The export as `Register::read` gives it, or what to print where it can't: a missing JSON file is reported before a
/// missing CSV file, and JSON that isn't before either.
fn read(path: &str, records: Option<&str>, schemas: &checkable_schema::Schemas) -> Result<Value, Outcome> {
    let no_file = |path: &str| printed(String::new(), format!("No file at {path}.\n"), 2);
    let json = file(path).ok_or_else(|| no_file(path))?;
    let csv = match records {
        Some(records) => Some(file(records).ok_or_else(|| match checkable_vcrs::decode(&json) {
            Err(e) => invalid(&e),
            Ok(_) => no_file(records),
        })?),
        None => None,
    };
    checkable_vcrs::read(&json, csv.as_deref(), schemas).map_err(|e| invalid(&e))
}

/// 0 where a level's conditions hold, else 1, as check counts it.
fn outcome(report: &Report) -> u8 {
    u8::from(!report.consistent() || !report.verified() || report.level().is_none())
}

fn text<'a>(value: &'a Value, path: &[&str]) -> &'a str {
    value.at(path).and_then(Value::as_str).unwrap_or_default()
}

fn grouped(digits: &str) -> String {
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('\u{a0}');
        }
        out.push(c);
    }
    out
}

/// PHP's `number_format($value, $places, '.', "\u{00A0}")`.
fn number_format(value: f64, places: usize) -> String {
    let rounded = php::round(value, i32::try_from(places).unwrap_or(0));
    let written = format!("{:.places$}", rounded.abs());
    let (whole, fraction) = written.split_once('.').unwrap_or((&written, ""));
    let sign = if rounded < 0.0 { "-" } else { "" };
    let point = if fraction.is_empty() { "" } else { "." };
    format!("{sign}{}{point}{fraction}", grouped(whole))
}

fn number(value: f64) -> String {
    number_format(value, 0)
}

fn count(n: usize) -> String {
    number(n as f64)
}

fn percent(value: f64) -> String {
    format!("{}%", number_format(value, 4))
}

fn range(low: f64, high: f64, write: fn(f64) -> String) -> String {
    if low == high {
        write(low)
    } else {
        format!("{} to {}", write(low), write(high))
    }
}

fn check(report: &Report, json: bool, expect: Option<&str>) -> Outcome {
    if let Some(expect) = expect {
        return against(report, expect);
    }
    if json {
        return printed(
            format!("{}\n", php::encode(&report.to_json(), true)),
            String::new(),
            outcome(report),
        );
    }
    let data = &report.export;
    let figure = |path: &[&str]| data.at(path).and_then(Value::as_f64).unwrap_or(0.0);
    let mut lines = vec![
        format!(
            "{}: {}",
            text(data, &["representative", "name"]),
            text(data, &["action", "title"])
        ),
        format!(
            "VCRS {STANDARD_VERSION}, Annex {}, reference date {}",
            report.context.annex.code.to_uppercase(),
            text(data, &["reference_date"])
        ),
        String::new(),
        format!(
            "Denominator: {} ({}, {})",
            range(
                figure(&["denominator", "low"]),
                figure(&["denominator", "high"]),
                number
            ),
            text(data, &["denominator", "source"]),
            text(data, &["denominator", "as_of"])
        ),
        String::new(),
    ];
    if data.get("claims").is_some_and(|c| *c != Value::Null) {
        lines.push(format!(
            "Represented claims: {} {} ({})",
            text(data, &["claims", "currency"]),
            range(figure(&["claims", "low"]), figure(&["claims", "high"]), number),
            text(data, &["claims", "method"])
        ));
        lines.push(String::new());
    }
    lines.push(format!("  {:<14} {:>10}   {}", "Grade", "Records", "Coverage"));
    for (grade, share) in report.coverage() {
        lines.push(format!(
            "  {:<14} {:>10}   {}",
            format!("{} or better", grade.as_str()),
            count(share.records),
            range(share.low, share.high, percent)
        ));
    }
    let (counts, inactive) = report.counts();
    lines.push(format!("  {:<14} {:>10}", "D, active", count(counts[3])));
    lines.push(format!("  {:<14} {:>10}", "D, not active", count(inactive)));
    lines.push(String::new());
    let reasons = report.reasons();
    if !reasons.is_empty() {
        lines.push("Why records hold their grade:".into());
        for (grade, codes) in &reasons {
            for (code, n) in codes {
                lines.push(format!("  {grade}  {code:<24} {}", count(*n)));
            }
        }
        lines.push(String::new());
    }
    lines.push(format!("Snapshot root: {}", report.root));
    lines.push(format!("Manifest: {}", report.manifest_fingerprint));
    lines.push(String::new());
    lines.push(if !report.consistent() {
        "The export is not consistent, so it meets no level.".to_string()
    } else if !report.verified() {
        "The export does not verify, so it meets no level.".to_string()
    } else {
        let level = report.level().map_or("no level".to_string(), |l| {
            let name = l.as_str();
            name[..1].to_uppercase() + &name[1..]
        });
        format!("Export conditions met for: {level}")
    });
    lines.push("The auditor's check, regeneration before each hearing and the representative's control are for the statement to attest.".into());
    let blocking = report.blocking();
    if !blocking.is_empty() {
        lines.push(String::new());
        for found in blocking.iter().take(20) {
            lines.push(format!(
                "  ✗ {} at {}: {}",
                found.code.code(),
                found.pointer,
                found.message
            ));
        }
        if blocking.len() > 20 {
            lines.push(format!("  and {} more", blocking.len() - 20));
        }
    }
    lines.push(String::new());
    printed(lines.join("\n"), String::new(), outcome(report))
}

/// Every outcome the file states against the check's, compared as PHP's `!=` compares them.
fn against(report: &Report, path: &str) -> Outcome {
    let Some(bytes) = file(path) else {
        return printed(String::new(), format!("No file at {path}.\n"), 2);
    };
    let expected = match checkable_vcrs::decode(&bytes) {
        Ok(expected) => expected,
        Err(e) => return invalid(&e),
    };
    let keys: Vec<(String, &Value)> = match &expected {
        Value::Object(members) => members.iter().map(|(k, v)| (k.clone(), v)).collect(),
        Value::Array(items) => items.iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
        _ => return printed(String::new(), format!("{path} holds no JSON object.\n"), 2),
    };
    let array = report.to_json();
    let records = report
        .gradings
        .iter()
        .zip(&report.fingerprints)
        .map(|((id, grading), (_, fingerprint))| {
            let mut record = checkable_vcrs::grading_json(grading);
            record.set("fingerprint", Value::str(fingerprint));
            (id.clone(), record)
        })
        .collect();
    let actual = [
        ("records", php::array(records)),
        ("counts", array.get("counts").cloned().unwrap_or(Value::Null)),
        ("coverage", array.get("coverage").cloned().unwrap_or(Value::Null)),
        ("root", Value::str(&report.root)),
        ("manifest", Value::str(&report.manifest_fingerprint)),
        ("consistent", Value::Bool(report.consistent())),
        ("verified", Value::Bool(report.verified())),
        ("level", report.level().map_or(Value::Null, |l| Value::str(l.as_str()))),
        (
            "findings",
            Value::Array(report.findings.iter().map(|f| Value::str(f.code.code())).collect()),
        ),
    ];
    let differences: String = keys
        .iter()
        .filter_map(|(key, value)| match actual.iter().find(|(name, _)| name == key) {
            None => Some(format!("✗ {key}: the check reports no such outcome.\n")),
            Some((_, got)) if !loose_eq(got, value) => Some(format!(
                "✗ {key}: expected {}, the check gives {}.\n",
                php::encode(value, false),
                php::encode(got, false)
            )),
            Some(_) => None,
        })
        .collect();
    if !differences.is_empty() {
        return printed(differences, String::new(), 1);
    }
    let base = path.trim_end_matches('/').rsplit('/').next().unwrap_or(path);
    let names: Vec<&str> = keys.iter().map(|(k, _)| k.as_str()).collect();
    printed(
        format!("✓ Every outcome {base} states: '{}'.\n", names.join("', '")),
        String::new(),
        0,
    )
}

/// A string PHP takes for a number, and its value.
fn numeric(s: &str) -> Option<f64> {
    let t = s
        .trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c'])
        .trim_end_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    let ok = !t.is_empty()
        && t.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.' | b'e' | b'E'))
        && t.bytes().any(|b| b.is_ascii_digit());
    ok.then(|| t.parse().ok()).flatten()
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(_) => v.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty() && s != "0",
        Value::Array(items) => !items.is_empty(),
        Value::Object(members) => !members.is_empty(),
    }
}

fn entries(v: &Value) -> Option<Vec<(String, &Value)>> {
    match v {
        Value::Array(items) => Some(items.iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect()),
        Value::Object(members) => Some(members.iter().map(|(k, v)| (k.clone(), v)).collect()),
        _ => None,
    }
}

/// PHP 8's `==` on values `json_decode` gives with arrays for objects.
fn loose_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Bool(_), _) | (_, Value::Bool(_)) => truthy(a) == truthy(b),
        (Value::Null, Value::String(s)) | (Value::String(s), Value::Null) => s.is_empty(),
        (Value::Null, _) | (_, Value::Null) => truthy(a) == truthy(b),
        (Value::Number(_), Value::Number(_)) => a.as_f64() == b.as_f64(),
        (Value::Number(_), Value::String(s)) | (Value::String(s), Value::Number(_)) => {
            let n = if let Value::Number(_) = a { a } else { b };
            match numeric(s) {
                Some(x) => n.as_f64() == Some(x),
                None => php::encode(n, false) == *s,
            }
        }
        (Value::String(x), Value::String(y)) => match (numeric(x), numeric(y)) {
            (Some(p), Some(q)) => p == q,
            _ => x == y,
        },
        _ => match (entries(a), entries(b)) {
            (Some(x), Some(y)) => {
                x.len() == y.len()
                    && x.iter()
                        .all(|(k, v)| y.iter().find(|(m, _)| m == k).is_some_and(|(_, w)| loose_eq(v, w)))
            }
            _ => false,
        },
    }
}

fn statement(report: &Report, options: &BTreeMap<&str, &str>) -> Result<Outcome, Usage> {
    if outcome(report) != 0 {
        let why = if !report.consistent() {
            "The export is not consistent"
        } else if !report.verified() {
            "The export does not verify"
        } else {
            "The register meets no level"
        };
        return Ok(printed(
            String::new(),
            format!("{why}, so it has no statement to make.\n"),
            1,
        ));
    }
    let level = match options.get("level") {
        None => None,
        Some(name) => Some(
            Level::ALL
                .into_iter()
                .find(|l| l.as_str() == *name)
                .ok_or_else(|| Usage("--level is registered, identified or verified".into()))?,
        ),
    };
    let auditor = options.get("auditor-firm").map(|firm| {
        let field = |name: &str| Value::str(options.get(name).copied().unwrap_or_default());
        Value::Object(vec![
            ("firm".into(), Value::str(firm)),
            ("standard".into(), field("auditor-standard")),
            ("engagement".into(), field("auditor-engagement")),
            ("report_date".into(), field("auditor-date")),
        ])
    });
    let issued = options.get("issued-on").map_or_else(today, |d| (*d).to_string());
    Ok(
        match checkable_vcrs::statement::draft(report, level, auditor.as_ref(), &issued) {
            Ok(statement) => printed(format!("{}\n", php::encode(&statement, true)), String::new(), 0),
            Err(why) => printed(String::new(), format!("{why}\n"), 1),
        },
    )
}

/// Today in UTC, as PHP's `date('Y-m-d')` gives it under its default time zone.
fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let z = i64::try_from(secs / 86_400).unwrap_or(0) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

fn sorted(report: &Report) -> BTreeMap<String, String> {
    report.fingerprints.iter().cloned().collect()
}

fn manifest(report: &Report, json: bool) -> Outcome {
    if !report.consistent() {
        return printed(
            String::new(),
            "The export is not consistent, so it has no one snapshot: check it first.\n".into(),
            1,
        );
    }
    if json {
        return printed(format!("{}\n", php::encode(&report.manifest, true)), String::new(), 0);
    }
    let mut lines = snapshot::lines(&sorted(report));
    lines.push(format!("root {}", report.root));
    lines.push(format!("manifest {}", report.manifest_fingerprint));
    lines.push(String::new());
    printed(lines.join("\n"), String::new(), 0)
}

fn proof(report: &Report, options: &BTreeMap<&str, &str>) -> Result<Outcome, Usage> {
    let id = options
        .get("record")
        .ok_or_else(|| Usage("check register proof takes --record=<id>".into()))?;
    let Some(proof) = snapshot::proof(&sorted(report), id) else {
        return Ok(printed(
            String::new(),
            format!("The register holds no record {id}.\n"),
            1,
        ));
    };
    let value = Value::Object(vec![
        ("line".into(), Value::String(proof.line)),
        ("index".into(), Value::Number(proof.index.into())),
        ("size".into(), Value::Number(proof.size.into())),
        (
            "proof".into(),
            Value::Array(proof.proof.into_iter().map(Value::String).collect()),
        ),
        ("root".into(), Value::String(proof.root)),
        ("manifest".into(), Value::str(&report.manifest_fingerprint)),
    ]);
    Ok(printed(format!("{}\n", php::encode(&value, true)), String::new(), 0))
}

/// A JSON integer as PHP's `json_decode` reads one: no fraction or exponent, within 64 bits.
fn integer(value: Option<&Value>) -> Option<i64> {
    match value? {
        Value::Number(n) => n.as_str().parse().ok(),
        _ => None,
    }
}

fn verify(path: &str, options: &BTreeMap<&str, &str>) -> Result<Outcome, Usage> {
    let mut root = options.get("root").map(|r| (*r).to_string());
    let mut under = None;
    if let Some(at) = options.get("manifest") {
        let manifest = match file(at).map(|b| checkable_vcrs::decode(&b)) {
            Some(Err(not_json)) => return Ok(invalid(&not_json)),
            read => read.and_then(Result::ok),
        };
        let Some(named) = manifest
            .as_ref()
            .and_then(|m| m.at(&["records", "root"]))
            .and_then(Value::as_str)
        else {
            return Ok(printed(
                String::new(),
                format!("{at} is not a manifest from vcrs manifest --json: it names no root.\n"),
                2,
            ));
        };
        root = Some(named.to_string());
        match snapshot::manifest_fingerprint(manifest.as_ref().unwrap_or(&Value::Null)) {
            Ok(fingerprint) => under = Some(fingerprint.to_string()),
            Err(refused) => return Ok(printed(String::new(), format!("{}\n", refused.message), 1)),
        }
    }
    let root =
        root.ok_or_else(|| Usage("check register verify takes --root=<sha256:...> or --manifest=<file>".into()))?;
    let proof = file(path)
        .and_then(|b| checkable_vcrs::decode(&b).ok())
        .unwrap_or(Value::Null);
    let line = proof.get("line").and_then(Value::as_str);
    let nodes: Option<Vec<Value>> = match proof.get("proof") {
        Some(Value::Array(items)) => Some(items.clone()),
        Some(Value::Object(members)) => Some(members.iter().map(|(_, v)| v.clone()).collect()),
        _ => None,
    };
    let (Some(line), Some(index), Some(size), Some(nodes)) =
        (line, integer(proof.get("index")), integer(proof.get("size")), nodes)
    else {
        return Ok(printed(
            String::new(),
            format!("{path} is not a proof from vcrs proof: it needs line, index, size and proof.\n"),
            2,
        ));
    };
    if !snapshot::includes(&root, line, index, size, &nodes) {
        return Ok(printed(
            format!("✗ The proof does not place '{line}' under {root}.\n"),
            String::new(),
            1,
        ));
    }
    let mut out = vec![format!("✓ '{line}' is in the snapshot under {root}.")];
    if let Some(under) = under {
        out.push(format!(
            "  The manifest {under} commits to that root: check its anchor's timestamp against this fingerprint."
        ));
    }
    out.push(String::new());
    Ok(printed(out.join("\n"), String::new(), 0))
}
