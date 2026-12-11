//! A facts export (core 11.1), read from one JSON document, or from a JSON document for the register and a CSV file
//! for its records, in the columns of `templates/records.csv`.

use crate::{STANDARD_VERSION, php};
use checkable_schema::Schemas;
use checkable_seal::{Value, Why, parse};

/// Why the input is not a valid register: each error as `pointer: message`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invalid(pub Vec<String>);

impl Invalid {
    fn one(error: String) -> Self {
        Invalid(vec![error])
    }
}

impl std::fmt::Display for Invalid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0.join("\n"))
    }
}

impl std::error::Error for Invalid {}

const COLUMNS: [&str; 18] = [
    "id",
    "party",
    "status",
    "joined_on",
    "flow",
    "terms",
    "name",
    "birth_date",
    "registration_number",
    "contact_confirmed",
    "verified_scheme",
    "verified_assurance",
    "verified_on",
    "basis",
    "in_class",
    "evidence",
    "checked_against",
    "duplicate_of",
];

/// JSON as RFC 8785 reads it, I-JSON (RFC 7493): a member name that appears twice in one object is refused.
///
/// # Errors
///
/// Text that is not JSON, with the reason PHP's `json_decode` gives, or a member name twice in one object.
pub fn decode(text: &[u8]) -> Result<Value, Invalid> {
    if let Some(reason) = php::json_error(text) {
        return Err(Invalid::one(format!("/: the file is not JSON: {reason}.")));
    }
    parse(text).map_err(|refused| {
        Invalid::one(match refused.why {
            Why::DuplicateName => format!(
                "{}: the member appears more than once in its object.",
                refused.pointer.unwrap_or_default()
            ),
            _ => format!("/: the file is not JSON: {}", refused.message),
        })
    })
}

/// The export, from its JSON document and, where given, the CSV file of its records, checked against
/// `export.schema.json`.
///
/// # Errors
///
/// Every reason the input is not a valid export: JSON that isn't, an export of another version of VCRS, a CSV file
/// that can't be read, or the schema's errors.
pub fn read(json: &[u8], csv: Option<&[u8]>, schemas: &Schemas) -> Result<Value, Invalid> {
    let mut document = decode(json)?;
    if document.as_object().is_none() {
        return Err(Invalid::one("/: the file holds no JSON object.".into()));
    }
    if let Some(named) = document.get("vcrs").filter(|v| **v != Value::Null)
        && *named != Value::str(STANDARD_VERSION)
    {
        return Err(Invalid::one(format!(
            "/vcrs: this validator implements VCRS {STANDARD_VERSION}, and the export names {}.",
            php::encode(named, false)
        )));
    }
    if let Some(csv) = csv {
        document.set("records", Value::Array(records(csv)?));
    }
    let errors = schemas
        .errors_as_opis("export.schema.json", &document)
        .map_err(|e| Invalid::one(format!("/: {e}")))?;
    if errors.is_empty() {
        Ok(document)
    } else {
        Err(Invalid(errors))
    }
}

/// Records from a spreadsheet, one row each. A column named `facet.<name>` holds that facet's value; evidence is
/// `type:fingerprint` pairs separated by `|`, and parts are separated by `|` too. An optional column left empty leaves
/// its member out of the record.
///
/// # Errors
///
/// A header or row that is not UTF-8, a column the template requires that the header lacks, a row with more fields
/// than the header, or a yes-or-no cell that holds neither.
pub fn records(csv: &[u8]) -> Result<Vec<Value>, Invalid> {
    let mut rows = rows(csv).into_iter();
    let cells = rows.next().flatten().unwrap_or_default();
    let mut header: Vec<String> = Vec::new();
    for (i, cell) in cells.iter().enumerate() {
        let mut cell = trim(cell);
        if i == 0 {
            cell = cell.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(cell);
        }
        let Ok(name) = String::from_utf8(cell.to_vec()) else {
            return Err(Invalid::one(
                "/records: the header is not UTF-8. Save the CSV as CSV UTF-8.".into(),
            ));
        };
        header.push(name);
    }
    let missing: Vec<&str> = COLUMNS
        .iter()
        .copied()
        .filter(|c| !header.iter().any(|h| h == c))
        .collect();
    if !missing.is_empty() {
        return Err(Invalid::one(format!(
            "/records: the CSV has no column {}. Columns are separated by commas.",
            missing.join(", ")
        )));
    }
    let mut records = Vec::new();
    for row in rows {
        let Some(row) = row else { continue };
        let pointer = format!("/records/{}", records.len());
        if row.len() > header.len() {
            return Err(Invalid::one(format!(
                "{pointer}: the row has more fields than the header."
            )));
        }
        let mut cells: Vec<(String, String)> = Vec::new();
        for (i, name) in header.iter().enumerate() {
            let cell = row.get(i).map_or(&b""[..], |c| trim(c));
            let Ok(cell) = String::from_utf8(cell.to_vec()) else {
                return Err(Invalid::one(format!(
                    "{pointer}: the row is not UTF-8. Save the CSV as CSV UTF-8."
                )));
            };
            match cells.iter_mut().find(|(n, _)| n == name) {
                Some((_, value)) => *value = cell,
                None => cells.push((name.clone(), cell)),
            }
        }
        records.push(record(&cells).map_err(|why| Invalid::one(format!("{pointer}: {why}")))?);
    }
    Ok(records)
}

fn record(row: &[(String, String)]) -> Result<Value, String> {
    let cell = |name: &str| row.iter().find(|(n, _)| n == name).map_or("", |(_, v)| v.as_str());
    let text = |name: &str| Value::str(cell(name));
    let bool = |name: &str| yes_or_no(name, cell(name));
    let object =
        |members: Vec<(&str, Value)>| Value::Object(members.into_iter().map(|(n, v)| (n.to_string(), v)).collect());
    let filled = |name: &str| !cell(name).is_empty();

    let verified = if filled("verified_scheme") {
        object(vec![
            ("scheme", text("verified_scheme")),
            ("assurance", text("verified_assurance")),
            ("on", text("verified_on")),
        ])
    } else {
        Value::Null
    };
    let mut identity = vec![
        ("name", bool("name")?),
        ("contact_confirmed", bool("contact_confirmed")?),
        ("verified", verified),
    ];
    if cell("party") == "legal" {
        identity.push(("registration_number", bool("registration_number")?));
    } else {
        identity.push(("birth_date", bool("birth_date")?));
    }
    if filled("register_check_on") {
        identity.push((
            "register_check",
            object(vec![
                ("register", text("register_check_register")),
                ("on", text("register_check_on")),
            ]),
        ));
    }
    if filled("authority_on") {
        identity.push((
            "authority",
            object(vec![
                ("role", text("authority_role")),
                ("basis", text("authority_basis")),
                ("checked_against", text("authority_checked_against")),
                ("on", text("authority_on")),
            ]),
        ));
    }

    let mut record = vec![("id", text("id")), ("party", text("party")), ("status", text("status"))];
    for optional in ["status_on", "status_reason"] {
        if filled(optional) {
            record.push((optional, text(optional)));
        }
    }
    record.push(("joined_on", text("joined_on")));
    record.push(("flow", text("flow")));
    if filled("confirmed_on") {
        record.push((
            "confirmed",
            object(vec![("flow", text("confirmed_flow")), ("on", text("confirmed_on"))]),
        ));
    }
    record.push(("terms", text("terms")));
    record.push(("identity", object(identity)));
    let in_class = if filled("in_class") {
        bool("in_class")?
    } else {
        Value::Null
    };
    let or_null = |name: &str| if filled(name) { text(name) } else { Value::Null };
    record.push((
        "membership",
        object(vec![
            ("basis", text("basis")),
            ("in_class", in_class),
            ("evidence", evidence(cell("evidence"))),
            ("checked_against", or_null("checked_against")),
        ]),
    ));
    record.push(("duplicate_of", or_null("duplicate_of")));
    if filled("residence_country") {
        let mut residence = vec![("country", text("residence_country")), ("on", text("residence_on"))];
        if filled("residence_source") {
            residence.push(("source", text("residence_source")));
        }
        record.push(("residence", object(residence)));
    }
    if filled("opt_in_on") {
        record.push((
            "opt_in",
            object(vec![
                ("on", text("opt_in_on")),
                ("channel", text("opt_in_channel")),
                ("action", text("opt_in_action")),
            ]),
        ));
    }
    if filled("parts") {
        record.push((
            "parts",
            Value::Array(cell("parts").split('|').map(Value::str).collect()),
        ));
    }
    if filled("parallel_declared") {
        record.push(("parallel_declared", bool("parallel_declared")?));
    }
    let facets: Vec<(String, Value)> = row
        .iter()
        .filter_map(|(name, value)| {
            let facet = name.strip_prefix("facet.")?;
            (!value.is_empty()).then(|| (facet.to_string(), Value::str(value)))
        })
        .collect();
    let mut record: Vec<(String, Value)> = record.into_iter().map(|(n, v)| (n.to_string(), v)).collect();
    if filled("dedupe_key") {
        record.push(("dedupe_key".into(), text("dedupe_key")));
    }
    if !facets.is_empty() {
        record.push(("facets".into(), Value::Object(facets)));
    }
    for optional in ["subgroup", "grade", "fingerprint"] {
        if filled(optional) {
            record.push((optional.into(), text(optional)));
        }
    }
    Ok(Value::Object(record))
}

/// Spreadsheets in Dutch and Portuguese write a boolean cell as WAAR or VERDADEIRO.
fn yes_or_no(column: &str, cell: &str) -> Result<Value, String> {
    match cell.to_lowercase().as_str() {
        "1" | "true" | "yes" | "y" | "ja" | "j" | "sim" | "waar" | "verdadeiro" => Ok(Value::Bool(true)),
        "" | "0" | "false" | "no" | "n" | "nee" | "não" | "onwaar" | "falso" => Ok(Value::Bool(false)),
        _ => Err(format!("{column} holds '{cell}', which is neither yes nor no.")),
    }
}

fn evidence(cell: &str) -> Value {
    if cell.is_empty() {
        return Value::Array(Vec::new());
    }
    Value::Array(
        cell.split('|')
            .map(|pair| {
                let (kind, fingerprint) = pair.split_once(':').unwrap_or((pair, ""));
                Value::Object(vec![
                    ("type".into(), Value::str(kind)),
                    ("fingerprint".into(), Value::str(fingerprint)),
                ])
            })
            .collect(),
    )
}

/// PHP's `trim`: spaces, tabs, line feeds, carriage returns, NUL and vertical tabs at both ends.
fn trim(cell: &[u8]) -> &[u8] {
    let blank = |b: &u8| matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0 | 0x0b);
    let start = cell.iter().position(|b| !blank(b)).unwrap_or(cell.len());
    let end = cell.iter().rposition(|b| !blank(b)).map_or(start, |i| i + 1);
    &cell[start..end]
}

/// The rows PHP's `fgetcsv` reads with a comma, a double quote and no escape character: `None` for a blank line. A
/// quoted field may span lines; an unquoted one ends at the comma or the line's end.
fn rows(csv: &[u8]) -> Vec<Option<Vec<Vec<u8>>>> {
    let mut rows = Vec::new();
    let mut at = 0;
    while at < csv.len() {
        let (row, next) = row(csv, at);
        rows.push(row);
        at = next;
    }
    rows
}

/// The line from `at`, split at `\n` alone: its content without one closing `\r\n`, `\n` or `\r`, that closing, and
/// where the next line starts.
fn line(csv: &[u8], at: usize) -> (&[u8], &[u8], usize) {
    let next = csv[at..]
        .iter()
        .position(|&b| b == b'\n')
        .map_or(csv.len(), |i| at + i + 1);
    let whole = &csv[at..next];
    let cut = if whole.ends_with(b"\r\n") {
        2
    } else {
        usize::from(whole.ends_with(b"\n") || whole.ends_with(b"\r"))
    };
    (&whole[..whole.len() - cut], &whole[whole.len() - cut..], next)
}

/// The record from `at` and where the next starts. Spaces before a quote are skipped; inside quotes `""` is one `"`
/// and a line ending belongs to the field; what follows the closing quote up to the comma is kept as it stands.
fn row(csv: &[u8], at: usize) -> (Option<Vec<Vec<u8>>>, usize) {
    let (mut line, mut ending, mut next) = line(csv, at);
    if line.is_empty() {
        return (None, next);
    }
    let space = |b: &u8| matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c);
    let comma = |line: &[u8], from: usize| {
        line[from..]
            .iter()
            .position(|b| *b == b',')
            .map_or(line.len(), |p| from + p)
    };
    let mut fields = Vec::new();
    let mut from = 0;
    loop {
        let lead = line[from..]
            .iter()
            .position(|b| !space(b))
            .map_or(line.len(), |p| from + p);
        let mut field = Vec::new();
        let end = if line.get(lead) == Some(&b'"') {
            let mut i = lead + 1;
            loop {
                match line.get(i) {
                    None => {
                        field.extend_from_slice(ending);
                        if next >= csv.len() {
                            break;
                        }
                        (line, ending, next) = self::line(csv, next);
                        i = 0;
                    }
                    Some(b'"') if line.get(i + 1) == Some(&b'"') => {
                        field.push(b'"');
                        i += 2;
                    }
                    Some(b'"') => {
                        i += 1;
                        break;
                    }
                    Some(&b) => {
                        field.push(b);
                        i += 1;
                    }
                }
            }
            let i = i.min(line.len());
            let end = comma(line, i);
            field.extend_from_slice(&line[i..end]);
            end
        } else {
            let end = comma(line, from);
            field.extend_from_slice(&line[from..end]);
            end
        };
        fields.push(field);
        if end >= line.len() {
            return (Some(fields), next);
        }
        from = end + 1;
    }
}
