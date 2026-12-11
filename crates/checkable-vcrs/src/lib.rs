//! Checks a claimant register against VCRS (`checkablelaw/vcrs`): grades, coverage, the snapshot root, the manifest,
//! inclusion proofs and the conformance statement. It reads no files itself, so it builds for the browser too.

mod annex;
mod check;
mod grade;
pub mod php;
mod read;
pub mod snapshot;
pub mod statement;

pub use annex::{Annex, EMBEDDED_ANNEXES, ResidentsRule, Rule};
pub use check::{
    Coverage, Finding, Found, Level, Outcome, PerGrade, Report, Row, Share, check, found_json, grading_json,
};
pub use grade::{Context, Flow, Grade, Grading, Reason, Residents, Term, grade};
pub use read::{Invalid, decode, read, records};

use checkable_seal::{Fingerprint, Refused, Value, canonical};

/// The version of VCRS whose schemas, vectors and rules this crate implements.
pub const STANDARD_VERSION: &str = "0.2.0-beta.2";

/// The schemas of [`STANDARD_VERSION`], as `checkablelaw/vcrs` publishes them, by file name. A test holds them equal
/// to the standard's folder beside this repository.
pub const EMBEDDED_SCHEMAS: &[(&str, &[u8])] = &[
    (
        "conformance.schema.json",
        include_bytes!("../schema/conformance.schema.json"),
    ),
    ("export.schema.json", include_bytes!("../schema/export.schema.json")),
    ("record.schema.json", include_bytes!("../schema/record.schema.json")),
];

/// A record's fingerprint (core 11.3): its canonical form without its own `fingerprint` member.
///
/// # Errors
///
/// What [`checkable_seal::canonical`] refuses: a number RFC 8785 has no form for, or a member name twice.
pub fn fingerprint(record: &Value) -> Result<Fingerprint, Refused> {
    let mut record = record.clone();
    record.remove("fingerprint");
    Ok(Fingerprint::of(canonical(&record)?.as_bytes()))
}
