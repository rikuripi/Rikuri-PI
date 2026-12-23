//! The knowledge tables against the ledger (S01.14), in both directions:
//! every row is the one its events say, and every row an event created is
//! there. Problems name IDs and fields, never the owner's words.
//!
//! What the ledger does not record (a name, label, alias or claim's text, a
//! relation's strength) cannot be compared. The schema refuses an update of
//! those columns, but not a row deleted and written again with other words.

use std::collections::{BTreeMap, BTreeSet};

use rikuri_domain::{ActorId, AnyId, ConceptId, Timestamp};
use rikuri_knowledge::{AuditRow, ConceptStatus, Node, RelationStatus};
use rikuri_ledger::Event;
use rikuri_storage::{StorageError, Tx};
use serde::Serialize;

use crate::candidate::{differing, knowledge_failure};

/// A knowledge row as far as the ledger describes it.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct Known {
    space: Option<AnyId>,
    created_by: ActorId,
    created_at: Timestamp,
    /// A claim's subjects, a relation's two ends.
    made_from: Vec<AnyId>,
    #[serde(flatten)]
    now: Now,
}

/// The part of a row that later events change.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
enum Now {
    Space,
    Concept {
        status: ConceptStatus,
        merged_into: Option<ConceptId>,
        status_before_merge: Option<ConceptStatus>,
        /// When and by whom each was added, sorted.
        aliases: Vec<(Timestamp, ActorId)>,
    },
    Claim {
        superseded_by: Option<AnyId>,
    },
    Relation {
        status: RelationStatus,
        reviewed_by: Option<ActorId>,
        reviewed_at: Option<Timestamp>,
        corrects: Option<AnyId>,
    },
}

/// The knowledge rows the ledger's events add up to.
#[derive(Default)]
pub(super) struct KnowledgeHistory {
    rows: BTreeMap<AnyId, Known>,
    /// Relations that were corrected: rejected for good.
    corrected: BTreeSet<AnyId>,
}

impl KnowledgeHistory {
    /// Applies `e` if it is a knowledge event. An event that cannot follow
    /// the ones before it is a problem.
    pub(super) fn apply(&mut self, e: &Event, problems: &mut Vec<String>) {
        let kind = e.event_type.as_str();
        if !["space.", "concept.", "claim.", "relation."]
            .iter()
            .any(|p| kind.starts_with(p))
        {
            return;
        }
        if self.step(e).is_none() {
            problems.push(format!(
                "{kind} event {} does not follow from the events before it",
                e.event_id
            ));
        }
    }

    fn step(&mut self, e: &Event) -> Option<()> {
        let id = *e.subject_ids.first()?;
        let text = |field: &str| e.metadata.get(field).and_then(|v| v.as_str());
        if let Some((kind, now)) = match e.event_type.as_str() {
            "space.created" => Some(("space", Now::Space)),
            "concept.created" => Some((
                "concept",
                Now::Concept {
                    status: text("status")?.parse().ok()?,
                    merged_into: None,
                    status_before_merge: None,
                    aliases: vec![],
                },
            )),
            "claim.created" => Some((
                "claim",
                Now::Claim {
                    superseded_by: None,
                },
            )),
            "relation.created" => Some((
                "rel",
                Now::Relation {
                    status: text("status")?.parse().ok()?,
                    reviewed_by: None,
                    reviewed_at: None,
                    corrects: None,
                },
            )),
            _ => None,
        } {
            let space = match now {
                Now::Space => None,
                _ => Some(text("space_id")?.parse().ok()?),
            };
            let row = Known {
                space,
                created_by: e.actor_id,
                created_at: e.recorded_at,
                made_from: e.input_refs.clone(),
                now,
            };
            return (id.prefix() == kind && self.rows.insert(id, row).is_none()).then_some(());
        }
        if e.event_type.as_str() == "relation.corrected" {
            return self.correct(id, e);
        }
        let row = self.rows.get(&id)?;
        let next = match (e.event_type.as_str(), row.now.clone()) {
            (
                "concept.accepted",
                Now::Concept {
                    status: ConceptStatus::Candidate,
                    aliases,
                    ..
                },
            ) => Now::Concept {
                status: ConceptStatus::Accepted,
                merged_into: None,
                status_before_merge: None,
                aliases,
            },
            (
                "concept.alias_added",
                Now::Concept {
                    status,
                    merged_into: None,
                    status_before_merge,
                    mut aliases,
                },
            ) => {
                aliases.push((e.recorded_at, e.actor_id));
                aliases.sort();
                Now::Concept {
                    status,
                    merged_into: None,
                    status_before_merge,
                    aliases,
                }
            }
            (
                "concept.merged",
                Now::Concept {
                    status,
                    merged_into: None,
                    aliases,
                    ..
                },
            ) => Now::Concept {
                status: ConceptStatus::Merged,
                merged_into: Some(e.subject_ids.get(1)?.downcast().ok()?),
                status_before_merge: Some(status),
                aliases,
            },
            (
                "concept.unmerged",
                Now::Concept {
                    status_before_merge: Some(status),
                    aliases,
                    ..
                },
            ) => Now::Concept {
                status,
                merged_into: None,
                status_before_merge: None,
                aliases,
            },
            (
                "claim.superseded",
                Now::Claim {
                    superseded_by: None,
                },
            ) => Now::Claim {
                superseded_by: Some(*e.subject_ids.get(1)?),
            },
            (
                "relation.reviewed",
                Now::Relation {
                    status, corrects, ..
                },
            ) => {
                let decided = text("status")?.parse().ok()?;
                let undone = decided != RelationStatus::Rejected && self.corrected.contains(&id);
                if decided == status || undone {
                    return None;
                }
                Now::Relation {
                    status: decided,
                    reviewed_by: Some(e.actor_id),
                    reviewed_at: Some(e.recorded_at),
                    corrects,
                }
            }
            _ => return None,
        };
        self.rows.get_mut(&id)?.now = next;
        Some(())
    }

    /// The relation `id` is crossed out and the event's second subject, a new
    /// one of the same edge, stands beside it.
    fn correct(&mut self, id: AnyId, e: &Event) -> Option<()> {
        let new = *e.subject_ids.get(1)?;
        if new.prefix() != "rel" || self.rows.contains_key(&new) {
            return None;
        }
        let old = self.rows.get_mut(&id)?;
        let Now::Relation {
            status,
            reviewed_by,
            reviewed_at,
            ..
        } = &mut old.now
        else {
            return None;
        };
        if !self.corrected.insert(id) {
            return None;
        }
        *status = RelationStatus::Rejected;
        *reviewed_by = Some(e.actor_id);
        *reviewed_at = Some(e.recorded_at);
        let row = Known {
            created_by: e.actor_id,
            created_at: e.recorded_at,
            now: Now::Relation {
                status: RelationStatus::Accepted,
                reviewed_by: None,
                reviewed_at: None,
                corrects: Some(id),
            },
            ..old.clone()
        };
        self.rows.insert(new, row);
        Some(())
    }

    /// Compares every stored row with the row its events add up to.
    pub(super) fn check(
        mut self,
        tx: &Tx<'_>,
        problems: &mut Vec<String>,
    ) -> Result<(), StorageError> {
        rikuri_knowledge::audit(tx, |stored| {
            let (id, stored) = known(stored);
            match self.rows.remove(&id) {
                None => problems.push(format!("{id} exists but the ledger never created it")),
                Some(expected) if expected != stored => problems.push(format!(
                    "{id} differs from its ledger history in: {}",
                    differing(&expected, &stored)
                )),
                Some(_) => {}
            }
        })
        .map_err(knowledge_failure)?;
        for id in self.rows.keys() {
            problems.push(format!("the ledger created {id}, which does not exist"));
        }
        Ok(())
    }
}

fn known(row: AuditRow) -> (AnyId, Known) {
    match row {
        AuditRow::Space(s) => (
            s.id.into(),
            Known {
                space: None,
                created_by: s.owner,
                created_at: s.created_at,
                made_from: vec![],
                now: Now::Space,
            },
        ),
        AuditRow::Concept {
            concept: c,
            aliases,
        } => (
            c.id.into(),
            Known {
                space: Some(c.space_id.into()),
                created_by: c.created_by,
                created_at: c.created_at,
                made_from: vec![],
                now: Now::Concept {
                    status: c.status,
                    merged_into: c.merged_into,
                    status_before_merge: c.status_before_merge,
                    aliases,
                },
            },
        ),
        AuditRow::Claim(c) => (
            c.id.into(),
            Known {
                space: Some(c.space_id.into()),
                created_by: c.created_by,
                created_at: c.recorded_at,
                made_from: c.subjects.into_iter().map(AnyId::from).collect(),
                now: Now::Claim {
                    superseded_by: c.superseded_by.map(AnyId::from),
                },
            },
        ),
        AuditRow::Relation(r) => {
            let end = |n: Node| match n {
                Node::Concept(id) => AnyId::from(id),
                Node::Claim(id) => AnyId::from(id),
            };
            (
                r.id.into(),
                Known {
                    space: Some(r.space_id.into()),
                    created_by: r.created_by,
                    created_at: r.created_at,
                    made_from: vec![end(r.from), end(r.to)],
                    now: Now::Relation {
                        status: r.status,
                        reviewed_by: r.reviewed_by,
                        reviewed_at: r.reviewed_at,
                        corrects: r.corrects.map(AnyId::from),
                    },
                },
            )
        }
    }
}
