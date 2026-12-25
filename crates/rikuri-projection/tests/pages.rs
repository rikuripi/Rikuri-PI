//! S01.08: what the pages say. Each concept and claim has one, with its
//! links; a page is as private as the strictest thing on it; and stored words
//! stay words.

use proptest::prelude::*;
use rikuri_domain::{ActorId, AnyId, ClaimId, ConceptId, DeletionUnitId, PrivacyClass, Timestamp};
use rikuri_knowledge::*;
use rikuri_projection::*;
use rikuri_storage::{Store, Tx};
use rikuri_testkit::{FixtureClock, FixtureIds, T0, T0_TIME};

use PrivacyClass::{LocalOnly, Normal, Private, Secret};

#[cfg(test)]
mod support {
    use super::*;

    pub struct World {
        _dir: tempfile::TempDir,
        pub store: Store,
        pub ids: FixtureIds,
        pub owner: ActorId,
        pub space: rikuri_domain::SpaceId,
        pub scope: SpaceScope,
    }

    pub fn world() -> World {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(
            &dir.path().join("state/rikuri.db"),
            Box::new(FixtureClock::fixed(T0_TIME)),
            &[&rikuri_knowledge::MIGRATIONS],
        )
        .unwrap();
        let ids = FixtureIds::sequential(T0);
        let owner = ActorId::generate(&ids).unwrap();
        let made = store.write(|tx| {
            let s = create_personal_space(tx, &ids, T0_TIME, owner, "mine")?;
            Ok::<_, KnowledgeError>((s.id, SpaceScope::for_owner(tx, owner)?))
        });
        let (space, scope) = made.unwrap();
        World {
            _dir: dir,
            store,
            ids,
            owner,
            space,
            scope,
        }
    }

    impl World {
        pub fn write<T>(&self, f: impl FnOnce(&Tx<'_>) -> Result<T, KnowledgeError>) -> T {
            self.store.write(f).unwrap()
        }
        pub fn unit(&self) -> DeletionUnitId {
            DeletionUnitId::generate(&self.ids).unwrap()
        }
        pub fn concept(&self, label: &str, class: PrivacyClass) -> ConceptId {
            let new = NewConcept {
                space_id: self.space,
                label,
                language: "en",
                status: ConceptStatus::Accepted,
                created_by: self.owner,
                privacy_class: class,
                deletion_unit: Some(self.unit()),
            };
            self.write(|tx| create_concept(tx, &self.scope, &self.ids, T0_TIME, &new))
                .id
        }
        pub fn new_claim<'a>(&self, text: &'a str, subjects: &'a [ConceptId]) -> NewClaim<'a> {
            NewClaim {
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
                privacy_class: Normal,
                deletion_unit: Some(self.unit()),
            }
        }
        pub fn add(&self, new: &NewClaim<'_>) -> ClaimId {
            self.write(|tx| create_claim(tx, &self.scope, &self.ids, T0_TIME, new))
                .id
        }
        pub fn claim(&self, text: &str, about: &[ConceptId], class: PrivacyClass) -> ClaimId {
            self.add(&NewClaim {
                privacy_class: class,
                ..self.new_claim(text, about)
            })
        }
        pub fn relate(
            &self,
            from: Node,
            kind: RelationType,
            to: Node,
            class: PrivacyClass,
        ) -> Relation {
            let new = NewRelation {
                privacy_class: class,
                ..self.new_relation(from, kind, to)
            };
            self.write(|tx| add_relation(tx, &self.scope, &self.ids, T0_TIME, &new))
        }
        pub fn new_relation(
            &self,
            from: Node,
            kind: RelationType,
            to: Node,
        ) -> NewRelation<'static> {
            NewRelation {
                space_id: self.space,
                kind,
                from,
                to,
                strength_permille: None,
                origin: RelationOrigin::Human,
                asserted_by: self.owner,
                created_by: self.owner,
                derived_by: None,
                valid_from: None,
                valid_to: None,
                privacy_class: Normal,
                deletion_unit: Some(self.unit()),
            }
        }
        pub fn render(&self) -> Rendered {
            let done = self.store.read(|tx| render(tx, &self.scope, self.space));
            done.unwrap()
        }
        pub fn page(&self, id: impl Into<AnyId>) -> Page {
            let id = Some(id.into());
            let pages = self.render().pages;
            pages.into_iter().find(|p| p.record == id).unwrap()
        }
        pub fn index(&self) -> Page {
            self.render().pages.pop().unwrap()
        }
    }

    /// The lines under a heading.
    pub fn section(page: &Page, heading: &str) -> Vec<String> {
        let after = page.text.split_once(&format!("\n## {heading}\n\n"));
        let lines = after.map_or("", |(_, rest)| rest).lines();
        lines
            .take_while(|l| l.starts_with("- "))
            .map(|l| l[2..].to_owned())
            .collect()
    }

    pub fn link_to(page: &Page, label: &str) -> String {
        format!(
            "[{label}](../{})",
            page.path.replace(' ', "%20").replace('…', "%E2%80%A6")
        )
    }
}
use support::*;

#[test]
fn a_concept_and_its_claims_are_linked_pages() {
    let w = world();
    let tea = w.concept("Green tea", Normal);
    w.write(|tx| add_alias(tx, &w.scope, T0_TIME, tea, "緑茶", "ja", w.owner));
    let sleep = w.concept("Sleep", Normal);
    let old = w.claim("Tea never keeps me awake.", &[tea, sleep], Normal);
    let new = w.add(&NewClaim {
        claim_type: ClaimType::Hypothesis,
        confidence_permille: Some(725),
        confidence_by: Some(w.owner),
        valid_from: Some(Timestamp(0)),
        valid_to: Some(Timestamp(86_400_000)),
        origin_node: Some("notes"),
        ..w.new_claim("Tea after six\n\nkeeps me awake.", &[tea])
    });
    w.write(|tx| supersede_claim(tx, &w.scope, old, new));
    let loose = w.claim("Water is wet.", &[], Normal);

    let (tea_page, sleep_page) = (w.page(tea), w.page(sleep));
    let (old_page, new_page) = (w.page(old), w.page(new));
    assert!(tea_page.path.starts_with("concepts/Green tea "));
    assert!(
        old_page
            .path
            .starts_with("claims/Tea never keeps me awake ")
    );
    let (old_link, new_link) = (
        link_to(&old_page, "Tea never keeps me awake."),
        link_to(&new_page, "Tea after six…"),
    );
    let of_tea = [
        format!("{old_link} (fact, superseded)"),
        format!("{new_link} (hypothesis)"),
    ];
    assert_eq!(section(&tea_page, "Claims"), of_tea);
    assert_eq!(section(&sleep_page, "Claims"), of_tea[..1]);
    let about = [
        link_to(&tea_page, "Green tea"),
        link_to(&sleep_page, "Sleep"),
    ];
    assert_eq!(section(&old_page, "About"), about);
    assert_eq!(section(&old_page, "Superseded by"), [new_link]);
    assert_eq!(section(&new_page, "Supersedes"), [old_link]);
    assert!(
        new_page
            .text
            .contains("\n> Tea after six\n>\n> keeps me awake.\n")
    );

    let head = format!(
        "---\nkind: concept\nid: {tea}\nlabel: \"Green tea\"\nlanguage: \"en\"\n\
         aliases: [\"緑茶\"]\nstatus: accepted\ncreated_by: {}\ncreated_at: 2026-09-21T14:13:20Z\n\
         privacy: normal\ngenerator: {GENERATOR}\n---\n\n# Green tea\n",
        w.owner
    );
    assert!(tea_page.text.starts_with(&head), "{}", tea_page.text);
    for line in [
        "type: hypothesis",
        "status: active",
        "confidence: 72.5%",
        "valid_from: 1970-01-01T00:00:00Z",
        "valid_to: 1970-01-02T00:00:00Z",
        "origin: \"notes\"",
    ] {
        assert!(new_page.text.contains(&format!("\n{line}\n")), "{line}");
    }

    let index = w.index();
    assert_eq!((index.path.as_str(), index.record), ("Index.md", None));
    let from_top = |p: &Page, label: &str| link_to(p, label).replace("../", "");
    assert_eq!(
        section(&index, "Concepts"),
        [
            from_top(&tea_page, "Green tea"),
            from_top(&sleep_page, "Sleep")
        ]
    );
    let other = from_top(&w.page(loose), "Water is wet.");
    assert_eq!(section(&index, "Other claims"), [format!("{other} (fact)")]);
    let all = w.render();
    assert_eq!((all.pages.len(), all.withheld), (6, 0));
    assert_eq!(all, w.render(), "the same records give the same pages");
}

#[test]
fn relations_say_which_way_they_go_and_what_they_are_worth() {
    let w = world();
    let (tea, drink) = (w.concept("Tea", Normal), w.concept("Drink", Normal));
    let (tea_n, drink_n) = (Node::Concept(tea), Node::Concept(drink));
    w.relate(tea_n, RelationType::InstanceOf, drink_n, Normal);
    w.relate(drink_n, RelationType::RelatedTo, tea_n, Normal);
    let dated = NewRelation {
        strength_permille: Some(400),
        origin: RelationOrigin::Imported,
        valid_from: Some(Timestamp(0)),
        valid_to: Some(Timestamp(1000)),
        ..w.new_relation(tea_n, RelationType::Uses, drink_n)
    };
    w.write(|tx| add_relation(tx, &w.scope, &w.ids, T0_TIME, &dated));
    let wrong = w.relate(tea_n, RelationType::PartOf, drink_n, Normal);
    let reject = |tx: &Tx<'_>| {
        review_relation(
            tx,
            &w.scope,
            T0_TIME,
            wrong.id,
            ReviewDecision::Reject,
            w.owner,
        )
    };
    w.write(reject);
    let (tea_page, drink_page) = (w.page(tea), w.page(drink));
    let (to_tea, to_drink) = (link_to(&tea_page, "Tea"), link_to(&drink_page, "Drink"));
    let worth = "(proposed, not accepted, strength 40%, from 1970-01-01T00:00:00Z, \
                 until 1970-01-01T00:00:01Z)";
    assert_eq!(
        section(&tea_page, "Relations"),
        [
            format!("instance of {to_drink}"),
            format!("related to {to_drink}"),
            format!("uses {to_drink} {worth}"),
        ]
    );
    assert_eq!(
        section(&drink_page, "Relations"),
        [
            format!("{to_tea} instance of this"),
            format!("related to {to_tea}"),
            format!("{to_tea} uses this {worth}"),
        ]
    );
}

#[test]
fn a_merged_concept_is_one_page_with_every_name() {
    let w = world();
    let (tea, te) = (w.concept("Tea", Normal), w.concept("Te", Normal));
    let (cha, drink) = (w.concept("Chá", Private), w.concept("Drink", Normal));
    let claim = w.claim("It is hot.", &[tea, te], Normal);
    w.relate(
        Node::Concept(te),
        RelationType::InstanceOf,
        Node::Concept(drink),
        Normal,
    );
    w.write(|tx| merge_concepts(tx, &w.scope, te, tea));
    w.write(|tx| merge_concepts(tx, &w.scope, cha, tea));
    assert!(
        w.render()
            .pages
            .iter()
            .all(|p| p.record != Some(cha.into()))
    );
    let page = w.page(tea);
    assert!(
        page.text.contains("\naliases: [\"Te\", \"Chá\"]\n"),
        "{}",
        page.text
    );
    assert_eq!(section(&page, "Claims").len(), 1);
    assert_eq!(section(&page, "Relations").len(), 1);
    assert!(page.sources.contains(&cha.into()));
    // the name came from a private one, wherever it is shown
    let about = section(&w.page(claim), "About");
    assert_eq!(about, [link_to(&page, "Tea")]);
    for p in [page, w.page(claim), w.page(drink), w.index()] {
        assert_eq!(p.privacy_class, Private, "{}", p.path);
        assert!(p.text.contains("\nprivacy: private\n"), "{}", p.path);
    }
}

#[test]
fn a_page_is_as_private_as_the_strictest_thing_on_it() {
    let w = world();
    let (tea, drink) = (w.concept("Tea", Normal), w.concept("Drink", Normal));
    let plain = w.claim("Plain.", &[drink], Normal);
    let private = w.claim("Only here.", &[tea], LocalOnly);
    assert_eq!(w.page(tea).privacy_class, LocalOnly);
    assert_eq!(w.page(private).privacy_class, LocalOnly);
    assert_eq!(w.page(drink).privacy_class, Normal);
    assert_eq!(w.page(plain).privacy_class, Normal);
    let r = w.relate(
        Node::Concept(tea),
        RelationType::Uses,
        Node::Concept(drink),
        Private,
    );
    let page = w.page(drink);
    assert_eq!(page.privacy_class, Private);
    // everything it was made from, with its units
    assert_eq!(
        page.sources,
        [tea.into(), drink.into(), plain.into(), r.id.into()]
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<AnyId>>()
            .into_iter()
            .collect::<Vec<_>>()
    );
    assert_eq!(page.units.len(), 4);
}

#[test]
fn what_is_secret_is_left_out_and_the_page_says_so() {
    let w = world();
    let (tea, spy) = (w.concept("Tea", Normal), w.concept("Zeppelin", Secret));
    let hidden = w.claim("The zeppelin flies at noon.", &[tea], Secret);
    let ship = w.concept("Airship", Normal);
    let shown = w.claim("It is loud.", &[ship], Normal);
    w.write(|tx| merge_concepts(tx, &w.scope, spy, ship));
    w.relate(
        Node::Claim(shown),
        RelationType::Supports,
        Node::Claim(hidden),
        Secret,
    );
    let water = w.concept("Water", Normal);
    let fire = w.concept("Fire", Normal);
    w.relate(
        Node::Concept(water),
        RelationType::Uses,
        Node::Concept(fire),
        Secret,
    );
    let plain = w.concept("Plain", Normal);
    let all = w.render();
    assert_eq!(all.withheld, 2);
    assert_eq!(all.pages.len(), 6);
    let note = "marked secret and is not written out";
    for p in &all.pages {
        let says = p.text.contains(note);
        assert_eq!(says, p.record != Some(plain.into()), "{}", p.path);
        assert!(p.privacy_class < Secret);
        let everything = format!("{}{}", p.path, p.text).to_lowercase();
        assert!(
            !everything.contains("zeppelin") && !everything.contains("airship"),
            "{everything}"
        );
        for id in [AnyId::from(spy), ship.into(), hidden.into()] {
            assert!(!everything.contains(&id.to_string().to_lowercase()));
            assert!(!p.sources.contains(&id));
        }
    }
    // no concept's page leads to it
    assert_eq!(section(&w.index(), "Other claims").len(), 1);
    // a concept merged with a secret one goes with it
    let other = w.concept("Other", Secret);
    w.write(|tx| merge_concepts(tx, &w.scope, other, plain));
    assert!(
        w.render()
            .pages
            .iter()
            .all(|p| p.record != Some(plain.into()))
    );
    assert_eq!(w.render().withheld, 3);
}

#[test]
fn stored_words_do_nothing_on_a_page() {
    let w = world();
    let label = "![[x]] <script>a</script> [y](https://e.example)";
    let c = w.concept(label, Normal);
    let text =
        "![i](https://e.example/p.png)\n---\nstatus: secret\n# Heading\n```dataviewjs\n%%x%%";
    let claim = w.claim(text, &[c], Normal);
    for p in w.render().pages {
        let (_, body) = p.text.split_once("\n---\n\n").unwrap();
        for bad in [
            "![", "[[", " <script", "\n---", "\nstatus", "```", "%%", "\n# H",
        ] {
            assert!(!body.contains(bad), "{}: {bad:?} in {body}", p.path);
        }
        // the properties are ours, each once
        let head = &p.text[..p.text.len() - body.len()];
        assert_eq!(head.matches("\n---\n").count(), 1, "{head}");
        assert_eq!(head.matches("\nprivacy: ").count(), 1);
    }
    let shown = w.page(claim).text;
    assert!(
        shown.contains("> \\!\\[i\\](https://e.example/p.png)\\\n> \\---\\\n"),
        "{shown}"
    );
    assert_eq!(w.page(c).path.matches('/').count(), 1);
}

#[test]
fn every_script_arrives_as_it_is() {
    let w = world();
    let words = [
        "東京タワーは高い",
        "서울의 밤",
        "北京 — 大雪",
        "naïve café",
        "नमस्ते",
        "🫖 tea",
    ];
    for text in words {
        let c = w.concept(text, Normal);
        let claim = w.claim(text, &[c], Normal);
        let (cp, page) = (w.page(c), w.page(claim));
        assert!(
            cp.path.starts_with(&format!("concepts/{text} ")),
            "{}",
            cp.path
        );
        assert!(cp.text.contains(&format!("\n# {text}\n")));
        assert!(cp.text.contains(&format!("\nlabel: \"{text}\"\n")));
        assert!(
            page.text.contains(&format!("\n> {text}\n")),
            "{}",
            page.text
        );
    }
}

#[test]
fn pages_of_the_same_name_have_different_files() {
    let w = world();
    let ids = [(); 3].map(|()| w.claim("The same.", &[], Normal));
    for id in ids {
        let end = &id.ulid().to_string()[20..];
        assert_eq!(w.page(id).path, format!("claims/The same {end}.md"));
    }
    assert!(!w.index().text.contains("marked secret"));
    let pages = w.render().pages;
    let paths: std::collections::BTreeSet<_> =
        pages.iter().map(|p| p.path.to_lowercase()).collect();
    assert_eq!(paths.len(), 4);
}

/// Two IDs with the same end, from two sources of IDs.
#[test]
fn pages_whose_ids_end_alike_have_different_files() {
    let w = world();
    let first = w.claim("The same.", &[], Normal);
    let ids = FixtureIds::sequential(T0 + 1);
    for _ in 1..first.ulid().random() {
        ClaimId::generate(&ids).unwrap();
    }
    let new = w.new_claim("The same.", &[]);
    let second = w.write(|tx| create_claim(tx, &w.scope, &ids, T0_TIME, &new));
    let second = second.id;
    assert_ne!(first, second);
    assert_eq!(first.to_string()[26..], second.to_string()[26..]);
    for id in [first, second] {
        let path = w.page(id).path;
        assert_eq!(path, format!("claims/The same {}.md", id.ulid()));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// Any label and text give pages that fit in the folder, are the same
    /// each time, and say of what class they are.
    #[test]
    fn any_words_give_sound_pages(label in "\\PC{1,60}", text in "[\\PC\n]{1,300}") {
        prop_assume!(!label.trim().is_empty() && !text.trim().is_empty());
        let w = world();
        let c = w.concept(&label, Private);
        w.claim(&text, &[c], Private);
        let all = w.render();
        prop_assert_eq!(&all, &w.render());
        prop_assert_eq!(all.pages.len(), 3);
        for p in all.pages {
            let name = p.path.rsplit('/').next().unwrap_or_default();
            prop_assert!(name.len() <= 200 && !name.starts_with('.'));
            prop_assert_eq!(p.path.split('/').count(), if p.record.is_some() { 2 } else { 1 });
            prop_assert_eq!(p.privacy_class, Private);
            let head = p.text.split("\n---\n").next().unwrap_or_default();
            prop_assert!(head.ends_with(GENERATOR));
        }
    }
}
