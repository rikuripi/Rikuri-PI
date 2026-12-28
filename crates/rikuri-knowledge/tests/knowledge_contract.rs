//! T01.17 and T01.18 for the first slice of S01.14 (ADR 0017): scope
//! isolation, reversible merge, supersession, opposing views, regeneration
//! that keeps human decisions, immutable identity, validation, privacy
//! inheritance and atomicity.

use proptest::prelude::*;
use rikuri_domain::{
    ActorId, ClaimId, ConceptId, DeletionUnitId, PrivacyClass, RelationId, SourceId, SourceSpanId,
    SpaceId, Timestamp,
};
use rikuri_knowledge::{
    ClaimStatus, ClaimType, ConceptStatus, KnowledgeError, MAX_LABEL_CHARS, NewClaim, NewConcept,
    NewRelation, Node, RelationOrigin, RelationStatus, RelationType, ReviewDecision, SpaceScope,
};
use rikuri_storage::{Store, rusqlite};
use rikuri_testkit::{FixtureClock, FixtureIds, T0, T0_TIME};

/// Fixtures and helpers. A `cfg(test)` module, so clippy's
/// allow-unwrap-in-tests applies to them as to the tests themselves.
#[cfg(test)]
mod support {
    use super::*;

    pub type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

    pub struct World {
        pub _dir: tempfile::TempDir,
        pub store: Store,
        pub ids: FixtureIds,
        pub a: ActorId,
        pub b: ActorId,
        pub space_a: SpaceId,
        pub space_b: SpaceId,
    }

    pub fn open(dir: &tempfile::TempDir) -> TestResult<Store> {
        Ok(Store::open(
            &dir.path().join("state/rikuri.db"),
            Box::new(FixtureClock::fixed(T0_TIME)),
            &[&rikuri_knowledge::MIGRATIONS],
        )?)
    }

    pub fn world() -> TestResult<World> {
        let dir = tempfile::tempdir()?;
        let store = open(&dir)?;
        let ids = FixtureIds::sequential(T0);
        let a = ActorId::generate(&ids)?;
        let b = ActorId::generate(&ids)?;
        let (space_a, space_b) = store.write(|tx| -> Result<_, KnowledgeError> {
            let sa = rikuri_knowledge::create_personal_space(tx, &ids, now(), a, "A personal")?;
            let sb = rikuri_knowledge::create_personal_space(tx, &ids, now(), b, "B personal")?;
            Ok((sa.id, sb.id))
        })?;
        Ok(World {
            _dir: dir,
            store,
            ids,
            a,
            b,
            space_a,
            space_b,
        })
    }

    pub fn now() -> Timestamp {
        Timestamp(1_790_000_000_000)
    }

    pub fn scope_of(w: &World, owner: ActorId) -> SpaceScope {
        w.store.read(|tx| SpaceScope::for_owner(tx, owner)).unwrap()
    }

    pub fn new_concept<'a>(space: SpaceId, label: &'a str, by: ActorId) -> NewConcept<'a> {
        NewConcept {
            space_id: space,
            label,
            language: "en",
            status: ConceptStatus::Accepted,
            created_by: by,
            privacy_class: PrivacyClass::Normal,
            deletion_unit: None,
        }
    }

    pub fn concept(
        w: &World,
        scope: &SpaceScope,
        space: SpaceId,
        label: &str,
        by: ActorId,
    ) -> rikuri_knowledge::Concept {
        w.store
            .write(|tx| {
                rikuri_knowledge::create_concept(
                    tx,
                    scope,
                    &w.ids,
                    now(),
                    &new_concept(space, label, by),
                )
            })
            .unwrap()
    }

    pub fn new_claim<'a>(
        space: SpaceId,
        text: &'a str,
        subjects: &'a [ConceptId],
        by: ActorId,
    ) -> NewClaim<'a> {
        NewClaim {
            space_id: space,
            text,
            claim_type: ClaimType::Fact,
            subjects,
            asserted_by: by,
            created_by: by,
            origin_node: None,
            confidence_permille: None,
            confidence_by: None,
            valid_from: None,
            valid_to: None,
            observed_at: now(),
            privacy_class: PrivacyClass::Normal,
            deletion_unit: None,
        }
    }

    pub fn claim(
        w: &World,
        scope: &SpaceScope,
        space: SpaceId,
        text: &str,
        by: ActorId,
    ) -> rikuri_knowledge::Claim {
        w.store
            .write(|tx| {
                rikuri_knowledge::create_claim(
                    tx,
                    scope,
                    &w.ids,
                    now(),
                    &new_claim(space, text, &[], by),
                )
            })
            .unwrap()
    }

    pub fn new_rel(
        space: SpaceId,
        kind: RelationType,
        from: Node,
        to: Node,
        origin: RelationOrigin,
        by: ActorId,
    ) -> NewRelation<'static> {
        NewRelation {
            space_id: space,
            kind,
            from,
            to,
            strength_permille: None,
            origin,
            asserted_by: by,
            created_by: by,
            derived_by: (origin == RelationOrigin::Derived).then_some("extractor-v1"),
            valid_from: None,
            valid_to: None,
            privacy_class: PrivacyClass::Normal,
            deletion_unit: None,
        }
    }

    pub fn relate(
        w: &World,
        scope: &SpaceScope,
        new: &NewRelation<'_>,
    ) -> Result<rikuri_knowledge::Relation, KnowledgeError> {
        w.store
            .write(|tx| rikuri_knowledge::add_relation(tx, scope, &w.ids, now(), new))
    }

    pub fn count(w: &World, table: &str) -> i64 {
        w.store
            .read(|tx| -> Result<i64, KnowledgeError> {
                Ok(tx.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))?)
            })
            .unwrap()
    }

    pub fn raw(w: &World, sql: &str) -> Result<usize, KnowledgeError> {
        w.store
            .write(|tx| -> Result<usize, KnowledgeError> { Ok(tx.execute(sql, [])?) })
    }

    pub fn is_not_found<T: std::fmt::Debug>(r: Result<T, KnowledgeError>) -> bool {
        matches!(r, Err(KnowledgeError::NotFound { .. }))
    }

    /// A raw `INSERT INTO rel` with sound defaults; `set` replaces or adds
    /// columns (values are SQL literals), so each test case differs from the
    /// control row by exactly one defect.
    pub fn rel_insert(
        w: &World,
        id: &str,
        from: ClaimId,
        to: ClaimId,
        set: &[(&str, String)],
    ) -> String {
        let mut cols: Vec<(String, String)> = vec![
            ("rel_id".into(), format!("'{id}'")),
            ("space_id".into(), format!("'{}'", w.space_a)),
            ("rel_type".into(), "'related_to'".into()),
            ("from_claim_id".into(), format!("'{from}'")),
            ("to_claim_id".into(), format!("'{to}'")),
            ("origin".into(), "'human'".into()),
            ("status".into(), "'accepted'".into()),
            ("asserted_by".into(), format!("'{}'", w.a)),
            ("created_by".into(), format!("'{}'", w.a)),
            ("created_at_ms".into(), "1".into()),
            ("privacy_class".into(), "'normal'".into()),
        ];
        merge_columns(&mut cols, set);
        insert_sql("rel", &cols)
    }

    /// A raw `INSERT INTO claim`, built the same way.
    pub fn claim_insert(w: &World, id: &str, set: &[(&str, String)]) -> String {
        let mut cols: Vec<(String, String)> = vec![
            ("claim_id".into(), format!("'{id}'")),
            ("space_id".into(), format!("'{}'", w.space_a)),
            ("text".into(), "'raw claim'".into()),
            ("claim_type".into(), "'fact'".into()),
            ("asserted_by".into(), format!("'{}'", w.a)),
            ("created_by".into(), format!("'{}'", w.a)),
            ("status".into(), "'active'".into()),
            ("observed_at_ms".into(), "1".into()),
            ("recorded_at_ms".into(), "1".into()),
            ("privacy_class".into(), "'normal'".into()),
        ];
        merge_columns(&mut cols, set);
        insert_sql("claim", &cols)
    }

    /// A table's columns: name and declared type.
    pub fn columns(
        tx: &rikuri_storage::Tx<'_>,
        table: &str,
    ) -> Result<Vec<(String, String)>, KnowledgeError> {
        let mut stmt = tx.prepare("SELECT name, type FROM pragma_table_info(?1) ORDER BY cid")?;
        let rows = stmt.query_map([table], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Replaces or adds columns of a row under construction.
    pub fn override_columns<'a>(cols: &mut Vec<(&'a str, String)>, set: &[(&'a str, String)]) {
        for (name, value) in set {
            match cols.iter_mut().find(|(c, _)| c == name) {
                Some(slot) => slot.1.clone_from(value),
                None => cols.push((name, value.clone())),
            }
        }
    }

    /// `INSERT INTO table` with these columns; values are SQL literals.
    pub fn insert_row(table: &str, cols: &[(&str, String)]) -> String {
        let owned: Vec<(String, String)> = cols
            .iter()
            .map(|(n, v)| ((*n).to_string(), v.clone()))
            .collect();
        insert_sql(table, &owned)
    }

    fn merge_columns(cols: &mut Vec<(String, String)>, set: &[(&str, String)]) {
        for (name, value) in set {
            match cols.iter_mut().find(|(c, _)| c == name) {
                Some(slot) => slot.1.clone_from(value),
                None => cols.push(((*name).to_string(), value.clone())),
            }
        }
    }

    fn insert_sql(table: &str, cols: &[(String, String)]) -> String {
        let names: Vec<&str> = cols.iter().map(|(n, _)| n.as_str()).collect();
        let values: Vec<&str> = cols.iter().map(|(_, v)| v.as_str()).collect();
        format!(
            "INSERT INTO {table} ({}) VALUES ({})",
            names.join(", "),
            values.join(", ")
        )
    }
}

use support::*;

// ---------------------------------------------------------------- spaces

#[test]
fn a_scope_covers_only_the_spaces_the_owner_owns() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    assert_eq!(sa.principal(), w.a);
    assert!(sa.contains(w.space_a));
    assert!(!sa.contains(w.space_b));
    assert_eq!(sa.spaces().collect::<Vec<_>>(), vec![w.space_a]);

    // an owner with no space gets an empty scope, not an error
    let stranger = ActorId::generate(&w.ids).unwrap();
    let none = scope_of(&w, stranger);
    assert_eq!(none.spaces().count(), 0);
    assert!(
        w.store
            .read(|tx| rikuri_knowledge::list_concepts(tx, &none, 100))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn one_personal_space_per_owner() {
    let w = world().unwrap();
    let again = w
        .store
        .write(|tx| rikuri_knowledge::create_personal_space(tx, &w.ids, now(), w.a, "second"));
    assert!(
        matches!(again, Err(KnowledgeError::AlreadyExists(_))),
        "{again:?}"
    );
    assert_eq!(count(&w, "space"), 2);
}

#[test]
fn space_names_are_validated_and_spaces_are_read_through_scope() {
    let w = world().unwrap();
    let who = ActorId::generate(&w.ids).unwrap();
    let bad = w
        .store
        .write(|tx| rikuri_knowledge::create_personal_space(tx, &w.ids, now(), who, ""));
    assert!(matches!(bad, Err(KnowledgeError::Invalid(_))), "{bad:?}");
    let sa = scope_of(&w, w.a);
    let mine = w
        .store
        .read(|tx| rikuri_knowledge::get_space(tx, &sa, w.space_a))
        .unwrap();
    assert_eq!(
        mine.map(|s| (s.owner, s.name)),
        Some((w.a, "A personal".to_string()))
    );
    let theirs = w
        .store
        .read(|tx| rikuri_knowledge::get_space(tx, &sa, w.space_b))
        .unwrap();
    assert!(theirs.is_none());
}

// ----------------------------------------------- T01.17 scope isolation

#[test]
fn reads_never_cross_spaces_even_with_the_same_label_and_a_huge_limit() {
    let w = world().unwrap();
    let (sa, sb) = (scope_of(&w, w.a), scope_of(&w, w.b));
    let ca = concept(&w, &sa, w.space_a, "FlashAttention", w.a);
    let cb = concept(&w, &sb, w.space_b, "FlashAttention", w.b);
    let _only_b = concept(&w, &sb, w.space_b, "Secret topic of B", w.b);
    let ka = claim(&w, &sa, w.space_a, "A says x", w.a);
    let kb = claim(&w, &sb, w.space_b, "B says y", w.b);

    // by ID
    assert!(
        w.store
            .read(|tx| rikuri_knowledge::get_concept(tx, &sa, cb.id))
            .unwrap()
            .is_none()
    );
    assert!(
        w.store
            .read(|tx| rikuri_knowledge::get_claim(tx, &sa, kb.id))
            .unwrap()
            .is_none()
    );
    // by list, with a limit far above the content
    let listed = w
        .store
        .read(|tx| rikuri_knowledge::list_concepts(tx, &sa, u32::MAX))
        .unwrap();
    assert_eq!(listed.iter().map(|c| c.id).collect::<Vec<_>>(), vec![ca.id]);
    let claims = w
        .store
        .read(|tx| rikuri_knowledge::list_claims(tx, &sa, u32::MAX))
        .unwrap();
    assert_eq!(claims.iter().map(|c| c.id).collect::<Vec<_>>(), vec![ka.id]);
    // by text: both spaces hold "FlashAttention", each scope finds its own
    let found = w
        .store
        .read(|tx| rikuri_knowledge::find_concepts(tx, &sa, "FlashAttention", 100))
        .unwrap();
    assert_eq!(found.iter().map(|c| c.id).collect::<Vec<_>>(), vec![ca.id]);
    let none = w
        .store
        .read(|tx| rikuri_knowledge::find_concepts(tx, &sa, "Secret topic of B", 100))
        .unwrap();
    assert!(none.is_empty());
    // the same lookups from B see B's rows only
    let found_b = w
        .store
        .read(|tx| rikuri_knowledge::find_concepts(tx, &sb, "FlashAttention", 100))
        .unwrap();
    assert_eq!(
        found_b.iter().map(|c| c.id).collect::<Vec<_>>(),
        vec![cb.id]
    );
}

#[test]
fn a_space_outside_the_scope_looks_exactly_like_a_missing_one() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let ghost = SpaceId::generate(&w.ids).unwrap();
    // writing into B's space, and into a space that does not exist
    let into_b = w.store.write(|tx| {
        rikuri_knowledge::create_concept(tx, &sa, &w.ids, now(), &new_concept(w.space_b, "x", w.a))
    });
    let into_ghost = w.store.write(|tx| {
        rikuri_knowledge::create_concept(tx, &sa, &w.ids, now(), &new_concept(ghost, "x", w.a))
    });
    assert!(
        matches!(&into_b, Err(KnowledgeError::NotFound { .. })),
        "{into_b:?}"
    );
    assert!(
        matches!(&into_ghost, Err(KnowledgeError::NotFound { .. })),
        "{into_ghost:?}"
    );
    assert_eq!(
        format!("{}", into_b.unwrap_err()),
        format!("{}", into_ghost.unwrap_err()),
        "the refusal must not reveal which case it is"
    );
    // nothing was written
    assert_eq!(count(&w, "concept"), 0);
}

#[test]
fn relations_claims_and_opposition_are_scoped_too() {
    let w = world().unwrap();
    let (sa, sb) = (scope_of(&w, w.a), scope_of(&w, w.b));
    let b1 = claim(&w, &sb, w.space_b, "B one", w.b);
    let b2 = claim(&w, &sb, w.space_b, "B two", w.b);
    let rb = relate(
        &w,
        &sb,
        &new_rel(
            w.space_b,
            RelationType::Contradicts,
            Node::Claim(b1.id),
            Node::Claim(b2.id),
            RelationOrigin::Human,
            w.b,
        ),
    )
    .unwrap();
    assert!(
        w.store
            .read(|tx| rikuri_knowledge::get_relation(tx, &sa, rb.id))
            .unwrap()
            .is_none()
    );
    assert!(
        w.store
            .read(|tx| rikuri_knowledge::relations_of(tx, &sa, Node::Claim(b1.id), 100))
            .unwrap()
            .is_empty()
    );
    assert!(
        w.store
            .read(|tx| rikuri_knowledge::opposing_claims(tx, &sa, b1.id))
            .unwrap()
            .is_empty()
    );
    // and B still sees its own
    assert_eq!(
        w.store
            .read(|tx| rikuri_knowledge::opposing_claims(tx, &sb, b1.id))
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn a_relation_cannot_join_two_spaces() {
    let w = world().unwrap();
    let (sa, sb) = (scope_of(&w, w.a), scope_of(&w, w.b));
    let ka = claim(&w, &sa, w.space_a, "A", w.a);
    let kb = claim(&w, &sb, w.space_b, "B", w.b);
    // through the API: A cannot even see B's claim
    let r = relate(
        &w,
        &sa,
        &new_rel(
            w.space_a,
            RelationType::Supports,
            Node::Claim(ka.id),
            Node::Claim(kb.id),
            RelationOrigin::Human,
            w.a,
        ),
    );
    assert!(is_not_found(r.map(|_| ())));
    // and through SQL: the schema refuses a row whose endpoints live elsewhere
    let sql = format!(
        "INSERT INTO rel (rel_id, space_id, rel_type, from_claim_id, to_claim_id, origin, status, \
         asserted_by, created_by, created_at_ms, privacy_class) VALUES ('rel_X', '{}', 'supports', '{}', '{}', \
         'human', 'accepted', '{}', '{}', 1, 'normal')",
        w.space_a, ka.id, kb.id, w.a, w.a
    );
    assert!(
        raw(&w, &sql).is_err(),
        "the schema must refuse a cross-space edge"
    );
    assert_eq!(count(&w, "rel"), 0);
}

#[test]
fn claims_about_a_foreign_concept_are_refused_atomically() {
    let w = world().unwrap();
    let (sa, sb) = (scope_of(&w, w.a), scope_of(&w, w.b));
    let cb = concept(&w, &sb, w.space_b, "B topic", w.b);
    let before = count(&w, "claim");
    let r = w.store.write(|tx| {
        rikuri_knowledge::create_claim(
            tx,
            &sa,
            &w.ids,
            now(),
            &new_claim(w.space_a, "A about B's topic", &[cb.id], w.a),
        )
    });
    assert!(is_not_found(r.map(|_| ())));
    assert_eq!(
        count(&w, "claim"),
        before,
        "a refused claim leaves nothing behind"
    );
    assert_eq!(count(&w, "claim_subject"), 0);
}

// ------------------------------------------------ T01.18 concepts, merge

#[test]
fn aliases_find_the_concept_and_belong_to_its_space() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let c = concept(&w, &sa, w.space_a, "FlashAttention", w.a);
    for alias in ["FA ideas", "Flash Attention notes"] {
        w.store
            .write(|tx| rikuri_knowledge::add_alias(tx, &sa, now(), c.id, alias, "en", w.a))
            .unwrap();
    }
    let al = w
        .store
        .read(|tx| rikuri_knowledge::aliases(tx, &sa, c.id))
        .unwrap();
    assert_eq!(
        al.iter().map(|a| a.alias.as_str()).collect::<Vec<_>>(),
        vec!["FA ideas", "Flash Attention notes"]
    );
    assert!(
        al.iter()
            .all(|a| (a.created_by, a.created_at) == (w.a, now()))
    );
    let hit = w
        .store
        .read(|tx| rikuri_knowledge::find_concepts(tx, &sa, "FA ideas", 10))
        .unwrap();
    assert_eq!(hit.iter().map(|c| c.id).collect::<Vec<_>>(), vec![c.id]);
    // an alias twice is refused, not duplicated
    let dup = w
        .store
        .write(|tx| rikuri_knowledge::add_alias(tx, &sa, now(), c.id, "FA ideas", "en", w.a));
    assert!(
        matches!(dup, Err(KnowledgeError::AlreadyExists(_))),
        "{dup:?}"
    );
    // another owner cannot alias it
    let sb = scope_of(&w, w.b);
    let foreign = w
        .store
        .write(|tx| rikuri_knowledge::add_alias(tx, &sb, now(), c.id, "mine", "en", w.b));
    assert!(is_not_found(foreign));
}

#[test]
fn merge_is_reversible_redirects_and_deletes_nothing() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let main = concept(&w, &sa, w.space_a, "FlashAttention", w.a);
    let dup = concept(&w, &sa, w.space_a, "Flash Attention (notes)", w.a);
    w.store
        .write(|tx| rikuri_knowledge::add_alias(tx, &sa, now(), dup.id, "FA2", "en", w.a))
        .unwrap();
    let about_dup = w
        .store
        .write(|tx| {
            rikuri_knowledge::create_claim(
                tx,
                &sa,
                &w.ids,
                now(),
                &new_claim(w.space_a, "FA is IO-aware", &[dup.id], w.a),
            )
        })
        .unwrap();
    let rows_before = (
        count(&w, "concept"),
        count(&w, "concept_alias"),
        count(&w, "claim"),
    );

    w.store
        .write(|tx| rikuri_knowledge::merge_concepts(tx, &sa, dup.id, main.id))
        .unwrap();

    // no row deleted
    assert_eq!(
        rows_before,
        (
            count(&w, "concept"),
            count(&w, "concept_alias"),
            count(&w, "claim")
        )
    );
    let merged = w
        .store
        .read(|tx| rikuri_knowledge::get_concept(tx, &sa, dup.id))
        .unwrap()
        .unwrap();
    assert_eq!(merged.status, ConceptStatus::Merged);
    assert_eq!(merged.merged_into, Some(main.id));
    // references redirect
    assert_eq!(
        w.store
            .read(|tx| rikuri_knowledge::resolve_concept(tx, &sa, dup.id))
            .unwrap(),
        Some(main.id)
    );
    assert_eq!(
        w.store
            .read(|tx| rikuri_knowledge::resolve_concept(tx, &sa, main.id))
            .unwrap(),
        Some(main.id)
    );
    // a search by the merged concept's alias lands on the survivor
    let by_alias = w
        .store
        .read(|tx| rikuri_knowledge::find_concepts(tx, &sa, "FA2", 10))
        .unwrap();
    assert_eq!(
        by_alias.iter().map(|c| c.id).collect::<Vec<_>>(),
        vec![main.id]
    );
    // and claims about the merged concept are claims about the survivor
    let about_main = w
        .store
        .read(|tx| rikuri_knowledge::claims_about(tx, &sa, main.id, 10))
        .unwrap();
    assert_eq!(
        about_main.iter().map(|c| c.id).collect::<Vec<_>>(),
        vec![about_dup.id]
    );

    // reversal restores the exact previous state
    w.store
        .write(|tx| rikuri_knowledge::unmerge_concept(tx, &sa, dup.id))
        .unwrap();
    let back = w
        .store
        .read(|tx| rikuri_knowledge::get_concept(tx, &sa, dup.id))
        .unwrap()
        .unwrap();
    assert_eq!(back.status, ConceptStatus::Accepted);
    assert_eq!(back.merged_into, None);
    assert_eq!(
        w.store
            .read(|tx| rikuri_knowledge::resolve_concept(tx, &sa, dup.id))
            .unwrap(),
        Some(dup.id)
    );
    assert!(
        w.store
            .read(|tx| rikuri_knowledge::claims_about(tx, &sa, main.id, 10))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn merge_rules_refuse_the_unsafe_cases() {
    let w = world().unwrap();
    let (sa, sb) = (scope_of(&w, w.a), scope_of(&w, w.b));
    let x = concept(&w, &sa, w.space_a, "X", w.a);
    let y = concept(&w, &sa, w.space_a, "Y", w.a);
    let z = concept(&w, &sa, w.space_a, "Z", w.a);
    let other = concept(&w, &sb, w.space_b, "Other", w.b);
    let m = |from: ConceptId, into: ConceptId| {
        w.store
            .write(|tx| rikuri_knowledge::merge_concepts(tx, &sa, from, into))
    };
    assert!(matches!(
        m(x.id, x.id),
        Err(KnowledgeError::Invalid(_) | KnowledgeError::Conflict(_))
    ));
    assert!(is_not_found(m(x.id, other.id)), "never into another space");
    m(x.id, y.id).unwrap();
    assert!(
        matches!(m(x.id, z.id), Err(KnowledgeError::Conflict(_))),
        "already merged"
    );
    assert!(
        matches!(m(z.id, x.id), Err(KnowledgeError::Conflict(_))),
        "not into a merged concept"
    );
    // unmerging something that is not merged
    let u = w
        .store
        .write(|tx| rikuri_knowledge::unmerge_concept(tx, &sa, z.id));
    assert!(matches!(u, Err(KnowledgeError::Conflict(_))), "{u:?}");
    // the schema also refuses a cross-space merge pointer
    let sql = format!(
        "UPDATE concept SET status = 'merged', merged_into = '{}', premerge_status = 'accepted' WHERE concept_id = '{}'",
        other.id, z.id
    );
    assert!(raw(&w, &sql).is_err());
}

#[test]
fn a_candidate_concept_returns_to_candidate_after_unmerge() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let main = concept(&w, &sa, w.space_a, "Main", w.a);
    let cand = w
        .store
        .write(|tx| {
            let mut n = new_concept(w.space_a, "Candidate", w.a);
            n.status = ConceptStatus::Candidate;
            rikuri_knowledge::create_concept(tx, &sa, &w.ids, now(), &n)
        })
        .unwrap();
    w.store
        .write(|tx| rikuri_knowledge::merge_concepts(tx, &sa, cand.id, main.id))
        .unwrap();
    w.store
        .write(|tx| rikuri_knowledge::unmerge_concept(tx, &sa, cand.id))
        .unwrap();
    let back = w
        .store
        .read(|tx| rikuri_knowledge::get_concept(tx, &sa, cand.id))
        .unwrap()
        .unwrap();
    assert_eq!(back.status, ConceptStatus::Candidate);
    let accepted = w
        .store
        .write(|tx| rikuri_knowledge::accept_concept(tx, &sa, cand.id))
        .unwrap();
    assert_eq!(accepted.status, ConceptStatus::Accepted);
    // accepting twice, or accepting a merged concept, is a conflict
    assert!(matches!(
        w.store
            .write(|tx| rikuri_knowledge::accept_concept(tx, &sa, cand.id)),
        Err(KnowledgeError::Conflict(_))
    ));
}

// ------------------------------------------------ T01.18 claims

#[test]
fn supersession_keeps_the_old_claim_readable_with_its_period() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let old = w
        .store
        .write(|tx| {
            let mut n = new_claim(w.space_a, "The cache is write-through", &[], w.a);
            n.valid_from = Some(Timestamp(1_000));
            n.valid_to = Some(Timestamp(2_000));
            n.confidence_permille = Some(700);
            n.confidence_by = Some(w.a);
            rikuri_knowledge::create_claim(tx, &sa, &w.ids, now(), &n)
        })
        .unwrap();
    let newer = claim(&w, &sa, w.space_a, "The cache is write-back", w.a);
    w.store
        .write(|tx| rikuri_knowledge::supersede_claim(tx, &sa, old.id, newer.id))
        .unwrap();

    let read = w
        .store
        .read(|tx| rikuri_knowledge::get_claim(tx, &sa, old.id))
        .unwrap()
        .unwrap();
    assert_eq!(
        read.text, "The cache is write-through",
        "the text never changes"
    );
    assert_eq!(read.status, ClaimStatus::Superseded);
    assert_eq!(read.superseded_by, Some(newer.id));
    assert_eq!(
        (read.valid_from, read.valid_to),
        (Some(Timestamp(1_000)), Some(Timestamp(2_000)))
    );
    assert_eq!(
        (read.confidence_permille, read.confidence_by),
        (Some(700), Some(w.a))
    );
    assert_eq!((read.observed_at, read.recorded_at), (now(), now()));
    // the old claim is still listed
    let all = w
        .store
        .read(|tx| rikuri_knowledge::list_claims(tx, &sa, 10))
        .unwrap();
    assert_eq!(all.len(), 2);
    // the replacement stays active
    let n = w
        .store
        .read(|tx| rikuri_knowledge::get_claim(tx, &sa, newer.id))
        .unwrap()
        .unwrap();
    assert_eq!(n.status, ClaimStatus::Active);
}

#[test]
fn supersession_rules() {
    let w = world().unwrap();
    let (sa, sb) = (scope_of(&w, w.a), scope_of(&w, w.b));
    let one = claim(&w, &sa, w.space_a, "one", w.a);
    let two = claim(&w, &sa, w.space_a, "two", w.a);
    let three = claim(&w, &sa, w.space_a, "three", w.a);
    let foreign = claim(&w, &sb, w.space_b, "foreign", w.b);
    let s = |o: ClaimId, n: ClaimId| {
        w.store
            .write(|tx| rikuri_knowledge::supersede_claim(tx, &sa, o, n))
    };
    assert!(matches!(
        s(one.id, one.id),
        Err(KnowledgeError::Invalid(_) | KnowledgeError::Conflict(_))
    ));
    assert!(is_not_found(s(one.id, foreign.id)));
    s(one.id, two.id).unwrap();
    assert!(
        matches!(s(one.id, three.id), Err(KnowledgeError::Conflict(_))),
        "only once"
    );
    // the replacement cannot itself be a superseded claim
    assert!(matches!(
        s(three.id, one.id),
        Err(KnowledgeError::Conflict(_))
    ));
}

#[test]
fn claims_record_authors_origin_and_validate_their_fields() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let c = concept(&w, &sa, w.space_a, "Topic", w.a);
    let k = w
        .store
        .write(|tx| {
            let subjects = [c.id];
            let mut n = new_claim(w.space_a, "From a collaborator", &subjects, w.a);
            n.claim_type = ClaimType::Hypothesis;
            n.asserted_by = w.b;
            n.origin_node = Some("node-b.example:1");
            n.deletion_unit = Some(DeletionUnitId::generate(&w.ids).unwrap());
            n.privacy_class = PrivacyClass::Private;
            rikuri_knowledge::create_claim(tx, &sa, &w.ids, now(), &n)
        })
        .unwrap();
    assert_eq!(k.asserted_by, w.b);
    assert_eq!(k.created_by, w.a);
    assert_eq!(k.claim_type, ClaimType::Hypothesis);
    assert_eq!(k.origin_node.as_deref(), Some("node-b.example:1"));
    assert_eq!(k.subjects, vec![c.id]);
    assert_eq!(k.privacy_class, PrivacyClass::Private);
    assert!(k.deletion_unit.is_some());
    let back = w
        .store
        .read(|tx| rikuri_knowledge::get_claim(tx, &sa, k.id))
        .unwrap()
        .unwrap();
    assert_eq!(back, k);

    let bad = |f: &dyn Fn(&mut NewClaim<'_>)| {
        w.store.write(|tx| {
            let mut n = new_claim(w.space_a, "ok", &[], w.a);
            f(&mut n);
            rikuri_knowledge::create_claim(tx, &sa, &w.ids, now(), &n)
        })
    };
    assert!(matches!(
        bad(&|n| n.text = ""),
        Err(KnowledgeError::Invalid(_))
    ));
    assert!(matches!(
        bad(&|n| n.confidence_permille = Some(1001)),
        Err(KnowledgeError::Invalid(_))
    ));
    assert!(matches!(
        bad(&|n| {
            n.valid_from = Some(Timestamp(5));
            n.valid_to = Some(Timestamp(4));
        }),
        Err(KnowledgeError::Invalid(_))
    ));
    assert!(matches!(
        bad(&|n| n.origin_node = Some("has space")),
        Err(KnowledgeError::Invalid(_))
    ));
    // a confidence needs someone who holds it
    assert!(matches!(
        bad(&|n| n.confidence_permille = Some(500)),
        Err(KnowledgeError::Invalid(_))
    ));
}

// ------------------------------------------------ T01.18 relations

#[test]
fn opposing_views_come_back_from_both_sides_with_their_authors() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let mine = claim(&w, &sa, w.space_a, "Method X is faster", w.a);
    let theirs = w
        .store
        .write(|tx| {
            let mut n = new_claim(w.space_a, "Method X is slower in practice", &[], w.a);
            n.asserted_by = w.b;
            rikuri_knowledge::create_claim(tx, &sa, &w.ids, now(), &n)
        })
        .unwrap();
    relate(
        &w,
        &sa,
        &new_rel(
            w.space_a,
            RelationType::Contradicts,
            Node::Claim(mine.id),
            Node::Claim(theirs.id),
            RelationOrigin::Human,
            w.a,
        ),
    )
    .unwrap();
    let from_mine = w
        .store
        .read(|tx| rikuri_knowledge::opposing_claims(tx, &sa, mine.id))
        .unwrap();
    assert_eq!(from_mine.len(), 1);
    assert_eq!(from_mine[0].claim.id, theirs.id);
    assert_eq!(from_mine[0].claim.asserted_by, w.b);
    assert_eq!(from_mine[0].relation.kind, RelationType::Contradicts);
    let from_theirs = w
        .store
        .read(|tx| rikuri_knowledge::opposing_claims(tx, &sa, theirs.id))
        .unwrap();
    assert_eq!(from_theirs.len(), 1);
    assert_eq!(from_theirs[0].claim.id, mine.id);
    assert_eq!(from_theirs[0].claim.asserted_by, w.a);
}

#[test]
fn only_accepted_contradictions_count_as_opposition() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let p = claim(&w, &sa, w.space_a, "p", w.a);
    let q = claim(&w, &sa, w.space_a, "q", w.a);
    let r = claim(&w, &sa, w.space_a, "r", w.a);
    let guess = relate(
        &w,
        &sa,
        &new_rel(
            w.space_a,
            RelationType::Contradicts,
            Node::Claim(p.id),
            Node::Claim(q.id),
            RelationOrigin::Derived,
            w.a,
        ),
    )
    .unwrap();
    assert_eq!(guess.status, RelationStatus::Proposed);
    let supports = relate(
        &w,
        &sa,
        &new_rel(
            w.space_a,
            RelationType::Supports,
            Node::Claim(p.id),
            Node::Claim(r.id),
            RelationOrigin::Human,
            w.a,
        ),
    )
    .unwrap();
    assert_eq!(supports.status, RelationStatus::Accepted);
    let opp = |c: ClaimId| {
        w.store
            .read(|tx| rikuri_knowledge::opposing_claims(tx, &sa, c))
            .unwrap()
            .len()
    };
    assert_eq!(
        opp(p.id),
        0,
        "a model's unreviewed guess is not an opposing view"
    );
    assert_eq!(opp(r.id), 0, "support is not opposition");
    // accept the guess and it counts
    w.store
        .write(|tx| {
            rikuri_knowledge::review_relation(tx, &sa, now(), guess.id, ReviewDecision::Accept, w.a)
        })
        .unwrap();
    assert_eq!(opp(p.id), 1);
    // reject it again (a human correction) and it stops counting
    let rejected = w
        .store
        .write(|tx| {
            rikuri_knowledge::review_relation(tx, &sa, now(), guess.id, ReviewDecision::Reject, w.a)
        })
        .unwrap();
    assert_eq!(rejected.status, RelationStatus::Rejected);
    assert_eq!(rejected.reviewed_by, Some(w.a));
    assert_eq!(opp(p.id), 0);
}

#[test]
fn relation_rules_and_validation() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let c1 = concept(&w, &sa, w.space_a, "c1", w.a);
    let c2 = concept(&w, &sa, w.space_a, "c2", w.a);
    let k1 = claim(&w, &sa, w.space_a, "k1", w.a);
    let k2 = claim(&w, &sa, w.space_a, "k2", w.a);
    let human = |kind, from, to| new_rel(w.space_a, kind, from, to, RelationOrigin::Human, w.a);

    // a structural relation between concepts works
    let ok = relate(
        &w,
        &sa,
        &human(
            RelationType::BroaderThan,
            Node::Concept(c1.id),
            Node::Concept(c2.id),
        ),
    )
    .unwrap();
    assert_eq!(ok.from, Node::Concept(c1.id));
    assert_eq!(ok.to, Node::Concept(c2.id));
    // stance is not a concept's
    assert!(matches!(
        relate(
            &w,
            &sa,
            &human(
                RelationType::Supports,
                Node::Concept(c1.id),
                Node::Claim(k1.id)
            )
        ),
        Err(KnowledgeError::Invalid(_))
    ));
    // a claim is not evidence, and there are no decisions yet
    let between_claims = |t| relate(&w, &sa, &human(t, Node::Claim(k1.id), Node::Claim(k2.id)));
    for t in [RelationType::Cites, RelationType::DerivedFrom] {
        let r = between_claims(t);
        assert!(matches!(r, Err(KnowledgeError::Invalid(_))), "{t}: {r:?}");
    }
    let r = between_claims(RelationType::DecidedIn);
    assert!(matches!(r, Err(KnowledgeError::Unsupported(_))), "{r:?}");
    // a relation to itself
    assert!(matches!(
        relate(
            &w,
            &sa,
            &human(
                RelationType::RelatedTo,
                Node::Claim(k1.id),
                Node::Claim(k1.id)
            )
        ),
        Err(KnowledgeError::Invalid(_))
    ));
    // the same edge twice
    assert!(matches!(
        relate(
            &w,
            &sa,
            &human(
                RelationType::BroaderThan,
                Node::Concept(c1.id),
                Node::Concept(c2.id)
            )
        ),
        Err(KnowledgeError::AlreadyExists(_))
    ));
    // but the reverse edge is a different edge
    relate(
        &w,
        &sa,
        &human(
            RelationType::BroaderThan,
            Node::Concept(c2.id),
            Node::Concept(c1.id),
        ),
    )
    .unwrap();
    // a missing endpoint
    let ghost = ClaimId::generate(&w.ids).unwrap();
    assert!(is_not_found(
        relate(
            &w,
            &sa,
            &human(
                RelationType::Supports,
                Node::Claim(k1.id),
                Node::Claim(ghost)
            )
        )
        .map(|_| ())
    ));
    // provenance of the maker: derived needs derived_by; human forbids it
    let mut d = new_rel(
        w.space_a,
        RelationType::RelatedTo,
        Node::Claim(k1.id),
        Node::Claim(k2.id),
        RelationOrigin::Derived,
        w.a,
    );
    d.derived_by = None;
    assert!(matches!(
        relate(&w, &sa, &d),
        Err(KnowledgeError::Invalid(_))
    ));
    let mut h = human(
        RelationType::RelatedTo,
        Node::Claim(k1.id),
        Node::Claim(k2.id),
    );
    h.derived_by = Some("extractor-v1");
    assert!(matches!(
        relate(&w, &sa, &h),
        Err(KnowledgeError::Invalid(_))
    ));
    // strength range
    let mut s = human(
        RelationType::RelatedTo,
        Node::Claim(k1.id),
        Node::Claim(k2.id),
    );
    s.strength_permille = Some(1001);
    assert!(matches!(
        relate(&w, &sa, &s),
        Err(KnowledgeError::Invalid(_))
    ));
    s.strength_permille = Some(1000);
    assert_eq!(relate(&w, &sa, &s).unwrap().strength_permille, Some(1000));
}

#[test]
fn relations_of_lists_both_directions_in_creation_order() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let a = claim(&w, &sa, w.space_a, "a", w.a);
    let b = claim(&w, &sa, w.space_a, "b", w.a);
    let c = claim(&w, &sa, w.space_a, "c", w.a);
    let r1 = relate(
        &w,
        &sa,
        &new_rel(
            w.space_a,
            RelationType::Supports,
            Node::Claim(a.id),
            Node::Claim(b.id),
            RelationOrigin::Human,
            w.a,
        ),
    )
    .unwrap();
    let r2 = relate(
        &w,
        &sa,
        &new_rel(
            w.space_a,
            RelationType::Qualifies,
            Node::Claim(c.id),
            Node::Claim(a.id),
            RelationOrigin::Human,
            w.a,
        ),
    )
    .unwrap();
    let _unrelated = relate(
        &w,
        &sa,
        &new_rel(
            w.space_a,
            RelationType::Supports,
            Node::Claim(b.id),
            Node::Claim(c.id),
            RelationOrigin::Human,
            w.a,
        ),
    )
    .unwrap();
    let rs = w
        .store
        .read(|tx| rikuri_knowledge::relations_of(tx, &sa, Node::Claim(a.id), 10))
        .unwrap();
    assert_eq!(
        rs.iter().map(|r| r.id).collect::<Vec<RelationId>>(),
        vec![r1.id, r2.id]
    );
    let limited = w
        .store
        .read(|tx| rikuri_knowledge::relations_of(tx, &sa, Node::Claim(a.id), 1))
        .unwrap();
    assert_eq!(limited.len(), 1);
}

#[test]
fn a_relation_is_at_least_as_private_as_its_endpoints() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let open = claim(&w, &sa, w.space_a, "open", w.a);
    let secret = w
        .store
        .write(|tx| {
            let mut n = new_claim(w.space_a, "secret", &[], w.a);
            n.privacy_class = PrivacyClass::LocalOnly;
            rikuri_knowledge::create_claim(tx, &sa, &w.ids, now(), &n)
        })
        .unwrap();
    let mut lowered = new_rel(
        w.space_a,
        RelationType::Supports,
        Node::Claim(open.id),
        Node::Claim(secret.id),
        RelationOrigin::Human,
        w.a,
    );
    lowered.privacy_class = PrivacyClass::Normal;
    assert!(
        matches!(relate(&w, &sa, &lowered), Err(KnowledgeError::Invalid(_))),
        "class may not drop below an endpoint's"
    );
    lowered.privacy_class = PrivacyClass::LocalOnly;
    assert_eq!(
        relate(&w, &sa, &lowered).unwrap().privacy_class,
        PrivacyClass::LocalOnly
    );
    // and a claim about a private concept cannot be less private than it
    let private_concept = w
        .store
        .write(|tx| {
            let mut n = new_concept(w.space_a, "Private idea", w.a);
            n.privacy_class = PrivacyClass::Private;
            rikuri_knowledge::create_concept(tx, &sa, &w.ids, now(), &n)
        })
        .unwrap();
    let r = w.store.write(|tx| {
        rikuri_knowledge::create_claim(
            tx,
            &sa,
            &w.ids,
            now(),
            &new_claim(w.space_a, "about it", &[private_concept.id], w.a),
        )
    });
    assert!(matches!(r, Err(KnowledgeError::Invalid(_))), "{r:?}");
}

/// What is written about a merged concept is as private as every concept on
/// the way to the one that stands for it now, whoever writes it.
#[test]
fn a_row_about_a_merged_concept_is_as_private_as_what_it_leads_to() {
    let w = world().unwrap();
    let (sa, sb) = (scope_of(&w, w.a), scope_of(&w, w.b));
    let made = |label, class| {
        let mut n = new_concept(w.space_a, label, w.a);
        n.privacy_class = class;
        w.store
            .write(|tx| rikuri_knowledge::create_concept(tx, &sa, &w.ids, now(), &n))
            .unwrap()
            .id
    };
    let first = made("first", PrivacyClass::Normal);
    let middle = made("middle", PrivacyClass::LocalOnly);
    let last = made("last", PrivacyClass::Private);
    let about = made("about", PrivacyClass::Normal);
    for (from, into) in [(first, middle), (middle, last)] {
        w.store
            .write(|tx| rikuri_knowledge::merge_concepts(tx, &sa, from, into))
            .unwrap();
    }
    let class = |scope: &SpaceScope, id| {
        w.store
            .read(|tx| rikuri_knowledge::class_about(tx, scope, id))
            .unwrap()
    };
    assert_eq!(class(&sa, first), Some(PrivacyClass::LocalOnly));
    assert_eq!(class(&sa, last), Some(PrivacyClass::Private));
    assert_eq!(class(&sb, first), None, "nothing of another space");

    let subjects = [first];
    let say = |class| {
        w.store.write(|tx| {
            let mut n = new_claim(w.space_a, "t", &subjects, w.a);
            n.privacy_class = class;
            rikuri_knowledge::create_claim(tx, &sa, &w.ids, now(), &n)
        })
    };
    let refused = say(PrivacyClass::Private).unwrap_err().to_string();
    assert!(
        refused.contains("a local_only concept cannot be private"),
        "{refused}"
    );
    say(PrivacyClass::LocalOnly).unwrap();

    let mut link = new_rel(
        w.space_a,
        RelationType::Uses,
        Node::Concept(about),
        Node::Concept(first),
        RelationOrigin::Derived,
        w.a,
    );
    link.derived_by = Some("x");
    let rebuild = |link: &NewRelation<'_>| {
        w.store.write(|tx| {
            let all = std::slice::from_ref(link);
            rikuri_knowledge::regenerate_derived(tx, &sa, &w.ids, now(), w.space_a, "x", all)
        })
    };
    link.privacy_class = PrivacyClass::Private;
    assert!(matches!(rebuild(&link), Err(KnowledgeError::Invalid(_))));
    link.privacy_class = PrivacyClass::LocalOnly;
    assert_eq!(rebuild(&link).unwrap().inserted, 1);
}

#[test]
fn only_a_concept_in_use_is_deprecated_and_accepting_it_undoes_that() {
    let w = world().unwrap();
    let (sa, sb) = (scope_of(&w, w.a), scope_of(&w, w.b));
    let made = concept(&w, &sa, w.space_a, "X", w.a);
    let into = concept(&w, &sa, w.space_a, "Y", w.a);
    let retire = |scope: &SpaceScope| {
        w.store
            .write(|tx| rikuri_knowledge::deprecate_concept(tx, scope, made.id))
    };
    let accept = || {
        w.store
            .write(|tx| rikuri_knowledge::accept_concept(tx, &sa, made.id))
    };
    assert!(is_not_found(retire(&sb)));
    let gone = retire(&sa).unwrap();
    let expected = rikuri_knowledge::Concept {
        status: ConceptStatus::Deprecated,
        ..made.clone()
    };
    assert_eq!(gone, expected);
    let stored = w
        .store
        .read(|tx| rikuri_knowledge::get_concept(tx, &sa, made.id));
    assert_eq!(stored.unwrap(), Some(expected));
    assert!(matches!(retire(&sa), Err(KnowledgeError::Conflict(_))));
    assert_eq!(accept().unwrap(), made);
    assert!(matches!(accept(), Err(KnowledgeError::Conflict(_))));
    w.store
        .write(|tx| rikuri_knowledge::merge_concepts(tx, &sa, made.id, into.id))
        .unwrap();
    assert!(matches!(retire(&sa), Err(KnowledgeError::Conflict(_))));
}

// ------------------------------------------------ T01.18 regeneration

fn derived(w: &World, kind: RelationType, from: ClaimId, to: ClaimId) -> NewRelation<'static> {
    new_rel(
        w.space_a,
        kind,
        Node::Claim(from),
        Node::Claim(to),
        RelationOrigin::Derived,
        w.a,
    )
}

#[test]
fn regeneration_keeps_human_decisions_and_never_reproposes_a_rejection() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let k: Vec<_> = (0..5)
        .map(|i| claim(&w, &sa, w.space_a, &format!("k{i}"), w.a))
        .collect();
    let regen = |props: &[NewRelation<'_>]| {
        w.store
            .write(|tx| {
                rikuri_knowledge::regenerate_derived(
                    tx,
                    &sa,
                    &w.ids,
                    now(),
                    w.space_a,
                    "extractor-v1",
                    props,
                )
            })
            .unwrap()
    };
    // first run proposes three edges
    let p01 = derived(&w, RelationType::RelatedTo, k[0].id, k[1].id);
    let p12 = derived(&w, RelationType::RelatedTo, k[1].id, k[2].id);
    let p23 = derived(&w, RelationType::RelatedTo, k[2].id, k[3].id);
    let r = regen(&[p01.clone(), p12.clone(), p23.clone()]);
    assert_eq!((r.inserted, r.kept, r.removed), (3, 0, 0));
    assert_eq!(count(&w, "rel"), 3);
    // the human accepts one, rejects one, leaves one alone; and adds one of their own
    let rels = w
        .store
        .read(|tx| rikuri_knowledge::relations_of(tx, &sa, Node::Claim(k[1].id), 10))
        .unwrap();
    let id01 = rels
        .iter()
        .find(|r| r.to == Node::Claim(k[1].id))
        .unwrap()
        .id;
    let id12 = rels
        .iter()
        .find(|r| r.from == Node::Claim(k[1].id))
        .unwrap()
        .id;
    w.store
        .write(|tx| {
            rikuri_knowledge::review_relation(tx, &sa, now(), id01, ReviewDecision::Accept, w.a)
        })
        .unwrap();
    w.store
        .write(|tx| {
            rikuri_knowledge::review_relation(tx, &sa, now(), id12, ReviewDecision::Reject, w.a)
        })
        .unwrap();
    let mine = relate(
        &w,
        &sa,
        &new_rel(
            w.space_a,
            RelationType::Supports,
            Node::Claim(k[3].id),
            Node::Claim(k[4].id),
            RelationOrigin::Human,
            w.a,
        ),
    )
    .unwrap();
    assert_eq!(count(&w, "rel"), 4);

    // a rebuild that proposes only a NEW edge: the unreviewed 2-3 edge goes,
    // the accepted 0-1, the rejected 1-2 and the human 3-4 all stay
    let p04 = derived(&w, RelationType::RelatedTo, k[0].id, k[4].id);
    let r = regen(&[p04]);
    assert_eq!((r.inserted, r.kept, r.removed), (1, 0, 1));
    let status_of = |id: RelationId| {
        w.store
            .read(|tx| rikuri_knowledge::get_relation(tx, &sa, id))
            .unwrap()
            .map(|r| r.status)
    };
    assert_eq!(status_of(id01), Some(RelationStatus::Accepted));
    assert_eq!(status_of(id12), Some(RelationStatus::Rejected));
    assert_eq!(status_of(mine.id), Some(RelationStatus::Accepted));
    assert_eq!(count(&w, "rel"), 4, "one removed, one added");

    // a rebuild that proposes the rejected edge again does not resurrect it
    let r = regen(&[
        p12.clone(),
        derived(&w, RelationType::RelatedTo, k[0].id, k[4].id),
    ]);
    assert_eq!((r.inserted, r.kept, r.removed), (0, 2, 0));
    assert_eq!(status_of(id12), Some(RelationStatus::Rejected));
    // and an empty rebuild removes only unreviewed derived rows
    let r = regen(&[]);
    assert_eq!(r.removed, 1);
    assert_eq!(count(&w, "rel"), 3);
    assert_eq!(status_of(id01), Some(RelationStatus::Accepted));
    assert_eq!(status_of(mine.id), Some(RelationStatus::Accepted));
}

#[test]
fn regeneration_is_idempotent_scoped_and_checks_its_inputs() {
    let w = world().unwrap();
    let (sa, sb) = (scope_of(&w, w.a), scope_of(&w, w.b));
    let x = claim(&w, &sa, w.space_a, "x", w.a);
    let y = claim(&w, &sa, w.space_a, "y", w.a);
    let bx = claim(&w, &sb, w.space_b, "bx", w.b);
    let by = claim(&w, &sb, w.space_b, "by", w.b);
    let props = [derived(&w, RelationType::RelatedTo, x.id, y.id)];
    let run = |scope: &SpaceScope, space: SpaceId, tag: &str, p: &[NewRelation<'_>]| {
        w.store.write(|tx| {
            rikuri_knowledge::regenerate_derived(tx, scope, &w.ids, now(), space, tag, p)
        })
    };
    let first = run(&sa, w.space_a, "extractor-v1", &props).unwrap();
    let second = run(&sa, w.space_a, "extractor-v1", &props).unwrap();
    assert_eq!(
        (first.inserted, second.inserted, second.kept, second.removed),
        (1, 0, 1, 0)
    );
    assert_eq!(count(&w, "rel"), 1);

    // B's derived rows are untouched by A's rebuild, and A cannot rebuild B's space
    let theirs = vec![new_rel(
        w.space_b,
        RelationType::RelatedTo,
        Node::Claim(bx.id),
        Node::Claim(by.id),
        RelationOrigin::Derived,
        w.b,
    )];
    run(&sb, w.space_b, "extractor-v1", &theirs).unwrap();
    run(&sa, w.space_a, "extractor-v1", &[]).unwrap();
    assert_eq!(
        count(&w, "rel"),
        1,
        "A's empty rebuild removed A's row only"
    );
    assert!(is_not_found(
        run(&sa, w.space_b, "extractor-v1", &[]).map(|_| ())
    ));

    // a proposal must be derived, in this space, and carry this run's tag
    let human = new_rel(
        w.space_a,
        RelationType::RelatedTo,
        Node::Claim(x.id),
        Node::Claim(y.id),
        RelationOrigin::Human,
        w.a,
    );
    assert!(matches!(
        run(&sa, w.space_a, "extractor-v1", &[human]),
        Err(KnowledgeError::Invalid(_))
    ));
    let other_tag = derived(&w, RelationType::RelatedTo, x.id, y.id);
    assert!(matches!(
        run(&sa, w.space_a, "extractor-v2", &[other_tag]),
        Err(KnowledgeError::Invalid(_))
    ));
    let wrong_space = new_rel(
        w.space_b,
        RelationType::RelatedTo,
        Node::Claim(bx.id),
        Node::Claim(by.id),
        RelationOrigin::Derived,
        w.a,
    );
    assert!(matches!(
        run(&sa, w.space_a, "extractor-v1", &[wrong_space]),
        Err(KnowledgeError::Invalid(_))
    ));
    // a bad run changes nothing: the earlier derived row is still gone only if the run succeeded
    assert_eq!(count(&w, "rel"), 1);
}

#[test]
fn a_rebuild_removes_only_its_own_extractors_unreviewed_rows() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let x = claim(&w, &sa, w.space_a, "x", w.a);
    let y = claim(&w, &sa, w.space_a, "y", w.a);
    let z = claim(&w, &sa, w.space_a, "z", w.a);
    let tagged = |tag: &'static str, to: ClaimId| {
        let mut n = derived(&w, RelationType::RelatedTo, x.id, to);
        n.derived_by = Some(tag);
        n
    };
    let run = |tag: &str, p: &[NewRelation<'_>]| {
        w.store
            .write(|tx| {
                rikuri_knowledge::regenerate_derived(tx, &sa, &w.ids, now(), w.space_a, tag, p)
            })
            .unwrap()
    };
    run("topic-linker-v1", &[tagged("topic-linker-v1", y.id)]);
    run(
        "contradiction-finder-v1",
        &[tagged("contradiction-finder-v1", z.id)],
    );
    assert_eq!(count(&w, "rel"), 2);
    // retiring one extractor's proposals leaves the other's alone
    let r = run("topic-linker-v1", &[]);
    assert_eq!((r.inserted, r.kept, r.removed), (0, 0, 1));
    assert_eq!(count(&w, "rel"), 1);
    let left = w
        .store
        .read(|tx| rikuri_knowledge::relations_of(tx, &sa, Node::Claim(x.id), 10))
        .unwrap();
    assert_eq!(
        left[0].derived_by.as_deref(),
        Some("contradiction-finder-v1")
    );
}

// ------------------------------------------------ immutability and schema

#[test]
fn identity_and_content_columns_cannot_be_changed_even_with_raw_sql() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let c = concept(&w, &sa, w.space_a, "Stable", w.a);
    let k = claim(&w, &sa, w.space_a, "Stable text", w.a);
    let k2 = claim(&w, &sa, w.space_a, "Other", w.a);
    let k3 = claim(&w, &sa, w.space_a, "Third", w.a);
    let r = relate(
        &w,
        &sa,
        &new_rel(
            w.space_a,
            RelationType::Supports,
            Node::Claim(k.id),
            Node::Claim(k2.id),
            RelationOrigin::Human,
            w.a,
        ),
    )
    .unwrap();
    let other_space = w.space_b;
    let forbidden = [
        format!(
            "UPDATE space SET name = 'x' WHERE space_id = '{}'",
            w.space_a
        ),
        format!(
            "UPDATE concept SET concept_id = 'concept_Z' WHERE concept_id = '{}'",
            c.id
        ),
        format!(
            "UPDATE concept SET space_id = '{other_space}' WHERE concept_id = '{}'",
            c.id
        ),
        format!(
            "UPDATE concept SET created_by = '{}' WHERE concept_id = '{}'",
            w.b, c.id
        ),
        format!(
            "UPDATE concept SET label = 'Renamed' WHERE concept_id = '{}'",
            c.id
        ),
        format!(
            "UPDATE concept SET privacy_class = 'secret' WHERE concept_id = '{}'",
            c.id
        ),
        format!(
            "UPDATE claim SET text = 'Edited' WHERE claim_id = '{}'",
            k.id
        ),
        format!(
            "UPDATE claim SET space_id = '{other_space}' WHERE claim_id = '{}'",
            k.id
        ),
        format!(
            "UPDATE claim SET created_by = '{}' WHERE claim_id = '{}'",
            w.b, k.id
        ),
        format!(
            "UPDATE claim SET asserted_by = '{}' WHERE claim_id = '{}'",
            w.b, k.id
        ),
        format!(
            "UPDATE claim SET recorded_at_ms = 5 WHERE claim_id = '{}'",
            k.id
        ),
        format!(
            "UPDATE rel SET rel_type = 'qualifies' WHERE rel_id = '{}'",
            r.id
        ),
        format!(
            "UPDATE rel SET to_claim_id = '{}' WHERE rel_id = '{}'",
            k3.id, r.id
        ),
        format!(
            "UPDATE rel SET from_claim_id = '{}' WHERE rel_id = '{}'",
            k3.id, r.id
        ),
        format!(
            "UPDATE rel SET strength_permille = 5 WHERE rel_id = '{}'",
            r.id
        ),
        format!(
            "UPDATE rel SET origin = 'imported' WHERE rel_id = '{}'",
            r.id
        ),
        format!(
            "UPDATE rel SET asserted_by = '{}' WHERE rel_id = '{}'",
            w.b, r.id
        ),
        format!("UPDATE rel SET valid_from_ms = 5 WHERE rel_id = '{}'", r.id),
        format!(
            "UPDATE rel SET created_by = '{}' WHERE rel_id = '{}'",
            w.b, r.id
        ),
        format!(
            "UPDATE rel SET space_id = '{other_space}' WHERE rel_id = '{}'",
            r.id
        ),
        "UPDATE concept_alias SET alias = 'x'".to_string(),
    ];
    for sql in &forbidden {
        // an alias row exists only for the last statement
        if sql.starts_with("UPDATE concept_alias") {
            w.store
                .write(|tx| rikuri_knowledge::add_alias(tx, &sa, now(), c.id, "alias", "en", w.a))
                .unwrap();
        }
        let res = raw(&w, sql);
        assert!(res.is_err(), "the schema must refuse: {sql}");
    }
    // a confidence cannot be added to a claim afterwards either
    assert!(
        raw(
            &w,
            &format!(
                "UPDATE claim SET confidence_permille = 5, confidence_by = '{}' WHERE claim_id = '{}'",
                w.a, k.id
            )
        )
        .is_err()
    );
}

#[test]
fn the_schema_refuses_each_malformed_row_and_accepts_the_control() {
    let w = world().unwrap();
    let (sa, sb) = (scope_of(&w, w.a), scope_of(&w, w.b));
    let k = claim(&w, &sa, w.space_a, "k", w.a);
    let k2 = claim(&w, &sa, w.space_a, "k2", w.a);
    let kb = claim(&w, &sb, w.space_b, "kb", w.b);
    let c1 = concept(&w, &sa, w.space_a, "c1", w.a);
    let c2 = concept(&w, &sa, w.space_a, "c2", w.a);
    let cb = concept(&w, &sb, w.space_b, "cb", w.b);
    let q = |s: &str| format!("'{s}'");

    // controls: the base rows are sound, so each refusal below is its one defect
    // (the control relation has a type of its own: on the same edge, every
    // malformed relation below would be refused as a duplicate instead)
    let uses = [("rel_type", q("uses"))];
    raw(&w, &rel_insert(&w, "rel_RAWOK", k.id, k2.id, &uses)).unwrap();
    raw(&w, &claim_insert(&w, "claim_RAWOK", &[])).unwrap();
    raw(
        &w,
        &format!(
            "INSERT INTO claim_subject (claim_id, concept_id, space_id) VALUES ('{}', '{}', '{}')",
            k.id, c1.id, w.space_a
        ),
    )
    .unwrap();

    let rel = |id: &str, set: &[(&str, String)]| rel_insert(&w, id, k.id, k2.id, set);
    let refused: Vec<(&str, String)> = vec![
        ("the same edge twice", rel("rel_D1", &uses)),
        ("a proposed human row", rel("rel_P1", &[("status", q("proposed"))])),
        (
            "a derived row without its tag",
            rel("rel_P2", &[("origin", q("derived")), ("status", q("proposed"))]),
        ),
        ("a human row with a derived_by", rel("rel_P3", &[("derived_by", q("tool"))])),
        (
            "a reviewed proposal",
            rel(
                "rel_P4",
                &[
                    ("origin", q("derived")),
                    ("derived_by", q("tool")),
                    ("status", q("proposed")),
                    ("reviewed_by", q("actor_R")),
                    ("reviewed_at_ms", "1".into()),
                ],
            ),
        ),
        ("a reviewer without a time", rel("rel_P5", &[("reviewed_by", q("actor_R"))])),
        (
            "stance between concepts",
            rel(
                "rel_P6",
                &[
                    ("rel_type", q("supports")),
                    ("from_claim_id", "NULL".into()),
                    ("to_claim_id", "NULL".into()),
                    ("from_concept_id", q(&c1.id.to_string())),
                    ("to_concept_id", q(&c2.id.to_string())),
                ],
            ),
        ),
        (
            "two starts",
            rel("rel_P7", &[("from_concept_id", q(&c1.id.to_string()))]),
        ),
        ("no start", rel("rel_P8", &[("from_claim_id", "NULL".into())])),
        ("a relation to itself", rel("rel_P9", &[("to_claim_id", q(&k.id.to_string()))])),
        (
            "an inverted period",
            rel("rel_PA", &[("valid_from_ms", "5".into()), ("valid_to_ms", "4".into())]),
        ),
        ("a strength above 1000", rel("rel_PB", &[("strength_permille", "1001".into())])),
        ("an unknown relation type", rel("rel_PC", &[("rel_type", q("opposes"))])),
        ("an unknown origin", rel("rel_PD", &[("origin", q("robot")), ("status", q("proposed"))])),
        (
            "an end in another space (start)",
            rel_insert(&w, "rel_PE", kb.id, k2.id, &[]),
        ),
        (
            "an end in another space (end)",
            rel_insert(&w, "rel_PF", k.id, kb.id, &[]),
        ),
        (
            "a claim in a space that does not exist",
            claim_insert(&w, "claim_X1", &[("space_id", q("space_none"))]),
        ),
        (
            "a claim with an inverted period",
            claim_insert(
                &w,
                "claim_X2",
                &[("valid_from_ms", "5".into()), ("valid_to_ms", "4".into())],
            ),
        ),
        (
            "a confidence without its holder",
            claim_insert(&w, "claim_X3", &[("confidence_permille", "5".into())]),
        ),
        (
            "a superseded claim without a successor",
            claim_insert(&w, "claim_X4", &[("status", q("superseded"))]),
        ),
        ("an empty claim text", claim_insert(&w, "claim_X5", &[("text", q(""))])),
        ("an unknown claim type", claim_insert(&w, "claim_X6", &[("claim_type", q("rumour"))])),
        ("an unknown privacy class", claim_insert(&w, "claim_X7", &[("privacy_class", q("public"))])),
        (
            "a claim subject from another space",
            format!(
                "INSERT INTO claim_subject (claim_id, concept_id, space_id) VALUES ('{}', '{}', '{}')",
                k.id, cb.id, w.space_a
            ),
        ),
        (
            "a second personal space for an owner",
            format!(
                "INSERT INTO space (space_id, owner_actor_id, kind, name, created_at_ms) VALUES ('space_X', '{}', 'personal', 'dup', 1)",
                w.a
            ),
        ),
        (
            "a space of an unknown kind",
            "INSERT INTO space (space_id, owner_actor_id, kind, name, created_at_ms) VALUES ('space_Y', 'actor_Q', 'shared', 'x', 1)".to_string(),
        ),
        (
            "a concept merged without a target",
            format!("UPDATE concept SET status = 'merged' WHERE concept_id = '{}'", c1.id),
        ),
        (
            "a merge target without the merged status",
            format!("UPDATE concept SET merged_into = '{}' WHERE concept_id = '{}'", c2.id, c1.id),
        ),
        (
            "a merge pointer into another space",
            format!(
                "UPDATE concept SET status = 'merged', merged_into = '{}', premerge_status = 'accepted' WHERE concept_id = '{}'",
                cb.id, c1.id
            ),
        ),
        (
            "a claim superseded by itself",
            format!(
                "UPDATE claim SET status = 'superseded', superseded_by = claim_id WHERE claim_id = '{}'",
                k.id
            ),
        ),
        (
            "an unknown claim status",
            format!("UPDATE claim SET status = 'deleted' WHERE claim_id = '{}'", k.id),
        ),
    ];
    for (what, sql) in &refused {
        assert!(
            raw(&w, sql).is_err(),
            "the schema must refuse {what}: {sql}"
        );
    }
    assert_eq!(count(&w, "rel"), 1, "only the control relation exists");
    assert_eq!(count(&w, "space"), 2);
}

#[test]
fn duplicate_subjects_are_stored_once_and_review_needs_a_change() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let c = concept(&w, &sa, w.space_a, "topic", w.a);
    let subjects = [c.id, c.id];
    let k = w
        .store
        .write(|tx| {
            rikuri_knowledge::create_claim(
                tx,
                &sa,
                &w.ids,
                now(),
                &new_claim(w.space_a, "about the topic twice named", &subjects, w.a),
            )
        })
        .unwrap();
    assert_eq!(k.subjects, vec![c.id]);
    assert_eq!(count(&w, "claim_subject"), 1);

    // a review: the same decision again is refused; a new decision names who made it
    let k2 = claim(&w, &sa, w.space_a, "another", w.a);
    let reviewer = ActorId::generate(&w.ids).unwrap();
    let r = relate(
        &w,
        &sa,
        &new_rel(
            w.space_a,
            RelationType::Supports,
            Node::Claim(k.id),
            Node::Claim(k2.id),
            RelationOrigin::Human,
            w.a,
        ),
    )
    .unwrap();
    let again = w.store.write(|tx| {
        rikuri_knowledge::review_relation(tx, &sa, now(), r.id, ReviewDecision::Accept, reviewer)
    });
    assert!(
        matches!(again, Err(KnowledgeError::Conflict(_))),
        "{again:?}"
    );
    let done = w
        .store
        .write(|tx| {
            rikuri_knowledge::review_relation(
                tx,
                &sa,
                now(),
                r.id,
                ReviewDecision::Reject,
                reviewer,
            )
        })
        .unwrap();
    assert_eq!(done.reviewed_by, Some(reviewer));
    let stored = w
        .store
        .read(|tx| rikuri_knowledge::get_relation(tx, &sa, r.id))
        .unwrap()
        .unwrap();
    assert_eq!(
        (stored.status, stored.reviewed_by),
        (RelationStatus::Rejected, Some(reviewer))
    );
}

#[test]
fn a_proposal_repeated_in_one_run_is_stored_once() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let x = claim(&w, &sa, w.space_a, "x", w.a);
    let y = claim(&w, &sa, w.space_a, "y", w.a);
    let p = derived(&w, RelationType::RelatedTo, x.id, y.id);
    let r = w
        .store
        .write(|tx| {
            rikuri_knowledge::regenerate_derived(
                tx,
                &sa,
                &w.ids,
                now(),
                w.space_a,
                "extractor-v1",
                &[p.clone(), p],
            )
        })
        .unwrap();
    assert_eq!((r.inserted, r.kept, r.removed), (1, 0, 0));
    assert_eq!(count(&w, "rel"), 1);
}

#[test]
fn a_corrupt_row_is_reported_as_corrupt_not_trusted() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let k = claim(&w, &sa, w.space_a, "k", w.a);
    // write a row the schema would refuse, with the checks switched off
    w.store
        .write(|tx| -> Result<(), KnowledgeError> {
            tx.execute_batch("PRAGMA ignore_check_constraints = ON;")?;
            tx.execute(
                "UPDATE claim SET status = 'deleted' WHERE claim_id = ?1",
                rusqlite::params![k.id.to_string()],
            )?;
            tx.execute_batch("PRAGMA ignore_check_constraints = OFF;")?;
            Ok(())
        })
        .unwrap();
    let r = w
        .store
        .read(|tx| rikuri_knowledge::get_claim(tx, &sa, k.id));
    assert!(matches!(r, Err(KnowledgeError::Corrupt(_))), "{r:?}");
}

#[test]
fn a_merged_concept_takes_no_aliases() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let main = concept(&w, &sa, w.space_a, "Main", w.a);
    let gone = concept(&w, &sa, w.space_a, "Gone", w.a);
    w.store
        .write(|tx| rikuri_knowledge::merge_concepts(tx, &sa, gone.id, main.id))
        .unwrap();
    let r = w
        .store
        .write(|tx| rikuri_knowledge::add_alias(tx, &sa, now(), gone.id, "late", "en", w.a));
    assert!(matches!(r, Err(KnowledgeError::Conflict(_))), "{r:?}");
    assert_eq!(count(&w, "concept_alias"), 0);
}

#[test]
fn rows_whose_columns_disagree_are_reported_as_corrupt() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let c = concept(&w, &sa, w.space_a, "c", w.a);
    let k = claim(&w, &sa, w.space_a, "k", w.a);
    let tamper = |sql: String| {
        w.store
            .write(|tx| -> Result<(), KnowledgeError> {
                tx.execute_batch("PRAGMA ignore_check_constraints = ON;")?;
                tx.execute(&sql, [])?;
                tx.execute_batch("PRAGMA ignore_check_constraints = OFF;")?;
                Ok(())
            })
            .unwrap();
    };
    // a concept that says it is merged but points nowhere
    tamper(format!(
        "UPDATE concept SET status = 'merged' WHERE concept_id = '{}'",
        c.id
    ));
    let r = w
        .store
        .read(|tx| rikuri_knowledge::get_concept(tx, &sa, c.id));
    assert!(matches!(r, Err(KnowledgeError::Corrupt(_))), "{r:?}");
    // a claim that says it is superseded but names no successor
    tamper(format!(
        "UPDATE claim SET status = 'superseded' WHERE claim_id = '{}'",
        k.id
    ));
    let r = w
        .store
        .read(|tx| rikuri_knowledge::get_claim(tx, &sa, k.id));
    assert!(matches!(r, Err(KnowledgeError::Corrupt(_))), "{r:?}");

    // relations: the edge columns are protected by a trigger, so the tampering
    // first drops it (a test-only change to this test's own database)
    let k2 = claim(&w, &sa, w.space_a, "k2", w.a);
    let c3 = concept(&w, &sa, w.space_a, "c3", w.a);
    let rel = relate(
        &w,
        &sa,
        &new_rel(
            w.space_a,
            RelationType::RelatedTo,
            Node::Claim(k2.id),
            Node::Concept(c3.id),
            RelationOrigin::Human,
            w.a,
        ),
    )
    .unwrap();
    let corrupt = || {
        let r = w
            .store
            .read(|tx| rikuri_knowledge::get_relation(tx, &sa, rel.id));
        matches!(r, Err(KnowledgeError::Corrupt(_)))
    };
    assert!(!corrupt(), "the relation reads fine before tampering");
    tamper("DROP TRIGGER rel_edge_immutable".to_string());
    tamper(format!(
        "UPDATE rel SET derived_by = 'tool' WHERE rel_id = '{}'",
        rel.id
    ));
    assert!(corrupt(), "origin and derived_by disagree");
    tamper(format!(
        "UPDATE rel SET derived_by = NULL, strength_permille = 70000 WHERE rel_id = '{}'",
        rel.id
    ));
    assert!(corrupt(), "strength out of range");
    tamper(format!(
        "UPDATE rel SET strength_permille = NULL, from_claim_id = NULL WHERE rel_id = '{}'",
        rel.id
    ));
    assert!(corrupt(), "a relation with no start");
}

#[test]
fn the_migration_is_recorded_and_reopening_is_a_no_op() {
    let w = world().unwrap();
    let v = w.store.read(|tx| tx.schema_version("knowledge")).unwrap();
    assert_eq!(v, Some(5));
    let c = concept(&w, &scope_of(&w, w.a), w.space_a, "kept", w.a);
    let path = w._dir.path().join("state/rikuri.db");
    let World { store, _dir, .. } = w;
    drop(store);
    let reopened = Store::open(
        &path,
        Box::new(FixtureClock::fixed(T0_TIME)),
        &[&rikuri_knowledge::MIGRATIONS],
    )
    .unwrap();
    let n: i64 = reopened
        .read(|tx| -> Result<i64, KnowledgeError> {
            Ok(tx.query_row(
                "SELECT count(*) FROM concept WHERE concept_id = ?1",
                [c.id.to_string()],
                |r| r.get(0),
            )?)
        })
        .unwrap();
    assert_eq!(n, 1);
}

#[test]
fn input_validation_for_concepts_and_aliases() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let mk = |f: &dyn Fn(&mut NewConcept<'_>)| {
        w.store.write(|tx| {
            let mut n = new_concept(w.space_a, "ok", w.a);
            f(&mut n);
            rikuri_knowledge::create_concept(tx, &sa, &w.ids, now(), &n)
        })
    };
    assert!(matches!(
        mk(&|n| n.label = ""),
        Err(KnowledgeError::Invalid(_))
    ));
    assert!(matches!(
        mk(&|n| n.language = "English"),
        Err(KnowledgeError::Invalid(_))
    ));
    // a new concept is a candidate or accepted, never merged or deprecated
    assert!(matches!(
        mk(&|n| n.status = ConceptStatus::Merged),
        Err(KnowledgeError::Invalid(_))
    ));
    assert!(matches!(
        mk(&|n| n.status = ConceptStatus::Deprecated),
        Err(KnowledgeError::Invalid(_))
    ));
    let long = "x".repeat(MAX_LABEL_CHARS + 1);
    let r = w.store.write(|tx| {
        rikuri_knowledge::create_concept(
            tx,
            &sa,
            &w.ids,
            now(),
            &new_concept(w.space_a, &long, w.a),
        )
    });
    assert!(matches!(r, Err(KnowledgeError::Invalid(_))));
    let c = concept(&w, &sa, w.space_a, "fine", w.a);
    let a = w
        .store
        .write(|tx| rikuri_knowledge::add_alias(tx, &sa, now(), c.id, "bad\nalias", "en", w.a));
    assert!(matches!(a, Err(KnowledgeError::Invalid(_))));
    assert_eq!(count(&w, "concept"), 1, "refused inputs write nothing");
}

#[test]
fn the_author_of_a_row_is_recorded_and_returned() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let delegate = ActorId::generate(&w.ids).unwrap();
    let c = concept(&w, &sa, w.space_a, "by a delegate", delegate);
    assert_eq!(c.created_by, delegate);
    assert_eq!(c.created_at, now());
    let back = w
        .store
        .read(|tx| rikuri_knowledge::get_concept(tx, &sa, c.id))
        .unwrap()
        .unwrap();
    assert_eq!(back, c);
}

// ------------------------------------------------ defects found 2026-12-22

#[test]
fn a_long_chain_of_merges_still_resolves() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    // each concept is merged into the next one: every step is allowed, so
    // the chain can grow without limit
    let chain: Vec<ConceptId> = (0..80)
        .map(|i| concept(&w, &sa, w.space_a, &format!("c{i}"), w.a).id)
        .collect();
    for pair in chain.windows(2) {
        w.store
            .write(|tx| rikuri_knowledge::merge_concepts(tx, &sa, pair[0], pair[1]))
            .unwrap();
    }
    let survivor = w
        .store
        .read(|tx| rikuri_knowledge::resolve_concept(tx, &sa, chain[0]))
        .unwrap();
    assert_eq!(survivor, chain.last().copied());
    let found = w
        .store
        .read(|tx| rikuri_knowledge::find_concepts(tx, &sa, "c0", 10))
        .unwrap();
    assert_eq!(
        found.iter().map(|c| Some(c.id)).collect::<Vec<_>>(),
        vec![chain.last().copied()]
    );
}

/// The kernel's replay reads every row of every space, each with what it
/// needs to compare: a concept's aliases and the status a merge set aside.
#[test]
fn an_audit_reads_every_row_of_every_space() {
    use rikuri_knowledge::AuditRow;
    let w = world().unwrap();
    let (sa, sb) = (scope_of(&w, w.a), scope_of(&w, w.b));
    let kept = concept(&w, &sa, w.space_a, "kept", w.a);
    let theirs = concept(&w, &sb, w.space_b, "theirs", w.b);
    let dup = w
        .store
        .write(|tx| {
            let new = NewConcept {
                status: ConceptStatus::Candidate,
                ..new_concept(w.space_a, "dup", w.a)
            };
            let dup = rikuri_knowledge::create_concept(tx, &sa, &w.ids, now(), &new)?;
            for alias in ["one", "two"] {
                rikuri_knowledge::add_alias(tx, &sa, now(), kept.id, alias, "en", w.a)?;
            }
            rikuri_knowledge::merge_concepts(tx, &sa, dup.id, kept.id)?;
            Ok::<_, KnowledgeError>(dup.id)
        })
        .unwrap();
    let audit = || {
        w.store.read(|tx| {
            let mut rows = vec![];
            rikuri_knowledge::audit(tx, |r| rows.push(r)).map(|()| rows)
        })
    };
    let rows = audit().unwrap();
    let spaces = rows.iter().filter(|r| matches!(r, AuditRow::Space(_)));
    assert_eq!(spaces.count(), 2);
    let mut concepts: Vec<_> = rows
        .iter()
        .filter_map(|r| match r {
            AuditRow::Concept { concept, aliases } => {
                Some((concept.id, aliases.clone(), concept.status_before_merge))
            }
            _ => None,
        })
        .collect();
    concepts.sort();
    let mut expected = vec![
        (kept.id, vec![(now(), w.a); 2], None),
        (theirs.id, vec![], None),
        (dup, vec![], Some(ConceptStatus::Candidate)),
    ];
    expected.sort();
    assert_eq!(concepts, expected);

    // a merge pointer without the status it set aside is not trusted
    w.store
        .write(|tx| -> Result<(), rikuri_storage::StorageError> {
            Ok(tx.execute_batch(
                "PRAGMA ignore_check_constraints = ON;
                 UPDATE concept SET premerge_status = NULL WHERE label = 'dup';
                 PRAGMA ignore_check_constraints = OFF;",
            )?)
        })
        .unwrap();
    assert!(matches!(audit(), Err(KnowledgeError::Corrupt(_))));
    let undo = w
        .store
        .write(|tx| rikuri_knowledge::unmerge_concept(tx, &sa, dup));
    assert!(matches!(undo, Err(KnowledgeError::Corrupt(_))), "{undo:?}");
}

#[test]
fn a_merge_loop_in_a_damaged_store_is_corrupt_not_endless() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let x = concept(&w, &sa, w.space_a, "x", w.a);
    let y = concept(&w, &sa, w.space_a, "y", w.a);
    for (from, into) in [(x.id, y.id), (y.id, x.id)] {
        raw(
            &w,
            &format!(
                "UPDATE concept SET status = 'merged', merged_into = '{into}', \
                 premerge_status = 'accepted' WHERE concept_id = '{from}'"
            ),
        )
        .unwrap();
    }
    let r = w
        .store
        .read(|tx| rikuri_knowledge::resolve_concept(tx, &sa, x.id));
    assert!(matches!(r, Err(KnowledgeError::Corrupt(_))), "{r:?}");
}

#[test]
fn relations_follow_a_merge_like_claims_do() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let c: Vec<ConceptId> = ["main", "dup", "older dup", "other"]
        .iter()
        .map(|l| concept(&w, &sa, w.space_a, l, w.a).id)
        .collect();
    let (main, dup, older, other) = (c[0], c[1], c[2], c[3]);
    let uses = |from: ConceptId, to: ConceptId| {
        relate(
            &w,
            &sa,
            &new_rel(
                w.space_a,
                RelationType::Uses,
                Node::Concept(from),
                Node::Concept(to),
                RelationOrigin::Human,
                w.a,
            ),
        )
        .unwrap()
        .id
    };
    let r1 = uses(older, other);
    let r2 = uses(other, dup);
    let r3 = uses(main, other);
    // both ends inside the merged group: listed once, not twice
    let r4 = uses(main, dup);
    let of = |id: ConceptId, limit: u32| {
        w.store
            .read(|tx| rikuri_knowledge::relations_of(tx, &sa, Node::Concept(id), limit))
            .unwrap()
            .iter()
            .map(|r| r.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(of(main, 10), vec![r3, r4]);
    let merge = |from: ConceptId, into: ConceptId| {
        w.store
            .write(|tx| rikuri_knowledge::merge_concepts(tx, &sa, from, into))
            .unwrap();
    };
    merge(older, dup);
    merge(dup, main);
    // asked about the survivor or a merged concept, the answer is the same
    assert_eq!(of(main, 10), vec![r1, r2, r3, r4]);
    assert_eq!(of(older, 10), vec![r1, r2, r3, r4]);
    assert_eq!(of(main, 2), vec![r1, r2]);
    // the rows keep the ends they were written with
    let row = w
        .store
        .read(|tx| rikuri_knowledge::get_relation(tx, &sa, r1))
        .unwrap()
        .unwrap();
    assert_eq!(row.from, Node::Concept(older));
    // undoing the merge undoes the redirect
    w.store
        .write(|tx| rikuri_knowledge::unmerge_concept(tx, &sa, dup))
        .unwrap();
    assert_eq!(of(main, 10), vec![r3, r4]);
    assert_eq!(of(dup, 10), vec![r1, r2, r4]);
}

/// Every table, copied onto itself with one value changed: `INSERT OR
/// REPLACE` deletes the old row and writes a new one, so an UPDATE trigger
/// alone does not protect it.
#[test]
fn rows_cannot_be_rewritten_by_replace_either() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let c = concept(&w, &sa, w.space_a, "c", w.a);
    let k = w
        .store
        .write(|tx| {
            rikuri_knowledge::create_claim(
                tx,
                &sa,
                &w.ids,
                now(),
                &new_claim(w.space_a, "original", &[c.id], w.a),
            )
        })
        .unwrap();
    let k2 = claim(&w, &sa, w.space_a, "k2", w.a);
    w.store
        .write(|tx| rikuri_knowledge::add_alias(tx, &sa, now(), c.id, "alias", "en", w.a))
        .unwrap();
    relate(
        &w,
        &sa,
        &new_rel(
            w.space_a,
            RelationType::Uses,
            Node::Claim(k.id),
            Node::Claim(k2.id),
            RelationOrigin::Human,
            w.a,
        ),
    )
    .unwrap();
    // an owner whose space holds nothing: no foreign key protects that row
    let lone = ActorId::generate(&w.ids).unwrap();
    w.store
        .write(|tx| rikuri_knowledge::create_personal_space(tx, &w.ids, now(), lone, "empty"))
        .unwrap();
    // (table, the columns to change, their new values)
    let cases: Vec<(&str, Vec<(&str, String)>)> = vec![
        ("space", vec![("name", "'forged'".into())]),
        ("space", vec![("space_id", "space_id || 'X'".into())]),
        (
            "space",
            vec![("owner_actor_id", "owner_actor_id || 'X'".into())],
        ),
        ("concept", vec![("created_by", format!("'{}'", w.b))]),
        ("concept_alias", vec![("created_at_ms", "5".into())]),
        ("claim", vec![("text", "'forged'".into())]),
        ("claim_subject", vec![]),
        ("rel", vec![("created_by", format!("'{}'", w.b))]),
        // a new ID on an edge that exists
        ("rel", vec![("rel_id", "rel_id || 'X'".into())]),
    ];
    let dump = |table: &str| {
        w.store
            .read(|tx| -> Result<Vec<String>, KnowledgeError> {
                let cols = columns(tx, table)?;
                let list: Vec<String> = cols.iter().map(|c| format!("quote({})", c.0)).collect();
                let mut stmt = tx.prepare(&format!(
                    "SELECT {} FROM {table} ORDER BY 1",
                    list.join(" || '|' || ")
                ))?;
                let rows = stmt.query_map([], |r| r.get(0))?;
                Ok(rows.collect::<Result<_, _>>()?)
            })
            .unwrap()
    };
    for (table, change) in &cases {
        let before = dump(table);
        let cols = w.store.read(|tx| columns(tx, table)).unwrap();
        let values: Vec<String> = cols
            .iter()
            .map(|(name, _)| {
                change
                    .iter()
                    .find(|(c, _)| c == name)
                    .map_or_else(|| name.clone(), |(_, v)| v.clone())
            })
            .collect();
        let sql = format!(
            "INSERT OR REPLACE INTO {table} SELECT {} FROM {table} ORDER BY rowid DESC LIMIT 1",
            values.join(", ")
        );
        assert!(raw(&w, &sql).is_err(), "must be refused: {sql}");
        assert_eq!(dump(table), before, "{sql}");
    }
    assert_eq!(count(&w, "rel"), 1);
}

#[test]
fn a_mutual_relation_is_one_edge_in_either_direction() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let x = claim(&w, &sa, w.space_a, "x", w.a);
    let y = claim(&w, &sa, w.space_a, "y", w.a);
    let regen = |props: &[NewRelation<'_>]| {
        w.store
            .write(|tx| {
                rikuri_knowledge::regenerate_derived(
                    tx,
                    &sa,
                    &w.ids,
                    now(),
                    w.space_a,
                    "extractor-v1",
                    props,
                )
            })
            .unwrap()
    };
    for kind in [RelationType::Contradicts, RelationType::RelatedTo] {
        let forward = derived(&w, kind, x.id, y.id);
        let backward = derived(&w, kind, y.id, x.id);
        // both directions in one run are one proposal
        let r = regen(&[forward.clone(), backward.clone()]);
        assert_eq!((r.inserted, r.kept), (1, 0), "{kind}");
        // turning it round neither adds a row nor drops the old one
        let r = regen(std::slice::from_ref(&backward));
        assert_eq!((r.inserted, r.kept, r.removed), (0, 1, 0), "{kind}");
        let row = w
            .store
            .read(|tx| rikuri_knowledge::relations_of(tx, &sa, Node::Claim(x.id), 10))
            .unwrap()
            .into_iter()
            .find(|r| r.kind == kind)
            .unwrap();
        w.store
            .write(|tx| {
                rikuri_knowledge::review_relation(
                    tx,
                    &sa,
                    now(),
                    row.id,
                    ReviewDecision::Reject,
                    w.a,
                )
            })
            .unwrap();
        // a rejected edge does not come back the other way round
        let r = regen(std::slice::from_ref(&backward));
        assert_eq!((r.inserted, r.kept, r.removed), (0, 1, 0), "{kind}");
        assert!(
            matches!(
                relate(&w, &sa, &backward),
                Err(KnowledgeError::AlreadyExists(_))
            ),
            "{kind}"
        );
        // and the schema holds the same rule for raw SQL
        let sql = rel_insert(
            &w,
            "rel_BACK",
            y.id,
            x.id,
            &[("rel_type", format!("'{kind}'"))],
        );
        assert!(raw(&w, &sql).is_err(), "{sql}");
        // start clean for the next kind
        assert_eq!(regen(&[]).removed, 0);
    }
    // a directed relation still has two directions
    for (from, to) in [(x.id, y.id), (y.id, x.id)] {
        relate(&w, &sa, &derived(&w, RelationType::Supports, from, to)).unwrap();
    }
}

#[test]
fn a_stored_permille_above_1000_is_corrupt() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let k = claim(&w, &sa, w.space_a, "k", w.a);
    w.store
        .write(|tx| -> Result<(), KnowledgeError> {
            tx.execute_batch(
                "PRAGMA ignore_check_constraints = ON; DROP TRIGGER claim_content_immutable;",
            )?;
            tx.execute(
                "UPDATE claim SET confidence_permille = 1001, confidence_by = asserted_by",
                [],
            )?;
            tx.execute_batch("PRAGMA ignore_check_constraints = OFF;")?;
            Ok(())
        })
        .unwrap();
    let r = w
        .store
        .read(|tx| rikuri_knowledge::get_claim(tx, &sa, k.id));
    assert!(matches!(r, Err(KnowledgeError::Corrupt(_))), "{r:?}");
}

// ------------------------------------------------ verifier round 1

/// ADR 0017: received content "cannot raise its own … accepted status".
#[test]
fn an_imported_relation_waits_for_a_person_and_survives_rebuilds() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let x = claim(&w, &sa, w.space_a, "x", w.a);
    let y = claim(&w, &sa, w.space_a, "y", w.a);
    let imported = relate(
        &w,
        &sa,
        &new_rel(
            w.space_a,
            RelationType::Contradicts,
            Node::Claim(x.id),
            Node::Claim(y.id),
            RelationOrigin::Imported,
            w.b,
        ),
    )
    .unwrap();
    assert_eq!(imported.status, RelationStatus::Proposed);
    let opposing = || {
        w.store
            .read(|tx| rikuri_knowledge::opposing_claims(tx, &sa, x.id))
            .unwrap()
            .len()
    };
    assert_eq!(opposing(), 0, "an import alone is not an opposing view");
    // a rebuild removes its own proposals only
    let r = w
        .store
        .write(|tx| {
            rikuri_knowledge::regenerate_derived(
                tx,
                &sa,
                &w.ids,
                now(),
                w.space_a,
                "extractor-v1",
                &[],
            )
        })
        .unwrap();
    assert_eq!(r.removed, 0);
    let stored = w
        .store
        .read(|tx| rikuri_knowledge::get_relation(tx, &sa, imported.id))
        .unwrap();
    assert_eq!(stored, Some(imported.clone()));
    w.store
        .write(|tx| {
            rikuri_knowledge::review_relation(
                tx,
                &sa,
                now(),
                imported.id,
                ReviewDecision::Accept,
                w.a,
            )
        })
        .unwrap();
    assert_eq!(opposing(), 1);
}

#[test]
fn acceptance_needs_a_reviewer_and_a_review_cannot_be_erased() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let x = claim(&w, &sa, w.space_a, "x", w.a);
    let y = claim(&w, &sa, w.space_a, "y", w.a);
    let guess = relate(&w, &sa, &derived(&w, RelationType::Supports, x.id, y.id)).unwrap();
    for status in ["accepted", "rejected"] {
        let sql = format!("UPDATE rel SET status = '{status}'");
        assert!(raw(&w, &sql).is_err(), "no reviewer: {sql}");
    }
    w.store
        .write(|tx| {
            rikuri_knowledge::review_relation(tx, &sa, now(), guess.id, ReviewDecision::Reject, w.a)
        })
        .unwrap();
    let erase = "UPDATE rel SET status = 'proposed', reviewed_by = NULL, reviewed_at_ms = NULL";
    assert!(raw(&w, erase).is_err(), "a rejection must not be undone");
}

/// Stage Plan S01.14: "every knowledge row carries `space_id` and
/// `created_by`".
#[test]
fn every_knowledge_table_names_a_space_and_an_author() {
    let w = world().unwrap();
    for table in ["concept", "concept_alias", "claim", "rel", "grant"] {
        let cols = w.store.read(|tx| columns(tx, table)).unwrap();
        for needed in ["space_id", "created_by"] {
            assert!(cols.iter().any(|(c, _)| c == needed), "{table}.{needed}");
        }
    }
}

// ------------------------------------------------ coverage, 2026-12-22

/// Tries to change every column of every knowledge table with an UPDATE. A
/// column added later is covered without touching this test: it is refused,
/// or it is named here as one that may change.
#[test]
fn every_column_is_immutable_except_the_named_ones() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let c = concept(&w, &sa, w.space_a, "c", w.a);
    let k = w
        .store
        .write(|tx| {
            rikuri_knowledge::create_claim(
                tx,
                &sa,
                &w.ids,
                now(),
                &new_claim(w.space_a, "k", &[c.id], w.a),
            )
        })
        .unwrap();
    w.store
        .write(|tx| rikuri_knowledge::add_alias(tx, &sa, now(), c.id, "alias", "en", w.a))
        .unwrap();
    relate(
        &w,
        &sa,
        &new_rel(
            w.space_a,
            RelationType::Uses,
            Node::Claim(k.id),
            Node::Concept(c.id),
            RelationOrigin::Human,
            w.a,
        ),
    )
    .unwrap();
    let tables: [(&str, &[&str]); 6] = [
        ("space", &[]),
        ("concept", &["status", "merged_into", "premerge_status"]),
        ("concept_alias", &[]),
        ("claim", &["status", "superseded_by"]),
        ("claim_subject", &[]),
        ("rel", &["status", "reviewed_by", "reviewed_at_ms"]),
    ];
    let mut tried = 0;
    for (table, may_change) in tables {
        assert!(count(&w, table) > 0, "{table} needs a row to change");
        for (column, kind) in w.store.read(|tx| columns(tx, table)).unwrap() {
            if may_change.contains(&column.as_str()) {
                continue;
            }
            let value = if kind == "INTEGER" { "7" } else { "'changed'" };
            let sql = format!("UPDATE {table} SET {column} = {value}");
            let error = raw(&w, &sql).unwrap_err().to_string();
            // the trigger's own words, not a CHECK or foreign key that
            // happens to refuse this particular value
            assert!(
                error.contains("immutable") || error.contains("never changes"),
                "{sql}: {error}"
            );
            tried += 1;
        }
    }
    assert_eq!(tried, 5 + 8 + 6 + 15 + 3 + 22);
}

/// The limits and value lists the first schema test does not reach, each a
/// single defect against a sound control row.
#[test]
fn the_schema_holds_every_limit_and_value_list() {
    let w = world().unwrap();
    let (sa, sb) = (scope_of(&w, w.a), scope_of(&w, w.b));
    let c1 = concept(&w, &sa, w.space_a, "c1", w.a);
    let c2 = concept(&w, &sa, w.space_a, "c2", w.a);
    let cb = concept(&w, &sb, w.space_b, "cb", w.b);
    let k = claim(&w, &sa, w.space_a, "k", w.a);
    let k2 = claim(&w, &sa, w.space_a, "k2", w.a);
    let kb = claim(&w, &sb, w.space_b, "kb", w.b);
    let q = |s: &str| format!("'{s}'");
    let long = |n: usize| format!("'{}'", "x".repeat(n));

    let concept_row = |id: &str, set: &[(&str, String)]| {
        let mut cols = vec![
            ("concept_id", q(id)),
            ("space_id", format!("'{}'", w.space_a)),
            ("label", q("raw")),
            ("language", q("en")),
            ("status", q("accepted")),
            ("created_by", format!("'{}'", w.a)),
            ("created_at_ms", "1".to_string()),
            ("privacy_class", q("normal")),
        ];
        override_columns(&mut cols, set);
        insert_row("concept", &cols)
    };
    let alias_row = |set: &[(&str, String)]| {
        let mut cols = vec![
            ("concept_id", format!("'{}'", c1.id)),
            ("space_id", format!("'{}'", w.space_a)),
            ("alias", q("raw")),
            ("language", q("en")),
            ("created_by", format!("'{}'", w.a)),
            ("created_at_ms", "1".to_string()),
        ];
        override_columns(&mut cols, set);
        insert_row("concept_alias", &cols)
    };
    let space_row = |id: &str, name: String| {
        insert_row(
            "space",
            &[
                ("space_id", q(id)),
                ("owner_actor_id", q(&format!("actor_{id}"))),
                ("kind", q("personal")),
                ("name", name),
                ("created_at_ms", "1".to_string()),
            ],
        )
    };
    let rel = |id: &str, set: &[(&str, String)]| rel_insert(&w, id, k.id, k2.id, set);
    let between_concepts = |id: &str, from: String, to: String, extra: &[(&str, String)]| {
        let mut set = vec![
            ("from_claim_id", "NULL".to_string()),
            ("to_claim_id", "NULL".to_string()),
            ("from_concept_id", from),
            ("to_concept_id", to),
        ];
        set.extend_from_slice(extra);
        rel_insert(&w, id, k.id, k2.id, &set)
    };
    let (c1q, c2q, cbq) = (
        format!("'{}'", c1.id),
        format!("'{}'", c2.id),
        format!("'{}'", cb.id),
    );

    // controls, at the limits where there is one
    for sql in [
        space_row("S_OK", long(200)),
        concept_row("C_OK", &[("label", long(200)), ("language", long(35))]),
        alias_row(&[("alias", long(200)), ("language", long(35))]),
        claim_insert(
            &w,
            "K_OK",
            &[
                ("text", long(4000)),
                ("origin_node", long(100)),
                ("confidence_permille", "1000".into()),
                ("confidence_by", q("actor_R")),
                ("valid_from_ms", "5".into()),
                ("valid_to_ms", "5".into()),
            ],
        ),
        rel(
            "R_OK",
            &[
                ("rel_type", q("uses")),
                ("origin", q("derived")),
                ("derived_by", long(100)),
                ("status", q("proposed")),
                ("strength_permille", "1000".into()),
            ],
        ),
        between_concepts("R_OK2", c1q.clone(), c2q.clone(), &[]),
    ] {
        raw(&w, &sql).unwrap_or_else(|e| panic!("control refused: {e}: {sql}"));
    }

    let mut refused = vec![
        space_row("S1", q("")),
        space_row("S2", long(201)),
        concept_row("C1", &[("label", q(""))]),
        concept_row("C2", &[("label", long(201))]),
        concept_row("C3", &[("language", q("e"))]),
        concept_row("C4", &[("language", long(36))]),
        concept_row("C5", &[("status", q("retired"))]),
        concept_row("C6", &[("privacy_class", q("public"))]),
        concept_row("C7", &[("space_id", q("space_none"))]),
        concept_row(
            "C8",
            &[
                ("status", q("merged")),
                ("merged_into", q("C8")),
                ("premerge_status", q("accepted")),
            ],
        ),
        concept_row(
            "C9",
            &[
                ("status", q("merged")),
                ("merged_into", c1q.clone()),
                ("premerge_status", q("merged")),
            ],
        ),
        concept_row(
            "CA",
            &[("status", q("merged")), ("merged_into", c1q.clone())],
        ),
        concept_row("CB", &[("premerge_status", q("accepted"))]),
        concept_row(
            "CC",
            &[
                ("merged_into", c1q.clone()),
                ("premerge_status", q("accepted")),
            ],
        ),
        alias_row(&[("alias", q(""))]),
        alias_row(&[("alias", long(201))]),
        alias_row(&[("language", q("e"))]),
        alias_row(&[("language", long(36))]),
        alias_row(&[("concept_id", cbq.clone())]),
        claim_insert(&w, "K1", &[("text", long(4001))]),
        claim_insert(&w, "K2", &[("origin_node", q(""))]),
        claim_insert(&w, "K3", &[("origin_node", long(101))]),
        claim_insert(
            &w,
            "K4",
            &[
                ("confidence_permille", "1001".into()),
                ("confidence_by", q("actor_R")),
            ],
        ),
        claim_insert(
            &w,
            "K5",
            &[
                ("confidence_permille", "-1".into()),
                ("confidence_by", q("actor_R")),
            ],
        ),
        claim_insert(&w, "K6", &[("confidence_by", q("actor_R"))]),
        claim_insert(&w, "K7", &[("superseded_by", format!("'{}'", k.id))]),
        claim_insert(
            &w,
            "K8",
            &[
                ("status", q("superseded")),
                ("superseded_by", format!("'{}'", kb.id)),
            ],
        ),
        format!(
            "INSERT INTO claim_subject (claim_id, concept_id, space_id) VALUES ('{}', {c1q}, '{}')",
            kb.id, w.space_a
        ),
        rel("R1", &[("to_claim_id", "NULL".into())]),
        rel("R2", &[("to_concept_id", c1q.clone())]),
        rel("R3", &[("strength_permille", "-1".into())]),
        rel("R4", &[("status", q("maybe"))]),
        rel("R5", &[("privacy_class", q("public"))]),
        rel("R6", &[("reviewed_at_ms", "1".into())]),
        rel(
            "R7",
            &[
                ("origin", q("derived")),
                ("status", q("proposed")),
                ("derived_by", q("")),
            ],
        ),
        rel(
            "R8",
            &[
                ("origin", q("derived")),
                ("status", q("proposed")),
                ("derived_by", long(101)),
            ],
        ),
        between_concepts("R9", c1q.clone(), c1q.clone(), &[]),
        between_concepts("RA", cbq.clone(), c1q.clone(), &[]),
        between_concepts("RB", c2q.clone(), cbq.clone(), &[]),
    ];
    for stance in ["supports", "contradicts", "qualifies", "supersedes"] {
        let kind = [("rel_type", q(stance))];
        refused.push(between_concepts("RC", c1q.clone(), c2q.clone(), &kind));
        // one claim end is not enough
        refused.push(rel(
            "RD",
            &[
                ("rel_type", q(stance)),
                ("to_claim_id", "NULL".into()),
                ("to_concept_id", c1q.clone()),
            ],
        ));
        refused.push(rel(
            "RE",
            &[
                ("rel_type", q(stance)),
                ("from_claim_id", "NULL".into()),
                ("from_concept_id", c1q.clone()),
            ],
        ));
    }
    for sql in &refused {
        assert!(raw(&w, sql).is_err(), "the schema must refuse: {sql}");
    }
    assert_eq!(count(&w, "rel"), 2, "only the controls exist");
}

#[test]
fn claims_about_a_merged_group_are_listed_oldest_first_and_once() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let main = concept(&w, &sa, w.space_a, "main", w.a).id;
    let dup = concept(&w, &sa, w.space_a, "dup", w.a).id;
    let about = |text: &str, subjects: &[ConceptId]| {
        w.store
            .write(|tx| {
                rikuri_knowledge::create_claim(
                    tx,
                    &sa,
                    &w.ids,
                    now(),
                    &new_claim(w.space_a, text, subjects, w.a),
                )
            })
            .unwrap()
            .id
    };
    let k = [
        about("1", &[dup]),
        about("2", &[main]),
        about("3", &[main, dup]),
        about("4", &[dup]),
    ];
    w.store
        .write(|tx| rikuri_knowledge::merge_concepts(tx, &sa, dup, main))
        .unwrap();
    for asked in [main, dup] {
        for limit in [2, 10] {
            let got: Vec<ClaimId> = w
                .store
                .read(|tx| rikuri_knowledge::claims_about(tx, &sa, asked, limit))
                .unwrap()
                .iter()
                .map(|c| c.id)
                .collect();
            let want: Vec<ClaimId> = k
                .iter()
                .copied()
                .take(usize::try_from(limit).unwrap())
                .collect();
            assert_eq!(got, want);
        }
    }
}

// ------------------------------------------------ property: isolation

#[derive(Debug, Clone)]
enum Op {
    Concept { b: bool, label: u8 },
    Claim { b: bool, text: u8 },
}

fn ops() -> impl Strategy<Value = Vec<Op>> {
    proptest::collection::vec(
        prop_oneof![
            (any::<bool>(), 0u8..4).prop_map(|(b, label)| Op::Concept { b, label }),
            (any::<bool>(), 0u8..4).prop_map(|(b, text)| Op::Claim { b, text }),
        ],
        0..14,
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Whatever two people write, each sees exactly their own rows, found by
    /// any read, and the two views add up to everything stored.
    #[test]
    fn each_scope_sees_exactly_its_own_rows(plan in ops()) {
        let w = world().unwrap();
        let (sa, sb) = (scope_of(&w, w.a), scope_of(&w, w.b));
        let (mut mine_c, mut theirs_c, mut mine_k, mut theirs_k) = (vec![], vec![], vec![], vec![]);
        for op in &plan {
            match op {
                Op::Concept { b, label } => {
                    let (scope, space, by, sink) = if *b { (&sb, w.space_b, w.b, &mut theirs_c) } else { (&sa, w.space_a, w.a, &mut mine_c) };
                    let name = format!("label{label}");
                    let c = w.store.write(|tx| rikuri_knowledge::create_concept(tx, scope, &w.ids, now(), &new_concept(space, &name, by))).unwrap();
                    sink.push(c.id);
                }
                Op::Claim { b, text } => {
                    let (scope, space, by, sink) = if *b { (&sb, w.space_b, w.b, &mut theirs_k) } else { (&sa, w.space_a, w.a, &mut mine_k) };
                    let t = format!("text{text}");
                    let k = w.store.write(|tx| rikuri_knowledge::create_claim(tx, scope, &w.ids, now(), &new_claim(space, &t, &[], by))).unwrap();
                    sink.push(k.id);
                }
            }
        }
        let ids = |v: Vec<rikuri_knowledge::Concept>| v.into_iter().map(|c| c.id).collect::<Vec<_>>();
        let seen_a = ids(w.store.read(|tx| rikuri_knowledge::list_concepts(tx, &sa, u32::MAX)).unwrap());
        let seen_b = ids(w.store.read(|tx| rikuri_knowledge::list_concepts(tx, &sb, u32::MAX)).unwrap());
        prop_assert_eq!(&seen_a, &mine_c);
        prop_assert_eq!(&seen_b, &theirs_c);
        prop_assert_eq!(seen_a.len() + seen_b.len(), usize::try_from(count(&w, "concept")).unwrap());
        let kids = |v: Vec<rikuri_knowledge::Claim>| v.into_iter().map(|c| c.id).collect::<Vec<_>>();
        prop_assert_eq!(kids(w.store.read(|tx| rikuri_knowledge::list_claims(tx, &sa, u32::MAX)).unwrap()), mine_k.clone());
        prop_assert_eq!(kids(w.store.read(|tx| rikuri_knowledge::list_claims(tx, &sb, u32::MAX)).unwrap()), theirs_k.clone());
        // a limit applies after the scope, so a small limit still returns only own rows
        let first_a = ids(w.store.read(|tx| rikuri_knowledge::list_concepts(tx, &sa, 1)).unwrap());
        prop_assert_eq!(first_a, mine_c.iter().take(1).copied().collect::<Vec<_>>());
        // no foreign ID is ever readable
        for id in &theirs_c { prop_assert!(w.store.read(|tx| rikuri_knowledge::get_concept(tx, &sa, *id)).unwrap().is_none()); }
        for id in &theirs_k { prop_assert!(w.store.read(|tx| rikuri_knowledge::get_claim(tx, &sa, *id)).unwrap().is_none()); }
    }
}

// ------------------------------------------------ property: rebuilds

const KINDS: [RelationType; 3] = [
    RelationType::RelatedTo,
    RelationType::Supports,
    RelationType::Uses,
];

#[derive(Debug, Clone)]
enum Step {
    /// One extractor's run, proposing these edges: (kind, from, to).
    Rebuild {
        second: bool,
        edges: Vec<(usize, usize, usize)>,
    },
    /// A person adds an edge.
    Human(usize, usize, usize),
    /// A person decides on the n-th stored relation.
    Review { nth: usize, accept: bool },
}

fn edge() -> impl Strategy<Value = (usize, usize, usize)> {
    (0usize..3, 0usize..4, 1usize..4).prop_map(|(kind, from, step)| (kind, from, (from + step) % 4))
}

fn steps() -> impl Strategy<Value = Vec<Step>> {
    proptest::collection::vec(
        prop_oneof![
            3 => (any::<bool>(), proptest::collection::vec(edge(), 0..5))
                .prop_map(|(second, edges)| Step::Rebuild { second, edges }),
            1 => edge().prop_map(|(k, f, t)| Step::Human(k, f, t)),
            2 => (0usize..12, any::<bool>())
                .prop_map(|(nth, accept)| Step::Review { nth, accept }),
        ],
        1..12,
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// T01.18: whatever order rebuilds, human edges and reviews come in, a
    /// rebuild changes no stored row (ID, space, author or anything else),
    /// removes only its own extractor's unreviewed proposals that it no
    /// longer makes, and never adds a second row for an edge.
    #[test]
    fn a_rebuild_never_changes_a_row_or_loses_a_decision(plan in steps()) {
        let w = world().unwrap();
        let sa = scope_of(&w, w.a);
        let k: Vec<ClaimId> = (0..4)
            .map(|i| claim(&w, &sa, w.space_a, &format!("k{i}"), w.a).id)
            .collect();
        let all = || {
            let mut rows = std::collections::BTreeMap::new();
            for id in &k {
                for r in w
                    .store
                    .read(|tx| rikuri_knowledge::relations_of(tx, &sa, Node::Claim(*id), u32::MAX))
                    .unwrap()
                {
                    rows.insert(r.id, r);
                }
            }
            rows
        };
        // the same edge, whichever way round a mutual one was written
        let same = |r: &rikuri_knowledge::Relation, kind: RelationType, f: ClaimId, t: ClaimId| {
            let (f, t) = (Node::Claim(f), Node::Claim(t));
            r.kind == kind
                && ((r.from, r.to) == (f, t)
                    || (kind == RelationType::RelatedTo && (r.from, r.to) == (t, f)))
        };
        for step in &plan {
            let before = all();
            match step {
                Step::Human(kind, f, t) => {
                    let new = new_rel(
                        w.space_a, KINDS[*kind], Node::Claim(k[*f]), Node::Claim(k[*t]),
                        RelationOrigin::Human, w.b,
                    );
                    let known = before.values().any(|r| same(r, KINDS[*kind], k[*f], k[*t]));
                    let refused =
                        matches!(relate(&w, &sa, &new), Err(KnowledgeError::AlreadyExists(_)));
                    prop_assert_eq!(refused, known);
                }
                Step::Review { nth, accept } => {
                    if let Some(id) = before.keys().nth(*nth).copied() {
                        let d = if *accept { ReviewDecision::Accept } else { ReviewDecision::Reject };
                        // deciding the same thing twice is refused; both are fine here
                        let _ = w.store.write(|tx| {
                            rikuri_knowledge::review_relation(tx, &sa, now(), id, d, w.a)
                        });
                    }
                }
                Step::Rebuild { second, edges } => {
                    let tag = if *second { "extractor-v2" } else { "extractor-v1" };
                    let proposals: Vec<_> = edges
                        .iter()
                        .map(|(kind, f, t)| {
                            let mut p = derived(&w, KINDS[*kind], k[*f], k[*t]);
                            p.derived_by = Some(tag);
                            p
                        })
                        .collect();
                    let report = w
                        .store
                        .write(|tx| {
                            rikuri_knowledge::regenerate_derived(
                                tx, &sa, &w.ids, now(), w.space_a, tag, &proposals,
                            )
                        })
                        .unwrap();
                    let after = all();
                    let wanted = |r: &rikuri_knowledge::Relation| {
                        edges.iter().any(|(kind, f, t)| same(r, KINDS[*kind], k[*f], k[*t]))
                    };
                    let mut removed = 0;
                    for (id, row) in &before {
                        let stale = row.status == RelationStatus::Proposed
                            && row.derived_by.as_deref() == Some(tag)
                            && !wanted(row);
                        if stale {
                            removed += 1;
                            prop_assert!(!after.contains_key(id));
                        } else {
                            prop_assert_eq!(after.get(id), Some(row));
                        }
                    }
                    prop_assert_eq!(report.removed, removed);
                    let fresh: Vec<_> =
                        after.iter().filter(|(id, _)| !before.contains_key(id)).collect();
                    prop_assert_eq!(usize::try_from(report.inserted).unwrap(), fresh.len());
                    for (_, row) in fresh {
                        prop_assert!(wanted(row));
                        prop_assert_eq!(row.status, RelationStatus::Proposed);
                    }
                    // every proposal has exactly one row
                    for (kind, f, t) in edges {
                        let n = after.values().filter(|r| same(r, KINDS[*kind], k[*f], k[*t])).count();
                        prop_assert_eq!(n, 1);
                    }
                }
            }
        }
    }
}

// ------------------------------------------------------- corrections

/// A correction of `id` by A at `at`, with this strength and period.
#[cfg(test)]
fn correct(
    w: &World,
    scope: &SpaceScope,
    id: RelationId,
    strength: Option<u16>,
    period: (Option<i64>, Option<i64>),
) -> Result<(rikuri_knowledge::Relation, rikuri_knowledge::Relation), KnowledgeError> {
    w.store.write(|tx| {
        rikuri_knowledge::correct_relation(
            tx,
            scope,
            &w.ids,
            Timestamp(now().0 + 5),
            id,
            &rikuri_knowledge::Correction {
                strength_permille: strength,
                valid_from: period.0.map(Timestamp),
                valid_to: period.1.map(Timestamp),
                corrected_by: w.a,
                deletion_unit: None,
            },
        )
    })
}

/// T01.18, "regenerating derived relations keeps human-corrected rows": the
/// guess stays, crossed out, the person's version stands beside it, and no
/// rebuild brings the guess back, from this extractor or another.
#[test]
fn a_corrected_guess_stays_crossed_out_beside_the_correction() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let x = claim(&w, &sa, w.space_a, "x", w.a);
    let y = claim(&w, &sa, w.space_a, "y", w.a);
    let mut p = derived(&w, RelationType::Contradicts, x.id, y.id);
    p.strength_permille = Some(900);
    p.valid_from = Some(Timestamp(1));
    p.privacy_class = PrivacyClass::Private;
    let regen = |tag: &'static str, p: &[NewRelation<'static>]| {
        let mut p = p.to_vec();
        p.iter_mut().for_each(|p| p.derived_by = Some(tag));
        w.store
            .write(|tx| {
                rikuri_knowledge::regenerate_derived(tx, &sa, &w.ids, now(), w.space_a, tag, &p)
            })
            .unwrap()
    };
    let get = |id| {
        w.store
            .read(|tx| rikuri_knowledge::get_relation(tx, &sa, id))
            .unwrap()
            .unwrap()
    };
    let corrected_by = |id| {
        w.store
            .read(|tx| rikuri_knowledge::correction_of(tx, &sa, id))
            .unwrap()
    };
    regen("v1", std::slice::from_ref(&p));
    let guess = w
        .store
        .read(|tx| rikuri_knowledge::relations_of(tx, &sa, Node::Claim(x.id), 9))
        .unwrap()
        .remove(0);
    assert_eq!(corrected_by(guess.id), None);

    let (old, new) = correct(&w, &sa, guess.id, Some(300), (Some(1), None)).unwrap();
    assert_eq!((&old, &new), (&get(guess.id), &get(new.id)));
    assert_eq!(
        old,
        rikuri_knowledge::Relation {
            status: RelationStatus::Rejected,
            reviewed_by: Some(w.a),
            reviewed_at: Some(Timestamp(now().0 + 5)),
            ..guess.clone()
        },
        "nothing else of the guess changed"
    );
    assert_eq!(
        new,
        rikuri_knowledge::Relation {
            id: new.id,
            strength_permille: Some(300),
            origin: RelationOrigin::Human,
            status: RelationStatus::Accepted,
            derived_by: None,
            created_at: Timestamp(now().0 + 5),
            corrects: Some(guess.id),
            ..guess.clone()
        }
    );
    assert_eq!(corrected_by(guess.id), Some(new.id));

    // both are listed, and only the correction counts
    let listed = w
        .store
        .read(|tx| rikuri_knowledge::relations_of(tx, &sa, Node::Claim(y.id), 9))
        .unwrap();
    assert_eq!(listed, [old, new.clone()]);
    let against = w
        .store
        .read(|tx| rikuri_knowledge::opposing_claims(tx, &sa, x.id))
        .unwrap();
    assert_eq!(against.len(), 1);
    assert_eq!(against[0].relation, new);

    // rebuilds: with the guess, turned round, by another extractor, without
    let turned = derived(&w, RelationType::Contradicts, y.id, x.id);
    for (tag, p) in [
        ("v1", vec![p.clone()]),
        ("v1", vec![turned]),
        ("v2", vec![p]),
        ("v1", vec![]),
    ] {
        let r = regen(tag, &p);
        let kept = u32::try_from(p.len()).unwrap();
        assert_eq!((r.inserted, r.kept, r.removed), (0, kept, 0), "{tag}");
    }
    assert_eq!(count(&w, "rel"), 2);
}

#[test]
fn correction_rules() {
    let w = world().unwrap();
    let (sa, sb) = (scope_of(&w, w.a), scope_of(&w, w.b));
    let x = claim(&w, &sa, w.space_a, "x", w.a);
    let y = claim(&w, &sa, w.space_a, "y", w.a);
    let (from, to) = (Node::Claim(x.id), Node::Claim(y.id));
    let mine = new_rel(
        w.space_a,
        RelationType::Uses,
        from,
        to,
        RelationOrigin::Human,
        w.a,
    );
    let first = relate(&w, &sa, &mine).unwrap();
    let none = (None, None);
    let review = |id, decision| {
        w.store
            .write(|tx| rikuri_knowledge::review_relation(tx, &sa, now(), id, decision, w.a))
    };

    // refused, with nothing changed
    let nobody = RelationId::generate(&w.ids).unwrap();
    assert!(is_not_found(correct(&w, &sa, nobody, Some(1), none)));
    assert!(is_not_found(correct(&w, &sb, first.id, Some(1), none)));
    assert!(is_not_found(w.store.read(|tx| {
        rikuri_knowledge::correction_of(tx, &sb, first.id)
    })));
    for (strength, period) in [
        (None, none),                  // nothing changes
        (Some(1001), none),            // out of range
        (Some(1), (Some(9), Some(8))), // ends before it starts
    ] {
        let r = correct(&w, &sa, first.id, strength, period);
        assert!(matches!(r, Err(KnowledgeError::Invalid(_))), "{r:?}");
    }
    let unchanged = w
        .store
        .read(|tx| rikuri_knowledge::get_relation(tx, &sa, first.id))
        .unwrap();
    assert_eq!(unchanged.as_ref(), Some(&first));

    // each of the three values alone is a change; a correction is corrected
    // in turn, and one already corrected is not
    let mut newest = first.id;
    for (strength, period) in [
        (Some(1), none),
        (Some(1), (Some(5), None)),
        (Some(1), (Some(5), Some(6))),
        (None, none),
    ] {
        let (_, new) = correct(&w, &sa, newest, strength, period).unwrap();
        let again = correct(&w, &sa, newest, Some(77), none);
        assert!(
            matches!(again, Err(KnowledgeError::Conflict(_))),
            "{again:?}"
        );
        let revive = review(newest, ReviewDecision::Accept);
        assert!(
            matches!(revive, Err(KnowledgeError::Conflict(_))),
            "{revive:?}"
        );
        newest = new.id;
    }
    let live = "rel WHERE status = 'accepted'";
    assert_eq!((count(&w, "rel"), count(&w, live)), (5, 1));

    // the newest can be rejected and accepted again, or corrected while
    // rejected; the edge still cannot be added a second time
    review(newest, ReviewDecision::Reject).unwrap();
    assert_eq!(count(&w, live), 0);
    assert!(matches!(
        relate(&w, &sa, &mine),
        Err(KnowledgeError::AlreadyExists(_))
    ));
    review(newest, ReviewDecision::Accept).unwrap();
    review(newest, ReviewDecision::Reject).unwrap();
    let (_, last) = correct(&w, &sa, newest, Some(9), none).unwrap();
    assert_eq!(last.status, RelationStatus::Accepted);
    assert_eq!(count(&w, live), 1);
    // rejecting the old one says nothing new
    assert!(matches!(
        review(newest, ReviewDecision::Reject),
        Err(KnowledgeError::Conflict(_))
    ));
}

/// The schema holds the chain by itself, whatever writes to it.
#[test]
fn the_schema_refuses_a_malformed_correction() {
    let w = world().unwrap();
    let (sa, sb) = (scope_of(&w, w.a), scope_of(&w, w.b));
    let [x, y, z] = ["x", "y", "z"].map(|t| claim(&w, &sa, w.space_a, t, w.a).id);
    let edge = |from, to| {
        let (from, to) = (Node::Claim(from), Node::Claim(to));
        new_rel(
            w.space_a,
            RelationType::RelatedTo,
            from,
            to,
            RelationOrigin::Human,
            w.a,
        )
    };
    let live = relate(&w, &sa, &edge(x, y)).unwrap().id;
    let id = "rel_01ARZ3NDEKTSV4RRFFQ69G5FAV";
    let row = |from, to, set: &[(&str, String)]| rel_insert(&w, id, from, to, set);
    let points_at = |r: RelationId| ("corrects", format!("'{r}'"));
    let refused = |sql: &str, reason: &str| {
        let e = raw(&w, sql).unwrap_err().to_string();
        assert!(e.contains(reason), "{sql}: {e}");
    };
    let edge_rule = "needs a rejected relation of the same edge";
    refused(&row(x, y, &[points_at(live)]), edge_rule);
    w.store
        .write(|tx| {
            let no = ReviewDecision::Reject;
            rikuri_knowledge::review_relation(tx, &sa, now(), live, no, w.a)
        })
        .unwrap();
    let theirs = claim(&w, &sb, w.space_b, "t", w.b).id;
    for sql in [
        row(x, z, &[points_at(live)]),
        row(z, y, &[points_at(live)]),
        row(y, x, &[points_at(live)]),
        row(x, y, &[points_at(live), ("rel_type", "'uses'".into())]),
        row(
            theirs,
            theirs,
            &[points_at(live), ("space_id", format!("'{}'", w.space_b))],
        ),
        row(x, y, &[("corrects", format!("'{id}'"))]),
    ] {
        refused(&sql, edge_rule);
    }
    // only a person corrects
    let imported = [
        points_at(live),
        ("origin", "'imported'".into()),
        ("status", "'proposed'".into()),
    ];
    refused(&row(x, y, &imported), "CHECK");

    // the control: exactly this row, once
    let good = row(x, y, &[points_at(live)]);
    raw(&w, &good).unwrap();
    let second = good.replace(id, "rel_01ARZ3NDEKTSV4RRFFQ69G5FAW");
    refused(&second, "already exists");
    refused(
        &second.replace("INSERT INTO", "INSERT OR REPLACE INTO"),
        "already exists",
    );
    for (from, to) in [(x, y), (y, x)] {
        let root = row(from, to, &[]).replace(id, "rel_01ARZ3NDEKTSV4RRFFQ69G5FAX");
        refused(&root, "already exists");
    }
    for status in ["accepted", "proposed"] {
        refused(
            &format!("UPDATE rel SET status = '{status}' WHERE rel_id = '{live}'"),
            "a corrected relation stays rejected",
        );
    }
    refused(
        &format!("UPDATE rel SET corrects = NULL WHERE rel_id = '{id}'"),
        "never changes",
    );
    refused(
        &format!("DELETE FROM rel WHERE rel_id = '{live}'"),
        "FOREIGN KEY",
    );
    assert_eq!(count(&w, "rel"), 2);
}

/// A store at version 1, with a relation in every state, upgrades with each
/// row as it was, and its relations can then be corrected.
#[test]
fn a_version_1_store_upgrades_with_its_relations_unchanged() {
    use rikuri_storage::Migrations;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state/rikuri.db");
    let open = |m: &'static Migrations| {
        Store::open(&path, Box::new(FixtureClock::fixed(T0_TIME)), &[m]).unwrap()
    };
    static V1: Migrations = Migrations {
        component: rikuri_knowledge::MIGRATIONS.component,
        list: rikuri_knowledge::MIGRATIONS.list.split_at(1).0,
    };
    let dump = |store: &Store| {
        store
            .read(|tx| -> Result<Vec<String>, KnowledgeError> {
                let mut st = tx.prepare(
                    "SELECT json_array(rel_id, space_id, rel_type, from_claim_id, to_claim_id,
                         strength_permille, origin, status, asserted_by, created_by, derived_by,
                         reviewed_by, reviewed_at_ms, valid_from_ms, valid_to_ms, created_at_ms,
                         privacy_class, deletion_unit_id) FROM rel ORDER BY rel_id",
                )?;
                let rows = st.query_map([], |r| r.get(0))?;
                Ok(rows.collect::<Result<_, _>>()?)
            })
            .unwrap()
    };
    let store = open(&V1);
    let ids = FixtureIds::sequential(T0);
    let a = ActorId::generate(&ids).unwrap();
    let space = store
        .write(|tx| rikuri_knowledge::create_personal_space(tx, &ids, now(), a, "A"))
        .unwrap()
        .id;
    let scope = store.read(|tx| SpaceScope::for_owner(tx, a)).unwrap();
    let k = store
        .write(|tx| {
            ["x", "y"]
                .into_iter()
                .map(|t| {
                    let new = new_claim(space, t, &[], a);
                    rikuri_knowledge::create_claim(tx, &scope, &ids, now(), &new).map(|c| c.id)
                })
                .collect::<Result<Vec<_>, _>>()
        })
        .unwrap();
    store
        .write(|tx| -> Result<(), rikuri_storage::StorageError> {
            for (i, (kind, origin, status, by, review)) in [
                ("uses", "human", "accepted", "NULL", false),
                ("part_of", "human", "rejected", "NULL", true),
                ("supports", "derived", "proposed", "'m'", false),
                ("qualifies", "derived", "rejected", "'m'", true),
                ("contradicts", "imported", "accepted", "NULL", true),
            ]
            .into_iter()
            .enumerate()
            {
                let reviewer = if review {
                    format!("'{a}', 3")
                } else {
                    "NULL, NULL".into()
                };
                tx.execute_batch(&format!(
                    "INSERT INTO rel (rel_id, space_id, rel_type, from_claim_id, to_claim_id,
                         strength_permille, origin, status, asserted_by, created_by, derived_by,
                         reviewed_by, reviewed_at_ms, valid_from_ms, created_at_ms, privacy_class)
                     VALUES ('rel_01ARZ3NDEKTSV4RRFFQ69G5FA{i}', '{space}', '{kind}', '{}', '{}',
                         {i}, '{origin}', '{status}', '{a}', '{a}', {by}, {reviewer}, 1, 2,
                         'private')",
                    k[0], k[1]
                ))?;
            }
            Ok(())
        })
        .unwrap();
    let before = dump(&store);
    assert_eq!(before.len(), 5);
    drop(store);

    let store = open(&rikuri_knowledge::MIGRATIONS);
    assert_eq!(dump(&store), before);
    let relations = store
        .read(|tx| rikuri_knowledge::relations_of(tx, &scope, Node::Claim(k[0]), 99))
        .unwrap();
    assert_eq!(relations.len(), 5);
    for r in relations {
        assert_eq!(r.corrects, None);
        let to = rikuri_knowledge::Correction {
            strength_permille: Some(500),
            valid_from: r.valid_from,
            valid_to: r.valid_to,
            corrected_by: a,
            deletion_unit: None,
        };
        let (_, new) = store
            .write(|tx| rikuri_knowledge::correct_relation(tx, &scope, &ids, now(), r.id, &to))
            .unwrap();
        assert_eq!((new.kind, new.privacy_class), (r.kind, r.privacy_class));
    }
    drop(store);
    // and an earlier build refuses the newer store instead of misreading it
    let old = Store::open(&path, Box::new(FixtureClock::fixed(T0_TIME)), &[&V1]);
    assert!(
        matches!(old, Err(rikuri_storage::StorageError::SchemaTooNew { .. })),
        "an earlier build opened it"
    );
}

// -------------------------------------------------------- evidence links

/// A passage or a source is one end of a relation like any other: found from
/// both sides, once per edge, corrected and rebuilt with its end kept. That
/// it exists is the sources component's to check (rikuri-sources).
#[test]
fn evidence_is_an_end_like_any_other() {
    let w = world().unwrap();
    let (sa, sb) = (scope_of(&w, w.a), scope_of(&w, w.b));
    let k = claim(&w, &sa, w.space_a, "k", w.a).id;
    let c = concept(&w, &sa, w.space_a, "c", w.a).id;
    let span = Node::Span(SourceSpanId::generate(&w.ids).unwrap());
    let source = Node::Source(SourceId::generate(&w.ids).unwrap());
    let link = |kind, from, to| new_rel(w.space_a, kind, from, to, RelationOrigin::Human, w.a);
    let of = |scope: &SpaceScope, node| {
        w.store
            .read(|tx| rikuri_knowledge::relations_of(tx, scope, node, 99))
            .unwrap()
    };
    let mut made = vec![];
    for (kind, from, to) in [
        (RelationType::Supports, span, Node::Claim(k)),
        (RelationType::Contradicts, source, Node::Claim(k)),
        (RelationType::Cites, Node::Claim(k), span),
        (RelationType::DerivedFrom, Node::Concept(c), source),
    ] {
        let new = link(kind, from, to);
        let r = relate(&w, &sa, &new).unwrap();
        assert_eq!((r.kind, r.from, r.to), (kind, from, to));
        let again = relate(&w, &sa, &new);
        assert!(
            matches!(again, Err(KnowledgeError::AlreadyExists(_))),
            "{again:?}"
        );
        made.push(r);
    }
    let picked = |at: &[usize]| at.iter().map(|i| made[*i].clone()).collect::<Vec<_>>();
    assert_eq!(of(&sa, span), picked(&[0, 2]));
    assert_eq!(of(&sa, source), picked(&[1, 3]));
    assert_eq!(of(&sa, Node::Claim(k)), picked(&[0, 1, 2]));
    assert_eq!(of(&sa, Node::Concept(c)), picked(&[3]));
    assert_eq!(of(&sb, span), []);
    let limited = w
        .store
        .read(|tx| rikuri_knowledge::relations_of(tx, &sa, span, 1))
        .unwrap();
    assert_eq!(limited, picked(&[0]));
    // a passage that speaks against a claim is not an opposing claim
    let against = w
        .store
        .read(|tx| rikuri_knowledge::opposing_claims(tx, &sa, k))
        .unwrap();
    assert!(against.is_empty());

    // less private than its claim
    let secret = NewClaim {
        privacy_class: PrivacyClass::Secret,
        ..new_claim(w.space_a, "hidden", &[], w.a)
    };
    let secret = w
        .store
        .write(|tx| rikuri_knowledge::create_claim(tx, &sa, &w.ids, now(), &secret))
        .unwrap();
    let low = relate(
        &w,
        &sa,
        &link(RelationType::Supports, span, Node::Claim(secret.id)),
    );
    assert!(matches!(low, Err(KnowledgeError::Invalid(_))), "{low:?}");

    for r in &made {
        let (old, new) = correct(&w, &sa, r.id, Some(7), (None, None)).unwrap();
        assert_eq!((old.from, old.to), (r.from, r.to));
        assert_eq!((new.from, new.to, new.corrects), (r.from, r.to, Some(r.id)));
    }

    // a rebuild keeps what is still proposed and drops what is not
    let guess = |from| {
        let (kind, to) = (RelationType::Qualifies, Node::Claim(k));
        new_rel(w.space_a, kind, from, to, RelationOrigin::Derived, w.a)
    };
    let regen = |p: &[NewRelation<'_>]| {
        let r = w
            .store
            .write(|tx| {
                let tag = "extractor-v1";
                rikuri_knowledge::regenerate_derived(tx, &sa, &w.ids, now(), w.space_a, tag, p)
            })
            .unwrap();
        (r.inserted, r.kept, r.removed)
    };
    assert_eq!(regen(&[guess(span), guess(source)]), (2, 0, 0));
    assert_eq!(regen(&[guess(source)]), (0, 1, 1));
    assert_eq!(regen(&[]), (0, 0, 1));
    assert_eq!(count(&w, "rel"), 8);
}

/// Which ends each type joins, held by the schema whatever writes to it.
#[test]
fn the_schema_holds_which_ends_are_evidence() {
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let k = claim(&w, &sa, w.space_a, "k", w.a).id;
    let k2 = claim(&w, &sa, w.space_a, "k2", w.a).id;
    let c = concept(&w, &sa, w.space_a, "c", w.a).id;
    let q = |s: &str| format!("'{s}'");
    let ends = [
        ("concept", c.to_string()),
        ("claim", k2.to_string()),
        ("span", SourceSpanId::generate(&w.ids).unwrap().to_string()),
        ("source", SourceId::generate(&w.ids).unwrap().to_string()),
    ];
    let mut stored = 0;
    for t in RelationType::ALL {
        for (from, from_id) in &ends {
            for (to, to_id) in &ends {
                // to the other claim, so that it is not itself
                let other = k.to_string();
                let to_id = if *to == "claim" { &other } else { to_id };
                let (start, end) = (format!("from_{from}_id"), format!("to_{to}_id"));
                let mut set = vec![
                    ("rel_type", q(t.as_str())),
                    ("from_claim_id", "NULL".to_string()),
                    ("to_claim_id", "NULL".to_string()),
                ];
                override_columns(&mut set, &[(&start, q(from_id)), (&end, q(to_id))]);
                let sql = rel_insert(&w, &format!("rel_{t}_{from}_{to}"), k, k2, &set);
                let known = |n: &str| n == "concept" || n == "claim";
                let fits = match t.as_str() {
                    "supersedes" => *from == "claim" && *to == "claim",
                    "supports" | "contradicts" | "qualifies" => {
                        *from != "concept" && *to == "claim"
                    }
                    "cites" | "derived_from" => known(from) && !known(to),
                    _ => known(from) && known(to),
                };
                // one concept only: a relation to itself, whatever its type
                let itself = *from == "concept" && *to == "concept";
                let r = raw(&w, &sql);
                assert_eq!(r.is_ok(), fits && !itself, "{sql}: {r:?}");
                if let Err(e) = r {
                    assert!(e.to_string().contains("CHECK"), "{sql}: {e}");
                } else {
                    stored += 1;
                }
            }
        }
    }
    assert_eq!(count(&w, "rel"), stored);

    // exactly one start and one end
    let (span, source) = (q(&ends[2].1), q(&ends[3].1));
    let supports = |set: &[(&str, String)]| {
        let mut all = vec![("rel_type", q("supports"))];
        all.extend_from_slice(set);
        rel_insert(&w, "rel_TWO", k, k2, &all)
    };
    for sql in [
        supports(&[("from_span_id", span.clone())]),
        supports(&[("from_source_id", source.clone())]),
        supports(&[
            ("from_claim_id", "NULL".into()),
            ("from_span_id", span.clone()),
            ("from_source_id", source.clone()),
        ]),
        supports(&[("to_span_id", span.clone())]),
        supports(&[("to_source_id", source)]),
    ] {
        let e = raw(&w, &sql).unwrap_err().to_string();
        assert!(e.contains("CHECK"), "{sql}: {e}");
    }
    // and one edge once, on any end
    let twice = supports(&[
        ("from_claim_id", "NULL".into()),
        ("from_span_id", span),
        ("to_claim_id", q(&k.to_string())),
    ]);
    let e = raw(&w, &twice).unwrap_err().to_string();
    assert!(e.contains("already exists"), "{e}");
}

/// A store at version 3, with relations between every kind of end and a chain
/// of corrections, upgrades with each row as it was and every rule in place.
#[test]
fn a_version_3_store_upgrades_with_its_corrections_unchanged() {
    use rikuri_storage::Migrations;
    static V3: Migrations = Migrations {
        component: rikuri_knowledge::MIGRATIONS.component,
        list: rikuri_knowledge::MIGRATIONS.list.split_at(3).0,
    };
    let w = world().unwrap();
    let sa = scope_of(&w, w.a);
    let [x, y] = ["x", "y"].map(|t| claim(&w, &sa, w.space_a, t, w.a).id);
    let [c, d] = ["c", "d"].map(|t| concept(&w, &sa, w.space_a, t, w.a).id);
    let ends = [
        (Node::Claim(x), Node::Claim(y)),
        (Node::Concept(c), Node::Concept(d)),
        (Node::Claim(x), Node::Concept(d)),
        (Node::Concept(c), Node::Claim(y)),
    ];
    for (from, to) in ends {
        let new = NewRelation {
            strength_permille: Some(1),
            valid_from: Some(Timestamp(1)),
            valid_to: Some(Timestamp(2)),
            deletion_unit: Some(DeletionUnitId::generate(&w.ids).unwrap()),
            privacy_class: PrivacyClass::Private,
            ..new_rel(
                w.space_a,
                RelationType::Uses,
                from,
                to,
                RelationOrigin::Human,
                w.a,
            )
        };
        let mut id = relate(&w, &sa, &new).unwrap().id;
        for strength in [2, 3] {
            let r = correct(&w, &sa, id, Some(strength), (None, None)).unwrap();
            id = r.1.id;
        }
    }
    let rows = |store: &Store| {
        store
            .read(|tx| -> Result<_, KnowledgeError> {
                let mut found = vec![];
                rikuri_knowledge::audit(tx, |r| found.push(format!("{r:?}")))?;
                Ok(found)
            })
            .unwrap()
    };
    let expected = rows(&w.store);

    // the same rows, in a store that an earlier build made
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state/rikuri.db");
    let open = |m: &'static Migrations| {
        Store::open(&path, Box::new(FixtureClock::fixed(T0_TIME)), &[m]).unwrap()
    };
    let old = open(&V3);
    let from = w._dir.path().join("state/rikuri.db");
    let copy = rusqlite::Connection::open(&path).unwrap();
    copy.execute_batch(&format!("ATTACH '{}' AS new;", from.display()))
        .unwrap();
    for table in ["space", "concept", "claim", "rel"] {
        let names: Vec<String> = copy
            .prepare("SELECT name FROM pragma_table_info(?1, 'main')")
            .unwrap()
            .query_map([table], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        let names = names.join(", ");
        copy.execute_batch(&format!(
            "INSERT INTO main.{table} ({names}) SELECT {names} FROM new.{table} ORDER BY rowid"
        ))
        .unwrap();
    }
    drop(copy);
    assert_eq!(
        old.read(|tx| tx.schema_version("knowledge")).unwrap(),
        Some(3)
    );
    drop(old);

    let store = open(&rikuri_knowledge::MIGRATIONS);
    assert_eq!(rows(&store), expected);
    let broken: i64 = store
        .read(|tx| -> Result<_, KnowledgeError> {
            let sql = "SELECT count(*) FROM pragma_foreign_key_check";
            Ok(tx.query_row(sql, [], |r| r.get(0))?)
        })
        .unwrap();
    assert_eq!(broken, 0);
    // the schema is the one a new store has, down to its triggers
    let schema = |store: &Store| {
        store
            .read(|tx| -> Result<Vec<(String, String)>, KnowledgeError> {
                let sql = "SELECT name, sql FROM sqlite_schema WHERE sql IS NOT NULL ORDER BY 1";
                let mut st = tx.prepare(sql)?;
                let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
                Ok(rows.collect::<Result<_, _>>()?)
            })
            .unwrap()
    };
    assert_eq!(schema(&store), schema(&w.store));
    let gone = store.write(|tx| -> Result<usize, KnowledgeError> {
        Ok(tx.execute("DELETE FROM rel WHERE corrects IS NULL", [])?)
    });
    assert!(gone.unwrap_err().to_string().contains("FOREIGN KEY"));
}
