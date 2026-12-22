//! `check finding` and `check mcp` against `intake/server.py`, a stand-in for the private intake.
#![cfg(feature = "fetch")]

use checkable_seal::{Value, parse, write};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

const EXAMPLE: &str = include_str!("intake/finding-submission.example.json");
const PRINT: &str = "sha256:161bd162c6c80f6438e3b6ef0cfb27493c6fe734e05dfe1738f106587479ffd6";
const ID: &str = "7b0c1c52-6a0e-4d53-9f0e-2f6f4a1f9c11";
const OTHER_ID: &str = "11111111-2222-4333-8444-555555555555";

struct Intake {
    process: Child,
    url: String,
}

impl Intake {
    fn start(args: &[&str]) -> Self {
        let mut process = Command::new("python3")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/intake/server.py"))
            .args(args)
            .stdout(Stdio::piped())
            .spawn()
            .expect("python3 runs");
        let mut url = String::new();
        BufReader::new(process.stdout.take().unwrap())
            .read_line(&mut url)
            .unwrap();
        Intake {
            process,
            url: url.trim().to_string(),
        }
    }

    fn held(&self) -> usize {
        let mut stream = std::net::TcpStream::connect(self.url.trim_start_matches("http://")).unwrap();
        stream.write_all(b"GET /state HTTP/1.0\r\n\r\n").unwrap();
        let mut text = String::new();
        stream.read_to_string(&mut text).unwrap();
        let body = parse(text.split("\r\n\r\n").nth(1).unwrap().as_bytes()).unwrap();
        write(body.get("held").unwrap()).parse().unwrap()
    }

    fn check(&self, token: &str, args: &[&str]) -> Output {
        command(&self.url, token).args(args).output().unwrap()
    }

    /// The result of one tool call: whether it is an error, and its structured content.
    fn call(&self, token: &str, tool: &str, arguments: &str) -> (bool, Value) {
        let mut child = command(&self.url, token)
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let line = format!(
            r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"{tool}","arguments":{arguments}}}}}"#
        );
        child
            .stdin
            .take()
            .unwrap()
            .write_all(format!("{}\n", line.replace('\n', " ")).as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        let reply = parse(&out.stdout).unwrap();
        let result = reply.get("result").unwrap_or_else(|| panic!("{}", write(&reply)));
        (
            result.get("isError") == Some(&Value::Bool(true)),
            result.get("structuredContent").unwrap().clone(),
        )
    }
}

impl Drop for Intake {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

fn command(url: &str, token: &str) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_check"));
    command
        .env("CHECK_API_URL", url)
        .env("CHECK_TOKEN", token)
        .env("NO_PROXY", "127.0.0.1");
    command
}

fn file(name: &str, text: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("checkable-finding-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

fn json(out: &Output) -> Value {
    parse(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
}

fn text<'a>(value: &'a Value, name: &str) -> &'a str {
    value.get(name).and_then(Value::as_str).unwrap_or_default()
}

/// What `check finding validate` says of the example with one piece of its text replaced.
fn verdict(name: &str, from: &str, to: &str) -> (Option<i32>, Value) {
    assert!(EXAMPLE.contains(from), "{from}");
    let path = file(name, &EXAMPLE.replacen(from, to, 1));
    let out = command("", "")
        .args(["finding", "validate", "--json", path.to_str().unwrap()])
        .output()
        .unwrap();
    (out.status.code(), json(&out))
}

fn fingerprint(path: &Path) -> String {
    let out = command("", "")
        .args(["finding", "validate", "--json", path.to_str().unwrap()])
        .output()
        .unwrap();
    text(&json(&out), "fingerprint").to_string()
}

#[test]
fn the_example_is_valid_offline_with_the_contracts_fingerprint() {
    let (code, answer) = verdict("valid.json", "examplia", "examplia");
    assert_eq!(code, Some(0));
    assert_eq!(text(&answer, "outcome"), "valid");
    assert_eq!(text(&answer, "fingerprint"), PRINT);
}

#[test]
fn a_submission_the_contract_does_not_allow_is_refused_offline() {
    let run = r#""type": "workflow_run",
      "repository": "examplia/statutes",
      "run_id": 4200000001,
      "attempt": 1"#;
    let again = |path: &str, repository: &str| {
        format!(
            r#""type": "file", {repository},
      "commit": "0123456789abcdef0123456789abcdef01234567",
      "path": "{path}", "lines": {{"end": 11, "start": 8}}"#
        )
    };
    // The largest numbers the schema takes, so that they name no repository on GitHub.
    let then_renamed = |id: &str| {
        let path = "acts/XX-PRA_2019-01-01.xml";
        let first = again(
            path,
            r#""repository": "examplia/statutes", "repository_id": 9007199254740991"#,
        );
        let later = again(
            path,
            &format!(r#""repository": "examplia/renamed", "repository_id": {id}"#),
        );
        format!("{first}}}, {{{later}")
    };
    let renamed = then_renamed("9007199254740991");
    let elsewhere = then_renamed("9007199254740990");
    let recased = again("acts/XX-PA_2019-01-01.xml", r#""repository": "Examplia/Statutes""#);
    let cases = [
        (
            "a CLF ID",
            r#""test": true"#,
            r#""clf": "CLF-TEST-2026-0001", "test": true"#,
            "invalid_submission",
            "/clf",
        ),
        (
            "a real case",
            r#""fictional": true"#,
            r#""fictional": false"#,
            "invalid_submission",
            "/fictional",
        ),
        (
            "lines backwards",
            r#""end": 11"#,
            r#""end": 7"#,
            "invalid_submission",
            "/evidence/0/lines",
        ),
        (
            "the same file after a rename",
            run,
            &renamed,
            "invalid_submission",
            "/evidence/2",
        ),
        (
            "the same file in other case",
            run,
            &recased,
            "invalid_submission",
            "/evidence/1",
        ),
        (
            "another contract",
            "submission/0.1-draft",
            "submission/0.2-draft",
            "unsupported_contract",
            "",
        ),
        (
            "a name given twice",
            r#""test": true"#,
            r#""test": true, "test": true"#,
            "invalid_json",
            "",
        ),
    ];
    for (name, from, to, error, at) in cases {
        let (code, answer) = verdict("refused.json", from, to);
        assert_eq!((code, text(&answer, "error")), (Some(1), error), "{name}");
        assert!(write(&answer).contains(at), "{name}: {}", write(&answer));
    }
    let (code, answer) = verdict("other-repository.json", run, &elsewhere);
    assert_eq!(code, Some(0), "{}", write(&answer));
    let (code, _) = verdict("one-line.json", r#""end": 11"#, r#""end": 8"#);
    assert_eq!(code, Some(0));
}

#[test]
fn nothing_is_sent_without_the_fingerprint_of_what_was_read() {
    let intake = Intake::start(&[]);
    let path = file("confirm.json", EXAMPLE);
    let path = path.to_str().unwrap();

    let shown = intake.check("ada-token", &["finding", "submit", path]);
    assert_eq!(shown.status.code(), Some(2));
    let page = String::from_utf8(shown.stdout).unwrap();
    assert!(
        page.contains("Article 12 still cites article 4") && page.contains(PRINT),
        "{page}"
    );

    let changed = file("changed.json", &EXAMPLE.replace("still cites", "cites"));
    let confirm = format!("--confirm={PRINT}");
    let out = intake.check(
        "ada-token",
        &["finding", "submit", changed.to_str().unwrap(), &confirm, "--json"],
    );
    assert_eq!(text(&json(&out), "error"), "confirmation_mismatch");

    let (refused, answer) = intake.call("ada-token", "submit_finding", &format!(r#"{{"submission":{EXAMPLE}}}"#));
    assert!(refused);
    assert_eq!(text(&answer, "error"), "confirmation_required");
    assert_eq!(intake.held(), 0);
}

#[test]
fn the_command_and_mcp_get_one_private_receipt_for_one_report() {
    let intake = Intake::start(&[]);
    let path = file("one.json", EXAMPLE);
    let confirm = format!("--confirm={PRINT}");
    let out = intake.check(
        "ada-token",
        &["finding", "submit", path.to_str().unwrap(), &confirm, "--json"],
    );
    let receipt = json(&out);
    assert_eq!(out.status.code(), Some(0), "{}", write(&receipt));
    assert_eq!(text(&receipt, "submission_id"), ID);

    let arguments = format!(r#"{{"submission":{EXAMPLE},"confirmed":"{PRINT}"}}"#);
    assert_eq!(
        intake.call("ada-token", "submit_finding", &arguments),
        (false, receipt.clone())
    );

    let second = EXAMPLE.replace(ID, OTHER_ID);
    let print = fingerprint(&file("second.json", &second));
    assert_ne!(print, PRINT);
    let arguments = format!(r#"{{"submission":{second},"confirmed":"{print}"}}"#);
    assert_eq!(
        intake.call("ada-token", "submit_finding", &arguments),
        (false, receipt.clone())
    );
    assert_eq!(intake.held(), 1);

    let number = text(&receipt, "receipt");
    let read = intake.check("ada-token", &["finding", "receipt", number, "--json"]);
    assert_eq!(json(&read), receipt);
    let arguments = format!(r#"{{"receipt":"{number}"}}"#);
    assert_eq!(
        intake.call("ada-token", "get_finding_receipt", &arguments),
        (false, receipt.clone())
    );

    let theirs = intake.check("ben-token", &["finding", "receipt", number, "--json"]);
    let none = intake.check(
        "ben-token",
        &["finding", "receipt", "01test99999999999999999999", "--json"],
    );
    assert_eq!(theirs.status.code(), Some(1));
    assert_eq!(text(&json(&theirs), "error"), "not_found");
    assert_eq!(theirs.stdout, none.stdout);
}

#[test]
fn a_refusal_by_the_intake_reaches_the_command_and_mcp_with_its_code() {
    let open = Intake::start(&[]);
    let closed = Intake::start(&["--closed"]);
    let path = file("refusals.json", EXAMPLE);
    let confirm = format!("--confirm={PRINT}");
    open.check("ada-token", &["finding", "submit", path.to_str().unwrap(), &confirm]);

    let conflicting = EXAMPLE.replace("still cites", "cites");
    let unreleased = EXAMPLE
        .replace(ID, OTHER_ID)
        .replace(r#""release": "0.2.0""#, r#""release": "9.0.0""#);
    let cases = [
        (&open, "nobody", EXAMPLE, "unauthenticated"),
        (&open, "ada-read-token", EXAMPLE, "missing_scope"),
        (&open, "ada-token", conflicting.as_str(), "submission_conflict"),
        (&open, "ada-token", unreleased.as_str(), "unknown_release"),
        (&closed, "ada-token", EXAMPLE, "intake_closed"),
    ];
    for (intake, token, submission, error) in cases {
        let path = file(&format!("{error}.json"), submission);
        let print = fingerprint(&path);
        let confirm = format!("--confirm={print}");
        let out = intake.check(
            token,
            &["finding", "submit", path.to_str().unwrap(), &confirm, "--json"],
        );
        let answer = json(&out);
        assert_eq!((out.status.code(), text(&answer, "error")), (Some(1), error));
        let arguments = format!(r#"{{"submission":{submission},"confirmed":"{print}"}}"#);
        assert_eq!(
            intake.call(token, "submit_finding", &arguments),
            (true, answer),
            "{error}"
        );
    }
    assert_eq!((open.held(), closed.held()), (1, 0));
}

#[test]
fn an_address_that_is_not_the_intake_never_counts_as_received() {
    let intake = Intake::start(&[]);
    let path = file("elsewhere.json", EXAMPLE);
    let confirm = format!("--confirm={PRINT}");
    let args = ["finding", "submit", path.to_str().unwrap(), &confirm, "--json"];
    let send = |url: &str, token: &str| {
        let out = command(url, token).args(args).output().unwrap();
        assert_eq!(out.status.code(), Some(2));
        text(&json(&out), "error").to_string()
    };
    assert_eq!(
        send(&format!("{}/moved", intake.url), "ada-token"),
        "unexpected_response"
    );
    assert_eq!(send(&intake.url, ""), "not_configured");
    assert_eq!(send("http://intake.example", "ada-token"), "not_configured");
    assert_eq!(send("http://127.0.0.1:1", "ada-token"), "unreachable");
    assert_eq!(intake.held(), 0);
}
