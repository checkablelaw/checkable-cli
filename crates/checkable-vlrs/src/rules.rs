//! The rules of core 10.5 that every row meets, as `checker/check.py` in `checkablelaw/vlrs` tests them, with its
//! messages. Each compares values a row states; a rule whose values a row does not state does not apply to it.

use checkable_seal::Value;
use std::sync::OnceLock;

/// A rule of 10.5 a row breaks, by number, and what breaks it.
pub type Broken = (u8, String);

const S_CASES: &[(&str, &str)] = &[
    ("ended_after_source", "after"),
    ("ended_on_source_date", "equal to"),
    ("ended_before_source", "before"),
];

const DATE_COLUMNS: &[&str] = &[
    "as_of",
    "as_known_on",
    "source_in_force_from",
    "words_in_source_from",
    "source_coverage_from",
    "source_regulation_dated",
    "target_regulation_dated",
    "target_ended_on",
    "target_text_in_force_from",
    "held_from",
    "held_until",
    "coverage_from",
];

const FIRST_DAY: &str = "1200-01-01";

fn s_case(case: Option<&Value>) -> Option<(&str, &'static str)> {
    let case = case?.as_str()?;
    S_CASES.iter().find(|(c, _)| *c == case).map(|&(c, how)| (c, how))
}

/// A value as Python's `str` writes it into a message: a string as it is, a missing value or null as `None`.
fn py(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "None".into(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Bool(b)) => if *b { "True" } else { "False" }.into(),
        Some(Value::Number(n)) => n.to_string(),
        Some(other) => checkable_seal::write(other),
    }
}

/// Whether Python reads the value as true: not missing, null, false, zero, or an empty string, list or object.
fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_str().parse::<f64>().is_ok_and(|n| n != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Object(members)) => !members.is_empty(),
    }
}

/// A member as Python's `dict.get` gives it: an explicit null reads as missing.
fn given(v: Option<&Value>) -> Option<&Value> {
    v.filter(|v| !matches!(v, Value::Null))
}

fn py_day(d: Option<&str>) -> &str {
    d.unwrap_or("None")
}

/// The work an ELI address names: the segments after `/eli/`, up to the first segment after the third that is eight
/// digits or two lowercase letters (rule 1).
fn eli_work(url: Option<&Value>) -> Option<String> {
    static ELI: OnceLock<(regex::Regex, regex::Regex)> = OnceLock::new();
    let (eli, end) = ELI.get_or_init(|| {
        (
            regex::Regex::new(r"/eli/([^#?]*)").expect("the pattern compiles"),
            regex::Regex::new(r"^(?:\d{8}|[a-z]{2})$").expect("the pattern compiles"),
        )
    });
    let path = eli.captures(url?.as_str()?)?.get(1)?.as_str();
    let mut out: Vec<&str> = Vec::new();
    for segment in path.split('/') {
        if segment.is_empty() || (out.len() >= 3 && end.is_match(segment)) {
            break;
        }
        out.push(segment);
    }
    Some(out.join("/"))
}

/// The caveats a row carries, where its `caveats` is a list: only those that are objects.
fn caveats(r: &Value) -> Vec<&Value> {
    r.get("caveats")
        .and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
        .filter(|c| matches!(c, Value::Object(_)))
        .collect()
}

fn kind_is(c: &Value, kind: &str) -> bool {
    c.get("kind").and_then(Value::as_str) == Some(kind)
}

/// The rules of 10.5 one row breaks, in fault-row columns, in the order `checker/check.py` gives them. Rules 6 and 9
/// span rows: [`id_rules`] and [`end_rules`].
#[must_use]
pub fn rules(r: &Value) -> Vec<Broken> {
    let day = |k: &str| r.get(k).and_then(Value::as_str).filter(|d| !d.is_empty());
    let (s, w, e, d) = (
        day("source_in_force_from"),
        day("words_in_source_from"),
        day("target_ended_on"),
        day("as_of"),
    );
    let (hf, hu) = (day("held_from"), day("held_until"));
    let (case, wcase) = (r.get("resolution_case"), r.get("resolution_case_at_words"));
    let case_str = case.and_then(Value::as_str);
    let caveats = caveats(r);
    let carries = |kind: &str| caveats.iter().any(|c| kind_is(c, kind));
    let resolution = r.get("resolution").and_then(Value::as_str);
    let mut out = Vec::new();

    if let (Some(a), Some(b)) = (eli_work(r.get("official_url")), eli_work(r.get("source_rendition")))
        && !a.is_empty()
        && !b.is_empty()
        && a != b
    {
        out.push((
            1,
            format!("source_rendition names the work {b}, official_url names {a}"),
        ));
    }
    for (c, start, name) in [(case, s, "source_in_force_from"), (wcase, w, "words_in_source_from")] {
        if let (Some((c, how)), Some(start), Some(e)) = (s_case(c), start, e) {
            let holds = match how {
                "after" => e > start,
                "equal to" => e == start,
                _ => e < start,
            };
            if !holds {
                out.push((2, format!("{c} needs target_ended_on {e} {how} {name} {start}")));
            }
        }
    }
    if resolution == Some("resolved_at_other_date")
        && let (Some(e), Some(d)) = (e, d)
        && e > d
    {
        out.push((2, format!("target_ended_on {e} is after as_of {d}")));
    }
    let mut dated: Vec<&str> = [s_case(case), s_case(wcase)]
        .into_iter()
        .flatten()
        .map(|(c, _)| c)
        .collect();
    dated.dedup();
    for c in dated {
        if e.is_none() {
            out.push((2, format!("{c} states no target_ended_on")));
        }
    }
    if case_str == Some("ended_after_source") {
        let early = matches!((s, hf), (Some(s), Some(hf)) if hf != s);
        let late = hu.is_some_and(|hu| hu < s.unwrap_or(hu) || e.is_some_and(|e| hu >= e));
        if early || late {
            out.push((
                3,
                format!(
                    "the held window {} to {} is not from source_in_force_from {} to before target_ended_on {}",
                    py_day(hf),
                    py_day(hu),
                    py_day(s),
                    py_day(e)
                ),
            ));
        }
    } else if (r.has("held_from") || r.has("held_until"))
        && (matches!(
            case_str,
            Some("ended_on_source_date" | "ended_before_source" | "ended_before_coverage")
        ) || resolution == Some("dangling"))
    {
        let named = if truthy(case) { py(case) } else { "dangling".into() };
        out.push((3, format!("{named} states a held window")));
    }
    if let (Some(s), Some(d)) = (s, d)
        && s > d
        && !carries("not_commenced")
    {
        out.push((
            4,
            format!("source_in_force_from {s} is after as_of {d} without not_commenced"),
        ));
    }
    let issued_on: Option<&str> = caveats
        .iter()
        .filter(|c| kind_is(c, "retroactive_commencement"))
        .filter(|c| s.is_some() && c.get("in_force_from").and_then(Value::as_str) == s)
        .filter_map(|c| c.get("issued_on").and_then(Value::as_str))
        .filter(|i| s.is_some_and(|s| *i > s))
        .max();
    match (w, issued_on) {
        (Some(w), Some(issued)) if w < issued => out.push((
            4,
            format!("words_in_source_from {w} is before issued_on {issued} of retroactive_commencement"),
        )),
        (Some(w), None) if s.is_some_and(|s| w > s) => out.push((
            4,
            format!("words_in_source_from {w} is after source_in_force_from {}", py_day(s)),
        )),
        _ => {}
    }
    if let (Some(w), Some(d)) = (w, d)
        && w > d
    {
        out.push((4, format!("words_in_source_from {w} is after as_of {d}")));
    }
    if let Some(s) = s
        && Some(s) == day("source_coverage_from")
        && carries("source_date_from_rendition")
    {
        out.push((
            5,
            format!("source_in_force_from {s} is source_coverage_from, with source_date_from_rendition"),
        ));
    }
    if case_str == Some("ended_before_coverage")
        && let Some(e) = e
        && Some(e) == day("coverage_from")
        && !carries("ended_on_coverage_start")
    {
        out.push((
            5,
            format!("target_ended_on {e} is coverage_from, without ended_on_coverage_start"),
        ));
    }
    let (basis, asserted) = (r.get("basis"), r.get("asserted"));
    if (basis.and_then(Value::as_str) == Some("reading") || asserted.and_then(Value::as_str) == Some("reader"))
        && !matches!(r.get("read_by"), Some(Value::Object(_)))
    {
        out.push((
            11,
            format!("basis {}, asserted {}, without read_by", py(basis), py(asserted)),
        ));
    }
    for &k in DATE_COLUMNS {
        if let Some(v) = day(k)
            && v < FIRST_DAY
        {
            out.push((7, format!("{k} {v} is before {FIRST_DAY}")));
        }
    }
    let (issued, cited) = (day("source_regulation_dated"), day("target_regulation_dated"));
    if let (Some(s), Some(issued)) = (s, issued)
        && s < issued
    {
        let named = caveats.iter().any(|c| {
            kind_is(c, "retroactive_commencement")
                && c.get("in_force_from").and_then(Value::as_str) == Some(s)
                && c.get("issued_on").and_then(Value::as_str) == Some(issued)
        });
        if !named {
            out.push((
                8,
                format!(
                    "source_in_force_from {s} is before source_regulation_dated {issued} without retroactive_commencement naming both"
                ),
            ));
        }
        if w.is_none() {
            out.push((
                8,
                format!(
                    "source_in_force_from {s} is before source_regulation_dated {issued} and the row states no words_in_source_from"
                ),
            ));
        }
    }
    if let (Some(w), Some(issued)) = (w, issued)
        && w < issued
    {
        out.push((
            8,
            format!(
                "words_in_source_from {w} is before source_regulation_dated {issued}, the day the citing act was issued"
            ),
        ));
    }
    for (start, name, c) in [(s, "source_in_force_from", case), (w, "words_in_source_from", wcase)] {
        if let (Some(cited), Some(start), Some((c, _))) = (cited, start, s_case(c))
            && start < cited
        {
            out.push((
                8,
                format!(
                    "{c} on {name} {start}, before target_regulation_dated {cited}, the day the cited act was issued"
                ),
            ));
        }
    }
    let known = day("as_known_on");
    let read_on: Vec<&str> = caveats
        .iter()
        .filter(|c| kind_is(c, "windows_as_stated_now"))
        .filter_map(|c| c.get("manifest_read_on").and_then(Value::as_str))
        .collect();
    if let Some(known) = known {
        for d in &read_on {
            if *d < known {
                out.push((
                    10,
                    format!("windows_as_stated_now gives manifest_read_on {d}, before as_known_on {known}"),
                ));
            }
        }
        for read in r.get("reads").and_then(Value::as_array).unwrap_or_default() {
            if let Some(d) = read.get("read").and_then(Value::as_str)
                && d > known
                && !read_on.iter().any(|m| d <= *m)
            {
                out.push((
                    10,
                    format!(
                        "a page read on {d}, after as_known_on {known}, without windows_as_stated_now from that day"
                    ),
                ));
            }
        }
    }
    out
}

/// Rule 6: no two rows share an id. Each id that occurs more than once, in the order it first occurs.
#[must_use]
pub fn id_rules(ids: &[Option<&Value>]) -> Vec<Broken> {
    let mut seen: Vec<(&str, usize)> = Vec::new();
    for id in ids.iter().filter_map(|i| i.and_then(Value::as_str)) {
        match seen.iter_mut().find(|(i, _)| *i == id) {
            Some((_, n)) => *n += 1,
            None => seen.push((id, 1)),
        }
    }
    seen.into_iter()
        .filter(|(_, n)| *n > 1)
        .map(|(i, n)| (6, format!("id {i} occurs {n} times")))
        .collect()
}

/// Rule 9, over the result rows of a folder or a vector, in fault-row columns: one end for each target at one S, and
/// one end for a whole act whatever its S.
#[must_use]
pub fn end_rules(rows: &[Value]) -> Vec<Broken> {
    type Key<'a> = (
        &'a str,
        &'a str,
        Option<&'a Value>,
        Option<&'a Value>,
        Option<&'a Value>,
    );
    type Days<'a> = Vec<(&'a str, Option<&'a Value>)>;
    let mut ends: Vec<(Key, Days)> = Vec::new();
    for r in rows {
        let unit = r.get("target_unit");
        let target = if truthy(unit) { unit } else { r.get("target_citation") };
        let (Some(e), Some(regulation), Some(target)) = (
            r.get("target_ended_on").and_then(Value::as_str),
            r.get("target_regulation").and_then(Value::as_str),
            target.and_then(Value::as_str),
        ) else {
            continue;
        };
        if r.get("resolution").and_then(Value::as_str) != Some("resolved_at_other_date") {
            continue;
        }
        let whole_act = !r.has("target_unit") && !r.has("coverage_from");
        let s = if whole_act {
            None
        } else {
            given(r.get("source_in_force_from"))
        };
        let key: Key = (
            regulation,
            target,
            given(r.get("as_of")),
            given(r.get("as_known_on")),
            s,
        );
        let at = ends.iter().position(|(k, _)| *k == key).unwrap_or_else(|| {
            ends.push((key, Vec::new()));
            ends.len() - 1
        });
        let days = &mut ends[at].1;
        if !days.iter().any(|(d, _)| *d == e) {
            days.push((e, r.get("id")));
        }
    }
    ends.into_iter()
        .filter(|(_, days)| days.len() > 1)
        .map(|((regulation, unit, _, _, s), mut days)| {
            days.sort_by(|a, b| a.0.cmp(b.0));
            let at = if truthy(s) {
                format!(" at S {}", py(s))
            } else {
                String::new()
            };
            let listed: Vec<String> = days.iter().map(|(d, i)| format!("{d} ({})", py(*i))).collect();
            (
                9,
                format!(
                    "{}{at} ends on {}",
                    format!("{regulation} {unit}").trim_end(),
                    listed.join(", ")
                ),
            )
        })
        .collect()
}

/// A reference's values in the columns of a fault row, as 10.5 reads them: its resolution's members with its `basis`,
/// the caveats of its resolution and its source, its own `asserted` and `read_by`, and its source and target.
#[must_use]
pub fn flat(reference: &Value) -> Value {
    let object = |v: Option<&Value>| {
        v.filter(|v| matches!(v, Value::Object(_)))
            .cloned()
            .unwrap_or(Value::Object(vec![]))
    };
    let (r, s) = (object(reference.get("resolution")), object(reference.get("source")));
    let mut out: Vec<(String, Value)> = Vec::new();
    for k in [
        "as_of",
        "as_known_on",
        "source_in_force_from",
        "words_in_source_from",
        "source_coverage_from",
        "source_regulation_dated",
        "target_regulation_dated",
        "target_ended_on",
        "target_text_in_force_from",
        "reads",
        "basis",
    ] {
        if let Some(v) = r.get(k) {
            out.push((k.into(), v.clone()));
        }
    }
    for (k, column) in [
        ("result", "resolution"),
        ("case", "resolution_case"),
        ("case_at_words", "resolution_case_at_words"),
    ] {
        if let Some(v) = r.get(k) {
            out.push((column.into(), v.clone()));
        }
    }
    if let Some(held @ Value::Object(_)) = r.get("held") {
        out.push(("held_from".into(), held.get("from").cloned().unwrap_or(Value::Null)));
        out.push(("held_until".into(), held.get("until").cloned().unwrap_or(Value::Null)));
    }
    if let Some(from) = r
        .get("coverage")
        .filter(|c| matches!(c, Value::Object(_)))
        .and_then(|c| c.get("from"))
    {
        out.push(("coverage_from".into(), from.clone()));
    }
    let all: Vec<Value> = [&r, &s]
        .into_iter()
        .flat_map(|x| x.get("caveats").and_then(Value::as_array).unwrap_or_default())
        .cloned()
        .collect();
    out.push(("caveats".into(), Value::Array(all)));
    out.push((
        "source_rendition".into(),
        s.get("rendition").cloned().unwrap_or(Value::Null),
    ));
    out.push((
        "official_url".into(),
        s.get("publisher_url").cloned().unwrap_or(Value::Null),
    ));
    for k in ["asserted", "read_by"] {
        if let Some(v) = reference.get(k) {
            out.push((k.into(), v.clone()));
        }
    }
    if let Some(target @ Value::Object(_)) = reference.get("target") {
        out.push((
            "target_regulation".into(),
            target.get("regulation").cloned().unwrap_or(Value::Null),
        ));
        let unit = match target.get("unit") {
            Some(u @ Value::Object(_)) => Value::String(format!(
                "{} {}",
                py(u.get("kind")),
                py(u.get("number").or_else(|| u.get("position")))
            )),
            _ => Value::Null,
        };
        out.push(("target_unit".into(), unit));
    }
    Value::Object(out)
}
