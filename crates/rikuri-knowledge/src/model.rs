//! Knowledge types: wire enums, the rows the operations return, the inputs
//! they accept, and the validation rules for input text (ADR 0017 §3–5).

use rikuri_domain::{
    ActorId, AnyId, ClaimId, ConceptId, DeletionUnitId, PrivacyClass, RelationId, SourceId,
    SourceSpanId, SpaceId, Timestamp, bounded, wire_enum,
};
use serde::Serialize;

use crate::KnowledgeError;

/// Longest concept label or alias, in characters.
pub const MAX_LABEL_CHARS: usize = 200;
/// Longest claim text, in characters.
pub const MAX_CLAIM_CHARS: usize = 4000;
/// Longest space name, in characters.
pub const MAX_SPACE_NAME_CHARS: usize = 200;
/// Longest `derived_by` or `origin_node` text, in characters.
pub const MAX_TAG_CHARS: usize = 100;
/// Largest confidence or strength value (permille: 1000 means 100%).
pub const MAX_PERMILLE: u16 = 1000;

wire_enum! {
    /// Where a concept stands. `Merged` concepts keep their row and point at
    /// the concept that absorbed them.
    pub enum ConceptStatus {
        Candidate => "candidate",
        Accepted => "accepted",
        Merged => "merged",
        Deprecated => "deprecated",
    }
}

wire_enum! {
    /// What kind of statement a claim is. A hypothesis is never silently
    /// promoted to a fact (KNOW-003).
    pub enum ClaimType {
        Fact => "fact",
        Hypothesis => "hypothesis",
        Definition => "definition",
        Result => "result",
        Position => "position",
        Question => "question",
    }
}

wire_enum! {
    /// Whether a claim is current. Superseding keeps the old claim readable.
    pub enum ClaimStatus {
        Active => "active",
        Superseded => "superseded",
    }
}

wire_enum! {
    /// The starting relation vocabulary (ADR 0017 §5). A new type is
    /// additive. `DecidedIn` needs a decision as its end and is refused until
    /// those exist.
    pub enum RelationType {
        Supports => "supports",
        Contradicts => "contradicts",
        Qualifies => "qualifies",
        Supersedes => "supersedes",
        Cites => "cites",
        DerivedFrom => "derived_from",
        InstanceOf => "instance_of",
        PartOf => "part_of",
        BroaderThan => "broader_than",
        RelatedTo => "related_to",
        Uses => "uses",
        DependsOn => "depends_on",
        AppliesTo => "applies_to",
        DecidedIn => "decided_in",
    }
}

impl RelationType {
    /// Which ends a relation of this type joins, for its refusal, and
    /// whether `from` and `to` are such.
    pub(crate) fn joins(self, from: Node, to: Node) -> (&'static str, bool) {
        let claim = |n| matches!(n, Node::Claim(_));
        let known = |n| matches!(n, Node::Concept(_) | Node::Claim(_));
        match self {
            RelationType::Supersedes => ("joins two claims", claim(from) && claim(to)),
            RelationType::Supports | RelationType::Contradicts | RelationType::Qualifies => (
                "goes from a claim, passage or source to a claim",
                (claim(from) || from.is_evidence()) && claim(to),
            ),
            RelationType::Cites | RelationType::DerivedFrom => (
                "goes from a concept or claim to a passage or source",
                known(from) && to.is_evidence(),
            ),
            _ => ("joins concepts and claims", known(from) && known(to)),
        }
    }

    /// Relations that say the same thing in both directions, so A–B and B–A
    /// are one edge: one row, one review, and a rejection covers both.
    pub fn is_mutual(self) -> bool {
        matches!(self, RelationType::Contradicts | RelationType::RelatedTo)
    }
}

wire_enum! {
    /// Who made a relation. A person's own relation is accepted; an imported
    /// or derived one is a proposal until a person accepts it, because
    /// received content cannot raise its own status (ADR 0017). Only derived
    /// rows may be regenerated.
    pub enum RelationOrigin {
        Human => "human",
        Imported => "imported",
        Derived => "derived",
    }
}

wire_enum! {
    /// A relation's review state. Only a person's own rows start `Accepted`.
    pub enum RelationStatus {
        Proposed => "proposed",
        Accepted => "accepted",
        Rejected => "rejected",
    }
}

wire_enum! {
    /// A reviewer's decision on a relation.
    pub enum ReviewDecision {
        Accept => "accept",
        Reject => "reject",
    }
}

/// One end of a relation: a concept, a claim, or evidence, which is a passage
/// or a whole source (rikuri-sources). Serialized as its ID, whose prefix says
/// which.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(untagged)]
pub enum Node {
    Concept(ConceptId),
    Claim(ClaimId),
    Span(SourceSpanId),
    Source(SourceId),
}

impl Node {
    /// What `id` names, if it can be an end of a relation.
    pub fn of(id: AnyId) -> Option<Node> {
        let concept = id.downcast().map(Node::Concept);
        concept
            .or_else(|_| id.downcast().map(Node::Claim))
            .or_else(|_| id.downcast().map(Node::Span))
            .or_else(|_| id.downcast().map(Node::Source))
            .ok()
    }

    pub fn id(self) -> AnyId {
        match self {
            Node::Concept(id) => id.into(),
            Node::Claim(id) => id.into(),
            Node::Span(id) => id.into(),
            Node::Source(id) => id.into(),
        }
    }

    pub fn is_evidence(self) -> bool {
        matches!(self, Node::Span(_) | Node::Source(_))
    }
}

/// A knowledge space: the owner and privacy boundary of everything in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Space {
    pub id: SpaceId,
    pub owner: ActorId,
    pub name: String,
    pub created_at: Timestamp,
}

/// A concept row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Concept {
    pub id: ConceptId,
    pub space_id: SpaceId,
    pub label: String,
    pub language: String,
    pub status: ConceptStatus,
    /// Set exactly when `status` is `Merged`.
    pub merged_into: Option<ConceptId>,
    /// What an unmerge restores; set exactly when `status` is `Merged`.
    pub status_before_merge: Option<ConceptStatus>,
    pub created_by: ActorId,
    pub created_at: Timestamp,
    pub privacy_class: PrivacyClass,
    pub deletion_unit: Option<DeletionUnitId>,
}

/// One alias of a concept.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Alias {
    pub alias: String,
    pub language: String,
    pub created_by: ActorId,
    pub created_at: Timestamp,
}

/// A claim row. The text never changes; supersession adds a pointer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Claim {
    pub id: ClaimId,
    pub space_id: SpaceId,
    pub text: String,
    pub claim_type: ClaimType,
    pub subjects: Vec<ConceptId>,
    pub asserted_by: ActorId,
    pub created_by: ActorId,
    pub origin_node: Option<String>,
    pub status: ClaimStatus,
    pub superseded_by: Option<ClaimId>,
    pub confidence_permille: Option<u16>,
    pub confidence_by: Option<ActorId>,
    /// When the claim held about the world (either end may be unknown).
    pub valid_from: Option<Timestamp>,
    pub valid_to: Option<Timestamp>,
    /// When it was observed, and when Rikuri stored it.
    pub observed_at: Timestamp,
    pub recorded_at: Timestamp,
    pub privacy_class: PrivacyClass,
    pub deletion_unit: Option<DeletionUnitId>,
}

/// A relation row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Relation {
    pub id: RelationId,
    pub space_id: SpaceId,
    #[serde(rename = "relation_type")]
    pub kind: RelationType,
    pub from: Node,
    pub to: Node,
    pub strength_permille: Option<u16>,
    pub origin: RelationOrigin,
    pub status: RelationStatus,
    pub asserted_by: ActorId,
    pub created_by: ActorId,
    /// The extractor or model version; set exactly for derived rows.
    pub derived_by: Option<String>,
    pub reviewed_by: Option<ActorId>,
    pub reviewed_at: Option<Timestamp>,
    pub valid_from: Option<Timestamp>,
    pub valid_to: Option<Timestamp>,
    pub created_at: Timestamp,
    pub privacy_class: PrivacyClass,
    pub deletion_unit: Option<DeletionUnitId>,
    /// The earlier relation this one corrects, which stays rejected.
    pub corrects: Option<RelationId>,
}

/// A claim that opposes another, with the relation that says so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Opposing {
    pub claim: Claim,
    pub relation: Relation,
}

/// One stored row, as [`crate::audit`] reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditRow {
    Space(Space),
    Concept {
        concept: Concept,
        /// When and by whom each of its aliases was added, sorted.
        aliases: Vec<(Timestamp, ActorId)>,
    },
    Claim(Claim),
    Relation(Relation),
}

/// What a person's version of a relation says: these three replace the
/// earlier relation's, whatever they were.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Correction {
    pub strength_permille: Option<u16>,
    pub valid_from: Option<Timestamp>,
    pub valid_to: Option<Timestamp>,
    pub corrected_by: ActorId,
    pub deletion_unit: Option<DeletionUnitId>,
}

/// What a regeneration did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Regeneration {
    /// New proposals stored.
    pub inserted: u32,
    /// Proposals skipped because a row for the same edge already exists
    /// (including a rejected one, which stays rejected).
    pub kept: u32,
    /// Unreviewed derived rows no longer proposed, removed.
    pub removed: u32,
}

/// Input for a concept.
#[derive(Debug, Clone)]
pub struct NewConcept<'a> {
    pub space_id: SpaceId,
    pub label: &'a str,
    pub language: &'a str,
    /// `Candidate` or `Accepted`.
    pub status: ConceptStatus,
    pub created_by: ActorId,
    pub privacy_class: PrivacyClass,
    pub deletion_unit: Option<DeletionUnitId>,
}

/// Input for a claim.
#[derive(Debug, Clone)]
pub struct NewClaim<'a> {
    pub space_id: SpaceId,
    pub text: &'a str,
    pub claim_type: ClaimType,
    pub subjects: &'a [ConceptId],
    pub asserted_by: ActorId,
    pub created_by: ActorId,
    pub origin_node: Option<&'a str>,
    pub confidence_permille: Option<u16>,
    pub confidence_by: Option<ActorId>,
    pub valid_from: Option<Timestamp>,
    pub valid_to: Option<Timestamp>,
    pub observed_at: Timestamp,
    pub privacy_class: PrivacyClass,
    pub deletion_unit: Option<DeletionUnitId>,
}

/// Input for a relation.
#[derive(Debug, Clone)]
pub struct NewRelation<'a> {
    pub space_id: SpaceId,
    pub kind: RelationType,
    pub from: Node,
    pub to: Node,
    pub strength_permille: Option<u16>,
    pub origin: RelationOrigin,
    pub asserted_by: ActorId,
    pub created_by: ActorId,
    /// Required for derived rows, forbidden for the others.
    pub derived_by: Option<&'a str>,
    pub valid_from: Option<Timestamp>,
    pub valid_to: Option<Timestamp>,
    pub privacy_class: PrivacyClass,
    pub deletion_unit: Option<DeletionUnitId>,
}

fn invalid(message: String) -> KnowledgeError {
    KnowledgeError::Invalid(message)
}

/// A label, alias or name: 1 to `max` characters, no control characters,
/// not only whitespace.
pub(crate) fn check_label(field: &str, value: &str, max: usize) -> Result<(), KnowledgeError> {
    let chars = value.chars().count();
    if chars == 0 || chars > max {
        return Err(invalid(format!(
            "{field} must be 1 to {max} characters, got {chars}"
        )));
    }
    if value.trim().is_empty() {
        return Err(invalid(format!("{field} cannot be only whitespace")));
    }
    if value.chars().any(char::is_control) {
        return Err(invalid(format!(
            "{field} \"{}\" contains a control character",
            bounded(value)
        )));
    }
    Ok(())
}

/// Claim text: like a label, but newlines and tabs are allowed.
pub(crate) fn check_claim_text(value: &str) -> Result<(), KnowledgeError> {
    let chars = value.chars().count();
    if chars == 0 || chars > MAX_CLAIM_CHARS {
        return Err(invalid(format!(
            "claim text must be 1 to {MAX_CLAIM_CHARS} characters, got {chars}"
        )));
    }
    if value.trim().is_empty() {
        return Err(invalid("claim text cannot be only whitespace".into()));
    }
    if value
        .chars()
        .any(|c| c.is_control() && c != '\n' && c != '\t')
    {
        return Err(invalid("claim text contains a control character".into()));
    }
    Ok(())
}

/// A language tag in the BCP 47 shape: 2–3 lowercase letters, then optional
/// subtags of 2–8 letters or digits, at most 35 characters in all.
pub(crate) fn check_language(value: &str) -> Result<(), KnowledgeError> {
    let bad = || {
        invalid(format!(
            "language \"{}\" is not a tag such as en or zh-Hant",
            bounded(value)
        ))
    };
    if value.len() > 35 {
        return Err(bad());
    }
    let mut parts = value.split('-');
    let primary = parts.next().ok_or_else(bad)?;
    if !(2..=3).contains(&primary.len()) || !primary.bytes().all(|b| b.is_ascii_lowercase()) {
        return Err(bad());
    }
    for sub in parts {
        if !(2..=8).contains(&sub.len()) || !sub.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(bad());
        }
    }
    Ok(())
}

/// Short machine tags (`derived_by`, `origin_node`): 1 to 100 characters of
/// letters, digits and `. _ : @ / -`.
pub(crate) fn check_tag(field: &str, value: &str) -> Result<(), KnowledgeError> {
    let ok = !value.is_empty()
        && value.len() <= MAX_TAG_CHARS
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".:_@/-".contains(&b));
    if ok {
        Ok(())
    } else {
        Err(invalid(format!(
            "{field} \"{}\" must be 1 to {MAX_TAG_CHARS} characters of letters, digits and . _ : @ / -",
            bounded(value)
        )))
    }
}

pub(crate) fn check_permille(field: &str, value: Option<u16>) -> Result<(), KnowledgeError> {
    match value {
        Some(v) if v > MAX_PERMILLE => Err(invalid(format!(
            "{field} {v} is above {MAX_PERMILLE} (permille)"
        ))),
        _ => Ok(()),
    }
}

pub(crate) fn check_period(
    field: &str,
    from: Option<Timestamp>,
    to: Option<Timestamp>,
) -> Result<(), KnowledgeError> {
    match (from, to) {
        (Some(f), Some(t)) if f > t => Err(invalid(format!(
            "{field}: valid_from {f} is after valid_to {t}"
        ))),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_invalid<T: std::fmt::Debug>(r: Result<T, KnowledgeError>) -> bool {
        matches!(r, Err(KnowledgeError::Invalid(_)))
    }

    #[test]
    fn wire_names_are_stable() {
        let names = |all: &[RelationType]| all.iter().map(|t| t.as_str()).collect::<Vec<_>>();
        assert_eq!(
            names(RelationType::ALL),
            [
                "supports",
                "contradicts",
                "qualifies",
                "supersedes",
                "cites",
                "derived_from",
                "instance_of",
                "part_of",
                "broader_than",
                "related_to",
                "uses",
                "depends_on",
                "applies_to",
                "decided_in"
            ]
        );
        for c in ConceptStatus::ALL {
            assert_eq!(c.as_str().parse::<ConceptStatus>().ok(), Some(*c));
        }
        for c in ClaimType::ALL {
            assert_eq!(c.as_str().parse::<ClaimType>().ok(), Some(*c));
        }
        assert!("opposes".parse::<RelationType>().is_err());
        assert!("Supports".parse::<RelationType>().is_err());
    }

    #[test]
    fn labels_are_bounded_and_clean() {
        assert!(check_label("label", "FlashAttention", MAX_LABEL_CHARS).is_ok());
        assert!(check_label("label", "注意力", MAX_LABEL_CHARS).is_ok());
        assert!(check_label("label", &"a".repeat(MAX_LABEL_CHARS), MAX_LABEL_CHARS).is_ok());
        assert!(is_invalid(check_label("label", "", MAX_LABEL_CHARS)));
        assert!(is_invalid(check_label("label", "   ", MAX_LABEL_CHARS)));
        assert!(is_invalid(check_label("label", "a\nb", MAX_LABEL_CHARS)));
        assert!(is_invalid(check_label(
            "label",
            &"a".repeat(MAX_LABEL_CHARS + 1),
            MAX_LABEL_CHARS
        )));
        // the limit counts characters, not bytes
        assert!(check_label("label", &"注".repeat(MAX_LABEL_CHARS), MAX_LABEL_CHARS).is_ok());
    }

    #[test]
    fn claim_text_allows_newlines_but_not_other_controls() {
        assert!(check_claim_text("line one\nline two\tend").is_ok());
        assert!(is_invalid(check_claim_text("")));
        assert!(is_invalid(check_claim_text(" \n ")));
        assert!(is_invalid(check_claim_text("bell\u{7}")));
        assert!(check_claim_text(&"x".repeat(MAX_CLAIM_CHARS)).is_ok());
        assert!(is_invalid(check_claim_text(
            &"x".repeat(MAX_CLAIM_CHARS + 1)
        )));
    }

    #[test]
    fn languages_are_tags() {
        for ok in ["en", "zh-Hant", "ja", "pt-BR", "en-US-x1"] {
            assert!(check_language(ok).is_ok(), "{ok}");
        }
        for bad in [
            "", "e", "EN", "english", "en_US", "en-", "-en", "en--US", "en-x",
        ] {
            assert!(is_invalid(check_language(bad)), "{bad}");
        }
        // 35 characters in all is the limit, each subtag being sound
        let longest = "en-abcdefgh-abcdefgh-abcdefgh-abcde";
        assert_eq!(longest.len(), 35);
        assert!(check_language(longest).is_ok());
        assert!(is_invalid(check_language(&format!("{longest}f"))));
        assert!(is_invalid(check_language(&format!(
            "en-{}",
            "a".repeat(40)
        ))));
    }

    #[test]
    fn tags_permille_and_periods() {
        assert!(check_tag("derived_by", "extractor-v1.2:abc@x/y").is_ok());
        assert!(is_invalid(check_tag("derived_by", "")));
        assert!(is_invalid(check_tag("derived_by", "has space")));
        assert!(is_invalid(check_tag(
            "derived_by",
            &"a".repeat(MAX_TAG_CHARS + 1)
        )));
        assert!(check_permille("p", Some(MAX_PERMILLE)).is_ok());
        assert!(check_permille("p", None).is_ok());
        assert!(is_invalid(check_permille("p", Some(MAX_PERMILLE + 1))));
        let t = |n| Some(Timestamp(n));
        assert!(check_period("c", t(1), t(1)).is_ok());
        assert!(check_period("c", t(1), None).is_ok());
        assert!(check_period("c", None, t(1)).is_ok());
        assert!(is_invalid(check_period("c", t(2), t(1))));
    }

    #[test]
    fn each_type_joins_only_its_own_kinds_of_ends() {
        let ids = rikuri_testkit::FixtureIds::sequential(rikuri_testkit::T0);
        let ends = [
            ("concept", Node::Concept(ConceptId::generate(&ids).unwrap())),
            ("claim", Node::Claim(ClaimId::generate(&ids).unwrap())),
            ("span", Node::Span(SourceSpanId::generate(&ids).unwrap())),
            ("source", Node::Source(SourceId::generate(&ids).unwrap())),
        ];
        for t in RelationType::ALL {
            for (from, a) in ends {
                for (to, b) in ends {
                    let expected = match t.as_str() {
                        "supersedes" => from == "claim" && to == "claim",
                        "supports" | "contradicts" | "qualifies" => {
                            from != "concept" && to == "claim"
                        }
                        "cites" | "derived_from" => {
                            ["concept", "claim"].contains(&from) && ["span", "source"].contains(&to)
                        }
                        _ => [from, to].iter().all(|n| ["concept", "claim"].contains(n)),
                    };
                    assert_eq!(t.joins(a, b).1, expected, "{t} from {from} to {to}");
                }
            }
            let mutual = matches!(t.as_str(), "contradicts" | "related_to");
            assert_eq!(t.is_mutual(), mutual, "{t}");
        }
        for (prefix, n) in ends {
            assert_eq!(n.id().prefix(), prefix);
            assert_eq!(Node::of(n.id()), Some(n));
            assert_eq!(n.is_evidence(), ["span", "source"].contains(&prefix));
        }
        assert_eq!(Node::of(SpaceId::generate(&ids).unwrap().into()), None);
    }
}
