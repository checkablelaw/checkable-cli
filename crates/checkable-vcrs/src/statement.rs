//! The conformance statement of section 11.2, drafted from a check. The auditor's part is filled in once the auditor
//! has reported; until then it is null and the statement is a draft.

use crate::check::{Level, Report};
use crate::{EMBEDDED_SCHEMAS, STANDARD_VERSION};
use checkable_seal::Value;

fn only(value: Option<&Value>, names: &[&str]) -> Value {
    let members = value.and_then(Value::as_object).unwrap_or_default();
    Value::Object(
        members
            .iter()
            .filter(|(n, _)| names.contains(&n.as_str()))
            .cloned()
            .collect(),
    )
}

/// The statement as vcrs-php's `Statement::draft` gives it, issued on `issued_on`, at `level` or else the level the
/// export meets.
///
/// # Errors
///
/// vcrs-php's message where it refuses: an export that is not consistent, does not verify or meets no level, a level
/// above the one it meets, dates out of order, or a statement its schema refuses.
pub fn draft(report: &Report, level: Option<Level>, auditor: Option<&Value>, issued_on: &str) -> Result<Value, String> {
    if !report.consistent() {
        return Err("The export is not consistent, so it has no statement to make.".into());
    }
    if !report.verified() {
        return Err("The export does not verify, so it has no statement to make.".into());
    }
    let Some(reached) = report.level() else {
        return Err("The register meets no level, so it has no statement to make.".into());
    };
    let level = level.unwrap_or(reached);
    if level > reached {
        return Err(format!(
            "The register meets {}, not {}.",
            reached.as_str(),
            level.as_str()
        ));
    }

    let data = &report.export;
    let reference = data.get("reference_date").and_then(Value::as_str).unwrap_or_default();
    let report_date = auditor.and_then(|a| a.get("report_date")).and_then(Value::as_str);
    if let Some(report_date) = report_date
        && report_date < reference
    {
        return Err(format!(
            "The auditor's report is dated {report_date}, before the reference date {reference} it reports on."
        ));
    }
    if issued_on < reference.max(report_date.unwrap_or_default()) {
        return Err(format!(
            "The statement is issued on {issued_on}, before the reference date or the auditor's report it rests on."
        ));
    }

    let array = report.to_json();
    let field = |name: &str| array.get(name).cloned().unwrap_or(Value::Null);
    let size = ["low", "high", "source", "as_of"];
    let mut statement = vec![
        ("vcrs".into(), Value::str(STANDARD_VERSION)),
        ("annex".into(), Value::str(&report.context.annex.code)),
        ("level".into(), Value::str(level.as_str())),
        ("draft".into(), Value::Bool(auditor.is_none())),
        (
            "representative".into(),
            data.at(&["representative", "name"]).cloned().unwrap_or(Value::Null),
        ),
        ("action".into(), data.get("action").cloned().unwrap_or(Value::Null)),
        ("operator".into(), data.get("operator").cloned().unwrap_or(Value::Null)),
        ("reference_date".into(), Value::str(reference)),
        ("denominator".into(), only(data.get("denominator"), &size)),
    ];
    if let Some(claims) = data.get("claims").filter(|c| **c != Value::Null) {
        statement.push(("claims".into(), claims.clone()));
    }
    let not_established = report
        .reasons()
        .get("C")
        .and_then(|c| c.get("class_not_established"))
        .copied();
    statement.extend([
        ("counts".into(), field("counts")),
        ("coverage".into(), field("coverage")),
        (
            "membership_not_established".into(),
            Value::Number(not_established.unwrap_or(0).into()),
        ),
    ]);
    let coverage = report.group_coverage_json(true);
    for kind in ["subgroups", "parts"] {
        let groups = coverage.get(kind).and_then(Value::as_object).unwrap_or_default();
        if groups.is_empty() {
            continue;
        }
        let groups = groups
            .iter()
            .map(|(group, shares)| {
                let denominator = only(data.at(&["denominator", kind, group]), &size);
                let entry = vec![("denominator".into(), denominator), ("coverage".into(), shares.clone())];
                (group.clone(), Value::Object(entry))
            })
            .collect();
        statement.push((kind.into(), Value::Object(groups)));
    }
    let anchor = data
        .get("anchor")
        .filter(|a| **a != Value::Null)
        .map_or(Value::Null, |a| only(Some(a), &["method", "reference", "on"]));
    statement.push((
        "snapshot".into(),
        Value::Object(vec![
            ("root".into(), Value::str(&report.root)),
            ("manifest".into(), Value::str(&report.manifest_fingerprint)),
            ("records".into(), Value::Number(report.gradings.len().into())),
            ("anchor".into(), anchor),
        ]),
    ));
    let auditor = auditor.map_or(Value::Null, |a| {
        let mut a = a.clone();
        if !a.has("check") {
            a.set("check", Value::str(level.check()));
        }
        a
    });
    statement.push(("auditor".into(), auditor));
    statement.push(("issued_on".into(), Value::str(issued_on)));
    let statement = Value::Object(statement);

    let schemas = checkable_schema::Schemas::load(EMBEDDED_SCHEMAS).map_err(|e| e.to_string())?;
    let errors = schemas
        .errors_as_opis("conformance.schema.json", &statement)
        .map_err(|e| e.to_string())?;
    if !errors.is_empty() {
        return Err(format!(
            "The statement does not match its schema:\n{}",
            errors.join("\n")
        ));
    }
    Ok(statement)
}
