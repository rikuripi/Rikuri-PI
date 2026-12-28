//! Knowledge operations. Each runs inside the caller's `Store::write` or
//! `Store::read` transaction and takes the caller's [`SpaceScope`]; nothing
//! here reads or writes a row outside that scope.

use std::collections::{BTreeSet, HashSet};
use std::fmt::Display;
use std::str::FromStr;

use rikuri_domain::{
    ActorId, ClaimId, ConceptId, DeletionUnitId, IdSource, PrivacyClass, RelationId, SpaceId,
    Timestamp, bounded,
};
use rikuri_storage::Tx;
use rikuri_storage::rusqlite::{OptionalExtension, Row, params};

use crate::model::{
    check_claim_text, check_label, check_language, check_period, check_permille, check_tag,
};
use crate::{
    Alias, AuditRow, Claim, ClaimStatus, ClaimType, Concept, ConceptStatus, Correction,
    KnowledgeError, MAX_LABEL_CHARS, MAX_PERMILLE, MAX_SPACE_NAME_CHARS, NewClaim, NewConcept,
    NewRelation, Node, Opposing, Regeneration, Relation, RelationOrigin, RelationStatus,
    RelationType, ReviewDecision, Space, SpaceScope,
};

// ------------------------------------------------------------- queries
//
// Queries whose cost depends on using the right index. `query_plans` below
// fails if one of them falls back to reading a whole space.

const FIND_CONCEPTS: &str = "SELECT concept_id FROM concept WHERE space_id = ?1 AND label = ?2
     UNION ALL
     SELECT concept_id FROM concept_alias WHERE space_id = ?1 AND alias = ?2";

/// The concept `?1` and everything merged into it, directly or not. CROSS
/// JOIN keeps the walk outermost, so each step is an index lookup.
pub(crate) const MERGE_TREE: &str = "WITH RECURSIVE tree(cid) AS (
         SELECT ?1
         UNION
         SELECT c.concept_id FROM tree t CROSS JOIN concept c
         WHERE c.space_id = ?2 AND c.merged_into = t.cid
     )";

const CLAIMS_ABOUT: &str = "SELECT DISTINCT cs.claim_id FROM tree CROSS JOIN claim_subject cs
     WHERE cs.space_id = ?2 AND cs.concept_id = tree.cid ORDER BY cs.claim_id LIMIT ?3";

/// Relation IDs touching a concept of the merge tree. UNION lists a relation
/// with both ends in the tree once.
pub(crate) const TOUCHING_CONCEPT: &str = "SELECT r.rel_id FROM tree CROSS JOIN rel r
         WHERE r.space_id = ?2 AND r.from_concept_id = tree.cid
     UNION
     SELECT r.rel_id FROM tree CROSS JOIN rel r
         WHERE r.space_id = ?2 AND r.to_concept_id = tree.cid";

pub(crate) const TOUCHING_CLAIM: &str =
    "SELECT rel_id FROM rel WHERE space_id = ?2 AND from_claim_id = ?1
     UNION
     SELECT rel_id FROM rel WHERE space_id = ?2 AND to_claim_id = ?1";

const TOUCHING_SPAN: &str = "SELECT rel_id FROM rel WHERE space_id = ?2 AND from_span_id = ?1
     UNION
     SELECT rel_id FROM rel WHERE space_id = ?2 AND to_span_id = ?1";

const TOUCHING_SOURCE: &str = "SELECT rel_id FROM rel WHERE space_id = ?2 AND from_source_id = ?1
     UNION
     SELECT rel_id FROM rel WHERE space_id = ?2 AND to_source_id = ?1";

const CONTRADICTING: &str =
    "SELECT rel_id FROM rel WHERE space_id = ?2 AND from_claim_id = ?1 AND rel_type = 'contradicts'
     UNION
     SELECT rel_id FROM rel WHERE space_id = ?2 AND to_claim_id = ?1 AND rel_type = 'contradicts'";

/// The first row of an edge, whatever corrected it since. The terms are
/// those of the unique index `rel_one_edge`.
const FIND_EDGE: &str = "SELECT rel_id FROM rel WHERE corrects IS NULL
       AND space_id = ?1 AND rel_type = ?2
       AND COALESCE(from_concept_id, from_claim_id, from_span_id, from_source_id) = ?3
       AND COALESCE(to_concept_id, to_claim_id, to_span_id, to_source_id) = ?4";

fn claims_about_sql() -> String {
    format!("{MERGE_TREE} {CLAIMS_ABOUT}")
}

fn relations_of_sql(node: Node) -> String {
    let (with, touching) = match node {
        Node::Concept(_) => (MERGE_TREE, TOUCHING_CONCEPT),
        Node::Claim(_) => ("", TOUCHING_CLAIM),
        Node::Span(_) => ("", TOUCHING_SPAN),
        Node::Source(_) => ("", TOUCHING_SOURCE),
    };
    format!(
        "{with} SELECT {REL_COLS} FROM rel WHERE rel_id IN ({touching}) ORDER BY rel_id LIMIT ?3"
    )
}

fn opposing_sql() -> String {
    format!(
        "SELECT {REL_COLS} FROM rel WHERE rel_id IN ({CONTRADICTING})
           AND status = 'accepted' ORDER BY rel_id"
    )
}

// ------------------------------------------------------------ decoding

pub(crate) fn parse<T>(what: &str, text: &str) -> Result<T, KnowledgeError>
where
    T: FromStr,
    T::Err: Display,
{
    text.parse::<T>().map_err(|e| {
        KnowledgeError::Corrupt(format!(
            "{what} \"{}\": {}",
            bounded(text),
            bounded(&e.to_string())
        ))
    })
}

fn parse_opt<T>(what: &str, text: Option<String>) -> Result<Option<T>, KnowledgeError>
where
    T: FromStr,
    T::Err: Display,
{
    text.map(|t| parse::<T>(what, &t)).transpose()
}

fn permille(what: &str, value: Option<i64>) -> Result<Option<u16>, KnowledgeError> {
    value
        .map(|v| {
            u16::try_from(v)
                .ok()
                .filter(|p| *p <= MAX_PERMILLE)
                .ok_or_else(|| KnowledgeError::Corrupt(format!("{what} {v} is out of range")))
        })
        .transpose()
}

fn limit_usize(limit: u32) -> usize {
    usize::try_from(limit).unwrap_or(usize::MAX)
}

/// The columns of one end of a relation, of which one is set: a concept, a
/// claim, a passage, a source.
type NodeColumns = [Option<String>; 4];

fn node_columns(node: Node) -> NodeColumns {
    let id = Some(node.id().to_string());
    match node {
        Node::Concept(_) => [id, None, None, None],
        Node::Claim(_) => [None, id, None, None],
        Node::Span(_) => [None, None, id, None],
        Node::Source(_) => [None, None, None, id],
    }
}

fn node_from(what: &str, columns: NodeColumns) -> Result<Node, KnowledgeError> {
    match columns {
        [Some(c), None, None, None] => Ok(Node::Concept(parse(what, &c)?)),
        [None, Some(k), None, None] => Ok(Node::Claim(parse(what, &k)?)),
        [None, None, Some(s), None] => Ok(Node::Span(parse(what, &s)?)),
        [None, None, None, Some(s)] => Ok(Node::Source(parse(what, &s)?)),
        _ => Err(KnowledgeError::Corrupt(format!(
            "{what} must name exactly one of a concept, a claim, a span and a source"
        ))),
    }
}

/// The columns of an end that start at column `first` of a row.
fn read_node(r: &Row<'_>, first: usize) -> rikuri_storage::rusqlite::Result<NodeColumns> {
    Ok([
        r.get(first)?,
        r.get(first + 1)?,
        r.get(first + 2)?,
        r.get(first + 3)?,
    ])
}

// -------------------------------------------------------------- spaces

fn decode_space(r: &Row<'_>) -> rikuri_storage::rusqlite::Result<(String, String, String, i64)> {
    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
}

/// Creates the owner's personal space. Foundation-0 allows exactly one per
/// owner.
pub fn create_personal_space(
    tx: &Tx<'_>,
    ids: &dyn IdSource,
    now: Timestamp,
    owner: ActorId,
    name: &str,
) -> Result<Space, KnowledgeError> {
    check_label("space name", name, MAX_SPACE_NAME_CHARS)?;
    let existing: Option<String> = tx
        .query_row(
            "SELECT space_id FROM space WHERE owner_actor_id = ?1 AND kind = 'personal'",
            params![owner.to_string()],
            |r| r.get(0),
        )
        .optional()?;
    if existing.is_some() {
        return Err(KnowledgeError::AlreadyExists(
            "this owner already has a personal space".into(),
        ));
    }
    let id = SpaceId::generate(ids)?;
    tx.execute(
        "INSERT INTO space (space_id, owner_actor_id, kind, name, created_at_ms)
         VALUES (?1, ?2, 'personal', ?3, ?4)",
        params![id.to_string(), owner.to_string(), name, now.millis()],
    )?;
    Ok(Space {
        id,
        owner,
        name: name.to_owned(),
        created_at: now,
    })
}

/// A space inside the scope, or `None`.
pub fn get_space(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: SpaceId,
) -> Result<Option<Space>, KnowledgeError> {
    if !scope.contains(id) {
        return Ok(None);
    }
    let raw = tx
        .query_row(
            "SELECT space_id, owner_actor_id, name, created_at_ms FROM space WHERE space_id = ?1",
            params![id.to_string()],
            decode_space,
        )
        .optional()?;
    raw.map(|(sid, owner, name, at)| {
        Ok(Space {
            id: parse("space ID", &sid)?,
            owner: parse("space owner", &owner)?,
            name,
            created_at: Timestamp(at),
        })
    })
    .transpose()
}

// ------------------------------------------------------------ concepts

const CONCEPT_COLS: &str = "concept_id, space_id, label, language, status, merged_into, \
     premerge_status, created_by, created_at_ms, privacy_class, deletion_unit_id";

type RawConcept = (
    String,
    String,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    String,
    i64,
    String,
    Option<String>,
);

fn read_concept(r: &Row<'_>) -> rikuri_storage::rusqlite::Result<RawConcept> {
    Ok((
        r.get(0)?,
        r.get(1)?,
        r.get(2)?,
        r.get(3)?,
        r.get(4)?,
        r.get(5)?,
        r.get(6)?,
        r.get(7)?,
        r.get(8)?,
        r.get(9)?,
        r.get(10)?,
    ))
}

fn decode_concept(raw: RawConcept) -> Result<Concept, KnowledgeError> {
    let (id, space, label, language, status, merged, before, by, at, class, unit) = raw;
    let status: ConceptStatus = parse("concept status", &status)?;
    let merged_into: Option<ConceptId> = parse_opt("concept merged_into", merged)?;
    let status_before_merge: Option<ConceptStatus> = parse_opt("premerge status", before)?;
    if (status == ConceptStatus::Merged) != merged_into.is_some()
        || merged_into.is_some() != status_before_merge.is_some()
    {
        return Err(KnowledgeError::Corrupt(format!(
            "concept {} has status {status} and a merge pointer that disagree",
            bounded(&id)
        )));
    }
    Ok(Concept {
        id: parse("concept ID", &id)?,
        space_id: parse("concept space", &space)?,
        label,
        language,
        status,
        merged_into,
        status_before_merge,
        created_by: parse("concept author", &by)?,
        created_at: Timestamp(at),
        privacy_class: parse("concept privacy class", &class)?,
        deletion_unit: parse_opt::<DeletionUnitId>("concept deletion unit", unit)?,
    })
}

/// A concept inside the scope, or `None` (missing and foreign look alike).
fn concept_in_scope(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: ConceptId,
) -> Result<Option<Concept>, KnowledgeError> {
    for space in scope.spaces() {
        let raw = tx
            .query_row(
                &format!(
                    "SELECT {CONCEPT_COLS} FROM concept WHERE concept_id = ?1 AND space_id = ?2"
                ),
                params![id.to_string(), space.to_string()],
                read_concept,
            )
            .optional()?;
        if let Some(raw) = raw {
            return decode_concept(raw).map(Some);
        }
    }
    Ok(None)
}

pub(crate) fn need_concept(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: ConceptId,
) -> Result<Concept, KnowledgeError> {
    concept_in_scope(tx, scope, id)?.ok_or(KnowledgeError::NotFound { kind: "concept" })
}

/// Creates a concept as a candidate or an accepted concept.
pub fn create_concept(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    ids: &dyn IdSource,
    now: Timestamp,
    new: &NewConcept<'_>,
) -> Result<Concept, KnowledgeError> {
    scope.require(new.space_id)?;
    check_label("concept label", new.label, MAX_LABEL_CHARS)?;
    check_language(new.language)?;
    if !matches!(
        new.status,
        ConceptStatus::Candidate | ConceptStatus::Accepted
    ) {
        return Err(KnowledgeError::Invalid(format!(
            "a new concept is a candidate or accepted, not {}",
            new.status
        )));
    }
    let id = ConceptId::generate(ids)?;
    tx.execute(
        "INSERT INTO concept (concept_id, space_id, label, language, status, created_by,
             created_at_ms, privacy_class, deletion_unit_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            id.to_string(),
            new.space_id.to_string(),
            new.label,
            new.language,
            new.status.as_str(),
            new.created_by.to_string(),
            now.millis(),
            new.privacy_class.as_str(),
            new.deletion_unit.map(|u| u.to_string()),
        ],
    )?;
    Ok(Concept {
        id,
        space_id: new.space_id,
        label: new.label.to_owned(),
        language: new.language.to_owned(),
        status: new.status,
        merged_into: None,
        status_before_merge: None,
        created_by: new.created_by,
        created_at: now,
        privacy_class: new.privacy_class,
        deletion_unit: new.deletion_unit,
    })
}

/// A concept inside the scope, or `None`.
pub fn get_concept(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: ConceptId,
) -> Result<Option<Concept>, KnowledgeError> {
    concept_in_scope(tx, scope, id)
}

/// Up to `limit` concepts of the scope, oldest first. The scope applies
/// before the limit.
pub fn list_concepts(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    limit: u32,
) -> Result<Vec<Concept>, KnowledgeError> {
    let mut out = Vec::new();
    for space in scope.spaces() {
        let mut stmt = tx.prepare(&format!(
            "SELECT {CONCEPT_COLS} FROM concept WHERE space_id = ?1 ORDER BY concept_id LIMIT ?2"
        ))?;
        let rows = stmt.query_map(params![space.to_string(), i64::from(limit)], read_concept)?;
        for raw in rows {
            out.push(decode_concept(raw?)?);
        }
    }
    out.sort_by_key(|c| c.id);
    out.truncate(limit_usize(limit));
    Ok(out)
}

/// Accepts a candidate concept, or takes a deprecated one back into use.
pub fn accept_concept(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: ConceptId,
) -> Result<Concept, KnowledgeError> {
    let concept = need_concept(tx, scope, id)?;
    if !matches!(
        concept.status,
        ConceptStatus::Candidate | ConceptStatus::Deprecated
    ) {
        return Err(KnowledgeError::Conflict(format!(
            "only a candidate or deprecated concept can be accepted; this one is {}",
            concept.status
        )));
    }
    set_status(tx, concept, ConceptStatus::Accepted)
}

/// Marks a concept as no longer in use. Its row, names, claims and relations
/// stay as they are; [`accept_concept`] takes it back into use.
pub fn deprecate_concept(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: ConceptId,
) -> Result<Concept, KnowledgeError> {
    let concept = need_concept(tx, scope, id)?;
    if !matches!(
        concept.status,
        ConceptStatus::Candidate | ConceptStatus::Accepted
    ) {
        return Err(KnowledgeError::Conflict(format!(
            "only a candidate or accepted concept can be deprecated; this one is {}",
            concept.status
        )));
    }
    set_status(tx, concept, ConceptStatus::Deprecated)
}

fn set_status(
    tx: &Tx<'_>,
    mut concept: Concept,
    status: ConceptStatus,
) -> Result<Concept, KnowledgeError> {
    tx.execute(
        "UPDATE concept SET status = ?2 WHERE concept_id = ?1",
        params![concept.id.to_string(), status.as_str()],
    )?;
    concept.status = status;
    Ok(concept)
}

/// Adds an alias, so a differently worded name finds the same concept.
pub fn add_alias(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    now: Timestamp,
    concept: ConceptId,
    alias: &str,
    language: &str,
    created_by: ActorId,
) -> Result<(), KnowledgeError> {
    let c = need_concept(tx, scope, concept)?;
    check_label("alias", alias, MAX_LABEL_CHARS)?;
    check_language(language)?;
    if c.status == ConceptStatus::Merged {
        return Err(KnowledgeError::Conflict(
            "a merged concept takes no aliases; add it to the concept it was merged into".into(),
        ));
    }
    let present: Option<i64> = tx
        .query_row(
            "SELECT 1 FROM concept_alias WHERE concept_id = ?1 AND alias = ?2 AND language = ?3",
            params![concept.to_string(), alias, language],
            |r| r.get(0),
        )
        .optional()?;
    if present.is_some() {
        return Err(KnowledgeError::AlreadyExists(format!(
            "alias \"{}\" is already on this concept",
            bounded(alias)
        )));
    }
    tx.execute(
        "INSERT INTO concept_alias (concept_id, space_id, alias, language, created_by, created_at_ms)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            concept.to_string(),
            c.space_id.to_string(),
            alias,
            language,
            created_by.to_string(),
            now.millis()
        ],
    )?;
    Ok(())
}

/// The aliases of a concept inside the scope (none for a concept outside it).
pub fn aliases(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    concept: ConceptId,
) -> Result<Vec<Alias>, KnowledgeError> {
    let Some(c) = concept_in_scope(tx, scope, concept)? else {
        return Ok(Vec::new());
    };
    let mut stmt = tx.prepare(
        "SELECT alias, language, created_by, created_at_ms FROM concept_alias
         WHERE concept_id = ?1 AND space_id = ?2 ORDER BY alias, language",
    )?;
    let rows = stmt.query_map(params![concept.to_string(), c.space_id.to_string()], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get::<_, String>(2)?, r.get(3)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (alias, language, by, at) = row?;
        out.push(Alias {
            alias,
            language,
            created_by: parse("alias author", &by)?,
            created_at: Timestamp(at),
        });
    }
    Ok(out)
}

/// Follows a merge to the concept that survives. `None` when `id` is not
/// inside the scope.
pub fn resolve_concept(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: ConceptId,
) -> Result<Option<ConceptId>, KnowledgeError> {
    Ok(merge_chain(tx, scope, id)?.last().map(|c| c.id))
}

/// The strictest class of a concept and of those it was merged into, up to
/// the one that stands for it now: a row about it is read as being about that
/// one. `None` when `id` is not inside the scope.
pub fn class_about(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: ConceptId,
) -> Result<Option<PrivacyClass>, KnowledgeError> {
    let chain = merge_chain(tx, scope, id)?;
    Ok(chain
        .into_iter()
        .map(|c| c.privacy_class)
        .reduce(PrivacyClass::combine))
}

/// The concept `id` and each it was merged into, one after the other; empty
/// when `id` is not inside the scope.
fn merge_chain(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: ConceptId,
) -> Result<Vec<Concept>, KnowledgeError> {
    let Some(mut current) = concept_in_scope(tx, scope, id)? else {
        return Ok(Vec::new());
    };
    let mut chain = Vec::new();
    // A merge can only point at a concept that is not itself merged, so a
    // chain has no fixed length but cannot loop, except in a damaged store.
    let mut seen = HashSet::from([current.id]);
    while let Some(next) = current.merged_into {
        if !seen.insert(next) {
            return Err(KnowledgeError::Corrupt("a merge chain loops".into()));
        }
        let target = concept_in_scope(tx, scope, next)?.ok_or_else(|| {
            KnowledgeError::Corrupt("a merge points at a concept that is not there".into())
        })?;
        chain.push(std::mem::replace(&mut current, target));
    }
    chain.push(current);
    Ok(chain)
}

/// Concepts whose label or alias is exactly `text`, with merged concepts
/// replaced by the concept they were merged into. Oldest first.
pub fn find_concepts(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    text: &str,
    limit: u32,
) -> Result<Vec<Concept>, KnowledgeError> {
    let mut survivors: BTreeSet<ConceptId> = BTreeSet::new();
    for space in scope.spaces() {
        let mut stmt = tx.prepare(FIND_CONCEPTS)?;
        let rows = stmt.query_map(params![space.to_string(), text], |r| r.get::<_, String>(0))?;
        for row in rows {
            let id: ConceptId = parse("concept ID", &row?)?;
            if let Some(survivor) = resolve_concept(tx, scope, id)? {
                survivors.insert(survivor);
            }
        }
    }
    let mut out = Vec::new();
    for id in survivors {
        if let Some(c) = concept_in_scope(tx, scope, id)? {
            out.push(c);
        }
    }
    out.truncate(limit_usize(limit));
    Ok(out)
}

/// Merges `from` into `into`. Both rows stay; `from` points at `into`, and
/// reads follow the pointer. [`unmerge_concept`] reverses it exactly.
pub fn merge_concepts(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    from: ConceptId,
    into: ConceptId,
) -> Result<(), KnowledgeError> {
    if from == into {
        return Err(KnowledgeError::Invalid(
            "a concept cannot be merged into itself".into(),
        ));
    }
    let source = need_concept(tx, scope, from)?;
    let target = need_concept(tx, scope, into)?;
    if source.space_id != target.space_id {
        return Err(KnowledgeError::Invalid(
            "concepts can only be merged inside one space".into(),
        ));
    }
    if source.status == ConceptStatus::Merged {
        return Err(KnowledgeError::Conflict(
            "this concept is already merged".into(),
        ));
    }
    if target.status == ConceptStatus::Merged {
        return Err(KnowledgeError::Conflict(
            "cannot merge into a concept that is itself merged; use the one it was merged into"
                .into(),
        ));
    }
    tx.execute(
        "UPDATE concept SET status = 'merged', merged_into = ?2, premerge_status = ?3
         WHERE concept_id = ?1",
        params![from.to_string(), into.to_string(), source.status.as_str()],
    )?;
    Ok(())
}

/// Undoes a merge, restoring the concept's earlier status.
pub fn unmerge_concept(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    from: ConceptId,
) -> Result<(), KnowledgeError> {
    let concept = need_concept(tx, scope, from)?;
    if concept.status != ConceptStatus::Merged {
        return Err(KnowledgeError::Conflict(
            "this concept is not merged".into(),
        ));
    }
    unmerge(tx, from)
}

pub(crate) fn unmerge(tx: &Tx<'_>, from: ConceptId) -> Result<(), KnowledgeError> {
    tx.execute(
        "UPDATE concept SET status = premerge_status, merged_into = NULL, premerge_status = NULL
         WHERE concept_id = ?1",
        params![from.to_string()],
    )?;
    Ok(())
}

// -------------------------------------------------------------- claims

const CLAIM_COLS: &str = "claim_id, space_id, text, claim_type, asserted_by, created_by, \
     origin_node, status, superseded_by, confidence_permille, confidence_by, valid_from_ms, \
     valid_to_ms, observed_at_ms, recorded_at_ms, privacy_class, deletion_unit_id";

type RawClaim = (
    (String, String, String, String, String, String),
    (Option<String>, String, Option<String>),
    (Option<i64>, Option<String>, Option<i64>, Option<i64>),
    (i64, i64, String, Option<String>),
);

fn read_claim(r: &Row<'_>) -> rikuri_storage::rusqlite::Result<RawClaim> {
    Ok((
        (
            r.get(0)?,
            r.get(1)?,
            r.get(2)?,
            r.get(3)?,
            r.get(4)?,
            r.get(5)?,
        ),
        (r.get(6)?, r.get(7)?, r.get(8)?),
        (r.get(9)?, r.get(10)?, r.get(11)?, r.get(12)?),
        (r.get(13)?, r.get(14)?, r.get(15)?, r.get(16)?),
    ))
}

fn decode_claim(tx: &Tx<'_>, raw: RawClaim) -> Result<Claim, KnowledgeError> {
    let (
        (id, space, text, kind, asserted, created),
        (origin, status, superseded),
        (conf, conf_by, from, to),
        (observed, recorded, class, unit),
    ) = raw;
    let status: ClaimStatus = parse("claim status", &status)?;
    let superseded_by: Option<ClaimId> = parse_opt("claim superseded_by", superseded)?;
    if (status == ClaimStatus::Superseded) != superseded_by.is_some() {
        return Err(KnowledgeError::Corrupt(format!(
            "claim {} has status {status} and a successor pointer that disagree",
            bounded(&id)
        )));
    }
    let mut stmt =
        tx.prepare("SELECT concept_id FROM claim_subject WHERE claim_id = ?1 ORDER BY concept_id")?;
    let rows = stmt.query_map(params![id], |r| r.get::<_, String>(0))?;
    let mut subjects = Vec::new();
    for row in rows {
        subjects.push(parse::<ConceptId>("claim subject", &row?)?);
    }
    Ok(Claim {
        id: parse("claim ID", &id)?,
        space_id: parse("claim space", &space)?,
        text,
        claim_type: parse::<ClaimType>("claim type", &kind)?,
        subjects,
        asserted_by: parse("claim author", &asserted)?,
        created_by: parse("claim recorder", &created)?,
        origin_node: origin,
        status,
        superseded_by,
        confidence_permille: permille("claim confidence", conf)?,
        confidence_by: parse_opt("claim confidence holder", conf_by)?,
        valid_from: from.map(Timestamp),
        valid_to: to.map(Timestamp),
        observed_at: Timestamp(observed),
        recorded_at: Timestamp(recorded),
        privacy_class: parse("claim privacy class", &class)?,
        deletion_unit: parse_opt::<DeletionUnitId>("claim deletion unit", unit)?,
    })
}

fn claim_in_scope(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: ClaimId,
) -> Result<Option<Claim>, KnowledgeError> {
    for space in scope.spaces() {
        let raw = tx
            .query_row(
                &format!("SELECT {CLAIM_COLS} FROM claim WHERE claim_id = ?1 AND space_id = ?2"),
                params![id.to_string(), space.to_string()],
                read_claim,
            )
            .optional()?;
        if let Some(raw) = raw {
            return decode_claim(tx, raw).map(Some);
        }
    }
    Ok(None)
}

pub(crate) fn need_claim(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: ClaimId,
) -> Result<Claim, KnowledgeError> {
    claim_in_scope(tx, scope, id)?.ok_or(KnowledgeError::NotFound { kind: "claim" })
}

/// Records a claim with its author, validity period and subjects.
pub fn create_claim(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    ids: &dyn IdSource,
    now: Timestamp,
    new: &NewClaim<'_>,
) -> Result<Claim, KnowledgeError> {
    scope.require(new.space_id)?;
    check_claim_text(new.text)?;
    check_permille("confidence", new.confidence_permille)?;
    if new.confidence_permille.is_some() != new.confidence_by.is_some() {
        return Err(KnowledgeError::Invalid(
            "a confidence needs the actor who holds it, and the actor needs a confidence".into(),
        ));
    }
    check_period("claim", new.valid_from, new.valid_to)?;
    if let Some(node) = new.origin_node {
        check_tag("origin_node", node)?;
    }
    let mut subjects: Vec<ConceptId> = Vec::new();
    for s in new.subjects {
        if !subjects.contains(s) {
            subjects.push(*s);
        }
    }
    for subject in &subjects {
        let c = need_concept(tx, scope, *subject)?;
        if c.space_id != new.space_id {
            return Err(KnowledgeError::Invalid(
                "a claim's subjects must be in the claim's space".into(),
            ));
        }
        let class = class_about(tx, scope, *subject)?.unwrap_or(c.privacy_class);
        if new.privacy_class < class {
            return Err(KnowledgeError::Invalid(format!(
                "a claim about a {class} concept cannot be {}",
                new.privacy_class
            )));
        }
    }
    let id = ClaimId::generate(ids)?;
    tx.execute(
        "INSERT INTO claim (claim_id, space_id, text, claim_type, asserted_by, created_by,
             origin_node, status, confidence_permille, confidence_by, valid_from_ms, valid_to_ms,
             observed_at_ms, recorded_at_ms, privacy_class, deletion_unit_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'active', ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        params![
            id.to_string(),
            new.space_id.to_string(),
            new.text,
            new.claim_type.as_str(),
            new.asserted_by.to_string(),
            new.created_by.to_string(),
            new.origin_node,
            new.confidence_permille.map(i64::from),
            new.confidence_by.map(|a| a.to_string()),
            new.valid_from.map(Timestamp::millis),
            new.valid_to.map(Timestamp::millis),
            new.observed_at.millis(),
            now.millis(),
            new.privacy_class.as_str(),
            new.deletion_unit.map(|u| u.to_string()),
        ],
    )?;
    for subject in &subjects {
        tx.execute(
            "INSERT INTO claim_subject (claim_id, concept_id, space_id) VALUES (?1, ?2, ?3)",
            params![
                id.to_string(),
                subject.to_string(),
                new.space_id.to_string()
            ],
        )?;
    }
    need_claim(tx, scope, id)
}

/// A claim inside the scope, or `None`.
pub fn get_claim(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: ClaimId,
) -> Result<Option<Claim>, KnowledgeError> {
    claim_in_scope(tx, scope, id)
}

/// Up to `limit` claims of the scope, oldest first; superseded claims
/// included. The scope applies before the limit.
pub fn list_claims(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    limit: u32,
) -> Result<Vec<Claim>, KnowledgeError> {
    let mut out = Vec::new();
    for space in scope.spaces() {
        let mut stmt = tx.prepare(&format!(
            "SELECT {CLAIM_COLS} FROM claim WHERE space_id = ?1 ORDER BY claim_id LIMIT ?2"
        ))?;
        let rows = stmt.query_map(params![space.to_string(), i64::from(limit)], read_claim)?;
        for raw in rows {
            out.push(decode_claim(tx, raw?)?);
        }
    }
    out.sort_by_key(|c| c.id);
    out.truncate(limit_usize(limit));
    Ok(out)
}

/// Claims about a concept, including claims about every concept merged into
/// it. Oldest first.
pub fn claims_about(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    concept: ConceptId,
    limit: u32,
) -> Result<Vec<Claim>, KnowledgeError> {
    let Some(survivor) = resolve_concept(tx, scope, concept)? else {
        return Ok(Vec::new());
    };
    let Some(c) = concept_in_scope(tx, scope, survivor)? else {
        return Ok(Vec::new());
    };
    let mut stmt = tx.prepare(&claims_about_sql())?;
    let rows = stmt.query_map(
        params![
            survivor.to_string(),
            c.space_id.to_string(),
            i64::from(limit)
        ],
        |r| r.get::<_, String>(0),
    )?;
    let mut out = Vec::new();
    for row in rows {
        let id: ClaimId = parse("claim ID", &row?)?;
        if let Some(claim) = claim_in_scope(tx, scope, id)? {
            out.push(claim);
        }
    }
    Ok(out)
}

/// Marks `old` as replaced by `new`. The old claim stays readable, unchanged.
pub fn supersede_claim(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    old: ClaimId,
    new: ClaimId,
) -> Result<(), KnowledgeError> {
    if old == new {
        return Err(KnowledgeError::Invalid(
            "a claim cannot supersede itself".into(),
        ));
    }
    let earlier = need_claim(tx, scope, old)?;
    let later = need_claim(tx, scope, new)?;
    if earlier.space_id != later.space_id {
        return Err(KnowledgeError::Invalid(
            "claims can only supersede within one space".into(),
        ));
    }
    if earlier.status == ClaimStatus::Superseded {
        return Err(KnowledgeError::Conflict(
            "this claim is already superseded".into(),
        ));
    }
    if later.status == ClaimStatus::Superseded {
        return Err(KnowledgeError::Conflict(
            "the replacement is itself superseded".into(),
        ));
    }
    tx.execute(
        "UPDATE claim SET status = 'superseded', superseded_by = ?2 WHERE claim_id = ?1",
        params![old.to_string(), new.to_string()],
    )?;
    Ok(())
}

// ----------------------------------------------------------- relations

const REL_COLS: &str = "rel_id, space_id, rel_type, from_concept_id, from_claim_id, \
     from_span_id, from_source_id, to_concept_id, to_claim_id, to_span_id, to_source_id, \
     strength_permille, origin, status, asserted_by, created_by, derived_by, reviewed_by, \
     reviewed_at_ms, valid_from_ms, valid_to_ms, created_at_ms, privacy_class, \
     deletion_unit_id, corrects";

type RawRel = (
    (String, String, String),
    (NodeColumns, NodeColumns),
    (Option<i64>, String, String, String, String),
    (Option<String>, Option<String>, Option<i64>),
    (Option<i64>, Option<i64>, i64, String, Option<String>),
    Option<String>,
);

fn read_rel(r: &Row<'_>) -> rikuri_storage::rusqlite::Result<RawRel> {
    Ok((
        (r.get(0)?, r.get(1)?, r.get(2)?),
        (read_node(r, 3)?, read_node(r, 7)?),
        (r.get(11)?, r.get(12)?, r.get(13)?, r.get(14)?, r.get(15)?),
        (r.get(16)?, r.get(17)?, r.get(18)?),
        (r.get(19)?, r.get(20)?, r.get(21)?, r.get(22)?, r.get(23)?),
        r.get(24)?,
    ))
}

fn decode_rel(raw: RawRel) -> Result<Relation, KnowledgeError> {
    let (
        (id, space, kind),
        (start, end),
        (strength, origin, status, asserted, created),
        (derived, reviewer, reviewed_at),
        (from, to, at, class, unit),
        corrects,
    ) = raw;
    let origin: RelationOrigin = parse("relation origin", &origin)?;
    if (origin == RelationOrigin::Derived) != derived.is_some() {
        return Err(KnowledgeError::Corrupt(format!(
            "relation {} has origin {origin} and a derived_by that disagree",
            bounded(&id)
        )));
    }
    Ok(Relation {
        id: parse("relation ID", &id)?,
        space_id: parse("relation space", &space)?,
        kind: parse::<RelationType>("relation type", &kind)?,
        from: node_from("relation start", start)?,
        to: node_from("relation end", end)?,
        strength_permille: permille("relation strength", strength)?,
        origin,
        status: parse::<RelationStatus>("relation status", &status)?,
        asserted_by: parse("relation author", &asserted)?,
        created_by: parse("relation recorder", &created)?,
        derived_by: derived,
        reviewed_by: parse_opt("relation reviewer", reviewer)?,
        reviewed_at: reviewed_at.map(Timestamp),
        valid_from: from.map(Timestamp),
        valid_to: to.map(Timestamp),
        created_at: Timestamp(at),
        privacy_class: parse("relation privacy class", &class)?,
        deletion_unit: parse_opt::<DeletionUnitId>("relation deletion unit", unit)?,
        corrects: parse_opt("corrected relation", corrects)?,
    })
}

fn relation_in_scope(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: RelationId,
) -> Result<Option<Relation>, KnowledgeError> {
    for space in scope.spaces() {
        let raw = tx
            .query_row(
                &format!("SELECT {REL_COLS} FROM rel WHERE rel_id = ?1 AND space_id = ?2"),
                params![id.to_string(), space.to_string()],
                read_rel,
            )
            .optional()?;
        if let Some(raw) = raw {
            return decode_rel(raw).map(Some);
        }
    }
    Ok(None)
}

/// The space of an endpoint inside the scope and the class of a relation to
/// it (for a concept, [`class_about`] it); none for
/// evidence, which is another component's: its trigger on `rel` checks both.
fn endpoint_info(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    node: Node,
) -> Result<Option<(SpaceId, PrivacyClass)>, KnowledgeError> {
    match node {
        Node::Span(_) | Node::Source(_) => Ok(None),
        Node::Concept(id) => {
            let c = need_concept(tx, scope, id)?;
            let class = class_about(tx, scope, id)?.unwrap_or(c.privacy_class);
            Ok(Some((c.space_id, class)))
        }
        Node::Claim(id) => {
            for space in scope.spaces() {
                let row: Option<String> = tx
                    .query_row(
                        "SELECT privacy_class FROM claim WHERE claim_id = ?1 AND space_id = ?2",
                        params![id.to_string(), space.to_string()],
                        |r| r.get(0),
                    )
                    .optional()?;
                if let Some(class) = row {
                    return Ok(Some((space, parse("claim privacy class", &class)?)));
                }
            }
            Err(KnowledgeError::NotFound { kind: "claim" })
        }
    }
}

fn endpoints(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    ends: [Node; 2],
) -> Result<Vec<(SpaceId, PrivacyClass)>, KnowledgeError> {
    let mut out = Vec::new();
    for node in ends {
        out.extend(endpoint_info(tx, scope, node)?);
    }
    Ok(out)
}

/// Every rule a new relation must meet before it is written.
fn validate_relation(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    new: &NewRelation<'_>,
) -> Result<(), KnowledgeError> {
    scope.require(new.space_id)?;
    if new.kind == RelationType::DecidedIn {
        return Err(KnowledgeError::Unsupported(format!(
            "{} relations need a decision as their end, and there are none yet",
            new.kind
        )));
    }
    match (new.origin, new.derived_by) {
        (RelationOrigin::Derived, None) => {
            return Err(KnowledgeError::Invalid(
                "a derived relation names the extractor or model that made it".into(),
            ));
        }
        (RelationOrigin::Derived, Some(tag)) => check_tag("derived_by", tag)?,
        (_, Some(_)) => {
            return Err(KnowledgeError::Invalid(
                "only a derived relation carries derived_by".into(),
            ));
        }
        (_, None) => {}
    }
    check_permille("strength", new.strength_permille)?;
    check_period("relation", new.valid_from, new.valid_to)?;
    let (joins, fits) = new.kind.joins(new.from, new.to);
    if !fits {
        return Err(KnowledgeError::Invalid(format!("{} {joins}", new.kind)));
    }
    if new.from == new.to {
        return Err(KnowledgeError::Invalid(
            "a relation needs two different ends".into(),
        ));
    }
    let mut floor = PrivacyClass::Normal;
    for (space, class) in endpoints(tx, scope, [new.from, new.to])? {
        if space != new.space_id {
            return Err(KnowledgeError::Invalid(
                "a relation's ends must be in the relation's space".into(),
            ));
        }
        floor = floor.combine(class);
    }
    if new.privacy_class < floor {
        return Err(KnowledgeError::Invalid(format!(
            "a relation cannot be less private ({}) than its ends ({floor})",
            new.privacy_class
        )));
    }
    Ok(())
}

type EdgeKey = (RelationType, Node, Node);

/// What makes two relations the same edge: the type and its ends, in either
/// order for a mutual type.
fn edge_key(kind: RelationType, from: Node, to: Node) -> EdgeKey {
    if kind.is_mutual() {
        (kind, from.min(to), from.max(to))
    } else {
        (kind, from, to)
    }
}

/// The stored relation for this edge, in either direction for a mutual type.
fn find_edge(
    tx: &Tx<'_>,
    space: SpaceId,
    kind: RelationType,
    from: Node,
    to: Node,
) -> Result<Option<RelationId>, KnowledgeError> {
    let mut directions = vec![(from, to)];
    if kind.is_mutual() {
        directions.push((to, from));
    }
    for (from, to) in directions {
        let (from, to) = (from.id().to_string(), to.id().to_string());
        let found: Option<String> = tx
            .query_row(
                FIND_EDGE,
                params![space.to_string(), kind.as_str(), from, to],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(id) = found {
            return parse("relation ID", &id).map(Some);
        }
    }
    Ok(None)
}

fn insert_relation(
    tx: &Tx<'_>,
    id: RelationId,
    now: Timestamp,
    new: &NewRelation<'_>,
    corrects: Option<RelationId>,
) -> Result<Relation, KnowledgeError> {
    let status = match new.origin {
        RelationOrigin::Human => RelationStatus::Accepted,
        RelationOrigin::Imported | RelationOrigin::Derived => RelationStatus::Proposed,
    };
    let [from_concept, from_claim, from_span, from_source] = node_columns(new.from);
    let [to_concept, to_claim, to_span, to_source] = node_columns(new.to);
    tx.execute(
        "INSERT INTO rel (rel_id, space_id, rel_type, from_concept_id, from_claim_id,
             from_span_id, from_source_id, to_concept_id, to_claim_id, to_span_id, to_source_id,
             strength_permille, origin, status, asserted_by, created_by, derived_by,
             valid_from_ms, valid_to_ms, created_at_ms, privacy_class, deletion_unit_id, corrects)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18,
             ?19, ?20, ?21, ?22, ?23)",
        params![
            id.to_string(),
            new.space_id.to_string(),
            new.kind.as_str(),
            from_concept,
            from_claim,
            from_span,
            from_source,
            to_concept,
            to_claim,
            to_span,
            to_source,
            new.strength_permille.map(i64::from),
            new.origin.as_str(),
            status.as_str(),
            new.asserted_by.to_string(),
            new.created_by.to_string(),
            new.derived_by,
            new.valid_from.map(Timestamp::millis),
            new.valid_to.map(Timestamp::millis),
            now.millis(),
            new.privacy_class.as_str(),
            new.deletion_unit.map(|u| u.to_string()),
            corrects.map(|r| r.to_string()),
        ],
    )?;
    Ok(Relation {
        id,
        space_id: new.space_id,
        kind: new.kind,
        from: new.from,
        to: new.to,
        strength_permille: new.strength_permille,
        origin: new.origin,
        status,
        asserted_by: new.asserted_by,
        created_by: new.created_by,
        derived_by: new.derived_by.map(str::to_owned),
        reviewed_by: None,
        reviewed_at: None,
        valid_from: new.valid_from,
        valid_to: new.valid_to,
        created_at: now,
        privacy_class: new.privacy_class,
        deletion_unit: new.deletion_unit,
        corrects,
    })
}

/// Stores a relation. A person's own relation is accepted at once; imported
/// and derived relations are proposals until a person reviews them.
pub fn add_relation(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    ids: &dyn IdSource,
    now: Timestamp,
    new: &NewRelation<'_>,
) -> Result<Relation, KnowledgeError> {
    validate_relation(tx, scope, new)?;
    if find_edge(tx, new.space_id, new.kind, new.from, new.to)?.is_some() {
        return Err(KnowledgeError::AlreadyExists(format!(
            "a {} relation between these two already exists",
            new.kind
        )));
    }
    let id = RelationId::generate(ids)?;
    insert_relation(tx, id, now, new, None)
}

/// A relation inside the scope, or `None`.
pub fn get_relation(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: RelationId,
) -> Result<Option<Relation>, KnowledgeError> {
    relation_in_scope(tx, scope, id)
}

/// Relations touching `node` in either direction, oldest first. A concept
/// stands for its whole merge: relations of every concept merged into the
/// same survivor are included, each with the ends it was written with. A
/// source stands for itself only: its passages are asked for one by one.
pub fn relations_of(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    node: Node,
    limit: u32,
) -> Result<Vec<Relation>, KnowledgeError> {
    let (spaces, id) = match node {
        Node::Concept(id) => {
            let Some(survivor) = resolve_concept(tx, scope, id)? else {
                return Ok(Vec::new());
            };
            let c = need_concept(tx, scope, survivor)?;
            (vec![c.space_id], survivor.to_string())
        }
        Node::Claim(id) => {
            let Some(c) = claim_in_scope(tx, scope, id)? else {
                return Ok(Vec::new());
            };
            (vec![c.space_id], id.to_string())
        }
        // a relation is in the space of its evidence
        Node::Span(_) | Node::Source(_) => (scope.spaces().collect(), node.id().to_string()),
    };
    let mut out = Vec::new();
    for space in spaces {
        let mut stmt = tx.prepare(&relations_of_sql(node))?;
        let rows = stmt.query_map(params![id, space.to_string(), i64::from(limit)], read_rel)?;
        for raw in rows {
            out.push(decode_rel(raw?)?);
        }
    }
    Ok(out)
}

/// Records a person's decision on a relation. A decision can be changed
/// later; the same decision twice is a conflict.
pub fn review_relation(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    now: Timestamp,
    id: RelationId,
    decision: ReviewDecision,
    reviewer: ActorId,
) -> Result<Relation, KnowledgeError> {
    let rel = need_relation(tx, scope, id)?;
    let target = match decision {
        ReviewDecision::Accept => RelationStatus::Accepted,
        ReviewDecision::Reject => RelationStatus::Rejected,
    };
    if rel.status == target {
        return Err(KnowledgeError::Conflict(format!(
            "this relation is already {target}"
        )));
    }
    if target != RelationStatus::Rejected {
        refuse_corrected(tx, id)?;
    }
    set_review(tx, now, rel, target, reviewer)
}

pub(crate) fn need_relation(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: RelationId,
) -> Result<Relation, KnowledgeError> {
    relation_in_scope(tx, scope, id)?.ok_or(KnowledgeError::NotFound { kind: "relation" })
}

fn correction(tx: &Tx<'_>, id: RelationId) -> Result<Option<RelationId>, KnowledgeError> {
    let found = tx
        .query_row(
            "SELECT rel_id FROM rel WHERE corrects = ?1",
            params![id.to_string()],
            |r| r.get(0),
        )
        .optional()?;
    parse_opt("relation ID", found)
}

fn refuse_corrected(tx: &Tx<'_>, id: RelationId) -> Result<(), KnowledgeError> {
    match correction(tx, id)? {
        None => Ok(()),
        Some(newer) => Err(KnowledgeError::Conflict(format!(
            "this relation was corrected by {newer}; use that one"
        ))),
    }
}

/// The relation that corrects `id`, if one does.
pub fn correction_of(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: RelationId,
) -> Result<Option<RelationId>, KnowledgeError> {
    need_relation(tx, scope, id)?;
    correction(tx, id)
}

/// Stores a person's version of relation `id` beside it: the same edge with
/// another strength or period, accepted. The earlier relation stays readable,
/// rejected, and is never proposed or accepted again. Returns both, as they
/// are now. A relation is corrected at most once; after that, its correction
/// is the one to correct.
pub fn correct_relation(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    ids: &dyn IdSource,
    now: Timestamp,
    id: RelationId,
    to: &Correction,
) -> Result<(Relation, Relation), KnowledgeError> {
    let old = need_relation(tx, scope, id)?;
    refuse_corrected(tx, id)?;
    if (old.strength_permille, old.valid_from, old.valid_to)
        == (to.strength_permille, to.valid_from, to.valid_to)
    {
        return Err(KnowledgeError::Invalid(
            "a correction changes the strength or the period".into(),
        ));
    }
    // an end may have been merged into a stricter concept since
    let privacy_class = endpoints(tx, scope, [old.from, old.to])?
        .into_iter()
        .fold(old.privacy_class, |class, (_, end)| class.combine(end));
    let new = NewRelation {
        space_id: old.space_id,
        kind: old.kind,
        from: old.from,
        to: old.to,
        strength_permille: to.strength_permille,
        origin: RelationOrigin::Human,
        asserted_by: to.corrected_by,
        created_by: to.corrected_by,
        derived_by: None,
        valid_from: to.valid_from,
        valid_to: to.valid_to,
        privacy_class,
        deletion_unit: to.deletion_unit,
    };
    validate_relation(tx, scope, &new)?;
    let new_id = RelationId::generate(ids)?;
    // first, because a correction may only point at a rejected relation
    let old = set_review(tx, now, old, RelationStatus::Rejected, to.corrected_by)?;
    let new = insert_relation(tx, new_id, now, &new, Some(id))?;
    Ok((old, new))
}

fn set_review(
    tx: &Tx<'_>,
    now: Timestamp,
    mut rel: Relation,
    target: RelationStatus,
    reviewer: ActorId,
) -> Result<Relation, KnowledgeError> {
    tx.execute(
        "UPDATE rel SET status = ?2, reviewed_by = ?3, reviewed_at_ms = ?4 WHERE rel_id = ?1",
        params![
            rel.id.to_string(),
            target.as_str(),
            reviewer.to_string(),
            now.millis()
        ],
    )?;
    rel.status = target;
    rel.reviewed_by = Some(reviewer);
    rel.reviewed_at = Some(now);
    Ok(rel)
}

/// Claims that an accepted `contradicts` relation sets against `claim`, from
/// either side, each with the relation. A model's unreviewed guess is not an
/// opposing view.
pub fn opposing_claims(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    claim: ClaimId,
) -> Result<Vec<Opposing>, KnowledgeError> {
    let Some(here) = claim_in_scope(tx, scope, claim)? else {
        return Ok(Vec::new());
    };
    let mut stmt = tx.prepare(&opposing_sql())?;
    let rows = stmt.query_map(
        params![claim.to_string(), here.space_id.to_string()],
        read_rel,
    )?;
    let mut out = Vec::new();
    for raw in rows {
        let relation = decode_rel(raw?)?;
        let other = if relation.from == Node::Claim(claim) {
            relation.to
        } else {
            relation.from
        };
        if let Node::Claim(other_id) = other
            && let Some(other_claim) = claim_in_scope(tx, scope, other_id)?
        {
            out.push(Opposing {
                claim: other_claim,
                relation,
            });
        }
    }
    Ok(out)
}

/// Rebuilds the derived relations that one extractor (`derived_by`) owns in
/// `space`.
///
/// Proposals for edges that have no row yet are stored as `proposed`.
/// Proposals for edges that already have a row, in any state, change
/// nothing: an accepted, corrected or rejected row stays as it is, and a
/// rejected edge is not proposed again. Unreviewed rows of the same
/// extractor that are no longer proposed are removed. Human and imported
/// rows, and any row a person has reviewed, are never touched. A corrected
/// edge is found by its first row, so it is not proposed again either.
pub fn regenerate_derived(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    ids: &dyn IdSource,
    now: Timestamp,
    space: SpaceId,
    derived_by: &str,
    proposals: &[NewRelation<'_>],
) -> Result<Regeneration, KnowledgeError> {
    scope.require(space)?;
    check_tag("derived_by", derived_by)?;
    for p in proposals {
        if p.origin != RelationOrigin::Derived {
            return Err(KnowledgeError::Invalid(
                "regeneration takes derived relations only".into(),
            ));
        }
        if p.space_id != space {
            return Err(KnowledgeError::Invalid(
                "every proposal must be in the space being regenerated".into(),
            ));
        }
        if p.derived_by != Some(derived_by) {
            return Err(KnowledgeError::Invalid(
                "every proposal must carry this run's derived_by".into(),
            ));
        }
        validate_relation(tx, scope, p)?;
    }
    let wanted: HashSet<EdgeKey> = proposals
        .iter()
        .map(|p| edge_key(p.kind, p.from, p.to))
        .collect();

    let mut report = Regeneration::default();

    // unreviewed rows of this extractor that are no longer proposed
    let stale: Vec<RelationId> = {
        let mut stmt = tx.prepare(
            "SELECT rel_id, rel_type, from_concept_id, from_claim_id, from_span_id,
                 from_source_id, to_concept_id, to_claim_id, to_span_id, to_source_id
             FROM rel
             WHERE space_id = ?1 AND origin = 'derived' AND status = 'proposed'
               AND reviewed_by IS NULL AND derived_by = ?2",
        )?;
        let rows = stmt.query_map(params![space.to_string(), derived_by], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                read_node(r, 2)?,
                read_node(r, 6)?,
            ))
        })?;
        let mut stale = Vec::new();
        for row in rows {
            let (id, kind, start, end) = row?;
            let key = edge_key(
                parse::<RelationType>("relation type", &kind)?,
                node_from("relation start", start)?,
                node_from("relation end", end)?,
            );
            if !wanted.contains(&key) {
                stale.push(parse::<RelationId>("relation ID", &id)?);
            }
        }
        stale
    };
    for id in &stale {
        tx.execute(
            "DELETE FROM rel WHERE rel_id = ?1 AND origin = 'derived' AND status = 'proposed'
               AND reviewed_by IS NULL",
            params![id.to_string()],
        )?;
        report.removed += 1;
    }

    let mut seen: HashSet<EdgeKey> = HashSet::new();
    for p in proposals {
        if !seen.insert(edge_key(p.kind, p.from, p.to)) {
            continue;
        }
        if find_edge(tx, space, p.kind, p.from, p.to)?.is_some() {
            report.kept += 1;
        } else {
            let id = RelationId::generate(ids)?;
            insert_relation(tx, id, now, p, None)?;
            report.inserted += 1;
        }
    }
    Ok(report)
}

// ----------------------------------------------------------- integrity

/// Reads every stored knowledge row, of every space, for the kernel's
/// ledger-consistency replay. It takes no scope because the replay must also
/// see rows no scope reaches; the kernel never returns what it reads here to
/// a caller. A row that does not decode is an error.
pub fn audit(tx: &Tx<'_>, mut f: impl FnMut(AuditRow)) -> Result<(), KnowledgeError> {
    let mut stmt = tx.prepare("SELECT space_id, owner_actor_id, name, created_at_ms FROM space")?;
    for raw in stmt.query_map([], decode_space)? {
        let (id, owner, name, at) = raw?;
        f(AuditRow::Space(Space {
            id: parse("space ID", &id)?,
            owner: parse("space owner", &owner)?,
            name,
            created_at: Timestamp(at),
        }));
    }
    let mut added =
        tx.prepare("SELECT created_at_ms, created_by FROM concept_alias WHERE concept_id = ?1")?;
    let mut stmt = tx.prepare(&format!("SELECT {CONCEPT_COLS} FROM concept"))?;
    for raw in stmt.query_map([], read_concept)? {
        let concept = decode_concept(raw?)?;
        let mut aliases = vec![];
        for alias in added.query_map(params![concept.id.to_string()], |r| {
            Ok((r.get(0)?, r.get::<_, String>(1)?))
        })? {
            let (at, by) = alias?;
            aliases.push((Timestamp(at), parse("alias author", &by)?));
        }
        aliases.sort();
        f(AuditRow::Concept { concept, aliases });
    }
    let mut stmt = tx.prepare(&format!("SELECT {CLAIM_COLS} FROM claim"))?;
    for raw in stmt.query_map([], read_claim)? {
        f(AuditRow::Claim(decode_claim(tx, raw?)?));
    }
    let mut stmt = tx.prepare(&format!("SELECT {REL_COLS} FROM rel"))?;
    for raw in stmt.query_map([], read_rel)? {
        f(AuditRow::Relation(decode_rel(raw?)?));
    }
    Ok(())
}

#[cfg(test)]
mod query_plans {
    use super::*;
    use rikuri_testkit::{FixtureClock, T0_TIME};

    /// At the planned size (5 million relations, ADR 0017) a query that
    /// narrows by space alone reads everything a person has. Each plan must
    /// use an index on more than the space, and scan no stored table.
    #[test]
    fn lookups_use_an_index_beyond_the_space() {
        let dir = tempfile::tempdir().unwrap();
        let store = rikuri_storage::Store::open(
            &dir.path().join("state/rikuri.db"),
            Box::new(FixtureClock::fixed(T0_TIME)),
            &[&crate::MIGRATIONS],
        )
        .unwrap();
        let ids = rikuri_testkit::FixtureIds::sequential(rikuri_testkit::T0);
        let concept = Node::Concept(ConceptId::generate(&ids).unwrap());
        let claim = Node::Claim(ClaimId::generate(&ids).unwrap());
        let span = Node::Span(rikuri_domain::SourceSpanId::generate(&ids).unwrap());
        let source = Node::Source(rikuri_domain::SourceId::generate(&ids).unwrap());
        for (sql, index) in [
            (FIND_CONCEPTS.to_owned(), "concept_by_label"),
            (FIND_CONCEPTS.to_owned(), "concept_alias_lookup"),
            (FIND_EDGE.to_owned(), "rel_one_edge"),
            (claims_about_sql(), "claim_subject_by_concept"),
            (claims_about_sql(), "concept_merged_into"),
            (relations_of_sql(concept), "rel_from_concept"),
            (relations_of_sql(concept), "rel_to_concept"),
            (relations_of_sql(concept), "concept_merged_into"),
            (relations_of_sql(claim), "rel_from_claim"),
            (relations_of_sql(claim), "rel_to_claim"),
            (relations_of_sql(span), "rel_from_span"),
            (relations_of_sql(span), "rel_to_span"),
            (relations_of_sql(source), "rel_from_source"),
            (relations_of_sql(source), "rel_to_source"),
            (opposing_sql(), "rel_from_claim"),
            (opposing_sql(), "rel_to_claim"),
            (
                crate::forget::SUPERSEDED_BY.to_owned(),
                "claim_superseded_by",
            ),
        ] {
            let plan = store
                .read(|tx| -> Result<Vec<String>, KnowledgeError> {
                    let mut stmt = tx.prepare(&format!("EXPLAIN QUERY PLAN {sql}"))?;
                    let nulls = vec![None::<String>; stmt.parameter_count()];
                    let rows = stmt
                        .query_map(rikuri_storage::rusqlite::params_from_iter(nulls), |r| {
                            r.get(3)
                        })?;
                    Ok(rows.collect::<Result<_, _>>()?)
                })
                .unwrap();
            assert!(
                plan.iter()
                    .any(|step| step.contains(index) && step.contains(" AND ")),
                "{index} is not used: {plan:#?}\n{sql}"
            );
            for step in &plan {
                assert!(!step.contains("(space_id=?)"), "{plan:#?}\n{sql}");
                for table in ["concept", "claim_subject", "claim", "rel", "c", "cs", "r"] {
                    let scan = format!("SCAN {table}");
                    assert!(
                        *step != scan && !step.starts_with(&format!("{scan} ")),
                        "{plan:#?}\n{sql}"
                    );
                }
            }
        }
    }
}
