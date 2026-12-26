//! Forgetting a concept or a claim: what goes with it, and deleting it.
//!
//! The owner's rule (2026-12-26): a claim that is only about what is
//! forgotten goes with it; one that is about something else too stays, loses
//! its link, and is named, so that the owner can forget it as well.

use std::collections::{BTreeMap, BTreeSet};

use rikuri_domain::{AnyId, ClaimId, ConceptId, DeletionUnitId, RelationId, SpaceId};
use rikuri_storage::Tx;
use rikuri_storage::rusqlite::{ToSql, params};

use crate::ops::{
    MERGE_TREE, TOUCHING_CLAIM, TOUCHING_CONCEPT, get_claim, need_claim, need_concept,
    need_relation, parse,
};
use crate::{Claim, Concept, KnowledgeError, Relation, SpaceScope};

/// What to forget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Forget {
    /// The concept with everything merged into it, and the claims that are
    /// about nothing else.
    Concept(ConceptId),
    Claim(ClaimId),
    /// Exactly the rows in these deletion units, and the relations that
    /// cannot be without them: what was forgotten in another place, where
    /// all that went with it was already decided.
    Units(BTreeSet<DeletionUnitId>),
}

/// The rows a forget takes, and those it leaves changed, all as they are
/// before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Forgetting {
    pub space_id: SpaceId,
    /// The one asked for first.
    pub concepts: Vec<Concept>,
    pub claims: Vec<Claim>,
    pub relations: Vec<Relation>,
    /// Claims that stay, and are no longer about the concepts that go.
    pub unlinked: Vec<Claim>,
    /// Claims that stay, and had been superseded by one that goes.
    pub superseded: Vec<Claim>,
    /// Concepts that stay, and had been merged into one that goes.
    pub unmerged: Vec<Concept>,
}

impl Forgetting {
    fn nothing(space_id: SpaceId) -> Forgetting {
        Forgetting {
            space_id,
            concepts: vec![],
            claims: vec![],
            relations: vec![],
            unlinked: vec![],
            superseded: vec![],
            unmerged: vec![],
        }
    }

    /// Every row that goes, the one asked for first, with its deletion unit.
    pub fn rows(&self) -> Vec<(AnyId, Option<DeletionUnitId>)> {
        let concepts = self.concepts.iter().map(|c| (c.id.into(), c.deletion_unit));
        let claims = self.claims.iter().map(|c| (c.id.into(), c.deletion_unit));
        let relations = self.relations.iter();
        let relations = relations.map(|r| (r.id.into(), r.deletion_unit));
        concepts.chain(claims).chain(relations).collect()
    }

    /// What supersedes `claim`, one of `superseded`, afterwards: whatever had
    /// superseded the claim that goes, if that stays.
    pub fn successor(&self, claim: &Claim) -> Option<ClaimId> {
        let mut next = claim.superseded_by;
        // no more steps than claims, should a damaged store hold a loop
        for _ in &self.claims {
            match self.claims.iter().find(|c| Some(c.id) == next) {
                Some(gone) => next = gone.superseded_by,
                None => break,
            }
        }
        next
    }
}

const SUBJECT_OF: &str =
    "SELECT claim_id FROM claim_subject WHERE space_id = ?2 AND concept_id = ?1";

const MERGED_INTO: &str = "SELECT concept_id FROM concept WHERE space_id = ?2 AND merged_into = ?1
     ORDER BY concept_id";

pub(crate) const SUPERSEDED_BY: &str =
    "SELECT claim_id FROM claim WHERE space_id = ?2 AND superseded_by = ?1";

/// `sql`'s first column, as IDs.
fn ids<T>(tx: &Tx<'_>, what: &str, sql: &str, args: &[&dyn ToSql]) -> Result<Vec<T>, KnowledgeError>
where
    T: std::str::FromStr,
    T::Err: std::fmt::Display,
{
    let mut stmt = tx.prepare(sql)?;
    let rows = stmt.query_map(args, |r| r.get::<_, String>(0))?;
    rows.map(|id| parse(what, &id?)).collect()
}

/// The rows of the scope, a table each, that are in one of `units`. It reads
/// every row: there is no index of units.
struct InUnits {
    space: Option<SpaceId>,
    concepts: Vec<ConceptId>,
    claims: Vec<ClaimId>,
    relations: BTreeSet<RelationId>,
    units: BTreeSet<DeletionUnitId>,
}

fn in_units(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    units: &BTreeSet<DeletionUnitId>,
) -> Result<InUnits, KnowledgeError> {
    fn of<T>(
        tx: &Tx<'_>,
        (table, id): (&str, &str),
        space: SpaceId,
        units: &BTreeSet<DeletionUnitId>,
        found: &mut BTreeSet<DeletionUnitId>,
    ) -> Result<Vec<T>, KnowledgeError>
    where
        T: std::str::FromStr,
        T::Err: std::fmt::Display,
    {
        let mut stmt = tx.prepare(&format!(
            "SELECT {id}, deletion_unit_id FROM {table}
             WHERE space_id = ?1 AND deletion_unit_id IS NOT NULL ORDER BY {id}"
        ))?;
        let rows = stmt.query_map(params![space.to_string()], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut all = vec![];
        for row in rows {
            let (id, unit) = row?;
            let unit = parse("deletion unit", &unit)?;
            if units.contains(&unit) {
                all.push(parse(table, &id)?);
                found.insert(unit);
            }
        }
        Ok(all)
    }
    let mut all = InUnits {
        space: scope.spaces().next(),
        concepts: vec![],
        claims: vec![],
        relations: BTreeSet::new(),
        units: BTreeSet::new(),
    };
    if let (Some(space), false) = (all.space, units.is_empty()) {
        let found = &mut all.units;
        all.concepts = of(tx, ("concept", "concept_id"), space, units, found)?;
        all.claims = of(tx, ("claim", "claim_id"), space, units, found)?;
        all.relations = of(tx, ("rel", "rel_id"), space, units, found)?
            .into_iter()
            .collect();
    }
    Ok(all)
}

/// Which of `units` hold a concept, claim or relation of the scope.
pub fn units_here(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    units: &BTreeSet<DeletionUnitId>,
) -> Result<BTreeSet<DeletionUnitId>, KnowledgeError> {
    Ok(in_units(tx, scope, units)?.units)
}

/// What forgetting `what` takes and changes. Changes nothing itself.
pub fn to_forget(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    what: &Forget,
) -> Result<Forgetting, KnowledgeError> {
    let (space_id, concepts, claims, mut relations, with_claims) = match what {
        Forget::Concept(id) => {
            let space = need_concept(tx, scope, *id)?.space_id;
            // the walk goes outward, so the one asked for is first
            let tree = format!("{MERGE_TREE} SELECT cid FROM tree");
            let all = ids(
                tx,
                "concept ID",
                &tree,
                &[&id.to_string(), &space.to_string()],
            )?;
            (space, all, vec![], BTreeSet::new(), true)
        }
        Forget::Claim(id) => {
            let space = need_claim(tx, scope, *id)?.space_id;
            (space, vec![], vec![*id], BTreeSet::new(), false)
        }
        Forget::Units(units) => {
            let found = in_units(tx, scope, units)?;
            let space = found
                .space
                .ok_or(KnowledgeError::NotFound { kind: "space" })?;
            (space, found.concepts, found.claims, found.relations, false)
        }
    };
    let space = space_id.to_string();
    let mut all = Forgetting::nothing(space_id);
    let gone: BTreeSet<ConceptId> = concepts.iter().copied().collect();
    let mut gone_claims: BTreeSet<ClaimId> = claims.into_iter().collect();

    let mut about: BTreeMap<ClaimId, Claim> = BTreeMap::new();
    for id in &concepts {
        let key = id.to_string();
        all.concepts.push(need_concept(tx, scope, *id)?);
        for claim in ids(tx, "claim ID", SUBJECT_OF, &[&key, &space])? {
            about.insert(claim, need_claim(tx, scope, claim)?);
        }
        let touching = format!("WITH tree(cid) AS (SELECT ?1) {TOUCHING_CONCEPT}");
        relations.extend(ids::<RelationId>(
            tx,
            "relation ID",
            &touching,
            &[&key, &space],
        )?);
        for merged in ids(tx, "concept ID", MERGED_INTO, &[&key, &space])? {
            if !gone.contains(&merged) {
                all.unmerged.push(need_concept(tx, scope, merged)?);
            }
        }
    }
    for (id, claim) in about {
        if gone_claims.contains(&id) {
            continue;
        }
        if with_claims && claim.subjects.iter().all(|s| gone.contains(s)) {
            gone_claims.insert(id);
        } else {
            all.unlinked.push(claim);
        }
    }
    let mut superseded = BTreeSet::new();
    for id in &gone_claims {
        let key = id.to_string();
        all.claims.push(need_claim(tx, scope, *id)?);
        relations.extend(ids::<RelationId>(
            tx,
            "relation ID",
            TOUCHING_CLAIM,
            &[&key, &space],
        )?);
        superseded.extend(ids::<ClaimId>(
            tx,
            "claim ID",
            SUPERSEDED_BY,
            &[&key, &space],
        )?);
    }
    for id in superseded.difference(&gone_claims) {
        all.superseded.extend(get_claim(tx, scope, *id)?);
    }
    for id in relations {
        all.relations.push(need_relation(tx, scope, id)?);
    }
    Ok(all)
}

/// Deletes what [`to_forget`] found, in the same transaction, and mends what
/// referred to it. The caller keeps the deletion units from coming back.
pub fn forget(tx: &Tx<'_>, all: &Forgetting) -> Result<(), KnowledgeError> {
    let list = |ids: Vec<String>| format!("[\"{}\"]", ids.join("\",\""));
    let concepts = list(all.concepts.iter().map(|c| c.id.to_string()).collect());
    let claims = list(all.claims.iter().map(|c| c.id.to_string()).collect());
    let relations = list(all.relations.iter().map(|r| r.id.to_string()).collect());
    // whole chains at once: a row can refer to another that goes
    let delete = |table: &str, column: &str, ids: &str| {
        tx.execute(
            &format!("DELETE FROM {table} WHERE {column} IN (SELECT value FROM json_each(?1))"),
            params![ids],
        )
    };
    delete("rel", "rel_id", &relations)?;
    delete("claim_subject", "claim_id", &claims)?;
    for claim in &all.unlinked {
        tx.execute(
            "DELETE FROM claim_subject WHERE claim_id = ?1
                 AND concept_id IN (SELECT value FROM json_each(?2))",
            params![claim.id.to_string(), concepts],
        )?;
    }
    for claim in &all.superseded {
        let next = all.successor(claim);
        tx.execute(
            "UPDATE claim SET superseded_by = ?2, status = ?3 WHERE claim_id = ?1",
            params![
                claim.id.to_string(),
                next.map(|id| id.to_string()),
                match next {
                    Some(_) => crate::ClaimStatus::Superseded.as_str(),
                    None => crate::ClaimStatus::Active.as_str(),
                },
            ],
        )?;
    }
    for concept in &all.unmerged {
        crate::ops::unmerge(tx, concept.id)?;
    }
    delete("claim", "claim_id", &claims)?;
    delete("concept_alias", "concept_id", &concepts)?;
    delete("concept", "concept_id", &concepts)?;
    Ok(())
}
