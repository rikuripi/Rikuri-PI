//! Grants (S01.15, ADR 0017 §6): what is stored, what is refused by the code
//! and by the schema, and that a grant widens no scope.

use std::collections::BTreeSet;

use rikuri_domain::{
    ActorId, AnyId, ClaimId, ConceptId, DeletionUnitId, GrantId, PrivacyClass, RelationId,
    SourceId, SpaceId, TaskId, Timestamp,
};
use rikuri_knowledge::{
    self as knowledge, ClaimType, ConceptStatus, Forget, Grant, GrantUse, KnowledgeError,
    MAX_GRANT_OBJECTS, NewClaim, NewConcept, NewGrant, NewRelation, Node, RecipientKind,
    RelationOrigin, RelationType, SpaceScope,
};
use rikuri_storage::{StorageError, Store};
use rikuri_testkit::{FixtureClock, FixtureIds, T0, T0_TIME};

const NOW: Timestamp = Timestamp(1_790_000_000_000);

#[cfg(test)]
mod support {
    use super::*;

    /// One person's space, with a concept, a claim about it that is private,
    /// and a relation between the two.
    pub struct Person {
        pub id: ActorId,
        pub space: SpaceId,
        pub scope: SpaceScope,
        pub concept: ConceptId,
        pub claim: ClaimId,
        pub relation: RelationId,
    }

    pub struct World {
        pub _dir: tempfile::TempDir,
        pub store: Store,
        pub ids: FixtureIds,
        pub a: Person,
        pub b: Person,
    }

    fn person(store: &Store, ids: &FixtureIds) -> Result<Person, KnowledgeError> {
        let id = ActorId::generate(ids)?;
        store.write(|tx| {
            let space = knowledge::create_personal_space(tx, ids, NOW, id, "Personal")?.id;
            let scope = SpaceScope::for_owner(tx, id)?;
            let concept = NewConcept {
                space_id: space,
                label: "Tea",
                language: "en",
                status: ConceptStatus::Accepted,
                created_by: id,
                privacy_class: PrivacyClass::Normal,
                deletion_unit: None,
            };
            let concept = knowledge::create_concept(tx, &scope, ids, NOW, &concept)?.id;
            let claim = NewClaim {
                space_id: space,
                text: "Tea is good.",
                claim_type: ClaimType::Fact,
                subjects: &[concept],
                asserted_by: id,
                created_by: id,
                origin_node: None,
                confidence_permille: None,
                confidence_by: None,
                valid_from: None,
                valid_to: None,
                observed_at: NOW,
                privacy_class: PrivacyClass::Private,
                deletion_unit: None,
            };
            let claim = knowledge::create_claim(tx, &scope, ids, NOW, &claim)?.id;
            let relation = NewRelation {
                space_id: space,
                kind: RelationType::Uses,
                from: Node::Claim(claim),
                to: Node::Concept(concept),
                strength_permille: None,
                origin: RelationOrigin::Human,
                asserted_by: id,
                created_by: id,
                derived_by: None,
                valid_from: None,
                valid_to: None,
                privacy_class: PrivacyClass::LocalOnly,
                deletion_unit: None,
            };
            let relation = knowledge::add_relation(tx, &scope, ids, NOW, &relation)?.id;
            Ok(Person {
                id,
                space,
                scope,
                concept,
                claim,
                relation,
            })
        })
    }

    pub fn world() -> World {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(
            &dir.path().join("state/rikuri.db"),
            Box::new(FixtureClock::fixed(T0_TIME)),
            &[&knowledge::MIGRATIONS],
        )
        .unwrap();
        let ids = FixtureIds::sequential(T0);
        let (a, b) = (person(&store, &ids).unwrap(), person(&store, &ids).unwrap());
        World {
            _dir: dir,
            store,
            ids,
            a,
            b,
        }
    }

    impl World {
        /// A grant of all A has, to B, of every use and with no end.
        pub fn all_to_b(&self) -> NewGrant {
            NewGrant {
                space_id: self.a.space,
                recipient_kind: RecipientKind::Person,
                recipient: self.b.id.into(),
                objects: BTreeSet::from([
                    self.a.concept.into(),
                    self.a.claim.into(),
                    self.a.relation.into(),
                ]),
                uses: GrantUse::ALL.iter().copied().collect(),
                expires_at: None,
                created_by: self.a.id,
                privacy_class: PrivacyClass::LocalOnly,
                deletion_unit: DeletionUnitId::generate(&self.ids).unwrap(),
            }
        }
        pub fn grant(&self, new: &NewGrant) -> Result<Grant, KnowledgeError> {
            let ids = &self.ids;
            self.store
                .write(|tx| knowledge::create_grant(tx, &self.a.scope, ids, NOW, new))
        }
        pub fn list(&self, scope: &SpaceScope, after: Option<GrantId>, limit: u32) -> Vec<Grant> {
            self.store
                .read(|tx| knowledge::list_grants(tx, scope, after, limit))
                .unwrap()
        }
        pub fn revoke(&self, scope: &SpaceScope, id: GrantId) -> Result<Grant, KnowledgeError> {
            let later = Timestamp(NOW.millis() + 5);
            self.store
                .write(|tx| knowledge::revoke_grant(tx, scope, later, id, scope.principal()))
        }
        pub fn raw(&self, sql: &str) -> Result<(), StorageError> {
            self.store.write(|tx| Ok(tx.execute_batch(sql)?))
        }
        pub fn count(&self, table: &str) -> i64 {
            self.store
                .read(|tx| -> Result<i64, StorageError> {
                    let sql = format!("SELECT count(*) FROM {table}");
                    Ok(tx.query_row(&sql, [], |r| r.get(0))?)
                })
                .unwrap()
        }
    }

    pub fn ids(grants: &[Grant]) -> Vec<GrantId> {
        grants.iter().map(|g| g.id).collect()
    }
}
use support::*;

#[test]
fn a_grant_reads_back_and_is_revoked_once() {
    let w = world();
    let new = NewGrant {
        uses: BTreeSet::from([GrantUse::Read, GrantUse::History]),
        expires_at: Some(Timestamp(NOW.millis() + 1)),
        ..w.all_to_b()
    };
    let first = w.grant(&new).unwrap();
    assert_eq!(
        (
            &first.objects,
            &first.uses,
            first.expires_at,
            first.revoked_at
        ),
        (&new.objects, &new.uses, new.expires_at, None)
    );
    // each use alone, so that no two columns are mixed up
    let mut made = vec![first.clone()];
    for u in GrantUse::ALL {
        let one = NewGrant {
            uses: BTreeSet::from([*u]),
            recipient_kind: RecipientKind::ProjectSpace,
            recipient: w.b.space.into(),
            ..w.all_to_b()
        };
        made.push(w.grant(&one).unwrap());
    }
    assert_eq!(w.list(&w.a.scope, None, 99), made);
    assert_eq!(w.list(&w.a.scope, None, 2), made[..2]);
    assert_eq!(w.list(&w.a.scope, Some(made[1].id), 2), made[2..4]);
    assert_eq!(w.list(&w.a.scope, Some(made[5].id), 2), []);

    let gone = w.revoke(&w.a.scope, first.id).unwrap();
    assert_eq!(
        gone,
        Grant {
            revoked_by: Some(w.a.id),
            revoked_at: Some(Timestamp(NOW.millis() + 5)),
            ..first.clone()
        }
    );
    let one = |scope: &SpaceScope, id| w.store.read(|tx| knowledge::get_grant(tx, scope, id));
    assert_eq!(one(&w.a.scope, first.id).unwrap(), Some(gone.clone()));
    let again = w.revoke(&w.a.scope, first.id);
    assert!(
        matches!(again, Err(KnowledgeError::Conflict(_))),
        "{again:?}"
    );
    made[0] = gone;
    assert_eq!(w.list(&w.a.scope, None, 99), made, "nothing else changed");

    // the recipient sees no grant, and cannot tell one from none
    assert_eq!(w.list(&w.b.scope, None, 99), []);
    assert_eq!(one(&w.b.scope, made[1].id).unwrap(), None);
    let ghost = GrantId::generate(&w.ids).unwrap();
    for (scope, id) in [(&w.b.scope, made[1].id), (&w.a.scope, ghost)] {
        let r = w.revoke(scope, id);
        assert!(
            matches!(r, Err(KnowledgeError::NotFound { kind: "grant" })),
            "{r:?}"
        );
    }
    let mut seen = vec![];
    w.store
        .read(|tx| knowledge::audit_grants(tx, |g| seen.push(g)))
        .unwrap();
    seen.sort_by_key(|g| g.id);
    assert_eq!(seen, made);
}

/// T01.19 for scopes: A grants B all there is, and neither sees more or less.
#[test]
fn a_grant_widens_no_scope() {
    let w = world();
    let sees = |p: &Person| {
        w.store
            .read(|tx| -> Result<_, KnowledgeError> {
                let s = SpaceScope::for_owner(tx, p.id)?;
                let a = &w.a;
                Ok(format!(
                    "{s:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
                    knowledge::get_space(tx, &s, a.space)?,
                    knowledge::get_concept(tx, &s, a.concept)?,
                    knowledge::get_claim(tx, &s, a.claim)?,
                    knowledge::get_relation(tx, &s, a.relation)?,
                    knowledge::find_concepts(tx, &s, "Tea", 99)?,
                    knowledge::list_concepts(tx, &s, 99)?,
                    knowledge::list_claims(tx, &s, 99)?,
                    knowledge::claims_about(tx, &s, a.concept, 99).map_err(|e| e.to_string()),
                    knowledge::relations_of(tx, &s, Node::Claim(a.claim), 99)
                        .map_err(|e| e.to_string()),
                ))
            })
            .unwrap()
    };
    let before = [sees(&w.a), sees(&w.b)];
    let mut made = vec![];
    for (kind, recipient) in [
        (RecipientKind::Person, w.b.id.into()),
        (RecipientKind::Agent, w.b.id.into()),
        (RecipientKind::Space, w.b.space.into()),
        (RecipientKind::ProjectSpace, w.b.space.into()),
    ] {
        let new = NewGrant {
            recipient_kind: kind,
            recipient,
            ..w.all_to_b()
        };
        made.push(w.grant(&new).unwrap().id);
        assert_eq!([sees(&w.a), sees(&w.b)], before, "{kind}");
    }
    for id in made {
        w.revoke(&w.a.scope, id).unwrap();
        assert_eq!([sees(&w.a), sees(&w.b)], before);
    }
}

#[test]
fn what_cannot_stand_is_refused() {
    let w = world();
    let any = |id: &str| id.parse::<AnyId>().unwrap();
    let ulid = "01ARZ3NDEKTSV4RRFFQ69G5FA";
    let many = |n: usize| -> BTreeSet<AnyId> {
        (0..n)
            .map(|_| SourceId::generate(&w.ids).unwrap().into())
            .collect()
    };
    let new = || w.all_to_b();
    let with = |id: AnyId| BTreeSet::from([w.a.concept.into(), id]);
    let cases: Vec<(&str, NewGrant, &str)> = vec![
        (
            "a person named by a space",
            NewGrant {
                recipient: w.b.space.into(),
                ..new()
            },
            "invalid",
        ),
        (
            "a space named by a person",
            NewGrant {
                recipient_kind: RecipientKind::Space,
                ..new()
            },
            "invalid",
        ),
        (
            "a recipient of another kind",
            NewGrant {
                recipient: any(&format!("task_{ulid}V")),
                ..new()
            },
            "invalid",
        ),
        (
            "oneself",
            NewGrant {
                recipient: w.a.id.into(),
                ..new()
            },
            "invalid",
        ),
        (
            "the same space",
            NewGrant {
                recipient_kind: RecipientKind::Space,
                recipient: w.a.space.into(),
                ..new()
            },
            "invalid",
        ),
        (
            "no object",
            NewGrant {
                objects: BTreeSet::new(),
                ..new()
            },
            "invalid",
        ),
        (
            "too many objects",
            NewGrant {
                objects: many(MAX_GRANT_OBJECTS + 1),
                ..new()
            },
            "invalid",
        ),
        (
            "a task",
            NewGrant {
                objects: with(TaskId::generate(&w.ids).unwrap().into()),
                ..new()
            },
            "invalid",
        ),
        (
            "a whole space",
            NewGrant {
                objects: with(w.a.space.into()),
                ..new()
            },
            "invalid",
        ),
        (
            "no use",
            NewGrant {
                uses: BTreeSet::new(),
                ..new()
            },
            "invalid",
        ),
        (
            "over already",
            NewGrant {
                expires_at: Some(NOW),
                ..new()
            },
            "invalid",
        ),
        (
            "less private than its relation",
            NewGrant {
                privacy_class: PrivacyClass::Private,
                ..new()
            },
            "invalid",
        ),
        (
            "less private than its claim",
            NewGrant {
                objects: with(w.a.claim.into()),
                privacy_class: PrivacyClass::Normal,
                ..new()
            },
            "invalid",
        ),
        (
            "no such concept",
            NewGrant {
                objects: with(any(&format!("concept_{ulid}V"))),
                ..new()
            },
            "concept not found",
        ),
        (
            "another's concept",
            NewGrant {
                objects: with(w.b.concept.into()),
                ..new()
            },
            "concept not found",
        ),
        (
            "another's claim",
            NewGrant {
                objects: with(w.b.claim.into()),
                ..new()
            },
            "claim not found",
        ),
        (
            "another's relation",
            NewGrant {
                objects: with(w.b.relation.into()),
                ..new()
            },
            "relation not found",
        ),
        (
            "another's space",
            NewGrant {
                space_id: w.b.space,
                ..new()
            },
            "space not found",
        ),
    ];
    for (what, new, reason) in cases {
        let e = w.grant(&new).expect_err(what).to_string();
        assert!(e.contains(reason), "{what}: {e}");
    }
    assert_eq!((w.count("grant"), w.count("grant_object")), (0, 0));
    // the largest there may be, and the shortest
    let full = NewGrant {
        objects: many(MAX_GRANT_OBJECTS),
        expires_at: Some(Timestamp(NOW.millis() + 1)),
        ..new()
    };
    assert_eq!(w.grant(&full).unwrap().objects.len(), MAX_GRANT_OBJECTS);
}

/// The same rules hold for whoever writes past the code.
#[test]
fn the_schema_holds_the_rules_of_a_grant() {
    let w = world();
    let grant = w.grant(&w.all_to_b()).unwrap();
    let id = grant.id;
    let row = |set: &[(&str, &str)]| {
        let mut columns: Vec<(&str, String)> = [
            ("grant_id", "'grant_01ARZ3NDEKTSV4RRFFQ69G5FAV'"),
            ("recipient_kind", "'person'"),
            ("recipient_id", "'actor_RAW'"),
            ("may_read", "1"),
            ("may_suggest", "0"),
            ("may_see_history", "0"),
            ("may_export", "0"),
            ("may_reshare", "0"),
            ("object_count", "2"),
            ("expires_at_ms", "NULL"),
            ("created_at_ms", "1"),
            ("privacy_class", "'normal'"),
            ("deletion_unit_id", "'dunit_RAW'"),
        ]
        .map(|(c, v)| (c, v.to_owned()))
        .to_vec();
        columns.push(("space_id", format!("'{}'", w.a.space)));
        columns.push(("created_by", format!("'{}'", w.a.id)));
        for (name, value) in set {
            columns.retain(|(c, _)| c != name);
            columns.push((name, (*value).to_owned()));
        }
        let (names, values): (Vec<_>, Vec<_>) = columns.into_iter().unzip();
        format!(
            "INTO grant ({}) VALUES ({});",
            names.join(", "),
            values.join(", ")
        )
    };
    let refused = |sql: &str, reason: &str| {
        let e = w.raw(sql).expect_err(sql).to_string();
        assert!(e.contains(reason), "{sql}: {e}");
    };
    let me = format!("'{}'", w.a.id);
    let my_space = format!("'{}'", w.a.space);
    let there = format!("'{id}'");
    let unit = format!("'{}'", grant.deletion_unit);
    let check = "CHECK constraint failed";
    for (set, reason) in [
        (&[("recipient_kind", "'group'")][..], check),
        (&[("recipient_id", "'space_RAW'")], check),
        (
            &[
                ("recipient_kind", "'agent'"),
                ("recipient_id", "'space_RAW'"),
            ],
            check,
        ),
        (&[("recipient_kind", "'space'")], check),
        (&[("recipient_kind", "'project_space'")], check),
        (&[("recipient_id", &me)], check),
        (
            &[("recipient_kind", "'space'"), ("recipient_id", &my_space)],
            check,
        ),
        (&[("may_read", "0")], check),
        (&[("may_read", "2")], check),
        (&[("may_suggest", "2")], check),
        (&[("may_see_history", "2")], check),
        (&[("may_export", "2")], check),
        (&[("may_reshare", "2")], check),
        (&[("object_count", "0")], check),
        (&[("object_count", "101")], check),
        (&[("expires_at_ms", "1")], check),
        (&[("privacy_class", "'public'")], check),
        (&[("revoked_by", "'actor_RAW'")], check),
        (&[("revoked_at_ms", "1")], check),
        (&[("space_id", "'space_NONE'")], "FOREIGN KEY"),
        (&[("grant_id", &there)], "already exists"),
        (&[("deletion_unit_id", &unit)], "already exists"),
    ] {
        for insert in ["INSERT", "INSERT OR REPLACE"] {
            refused(&format!("{insert} {}", row(set)), reason);
        }
    }

    // nothing of a grant changes, whatever the column
    for table in ["grant", "grant_object"] {
        let columns = w
            .store
            .read(|tx| -> Result<Vec<(String, String)>, StorageError> {
                let mut st = tx.prepare("SELECT name, type FROM pragma_table_info(?1)")?;
                let rows = st.query_map([table], |r| Ok((r.get(0)?, r.get(1)?)))?;
                Ok(rows.collect::<Result<_, _>>()?)
            })
            .unwrap();
        for (column, kind) in columns {
            if !column.starts_with("revoked_") {
                let value = if kind == "INTEGER" { "7" } else { "'x'" };
                refused(
                    &format!("UPDATE {table} SET {column} = {value}"),
                    "immutable",
                );
            }
        }
        refused(&format!("DELETE FROM {table}"), "never deleted");
    }
    let revoke = "UPDATE grant SET revoked_by = 'actor_RAW', revoked_at_ms = 3";
    refused("UPDATE grant SET revoked_by = 'actor_RAW'", check);

    // no object is added later, or twice, or that the grant could not have
    let object = |grant: &str, object: &dyn std::fmt::Display| {
        format!(
            "INSERT INTO grant_object VALUES ('{grant}', '{object}', '{}');",
            w.a.space
        )
    };
    refused(&object(&id.to_string(), &"source_RAW"), "nothing is added");
    w.raw(&format!("INSERT {}", row(&[]))).unwrap();
    let raw = |o: &dyn std::fmt::Display| object("grant_01ARZ3NDEKTSV4RRFFQ69G5FAV", o);
    let own = "objects of its own space, no more private";
    for wrong in [
        &w.b.concept as &dyn std::fmt::Display,
        &w.b.claim,
        &w.b.relation,
        &"concept_NONE",
        &"task_RAW",
        &w.a.claim, // private, in a normal grant
        &w.a.relation,
    ] {
        refused(&raw(wrong), own);
    }
    w.raw(&raw(&w.a.concept)).unwrap();
    refused(&raw(&w.a.concept), "already names");
    let replace = raw(&w.a.concept).replace("INSERT", "INSERT OR REPLACE");
    refused(&replace, "already names");
    // half a grant is not one
    let read = || w.store.read(|tx| knowledge::audit_grants(tx, |_| {}));
    let e = read().unwrap_err();
    assert!(
        matches!(&e, KnowledgeError::Corrupt(m) if m.contains("over 2 objects but names 1")),
        "{e}"
    );

    // it can be revoked once, and that stays
    w.raw(revoke).unwrap();
    refused(revoke, "revoked once");
    refused(
        "UPDATE grant SET revoked_by = NULL, revoked_at_ms = NULL",
        "revoked once",
    );
}

/// Each class of an object against each of a grant, in the schema.
#[test]
fn a_grant_is_as_private_as_what_it_names() {
    let w = world();
    let mut n = 0;
    for object in PrivacyClass::ALL {
        let new = NewConcept {
            space_id: w.a.space,
            label: object.as_str(),
            language: "en",
            status: ConceptStatus::Accepted,
            created_by: w.a.id,
            privacy_class: *object,
            deletion_unit: None,
        };
        let concept = w
            .store
            .write(|tx| knowledge::create_concept(tx, &w.a.scope, &w.ids, NOW, &new))
            .unwrap()
            .id;
        for class in PrivacyClass::ALL {
            let fits = object.combine(*class) == *class;
            let new = NewGrant {
                objects: BTreeSet::from([concept.into()]),
                privacy_class: *class,
                ..w.all_to_b()
            };
            assert_eq!(w.grant(&new).is_ok(), fits, "{object} in {class}");
            n += 1;
            let raw = w.raw(&format!(
                "INSERT INTO grant (grant_id, space_id, recipient_kind, recipient_id, may_read,
                     may_suggest, may_see_history, may_export, may_reshare, object_count,
                     created_by, created_at_ms, privacy_class, deletion_unit_id)
                 VALUES ('grant_{n}', '{space}', 'person', 'actor_X', 1, 0, 0, 0, 0, 1,
                     '{by}', 1, '{class}', 'dunit_{n}');
                 INSERT INTO grant_object VALUES ('grant_{n}', '{concept}', '{space}');",
                space = w.a.space,
                by = w.a.id,
            ));
            assert_eq!(raw.is_ok(), fits, "{object} in {class}, past the code");
        }
    }
}

/// A grant holds nothing back: what it names is forgotten as if it were not
/// there, and it goes on naming an ID that leads nowhere.
#[test]
fn what_a_grant_names_can_still_be_forgotten() {
    let w = world();
    let grant = w.grant(&w.all_to_b()).unwrap();
    w.store
        .write(|tx| {
            let what = Forget::Concept(w.a.concept);
            let all = knowledge::to_forget(tx, &w.a.scope, &what)?;
            assert_eq!((all.claims.len(), all.relations.len()), (1, 1));
            knowledge::forget(tx, &all)
        })
        .unwrap();
    assert_eq!(w.count("concept"), 1, "the other person's");
    assert_eq!(w.list(&w.a.scope, None, 9), std::slice::from_ref(&grant));
    assert_eq!(ids(&[w.revoke(&w.a.scope, grant.id).unwrap()]), [grant.id]);
    // and it cannot be named again
    let r = w.grant(&w.all_to_b());
    assert!(matches!(r, Err(KnowledgeError::NotFound { .. })), "{r:?}");
}
