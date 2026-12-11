//! The grade rules of section 4, applied to the facts on one record at the reference date.

use crate::annex::{Annex, ResidentsRule};
use checkable_seal::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Grade {
    D,
    C,
    B,
    A,
}

impl Grade {
    pub const ALL: [Grade; 4] = [Grade::A, Grade::B, Grade::C, Grade::D];

    /// The grades counted towards coverage, best first.
    pub const COUNTED: [Grade; 3] = [Grade::A, Grade::B, Grade::C];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Grade::A => "A",
            Grade::B => "B",
            Grade::C => "C",
            Grade::D => "D",
        }
    }
}

/// Why a record holds the grade it holds (core 11.5), in the table's order: for grade D the rule of section 4.1 that
/// applies, for C and B what keeps it from the next grade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Reason {
    NotActive,
    UninformedFlow,
    Duplicate,
    OutsideClass,
    NoName,
    NotDistinct,
    UnconfirmedContact,
    ResidenceUnknown,
    NotOptedIn,
    NoParallelDeclaration,
    DeclaredOnly,
    ClassNotEstablished,
    NoEvidence,
    NotChecked,
    IdentityNotVerified,
    AssuranceTooLow,
    SchemeNotRecognised,
    RegisterNotChecked,
    AuthorityNotChecked,
}

impl Reason {
    pub const ALL: [Reason; 19] = [
        Reason::NotActive,
        Reason::UninformedFlow,
        Reason::Duplicate,
        Reason::OutsideClass,
        Reason::NoName,
        Reason::NotDistinct,
        Reason::UnconfirmedContact,
        Reason::ResidenceUnknown,
        Reason::NotOptedIn,
        Reason::NoParallelDeclaration,
        Reason::DeclaredOnly,
        Reason::ClassNotEstablished,
        Reason::NoEvidence,
        Reason::NotChecked,
        Reason::IdentityNotVerified,
        Reason::AssuranceTooLow,
        Reason::SchemeNotRecognised,
        Reason::RegisterNotChecked,
        Reason::AuthorityNotChecked,
    ];

    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Reason::NotActive => "not_active",
            Reason::UninformedFlow => "uninformed_flow",
            Reason::Duplicate => "duplicate",
            Reason::OutsideClass => "outside_class",
            Reason::NoName => "no_name",
            Reason::NotDistinct => "not_distinct",
            Reason::UnconfirmedContact => "unconfirmed_contact",
            Reason::ResidenceUnknown => "residence_unknown",
            Reason::NotOptedIn => "not_opted_in",
            Reason::NoParallelDeclaration => "no_parallel_declaration",
            Reason::DeclaredOnly => "declared_only",
            Reason::ClassNotEstablished => "class_not_established",
            Reason::NoEvidence => "no_evidence",
            Reason::NotChecked => "not_checked",
            Reason::IdentityNotVerified => "identity_not_verified",
            Reason::AssuranceTooLow => "assurance_too_low",
            Reason::SchemeNotRecognised => "scheme_not_recognised",
            Reason::RegisterNotChecked => "register_not_checked",
            Reason::AuthorityNotChecked => "authority_not_checked",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grading {
    pub grade: Grade,
    pub reasons: Vec<Reason>,
}

impl Grading {
    #[must_use]
    pub fn active(&self) -> bool {
        !self.reasons.contains(&Reason::NotActive)
    }
}

/// A flow version as grading needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flow {
    pub informs: bool,
    pub live_from: String,
    pub live_to: Option<String>,
}

/// A term the court or the law sets for opting in (section 4.6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Term {
    pub opened_on: String,
    pub closed_on: Option<String>,
    pub channel: Option<String>,
    /// The subgroups it applies to, or `None` for all.
    pub subgroups: Option<Vec<String>>,
}

impl Term {
    /// A term as an export's `opt_in_terms` or a vector's context writes it.
    #[must_use]
    pub fn from_json(term: &Value) -> Self {
        let text = |name: &str| term.get(name).and_then(Value::as_str).map(str::to_string);
        Term {
            opened_on: text("opened_on").unwrap_or_default(),
            closed_on: text("closed_on"),
            channel: text("channel"),
            subgroups: term
                .get("subgroups")
                .and_then(Value::as_array)
                .map(|s| s.iter().filter_map(Value::as_str).map(str::to_string).collect()),
        }
    }
}

/// Whether residents opt in, where the annex leaves it to the action: for the whole action, or per subgroup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Residents {
    Whole(bool),
    PerSubgroup(Vec<(String, bool)>),
}

impl Residents {
    /// `opt_in_residents` as an export or a vector's context writes it, `None` where it's null or absent. A subgroup
    /// stated as null opts in, as one not stated does.
    #[must_use]
    pub fn from_json(value: Option<&Value>) -> Option<Self> {
        match value? {
            Value::Bool(b) => Some(Residents::Whole(*b)),
            Value::Object(members) => Some(Residents::PerSubgroup(
                members
                    .iter()
                    .map(|(n, v)| (n.clone(), *v != Value::Bool(false)))
                    .collect(),
            )),
            _ => None,
        }
    }
}

/// What grades a record beside its own facts: the annex as it applies to the action, the reference date, the flow
/// versions, and the action's opt-in settings (section 4.6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    pub annex: Annex,
    pub reference_date: Option<String>,
    /// Per flow version id, the first the export lists.
    pub flows: Vec<(String, Flow)>,
    pub terms: Vec<Term>,
    pub residents: Option<Residents>,
    pub residence_on: Option<String>,
    /// The parts of a claim that falls under two laws, or `None` where one law governs it.
    pub parts: Option<Vec<String>>,
    pub court_reference: Option<String>,
}

fn text<'a>(value: &'a Value, path: &[&str]) -> Option<&'a str> {
    value.at(path).and_then(Value::as_str)
}

fn strings<'a>(value: &'a Value, path: &[&str]) -> Vec<&'a str> {
    value
        .at(path)
        .and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
        .filter_map(Value::as_str)
        .collect()
}

fn is(value: &Value, path: &[&str], what: &Value) -> bool {
    value.at(path) == Some(what)
}

impl Context {
    /// The context an export states, with the annex applied to its action.
    #[must_use]
    pub fn of_export(export: &Value, annex: &Annex) -> Self {
        let mut flows: Vec<(String, Flow)> = Vec::new();
        for flow in export.get("flows").and_then(Value::as_array).unwrap_or_default() {
            let id = text(flow, &["id"]).unwrap_or_default();
            if flows.iter().all(|(f, _)| f != id) {
                let states = flow.get("states").and_then(Value::as_object).unwrap_or_default();
                flows.push((
                    id.to_string(),
                    Flow {
                        informs: states.iter().all(|(_, v)| *v != Value::Bool(false)),
                        live_from: text(flow, &["live_from"]).unwrap_or_default().to_string(),
                        live_to: text(flow, &["live_to"]).map(str::to_string),
                    },
                ));
            }
        }
        Context {
            annex: annex.for_action(is(export, &["action", "directive"], &Value::Bool(true))),
            reference_date: text(export, &["reference_date"]).map(str::to_string),
            flows,
            terms: export
                .get("opt_in_terms")
                .and_then(Value::as_array)
                .unwrap_or_default()
                .iter()
                .map(Term::from_json)
                .collect(),
            residents: Residents::from_json(export.get("opt_in_residents")),
            residence_on: text(export, &["residence_on"]).map(str::to_string),
            parts: export
                .get("parts")
                .and_then(Value::as_array)
                .map(|p| p.iter().filter_map(Value::as_str).map(str::to_string).collect()),
            court_reference: text(export, &["action", "court_reference"]).map(str::to_string),
        }
    }

    fn flow(&self, id: &str) -> Option<&Flow> {
        self.flows.iter().find(|(f, _)| f == id).map(|(_, flow)| flow)
    }

    /// Whether a fact dated `date` counts at the reference date: one dated after it does not (section 4.1).
    #[must_use]
    pub fn holds(&self, date: Option<&str>) -> bool {
        date.is_some_and(|date| self.reference_date.as_deref().is_none_or(|reference| date <= reference))
    }

    /// Rule 1: a withdrawal, opt-out or exclusion dated after the reference date leaves the record active at it.
    #[must_use]
    pub fn active(&self, record: &Value) -> bool {
        text(record, &["status"]) == Some("active")
            || text(record, &["status_on"]).is_some_and(|on| !self.holds(Some(on)))
    }

    #[must_use]
    pub fn informs(&self, flow: &str) -> bool {
        self.flow(flow).is_some_and(|f| f.informs)
    }

    #[must_use]
    pub fn live(&self, flow: &str, date: &str) -> bool {
        self.flow(flow)
            .is_some_and(|f| f.live_from.as_str() <= date && f.live_to.as_deref().is_none_or(|to| date <= to))
    }

    fn residents_opt_in(&self, subgroup: Option<&str>) -> bool {
        match self.annex.opt_in_residents {
            ResidentsRule::Never => false,
            ResidentsRule::Always => true,
            ResidentsRule::PerAction => match &self.residents {
                Some(Residents::PerSubgroup(stated)) => subgroup.is_none_or(|subgroup| {
                    stated
                        .iter()
                        .find(|(s, _)| s == subgroup)
                        .is_none_or(|(_, opt_in)| *opt_in)
                }),
                Some(Residents::Whole(opt_in)) => *opt_in,
                None => true,
            },
        }
    }

    /// Whether the record is in the part of the claim the annex's opt-in governs, or one law governs the whole claim.
    fn in_opt_in_part(&self, record: &Value) -> bool {
        match (&self.annex.opt_in_part, &self.parts) {
            (Some(part), Some(_)) => strings(record, &["parts"]).contains(&part.as_str()),
            _ => true,
        }
    }

    /// Whether rule 8's opt-in weighs on the grade (section 4.6): on a part only where it is the part the annex's
    /// opt-in governs, and on the record where it is in that part alone, or in any part where the law leaves open
    /// whether the opt-in governs the other parts too.
    fn opt_in_grades(&self, record: &Value, part: Option<&str>) -> bool {
        let Some(governed) = self.annex.opt_in_part.as_deref().filter(|_| self.parts.is_some()) else {
            return true;
        };
        if let Some(part) = part {
            return part == governed;
        }
        self.annex.opt_in_part_unsettled.binds()
            || (self.in_opt_in_part(record) && strings(record, &["parts"]).iter().all(|p| *p == governed))
    }

    /// Whether the record's residence decides whether the person opts in: the annex binds one of people abroad and
    /// residents on an opt-in, not both.
    #[must_use]
    pub fn residence_decides(&self, record: &Value) -> bool {
        self.annex.forum.is_some()
            && (self.annex.opt_in_part_unsettled.binds() || self.in_opt_in_part(record))
            && (self.annex.opt_in_abroad.binds() != self.residents_opt_in(text(record, &["subgroup"])))
    }

    fn terms_for(&self, subgroup: Option<&str>) -> Vec<&Term> {
        self.terms
            .iter()
            .filter(|t| {
                t.subgroups
                    .as_ref()
                    .is_none_or(|s| subgroup.is_some_and(|g| s.iter().any(|x| x == g)))
            })
            .collect()
    }

    /// Whether a record that must opt in needs its opt-in at the reference date: from the start where the annex has
    /// no window; where it has one, once every term the court set for the record has closed.
    fn opt_in_due(&self, subgroup: Option<&str>) -> bool {
        if !self.annex.opt_in_window {
            return true;
        }
        let terms = self.terms_for(subgroup);
        let closed: Option<Vec<&str>> = terms.iter().map(|t| t.closed_on.as_deref()).collect();
        match (closed.and_then(|c| c.into_iter().max()), &self.reference_date) {
            (Some(last), Some(reference)) => !terms.is_empty() && reference.as_str() > last,
            _ => false,
        }
    }
}

/// The record's grade, or with `part` its grade in that part of a split claim (section 4.6).
#[must_use]
pub fn grade(context: &Context, record: &Value, part: Option<&str>) -> Grading {
    let mut not_counted = Vec::new();
    let mut add = |broken: bool, reason| {
        if broken {
            not_counted.push(reason);
        }
    };
    add(!context.active(record), Reason::NotActive);
    add(!informed(context, record), Reason::UninformedFlow);
    add(!is(record, &["duplicate_of"], &Value::Null), Reason::Duplicate);
    add(
        is(record, &["membership", "in_class"], &Value::Bool(false)),
        Reason::OutsideClass,
    );
    add(!is(record, &["identity", "name"], &Value::Bool(true)), Reason::NoName);
    add(!distinct(record), Reason::NotDistinct);
    add(
        !is(record, &["identity", "contact_confirmed"], &Value::Bool(true)),
        Reason::UnconfirmedContact,
    );
    not_counted.extend(opt_in(context, record, part));
    if !not_counted.is_empty() {
        return Grading {
            grade: Grade::D,
            reasons: not_counted,
        };
    }
    let not_evidenced = not_evidenced(record);
    if !not_evidenced.is_empty() {
        return Grading {
            grade: Grade::C,
            reasons: not_evidenced,
        };
    }
    let not_corroborated = not_corroborated(context, record);
    if !not_corroborated.is_empty() {
        return Grading {
            grade: Grade::B,
            reasons: not_corroborated,
        };
    }
    Grading {
        grade: Grade::A,
        reasons: Vec::new(),
    }
}

/// Rule 2 and section 5.1: the record joined through a flow version that informs, or the person confirmed, on or
/// before the reference date, through one that does and was live that day.
fn informed(context: &Context, record: &Value) -> bool {
    if text(record, &["flow"]).is_some_and(|flow| context.informs(flow)) {
        return true;
    }
    match (text(record, &["confirmed", "flow"]), text(record, &["confirmed", "on"])) {
        (Some(flow), Some(on)) => context.informs(flow) && context.live(flow, on) && context.holds(Some(on)),
        _ => false,
    }
}

fn distinct(record: &Value) -> bool {
    let number = if text(record, &["party"]) == Some("natural") {
        "birth_date"
    } else {
        "registration_number"
    };
    is(record, &["identity", number], &Value::Bool(true))
}

/// Rule 8 and section 4.6: where the annex binds people abroad, those resident or both only on an opt-in, a record
/// that must opt in is not counted once the opt-in is due without one made in time. Residence decides only where one
/// of the two opts in and the other does not, and only on the date the court fixed for it where it fixed one.
fn opt_in(context: &Context, record: &Value, part: Option<&str>) -> Vec<Reason> {
    let annex = &context.annex;
    let subgroup = text(record, &["subgroup"]);
    let residents = context.residents_opt_in(subgroup);
    if annex.forum.is_none() || (!annex.opt_in_abroad.binds() && !residents) || !context.opt_in_grades(record, part) {
        return Vec::new();
    }
    let mut must_opt_in = true;
    if context.residence_decides(record) {
        let on = text(record, &["residence", "on"]);
        let fixed = context.residence_on.as_deref();
        if record.get("residence").is_none_or(|r| *r == Value::Null)
            || !context.holds(on)
            || fixed.is_some_and(|fixed| on != Some(fixed))
        {
            return vec![Reason::ResidenceUnknown];
        }
        must_opt_in = if text(record, &["residence", "country"]) == annex.forum.as_deref() {
            residents
        } else {
            annex.opt_in_abroad.binds()
        };
    }
    if !must_opt_in || !context.opt_in_due(subgroup) {
        return Vec::new();
    }
    let mut reasons = Vec::new();
    if !opted_in(context, record, subgroup) {
        reasons.push(Reason::NotOptedIn);
    }
    if annex.parallel_declaration.binds() && !is(record, &["parallel_declared"], &Value::Bool(true)) {
        reasons.push(Reason::NoParallelDeclaration);
    }
    reasons
}

/// An opt-in counts when it was made on or before the reference date and falls inside a term that applies to the
/// record, through the channel the court set for that term, or else the annex's. Under an annex without a window the
/// law names the channel, and a term is a deadline alone. Without a term any day counts. The action it names is for
/// the check and the auditor: a reference written another way is no reason to stop counting a person.
fn opted_in(context: &Context, record: &Value, subgroup: Option<&str>) -> bool {
    let (Some(on), Some(channel)) = (text(record, &["opt_in", "on"]), text(record, &["opt_in", "channel"])) else {
        return false;
    };
    if !context.holds(Some(on)) {
        return false;
    }
    let annex = &context.annex;
    let fits = |named: Option<&str>| named.is_none_or(|named| named == channel);
    let terms = context.terms_for(subgroup);
    if terms.is_empty() {
        return fits(annex.opt_in_channel.as_deref());
    }
    terms.iter().any(|term| {
        let named = if annex.opt_in_window {
            term.channel.as_deref().or(annex.opt_in_channel.as_deref())
        } else {
            annex.opt_in_channel.as_deref()
        };
        on >= term.opened_on.as_str() && term.closed_on.as_deref().is_none_or(|closed| on <= closed) && fits(named)
    })
}

fn not_evidenced(record: &Value) -> Vec<Reason> {
    let basis = text(record, &["membership", "basis"]);
    if basis == Some("declared") {
        return vec![Reason::DeclaredOnly];
    }
    let mut reasons = Vec::new();
    if !is(record, &["membership", "in_class"], &Value::Bool(true)) {
        reasons.push(Reason::ClassNotEstablished);
    }
    let unevidenced = match basis {
        Some("supplied") => record
            .at(&["membership", "evidence"])
            .and_then(Value::as_array)
            .is_some_and(<[Value]>::is_empty),
        Some("checked") => text(record, &["membership", "checked_against"]).is_none_or(str::is_empty),
        _ => false,
    };
    if unevidenced {
        reasons.push(Reason::NoEvidence);
    }
    reasons
}

/// Section 4.4. A verification, a business-register check or an authority dated after the reference date does not
/// count at it.
fn not_corroborated(context: &Context, record: &Value) -> Vec<Reason> {
    let verified = record
        .at(&["identity", "verified"])
        .filter(|v| **v != Value::Null && context.holds(text(v, &["on"])));
    let legal = text(record, &["party"]) == Some("legal");
    let mut reasons = Vec::new();
    let mut add = |broken: bool, reason| {
        if broken {
            reasons.push(reason);
        }
    };
    add(
        text(record, &["membership", "basis"]) != Some("checked"),
        Reason::NotChecked,
    );
    add(verified.is_none(), Reason::IdentityNotVerified);
    add(
        verified.is_some_and(|v| text(v, &["assurance"]) == Some("low")),
        Reason::AssuranceTooLow,
    );
    add(
        verified.is_some_and(|v| !text(v, &["scheme"]).is_some_and(|s| context.annex.recognises(s))),
        Reason::SchemeNotRecognised,
    );
    add(
        legal && !context.holds(text(record, &["identity", "register_check", "on"])),
        Reason::RegisterNotChecked,
    );
    add(
        legal && !context.holds(text(record, &["identity", "authority", "on"])),
        Reason::AuthorityNotChecked,
    );
    reasons
}
