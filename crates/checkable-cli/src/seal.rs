use crate::output::{Outcome, Usage};
use checkable_seal::{Fingerprint, Over, Statement, Value, canonical, parse};
use checkable_vlrs::Report;

fn read(path: &str) -> Result<Vec<u8>, Usage> {
    std::fs::read(path).map_err(|e| Usage(format!("{path}: {e}")))
}

pub fn run(words: &[&str]) -> Result<Outcome, Usage> {
    match words {
        ["fingerprint", path] => {
            let fingerprint = Fingerprint::of(&read(path)?).to_string();
            Ok(Outcome::value(
                "fingerprint",
                Value::str(&fingerprint),
                format!("{fingerprint}\n"),
            ))
        }
        ["canonical", path] => Ok(canonical_form(path, &read(path)?)),
        ["fingerprint" | "canonical", ..] => Err(Usage(format!("check seal {} takes one file", words[0]))),
        [statement, files @ ..] => Ok(check(statement, &read(statement)?, files)?),
        [] => Err(Usage(
            "check seal takes a statement, or 'fingerprint' or 'canonical' and a file".into(),
        )),
    }
}

fn canonical_form(path: &str, bytes: &[u8]) -> Outcome {
    match parse(bytes).and_then(|value| canonical(&value)) {
        Ok(text) => Outcome::value("canonical", Value::String(text.clone()), text),
        Err(refused) => {
            let mut report = Report::default();
            report.report(
                format!("{path} has a canonical form (RFC 8785 over I-JSON)"),
                vec![refused.to_string()],
            );
            Outcome::checked("JSON".into(), report, None)
        }
    }
}

/// Checks a statement by Seal's rules, then each file given against the references that point at it. The proof is
/// not checked: it needs a Bitcoin block (Seal 1.0, section 5).
fn check(path: &str, bytes: &[u8], files: &[&str]) -> Result<Outcome, Usage> {
    let mut report = Report::default();
    let value = match parse(bytes) {
        Ok(value) => value,
        Err(refused) => {
            report.report(format!("{path} is JSON (I-JSON)"), vec![refused.to_string()]);
            return Ok(Outcome::checked(
                "a file that is not JSON, so not a Seal statement".into(),
                report,
                None,
            ));
        }
    };
    let kind = if value.has("form") {
        "a Seal statement"
    } else {
        "a JSON file, not a Seal statement"
    };
    let problems = Statement::problems(&value);
    report.report(
        format!("{path} keeps the statement rules (Seal 1.0, section 3)"),
        problems.iter().map(ToString::to_string).collect(),
    );
    if !problems.is_empty() {
        return Ok(Outcome::checked(kind.into(), report, None));
    }
    let statement = match Statement::of(value) {
        Ok(statement) => statement,
        Err(refused) => {
            report.report(format!("{path} has a fingerprint"), vec![refused.to_string()]);
            return Ok(Outcome::checked(kind.into(), report, None));
        }
    };
    report.note(format!(
        "form {}, fingerprint {}",
        statement.form(),
        statement.fingerprint()
    ));

    let given: Vec<(&str, Fingerprint, Option<Fingerprint>)> = files
        .iter()
        .map(|file| {
            let bytes = read(file)?;
            let data = parse(&bytes)
                .ok()
                .and_then(|v| canonical(&v).ok())
                .map(|text| Fingerprint::of(text.as_bytes()));
            Ok((*file, Fingerprint::of(&bytes), data))
        })
        .collect::<Result<_, Usage>>()?;
    let mut used = vec![false; given.len()];
    for (at, reference) in statement.references() {
        let label = format!("{at} over {}, {}", reference.over(), reference.fingerprint());
        let mut found = false;
        for (i, (file, bytes, data)) in given.iter().enumerate() {
            let held = match reference.over() {
                Over::Bytes => *bytes == reference.fingerprint(),
                Over::Rfc8785 => *data == Some(reference.fingerprint()),
                Over::Form(_) => false,
            };
            if held {
                used[i] = true;
                found = true;
                report.report(format!("{label}: {file}"), vec![]);
            }
        }
        if !found {
            report.note(format!("not checked {label}: no file given that it is taken over"));
        }
    }
    for ((file, bytes, _), used) in given.iter().zip(used) {
        if !used {
            report.report(
                format!("{file} is pointed at by the statement"),
                vec![format!("no reference holds {bytes}")],
            );
        }
    }
    report.note("the proof (OpenTimestamps) is not checked by this tool");
    Ok(Outcome::checked(kind.into(), report, None))
}
