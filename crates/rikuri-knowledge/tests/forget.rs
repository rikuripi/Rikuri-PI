//! Forgetting a concept or a claim (S01.10): what goes, what stays, and that
//! forgetting the same deletion units elsewhere gives the same rows.

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;
use rikuri_domain::{ActorId, AnyId, ClaimId, ConceptId, DeletionUnitId, PrivacyClass, SpaceId};
use rikuri_knowledge::{
    self as knowledge, AuditRow, Claim, ClaimStatus, ClaimType, Concept, ConceptStatus, Correction,
    Forget, Forgetting, KnowledgeError, NewClaim, NewConcept, NewRelation, Node, Relation,
    RelationOrigin, RelationType, SpaceScope,
};
use rikuri_storage::{Store, Tx};
use rikuri_testkit::{FixtureClock, FixtureIds, T0, T0_TIME};

/// A `cfg(test)` module, so that clippy's allow-unwrap-in-tests applies.
#[cfg(test)]
mod support {
    use super::*;

    pub struct World {
        pub dir: tempfile::TempDir,
        pub store: Store,
        pub ids: FixtureIds,
        pub owner: ActorId,
        pub space: SpaceId,
        pub scope: SpaceScope,
    }

    /// Two worlds in which the same is done have the same IDs.
    pub fn world() -> World {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(
            &dir.path().join("state/rikuri.db"),
            Box::new(FixtureClock::fixed(T0_TIME)),
            &[&knowledge::MIGRATIONS],
        )
        .unwrap();
        let ids = FixtureIds::sequential(T0);
        let owner = ActorId::generate(&ids).unwrap();
        let (space, scope) = store
            .write(|tx| -> Result<_, KnowledgeError> {
                let space = knowledge::create_personal_space(tx, &ids, T0_TIME, owner, "mine")?;
                Ok((space.id, SpaceScope::for_owner(tx, owner)?))
            })
            .unwrap();
        World {
            dir,
            store,
            ids,
            owner,
            space,
            scope,
        }
    }

    impl World {
        pub fn write<T>(
            &self,
            f: impl FnOnce(&Tx<'_>) -> Result<T, KnowledgeError>,
        ) -> Result<T, KnowledgeError> {
            self.store.write(f)
        }

        fn unit(&self) -> Option<DeletionUnitId> {
            Some(DeletionUnitId::generate(&self.ids).unwrap())
        }

        pub fn concept(&self, label: &str) -> ConceptId {
            let new = NewConcept {
                space_id: self.space,
                label,
                language: "en",
                status: ConceptStatus::Accepted,
                created_by: self.owner,
                privacy_class: PrivacyClass::Normal,
                deletion_unit: self.unit(),
            };
            self.write(|tx| {
                let c = knowledge::create_concept(tx, &self.scope, &self.ids, T0_TIME, &new)?;
                let alias = format!("{label} too");
                let (scope, by) = (&self.scope, self.owner);
                knowledge::add_alias(tx, scope, T0_TIME, c.id, &alias, "en", by)?;
                Ok(c.id)
            })
            .unwrap()
        }

        pub fn claim(&self, text: &str, subjects: &[ConceptId]) -> ClaimId {
            let new = NewClaim {
                space_id: self.space,
                text,
                claim_type: ClaimType::Fact,
                subjects,
                asserted_by: self.owner,
                created_by: self.owner,
                origin_node: None,
                confidence_permille: None,
                confidence_by: None,
                valid_from: None,
                valid_to: None,
                observed_at: T0_TIME,
                privacy_class: PrivacyClass::Normal,
                deletion_unit: self.unit(),
            };
            self.write(|tx| {
                knowledge::create_claim(tx, &self.scope, &self.ids, T0_TIME, &new).map(|c| c.id)
            })
            .unwrap()
        }

        /// A relation and a correction of it, unless there is one.
        pub fn relate(&self, from: Node, to: Node, corrected: bool) {
            let new = NewRelation {
                space_id: self.space,
                kind: RelationType::RelatedTo,
                from,
                to,
                strength_permille: None,
                origin: RelationOrigin::Human,
                asserted_by: self.owner,
                created_by: self.owner,
                derived_by: None,
                valid_from: None,
                valid_to: None,
                privacy_class: PrivacyClass::Normal,
                deletion_unit: self.unit(),
            };
            let correction = Correction {
                strength_permille: Some(1),
                valid_from: None,
                valid_to: None,
                corrected_by: self.owner,
                deletion_unit: self.unit(),
            };
            let _ = self.write(|tx| {
                let r = knowledge::add_relation(tx, &self.scope, &self.ids, T0_TIME, &new)?;
                if corrected {
                    let (scope, ids) = (&self.scope, &self.ids);
                    knowledge::correct_relation(tx, scope, ids, T0_TIME, r.id, &correction)?;
                }
                Ok(())
            });
        }

        pub fn merge(&self, from: ConceptId, into: ConceptId) -> bool {
            self.write(|tx| knowledge::merge_concepts(tx, &self.scope, from, into))
                .is_ok()
        }

        pub fn supersede(&self, old: ClaimId, new: ClaimId) -> bool {
            self.write(|tx| knowledge::supersede_claim(tx, &self.scope, old, new))
                .is_ok()
        }

        pub fn forget(&self, what: &Forget) -> Result<Forgetting, KnowledgeError> {
            self.write(|tx| {
                let all = knowledge::to_forget(tx, &self.scope, what)?;
                knowledge::forget(tx, &all)?;
                Ok(all)
            })
        }

        pub fn rows(&self) -> Rows {
            let mut rows = Rows::default();
            self.store
                .read(|tx| {
                    knowledge::audit(tx, |row| match row {
                        AuditRow::Space(_) => {}
                        AuditRow::Concept { concept, aliases } => {
                            rows.aliases.insert(concept.id, aliases.len());
                            rows.concepts.insert(concept.id, concept);
                        }
                        AuditRow::Claim(c) => {
                            rows.claims.insert(c.id, c);
                        }
                        AuditRow::Relation(r) => {
                            rows.relations.insert(r.id.into(), r);
                        }
                    })
                })
                .unwrap();
            rows
        }
    }

    /// Everything stored.
    #[derive(Debug, Clone, Default, PartialEq)]
    pub struct Rows {
        pub concepts: BTreeMap<ConceptId, Concept>,
        pub aliases: BTreeMap<ConceptId, usize>,
        pub claims: BTreeMap<ClaimId, Claim>,
        pub relations: BTreeMap<AnyId, Relation>,
    }

    impl Rows {
        /// The rule, applied the slow way: what is left once `concepts` and
        /// `claims`, and those `only_about` them if so, are gone.
        pub fn without(
            &self,
            concepts: &BTreeSet<ConceptId>,
            claims: &BTreeSet<ClaimId>,
            only_about: bool,
        ) -> Rows {
            let mut left = self.clone();
            let goes = |c: &Claim| {
                let all = c.subjects.iter().all(|s| concepts.contains(s));
                claims.contains(&c.id) || (only_about && !c.subjects.is_empty() && all)
            };
            left.concepts.retain(|id, _| !concepts.contains(id));
            left.aliases.retain(|id, _| !concepts.contains(id));
            left.claims.retain(|_, c| !goes(c));
            let ids: BTreeSet<ClaimId> = left.claims.keys().copied().collect();
            for c in left.claims.values_mut() {
                c.subjects.retain(|s| !concepts.contains(s));
                while let Some(next) = c.superseded_by.filter(|n| !ids.contains(n)) {
                    c.superseded_by = self.claims[&next].superseded_by;
                }
                if c.superseded_by.is_none() {
                    c.status = ClaimStatus::Active;
                }
            }
            left.relations.retain(|_, r| {
                [r.from, r.to].iter().all(|end| match end {
                    Node::Concept(c) => !concepts.contains(c),
                    Node::Claim(c) => ids.contains(c),
                    Node::Span(_) | Node::Source(_) => true,
                })
            });
            left
        }

        /// `id` and everything merged into it.
        pub fn tree(&self, id: ConceptId) -> BTreeSet<ConceptId> {
            let mut tree = BTreeSet::from([id]);
            loop {
                let more = |c: &&Concept| c.merged_into.is_some_and(|m| tree.contains(&m));
                let found: Vec<_> = self.concepts.values().filter(more).map(|c| c.id).collect();
                let before = tree.len();
                tree.extend(found);
                if tree.len() == before {
                    return tree;
                }
            }
        }
    }
}

use support::*;

/// The owner's example (2026-12-26): a note only about Anna goes with her,
/// one about Anna and Bob stays without the link, and is named.
#[test]
fn a_claim_only_about_what_is_forgotten_goes_and_a_shared_one_stays() {
    let w = world();
    let (anna, bob) = (w.concept("Anna"), w.concept("Bob"));
    let hers = w.claim("Anna sings", &[anna]);
    let both = w.claim("Anna met Bob", &[anna, bob]);
    let his = w.claim("Bob cooks", &[bob]);
    let nobodys = w.claim("It rains", &[]);
    w.relate(Node::Concept(anna), Node::Concept(bob), true);
    w.relate(Node::Claim(hers), Node::Claim(his), false);
    w.relate(Node::Claim(both), Node::Claim(his), false);

    let all = w.forget(&Forget::Concept(anna)).unwrap();
    let ids = |claims: &[Claim]| claims.iter().map(|c| c.id).collect::<Vec<_>>();
    assert_eq!(all.concepts.len(), 1);
    assert_eq!(ids(&all.claims), [hers]);
    assert_eq!(all.relations.len(), 3);
    assert_eq!(ids(&all.unlinked), [both]);
    assert_eq!(all.rows()[0].0, anna.into());
    assert_eq!(all.rows().len(), 5);

    let rows = w.rows();
    assert_eq!(rows.concepts.keys().copied().collect::<Vec<_>>(), [bob]);
    let left: Vec<ClaimId> = rows.claims.keys().copied().collect();
    assert_eq!(left, [both, his, nobodys]);
    assert_eq!(rows.claims[&both].subjects, [bob]);
    assert_eq!(rows.relations.len(), 1);
    let again = w.forget(&Forget::Concept(anna));
    assert!(matches!(again, Err(KnowledgeError::NotFound { .. })));
    // once Bob goes too, nothing holds the shared one
    w.forget(&Forget::Concept(bob)).unwrap();
    let left: Vec<ClaimId> = w.rows().claims.keys().copied().collect();
    assert_eq!(left, [nobodys]);
}

/// Whatever had superseded the forgotten claim takes its place; if nothing
/// had, the older one holds again.
#[test]
fn what_a_forgotten_claim_superseded_is_mended() {
    let w = world();
    let [a, b, c] = ["one", "two", "three"].map(|t| w.claim(t, &[]));
    assert!(w.supersede(a, b) && w.supersede(b, c));
    let all = w.forget(&Forget::Claim(b)).unwrap();
    assert_eq!(all.superseded.len(), 1);
    assert_eq!(all.successor(&all.superseded[0]), Some(c));
    assert_eq!(w.rows().claims[&a].superseded_by, Some(c));
    let all = w.forget(&Forget::Claim(c)).unwrap();
    assert_eq!(all.successor(&all.superseded[0]), None);
    assert_eq!(w.rows().claims[&a].status, ClaimStatus::Active);
}

/// Elsewhere only the listed go: a concept that was merged there is not
/// taken for having been merged here, nor a claim written here.
#[test]
fn forgetting_units_takes_only_those() {
    let w = world();
    let (anna, nan) = (w.concept("Anna"), w.concept("Nan"));
    assert!(w.merge(nan, anna));
    let here = w.claim("Anna sings", &[anna]);
    let unit = w.rows().concepts[&anna].deletion_unit.unwrap();
    let other = DeletionUnitId::generate(&w.ids).unwrap();
    let units = BTreeSet::from([unit, other]);
    let found = |units| {
        w.store
            .read(|tx| knowledge::units_here(tx, &w.scope, units))
    };
    assert_eq!(found(&units).unwrap(), BTreeSet::from([unit]));
    let all = w.forget(&Forget::Units(units.clone())).unwrap();
    assert_eq!((all.unmerged.len(), all.unlinked.len()), (1, 1));
    let rows = w.rows();
    assert_eq!(rows.concepts[&nan].status, ConceptStatus::Accepted);
    assert_eq!(rows.claims[&here].subjects, []);
    assert!(found(&units).unwrap().is_empty());
    let nothing = w.forget(&Forget::Units(units)).unwrap();
    assert!(nothing.rows().is_empty());
}

#[test]
fn another_owner_can_forget_nothing_here() {
    let w = world();
    let (anna, claim) = (w.concept("Anna"), w.claim("one", &[]));
    let units = w.rows().concepts[&anna].deletion_unit.into_iter().collect();
    let other = ActorId::generate(&w.ids).unwrap();
    let scope = w
        .write(|tx| {
            knowledge::create_personal_space(tx, &w.ids, T0_TIME, other, "theirs")?;
            SpaceScope::for_owner(tx, other)
        })
        .unwrap();
    let look = |what| w.store.read(|tx| knowledge::to_forget(tx, &scope, &what));
    for what in [Forget::Concept(anna), Forget::Claim(claim)] {
        assert!(matches!(look(what), Err(KnowledgeError::NotFound { .. })));
    }
    assert!(look(Forget::Units(units)).unwrap().rows().is_empty());
}

#[derive(Debug, Clone)]
enum Do {
    Claim(Vec<usize>),
    Merge(usize, usize),
    Supersede(usize, usize),
    /// Two of all concepts and claims, and whether it is corrected.
    Relate(usize, usize, bool),
}

const CONCEPTS: usize = 5;

fn step() -> impl Strategy<Value = Do> {
    prop_oneof![
        3 => proptest::collection::vec(0..CONCEPTS, 0..4).prop_map(Do::Claim),
        1 => (0..CONCEPTS, 0..CONCEPTS).prop_map(|(a, b)| Do::Merge(a, b)),
        2 => (0..12usize, 0..12usize).prop_map(|(a, b)| Do::Supersede(a, b)),
        2 => (0..16usize, 0..16usize, any::<bool>()).prop_map(|(a, b, c)| Do::Relate(a, b, c)),
    ]
}

#[cfg(test)]
fn build(steps: &[Do]) -> (World, Vec<ConceptId>, Vec<ClaimId>) {
    let w = world();
    let concepts: Vec<ConceptId> = (0..CONCEPTS).map(|n| w.concept(&format!("c{n}"))).collect();
    let mut claims = vec![w.claim("first", &concepts[..1])];
    for (n, step) in steps.iter().enumerate() {
        match step {
            Do::Claim(about) => {
                let about: Vec<_> = about.iter().map(|i| concepts[*i]).collect();
                claims.push(w.claim(&format!("k{n}"), &about));
            }
            Do::Merge(a, b) => {
                w.merge(concepts[*a], concepts[*b]);
            }
            Do::Supersede(a, b) => {
                w.supersede(claims[a % claims.len()], claims[b % claims.len()]);
            }
            Do::Relate(a, b, corrected) => {
                let nodes = concepts.iter().map(|c| Node::Concept(*c));
                let nodes: Vec<Node> = nodes
                    .chain(claims.iter().map(|c| Node::Claim(*c)))
                    .collect();
                w.relate(nodes[a % nodes.len()], nodes[b % nodes.len()], *corrected);
            }
        }
    }
    (w, concepts, claims)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Whatever refers to whatever, exactly the rule's rows go, and the
    /// recorded units take the same ones in another copy of the store.
    #[test]
    fn exactly_what_the_rule_says_goes(
        steps in proptest::collection::vec(step(), 0..24),
        targets in proptest::collection::vec((any::<bool>(), 0..12usize), 1..4),
    ) {
        let (w, concepts, claims) = build(&steps);
        let (copy, ..) = build(&steps);
        let mut units = BTreeSet::new();
        for (concept, n) in targets {
            let before = w.rows();
            let (what, expected) = if concept {
                let id = concepts[n % concepts.len()];
                let tree = before.tree(id);
                (Forget::Concept(id), before.without(&tree, &BTreeSet::new(), true))
            } else {
                let id = claims[n % claims.len()];
                (Forget::Claim(id), before.without(&BTreeSet::new(), &[id].into(), false))
            };
            match w.forget(&what) {
                Ok(all) => {
                    prop_assert_eq!(w.rows(), expected);
                    units.extend(all.rows().into_iter().filter_map(|(_, unit)| unit));
                }
                // forgotten by an earlier one
                Err(e) => prop_assert!(matches!(e, KnowledgeError::NotFound { .. }), "{e}"),
            }
        }
        copy.forget(&Forget::Units(units)).unwrap();
        prop_assert_eq!(w.rows(), copy.rows());
        prop_assert!(w.dir.path() != copy.dir.path());
    }
}
