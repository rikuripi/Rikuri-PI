//! Grants against the ledger (S01.15), in both directions: every grant is the
//! one its events say, and every grant an event created is there. The events
//! hold all of a grant but its deletion unit, so nothing else goes unseen.

use std::collections::BTreeMap;

use rikuri_domain::GrantId;
use rikuri_knowledge::{Grant, audit_grants};
use rikuri_ledger::Event;
use rikuri_storage::{StorageError, Tx};
use serde_json::{Value, json};

use crate::candidate::{differing, knowledge_failure};

/// The grants the ledger's events add up to, in the form of a stored one.
#[derive(Default)]
pub(super) struct GrantHistory {
    grants: BTreeMap<GrantId, Value>,
}

impl GrantHistory {
    /// Applies `e` if it is about a grant. An event that cannot follow the
    /// ones before it is a problem.
    pub(super) fn apply(&mut self, e: &Event, problems: &mut Vec<String>) {
        let kind = e.event_type.as_str();
        if kind.starts_with("grant.") && self.step(e).is_none() {
            problems.push(format!(
                "{kind} event {} does not follow from the events before it",
                e.event_id
            ));
        }
    }

    fn step(&mut self, e: &Event) -> Option<()> {
        let id = e.subject_ids.first()?.downcast().ok()?;
        match e.event_type.as_str() {
            "grant.created" => {
                let said = |field: &str| e.metadata.get(field);
                let grant = json!({
                    "id": id,
                    "space_id": said("space_id")?,
                    "recipient_kind": said("recipient_kind")?,
                    "recipient": said("recipient_id")?,
                    "objects": e.input_refs,
                    "uses": said("uses")?,
                    "expires_at": said("expires_at")?,
                    "created_by": e.actor_id,
                    "created_at": e.recorded_at,
                    "privacy_class": said("privacy_class")?,
                    "revoked_by": null,
                    "revoked_at": null,
                });
                self.grants.insert(id, grant).is_none().then_some(())
            }
            "grant.revoked" => {
                let grant = self.grants.get_mut(&id)?;
                if !grant["revoked_at"].is_null() {
                    return None;
                }
                grant["revoked_by"] = json!(e.actor_id);
                grant["revoked_at"] = json!(e.recorded_at);
                Some(())
            }
            _ => None,
        }
    }

    /// Compares every stored grant with the one its events add up to.
    pub(super) fn check(
        mut self,
        tx: &Tx<'_>,
        problems: &mut Vec<String>,
    ) -> Result<(), StorageError> {
        audit_grants(tx, |g: Grant| {
            let mut stored = json!(g);
            if let Value::Object(fields) = &mut stored {
                fields.remove("deletion_unit");
            }
            let id = g.id;
            match self.grants.remove(&id) {
                None => problems.push(format!("{id} exists but the ledger never created it")),
                Some(expected) if expected != stored => problems.push(format!(
                    "{id} differs from its ledger history in: {}",
                    differing(&expected, &stored)
                )),
                Some(_) => {}
            }
        })
        .map_err(knowledge_failure)?;
        for id in self.grants.keys() {
            problems.push(format!("the ledger created {id}, which does not exist"));
        }
        Ok(())
    }
}
