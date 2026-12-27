//! Grants (Stage Plan S01.15, ADR 0017 §6): the owner writes down whom they
//! would share something with, and takes it back. Inert: these three commands,
//! the check before the commit and the replay are all that reads a grant. No
//! scope, query, page or backup asks whether there is one.

use std::collections::BTreeSet;

use rikuri_api::command as api;
use rikuri_api::{ApiError, ErrorCode};
use rikuri_domain::{AnyId, DeletionUnitId, GrantId, Timestamp};
use rikuri_knowledge::{
    self as knowledge, Grant, GrantUse, MAX_GRANT_OBJECTS, NewGrant, Node, RecipientKind,
};
use rikuri_ledger::IdempotencyKey;
use rikuri_storage::Tx;
use serde_json::{Map, Value, json};

use super::knowledge::{
    about, listed, not_found, owner_scope, page, personal_space, source_of, strictest, word,
};
use super::{Fail, Kernel, Planned, id_failure, invalid};

/// A grant write, parsed from its request. The plan and the candidate spec
/// both start from this.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Write {
    Create {
        recipient_kind: RecipientKind,
        recipient: AnyId,
        objects: BTreeSet<AnyId>,
        uses: BTreeSet<GrantUse>,
        expires_at: Option<Timestamp>,
    },
    Revoke {
        grant: GrantId,
    },
}

pub(super) fn create(p: api::GrantCreate) -> Result<Write, Fail> {
    // "for ever" is said, never the result of leaving something out
    if p.expires_at.is_some() == p.until_revoked {
        return Err(invalid("give expires_at, or until_revoked: true".into()).into());
    }
    let objects: BTreeSet<AnyId> = p.objects.into_iter().collect();
    if objects.len() > MAX_GRANT_OBJECTS {
        // before looking any of them up
        let why = format!("a grant names at most {MAX_GRANT_OBJECTS} things");
        return Err(invalid(why).into());
    }
    let kinds = RecipientKind::ALL;
    let uses = p.uses.iter();
    Ok(Write::Create {
        recipient_kind: word("recipient_kind", &p.recipient_kind, kinds, |k| k.as_str())?,
        recipient: p.recipient,
        objects,
        uses: uses
            .map(|u| word("uses", u, GrantUse::ALL, GrantUse::as_str))
            .collect::<Result<_, _>>()?,
        expires_at: p.expires_at,
    })
}

/// What the event of a new grant records besides IDs: all there is, so the
/// replay can compare every field.
pub(crate) fn recorded(g: &Grant) -> Map<String, Value> {
    [
        ("space_id", json!(g.space_id)),
        ("recipient_kind", json!(g.recipient_kind)),
        ("recipient_id", json!(g.recipient)),
        ("uses", json!(g.uses)),
        ("expires_at", json!(g.expires_at)),
        ("privacy_class", json!(g.privacy_class)),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value))
    .collect()
}

impl Kernel {
    /// Carries out `w` in the command's transaction and says what it did.
    pub(super) fn plan_grants(
        &self,
        tx: &Tx<'_>,
        now: Timestamp,
        key: &IdempotencyKey,
        w: &Write,
    ) -> Result<Planned, Fail> {
        #[cfg(test)]
        let swapped = super::plant::swapped_grants();
        #[cfg(test)]
        let w = swapped.as_ref().unwrap_or(w);
        let (owner, scope) = owner_scope(tx)?;
        let ids = self.ids.as_ref();
        let (result, e) = match w {
            Write::Create {
                recipient_kind,
                recipient,
                objects,
                uses,
                expires_at,
            } => {
                let space_id = personal_space(&scope)?;
                // rikuri-knowledge refuses an object that is none of these
                let nodes: Vec<Node> = objects.iter().filter_map(|id| Node::of(*id)).collect();
                for node in &nodes {
                    let source = source_of(tx, &scope, *node)?;
                    if source.is_some_and(|s| s.forgotten_at.is_some()) {
                        let why = format!("{} was forgotten, so it cannot be shared", node.id());
                        return Err(ApiError::new(ErrorCode::InvalidState, why).into());
                    }
                }
                let mut privacy_class = strictest(tx, &scope, &nodes)?;
                for id in objects.iter().filter_map(|id| id.downcast().ok()) {
                    let relation = knowledge::get_relation(tx, &scope, id)?
                        .ok_or_else(|| not_found("relation"))?;
                    privacy_class = privacy_class.combine(relation.privacy_class);
                }
                let g = knowledge::create_grant(
                    tx,
                    &scope,
                    ids,
                    now,
                    &NewGrant {
                        space_id,
                        recipient_kind: *recipient_kind,
                        recipient: *recipient,
                        objects: objects.clone(),
                        uses: uses.clone(),
                        expires_at: *expires_at,
                        created_by: owner,
                        privacy_class,
                        deletion_unit: DeletionUnitId::generate(ids).map_err(id_failure)?,
                    },
                )?;
                let mut e = self.new_event("grant.created", owner, key)?;
                let objects = g.objects.iter().copied().collect();
                about(&mut e, vec![g.id.into()], objects, vec![g.id.into()]);
                e.metadata = recorded(&g);
                (
                    json!({"grant_id": g.id, "privacy_class": g.privacy_class,
                           "inert": true, "event_id": e.event_id}),
                    e,
                )
            }
            Write::Revoke { grant } => {
                let g = knowledge::revoke_grant(tx, &scope, now, *grant, owner)?;
                let mut e = self.new_event("grant.revoked", owner, key)?;
                about(&mut e, vec![g.id.into()], vec![], vec![]);
                (
                    json!({"grant_id": g.id, "revoked_at": g.revoked_at, "event_id": e.event_id}),
                    e,
                )
            }
        };
        Ok(Planned {
            result,
            events: vec![e],
        })
    }
}

/// The owner's grants, and that nothing honors them.
pub(super) fn list(tx: &Tx<'_>, p: &api::GrantList) -> Result<Value, Fail> {
    let limit = listed(p.limit)?;
    let (_, scope) = owner_scope(tx)?;
    let grants = knowledge::list_grants(tx, &scope, p.after, limit + 1)?;
    let mut answer = page("grants", grants, limit);
    answer["inert"] = json!(true);
    Ok(answer)
}
