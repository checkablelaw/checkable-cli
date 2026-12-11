//! Checks dated, checkable references in law, as VLRS (`checkablelaw/vlrs`) sets them out: schemas, the
//! citation check of core 5.4 against the publisher's bytes, the replay of core 6.5, fault rows and controls. It reads
//! no network itself: a [`Publisher`] gives it the bytes, so it builds for the browser too.

mod replay;
mod standard;
mod tag;

pub use checkable_schema::{SchemaError, Schemas};
pub use replay::{Replayed, replay};
pub use standard::{Line, Publisher, Report, Status, Vectors, check_standard, fault_row, version_in_core};

/// The version of the standard whose schemas, vectors and rules this crate implements.
pub const STANDARD_VERSION: &str = "0.1.0-beta.1";

/// The schemas of [`STANDARD_VERSION`], as `checkablelaw/vlrs` publishes them, by file name. A test holds them equal
/// to the standard's folder beside this repository.
pub const EMBEDDED_SCHEMAS: &[(&str, &[u8])] = &[
    ("citation.schema.json", include_bytes!("../schema/citation.schema.json")),
    (
        "fault-row.schema.json",
        include_bytes!("../schema/fault-row.schema.json"),
    ),
    (
        "formalisation.schema.json",
        include_bytes!("../schema/formalisation.schema.json"),
    ),
    (
        "reference.schema.json",
        include_bytes!("../schema/reference.schema.json"),
    ),
    ("vector.schema.json", include_bytes!("../schema/vector.schema.json")),
];
