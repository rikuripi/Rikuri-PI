//! S01.08: what the pages say. Each concept and claim has one, with its
//! links; a page is as private as the strictest thing on it; and stored words
//! stay words.

use proptest::prelude::*;
use rikuri_content::{ContentStore, SecretKey};
use rikuri_domain::{
    ActorId, AnyId, ClaimId, ConceptId, DeletionUnitId, MessageId, MessageRole, PrivacyClass,
    SourceKind, Timestamp,
};
use rikuri_knowledge::*;
use rikuri_projection::*;
use rikuri_sources::{
    Captured, NewMessage, NewSource, NewVersion, Reader, SourceError, Writer, conversation_of,
};
use rikuri_storage::{Store, Tx};
use rikuri_testkit::{FixtureClock, FixtureIds, T0, T0_TIME};

use PrivacyClass::{LocalOnly, Normal, Private, Secret};

#[cfg(test)]
mod support {
    use super::*;

    pub struct World {
        _dir: tempfile::TempDir,
        pub store: Store,
        pub content: ContentStore,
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
            &[
                &rikuri_knowledge::MIGRATIONS,
                &rikuri_content::MIGRATIONS,
                &rikuri_sources::MIGRATIONS,
            ],
        )
        .unwrap();
        let blobs = dir.path().join("content/encrypted-blobs");
        let content = ContentStore::open(&blobs, SecretKey::from_bytes([7; 32])).unwrap();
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
            content,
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
            let done = self.store.read(|tx| {
                let reader = Reader {
                    tx,
                    scope: &self.scope,
                    content: &self.content,
                };
                Ok::<_, SourceError>(render(&reader, self.space).unwrap())
            });
            done.unwrap()
        }
        pub fn source_write<T>(
            &self,
            f: impl FnOnce(&Writer<'_, '_>) -> Result<T, SourceError>,
        ) -> T {
            let done = self.store.write(|tx| {
                f(&Writer {
                    tx,
                    scope: &self.scope,
                    content: &self.content,
                    ids: &self.ids,
                    now: T0_TIME,
                })
            });
            done.unwrap()
        }
        pub fn version<'a>(&self, title: Option<&'a str>, original: &'a str) -> NewVersion<'a> {
            NewVersion {
                original: original.as_bytes(),
                title,
                importer: None,
                captured_at: T0_TIME,
                created_by: self.owner,
            }
        }
        pub fn source(
            &self,
            kind: SourceKind,
            title: Option<&str>,
            original: &str,
            class: PrivacyClass,
        ) -> Captured {
            let new = NewSource {
                space_id: self.space,
                kind,
                privacy_class: class,
            };
            let version = self.version(title, original);
            self.source_write(|w| {
                let made = w.capture_source(&new, &version)?;
                if kind.is_conversation() {
                    w.create_conversation(made.source.id, self.owner)?;
                }
                Ok(made)
            })
        }
        pub fn note(&self, title: Option<&str>, words: &str) -> Captured {
            self.source(SourceKind::MarkdownNote, title, words, LocalOnly)
        }
        /// Adds a message to a chat: after which, who, when, and its words.
        pub fn say(
            &self,
            chat: &Captured,
            parent: Option<MessageId>,
            role: MessageRole,
            sent_at: Option<i64>,
            text: &str,
        ) -> MessageId {
            self.source_write(|w| {
                let conversation = conversation_of(w.tx, w.scope, chat.source.id)?;
                w.add_message(&NewMessage {
                    conversation_id: conversation.id,
                    source_version_id: chat.version.id,
                    parent,
                    role,
                    sent_at: sent_at.map(Timestamp),
                    text,
                    created_by: self.owner,
                })
            })
            .id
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

use MessageRole::{Assistant, System, Tool, User};
const CHAT: SourceKind = SourceKind::ChatgptConversation;
const NOTE: SourceKind = SourceKind::MarkdownNote;

#[test]
fn a_chat_is_a_page_with_who_said_what_and_when() {
    let w = world();
    let chat = w.source(CHAT, Some("Tea & 烏龍"), "{\"export\": 1}", LocalOnly);
    let ask = w.say(
        &chat,
        None,
        User,
        Some(T0_TIME.millis()),
        "Green\nor black?",
    );
    let black = w.say(&chat, Some(ask), Assistant, None, "**Black**, clearly.");
    w.say(&chat, Some(ask), Assistant, None, "Green, on reflection.");
    w.say(&chat, Some(black), Tool, None, "");
    w.say(&chat, None, System, None, "Be brief.");
    let p = w.page(chat.source.id);
    let id = chat.source.id;
    let tag = &id.ulid().to_string()[20..];
    let day = "2026-09-21";
    assert_eq!(p.path, format!("chats/{day} Tea & 烏龍 {tag}.md"));
    let expected = format!(
        "---\nkind: chat\nid: {id}\ntitle: \"Tea & 烏龍\"\nsource: chatgpt_conversation\n\
         version: 1\ncaptured_at: {day}T14:13:20Z\nmessages: 5\nprivacy: local_only\n\
         generator: {GENERATOR}\n---\n\n# Tea \\& 烏龍\n\n\
         ## 1. You, {day}T14:13:20Z\n\n> Green\\\n> or black?\n\n\
         ## 2. Assistant\n\n> \\*\\*Black\\*\\*, clearly.\n\n\
         ## 3. Assistant\n\n*Follows message 1.*\n\n> Green, on reflection.\n\n\
         ## 4. Tool\n\n*Follows message 2.*\n\n*Empty.*\n\n\
         ## 5. System\n\n*Follows no other message.*\n\n> Be brief.\n\n\n*Written by Rikuri"
    );
    assert!(p.text.starts_with(&expected), "{}\n{expected}", p.text);
    assert_eq!(p.sources, [AnyId::from(id)]);
    assert_eq!(p.units, [chat.source.deletion_unit_id]);
    assert_eq!(p.privacy_class, LocalOnly);
    assert!(!p.text.contains("export"), "its messages are its words");
}

#[test]
fn a_note_is_a_page_with_its_latest_words() {
    let w = world();
    let note = w.note(Some("Harbour"), "first words");
    let new = NewVersion {
        importer: Some("markdown/1"),
        ..w.version(
            Some("The harbour"),
            "# Ships\r\n\r\n- one\n  - two\n\tdeep\n",
        )
    };
    w.source_write(|s| s.capture_version(note.source.id, &new));
    let p = w.page(note.source.id);
    let tag = &note.source.id.ulid().to_string()[20..];
    assert_eq!(p.path, format!("notes/The harbour {tag}.md"));
    for part in [
        "\nkind: note\n",
        "\ntitle: \"The harbour\"\n",
        "\nversion: 2\n",
        "\nimporter: \"markdown/1\"\n",
        "\n# The harbour\n\n> \\# Ships\n>\n> \\- one\\\n> \u{a0}\u{a0}\\- two\\\n> \
         \u{a0}\u{a0}\u{a0}\u{a0}deep\n>\n\n*Written",
    ] {
        assert!(p.text.contains(part), "{part:?} in {}", p.text);
    }
    assert!(!p.text.contains("messages:") && !p.text.contains("first words"));
}

#[test]
fn what_has_no_title_is_named_by_its_first_words() {
    let w = world();
    let name = |c: &Captured| {
        let p = w.page(c.source.id);
        let (name, _) = p.path.rsplit_once(' ').unwrap();
        name.to_owned()
    };
    assert_eq!(
        name(&w.note(None, "\n Buy milk \nand tea")),
        "notes/Buy milk…"
    );
    let empty = w.note(None, "");
    assert_eq!(name(&empty), "notes/Untitled");
    assert!(w.page(empty.source.id).text.contains("\n# Untitled\n"));
    assert!(w.page(empty.source.id).text.contains("\n*Empty.*\n"));
    let chat = w.source(CHAT, None, "", LocalOnly);
    assert_eq!(name(&chat), "chats/2026-09-21 Untitled");
    assert!(w.page(chat.source.id).text.contains("\n*No messages.*\n"));
    // the first of the owner's words, and the first time there is
    w.say(&chat, None, System, None, "Be brief.");
    let day = 24 * 60 * 60 * 1000;
    let at = Some(T0_TIME.millis() + day);
    w.say(&chat, None, User, at, "What is oolong?");
    w.say(
        &chat,
        None,
        User,
        Some(T0_TIME.millis() + 2 * day),
        "And matcha?",
    );
    assert_eq!(name(&chat), "chats/2026-09-22 What is oolong");
}

#[test]
fn the_index_names_no_chat_or_note() {
    let w = world();
    assert!(!w.index().text.contains("Chats and notes"));
    let note = w.note(Some("Harbour"), "words");
    let folder = |f: &str| format!("in the folder `{f}`, one page each");
    assert_eq!(section(&w.index(), "Chats and notes"), [folder("notes")]);
    w.source(CHAT, Some("Tea"), "", LocalOnly);
    let index = w.index();
    assert_eq!(
        section(&index, "Chats and notes"),
        [folder("chats"), folder("notes")]
    );
    // so that nothing but its own page has to go when it is forgotten
    for p in w.render().pages {
        let about = p.record == Some(note.source.id.into());
        assert_eq!(p.text.contains("Harbour"), about, "{}", p.path);
        assert_eq!(p.units.contains(&note.source.deletion_unit_id), about);
    }
    assert_eq!(index.privacy_class, Normal);
}

#[test]
fn a_secret_or_forgotten_source_has_no_page() {
    let w = world();
    let chat = w.source(CHAT, Some("Gold"), "", Secret);
    w.say(&chat, None, User, None, "under the oak");
    let note = w.note(Some("Tea"), "words");
    let all = w.render();
    assert_eq!((all.pages.len(), all.withheld), (2, 1));
    assert!(!format!("{all:?}").contains("Gold") && !format!("{all:?}").contains("oak"));
    assert!(w.index().text.contains("marked secret"));
    w.source_write(|s| {
        let unit = note.source.deletion_unit_id;
        Ok(s.content.forget(s.tx, s.now, w.space, unit)?)
    });
    let all = w.render();
    assert_eq!((all.pages.len(), all.withheld), (1, 1));
}

/// A page names the chat or passage a claim rests on by the link's ID alone: the
/// chat's title and words are on the chat's page, and go when that goes.
#[test]
fn evidence_is_named_without_its_words() {
    use rikuri_sources::{NewSpan, SpanTarget};
    let w = world();
    let chat = w.source(CHAT, Some("Gold"), "", LocalOnly);
    let said = w.say(&chat, None, User, None, "under the oak");
    let note = w.note(Some("Map"), "by the oak");
    let hidden = w.source(CHAT, Some("Gold"), "", Secret);
    let new = |target| NewSpan {
        target,
        start: 0,
        end: 5,
        created_by: w.owner,
    };
    let [in_chat, in_note] = [
        SpanTarget::Message(said),
        SpanTarget::Version(note.version.id),
    ]
    .map(|target| w.source_write(|s| s.create_span(&new(target))).id);
    let k = w.claim("It is buried.", &[], Normal);
    let c = w.concept("Treasure", Normal);
    let claim = Node::Claim(k);
    let (chat_n, note_n) = (Node::Source(chat.source.id), Node::Source(note.source.id));
    let supports = w.relate(
        Node::Span(in_chat),
        RelationType::Supports,
        claim,
        LocalOnly,
    );
    let cited = w.relate(claim, RelationType::Cites, Node::Span(in_note), LocalOnly);
    let whole = w.relate(chat_n, RelationType::Contradicts, claim, LocalOnly);
    let secret = Node::Source(hidden.source.id);
    w.relate(secret, RelationType::Supports, claim, Secret);
    let derived = w.relate(
        Node::Concept(c),
        RelationType::DerivedFrom,
        note_n,
        LocalOnly,
    );

    let [supports, cited, whole, derived] = [supports, cited, whole, derived].map(|r| r.id);

    let lines = |gone: &str| {
        [
            format!("a passage of a chat{gone} (`{supports}`) supports this"),
            format!("cites a passage of a note (`{cited}`)"),
            format!("contradicts a chat{gone} (`{whole}`)"),
        ]
    };
    let page = w.page(k);
    assert_eq!(section(&page, "Relations"), lines(""));
    assert_eq!(page.privacy_class, LocalOnly, "as private as its evidence");
    assert!(!page.text.contains("oak") && !page.text.contains("Gold"));
    // a chat's ID marks its own page: one with it may hold the words
    for source in [&chat, &note, &hidden] {
        assert!(!page.text.contains(&source.source.id.to_string()));
    }
    let from_note = [format!("derived from a note (`{derived}`)")];
    assert_eq!(section(&w.page(c), "Relations"), from_note);

    w.source_write(|s| {
        let unit = chat.source.deletion_unit_id;
        Ok(s.content.forget(s.tx, s.now, w.space, unit)?)
    });
    let forgotten = " that was forgotten";
    assert_eq!(section(&w.page(k), "Relations"), lines(forgotten));
}

/// Code keeps its layout, and nothing in it can end it or run.
#[test]
fn code_is_shown_as_code() {
    let w = world();
    let shown = |words: &str| {
        let text = w.page(w.note(Some("t"), words).source.id).text;
        let (_, body) = text.split_once("\n# t\n\n").unwrap();
        body.split("\n*Written").next().unwrap().to_owned()
    };
    for (words, body) in [
        (
            "So:\n```python\ndef f(x):\n\n    return [[x]]  # *y*\n```\nDone.",
            "> So:\n> ```\n> def f(x):\n> \n>     return [[x]]  # *y*\n> ```\n> Done.\n",
        ),
        // longer inside than outside, and the other kind of fence
        (
            "~~~~dataviewjs\n~~~\n`````\n~~~~~\nafter",
            "> ``````\n> ~~~\n> `````\n> ``````\n> after\n",
        ),
        ("  ```\n  a\n  ```", "> ```\n>   a\n> ```\n"),
        // to the end if nothing closes it
        ("```\na\nb", "> ```\n> a\n> b\n> ```\n"),
        // a line that only looks like the end
        ("```\n```x\n```", "> ````\n> ```x\n> ````\n"),
        // not blocks
        ("``` a ``` b", "> \\`\\`\\` a \\`\\`\\` b\n"),
        ("``a\nb", "> \\`\\`a\\\n> b\n"),
        // a template's command would run inside code too
        (
            "```\n<%* bad() %>\n```",
            "> \\`\\`\\`\\\n> \\<\\%\\* bad() \\%\\>\\\n> \\`\\`\\`\n",
        ),
    ] {
        assert_eq!(shown(words), body, "{words}");
    }
}

/// A plugin reads the whole file, the properties too.
#[test]
fn no_plugin_finds_a_command_or_a_field_in_stored_words() {
    let w = world();
    let bad = "<%* bad() %> rating:: 5";
    let c = w.concept(bad, Normal);
    w.claim(bad, &[c], Normal);
    w.note(Some(bad), bad);
    let chat = w.source(CHAT, Some(bad), "", LocalOnly);
    w.say(&chat, None, User, None, bad);
    let pages = w.render().pages;
    assert_eq!(pages.len(), 5);
    for p in pages {
        assert!(!p.text.contains("<%"), "{}", p.text);
        let (head, body) = p.text.split_once("\n---\n\n").unwrap();
        assert!(!body.contains("::"), "{body}");
        // still the same words to whatever reads the properties
        for line in head.lines().filter(|l| l.contains("bad()")) {
            let (_, value) = line.split_once(": ").unwrap();
            assert_eq!(serde_json::from_str::<String>(value).unwrap(), bad);
        }
    }
}

/// It could not be read back, so neither replaced nor removed.
#[test]
fn what_is_too_long_for_a_page_says_so() {
    let w = world();
    let note = w.note(Some("Stars"), &"*".repeat(MAX_PAGE_BYTES / 2 + 1));
    let p = w.page(note.source.id);
    assert!(
        p.text.contains("# Stars\n\n*This is too long"),
        "{}",
        p.text.len()
    );
    assert!(p.text.len() < 1000);
    // the longest there can be
    let length = |n: usize| {
        let w = world();
        let note = w.note(Some("Stars"), &"a".repeat(n));
        w.page(note.source.id).text.len()
    };
    let around = length(1) - 1;
    assert_eq!(length(MAX_PAGE_BYTES - around), MAX_PAGE_BYTES);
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

    /// Any words of a chat or note give a page with one set of properties,
    /// in which nothing outside a quotation is theirs.
    #[test]
    fn any_words_of_a_source_stay_words(title in "\\PC{1,60}", text in "[\\PC\n\r`~<%]{0,300}") {
        prop_assume!(!title.trim().is_empty());
        let w = world();
        let chat = w.source(CHAT, Some(&title), &text, Private);
        w.say(&chat, None, User, None, &text);
        w.source(NOTE, Some(&title), &text, Private);
        for p in w.render().pages {
            prop_assert!(!p.text.contains("<%"));
            let Some((_, body)) = p.text.split_once("\n---\n\n") else {
                return Err(TestCaseError::fail("no properties"));
            };
            for line in body.lines().filter(|l| !l.starts_with('>')) {
                let ours = line.is_empty() || line.starts_with(['#', '*', '-']);
                prop_assert!(ours, "{:?}", line);
            }
            let name = p.path.rsplit('/').next().unwrap_or_default();
            prop_assert!(name.len() <= 200 && !name.starts_with('.'));
        }
    }
}
