//! Stub scope: refuses to build. Replaced by the implementation in the next
//! commit.

use std::collections::BTreeSet;

use rikuri_domain::{ActorId, SpaceId};
use rikuri_storage::Tx;

use crate::KnowledgeError;

/// The spaces a principal may read and write. It can only be built from
/// stored ownership, so a caller cannot name a space that is not theirs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpaceScope {
    principal: ActorId,
    spaces: BTreeSet<SpaceId>,
}

impl SpaceScope {
    pub fn for_owner(_tx: &Tx<'_>, _owner: ActorId) -> Result<SpaceScope, KnowledgeError> {
        Err(KnowledgeError::Unsupported("not implemented".into()))
    }

    pub fn principal(&self) -> ActorId {
        self.principal
    }

    pub fn contains(&self, space: SpaceId) -> bool {
        self.spaces.contains(&space)
    }

    pub fn spaces(&self) -> impl Iterator<Item = SpaceId> + '_ {
        self.spaces.iter().copied()
    }
}
