//! Scope: which spaces a principal may read and write (ADR 0017 §2).

use std::collections::BTreeSet;

use rikuri_domain::{ActorId, SpaceId, bounded};
use rikuri_storage::Tx;

use crate::KnowledgeError;

/// The spaces a principal may read and write.
///
/// A scope can only be built from stored ownership ([`SpaceScope::for_owner`]),
/// so a caller cannot name a space that is not theirs. Every operation
/// applies it before ranking, counting or limiting. A space outside the
/// scope is indistinguishable from one that does not exist. Grants that widen
/// a scope are Stage 6 work and are not honored here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpaceScope {
    principal: ActorId,
    spaces: BTreeSet<SpaceId>,
}

impl SpaceScope {
    /// The scope of everything `owner` owns. An owner with no space gets an
    /// empty scope: every read finds nothing and every write is refused.
    pub fn for_owner(tx: &Tx<'_>, owner: ActorId) -> Result<SpaceScope, KnowledgeError> {
        let mut stmt =
            tx.prepare("SELECT space_id FROM space WHERE owner_actor_id = ?1 ORDER BY space_id")?;
        let rows = stmt.query_map([owner.to_string()], |r| r.get::<_, String>(0))?;
        let mut spaces = BTreeSet::new();
        for row in rows {
            let text = row?;
            let id = text.parse::<SpaceId>().map_err(|_| {
                KnowledgeError::Corrupt(format!("space ID \"{}\" is not valid", bounded(&text)))
            })?;
            spaces.insert(id);
        }
        Ok(SpaceScope {
            principal: owner,
            spaces,
        })
    }

    /// Whom this scope speaks for.
    pub fn principal(&self) -> ActorId {
        self.principal
    }

    /// Whether `space` is inside the scope.
    pub fn contains(&self, space: SpaceId) -> bool {
        self.spaces.contains(&space)
    }

    /// The spaces in the scope, in ID order.
    pub fn spaces(&self) -> impl Iterator<Item = SpaceId> + '_ {
        self.spaces.iter().copied()
    }

    /// Refuses a space outside the scope with the same error a missing space
    /// gets.
    pub(crate) fn require(&self, space: SpaceId) -> Result<(), KnowledgeError> {
        if self.contains(space) {
            Ok(())
        } else {
            Err(KnowledgeError::NotFound { kind: "space" })
        }
    }
}
