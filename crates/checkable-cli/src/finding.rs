use crate::Args;
use crate::mcp::{Tool, object};
use crate::output::{Outcome, Usage};
use checkable_schema::Schemas;
use checkable_seal::{Fingerprint, Value, canonical, parse, write};

const SUBMISSION: &str = "checkablelaw.finding-submission/0.1-draft";
const SCHEMA: &str = "finding-submission.schema.json";
const MAX_BODY: usize = 65_536;
const CONFIRM: &str = "--confirm=";

/// What the intake or this client answered: a valid submission or a receipt, or a refusal with an `error` code.
type Answer = Result<Value, Value>;

pub fn takes(word: &str) -> bool {
    word.starts_with(CONFIRM)
}

struct Submission {
    canonical: String,
    fingerprint: String,
}

pub fn run(words: &[&str], args: &Args) -> Result<Outcome, Usage> {
    let (options, words): (Vec<&str>, Vec<&str>) = words.iter().partition(|w| takes(w));
    let confirmed = match options.as_slice() {
        [] => None,
        [one] if words.first() == Some(&"submit") => one.strip_prefix(CONFIRM),
        _ => return Err(Usage("--confirm is given once, to check finding submit".into())),
    };
    match words.as_slice() {
        ["validate", path] => Ok(printed(&validate(&read(path)?), args.json)),
        ["submit", path] => {
            let bytes = read(path)?;
            match (check_bytes(&bytes), confirmed) {
                (Ok(submission), None) => Ok(preview(path, &submission, args.json)),
                (Ok(submission), Some(confirmed)) => Ok(printed(&submit(&submission, Some(confirmed)), args.json)),
                (Err(refusal), _) => Ok(printed(&Err(refusal), args.json)),
            }
        }
        ["receipt", receipt] => Ok(printed(&get_receipt(receipt), args.json)),
        _ => Err(Usage(
            "check finding takes 'validate <file>', 'submit <file>' or 'receipt <receipt>'".into(),
        )),
    }
}

pub fn tools() -> Vec<Tool<'static>> {
    let submission = r#"{"type":"object","description":"A checkablelaw.finding-submission/0.1-draft object. Required: contract, submission_id (a random UUID, kept for every retry), test true, fictional true, source {name, release}, citation {regulation, edition, article, target {regulation, article}, fingerprint}, report. Optional: origin, evidence, proposed_fix, each a typed GitHub reference and never a URL."}"#;
    vec![
        Tool {
            name: "validate_finding",
            description: "Checks a private finding submission on this machine and returns its fingerprint. It sends nothing. Valid means that the form is right, not that the law has a fault.",
            input_schema: schema(&format!(
                r#"{{"type":"object","required":["submission"],"properties":{{"submission":{submission}}}}}"#
            )),
            sends: false,
            run: Box::new(|arguments| {
                let submission = check(arguments.get("submission").unwrap_or(&Value::Null))?;
                Ok(valid(&submission))
            }),
        },
        Tool {
            name: "submit_finding",
            description: "Sends a finding submission to Checkable Law's private intake and returns a private receipt. First show the person the full submission and the fingerprint validate_finding gave, and call this only after they say yes to sending it. It assigns no CLF ID and publishes nothing.",
            input_schema: schema(&format!(
                r#"{{"type":"object","required":["submission","confirmed"],"properties":{{"submission":{submission},"confirmed":{{"type":"string","description":"The fingerprint of exactly this submission, given only after the person agreed to send it."}}}}}}"#
            )),
            sends: true,
            run: Box::new(|arguments| {
                let submission = check(arguments.get("submission").unwrap_or(&Value::Null))?;
                submit(&submission, arguments.get("confirmed").and_then(Value::as_str))
            }),
        },
        Tool {
            name: "get_finding_receipt",
            description: "Reads back one of the account's own private receipts. A receipt of someone else answers not_found, like one that does not exist.",
            input_schema: schema(
                r#"{"type":"object","required":["receipt"],"properties":{"receipt":{"type":"string"}}}"#,
            ),
            sends: false,
            run: Box::new(|arguments| {
                get_receipt(arguments.get("receipt").and_then(Value::as_str).unwrap_or_default())
            }),
        },
    ]
}

fn schema(text: &str) -> Value {
    parse(text.as_bytes()).expect("a tool's schema is JSON")
}

fn read(path: &str) -> Result<Vec<u8>, Usage> {
    std::fs::read(path).map_err(|e| Usage(format!("{path}: {e}")))
}

fn refusal(error: &str, message: &str) -> Value {
    object(vec![
        ("outcome", Value::str("refused")),
        ("error", Value::str(error)),
        ("message", Value::str(message)),
    ])
}

fn invalid(problems: &[String]) -> Value {
    let mut refused = refusal("invalid_submission", "The submission doesn't follow its schema.");
    refused.set(
        "problems",
        Value::Array(problems.iter().map(|p| Value::str(p)).collect()),
    );
    refused
}

fn validate(bytes: &[u8]) -> Answer {
    check_bytes(bytes).map(|submission| valid(&submission))
}

fn valid(submission: &Submission) -> Value {
    object(vec![
        ("contract", Value::str(SUBMISSION)),
        ("outcome", Value::str("valid")),
        ("fingerprint", Value::str(&submission.fingerprint)),
    ])
}

fn check_bytes(bytes: &[u8]) -> Result<Submission, Value> {
    let value = parse(bytes).map_err(|refused| refusal("invalid_json", &refused.to_string()))?;
    check(&value)
}

fn check(value: &Value) -> Result<Submission, Value> {
    if value
        .get("contract")
        .and_then(Value::as_str)
        .is_some_and(|c| c != SUBMISSION)
    {
        return Err(refusal(
            "unsupported_contract",
            &format!("This version of check takes {SUBMISSION} alone."),
        ));
    }
    let schemas = Schemas::load(&[(SCHEMA, include_bytes!("../schema/finding-submission.schema.json"))])
        .expect("the bundled schema loads");
    let mut problems = schemas.validate(SCHEMA, value).expect("the bundled schema is loaded");
    if problems.is_empty() {
        problems = beyond_the_schema(value);
    }
    if !problems.is_empty() {
        return Err(invalid(&problems));
    }
    let canonical = canonical(value).map_err(|refused| refusal("invalid_json", &refused.to_string()))?;
    let submission = Submission {
        fingerprint: Fingerprint::of(canonical.as_bytes()).to_string(),
        canonical,
    };
    if body(&submission).len() > MAX_BODY {
        return Err(refusal("too_large", "The request would be over 65,536 bytes."));
    }
    Ok(submission)
}

/// The contract's two rules that JSON Schema cannot state, on a value that already follows the schema.
fn beyond_the_schema(value: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let evidence = value.get("evidence").and_then(Value::as_array).unwrap_or_default();
    let named = ["origin", "proposed_fix"]
        .into_iter()
        .filter_map(|name| Some((format!("/{name}"), value.get(name)?)));
    let listed = evidence.iter().enumerate().map(|(i, r)| (format!("/evidence/{i}"), r));
    for (at, reference) in named.chain(listed) {
        let line = |end: &str| reference.at(&["lines", end]).and_then(Value::as_f64);
        if line("end") < line("start") {
            problems.push(format!("{at}/lines: end is before start"));
        }
    }
    for (i, later) in evidence.iter().enumerate() {
        if let Some(first) = evidence[..i].iter().position(|earlier| same(earlier, later)) {
            problems.push(format!("/evidence/{i}: names the same thing as /evidence/{first}"));
        }
    }
    problems
}

/// Whether two references name one thing. A repository may be renamed, so its number or its name is enough.
fn same(a: &Value, b: &Value) -> bool {
    let id = |r: &Value| r.get("repository_id").and_then(Value::as_f64);
    let name = |r: &Value| r.get("repository").and_then(Value::as_str).map(str::to_ascii_lowercase);
    let rest = |r: &Value| {
        let mut r = r.clone();
        r.remove("repository");
        r.remove("repository_id");
        canonical(&r).ok()
    };
    rest(a) == rest(b) && (name(a) == name(b) || (id(a).is_some() && id(a) == id(b)))
}

fn body(submission: &Submission) -> String {
    format!(
        r#"{{"confirmed":"{}","submission":{}}}"#,
        submission.fingerprint, submission.canonical
    )
}

fn submit(submission: &Submission, confirmed: Option<&str>) -> Answer {
    match confirmed {
        None => Err(refusal(
            "confirmation_required",
            "Nothing was sent. Confirm with the fingerprint of the submission you read.",
        )),
        Some(confirmed) if confirmed != submission.fingerprint => Err(refusal(
            "confirmation_mismatch",
            "Nothing was sent. The fingerprint is not this submission's, so it changed after it was read.",
        )),
        Some(_) => send("submissions", Some(&body(submission))),
    }
}

fn get_receipt(receipt: &str) -> Answer {
    if receipt.len() != 26 || !receipt.bytes().all(|b| b.is_ascii_digit() || b.is_ascii_lowercase()) {
        return Err(refusal(
            "invalid_receipt",
            "A receipt is 26 lowercase letters and digits. Nothing was sent.",
        ));
    }
    send(&format!("submissions/{receipt}"), None)
}

#[cfg(not(feature = "fetch"))]
fn send(_path: &str, _body: Option<&str>) -> Answer {
    Err(refusal(
        "not_configured",
        "This build of check cannot reach the intake.",
    ))
}

/// Posts `body`, or reads `path` where there is none. It never retries: whether to send again is the caller's choice,
/// and the same `submission_id` makes that safe.
#[cfg(feature = "fetch")]
fn send(path: &str, body: Option<&str>) -> Answer {
    let base = std::env::var("CHECK_API_URL").unwrap_or_default();
    let token = std::env::var("CHECK_TOKEN").unwrap_or_default();
    if !carries_a_token(&base) || token.trim().is_empty() {
        return Err(refusal(
            "not_configured",
            "Nothing was sent. Set CHECK_TOKEN to your token and CHECK_API_URL to the intake's https address (http only for localhost, 127.0.0.1 or a .test name).",
        ));
    }
    let url = format!("{}/v1/{path}", base.trim_end_matches('/'));
    let authorization = format!("Bearer {}", token.trim());
    // A redirect could take the report or the token to another host, so it is never followed.
    let agent = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(30)))
        .http_status_as_error(false)
        .max_redirects(0)
        .build()
        .new_agent();
    let sent = match body {
        Some(body) => agent
            .post(&url)
            .header("Authorization", &authorization)
            .header("Accept", "application/json")
            .header("Content-Type", "application/json")
            .send(body),
        None => agent
            .get(&url)
            .header("Authorization", &authorization)
            .header("Accept", "application/json")
            .call(),
    };
    let unreachable = |_| {
        refusal(
            "unreachable",
            "No answer came from the intake. The submission may have arrived. Sending the same file again is safe: it gives the same receipt.",
        )
    };
    let mut response = sent.map_err(unreachable)?;
    let status = response.status().as_u16();
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_BODY as u64)
        .read_to_vec()
        .map_err(unreachable)?;
    understood(status, &bytes)
}

#[cfg(feature = "fetch")]
fn understood(status: u16, bytes: &[u8]) -> Answer {
    const RECEIPT: &str = "checkablelaw.finding-receipt/0.1-draft";
    let answer = parse(bytes).unwrap_or(Value::Null);
    let member = |name: &str| answer.get(name).and_then(Value::as_str);
    if member("contract") == Some(RECEIPT) {
        match (status, member("outcome")) {
            (200 | 201, Some("received")) if member("receipt").is_some() => return Ok(answer),
            (400.., Some("refused")) if member("error").is_some() => return Err(answer),
            _ => {}
        }
    }
    Err(refusal(
        "unexpected_response",
        &format!("The address answered with status {status}, but not as the intake does. Check CHECK_API_URL."),
    ))
}

/// Whether a token may go to this address: over https, or over http to this machine or a reserved `.test` name.
#[cfg(feature = "fetch")]
fn carries_a_token(base: &str) -> bool {
    let Ok(uri) = base.parse::<ureq::http::Uri>() else {
        return false;
    };
    let (Some(host), Some(authority)) = (uri.host(), uri.authority()) else {
        return false;
    };
    if authority.as_str().contains('@') || uri.query().is_some() {
        return false;
    }
    match uri.scheme_str() {
        Some("https") => true,
        Some("http") => {
            host.eq_ignore_ascii_case("localhost")
                || host == "127.0.0.1"
                || host.to_ascii_lowercase().ends_with(".test")
        }
        _ => false,
    }
}

/// What a person reads before they confirm. Exit code 2, so that a script cannot take it for a submission.
fn preview(path: &str, submission: &Submission, json: bool) -> Outcome {
    let mut refused = submit(submission, None).unwrap_or_else(|refused| refused);
    refused.set("fingerprint", Value::str(&submission.fingerprint));
    if json {
        return Outcome::Printed {
            out: format!("{}\n", write(&refused)),
            err: String::new(),
            code: 2,
        };
    }
    let mut out = String::new();
    let value = parse(submission.canonical.as_bytes()).expect("the canonical form is JSON");
    lines(&value, "", &mut out);
    Outcome::Printed {
        out: format!("{out}\nfingerprint {}\n", submission.fingerprint),
        err: format!(
            "Nothing was sent. To send exactly this to the private intake:\n  check finding submit {path} {CONFIRM}{}\n",
            submission.fingerprint
        ),
        code: 2,
    }
}

/// Each member on a line of its own, by its path, with text escaped as JSON so that nothing in it can hide.
fn lines(value: &Value, at: &str, out: &mut String) {
    let under = |name: &str| {
        if at.is_empty() {
            name.to_string()
        } else {
            format!("{at}.{name}")
        }
    };
    match value {
        Value::Object(members) => members.iter().for_each(|(n, v)| lines(v, &under(n), out)),
        Value::Array(items) => items
            .iter()
            .enumerate()
            .for_each(|(i, v)| lines(v, &under(&i.to_string()), out)),
        other => {
            out.push_str(at);
            out.push_str(": ");
            out.push_str(&write(other));
            out.push('\n');
        }
    }
}

fn printed(answer: &Answer, json: bool) -> Outcome {
    let member = |v: &Value, name: &str| {
        v.get(name)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .replace(char::is_control, " ")
    };
    let code = match answer {
        Ok(_) => 0,
        Err(refused) => match member(refused, "error").as_str() {
            "confirmation_required" | "not_configured" | "unreachable" | "unexpected_response" | "invalid_receipt" => 2,
            _ => 1,
        },
    };
    let (out, err) = match answer {
        Ok(value) | Err(value) if json => (format!("{}\n", write(value)), String::new()),
        Ok(value) if value.has("receipt") => (
            format!(
                "received\nreceipt       {}\nsubmission_id {}\nreceived_at   {}\nPrivate. It has no CLF ID and nothing is published.\n",
                member(value, "receipt"),
                member(value, "submission_id"),
                member(value, "received_at")
            ),
            String::new(),
        ),
        Ok(value) => (
            format!(
                "valid\nfingerprint {}\nNothing was sent.\n",
                member(value, "fingerprint")
            ),
            String::new(),
        ),
        Err(refused) => {
            let mut err = format!(
                "refused: {}\n{}\n",
                member(refused, "error"),
                member(refused, "message")
            );
            for name in ["problems", "errors"] {
                for problem in refused.get(name).and_then(Value::as_array).unwrap_or_default() {
                    let text = match problem {
                        Value::String(text) => text.replace(char::is_control, " "),
                        other => format!("{}: {}", member(other, "pointer"), member(other, "rule")),
                    };
                    err.push_str("  ");
                    err.push_str(&text);
                    err.push('\n');
                }
            }
            (String::new(), err)
        }
    };
    Outcome::Printed { out, err, code }
}

#[cfg(all(test, feature = "fetch"))]
mod tests {
    use super::carries_a_token;

    #[test]
    fn a_token_goes_over_https_or_to_a_local_name_only() {
        for good in [
            "https://intake.example",
            "http://127.0.0.1:8080/",
            "http://localhost:8080",
            "http://checkablelaw.test",
        ] {
            assert!(carries_a_token(good), "{good}");
        }
        for bad in [
            "",
            "intake.example",
            "http://intake.example",
            "http://127.0.0.1.example",
            "http://x.test@intake.example",
            "http://intake.example/.test",
            "http://nottest",
            "ftp://localhost",
            "https://intake.example?x=1",
        ] {
            assert!(!carries_a_token(bad), "{bad}");
        }
    }
}
