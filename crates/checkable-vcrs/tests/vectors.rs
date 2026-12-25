use checkable_seal::{Value, parse};
use std::path::PathBuf;

fn vectors() -> Vec<(String, Value)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../vcrs/vectors");
    let mut found = Vec::new();
    for folder in std::fs::read_dir(&root).unwrap_or_else(|e| panic!("{}: {e}", root.display())) {
        let folder = folder.expect("a folder entry").path();
        for file in std::fs::read_dir(&folder).expect("a vectors folder") {
            let path = file.expect("a file entry").path();
            if path.extension().is_some_and(|e| e == "json") {
                let bytes = std::fs::read(&path).expect("readable");
                let name = path.strip_prefix(&root).expect("under root").display().to_string();
                found.push((name, parse(&bytes).expect("the vector is JSON")));
            }
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

#[test]
fn the_built_in_schemas_are_the_standards_own_byte_for_byte() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../vcrs/schema");
    let mut theirs: Vec<String> = std::fs::read_dir(&folder)
        .expect("the standard's schema folder")
        .map(|e| e.expect("an entry").file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".schema.json"))
        .collect();
    theirs.sort();
    let ours: Vec<&str> = checkable_vcrs::EMBEDDED_SCHEMAS.iter().map(|(n, _)| *n).collect();
    assert_eq!(ours, theirs);
    for (name, bytes) in checkable_vcrs::EMBEDDED_SCHEMAS {
        assert!(
            std::fs::read(folder.join(name)).expect("readable") == *bytes,
            "{name} differs"
        );
    }
}

#[test]
fn every_vector_holds_a_record_the_record_schema_accepts() {
    let schemas = checkable_schema::Schemas::load(checkable_vcrs::EMBEDDED_SCHEMAS).expect("the schemas load");
    for (name, vector) in vectors() {
        let errors = schemas
            .errors_as_opis("record.schema.json", vector.get("record").expect("a record"))
            .expect("checked");
        assert!(errors.is_empty(), "{name}: {errors:?}");
    }
}

/// The context a vector states (core 11.4), with the annex it names applied to the action.
fn context(vector: &Value) -> checkable_vcrs::Context {
    let none = Value::Null;
    let given = vector.get("context").unwrap_or(&none);
    let text = |name: &str| given.get(name).and_then(Value::as_str).map(str::to_string);
    let annex = match vector.get("annex").and_then(Value::as_str) {
        Some(code) => checkable_vcrs::Annex::load(code).expect("a built-in annex"),
        None => checkable_vcrs::Annex::core(),
    };
    let flows = vector
        .get("flows")
        .and_then(Value::as_object)
        .unwrap_or_default()
        .iter()
        .map(|(id, flow)| {
            let field = |name: &str| flow.get(name).and_then(Value::as_str).map(str::to_string);
            let flow = checkable_vcrs::Flow {
                informs: flow.get("informs") == Some(&Value::Bool(true)),
                live_from: field("live_from").unwrap_or_default(),
                live_to: field("live_to"),
            };
            (id.clone(), flow)
        })
        .collect();
    checkable_vcrs::Context {
        annex: annex.for_action(given.get("directive") == Some(&Value::Bool(true))),
        reference_date: text("reference_date"),
        flows,
        terms: given
            .get("opt_in_terms")
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .map(checkable_vcrs::Term::from_json)
            .collect(),
        residents: checkable_vcrs::Residents::from_json(given.get("opt_in_residents")),
        residence_on: text("residence_on"),
        parts: given
            .get("parts")
            .and_then(Value::as_array)
            .map(|p| p.iter().filter_map(Value::as_str).map(str::to_string).collect()),
        court_reference: text("court_reference"),
    }
}

fn written(grading: &checkable_vcrs::Grading) -> String {
    let reasons: Vec<&str> = grading.reasons.iter().map(|r| r.code()).collect();
    format!("{} {reasons:?}", grading.grade.as_str())
}

fn stated(expected: &Value) -> String {
    let reasons: Vec<&str> = expected
        .get("reasons")
        .and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    format!(
        "{} {reasons:?}",
        expected.get("grade").and_then(Value::as_str).unwrap_or_default()
    )
}

#[test]
fn every_vector_gets_the_grade_and_reasons_it_states_in_the_claim_and_in_each_part() {
    let mut wrong = Vec::new();
    for (name, vector) in vectors() {
        let context = context(&vector);
        let record = vector.get("record").expect("a record");
        let expected = vector.get("expected").expect("an expectation");
        let got = written(&checkable_vcrs::grade(&context, record, None));
        if got != stated(expected) {
            wrong.push(format!("{name}: states {}, gets {got}", stated(expected)));
        }
        for (part, expected) in expected.get("parts").and_then(Value::as_object).unwrap_or_default() {
            let got = written(&checkable_vcrs::grade(&context, record, Some(part)));
            if got != stated(expected) {
                wrong.push(format!(
                    "{name} in part {part}: states {}, gets {got}",
                    stated(expected)
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{} differ:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn the_built_in_annexes_are_the_standards_own_byte_for_byte_and_each_loads() {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../vcrs/annexes");
    let mut theirs: Vec<String> = std::fs::read_dir(&folder)
        .expect("the standard's annexes folder")
        .map(|e| e.expect("an entry").file_name().to_string_lossy().into_owned())
        .filter_map(|n| n.strip_suffix(".json").map(str::to_string))
        .collect();
    theirs.sort();
    let ours: Vec<&str> = checkable_vcrs::EMBEDDED_ANNEXES.iter().map(|(c, _)| *c).collect();
    assert_eq!(ours, theirs);
    let notice = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../NOTICE")).unwrap();
    for (code, bytes) in checkable_vcrs::EMBEDDED_ANNEXES {
        assert!(
            notice.contains(&format!("annexes/{code}.json")),
            "NOTICE doesn't name annex {code}"
        );
        assert!(
            std::fs::read(folder.join(format!("{code}.json"))).expect("readable") == *bytes,
            "{code} differs"
        );
        assert_eq!(checkable_vcrs::Annex::load(code).expect("it loads").code, *code);
    }
}

#[test]
fn the_example_register_gets_the_report_manifest_and_proofs_the_standard_publishes() {
    let templates = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../vcrs/templates");
    let read = |name: &str| std::fs::read(templates.join(name)).expect("readable");
    let json = |name: &str| parse(&read(name)).expect("JSON");
    let schemas = checkable_schema::Schemas::load(checkable_vcrs::EMBEDDED_SCHEMAS).expect("the schemas load");
    let expected = json("expected.json");
    let csv = read("records.csv");
    for export in [
        checkable_vcrs::read(&read("export.json"), None, &schemas).expect("export.json reads"),
        checkable_vcrs::read(&read("register.json"), Some(&csv), &schemas).expect("register.json and records.csv read"),
    ] {
        let annex = checkable_vcrs::Annex::load(export.get("annex").and_then(Value::as_str).expect("an annex"))
            .expect("a built-in annex");
        let report = checkable_vcrs::check(&export, &annex).expect("it checks");
        let array = report.to_json();
        for (id, want) in expected.get("records").and_then(Value::as_object).expect("records") {
            let got = array.at(&["grades", id]).expect("a grade");
            assert_eq!(got.get("grade"), want.get("grade"), "{id}");
            assert_eq!(got.get("reasons"), want.get("reasons"), "{id}");
            let fingerprint = report
                .fingerprints
                .iter()
                .find(|(r, _)| r == id)
                .map(|(_, f)| Value::str(f));
            assert_eq!(fingerprint.as_ref(), want.get("fingerprint"), "{id}");
        }
        let same_number = |a: &Value, b: &Value| a.as_f64().is_some() && a.as_f64() == b.as_f64() || a == b;
        for name in ["counts", "coverage"] {
            let (got, want) = (array.get(name).expect("got"), expected.get(name).expect("stated"));
            let (got, want) = (got.as_object().expect("object"), want.as_object().expect("object"));
            assert_eq!(got.len(), want.len(), "{name}");
            for ((g, gv), (w, wv)) in got.iter().zip(want) {
                assert_eq!(g, w, "{name}");
                match (gv.as_object(), wv.as_object()) {
                    (Some(gv), Some(wv)) => {
                        for ((m, p), (n, q)) in gv.iter().zip(wv) {
                            assert!(m == n && same_number(p, q), "{name}/{g}/{m}: {p:?} against {q:?}");
                        }
                    }
                    _ => assert!(same_number(gv, wv), "{name}/{g}"),
                }
            }
        }
        assert_eq!(Some(&Value::str(&report.root)), expected.get("root"));
        assert_eq!(
            Some(&Value::str(&report.manifest_fingerprint)),
            expected.get("manifest")
        );
        assert_eq!(Some(&Value::Bool(report.consistent())), expected.get("consistent"));
        assert_eq!(Some(&Value::Bool(report.verified())), expected.get("verified"));
        assert_eq!(
            report.level().map(|l| Value::str(l.as_str())).as_ref(),
            expected.get("level")
        );
        assert_eq!(array.get("findings"), expected.get("findings"));
        assert_eq!(report.manifest, json("manifest.json"));
        let published = json("statement-draft.json");
        let issued = published
            .get("issued_on")
            .and_then(Value::as_str)
            .expect("an issue date");
        let drafted = checkable_vcrs::statement::draft(&report, None, None, issued).expect("it drafts");
        assert_eq!(
            checkable_seal::canonical(&drafted),
            checkable_seal::canonical(&published)
        );

        let fingerprints = report.fingerprints.iter().cloned().collect();
        for (name, holds) in [("proof.json", true), ("proof-altered.json", false)] {
            let proof = json(name);
            let text = |m: &str| proof.get(m).and_then(Value::as_str).expect("a string");
            let int = |m: &str| proof.get(m).and_then(Value::as_f64).expect("a number") as i64;
            let nodes = proof.get("proof").and_then(Value::as_array).expect("nodes");
            assert_eq!(
                checkable_vcrs::snapshot::includes(&report.root, text("line"), int("index"), int("size"), nodes),
                holds,
                "{name}"
            );
        }
        let published = json("proof.json");
        let id = published
            .get("line")
            .and_then(Value::as_str)
            .and_then(|l| l.split(' ').next())
            .expect("an id");
        let proof = checkable_vcrs::snapshot::proof(&fingerprints, id).expect("the record is there");
        assert_eq!(Some(&Value::str(&proof.line)), published.get("line"));
        assert_eq!(Some(&Value::str(&proof.root)), published.get("root"));
        let nodes: Vec<Value> = proof.proof.iter().map(|n| Value::str(n)).collect();
        assert_eq!(Some(&Value::Array(nodes)), published.get("proof"));
    }
}

fn standard(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../vcrs")
        .join(path)
}

/// The rows of a table in core.md's section `heading`, each as its code and its other cells.
fn table(heading: &str) -> Vec<(String, Vec<String>)> {
    let core = std::fs::read_to_string(standard("core.md")).expect("core.md");
    let start = core.find(&format!("\n{heading}\n")).expect("the section") + heading.len() + 2;
    let section = &core[start..];
    let end = section
        .lines()
        .scan(0, |at, line| {
            let here = *at;
            *at += line.len() + 1;
            Some((here, line))
        })
        .find(|(_, line)| line.starts_with("# ") || line.starts_with("## "))
        .map_or(section.len(), |(at, _)| at);
    section[..end]
        .lines()
        .filter_map(|line| {
            let cells: Vec<String> = line
                .strip_prefix("| `")?
                .strip_suffix(" |")?
                .split(" | ")
                .map(str::to_string)
                .collect();
            let (code, rest) = cells.split_first()?;
            Some((code.strip_suffix('`')?.to_string(), rest.to_vec()))
        })
        .collect()
}

#[test]
fn core_11_6_defines_every_finding_in_order_with_the_outcome_check_gives_it() {
    let rows = table("### 11.6 Findings");
    let codes: Vec<&str> = rows.iter().map(|(c, _)| c.as_str()).collect();
    let ours: Vec<&str> = checkable_vcrs::Finding::ALL.iter().map(|f| f.code()).collect();
    assert_eq!(codes, ours);
    for (finding, (code, cells)) in checkable_vcrs::Finding::ALL.iter().zip(&rows) {
        let expected = match finding.outcome() {
            checkable_vcrs::Outcome::Consistent => "not consistent",
            checkable_vcrs::Outcome::Verified => "not verified",
            checkable_vcrs::Outcome::Condition => checkable_vcrs::Level::ALL
                .into_iter()
                .find(|l| finding.condition().is_some_and(|c| l.conditions().contains(&c)))
                .expect("a level")
                .as_str(),
        };
        assert_eq!(cells[0], expected, "core 11.6 gives {code} another outcome");
    }
}

#[test]
fn core_11_5_defines_every_reason_in_order_by_its_rule_and_every_vector_keeps_it() {
    let rows: Vec<_> = table("### 11.5 Reasons")
        .into_iter()
        .filter(|(_, cells)| matches!(cells.first().map(String::as_str), Some("A" | "B" | "C" | "D")))
        .collect();
    let codes: Vec<&str> = rows.iter().map(|(c, _)| c.as_str()).collect();
    let ours: Vec<&str> = checkable_vcrs::Reason::ALL.iter().map(|r| r.code()).collect();
    assert_eq!(codes, ours);
    let rank = |rule: &str| -> (u32, u32) {
        match rule.strip_prefix("4.1, rule ") {
            Some(n) => (1, n.parse().expect("a rule number")),
            None => (if rule == "4.3" { 3 } else { 4 }, 0),
        }
    };
    for (code, cells) in &rows {
        let (grade, rule) = (cells[0].as_str(), cells[1].as_str());
        let fits = match grade {
            "D" => rule
                .strip_prefix("4.1, rule ")
                .is_some_and(|n| matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8")),
            "C" => rule == "4.3",
            "B" => rule == "4.4",
            _ => false,
        };
        assert!(fits, "{code} cites {rule} at grade {grade}");
    }
    let ranks: Vec<(u32, u32)> = rows.iter().map(|(_, c)| rank(&c[1])).collect();
    assert!(ranks.is_sorted(), "the table is not in the order of its rules");

    let mut seen = std::collections::BTreeSet::new();
    for (name, vector) in vectors() {
        let expected = vector.get("expected").expect("an expectation");
        let grade = expected.get("grade").and_then(Value::as_str).expect("a grade");
        let mut last = None;
        for code in expected
            .get("reasons")
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .filter_map(Value::as_str)
        {
            let at = codes.iter().position(|c| *c == code).expect("a reason in the table");
            assert_eq!(rows[at].1[0], grade, "{name} reports {code} at grade {grade}");
            assert!(
                last.is_none_or(|l| l <= at),
                "{name} lists its reasons out of the table's order"
            );
            last = Some(at);
            seen.insert(code.to_string());
        }
    }
    assert_eq!(seen.len(), rows.len(), "a reason no vector reports");
}

#[test]
fn the_standard_names_the_version_check_implements_wherever_it_names_one() {
    fn walk(dir: &std::path::Path, root: &std::path::Path, found: &mut Vec<(String, Vec<String>)>) {
        for entry in std::fs::read_dir(dir).expect("a folder") {
            let path = entry.expect("an entry").path();
            let relative = path.strip_prefix(root).expect("under root").display().to_string();
            // The README shows how to cite the latest release, which can be older than the draft in this folder.
            if ["releases", "jurisdictions", ".git", "README.md"]
                .iter()
                .any(|skip| relative == *skip)
            {
                continue;
            }
            if path.is_dir() {
                walk(&path, root, found);
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let mut versions: Vec<String> = Vec::new();
            for marker in ["VCRS ", "checkablelaw.org/standards/vcrs/v/"] {
                for (at, _) in text.match_indices(marker) {
                    let rest = &text[at + marker.len()..];
                    let end = rest
                        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '-'))
                        .unwrap_or(rest.len());
                    let version = rest[..end].trim_end_matches(['.', '-']);
                    let digits: Vec<&str> = version.split('-').next().unwrap_or("").split('.').collect();
                    if digits.len() == 3
                        && digits
                            .iter()
                            .all(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
                        && !versions.iter().any(|v| v == version)
                    {
                        versions.push(version.to_string());
                    }
                }
            }
            if !versions.is_empty() {
                found.push((relative, versions));
            }
        }
    }
    let root = standard("");
    let mut found = Vec::new();
    walk(&root, &root, &mut found);
    for must in [
        "core.md",
        "annexes/_template.md",
        "annexes/nl.md",
        "annexes/pt.md",
        "templates/conformance-statement.md",
        "schema/export.schema.json",
        "schema/record.schema.json",
        "schema/conformance.schema.json",
    ] {
        assert!(found.iter().any(|(p, _)| p == must), "{must} names no version");
    }
    for (path, versions) in &found {
        assert_eq!(
            versions,
            &[checkable_vcrs::STANDARD_VERSION],
            "{path} names another version"
        );
    }
    for schema in ["export", "record", "conformance"] {
        let value =
            parse(&std::fs::read(standard(&format!("schema/{schema}.schema.json"))).expect("readable")).expect("JSON");
        let id = format!(
            "https://checkablelaw.org/standards/vcrs/schema/{}/{schema}.schema.json",
            checkable_vcrs::STANDARD_VERSION
        );
        assert_eq!(value.get("$id").and_then(Value::as_str), Some(id.as_str()));
        if schema != "record" {
            assert_eq!(
                value.at(&["properties", "vcrs", "const"]).and_then(Value::as_str),
                Some(checkable_vcrs::STANDARD_VERSION)
            );
        }
    }
    let register = parse(&std::fs::read(standard("templates/register.json")).expect("readable")).expect("JSON");
    assert_eq!(
        register.get("vcrs").and_then(Value::as_str),
        Some(checkable_vcrs::STANDARD_VERSION)
    );
}

#[test]
fn every_vector_states_its_records_fingerprint() {
    let vectors = vectors();
    assert_eq!(vectors.len(), 138);
    let wrong: Vec<_> = vectors
        .iter()
        .filter_map(|(name, vector)| {
            let record = vector.get("record").expect("a record");
            let stated = vector.at(&["expected", "fingerprint"]).and_then(Value::as_str);
            let got = checkable_vcrs::fingerprint(record).expect("canonical").to_string();
            (stated != Some(got.as_str())).then(|| format!("{name}: states {stated:?}, gives {got}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{} of 138 differ:\n{}", wrong.len(), wrong.join("\n"));
}
