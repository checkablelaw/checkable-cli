use crate::Args;
use crate::cache::Cache;
use crate::output::{Outcome, Usage};
use checkable_seal::{Value, parse};
use checkable_vlrs::{EMBEDDED_SCHEMAS, Report, STANDARD_VERSION, Schemas, Vectors, check_standard, version_in_core};
use std::path::{Path, PathBuf};

pub fn run(path: &str, args: &Args) -> Result<Outcome, Usage> {
    let path = Path::new(path);
    if path.is_dir() {
        if path.join("schema").is_dir() && path.join("vectors").is_dir() {
            return standard(path, args);
        }
        if path.join("formalisation.json").is_file() {
            return run_folder(path, args);
        }
        return Err(Usage(format!(
            "{} is neither a standard's folder nor a run's folder",
            path.display()
        )));
    }
    let bytes = std::fs::read(path).map_err(|e| Usage(format!("{}: {e}", path.display())))?;
    let (schemas, version) = schemas(args)?;
    let checker = Vectors::new(&schemas, &version, &[]);
    let mut cache = Cache::new(args.cache.clone().unwrap_or_else(default_cache), args.fetch);
    let mut report = Report::default();
    let name = path.display().to_string();

    if path.extension().is_some_and(|e| e == "jsonl") {
        let (_, kind) = lines(&name, &bytes, None, &checker, &mut report);
        if report.lines.is_empty() {
            report.report(name, vec!["holds no rows".into()]);
        }
        return Ok(Outcome::checked(kind, report, None));
    }
    let value = match parse(&bytes) {
        Ok(value) => value,
        Err(refused) => {
            report.report(name, vec![format!("is not JSON: {}", refused.why)]);
            return Ok(Outcome::checked("a file that is not JSON".into(), report, None));
        }
    };
    let kind = match kind_of(&value) {
        Some(Kind::Vector) => {
            let checker = Vectors::new(&schemas, &version, &[(name.clone(), value.clone())]);
            if let Some(row) = checker.check(&name, &value, &mut cache, &mut report) {
                checker.check_schema("its fault row", "fault-row.schema.json", &row, &mut report);
            }
            "a test vector"
        }
        Some(Kind::Reference) => {
            checker.check_reference(&name, &value, &mut cache, &mut report);
            "a reference"
        }
        Some(Kind::Citation) => {
            checker.check_citation(&name, &value, &mut cache, &mut report);
            "a citation"
        }
        Some(Kind::FaultRow) => {
            checker.check_schema(&name, "fault-row.schema.json", &value, &mut report);
            checker.check_version(&name, &value, &["standard"], &mut report);
            "a fault row"
        }
        Some(Kind::Formalisation) => {
            checker.check_schema(&name, "formalisation.schema.json", &value, &mut report);
            checker.check_version(&name, &value, &["conformance", "standard"], &mut report);
            "a formalisation.json"
        }
        None => {
            return Err(Usage(format!(
                "{name} is JSON, but not a citation, reference, vector, fault row or formalisation.json"
            )));
        }
    };
    Ok(Outcome::checked(kind.into(), report, None))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Vector,
    Reference,
    Citation,
    FaultRow,
    Formalisation,
}

/// What a file is, from the members only that kind holds.
fn kind_of(v: &Value) -> Option<Kind> {
    let has = |names: &[&str]| names.iter().all(|n| v.has(n));
    if has(&["expected", "sources", "taken_on"]) {
        Some(Kind::Vector)
    } else if has(&["target", "asserted"]) {
        Some(Kind::Reference)
    } else if has(&["fingerprint", "span", "regulation"]) {
        Some(Kind::Citation)
    } else if has(&["family", "kind"]) {
        Some(Kind::FaultRow)
    } else if v.has("conformance") || v.has("coverage") || has(&["sources", "as_of"]) {
        Some(Kind::Formalisation)
    } else {
        None
    }
}

/// Checks a `.jsonl` of fault rows or references against its schema, row by row: the `schema` given, else the one
/// each row's members point to. A reference row's `id` is the run's own and not the standard's, so it is set aside
/// before the check, as the standard's checker does.
fn lines(
    name: &str,
    bytes: &[u8],
    schema: Option<&'static str>,
    checker: &Vectors,
    report: &mut Report,
) -> (usize, String) {
    let Ok(text) = std::str::from_utf8(bytes) else {
        report.report(name, vec!["is not UTF-8".into()]);
        return (0, "a file that is not UTF-8".into());
    };
    let mut kinds = Vec::new();
    let mut read = 0;
    for (i, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        read += 1;
        let label = format!("{name} line {}", i + 1);
        let mut row = match parse(line.as_bytes()) {
            Ok(row) => row,
            Err(refused) => {
                report.report(label, vec![format!("is not JSON: {}", refused.why)]);
                continue;
            }
        };
        let schema = match schema.or(match kind_of(&row) {
            Some(Kind::FaultRow) => Some("fault-row.schema.json"),
            Some(Kind::Reference) => Some("reference.schema.json"),
            _ => None,
        }) {
            Some(schema) => schema,
            None => {
                report.report(label, vec!["is neither a fault row nor a reference".into()]);
                continue;
            }
        };
        if schema == "reference.schema.json" {
            row.remove("id");
        }
        checker.check_schema(&label, schema, &row, report);
        if schema == "fault-row.schema.json" {
            checker.check_version(&label, &row, &["standard"], report);
        }
        kinds.push(schema);
    }
    let rows = kinds.len();
    kinds.dedup();
    let kind = match kinds.as_slice() {
        [] => "a file with no rows".into(),
        ["fault-row.schema.json"] => format!("{rows} fault rows"),
        ["reference.schema.json"] => format!("{rows} references"),
        _ => format!("{rows} rows of mixed kinds"),
    };
    (read, kind)
}

/// A run's folder, as the run's own validator reads it: `formalisation.json`, the fault rows, the seeded controls and
/// the references.
fn run_folder(dir: &Path, args: &Args) -> Result<Outcome, Usage> {
    let (schemas, version) = schemas(args)?;
    let checker = Vectors::new(&schemas, &version, &[]);
    let mut report = Report::default();
    let formalisation = read_json(&dir.join("formalisation.json"))?;
    checker.check_schema(
        "formalisation.json",
        "formalisation.schema.json",
        &formalisation,
        &mut report,
    );
    checker.check_version(
        "formalisation.json",
        &formalisation,
        &["conformance", "standard"],
        &mut report,
    );
    let run_files = [
        ("results/faults.jsonl", "fault-row.schema.json"),
        ("controls/seeded.jsonl", "fault-row.schema.json"),
        ("results/references.jsonl", "reference.schema.json"),
    ];
    let mut rows = 0;
    for (file, schema) in run_files {
        match std::fs::read(dir.join(file)) {
            Ok(bytes) => rows += lines(file, &bytes, Some(schema), &checker, &mut report).0,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => report.report(file, vec!["missing".into()]),
            Err(e) => report.report(file, vec![e.to_string()]),
        }
    }
    let mut found = Vec::new();
    rows_files(dir, "", &mut found);
    found.sort();
    for (folder, file) in found {
        let name = if folder.is_empty() {
            file
        } else {
            format!("{folder}/{file}")
        };
        if !run_files.iter().any(|(known, _)| *known == name) {
            report.report(name, vec!["holds rows the checker does not read".into()]);
        }
    }
    let summary = format!(
        "{rows} row(s), {} check(s), {} failure(s)",
        report.lines.len(),
        report.failures()
    );
    Ok(Outcome::checked("a run's folder".into(), report, Some(summary)))
}

/// Every `.jsonl` under `dir` as its folder relative to the run's and its name, which sort in the order the
/// standard's checker gives them: by folder as a string, then by name. Symbolic links to folders are not followed.
fn rows_files(dir: &Path, folder: &str, found: &mut Vec<(String, String)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        if kind.is_dir() {
            let inner = if folder.is_empty() {
                name
            } else {
                format!("{folder}/{name}")
            };
            rows_files(&entry.path(), &inner, found);
        } else if name.ends_with(".jsonl") && !entry.path().is_dir() {
            found.push((folder.to_string(), name));
        }
    }
}

/// A standard's folder, as its own checker reads it: its schemas, its vectors and the publisher's bytes they rest on.
fn standard(dir: &Path, args: &Args) -> Result<Outcome, Usage> {
    let schemas = Schemas::load(&folder_schemas(dir)?).map_err(|e| Usage(e.to_string()))?;
    let mut vectors = Vec::new();
    let mut unread = Report::default();
    for group in sorted(&dir.join("vectors"))?.into_iter().filter(|g| g.is_dir()) {
        for file in sorted(&group)?
            .into_iter()
            .filter(|f| f.extension().is_some_and(|e| e == "json"))
        {
            let name = file.strip_prefix(dir).unwrap_or(&file).display().to_string();
            match std::fs::read(&file).map(|bytes| parse(&bytes)) {
                Ok(Ok(vector)) => vectors.push((name, vector)),
                Ok(Err(refused)) => unread.report(name, vec![format!("is not JSON: {}", refused.why)]),
                Err(e) => unread.report(name, vec![e.to_string()]),
            }
        }
    }
    vectors.sort_by(|a, b| a.0.cmp(&b.0));
    let cache = args.cache.clone().unwrap_or_else(|| dir.join("checker").join("cache"));
    let version = folder_version(dir)?;
    let mut report = check_standard(&schemas, &version, &vectors, &mut Cache::new(cache, args.fetch));
    report.lines.splice(0..0, unread.lines);
    let summary = format!(
        "{} vectors, {} fault rows, {} failure(s), {} manifest(s) not checkable",
        report.vectors,
        report.rows.len(),
        report.failures(),
        report.skips()
    );
    Ok(Outcome::checked(
        format!("a standard's folder, {}", dir.display()),
        report,
        Some(summary),
    ))
}

/// The schemas to check against and the version they are of: a standard's folder's own, or the ones built in.
fn schemas(args: &Args) -> Result<(Schemas, String), Usage> {
    match &args.standard {
        Some(dir) => Ok((
            Schemas::load(&folder_schemas(dir)?).map_err(|e| Usage(e.to_string()))?,
            folder_version(dir)?,
        )),
        None => Ok((
            Schemas::load(EMBEDDED_SCHEMAS).map_err(|e| Usage(e.to_string()))?,
            STANDARD_VERSION.to_string(),
        )),
    }
}

fn folder_version(dir: &Path) -> Result<String, Usage> {
    let path = dir.join("core.md");
    let core = std::fs::read_to_string(&path).map_err(|e| Usage(format!("{}: {e}", path.display())))?;
    version_in_core(&core)
        .map(str::to_string)
        .ok_or_else(|| Usage(format!("{} names no version on its third line", path.display())))
}

fn folder_schemas(dir: &Path) -> Result<Vec<(String, Vec<u8>)>, Usage> {
    sorted(&dir.join("schema"))?
        .into_iter()
        .filter(|f| {
            f.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with(".schema.json"))
        })
        .map(|f| {
            let name = f.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
            std::fs::read(&f)
                .map(|bytes| (name, bytes))
                .map_err(|e| Usage(format!("{}: {e}", f.display())))
        })
        .collect()
}

fn sorted(dir: &Path) -> Result<Vec<PathBuf>, Usage> {
    let entries = std::fs::read_dir(dir).map_err(|e| Usage(format!("{}: {e}", dir.display())))?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')))
        .collect();
    paths.sort();
    Ok(paths)
}

fn read_json(path: &Path) -> Result<Value, Usage> {
    let bytes = std::fs::read(path).map_err(|e| Usage(format!("{}: {e}", path.display())))?;
    parse(&bytes).map_err(|r| Usage(format!("{} is not JSON: {r}", path.display())))
}

fn default_cache() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
        .unwrap_or_else(std::env::temp_dir)
        .join("checkable")
}
