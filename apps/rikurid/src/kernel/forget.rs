//! Forgetting a concept or a claim (Stage Plan S01.10, ADR 0014): the
//! command, and the same for what was forgotten elsewhere.
//!
//! The rows go in one transaction with their event, and each one's deletion
//! unit gets the tombstone a forgotten text gets. From there on both take one
//! path: the purge, the record in every backup folder, the restore.

use std::collections::BTreeSet;

use rikuri_api::{ApiError, ErrorCode, Request};
use rikuri_content::ContentStore;
use rikuri_domain::{AnyId, ClaimId, DeletionUnitId, EventId, Timestamp};
use rikuri_knowledge::{self as knowledge, Claim, ClaimStatus, Forget};
use rikuri_ledger::{Event, IdempotencyKey};
use rikuri_storage::Tx;
use serde_json::{Value, json};

use super::knowledge::{Write, about, not_found, owner_scope};
use super::{Applied, Asked, Fail, Kernel, Planned, client_key, projection};

pub(crate) const CONCEPT_FORGOTTEN: &str = "concept.forgotten";
pub(crate) const CLAIM_FORGOTTEN: &str = "claim.forgotten";
/// What another home or a backup folder says was forgotten.
pub(crate) const FORGOTTEN_ELSEWHERE: &str = "knowledge.forgotten";
/// The events that take concepts and claims away. Subjects: every row that
/// goes, the one asked for first. Results: their deletion units, then those of
/// the kept edits of their pages. Inputs: what stays and was changed, first
/// the claims that lost their link, as many as `unlinked` says.
pub(crate) const EVENTS: [&str; 3] = [CONCEPT_FORGOTTEN, CLAIM_FORGOTTEN, FORGOTTEN_ELSEWHERE];

/// The name in the records of a command that the socket does not have.
const ELSEWHERE: &str = "knowledge.forget";

pub(crate) fn event_of(what: &Forget) -> &'static str {
    match what {
        Forget::Concept(_) => CONCEPT_FORGOTTEN,
        Forget::Claim(_) => CLAIM_FORGOTTEN,
        Forget::Units(_) => FORGOTTEN_ELSEWHERE,
    }
}

/// The answer's own field for what was asked.
pub(crate) fn asked(what: &Forget) -> Value {
    match what {
        Forget::Concept(id) => json!({ "concept_id": id }),
        Forget::Claim(id) => json!({ "claim_id": id }),
        Forget::Units(_) => json!({}),
    }
}

impl Kernel {
    /// `concept.forget` and `claim.forget`.
    pub(super) fn forget_knowledge(&self, req: &Request, what: Forget) -> Result<Applied, Fail> {
        let key = client_key(req)?;
        self.forget_rows(req, &key, what)
    }

    /// Forgets the concepts, claims and relations in these units, which were
    /// forgotten elsewhere.
    pub(super) fn forget_units(&self, units: BTreeSet<DeletionUnitId>) -> Result<(), Fail> {
        let Some(first) = units.first() else {
            return Ok(());
        };
        // once forgotten, none of them is ever first again
        let key = super::key(&format!("elsewhere-{first}"))?;
        let request = Request::new(ELSEWHERE, json!({ "deletion_unit_ids": units }));
        self.forget_rows(&request, &key, Forget::Units(units))
            .map(|_| ())
    }

    fn forget_rows(
        &self,
        req: &Request,
        key: &IdempotencyKey,
        what: Forget,
    ) -> Result<Applied, Fail> {
        let content = self.content.for_write(false)?;
        // Only to clear the folder early. What is wrong with the request, the
        // forget itself will say; a repeated one finds nothing.
        let gone = self.store.read(|tx| {
            let found = knowledge::to_forget(tx, &owner_scope(tx)?.1, &what);
            Ok::<_, Fail>(found.map(|all| all.rows()).unwrap_or_default())
        });
        let gone = gone.unwrap_or_default().into_iter().map(|(id, _)| id);
        if let Ok(held) = self.held_about(gone.collect(), content) {
            self.forget_pages_first(&held);
        }
        let write = Write::Forget(what);
        let mut applied = self.consequential(req, key, Asked::Knowledge(&write), |tx, now| {
            self.plan_knowledge(tx, now, key, &write)
        })?;
        applied.result = self.finish_forget(applied.result, content)?;
        Ok(applied)
    }

    /// Takes the words out of the pages, and adds to the recorded answer what
    /// it could not say: what may still hold them, and what stays although it
    /// was about them too. From the event, so that a retry says it as well.
    fn finish_forget(&self, mut result: Value, content: &ContentStore) -> Result<Value, Fail> {
        let event = self.store.read(|tx| event(tx, &result));
        let Ok(event) = event else {
            // it is forgotten, but nobody can say how far
            result["erased"] = json!(false);
            return Ok(result);
        };
        let gone: BTreeSet<AnyId> = event.subject_ids.iter().copied().collect();
        let rest = self.rewrite_pages(&gone)?;
        let units = event.result_refs.iter();
        let units = units.filter_map(|u| u.downcast().ok()).collect();
        result = self.with_erased(units, &rest, result);
        let stays = self.store.read(|tx| {
            let scope = owner_scope(tx)?.1;
            let (unlinked, others) = changed(&event);
            let claims = |ids: &[AnyId]| -> Result<Vec<Claim>, Fail> {
                let mut found = vec![];
                for id in ids.iter().filter_map(|id| id.downcast::<ClaimId>().ok()) {
                    found.extend(knowledge::get_claim(tx, &scope, id)?);
                }
                Ok(found)
            };
            let mut again = claims(others)?;
            again.retain(|c| c.status == ClaimStatus::Active);
            let edits = projection::edits_naming(tx, content, &gone)?;
            Ok::<_, Fail>((claims(unlinked)?, again, edits))
        });
        match stays {
            Ok((left, again, edits)) => {
                result["claims_left"] = projection::some(&left);
                if !again.is_empty() {
                    result["claims_active_again"] = projection::some(&again);
                }
                if !edits.is_empty() {
                    result["edits_left"] = projection::some(&edits);
                }
            }
            Err(_) => result["claims_left"] = json!("not known"),
        }
        Ok(self.with_backups_behind(result))
    }

    /// Carries out a forget in the command's transaction.
    pub(super) fn plan_forget(
        &self,
        tx: &Tx<'_>,
        now: Timestamp,
        key: &IdempotencyKey,
        what: &Forget,
    ) -> Result<Planned, Fail> {
        let content = self.content.get()?;
        let (owner, scope) = owner_scope(tx)?;
        let all = knowledge::to_forget(tx, &scope, what)?;
        let rows = all.rows();
        if rows.is_empty() {
            return Err(not_found("concept, claim or relation in these units"));
        }
        let gone: BTreeSet<AnyId> = rows.iter().map(|(id, _)| *id).collect();
        let edits = projection::edits_about(tx, &gone)?;
        knowledge::forget(tx, &all)?;
        let mut units: Vec<AnyId> = vec![];
        for (id, unit) in &rows {
            // without one, no backup would know that it is not to come back
            let unit = unit.ok_or_else(|| {
                let why = format!("{id} has no deletion unit, so it cannot be forgotten for good");
                ApiError::new(ErrorCode::Internal, why)
            })?;
            content.forget(tx, now, all.space_id, unit)?;
            units.push(unit.into());
        }
        for edit in &edits {
            content.forget(tx, now, all.space_id, *edit)?;
            units.push((*edit).into());
        }
        let ids = |claims: &[Claim]| claims.iter().map(|c| c.id.into()).collect::<Vec<AnyId>>();
        let mut changed = ids(&all.unlinked);
        changed.extend(ids(&all.superseded));
        changed.extend(all.unmerged.iter().map(|c| AnyId::from(c.id)));
        let mut e = self.new_event(event_of(what), owner, key)?;
        about(
            &mut e,
            rows.iter().map(|(id, _)| *id).collect(),
            changed,
            units,
        );
        e.metadata.insert("space_id".into(), json!(all.space_id));
        e.metadata
            .insert("unlinked".into(), json!(all.unlinked.len()));
        let mut result = asked(what);
        result["forgotten_at"] = json!(now);
        result["concepts"] = json!(all.concepts.len());
        result["claims"] = json!(all.claims.len());
        result["relations"] = json!(all.relations.len());
        result["edits_forgotten"] = json!(edits.len());
        result["event_id"] = json!(e.event_id);
        Ok(Planned {
            result,
            events: vec![e],
        })
    }
}

/// The event a forget's recorded answer names.
fn event(tx: &Tx<'_>, result: &Value) -> Result<Event, Fail> {
    let id: Option<EventId> = serde_json::from_value(result["event_id"].clone()).ok();
    let event = id.map(|id| rikuri_ledger::get(tx, id)).transpose()?;
    event
        .flatten()
        .ok_or_else(|| ApiError::new(ErrorCode::Internal, "the forget's event is missing").into())
}

/// What a forget changed and left: the claims that lost their link, and the
/// rest.
pub(crate) fn changed(e: &Event) -> (&[AnyId], &[AnyId]) {
    let unlinked = e.metadata.get("unlinked").and_then(Value::as_u64);
    let unlinked = usize::try_from(unlinked.unwrap_or(0)).unwrap_or(usize::MAX);
    e.input_refs.split_at(unlinked.min(e.input_refs.len()))
}
