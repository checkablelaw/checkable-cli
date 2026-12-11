//! Replays every call checkablelaw/vcrs-php made in its test suite (see `checkable-vcrs/tests/frozen/README.md`) and
//! compares the answers: the engine's calls through `checkable-vcrs`, the command line's through `check register`.
//! `cargo test -p checkable-cli --test frozen -- --nocapture` prints the count of cases that match in every call.

use checkable_seal::{Value, Why, canonical, parse};
use checkable_vcrs::{grading_json, snapshot};
use std::collections::BTreeMap;
use std::path::PathBuf;

const CASES: usize = 606;

struct Call {
    case: String,
    call: String,
    input: Value,
    out: Option<Value>,
    throws: Option<Value>,
}

fn calls() -> Vec<Vec<Call>> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../checkable-vcrs/tests/frozen/cases");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.expect("an entry").path())
        .collect();
    files.sort();
    files
        .iter()
        .map(|path| {
            std::fs::read_to_string(path)
                .expect("readable")
                .lines()
                .map(|line| {
                    let mut entry = parse(line.as_bytes()).expect("a frozen line is JSON");
                    let text = |entry: &Value, name: &str| {
                        entry.get(name).and_then(Value::as_str).expect("a string").to_string()
                    };
                    Call {
                        case: text(&entry, "case"),
                        call: text(&entry, "call"),
                        input: entry.remove("in").expect("an input"),
                        out: entry.remove("out"),
                        throws: entry.remove("throws"),
                    }
                })
                .collect()
        })
        .collect()
}

/// `None` for a call `checkable-vcrs` does not answer yet.
fn compare(call: &Call) -> Option<Result<(), String>> {
    let input = &call.input;
    Some(match call.call.as_str() {
        "canonical.json" => {
            let value = input.get("value").expect("a value");
            if let Some(kind) = value.get("$nonfinite").and_then(Value::as_str) {
                let text = match kind {
                    "NaN" => "NaN",
                    "INF" => "1e400",
                    _ => "-1e400",
                };
                return Some(match parse(text.as_bytes()).and_then(|v| canonical(&v)) {
                    Err(refused) if refused.why == Why::NotFinite && call.throws.is_some() => Ok(()),
                    got => Err(format!("php throws {:?}, rust gives {got:?}", call.throws)),
                });
            }
            same(canonical(value).ok().map(Value::String).as_ref(), call)
        }
        "canonical.fingerprint" => {
            let got = checkable_vcrs::fingerprint(input.get("record").expect("a record")).map(|f| f.to_string());
            same(got.ok().map(Value::String).as_ref(), call)
        }
        "schema.errors" => {
            let schema = input.get("schema").and_then(Value::as_str).expect("a schema name");
            let got = schemas()
                .errors_as_opis(
                    &format!("{schema}.schema.json"),
                    input.get("document").expect("a document"),
                )
                .map(|errors| Value::Array(errors.iter().map(|e| Value::str(e)).collect()));
            match got {
                Ok(got) => same(Some(&got), call),
                Err(e) => Err(format!("rust stops: {e}")),
            }
        }
        "csv.records" => {
            let csv = bytes(input.get("csv")?);
            refusal(&checkable_vcrs::records(&csv).map(Value::Array), call)
        }
        "register.read" => {
            let json = bytes(input.get("json")?);
            let csv = input.get("csv").filter(|c| **c != Value::Null).map(bytes);
            let read = checkable_vcrs::read(&json, csv.as_deref(), schemas());
            let read = read.map(|document| Value::Object(vec![("document".into(), document)]));
            refusal(&read, call)
        }
        "annex.load" => {
            let code = input.get("code").and_then(Value::as_str).expect("a code");
            match (checkable_vcrs::Annex::load(code), &call.out) {
                (Ok(got), Some(want)) if Some(&got) == annex(want).as_ref() => Ok(()),
                (Err(invalid), None) => refusal(&Err(invalid), call),
                (got, _) => Err(format!("php gives {:?}, rust {got:?}", call.out)),
            }
        }
        "grader.grade" => {
            let given = input.get("context").expect("a context");
            let text = |name: &str| given.get(name).and_then(Value::as_str).map(str::to_string);
            let flows = given
                .get("flows")
                .and_then(Value::as_object)
                .unwrap_or_default()
                .iter()
                .map(|(id, f)| {
                    let field = |name: &str| f.get(name).and_then(Value::as_str).map(str::to_string);
                    let flow = checkable_vcrs::Flow {
                        informs: f.get("informs") == Some(&Value::Bool(true)),
                        live_from: field("live_from").unwrap_or_default(),
                        live_to: field("live_to"),
                    };
                    (id.clone(), flow)
                })
                .collect();
            let context = checkable_vcrs::Context {
                annex: annex(given.get("annex")?)?,
                reference_date: text("reference_date"),
                flows,
                terms: given
                    .get("terms")
                    .and_then(Value::as_array)
                    .unwrap_or_default()
                    .iter()
                    .map(checkable_vcrs::Term::from_json)
                    .collect(),
                residents: checkable_vcrs::Residents::from_json(given.get("residents")),
                residence_on: text("residence_on"),
                parts: given
                    .get("parts")
                    .and_then(Value::as_array)
                    .map(|p| p.iter().filter_map(Value::as_str).map(str::to_string).collect()),
                court_reference: text("court_reference"),
            };
            let part = input.get("part").and_then(Value::as_str);
            let grading = checkable_vcrs::grade(&context, input.get("record").expect("a record"), part);
            same(Some(&grading_json(&grading)), call)
        }
        "canonical.lines" => {
            let lines = snapshot::lines(&fingerprints(input));
            same(Some(&Value::Array(lines.iter().map(|l| Value::str(l)).collect())), call)
        }
        "canonical.root" => same(Some(&Value::String(snapshot::root(&fingerprints(input)))), call),
        "canonical.proof" => {
            let id = input.get("id").and_then(Value::as_str).expect("an id");
            let got = snapshot::proof(&fingerprints(input), id).map(|p| {
                Value::Object(vec![
                    ("line".into(), Value::String(p.line)),
                    ("index".into(), Value::Number(p.index.into())),
                    ("size".into(), Value::Number(p.size.into())),
                    (
                        "proof".into(),
                        Value::Array(p.proof.into_iter().map(Value::String).collect()),
                    ),
                    ("root".into(), Value::String(p.root)),
                ])
            });
            same(got.as_ref(), call)
        }
        "canonical.includes" => {
            let text = |name: &str| input.get(name).and_then(Value::as_str).expect("a string");
            let int = |name: &str| input.get(name).and_then(Value::as_f64).expect("an integer") as i64;
            let proof = input.get("proof").and_then(Value::as_array).expect("a proof");
            let got = snapshot::includes(text("root"), text("line"), int("index"), int("size"), proof);
            same(Some(&Value::Bool(got)), call)
        }
        "canonical.manifest" => {
            let root = input.get("root").and_then(Value::as_str).expect("a root");
            same(
                Some(&snapshot::manifest(input.get("export").expect("an export"), root)),
                call,
            )
        }
        "canonical.manifestFingerprint" => {
            let got = snapshot::manifest_fingerprint(input.get("manifest").expect("a manifest"));
            same(got.ok().map(|f| Value::String(f.to_string())).as_ref(), call)
        }
        "check.run" => {
            let annex = annex(input.get("annex").expect("an annex")).expect("a frozen annex reads");
            match (
                checkable_vcrs::check(input.get("document").expect("a document"), &annex),
                &call.out,
            ) {
                (Ok(report), Some(want)) => match first_difference("", &report_view(&report), want) {
                    None => Ok(()),
                    Some(difference) => Err(difference),
                },
                (got, _) => Err(format!("php gives {:?}, rust {got:?}", call.throws)),
            }
        }
        "statement.draft" => {
            let annex = annex(input.get("annex").expect("an annex")).expect("a frozen annex reads");
            let report = checkable_vcrs::check(input.get("document").expect("a document"), &annex).expect("it checks");
            let level = input.get("level").and_then(Value::as_str).map(|l| {
                checkable_vcrs::Level::ALL
                    .into_iter()
                    .find(|x| x.as_str() == l)
                    .expect("a level")
            });
            let auditor = input.get("auditor").filter(|a| **a != Value::Null);
            let issued = input.get("issued_on").and_then(Value::as_str).expect("an issue date");
            match (
                checkable_vcrs::statement::draft(&report, level, auditor, issued),
                &call.out,
                &call.throws,
            ) {
                (Ok(got), Some(want), _) => match first_difference("", &got, want) {
                    None => Ok(()),
                    Some(difference) => Err(difference),
                },
                (Err(message), _, Some(thrown)) if thrown.get("message") == Some(&Value::String(message.clone())) => {
                    Ok(())
                }
                (got, _, _) => Err(format!(
                    "php gives {:?} / throws {:?}, rust {got:?}",
                    call.out, call.throws
                )),
            }
        }
        "cli" => command_line(input, call),
        _ => return None,
    })
}

/// `bin/vcrs <arguments>` against `check register <arguments>`, its files written to a folder of their own: the same
/// standard output line for line, and the exit code bin/vcrs gives mapped onto check's 0, 1 and 2.
fn command_line(input: &Value, call: &Call) -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!(
        "checkable-frozen-{}-{}",
        std::process::id(),
        call.case
            .bytes()
            .fold(0u64, |h, b| h.wrapping_mul(31).wrapping_add(u64::from(b)))
    ));
    std::fs::create_dir_all(&dir).expect("a scratch folder");
    let mut arguments = input
        .get("arguments")
        .and_then(Value::as_str)
        .expect("arguments")
        .to_string();
    for (i, (name, base64)) in input
        .get("files")
        .and_then(Value::as_object)
        .unwrap_or_default()
        .iter()
        .enumerate()
    {
        let folder = dir.join(i.to_string());
        std::fs::create_dir_all(&folder).expect("a scratch folder");
        let path = folder.join(name.rsplit('/').next().unwrap_or(name).trim_matches(['{', '}']));
        std::fs::write(&path, bytes(base64)).expect("written");
        arguments = arguments.replace(name.as_str(), &path.display().to_string());
    }
    let words: Vec<&str> = arguments.split(' ').collect();
    let words = match words.as_slice() {
        ["check", rest @ ..] => rest.to_vec(),
        other => other.to_vec(),
    };
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_check"))
        .arg("register")
        .args(&words)
        .output()
        .expect("check runs");
    let _ = std::fs::remove_dir_all(&dir);
    let got: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .replace(&dir.display().to_string(), "")
        .lines()
        .map(str::to_string)
        .collect();
    let want = call.out.as_ref().expect("an output");
    let lines: Vec<&str> = want
        .get("output")
        .and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let status = want.get("status").and_then(Value::as_f64).expect("a status") as i32;
    let codes: &[i32] = match status {
        0 => &[0],
        2 | 70 => &[2],
        3 => &[1, 2],
        _ => &[1],
    };
    let code = output.status.code().unwrap_or(-1);
    if got != lines || !codes.contains(&code) {
        return Err(format!(
            "bin/vcrs prints {lines:?} and exits {status}; check prints {got:?} and exits {code}"
        ));
    }
    Ok(())
}

fn fingerprints(input: &Value) -> BTreeMap<String, String> {
    input
        .get("fingerprints")
        .and_then(Value::as_object)
        .unwrap_or_default()
        .iter()
        .map(|(id, f)| (id.clone(), f.as_str().expect("a fingerprint").to_string()))
        .collect()
}

/// The report as the harness's `Log::view` wrote it.
fn report_view(report: &checkable_vcrs::Report) -> Value {
    use checkable_vcrs::php;
    let part_gradings = report
        .part_gradings
        .iter()
        .map(|(id, parts)| {
            let parts = parts.iter().map(|(p, g)| (p.clone(), grading_json(g))).collect();
            (id.clone(), php::array(parts))
        })
        .collect();
    let fingerprints = report
        .fingerprints
        .iter()
        .map(|(id, f)| (id.clone(), Value::str(f)))
        .collect();
    let sorted: BTreeMap<String, String> = report.fingerprints.iter().cloned().collect();
    Value::Object(vec![
        ("array".into(), report.to_json()),
        (
            "blocking".into(),
            Value::Array(report.blocking().into_iter().map(checkable_vcrs::found_json).collect()),
        ),
        ("group_coverage".into(), report.group_coverage_json(false)),
        ("part_gradings".into(), php::array(part_gradings)),
        ("fingerprints".into(), php::array(fingerprints)),
        ("manifest".into(), report.manifest.clone()),
        (
            "lines".into(),
            Value::Array(snapshot::lines(&sorted).iter().map(|l| Value::str(l)).collect()),
        ),
        (
            "level".into(),
            report.level().map_or(Value::Null, |l| Value::str(l.as_str())),
        ),
    ])
}

/// Where two views differ, the first path at which they do.
fn first_difference(path: &str, a: &Value, b: &Value) -> Option<String> {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) if x.len() == y.len() => x.iter().zip(y).find_map(|((m, p), (n, q))| {
            if m == n {
                first_difference(&format!("{path}/{m}"), p, q)
            } else {
                Some(format!("{path}: member {m} against {n}"))
            }
        }),
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => x
            .iter()
            .zip(y)
            .enumerate()
            .find_map(|(i, (p, q))| first_difference(&format!("{path}/{i}"), p, q)),
        _ if json_eq(a, b) => None,
        _ => Some(format!(
            "{path}: php {}, rust {}",
            checkable_seal::write(b).chars().take(300).collect::<String>(),
            checkable_seal::write(a).chars().take(300).collect::<String>()
        )),
    }
}

/// An annex as vcrs-php's `get_object_vars` wrote it, its members named in camel case.
fn annex(php: &Value) -> Option<checkable_vcrs::Annex> {
    let names = [
        ("code", "code"),
        ("title", "title"),
        ("forum", "forum"),
        ("optInAbroad", "opt_in_abroad"),
        ("optInResidents", "opt_in_residents"),
        ("optInWindow", "opt_in_window"),
        ("optInChannel", "opt_in_channel"),
        ("parallelDeclaration", "parallel_declaration"),
        ("schemes", "schemes"),
        ("optInPart", "opt_in_part"),
        ("optInPartUnsettled", "opt_in_part_unsettled"),
    ];
    let members = names
        .iter()
        .filter_map(|(php_name, name)| Some(((*name).to_string(), php.get(php_name)?.clone())))
        .collect();
    checkable_vcrs::Annex::from_json(&Value::Object(members))
}

/// The answer against PHP's, where PHP may have thrown `InvalidRegister` with its list of errors.
fn refusal(got: &Result<Value, checkable_vcrs::Invalid>, call: &Call) -> Result<(), String> {
    match (got, &call.out, &call.throws) {
        (Ok(got), Some(want), _) if json_eq(got, want) => Ok(()),
        (Err(invalid), _, Some(thrown)) => {
            let errors: Vec<&str> = thrown
                .get("errors")
                .and_then(Value::as_array)
                .unwrap_or_default()
                .iter()
                .filter_map(Value::as_str)
                .collect();
            if invalid.0 == errors {
                Ok(())
            } else {
                Err(format!("php throws {errors:?}, rust {:?}", invalid.0))
            }
        }
        _ => Err(format!(
            "php gives {} / throws {:?}, rust gives {got:?}",
            call.out.as_ref().map(checkable_seal::write).unwrap_or_default(),
            call.throws
        )),
    }
}

/// JSON equality with members in order and numbers by value, as PHP's decoder holds them.
fn json_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(_), Value::Number(_)) => a.as_f64() == b.as_f64(),
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| json_eq(p, q)),
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|((m, p), (n, q))| m == n && json_eq(p, q))
        }
        _ => a == b,
    }
}

fn bytes(base64: &Value) -> Vec<u8> {
    let text = base64.as_str().expect("base64");
    let value = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        _ => 63,
    };
    let digits: Vec<u8> = text.bytes().filter(|c| *c != b'=').map(value).collect();
    digits
        .chunks(4)
        .flat_map(|chunk| {
            let n = chunk.iter().fold(0u32, |n, d| n << 6 | u32::from(*d)) << (6 * (4 - chunk.len()));
            let bytes = n.to_be_bytes();
            bytes[1..chunk.len()].to_vec()
        })
        .collect()
}

fn schemas() -> &'static checkable_schema::Schemas {
    static SCHEMAS: std::sync::OnceLock<checkable_schema::Schemas> = std::sync::OnceLock::new();
    SCHEMAS.get_or_init(|| checkable_schema::Schemas::load(checkable_vcrs::EMBEDDED_SCHEMAS).expect("the schemas load"))
}

/// The answer against PHP's: the same output, or both refuse.
fn same(got: Option<&Value>, call: &Call) -> Result<(), String> {
    match (got, &call.out) {
        (Some(got), Some(want)) if got == want => Ok(()),
        (None, None) if call.throws.is_some() => Ok(()),
        _ => Err(format!(
            "php gives {:?} / throws {:?}, rust gives {got:?}",
            call.out, call.throws
        )),
    }
}

#[test]
fn every_frozen_call_gets_the_answer_vcrs_php_gave() {
    let cases = calls();
    assert_eq!(cases.len(), 583);
    let mut tally: BTreeMap<&str, [usize; 3]> = BTreeMap::new();
    let mut differences = Vec::new();
    let mut matching = 0;
    for case in &cases {
        let mut whole = true;
        for call in case {
            let [same, differ, pending] = tally.entry(call.call.as_str()).or_default();
            match compare(call) {
                Some(Ok(())) => *same += 1,
                Some(Err(why)) => {
                    *differ += 1;
                    whole = false;
                    differences.push(format!("{} in {}: {why}", call.call, call.case));
                }
                None => {
                    *pending += 1;
                    whole = false;
                }
            }
        }
        matching += usize::from(whole);
    }
    println!("cases matching vcrs-php in every call: {matching} of {CASES}");
    for (call, [same, differ, pending]) in &tally {
        println!("  {call}: {same} same, {differ} differ, {pending} not answered yet");
    }
    assert!(
        differences.is_empty(),
        "{} calls differ:\n{}",
        differences.len(),
        differences.join("\n")
    );
}
