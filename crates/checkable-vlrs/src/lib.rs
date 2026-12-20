//! Checks dated, checkable references in law, as VLRS (`checkablelaw/vlrs`) sets them out: schemas, the
//! citation check of core 5.4 against the publisher's bytes, the replay of core 6.5, the rules of core 10.5, fault rows
//! and controls. It reads no network itself: a [`Publisher`] gives it the bytes, so it builds for the browser too.

mod replay;
mod rules;
mod standard;
mod tag;

pub use checkable_schema::{SchemaError, Schemas};
pub use replay::{Replayed, replay};
pub use rules::{Broken, end_rules, flat, id_rules, rules};
pub use standard::{
    Line, Publisher, Report, Status, Vectors, check_standard, fault_row, folder_rules, version_in_core,
};

/// The current draft of the standard: published for comment and not released (core 9, 13). A folder that names no
/// version this crate knows is checked against it.
pub const DRAFT: &str = "0.1.0-beta.2";

/// The released versions this crate checks a folder against where the folder names one (core 9, 13).
pub const RELEASED: &[&str] = &["0.1.0-beta.1"];

/// The versions that have no rules of core 10.5: those before 0.1.0-beta.2 (core 9).
pub const WITHOUT_RULES: &[&str] = &["0.1.0-beta.1"];

/// One version's schema files, by file name.
pub type SchemaFiles = &'static [(&'static str, &'static [u8])];

macro_rules! schemas {
    ($version:literal) => {
        &[
            (
                "citation.schema.json",
                include_bytes!(concat!("../schema/", $version, "/citation.schema.json")),
            ),
            (
                "fault-row.schema.json",
                include_bytes!(concat!("../schema/", $version, "/fault-row.schema.json")),
            ),
            (
                "formalisation.schema.json",
                include_bytes!(concat!("../schema/", $version, "/formalisation.schema.json")),
            ),
            (
                "reference.schema.json",
                include_bytes!(concat!("../schema/", $version, "/reference.schema.json")),
            ),
            (
                "vector.schema.json",
                include_bytes!(concat!("../schema/", $version, "/vector.schema.json")),
            ),
        ]
    };
}

/// The schemas of each version in [`RELEASED`] and of the [`DRAFT`], as `checkablelaw/vlrs` publishes them, by
/// version and file name. A test holds them equal to the standard's folder beside this repository: the draft's to
/// `schema/`, a released version's to `releases/<version>/schema/`.
pub const EMBEDDED_SCHEMAS: &[(&str, SchemaFiles)] = &[
    ("0.1.0-beta.1", schemas!("0.1.0-beta.1")),
    ("0.1.0-beta.2", schemas!("0.1.0-beta.2")),
];
