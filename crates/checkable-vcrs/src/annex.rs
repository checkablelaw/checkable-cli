//! The jurisdiction annexes: what each country's law adds to the core's grade rules (section 4.6).

use crate::{Invalid, STANDARD_VERSION};
use checkable_seal::{Value, parse};

/// The annexes of [`STANDARD_VERSION`], as `checkablelaw/vcrs` publishes them, by code. A test holds them equal to the
/// standard's folder beside this repository.
pub const EMBEDDED_ANNEXES: &[(&str, &[u8])] = &[
    ("at", include_bytes!("../annexes/at.json")),
    ("be", include_bytes!("../annexes/be.json")),
    ("cz", include_bytes!("../annexes/cz.json")),
    ("de", include_bytes!("../annexes/de.json")),
    ("fi", include_bytes!("../annexes/fi.json")),
    ("ie", include_bytes!("../annexes/ie.json")),
    ("it", include_bytes!("../annexes/it.json")),
    ("nl", include_bytes!("../annexes/nl.json")),
    ("pl", include_bytes!("../annexes/pl.json")),
    ("pt", include_bytes!("../annexes/pt.json")),
];

/// A rule an annex sets always, never, or only in an action under Directive (EU) 2020/1828.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    Never,
    Always,
    UnderDirective,
}

impl Rule {
    /// Whether the rule binds once the action is known. An annex not yet applied to an action has no answer for
    /// [`Rule::UnderDirective`], so it binds nobody.
    #[must_use]
    pub fn binds(self) -> bool {
        self == Rule::Always
    }

    fn for_action(self, directive: bool) -> Self {
        match self {
            Rule::UnderDirective if directive => Rule::Always,
            Rule::UnderDirective => Rule::Never,
            rule => rule,
        }
    }
}

/// Whether residents of the forum opt in: always, never, or as the court or an approved agreement chooses for each
/// action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResidentsRule {
    Never,
    Always,
    PerAction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Annex {
    pub code: String,
    pub title: String,
    /// The country whose courts hear the action, as ISO 3166-1 alpha-2.
    pub forum: Option<String>,
    /// Whether a person resident outside the forum is represented only on an express opt-in.
    pub opt_in_abroad: Rule,
    pub opt_in_residents: ResidentsRule,
    /// Whether the opt-in falls due only once the terms the court sets after appointing the representative have
    /// closed; without a window it is due from the start.
    pub opt_in_window: bool,
    /// The channel the law names for an opt-in, which a term's own channel replaces.
    pub opt_in_channel: Option<String>,
    /// Whether every opt-in must also declare that the person is not represented elsewhere on the same claim.
    pub parallel_declaration: Rule,
    /// Identification schemes, beside eidas, that count as recognised for grade A.
    pub schemes: Vec<String>,
    /// Where a claim falls under two laws, the part whose law the annex's opt-in rules state.
    pub opt_in_part: Option<String>,
    /// Whether the law leaves open that the opt-in also governs the claim's other parts.
    pub opt_in_part_unsettled: Rule,
}

impl Annex {
    /// The core alone: eidas is the one recognised scheme.
    #[must_use]
    pub fn core() -> Self {
        Annex {
            code: "core".into(),
            title: "Core".into(),
            forum: None,
            opt_in_abroad: Rule::Never,
            opt_in_residents: ResidentsRule::Never,
            opt_in_window: false,
            opt_in_channel: None,
            parallel_declaration: Rule::Never,
            schemes: Vec::new(),
            opt_in_part: None,
            opt_in_part_unsettled: Rule::Never,
        }
    }

    /// The built-in annex of that code.
    ///
    /// # Errors
    ///
    /// When [`STANDARD_VERSION`] holds no annex of that code, or its file can't be read as an annex.
    pub fn load(code: &str) -> Result<Self, Invalid> {
        let missing = || {
            Invalid(vec![format!(
                "/annex: VCRS {STANDARD_VERSION} holds no annex '{code}'."
            )])
        };
        let (_, bytes) = EMBEDDED_ANNEXES.iter().find(|(c, _)| *c == code).ok_or_else(missing)?;
        let value = parse(bytes).map_err(|e| Invalid(vec![format!("/annex: annexes/{code}.json: {e}")]))?;
        Self::from_json(&value).ok_or_else(|| Invalid(vec![format!("/annex: annexes/{code}.json is not an annex.")]))
    }

    /// An annex as `annexes/<code>.json` writes it.
    #[must_use]
    pub fn from_json(annex: &Value) -> Option<Self> {
        let text = |name: &str| annex.get(name).and_then(Value::as_str).map(str::to_string);
        let rule = |name: &str, word: &str| match annex.get(name) {
            None | Some(Value::Bool(false)) => Some(Rule::Never),
            Some(Value::Bool(true)) => Some(Rule::Always),
            Some(Value::String(s)) if s == word => Some(Rule::UnderDirective),
            _ => None,
        };
        Some(Annex {
            code: text("code")?,
            title: text("title")?,
            forum: text("forum"),
            opt_in_abroad: rule("opt_in_abroad", "directive")?,
            opt_in_residents: match annex.get("opt_in_residents")? {
                Value::Bool(false) => ResidentsRule::Never,
                Value::Bool(true) => ResidentsRule::Always,
                Value::String(s) if s == "action" => ResidentsRule::PerAction,
                _ => return None,
            },
            opt_in_window: matches!(annex.get("opt_in_window")?, Value::Bool(true)),
            opt_in_channel: text("opt_in_channel"),
            parallel_declaration: rule("parallel_declaration", "directive")?,
            schemes: annex
                .get("schemes")?
                .as_array()?
                .iter()
                .map(|s| s.as_str().map(str::to_string))
                .collect::<Option<_>>()?,
            opt_in_part: text("opt_in_part"),
            opt_in_part_unsettled: rule("opt_in_part_unsettled", "directive")?,
        })
    }

    /// Section 4.6: the annex as it applies to an action under Directive (EU) 2020/1828 or not.
    #[must_use]
    pub fn for_action(&self, directive: bool) -> Self {
        Annex {
            opt_in_abroad: self.opt_in_abroad.for_action(directive),
            parallel_declaration: self.parallel_declaration.for_action(directive),
            opt_in_part_unsettled: self.opt_in_part_unsettled.for_action(directive),
            ..self.clone()
        }
    }

    #[must_use]
    pub fn recognises(&self, scheme: &str) -> bool {
        scheme == "eidas" || self.schemes.iter().any(|s| s == scheme)
    }
}
