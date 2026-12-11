//! The check of section 11.6: every record graded, coverage measured, the snapshot root and manifest computed, and
//! what keeps the export from being consistent, from verifying, or from meeting a level's conditions.

use crate::annex::{Annex, ResidentsRule};
use crate::grade::{Context, Grade, Grading, grade};
use crate::{STANDARD_VERSION, php, snapshot};
use checkable_seal::{Refused, Value};
use std::collections::BTreeMap;

/// What a check finds in an export that is valid against its schema (section 11.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Finding {
    DuplicateRecordId,
    DuplicateFlowId,
    DuplicateTermsId,
    UnknownFlow,
    UnknownTerms,
    UnknownOriginal,
    DuplicateOfItself,
    OriginalIsDuplicate,
    OriginalIsLater,
    UnmarkedDuplicates,
    JoinedAfterReferenceDate,
    JoinedOutsideFlow,
    ConfirmedBeforeJoining,
    FlowDatesInverted,
    DenominatorInverted,
    ClaimsInverted,
    ResidentsUnstated,
    OptInTermsWithoutOptIn,
    TermChannelWithoutWindow,
    OptInTermInverted,
    UnknownSubgroup,
    PartsUnstated,
    UnknownPart,
    AnchoredBeforeReferenceDate,
    GradeDiffers,
    FingerprintDiffers,
    RootDiffers,
    ManifestDiffers,
    NotAnchored,
    FlowNotCaptured,
    ResidenceUnsourced,
    OptInNamesOtherAction,
    PartWithoutDenominator,
    FlowWithoutFingerprint,
    TermsWithoutFingerprint,
    RecordWithoutFingerprint,
    NoFacets,
    FacetValueUndeclared,
    FlowNotWitnessed,
    SubgroupsUndeclared,
    SubgroupUndeclared,
    SubgroupWithoutDenominator,
}

/// What a finding takes from the export: that it can be read one way only, that what it states is what it computes,
/// or one of the section 10 conditions a facts export can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Consistent,
    Verified,
    Condition,
}

impl Finding {
    /// In the order of core 11.6's table.
    pub const ALL: [Finding; 42] = [
        Finding::DuplicateRecordId,
        Finding::DuplicateFlowId,
        Finding::DuplicateTermsId,
        Finding::UnknownFlow,
        Finding::UnknownTerms,
        Finding::UnknownOriginal,
        Finding::DuplicateOfItself,
        Finding::OriginalIsDuplicate,
        Finding::OriginalIsLater,
        Finding::UnmarkedDuplicates,
        Finding::JoinedAfterReferenceDate,
        Finding::JoinedOutsideFlow,
        Finding::ConfirmedBeforeJoining,
        Finding::FlowDatesInverted,
        Finding::DenominatorInverted,
        Finding::ClaimsInverted,
        Finding::ResidentsUnstated,
        Finding::OptInTermsWithoutOptIn,
        Finding::TermChannelWithoutWindow,
        Finding::OptInTermInverted,
        Finding::UnknownSubgroup,
        Finding::PartsUnstated,
        Finding::UnknownPart,
        Finding::AnchoredBeforeReferenceDate,
        Finding::GradeDiffers,
        Finding::FingerprintDiffers,
        Finding::RootDiffers,
        Finding::ManifestDiffers,
        Finding::NotAnchored,
        Finding::FlowNotCaptured,
        Finding::ResidenceUnsourced,
        Finding::OptInNamesOtherAction,
        Finding::PartWithoutDenominator,
        Finding::FlowWithoutFingerprint,
        Finding::TermsWithoutFingerprint,
        Finding::RecordWithoutFingerprint,
        Finding::NoFacets,
        Finding::FacetValueUndeclared,
        Finding::FlowNotWitnessed,
        Finding::SubgroupsUndeclared,
        Finding::SubgroupUndeclared,
        Finding::SubgroupWithoutDenominator,
    ];

    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Finding::DuplicateRecordId => "duplicate_record_id",
            Finding::DuplicateFlowId => "duplicate_flow_id",
            Finding::DuplicateTermsId => "duplicate_terms_id",
            Finding::UnknownFlow => "unknown_flow",
            Finding::UnknownTerms => "unknown_terms",
            Finding::UnknownOriginal => "unknown_original",
            Finding::DuplicateOfItself => "duplicate_of_itself",
            Finding::OriginalIsDuplicate => "original_is_duplicate",
            Finding::OriginalIsLater => "original_is_later",
            Finding::UnmarkedDuplicates => "unmarked_duplicates",
            Finding::JoinedAfterReferenceDate => "joined_after_reference_date",
            Finding::JoinedOutsideFlow => "joined_outside_flow",
            Finding::ConfirmedBeforeJoining => "confirmed_before_joining",
            Finding::FlowDatesInverted => "flow_dates_inverted",
            Finding::DenominatorInverted => "denominator_inverted",
            Finding::ClaimsInverted => "claims_inverted",
            Finding::ResidentsUnstated => "residents_unstated",
            Finding::OptInTermsWithoutOptIn => "opt_in_terms_without_opt_in",
            Finding::TermChannelWithoutWindow => "term_channel_without_window",
            Finding::OptInTermInverted => "opt_in_term_inverted",
            Finding::UnknownSubgroup => "unknown_subgroup",
            Finding::PartsUnstated => "parts_unstated",
            Finding::UnknownPart => "unknown_part",
            Finding::AnchoredBeforeReferenceDate => "anchored_before_reference_date",
            Finding::GradeDiffers => "grade_differs",
            Finding::FingerprintDiffers => "fingerprint_differs",
            Finding::RootDiffers => "root_differs",
            Finding::ManifestDiffers => "manifest_differs",
            Finding::NotAnchored => "not_anchored",
            Finding::FlowNotCaptured => "flow_not_captured",
            Finding::ResidenceUnsourced => "residence_unsourced",
            Finding::OptInNamesOtherAction => "opt_in_names_other_action",
            Finding::PartWithoutDenominator => "part_without_denominator",
            Finding::FlowWithoutFingerprint => "flow_without_fingerprint",
            Finding::TermsWithoutFingerprint => "terms_without_fingerprint",
            Finding::RecordWithoutFingerprint => "record_without_fingerprint",
            Finding::NoFacets => "no_facets",
            Finding::FacetValueUndeclared => "facet_value_undeclared",
            Finding::FlowNotWitnessed => "flow_not_witnessed",
            Finding::SubgroupsUndeclared => "subgroups_undeclared",
            Finding::SubgroupUndeclared => "subgroup_undeclared",
            Finding::SubgroupWithoutDenominator => "subgroup_without_denominator",
        }
    }

    #[must_use]
    pub fn outcome(self) -> Outcome {
        match self {
            Finding::GradeDiffers | Finding::FingerprintDiffers | Finding::RootDiffers | Finding::ManifestDiffers => {
                Outcome::Verified
            }
            _ if self.condition().is_some() => Outcome::Condition,
            _ => Outcome::Consistent,
        }
    }

    #[must_use]
    pub fn condition(self) -> Option<&'static str> {
        Some(match self {
            Finding::NotAnchored => "snapshot_anchored",
            Finding::FlowNotCaptured => "flows_captured",
            Finding::ResidenceUnsourced => "residence_sourced",
            Finding::OptInNamesOtherAction => "opt_ins_named",
            Finding::PartWithoutDenominator => "parts_sized",
            Finding::FlowWithoutFingerprint => "flow_fingerprints",
            Finding::TermsWithoutFingerprint => "terms_fingerprints",
            Finding::RecordWithoutFingerprint => "record_fingerprints",
            Finding::NoFacets | Finding::FacetValueUndeclared => "cross_section",
            Finding::FlowNotWitnessed => "flows_witnessed",
            Finding::SubgroupsUndeclared | Finding::SubgroupUndeclared | Finding::SubgroupWithoutDenominator => {
                "subgroups"
            }
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Registered,
    Identified,
    Verified,
}

impl Level {
    pub const ALL: [Level; 3] = [Level::Registered, Level::Identified, Level::Verified];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Level::Registered => "registered",
            Level::Identified => "identified",
            Level::Verified => "verified",
        }
    }

    /// The conditions of section 10 a facts export can show. The rest the conformance statement attests.
    #[must_use]
    pub fn conditions(self) -> &'static [&'static str] {
        match self {
            Level::Registered => &[
                "flows_captured",
                "snapshot_anchored",
                "residence_sourced",
                "opt_ins_named",
                "parts_sized",
            ],
            Level::Identified => &[
                "flows_captured",
                "snapshot_anchored",
                "residence_sourced",
                "opt_ins_named",
                "parts_sized",
                "flow_fingerprints",
                "terms_fingerprints",
                "record_fingerprints",
                "cross_section",
            ],
            Level::Verified => &[
                "flows_captured",
                "snapshot_anchored",
                "residence_sourced",
                "opt_ins_named",
                "parts_sized",
                "flow_fingerprints",
                "terms_fingerprints",
                "record_fingerprints",
                "cross_section",
                "flows_witnessed",
                "subgroups",
            ],
        }
    }

    /// The check section 10 asks of an auditor at this level.
    #[must_use]
    pub fn check(self) -> &'static str {
        match self {
            Level::Registered => "sample_tracing",
            Level::Identified => "full_recomputation",
            Level::Verified => "reproduction_test",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub code: Finding,
    pub pointer: String,
    pub message: String,
}

/// Records per grade, A to D.
pub type PerGrade = [usize; 4];

/// Active records at or above a counted grade, as a percentage of each end of the denominator.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Share {
    pub records: usize,
    pub low: f64,
    pub high: f64,
}

/// Coverage at each counted grade, best first.
pub type Coverage = Vec<(Grade, Share)>;

/// A facet's declared value: the records at grade C or better that hold it, their share of all such records, and the
/// class's share where the register gives it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub value: String,
    pub records: usize,
    pub share: f64,
    pub class: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// The export as read.
    pub export: Value,
    pub context: Context,
    /// Per record id, in the order the export first lists it.
    pub gradings: Vec<(String, Grading)>,
    /// Per record id, per part of a split claim it belongs to.
    pub part_gradings: Vec<(String, Vec<(String, Grading)>)>,
    pub fingerprints: Vec<(String, String)>,
    pub root: String,
    pub manifest: Value,
    pub manifest_fingerprint: String,
    pub findings: Vec<Found>,
}

fn text<'a>(value: &'a Value, path: &[&str]) -> Option<&'a str> {
    value.at(path).and_then(Value::as_str)
}

/// PHP's `isset`: present and not null.
fn set(value: &Value, path: &[&str]) -> bool {
    value.at(path).is_some_and(|v| *v != Value::Null)
}

fn list<'a>(value: &'a Value, path: &[&str]) -> &'a [Value] {
    value.at(path).and_then(Value::as_array).unwrap_or_default()
}

fn members<'a>(value: &'a Value, path: &[&str]) -> &'a [(String, Value)] {
    value.at(path).and_then(Value::as_object).unwrap_or_default()
}

fn strings<'a>(value: &'a Value, path: &[&str]) -> Vec<&'a str> {
    list(value, path).iter().filter_map(Value::as_str).collect()
}

fn number(value: &Value, path: &[&str]) -> f64 {
    value.at(path).and_then(Value::as_f64).unwrap_or(0.0)
}

fn grade_index(grade: Grade) -> usize {
    match grade {
        Grade::A => 0,
        Grade::B => 1,
        Grade::C => 2,
        Grade::D => 3,
    }
}

struct Check<'a> {
    export: &'a Value,
    context: &'a Context,
    findings: Vec<Found>,
}

/// Checks an export as [`crate::read`] gives it.
///
/// # Errors
///
/// What [`checkable_seal::canonical`] refuses in a record or the manifest.
pub fn check(export: &Value, annex: &Annex) -> Result<Report, Refused> {
    let context = Context::of_export(export, annex);
    let mut check = Check {
        export,
        context: &context,
        findings: Vec::new(),
    };
    let mut gradings: Vec<(String, Grading)> = Vec::new();
    let mut part_gradings = Vec::new();
    let mut fingerprints: Vec<(String, String)> = Vec::new();

    for (index, record) in list(export, &["records"]).iter().enumerate() {
        let id = text(record, &["id"]).unwrap_or_default();
        if gradings.iter().any(|(g, _)| g == id) {
            check.find(
                Finding::DuplicateRecordId,
                format!("/records/{index}/id"),
                format!("Record id {id} appears more than once."),
            );
            continue;
        }
        let grading = grade(&context, record, None);
        if context.parts.is_some() {
            let parts: Vec<(String, Grading)> = strings(record, &["parts"])
                .iter()
                .map(|part| ((*part).to_string(), grade(&context, record, Some(part))))
                .collect();
            if !parts.is_empty() {
                part_gradings.push((id.to_string(), parts));
            }
        }
        let fingerprint = crate::fingerprint(record)?.to_string();
        if let Some(stated) = text(record, &["grade"])
            && stated != grading.grade.as_str()
        {
            check.find(
                Finding::GradeDiffers,
                format!("/records/{index}/grade"),
                format!(
                    "Record {id} states grade {stated}; its facts give {}.",
                    grading.grade.as_str()
                ),
            );
        }
        if !set(record, &["fingerprint"]) {
            check.find(
                Finding::RecordWithoutFingerprint,
                format!("/records/{index}"),
                format!("Record {id} has no fingerprint."),
            );
        } else if text(record, &["fingerprint"]) != Some(fingerprint.as_str()) {
            check.find(
                Finding::FingerprintDiffers,
                format!("/records/{index}/fingerprint"),
                format!(
                    "Record {id} states fingerprint {}; its canonical form gives {fingerprint}.",
                    text(record, &["fingerprint"]).unwrap_or_default()
                ),
            );
        }
        gradings.push((id.to_string(), grading));
        fingerprints.push((id.to_string(), fingerprint));
    }

    let sorted: BTreeMap<String, String> = fingerprints.iter().cloned().collect();
    let root = snapshot::root(&sorted);
    let manifest = snapshot::manifest(export, &root);
    let manifest_fingerprint = snapshot::manifest_fingerprint(&manifest)?.to_string();

    check.settings();
    check.records();
    check.provenance();
    check.anchor(&root, &manifest_fingerprint);
    check.spread(&gradings);
    let findings = check.findings;

    Ok(Report {
        export: export.clone(),
        context,
        gradings,
        part_gradings,
        fingerprints,
        root,
        manifest,
        manifest_fingerprint,
        findings,
    })
}

impl Check<'_> {
    fn find(&mut self, code: Finding, pointer: String, message: String) {
        self.findings.push(Found { code, pointer, message });
    }

    fn settings(&mut self) {
        let data = self.export;
        let annex = &self.context.annex;
        let code = annex.code.clone();
        let subgroups = strings(data, &["subgroups"]);

        if annex.opt_in_residents == ResidentsRule::PerAction && !set(data, &["opt_in_residents"]) {
            self.find(
                Finding::ResidentsUnstated,
                "/opt_in_residents".into(),
                format!(
                    "Annex {code} leaves it to the action whether residents opt in, and the export does not state it."
                ),
            );
        }

        // vcrs-php reads these names as array keys, and PHP turns a key such as "7" into an integer, which its strict
        // comparison with the declared names never matches.
        for (subgroup, _) in members(data, &["opt_in_residents"]) {
            if php::int_key(subgroup) || !subgroups.contains(&subgroup.as_str()) {
                self.find(
                    Finding::UnknownSubgroup,
                    format!("/opt_in_residents/{subgroup}"),
                    format!("Residents' opt-in is stated for subgroup {subgroup}, which the export does not declare."),
                );
            }
        }

        let terms = list(data, &["opt_in_terms"]);
        if !terms.is_empty() && !annex.opt_in_abroad.binds() && annex.opt_in_residents == ResidentsRule::Never {
            self.find(
                Finding::OptInTermsWithoutOptIn,
                "/opt_in_terms".into(),
                format!("The export states opt-in terms, and Annex {code} binds nobody on an opt-in in this action."),
            );
        }

        let window = annex.opt_in_window;
        for (index, term) in terms.iter().enumerate() {
            if set(term, &["channel"]) && !window {
                self.find(
                    Finding::TermChannelWithoutWindow,
                    format!("/opt_in_terms/{index}/channel"),
                    format!(
                        "Annex {code} has no opt-in window, so the law names the channel, and opt-in term {index} states one."
                    ),
                );
            }
            let opened = text(term, &["opened_on"]).unwrap_or_default();
            if let Some(closed) = text(term, &["closed_on"])
                && closed < opened
            {
                self.find(
                    Finding::OptInTermInverted,
                    format!("/opt_in_terms/{index}"),
                    format!("Opt-in term {index} closes on {closed}, before it opens on {opened}."),
                );
            }
            for subgroup in strings(term, &["subgroups"]) {
                if !subgroups.contains(&subgroup) {
                    self.find(
                        Finding::UnknownSubgroup,
                        format!("/opt_in_terms/{index}/subgroups"),
                        format!(
                            "Opt-in term {index} applies to subgroup {subgroup}, which the export does not declare."
                        ),
                    );
                }
            }
        }

        let mut flows: Vec<&str> = Vec::new();
        for (index, flow) in list(data, &["flows"]).iter().enumerate() {
            let id = text(flow, &["id"]).unwrap_or_default();
            if flows.contains(&id) {
                self.find(
                    Finding::DuplicateFlowId,
                    format!("/flows/{index}/id"),
                    format!("Flow version id {id} appears more than once."),
                );
            }
            flows.push(id);
            let from = text(flow, &["live_from"]).unwrap_or_default();
            if let Some(to) = text(flow, &["live_to"])
                && to < from
            {
                self.find(
                    Finding::FlowDatesInverted,
                    format!("/flows/{index}"),
                    format!("Flow version {id} was replaced on {to}, before it went live on {from}."),
                );
            }
        }

        let mut versions: Vec<&str> = Vec::new();
        for (index, version) in list(data, &["terms"]).iter().enumerate() {
            let id = text(version, &["id"]).unwrap_or_default();
            if versions.contains(&id) {
                self.find(
                    Finding::DuplicateTermsId,
                    format!("/terms/{index}/id"),
                    format!("Terms version id {id} appears more than once."),
                );
            }
            versions.push(id);
        }

        if number(data, &["denominator", "low"]) > number(data, &["denominator", "high"]) {
            self.find(
                Finding::DenominatorInverted,
                "/denominator".into(),
                "The denominator's low end is above its high end.".into(),
            );
        }

        let parts = strings(data, &["parts"]);
        for (kind, declared, unknown) in [
            ("subgroups", &subgroups, Finding::UnknownSubgroup),
            ("parts", &parts, Finding::UnknownPart),
        ] {
            for (name, size) in members(data, &["denominator", kind]) {
                if !declared.contains(&name.as_str()) {
                    self.find(
                        unknown,
                        format!("/denominator/{kind}/{name}"),
                        format!("The denominator sizes {name}, which the export does not declare among its {kind}."),
                    );
                }
                if number(size, &["low"]) > number(size, &["high"]) {
                    self.find(
                        Finding::DenominatorInverted,
                        format!("/denominator/{kind}/{name}"),
                        format!("The denominator's low end for {name} is above its high end."),
                    );
                }
            }
        }

        if set(data, &["claims"]) && number(data, &["claims", "low"]) > number(data, &["claims", "high"]) {
            self.find(
                Finding::ClaimsInverted,
                "/claims".into(),
                "The represented claims' low end is above their high end.".into(),
            );
        }
    }

    fn records(&mut self) {
        let data = self.export;
        let mut records: Vec<(&str, usize, &Value)> = Vec::new();
        for (position, record) in list(data, &["records"]).iter().enumerate() {
            let id = text(record, &["id"]).unwrap_or_default();
            if records.iter().all(|(r, _, _)| *r != id) {
                records.push((id, position, record));
            }
        }
        let flows: Vec<&str> = list(data, &["flows"]).iter().filter_map(|f| text(f, &["id"])).collect();
        let terms: Vec<&str> = list(data, &["terms"]).iter().filter_map(|t| text(t, &["id"])).collect();
        let parts = data.get("parts").map(|_| strings(data, &["parts"]));
        let reference = text(data, &["reference_date"]).unwrap_or_default();
        let mut keys: Vec<(&str, Vec<&str>)> = Vec::new();

        for &(id, position, record) in &records {
            let pointer = format!("/records/{position}");
            let flow = text(record, &["flow"]).unwrap_or_default();
            let joined = text(record, &["joined_on"]).unwrap_or_default();

            if !flows.contains(&flow) {
                self.find(
                    Finding::UnknownFlow,
                    format!("{pointer}/flow"),
                    format!("Record {id} names flow version {flow}, which the export does not hold."),
                );
            } else if !self.context.live(flow, joined) {
                self.find(
                    Finding::JoinedOutsideFlow,
                    format!("{pointer}/joined_on"),
                    format!("Record {id} joined on {joined}, when flow version {flow} was not live."),
                );
            }

            let version = text(record, &["terms"]).unwrap_or_default();
            if !terms.contains(&version) {
                self.find(
                    Finding::UnknownTerms,
                    format!("{pointer}/terms"),
                    format!("Record {id} names terms version {version}, which the export does not hold."),
                );
            }

            if joined > reference {
                self.find(
                    Finding::JoinedAfterReferenceDate,
                    format!("{pointer}/joined_on"),
                    format!("Record {id} joined on {joined}, after the reference date {reference}."),
                );
            }

            if set(record, &["confirmed"]) {
                let through = text(record, &["confirmed", "flow"]).unwrap_or_default();
                if !flows.contains(&through) {
                    self.find(
                        Finding::UnknownFlow,
                        format!("{pointer}/confirmed/flow"),
                        format!(
                            "Record {id} confirmed through flow version {through}, which the export does not hold."
                        ),
                    );
                }
                let on = text(record, &["confirmed", "on"]).unwrap_or_default();
                if on < joined {
                    self.find(
                        Finding::ConfirmedBeforeJoining,
                        format!("{pointer}/confirmed/on"),
                        format!("Record {id} states a confirmation on {on}, before it joined on {joined}."),
                    );
                }
            }

            self.duplicate(id, record, &records, &pointer);

            if let Some(key) = text(record, &["dedupe_key"])
                && self.context.active(record)
                && !set(record, &["duplicate_of"])
            {
                match keys.iter_mut().find(|(k, _)| *k == key) {
                    Some((_, ids)) => ids.push(id),
                    None => keys.push((key, vec![id])),
                }
            }

            if let Some(stated) = data.get("opt_in_residents").and_then(Value::as_object)
                && self.context.annex.opt_in_residents == ResidentsRule::PerAction
            {
                let subgroup = text(record, &["subgroup"]).unwrap_or_default();
                if stated.iter().all(|(s, _)| s != subgroup) {
                    self.find(
                        Finding::ResidentsUnstated,
                        format!("{pointer}/subgroup"),
                        format!("Residents' opt-in is stated per subgroup, and none is stated for record {id}'s."),
                    );
                }
            }

            if parts.is_some() && !set(record, &["parts"]) {
                self.find(
                    Finding::PartsUnstated,
                    pointer.clone(),
                    format!("The export splits the claim into parts, and record {id} states none."),
                );
            }

            for part in strings(record, &["parts"]) {
                if !parts.as_ref().is_some_and(|p| p.contains(&part)) {
                    self.find(
                        Finding::UnknownPart,
                        format!("{pointer}/parts"),
                        format!("Record {id} belongs to part {part}, which the export does not state."),
                    );
                }
            }

            if set(record, &["opt_in"])
                && let Some(court) = &self.context.court_reference
                && text(record, &["opt_in", "action"]) != Some(court.as_str())
            {
                self.find(
                    Finding::OptInNamesOtherAction,
                    format!("{pointer}/opt_in/action"),
                    format!(
                        "Record {id}'s opt-in names {}, and the export states the court's reference as {court}.",
                        text(record, &["opt_in", "action"]).unwrap_or_default()
                    ),
                );
            }

            if set(record, &["residence"])
                && !set(record, &["residence", "source"])
                && self.context.residence_decides(record)
            {
                self.find(
                    Finding::ResidenceUnsourced,
                    format!("{pointer}/residence"),
                    format!("Record {id} holds a residence the opt-in turns on, without its source."),
                );
            }
        }

        for (_, ids) in &keys {
            if ids.len() > 1 {
                let position = records.iter().find(|(r, _, _)| *r == ids[1]).map_or(0, |(_, p, _)| *p);
                self.find(
                    Finding::UnmarkedDuplicates,
                    format!("/records/{position}/dedupe_key"),
                    format!(
                        "Records {} share a deduplication key and none is marked a duplicate.",
                        ids.join(", ")
                    ),
                );
            }
        }
    }

    /// Section 4.5: a duplicate names an original the export holds, which is not itself a duplicate, and is the later
    /// of the two.
    fn duplicate(&mut self, id: &str, record: &Value, records: &[(&str, usize, &Value)], pointer: &str) {
        let Some(of) = text(record, &["duplicate_of"]) else {
            return;
        };
        let original = records.iter().find(|(r, _, _)| *r == of).map(|(_, _, r)| *r);
        let pointer = format!("{pointer}/duplicate_of");
        let joined = text(record, &["joined_on"]).unwrap_or_default();
        if of == id {
            self.find(
                Finding::DuplicateOfItself,
                pointer,
                format!("Record {id} is marked a duplicate of itself."),
            );
        } else if let Some(original) = original {
            let original_joined = text(original, &["joined_on"]).unwrap_or_default();
            if set(original, &["duplicate_of"]) {
                self.find(
                    Finding::OriginalIsDuplicate,
                    pointer,
                    format!("Record {id} is marked a duplicate of {of}, which is itself marked a duplicate."),
                );
            } else if original_joined > joined || (original_joined == joined && of > id) {
                self.find(
                    Finding::OriginalIsLater,
                    pointer,
                    format!("Record {id} is marked a duplicate of {of}, which joined after it."),
                );
            }
        } else {
            self.find(
                Finding::UnknownOriginal,
                pointer,
                format!("Record {id} is marked a duplicate of {of}, which the export does not hold."),
            );
        }
    }

    /// Section 5.1 to 5.3, for every flow and terms version an active record joined or confirmed through.
    fn provenance(&mut self) {
        let data = self.export;
        let mut flows: Vec<&str> = Vec::new();
        let mut terms: Vec<&str> = Vec::new();
        for record in list(data, &["records"]) {
            if self.context.active(record) {
                flows.extend(text(record, &["flow"]));
                terms.extend(text(record, &["terms"]));
                if set(record, &["confirmed"]) {
                    flows.extend(text(record, &["confirmed", "flow"]));
                }
            }
        }

        for (index, flow) in list(data, &["flows"]).iter().enumerate() {
            let id = text(flow, &["id"]).unwrap_or_default();
            if !flows.contains(&id) {
                continue;
            }
            if !set(flow, &["capture"]) {
                self.find(
                    Finding::FlowNotCaptured,
                    format!("/flows/{index}/capture"),
                    format!("Flow version {id} was not captured."),
                );
            } else if !set(flow, &["capture", "fingerprint"]) {
                self.find(
                    Finding::FlowWithoutFingerprint,
                    format!("/flows/{index}/capture/fingerprint"),
                    format!("Flow version {id} has no capture fingerprint."),
                );
            }
            if !set(flow, &["capture", "witnessed"]) {
                self.find(
                    Finding::FlowNotWitnessed,
                    format!("/flows/{index}/capture"),
                    format!("Flow version {id} was not witnessed by a bailiff or notary."),
                );
            }
        }

        for (index, version) in list(data, &["terms"]).iter().enumerate() {
            let id = text(version, &["id"]).unwrap_or_default();
            if terms.contains(&id) && !set(version, &["fingerprint"]) {
                self.find(
                    Finding::TermsWithoutFingerprint,
                    format!("/terms/{index}"),
                    format!("Terms version {id} has no fingerprint."),
                );
            }
        }
    }

    /// Section 5.4: the anchor names this snapshot's root and manifest, and is dated on or after the reference date.
    fn anchor(&mut self, root: &str, manifest: &str) {
        let data = self.export;
        if !set(data, &["anchor"]) {
            self.find(
                Finding::NotAnchored,
                "/".into(),
                format!("The manifest {manifest} is not anchored."),
            );
            return;
        }
        let on = text(data, &["anchor", "on"]).unwrap_or_default();
        let reference = text(data, &["reference_date"]).unwrap_or_default();
        if on < reference {
            self.find(
                Finding::AnchoredBeforeReferenceDate,
                "/anchor/on".into(),
                format!("The anchor is dated {on}, before the reference date {reference} it fixes."),
            );
        }
        let anchored = text(data, &["anchor", "root"]).unwrap_or_default();
        if anchored != root {
            self.find(
                Finding::RootDiffers,
                "/anchor/root".into(),
                format!("The anchored root {anchored} is not the root of these records, {root}."),
            );
        }
        let anchored = text(data, &["anchor", "manifest"]).unwrap_or_default();
        if anchored != manifest {
            self.find(
                Finding::ManifestDiffers,
                "/anchor/manifest".into(),
                format!("The anchored manifest {anchored} is not the manifest of this export, {manifest}."),
            );
        }
    }

    /// Section 4.6, 6.3 and 6.4: a size for every part and subgroup, and the facets and subgroups of the records at
    /// grade C or better.
    fn spread(&mut self, gradings: &[(String, Grading)]) {
        let data = self.export;
        let facets = members(data, &["facets"]);
        let subgroups = data
            .get("subgroups")
            .filter(|s| **s != Value::Null)
            .map(|_| strings(data, &["subgroups"]));

        if facets.is_empty() {
            self.find(
                Finding::NoFacets,
                "/facets".into(),
                "The register declares no facets of the class.".into(),
            );
        }
        if subgroups.is_none() {
            self.find(
                Finding::SubgroupsUndeclared,
                "/subgroups".into(),
                "The register does not declare its subgroups, or that it has none.".into(),
            );
        }
        for subgroup in subgroups.iter().flatten() {
            if !set(data, &["denominator", "subgroups", subgroup]) {
                self.find(
                    Finding::SubgroupWithoutDenominator,
                    "/denominator/subgroups".into(),
                    format!("Subgroup {subgroup} has no denominator of its own."),
                );
            }
        }
        for part in strings(data, &["parts"]) {
            if !set(data, &["denominator", "parts", part]) {
                self.find(
                    Finding::PartWithoutDenominator,
                    "/denominator/parts".into(),
                    format!("Part {part} of the claim has no denominator of its own."),
                );
            }
        }
        for (index, record) in list(data, &["records"]).iter().enumerate() {
            let id = text(record, &["id"]).unwrap_or_default();
            let counted = gradings
                .iter()
                .find(|(g, _)| g == id)
                .is_some_and(|(_, g)| g.grade >= Grade::C);
            if !counted {
                continue;
            }
            for (facet, values) in facets {
                let value = text(record, &["facets", facet]).unwrap_or_default();
                if members(values, &[]).iter().all(|(v, _)| v != value) {
                    self.find(
                        Finding::FacetValueUndeclared,
                        format!("/records/{index}/facets"),
                        format!("Record {id} has no declared value for facet {facet}."),
                    );
                }
            }
            if let Some(subgroups) = subgroups.as_ref().filter(|s| !s.is_empty())
                && !text(record, &["subgroup"]).is_some_and(|s| subgroups.contains(&s))
            {
                self.find(
                    Finding::SubgroupUndeclared,
                    format!("/records/{index}"),
                    format!("Record {id} has no declared subgroup."),
                );
            }
        }
    }
}

impl Report {
    #[must_use]
    pub fn consistent(&self) -> bool {
        self.with(Outcome::Consistent).next().is_none()
    }

    #[must_use]
    pub fn verified(&self) -> bool {
        self.with(Outcome::Verified).next().is_none()
    }

    fn with(&self, outcome: Outcome) -> impl Iterator<Item = &Found> {
        self.findings.iter().filter(move |f| f.code.outcome() == outcome)
    }

    /// Active records per grade, A to D, and records not active.
    #[must_use]
    pub fn counts(&self) -> (PerGrade, usize) {
        let mut counts = [0; 4];
        let mut inactive = 0;
        for (_, grading) in &self.gradings {
            if grading.active() {
                counts[grade_index(grading.grade)] += 1;
            } else {
                inactive += 1;
            }
        }
        (counts, inactive)
    }

    /// Active records at or above each counted grade, as a percentage of each end of the denominator, rounded half up
    /// to four decimals (section 6.2).
    #[must_use]
    pub fn coverage(&self) -> Coverage {
        share(&self.counts().0, self.export.get("denominator").unwrap_or(&Value::Null))
    }

    /// Coverage per subgroup and per part of a split claim the denominator sizes (sections 4.6 and 6.4).
    #[must_use]
    pub fn group_coverage(&self) -> [Vec<(String, Coverage)>; 2] {
        let spread = [self.subgroups(), self.parts()];
        ["subgroups", "parts"].map(|kind| {
            let counts = &spread[usize::from(kind == "parts")];
            members(&self.export, &["denominator", kind])
                .iter()
                .map(|(group, size)| {
                    let count = counts.iter().find(|(g, _)| g == group).map_or([0; 4], |(_, c)| *c);
                    (group.clone(), share(&count, size))
                })
                .collect()
        })
    }

    /// Per grade, per reason code in byte order, how many records it applies to.
    #[must_use]
    pub fn reasons(&self) -> BTreeMap<&'static str, BTreeMap<&'static str, usize>> {
        let mut reasons: BTreeMap<&str, BTreeMap<&str, usize>> = BTreeMap::new();
        for (_, grading) in &self.gradings {
            for reason in &grading.reasons {
                *reasons
                    .entry(grading.grade.as_str())
                    .or_default()
                    .entry(reason.code())
                    .or_default() += 1;
            }
        }
        reasons
    }

    /// Per facet and value, the records at grade C or better and their share, beside the class's share where the
    /// register gives it.
    #[must_use]
    pub fn cross_section(&self) -> Vec<(String, Vec<Row>)> {
        let counted: Vec<&str> = self
            .gradings
            .iter()
            .filter(|(_, g)| g.grade >= Grade::C)
            .map(|(id, _)| id.as_str())
            .collect();
        members(&self.export, &["facets"])
            .iter()
            .map(|(facet, values)| {
                let rows = members(values, &[])
                    .iter()
                    .map(|(value, class)| {
                        let records = counted
                            .iter()
                            .filter(|id| text(self.record(id), &["facets", facet]) == Some(value.as_str()))
                            .count();
                        let share = if counted.is_empty() {
                            0.0
                        } else {
                            php::round(records as f64 / counted.len() as f64, 6)
                        };
                        Row {
                            value: value.clone(),
                            records,
                            share,
                            class: class.clone(),
                        }
                    })
                    .collect();
                (facet.clone(), rows)
            })
            .collect()
    }

    /// Per declared subgroup, active records per grade.
    #[must_use]
    pub fn subgroups(&self) -> Vec<(String, PerGrade)> {
        let mut spread = fill(strings(&self.export, &["subgroups"]));
        for (id, grading) in self.gradings.iter().filter(|(_, g)| g.active()) {
            if let Some(subgroup) = text(self.record(id), &["subgroup"])
                && let Some((_, counts)) = spread.iter_mut().find(|(s, _)| s == subgroup)
            {
                counts[grade_index(grading.grade)] += 1;
            }
        }
        spread
    }

    /// Per part of a split claim, active records per grade: a record in both parts counts in each, at the grade it
    /// holds in that part (section 4.6).
    #[must_use]
    pub fn parts(&self) -> Vec<(String, PerGrade)> {
        let mut spread = fill(strings(&self.export, &["parts"]));
        for (_, parts) in &self.part_gradings {
            for (part, grading) in parts {
                if grading.active()
                    && let Some((_, counts)) = spread.iter_mut().find(|(p, _)| p == part)
                {
                    counts[grade_index(grading.grade)] += 1;
                }
            }
        }
        spread
    }

    /// The highest level whose export conditions all hold, or `None`. An export that is not consistent, or does not
    /// verify, meets none.
    #[must_use]
    pub fn level(&self) -> Option<Level> {
        if !self.consistent() || !self.verified() {
            return None;
        }
        let mut reached = None;
        for level in Level::ALL {
            if self
                .findings
                .iter()
                .any(|f| f.code.condition().is_some_and(|c| level.conditions().contains(&c)))
            {
                return reached;
            }
            reached = Some(level);
        }
        reached
    }

    /// What stands between this export and the next level: what keeps it from being consistent or from verifying,
    /// else the conditions of the next level it does not meet.
    #[must_use]
    pub fn blocking(&self) -> Vec<&Found> {
        if !self.consistent() || !self.verified() {
            return self
                .with(Outcome::Consistent)
                .chain(self.with(Outcome::Verified))
                .collect();
        }
        let next = match self.level() {
            None => Level::Registered,
            Some(Level::Registered) => Level::Identified,
            Some(_) => Level::Verified,
        };
        self.findings
            .iter()
            .filter(|f| f.code.condition().is_some_and(|c| next.conditions().contains(&c)))
            .collect()
    }

    /// The report as vcrs-php's `Report::toArray` gives it to `json_encode`.
    #[must_use]
    pub fn to_json(&self) -> Value {
        let (counts, inactive) = self.counts();
        let mut count_members: Vec<(String, Value)> = Grade::ALL
            .iter()
            .map(|g| (g.as_str().to_string(), Value::Number(counts[grade_index(*g)].into())))
            .collect();
        count_members.push(("inactive".into(), Value::Number(inactive.into())));
        let reasons = self
            .reasons()
            .into_iter()
            .map(|(grade, codes)| {
                let codes = codes
                    .into_iter()
                    .map(|(c, n)| (c.to_string(), Value::Number(n.into())))
                    .collect();
                (grade.to_string(), php::array(codes))
            })
            .collect();
        let cross_section = self
            .cross_section()
            .into_iter()
            .map(|(facet, rows)| {
                let rows = rows
                    .into_iter()
                    .map(|row| {
                        let members = vec![
                            ("records".into(), Value::Number(row.records.into())),
                            ("share".into(), php::float(row.share)),
                            ("class".into(), row.class),
                        ];
                        (row.value, Value::Object(members))
                    })
                    .collect();
                (facet, php::array(rows))
            })
            .collect();
        let grades = self
            .gradings
            .iter()
            .map(|(id, grading)| (id.clone(), grading_json(grading)))
            .collect();
        let found = self.findings.iter().map(found_json).collect();
        let mut report = vec![
            ("vcrs".into(), Value::str(STANDARD_VERSION)),
            ("annex".into(), Value::str(&self.context.annex.code)),
            (
                "reference_date".into(),
                self.export.get("reference_date").cloned().unwrap_or(Value::Null),
            ),
            ("records".into(), Value::Number(self.gradings.len().into())),
            ("counts".into(), Value::Object(count_members)),
            ("coverage".into(), coverage_json(&self.coverage())),
            ("reasons".into(), php::array(reasons)),
            ("cross_section".into(), php::array(cross_section)),
            ("subgroups".into(), per_grade_json(self.subgroups())),
            ("parts".into(), per_grade_json(self.parts())),
            ("group_coverage".into(), self.group_coverage_json(true)),
        ];
        report.extend([
            ("snapshot_root".into(), Value::str(&self.root)),
            ("manifest".into(), Value::str(&self.manifest_fingerprint)),
            ("consistent".into(), Value::Bool(self.consistent())),
            ("verified".into(), Value::Bool(self.verified())),
            (
                "export_conditions_met".into(),
                self.level().map_or(Value::Null, |l| Value::str(l.as_str())),
            ),
            ("findings".into(), Value::Array(found)),
            ("grades".into(), php::array(grades)),
        ]);
        Value::Object(report)
    }

    /// Coverage per subgroup and per part as JSON: with `objects` as `toArray` casts each to an object, without as
    /// `json_encode` writes the arrays themselves.
    #[must_use]
    pub fn group_coverage_json(&self, objects: bool) -> Value {
        let [subgroups, parts] = self.group_coverage();
        let kind = |groups: Vec<(String, Coverage)>| {
            let groups: Vec<(String, Value)> = groups.into_iter().map(|(g, c)| (g, coverage_json(&c))).collect();
            if objects {
                Value::Object(groups)
            } else {
                php::array(groups)
            }
        };
        Value::Object(vec![
            ("subgroups".into(), kind(subgroups)),
            ("parts".into(), kind(parts)),
        ])
    }

    /// The first record the export lists under `id`.
    fn record(&self, id: &str) -> &Value {
        list(&self.export, &["records"])
            .iter()
            .find(|r| text(r, &["id"]) == Some(id))
            .unwrap_or(&Value::Null)
    }
}

fn fill(groups: Vec<&str>) -> Vec<(String, PerGrade)> {
    let mut spread: Vec<(String, PerGrade)> = Vec::new();
    for group in groups {
        if spread.iter().all(|(g, _)| g != group) {
            spread.push((group.to_string(), [0; 4]));
        }
    }
    spread
}

fn share(counts: &PerGrade, size: &Value) -> Coverage {
    let mut running = 0;
    Grade::COUNTED
        .iter()
        .map(|grade| {
            running += counts[grade_index(*grade)];
            let of = |end: &str| php::round(running as f64 / number(size, &[end]) * 100.0, 4);
            (
                *grade,
                Share {
                    records: running,
                    low: of("high"),
                    high: of("low"),
                },
            )
        })
        .collect()
}

#[must_use]
pub fn grading_json(grading: &Grading) -> Value {
    Value::Object(vec![
        ("grade".into(), Value::str(grading.grade.as_str())),
        (
            "reasons".into(),
            Value::Array(grading.reasons.iter().map(|r| Value::str(r.code())).collect()),
        ),
    ])
}

#[must_use]
pub fn found_json(found: &Found) -> Value {
    Value::Object(vec![
        ("code".into(), Value::str(found.code.code())),
        ("pointer".into(), Value::str(&found.pointer)),
        ("message".into(), Value::str(&found.message)),
    ])
}

fn coverage_json(coverage: &[(Grade, Share)]) -> Value {
    Value::Object(
        coverage
            .iter()
            .map(|(grade, share)| {
                let row = vec![
                    ("records".into(), Value::Number(share.records.into())),
                    ("low".into(), php::float(share.low)),
                    ("high".into(), php::float(share.high)),
                ];
                (grade.as_str().to_string(), Value::Object(row))
            })
            .collect(),
    )
}

fn per_grade_json(spread: Vec<(String, PerGrade)>) -> Value {
    Value::Object(
        spread
            .into_iter()
            .map(|(group, counts)| {
                let counts = Grade::ALL
                    .iter()
                    .map(|g| (g.as_str().to_string(), Value::Number(counts[grade_index(*g)].into())))
                    .collect();
                (group, Value::Object(counts))
            })
            .collect(),
    )
}
