//! Seal 1.0: a fingerprint, canonical JSON (RFC 8785 over I-JSON) and a statement, as Seal's `SPEC.md` sets them
//! out. Every refusal carries the code Seal's vectors name, so a caller branches on the code and never on the wording.

mod canonical;
mod fingerprint;
mod json;
mod statement;

pub use canonical::{canonical, number};
pub use fingerprint::Fingerprint;
pub use json::{Number, Value, parse, write};
pub use statement::{Over, Reference, Statement};

/// The version of Seal's specification this crate implements.
pub const SEAL_VERSION: &str = "1.0";

/// The codes Seal's vectors name for what it refuses. The variants run in the order of their codes, so sorting
/// sorts by code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Why {
    DuplicateName,
    FingerprintOutsideReference,
    FingerprintSpelling,
    FormPattern,
    FractionInStatement,
    LoneSurrogate,
    MissingForm,
    NameStartsWithNul,
    NotAnObject,
    NotFinite,
    NotHex,
    NotJson,
    NumberTooLarge,
    OverPattern,
    ReferenceShape,
    TimeNotUtc,
    UnknownPrefix,
    WrongLength,
}

impl Why {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Why::DuplicateName => "duplicate_name",
            Why::FingerprintOutsideReference => "fingerprint_outside_reference",
            Why::FingerprintSpelling => "fingerprint_spelling",
            Why::FormPattern => "form_pattern",
            Why::FractionInStatement => "fraction_in_statement",
            Why::LoneSurrogate => "lone_surrogate",
            Why::MissingForm => "missing_form",
            Why::NameStartsWithNul => "name_starts_with_nul",
            Why::NotAnObject => "not_an_object",
            Why::NotFinite => "not_finite",
            Why::NotHex => "not_hex",
            Why::NotJson => "not_json",
            Why::NumberTooLarge => "number_too_large",
            Why::OverPattern => "over_pattern",
            Why::ReferenceShape => "reference_shape",
            Why::TimeNotUtc => "time_not_utc",
            Why::UnknownPrefix => "unknown_prefix",
            Why::WrongLength => "wrong_length",
        }
    }
}

impl std::fmt::Display for Why {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub why: Why,
    pub message: String,
    /// The RFC 6901 JSON Pointer of the member at fault, where the refusal is about one member.
    pub pointer: Option<String>,
}

impl Refused {
    pub(crate) fn new(why: Why, message: impl Into<String>) -> Self {
        Refused {
            why,
            message: message.into(),
            pointer: None,
        }
    }
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.why, self.message)
    }
}

impl std::error::Error for Refused {}

pub(crate) const HEX: &[u8; 16] = b"0123456789abcdef";

pub(crate) fn pointer_token(name: &str) -> String {
    name.replace('~', "~0").replace('/', "~1")
}

#[cfg(test)]
mod tests {
    use super::Why;

    #[test]
    fn the_variants_sort_as_their_codes_do() {
        let all = [
            Why::DuplicateName,
            Why::FingerprintOutsideReference,
            Why::FingerprintSpelling,
            Why::FormPattern,
            Why::FractionInStatement,
            Why::LoneSurrogate,
            Why::MissingForm,
            Why::NameStartsWithNul,
            Why::NotAnObject,
            Why::NotFinite,
            Why::NotHex,
            Why::NotJson,
            Why::NumberTooLarge,
            Why::OverPattern,
            Why::ReferenceShape,
            Why::TimeNotUtc,
            Why::UnknownPrefix,
            Why::WrongLength,
        ];
        assert!(all.windows(2).all(|w| w[0] < w[1] && w[0].as_str() < w[1].as_str()));
        for why in all {
            // No wildcard, so a new variant does not compile until it is placed in `all` too.
            match why {
                Why::DuplicateName
                | Why::FingerprintOutsideReference
                | Why::FingerprintSpelling
                | Why::FormPattern
                | Why::FractionInStatement
                | Why::LoneSurrogate
                | Why::MissingForm
                | Why::NameStartsWithNul
                | Why::NotAnObject
                | Why::NotFinite
                | Why::NotHex
                | Why::NotJson
                | Why::NumberTooLarge
                | Why::OverPattern
                | Why::ReferenceShape
                | Why::TimeNotUtc
                | Why::UnknownPrefix
                | Why::WrongLength => {}
            }
        }
    }
}
