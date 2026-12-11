use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

fn check(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_check"))
        .args(args)
        .output()
        .expect("the binary runs")
}

fn sibling(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..").join(path)
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn scratch(name: &str, contents: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("checkable-cli-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, contents).unwrap();
    path
}

fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("checkable-cli-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn copy_standard(to: &Path) {
    copy_tree(&sibling("vlrs/schema"), &to.join("schema"));
    copy_tree(&sibling("vlrs/vectors"), &to.join("vectors"));
    std::fs::copy(sibling("vlrs/core.md"), to.join("core.md")).unwrap();
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_tree(&path, &target);
        } else {
            std::fs::copy(&path, &target).unwrap();
        }
    }
}

const ROW: &str =
    r#"{"id":"x","family":"reference","kind":"danglingRef","resolution":"dangling","coverage_from":"2002-01-01"}"#;

#[test]
fn a_stray_file_in_vectors_is_passed_over() {
    let dir = scratch_dir("stray");
    copy_standard(&dir);
    std::fs::write(dir.join("vectors/.DS_Store"), "").unwrap();
    let out = check(&["law", "--cache", "/nonexistent", dir.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(
        stdout(&out).contains("checking a standard's folder"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn a_run_folder_reports_a_bad_row_and_an_unreadable_file_and_goes_on() {
    let dir = scratch_dir("run");
    std::fs::write(dir.join("formalisation.json"), "{}").unwrap();
    std::fs::create_dir_all(dir.join("results")).unwrap();
    std::fs::write(
        dir.join("results/faults.jsonl"),
        format!("not json\n{ROW}\n{{\"a\":1,\"a\":2}}\n"),
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("controls/seeded.jsonl")).unwrap();
    let out = check(&["law", dir.to_str().unwrap()]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(
        text.contains("FAIL results/faults.jsonl line 1\n    is not JSON: not_json\n"),
        "{text}"
    );
    assert!(
        text.contains("FAIL results/faults.jsonl line 3\n    is not JSON: duplicate_name\n"),
        "{text}"
    );
    assert!(text.contains("ok   results/faults.jsonl line 2 against"), "{text}");
    assert!(text.contains("FAIL controls/seeded.jsonl\n"), "{text}");
    assert!(!text.contains("controls/seeded.jsonl\n    missing"), "{text}");
    assert!(text.contains("FAIL results/references.jsonl\n    missing"), "{text}");
}

#[test]
fn a_run_with_no_faults_passes_its_faults_file() {
    let dir = scratch_dir("clean-run");
    std::fs::write(dir.join("formalisation.json"), "{}").unwrap();
    std::fs::create_dir_all(dir.join("results")).unwrap();
    std::fs::create_dir_all(dir.join("controls")).unwrap();
    std::fs::write(dir.join("results/faults.jsonl"), "").unwrap();
    std::fs::write(dir.join("controls/seeded.jsonl"), format!("{ROW}\n")).unwrap();
    std::fs::write(dir.join("results/references.jsonl"), "").unwrap();
    let out = check(&["law", dir.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
    assert!(
        stdout(&out).ends_with("\n1 row(s), 2 check(s), 0 failure(s)\n"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn the_dutch_run_gets_from_check_what_it_gets_from_the_standards_own_checker() {
    use std::io::Write as _;
    let run = sibling("vlrs/checker/run");
    let venv = std::env::var_os("VLRS_VENV");
    // Written to stderr directly, since the test harness captures eprintln! of a passing test.
    let skip = |why: &str| {
        let _ = writeln!(std::io::stderr(), "SKIPPED the comparison with checker/run: {why}");
    };
    let Some(venv) = venv else {
        return skip("set VLRS_VENV to a Python venv that has jsonschema");
    };
    if !run.is_file() {
        return skip(&format!("{} is absent", run.display()));
    }
    if !Path::new(&venv).join("bin/python").is_file() {
        return skip(&format!("VLRS_VENV has no bin/python: {}", Path::new(&venv).display()));
    }
    let folder = sibling("vlrs/runs/nl");
    let python = Command::new(&run)
        .arg(&folder)
        .env("VLRS_VENV", &venv)
        .output()
        .expect("checker/run runs");
    let ours = check(&["law", folder.to_str().unwrap()]);
    assert_eq!(
        stdout(&ours),
        stdout(&python),
        "{}",
        String::from_utf8_lossy(&python.stderr)
    );
    assert_eq!(ours.status.code(), python.status.code());
    assert_eq!(ours.status.code(), Some(0));
}

#[test]
fn a_run_fails_each_rows_file_the_checker_does_not_read_in_the_standards_order() {
    let dir = scratch_dir("extra-run");
    std::fs::write(dir.join("formalisation.json"), "{}").unwrap();
    for folder in ["results", "controls", "results/old", "results-x"] {
        std::fs::create_dir_all(dir.join(folder)).unwrap();
    }
    for file in [
        "results/faults.jsonl",
        "controls/seeded.jsonl",
        "results/references.jsonl",
    ] {
        std::fs::write(dir.join(file), "").unwrap();
    }
    for file in [
        "results/old/b.jsonl",
        "results/extra.jsonl",
        "results-x/a.jsonl",
        "z.jsonl",
        "results/notes.txt",
    ] {
        std::fs::write(dir.join(file), format!("{ROW}\n")).unwrap();
    }
    let out = check(&["law", dir.to_str().unwrap()]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(1), "{text}");
    let unread = "\n    holds rows the checker does not read\n";
    let expected = format!(
        "FAIL z.jsonl{unread}FAIL results/extra.jsonl{unread}FAIL results-x/a.jsonl{unread}FAIL results/old/b.jsonl{unread}"
    );
    assert!(text.contains(&expected), "{text}");
    assert!(text.ends_with("\n0 row(s), 5 check(s), 4 failure(s)\n"), "{text}");
}

#[test]
fn a_run_checks_each_file_against_its_own_schema_whatever_its_rows_look_like() {
    let references = std::fs::read_to_string(sibling("vlrs/runs/nl/results/references.jsonl")).unwrap();
    let reference = references.lines().next().unwrap();
    let dir = scratch_dir("swapped-run");
    std::fs::write(dir.join("formalisation.json"), "{}").unwrap();
    std::fs::create_dir_all(dir.join("results")).unwrap();
    std::fs::create_dir_all(dir.join("controls")).unwrap();
    std::fs::write(dir.join("results/faults.jsonl"), format!("{reference}\n")).unwrap();
    std::fs::write(dir.join("controls/seeded.jsonl"), format!("{ROW}\n")).unwrap();
    std::fs::write(dir.join("results/references.jsonl"), format!("{ROW}\n")).unwrap();
    let out = check(&["law", dir.to_str().unwrap()]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(
        text.contains("FAIL results/faults.jsonl line 1 against fault-row.schema.json"),
        "{text}"
    );
    assert!(
        text.contains("FAIL results/references.jsonl line 1 against reference.schema.json"),
        "{text}"
    );
    assert!(
        text.contains("ok   controls/seeded.jsonl line 1 against fault-row.schema.json"),
        "{text}"
    );
}

#[test]
fn a_hidden_file_is_passed_over_and_a_broken_vector_fails_alone() {
    let dir = scratch_dir("broken");
    copy_standard(&dir);
    let shipped = std::fs::read_dir(dir.join("vectors/nl")).unwrap().count();
    std::fs::write(dir.join("vectors/nl/._dangling.json"), b"\x00\x05\x16\x07").unwrap();
    std::fs::write(dir.join("vectors/nl/zz-broken.json"), "not json").unwrap();
    let out = check(&["law", "--cache", "/nonexistent", dir.to_str().unwrap()]);
    let text = stdout(&out);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(
        text.contains("FAIL vectors/nl/zz-broken.json\n    is not JSON: not_json\n"),
        "{text}"
    );
    assert!(!text.contains("._dangling"), "{text}");
    assert!(text.contains(&format!("\n{shipped} vectors,")), "{text}");
}

#[test]
fn the_label_counts_the_rows_it_read() {
    let rows = scratch("two-rows.jsonl", &format!("{ROW}\nnot json\n{ROW}\n"));
    let out = check(&["law", "--json", rows.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(stdout(&out).contains(r#""kind":"2 fault rows""#), "{}", stdout(&out));
}

#[test]
fn a_file_that_is_not_json_fails_the_law_check() {
    let bad = scratch("bad.json", "{");
    let out = check(&["law", bad.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(stdout(&out).contains("    is not JSON: not_json\n"), "{}", stdout(&out));
}

#[test]
fn the_standard_folder_reads_every_shipped_vector() {
    let shipped: usize = std::fs::read_dir(sibling("vlrs/vectors"))
        .unwrap()
        .map(|g| g.unwrap().path())
        .filter(|g| g.is_dir())
        .map(|g| {
            std::fs::read_dir(g)
                .unwrap()
                .filter(|f| f.as_ref().unwrap().path().extension().is_some_and(|e| e == "json"))
                .count()
        })
        .sum();
    let out = check(&["law", "--cache", "/nonexistent", sibling("vlrs").to_str().unwrap()]);
    assert!(
        stdout(&out).contains(&format!("\n{shipped} vectors,")),
        "{}",
        stdout(&out)
    );
}

#[test]
fn an_empty_jsonl_fails() {
    let empty = scratch("empty.jsonl", "\n");
    let out = check(&["law", empty.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(stdout(&out).contains("no rows"), "{}", stdout(&out));
}

#[test]
fn a_closed_pipe_ends_check_quietly() {
    let wide = scratch("wide.json", &format!("[{}0]", "0,".repeat(200_000)));
    let mut child = Command::new(env!("CARGO_BIN_EXE_check"))
        .args(["seal", "canonical", wide.to_str().unwrap()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut first = [0; 10];
    child.stdout.take().unwrap().read_exact(&mut first).unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
}

#[cfg(unix)]
#[test]
fn an_argument_that_is_not_utf8_is_a_usage_error() {
    use std::os::unix::ffi::OsStrExt;
    let out = Command::new(env!("CARGO_BIN_EXE_check"))
        .arg("law")
        .arg(std::ffi::OsStr::from_bytes(b"\xff.json"))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("not UTF-8"), "{stderr}");
}

#[test]
fn help_and_version_answer_after_a_subject_too() {
    let help = check(&["seal", "--help"]);
    assert_eq!(help.status.code(), Some(0));
    assert!(stdout(&help).starts_with("check 0."), "{}", stdout(&help));
    assert!(stdout(&help).contains("Usage:"));
    let last = stdout(&help).lines().last().unwrap_or_default().to_string();
    assert!(last.contains("https://checkablelaw.org"), "{last}");
    let version = check(&["law", "--version"]);
    assert_eq!(version.status.code(), Some(0));
    assert_eq!(stdout(&version), format!("check {}\n", env!("CARGO_PKG_VERSION")));
}

#[test]
fn json_holds_for_a_command_line_that_does_not_parse() {
    let out = check(&["--json", "--bogus"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(stdout(&out).starts_with(r#"{"error":"#), "{}", stdout(&out));
}

#[test]
fn a_file_given_twice_to_check_seal_is_found_both_times() {
    let doc = scratch("twice.xml", "<doc/>");
    let fingerprint = checkable_seal::Fingerprint::of(b"<doc/>");
    let statement = scratch(
        "twice-statement.json",
        &format!(
            r#"{{"form":"example.doc/1","doc":{{"fingerprint":"{fingerprint}","over":"bytes"}},"stated_at":"2026-12-11T10:00:00Z"}}"#
        ),
    );
    let (s, d) = (statement.to_str().unwrap(), doc.to_str().unwrap());
    let out = check(&["seal", s, d, d]);
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
}

#[test]
fn every_seal_statement_vector_is_taken_and_every_refused_one_fails() {
    let file = std::fs::read(sibling("seal/vectors/statement.json")).unwrap();
    let vectors = checkable_seal::parse(&file).unwrap();
    for case in vectors.get("statements").and_then(|v| v.as_array()).unwrap() {
        let path = scratch("good.json", &checkable_seal::write(case.get("statement").unwrap()));
        let out = check(&["seal", "--json", path.to_str().unwrap()]);
        assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
        assert!(stdout(&out).contains(case.get("fingerprint").unwrap().as_str().unwrap()));
    }
    for case in vectors.get("refused").and_then(|v| v.as_array()).unwrap() {
        let path = scratch("bad.json", &checkable_seal::write(case.get("statement").unwrap()));
        let out = check(&["seal", path.to_str().unwrap()]);
        let why = case.get("why").unwrap().as_array().unwrap()[0].as_str().unwrap();
        assert_eq!(
            out.status.code(),
            Some(1),
            "{}",
            case.get("name").unwrap().as_str().unwrap()
        );
        assert!(stdout(&out).contains(why), "{why}: {}", stdout(&out));
    }
}

#[test]
fn seal_fingerprint_and_canonical_print_what_the_vectors_say() {
    let empty = scratch("empty", "");
    assert_eq!(
        stdout(&check(&["seal", "fingerprint", empty.to_str().unwrap()])),
        "sha256:e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\n"
    );
    let messy = scratch(
        "messy.json",
        r#"{ "b" : [ 1 , 2 ] , "a" : { "y" : null , "x" : true } }"#,
    );
    assert_eq!(
        stdout(&check(&["seal", "canonical", messy.to_str().unwrap()])),
        r#"{"a":{"x":true,"y":null},"b":[1,2]}"#
    );
    let twice = scratch("twice.json", r#"{"a":1,"a":2}"#);
    let out = check(&["seal", "canonical", twice.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stdout(&out).contains("duplicate_name"));
}

#[test]
fn law_names_the_kind_of_file_it_took() {
    let vector = sibling("vlrs/vectors/nl/dangling.json");
    let out = check(&["law", "--cache", "/nonexistent", vector.to_str().unwrap()]);
    assert!(stdout(&out).starts_with("checking a test vector\n"), "{}", stdout(&out));
    assert_eq!(
        out.status.code(),
        Some(1),
        "without the publisher's bytes the citation check fails"
    );
    assert!(stdout(&out).contains("pass --fetch"), "{}", stdout(&out));

    let row = scratch("row.json", ROW);
    let out = check(&["law", "--json", row.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
    assert!(stdout(&out).contains(r#""kind":"a fault row""#));
}

#[test]
fn law_refuses_a_bare_hex_fingerprint_in_a_fault_row() {
    let row = scratch(
        "bare.json",
        &format!(
            r#"{{"family":"reference","kind":"danglingRef","source_fingerprint":"{}"}}"#,
            "a".repeat(64)
        ),
    );
    let out = check(&["law", row.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(stdout(&out).contains("source_fingerprint"));
}

#[test]
fn a_wrong_command_line_exits_two() {
    assert_eq!(check(&["vlrs"]).status.code(), Some(2));
    assert_eq!(check(&["law"]).status.code(), Some(2));
    assert_eq!(check(&["law", "--nope", "x"]).status.code(), Some(2));
}

#[test]
fn a_file_naming_another_version_passes_its_schema_and_fails_the_version_line() {
    let row = |standard: &str| ROW.replace(r#""id":"x""#, &format!(r#""id":"x","standard":"{standard}""#));
    let other = check(&[
        "law",
        scratch("alpha-row.json", &row("0.1.0-alpha.1")).to_str().unwrap(),
    ]);
    let out = stdout(&other);
    assert_eq!(other.status.code(), Some(1), "{out}");
    assert!(
        out.contains("ok   ") && out.contains("against fault-row.schema.json"),
        "{out}"
    );
    assert!(out.contains("names the version checked, 0.1.0-beta.1"), "{out}");
    assert!(out.contains("names 0.1.0-alpha.1, not 0.1.0-beta.1"), "{out}");
    let same = check(&["law", scratch("beta-row.json", &row("0.1.0-beta.1")).to_str().unwrap()]);
    assert_eq!(same.status.code(), Some(0), "{}", stdout(&same));

    let dir = scratch_dir("version");
    copy_tree(&sibling("vlrs/schema"), &dir.join("schema"));
    let core = std::fs::read_to_string(sibling("vlrs/core.md")).unwrap();
    std::fs::write(
        dir.join("core.md"),
        core.replacen("VLRS 0.1.0-beta.1,", "VLRS 9.9.9,", 1),
    )
    .unwrap();
    let standard = dir.to_str().unwrap();
    let later = check(&[
        "law",
        "--standard",
        standard,
        scratch("later-row.json", &row("9.9.9")).to_str().unwrap(),
    ]);
    assert_eq!(later.status.code(), Some(0), "{}", stdout(&later));
    let now = check(&[
        "law",
        "--standard",
        standard,
        scratch("now-row.json", &row("0.1.0-beta.1")).to_str().unwrap(),
    ]);
    assert!(
        stdout(&now).contains("names 0.1.0-beta.1, not 9.9.9"),
        "{}",
        stdout(&now)
    );
}

#[test]
fn supports_names_each_standard_by_its_own_version() {
    let out = stdout(&check(&["--supports"]));
    assert!(out.starts_with("check 0.1.0\n"));
    assert!(out.contains("Seal 1.0"));
    assert!(out.contains("VLRS 0.1.0-beta.1"));
    assert!(out.contains("register  VCRS 0.2.0-beta.2\n"));
    for asked in ["--supports", "--help"] {
        assert!(!stdout(&check(&[asked])).contains("not built"), "{asked}");
    }
}

#[test]
fn the_built_in_schemas_equal_the_standard_folder() {
    let ours = checkable_vlrs::EMBEDDED_SCHEMAS;
    let mut theirs: Vec<String> = std::fs::read_dir(sibling("vlrs/schema"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".schema.json"))
        .collect();
    theirs.sort();
    let mut names: Vec<&str> = ours.iter().map(|(n, _)| *n).collect();
    names.sort_unstable();
    assert_eq!(
        names, theirs,
        "checkablelaw/vlrs has other schemas than the built-in ones"
    );
    for &(name, bytes) in ours {
        let theirs = std::fs::read(sibling("vlrs/schema").join(name)).unwrap();
        assert_eq!(bytes, theirs, "{name} differs from checkablelaw/vlrs; copy it again");
    }
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// vcrs-php's CheckTest runs these command lines through `exec`, so the frozen answers do not hold them. Each output
/// line is the one bin/vcrs prints; each exit code is bin/vcrs's mapped onto check's 0, 1 and 2.
#[test]
fn register_command_lines_answer_as_bin_vcrs_does_under_checks_exit_codes() {
    let template = |name: &str| sibling("vcrs/templates").join(name).display().to_string();
    let code = |output: &Output| output.status.code().expect("an exit code");
    let records = format!("--records={}", template("records.csv"));
    let export = std::fs::read_to_string(template("export.json")).unwrap();
    let mut document = checkable_seal::parse(export.as_bytes()).unwrap();
    let compact = checkable_vcrs::php::encode(&document, false);

    let changed = |name: &str, from: &str, to: &str| {
        let path = scratch(name, &compact.replacen(from, to, 1));
        code(&check(&["register", path.to_str().unwrap()]))
    };
    assert_eq!(changed("ok.json", "", ""), 0);
    assert_eq!(
        changed("dup.json", r#""annex":"nl""#, r#""annex":"nl","annex":"be""#),
        1
    );
    assert_eq!(
        changed(
            "late.json",
            r#""live_from":"2026-09-01""#,
            r#""live_from":"2026-09-05""#
        ),
        1
    );
    assert_eq!(changed("graded.json", r#""grade":"C""#, r#""grade":"B""#), 1);

    let records_of = document.get_mut("records").unwrap();
    let checkable_seal::Value::Array(items) = records_of else {
        panic!("records")
    };
    let mut twin = items[1].clone();
    twin.set("id", items[0].get("id").unwrap().clone());
    items.push(twin);
    let repeat = scratch("repeat.json", &checkable_vcrs::php::encode(&document, false));
    let out = check(&["register", "manifest", repeat.to_str().unwrap()]);
    assert_eq!(code(&out), 1);
    assert_eq!(
        stderr(&out),
        "The export is not consistent, so it has no one snapshot: check it first.\n"
    );

    let out = check(&["register", &template("register.json"), &records]);
    assert!(stdout(&out).contains(
        "Denominator: 21\u{a0}000 to 26\u{a0}000 (RDW open data, registrations of the models concerned, times the take rate of package X in the defendant's annual report, 2026-09-01)\n"
    ));
    assert!(stdout(&out).contains("  A or better             1   0.0038% to 0.0048%\n"));

    let proof = check(&[
        "register",
        "proof",
        &template("register.json"),
        &records,
        "--record=r-0003",
    ]);
    let manifest = check(&["register", "manifest", &template("register.json"), &records, "--json"]);
    let proof_path = scratch("proof.json", &stdout(&proof));
    let manifest_path = scratch("manifest.json", &stdout(&manifest));
    let anchor = checkable_seal::parse(&std::fs::read(template("register.json")).unwrap()).unwrap();
    let root = anchor.at(&["anchor", "root"]).and_then(|v| v.as_str()).unwrap();
    let held = check(&[
        "register",
        "verify",
        proof_path.to_str().unwrap(),
        &format!("--root={root}"),
    ]);
    let line = stdout(&held);
    assert_eq!(code(&held), 0);
    assert!(line.starts_with("✓ 'r-0003 sha256:") && line.ends_with(&format!(" is in the snapshot under {root}.\n")));
    let committed = check(&[
        "register",
        "verify",
        proof_path.to_str().unwrap(),
        &format!("--manifest={}", manifest_path.display()),
    ]);
    let manifest_fingerprint = anchor.at(&["anchor", "manifest"]).and_then(|v| v.as_str()).unwrap();
    assert_eq!(code(&committed), 0);
    assert!(stdout(&committed).contains(&format!(
        "  The manifest {manifest_fingerprint} commits to that root: check its anchor's timestamp against this fingerprint.\n"
    )));
    let text = check(&["register", "manifest", &template("register.json"), &records]);
    let text_path = scratch("manifest.txt", &stdout(&text));
    let not_json = check(&[
        "register",
        "verify",
        proof_path.to_str().unwrap(),
        &format!("--manifest={}", text_path.display()),
    ]);
    assert_eq!(
        (code(&not_json), stderr(&not_json)),
        (
            1,
            "The input is not valid:\n  /: the file is not JSON: Syntax error.\n".into()
        )
    );
    let infinite = stdout(&manifest).replacen('{', "{\"z\":1e400,", 1);
    let infinite_path = scratch("manifest-inf.json", &infinite);
    let not_finite = check(&[
        "register",
        "verify",
        proof_path.to_str().unwrap(),
        &format!("--manifest={}", infinite_path.display()),
    ]);
    assert_eq!(
        (code(&not_finite), stderr(&not_finite)),
        (1, "RFC 8785 has no form for NaN or an infinity.\n".into())
    );
    let zero = format!("--root=sha256:{}", "0".repeat(64));
    let refused = check(&["register", "verify", proof_path.to_str().unwrap(), &zero]);
    assert_eq!(code(&refused), 1);
    assert!(stdout(&refused).starts_with('✗'));

    let missing = std::env::temp_dir().join("checkable-no-such-register.json");
    assert_eq!(code(&check(&["register", missing.to_str().unwrap()])), 2);
    let no_csv = "--records=/nonexistent/checkable-no-such.csv";
    assert_eq!(code(&check(&["register", &template("register.json"), no_csv])), 2);
    let r9999 = check(&["register", "proof", &template("export.json"), "--record=r-9999"]);
    assert_eq!(
        (code(&r9999), stderr(&r9999)),
        (1, "The register holds no record r-9999.\n".into())
    );
    for level in ["--level=gold", "--level"] {
        assert_eq!(
            code(&check(&["register", "statement", &template("export.json"), level])),
            2
        );
    }
}

#[test]
fn the_standard_folder_passes_every_check_that_needs_no_publisher_bytes() {
    let out = check(&[
        "law",
        "--json",
        "--cache",
        "/nonexistent",
        sibling("vlrs").to_str().unwrap(),
    ]);
    let report = checkable_seal::parse(&out.stdout).unwrap();
    let lines = report.get("lines").and_then(|l| l.as_array()).unwrap();
    let text = |line: &checkable_seal::Value, name: &str| line.get(name).and_then(|v| v.as_str()).unwrap().to_string();
    let mut failed_without_bytes = 0;
    for line in lines.iter().filter(|l| text(l, "status") == "fail") {
        let label = text(line, "label");
        let problems = checkable_seal::write(line.get("problems").unwrap());
        assert!(
            problems.contains("pass --fetch") && !label.starts_with("refused") && !label.starts_with("accepted"),
            "{label}: {problems}"
        );
        failed_without_bytes += 1;
    }
    let held = lines.iter().filter(|l| text(l, "status") == "ok").count();
    assert!(held > 40, "only {held} lines held");
    assert!(
        failed_without_bytes > 0,
        "the cache at /nonexistent should hold no bytes"
    );
}
