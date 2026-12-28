//! The Knowledge Service through the kernel (Stage Plan S01.14, second
//! slice): what each command does and refuses, that the owner's words stay
//! out of history, that crashes and retries give one effect, and that the
//! replay finds knowledge rows and ledger events that disagree.
#![cfg(unix)]

use std::collections::BTreeMap;
use std::path::Path;

use proptest::prelude::*;
use rikuri_api::{Request, Response, command};
use rikuri_domain::{ConceptId, PrivacyClass, SystemClock, SystemIdSource};
use rikuri_storage::StorageError;
use rikuri_testkit::CrashInjector;
use rikurid::crash::{CrashPoint, NoCrash, Progress};
use rikurid::{Idempotency, Kernel, KernelConfig};
use serde_json::{Value, json};

/// Fixtures and helpers. A `cfg(test)` module, so clippy's
/// allow-unwrap-in-tests applies to them as to the tests themselves.
#[cfg(test)]
mod support {
    use super::*;

    pub fn open_with(home: &Path, crash: Box<dyn rikurid::crash::CrashHook>) -> Kernel {
        Kernel::open(
            home,
            KernelConfig {
                ids: Box::new(SystemIdSource::new()),
                clock: Box::new(SystemClock),
                crash,
                idempotency: Idempotency::Enforced,
            },
        )
        .expect("kernel opens")
    }

    pub struct World {
        pub _dir: tempfile::TempDir,
        pub k: Kernel,
        pub n: std::cell::Cell<u32>,
    }

    /// An initialized home, without a knowledge space.
    pub fn initialized() -> World {
        let dir = tempfile::tempdir().unwrap();
        let k = open_with(&dir.path().join("home"), Box::new(NoCrash));
        ok(k.handle(&Request::new(command::SYSTEM_INIT, json!({}))));
        World {
            _dir: dir,
            k,
            n: std::cell::Cell::new(0),
        }
    }

    /// An initialized home with the owner's space.
    pub fn world() -> World {
        let w = initialized();
        w.done(command::SPACE_CREATE, json!({"name": "Personal"}));
        w
    }

    pub fn ok(r: Response) -> Value {
        assert!(r.error.is_none(), "refused: {r:?}");
        r.result.unwrap_or(Value::Null)
    }

    pub fn code(r: &Response) -> &'static str {
        r.error.as_ref().map_or("ok", |e| e.code.as_str())
    }

    impl World {
        pub fn write(&self, cmd: &str, params: Value) -> Response {
            self.n.set(self.n.get() + 1);
            let key = format!("knowledge-{:06}", self.n.get());
            self.k
                .handle(&Request::new(cmd, params).with_idempotency_key(&key))
        }
        pub fn done(&self, cmd: &str, params: Value) -> Value {
            ok(self.write(cmd, params))
        }
        pub fn read(&self, cmd: &str, params: Value) -> Value {
            ok(self.k.handle(&Request::new(cmd, params)))
        }
        pub fn concept(&self, label: &str) -> Value {
            self.done(command::CONCEPT_CREATE, json!({"label": label}))["concept_id"].clone()
        }
        pub fn claim(&self, text: &str, about: &[&Value]) -> Value {
            self.done(
                command::CLAIM_CREATE,
                json!({"text": text, "claim_type": "fact", "subjects": about}),
            )["claim_id"]
                .clone()
        }
        pub fn relation(&self, kind: &str, from: &Value, to: &Value) -> Value {
            self.done(
                command::RELATION_CREATE,
                json!({"relation_type": kind, "from": from, "to": to}),
            )["relation_id"]
                .clone()
        }
        /// The first column of `sql`, as text.
        pub fn rows(&self, sql: &str) -> Vec<String> {
            self.k
                .store()
                .read(|tx| -> Result<Vec<String>, StorageError> {
                    let mut st = tx.prepare(sql)?;
                    let rows = st.query_map([], |r| r.get::<_, String>(0))?;
                    Ok(rows.collect::<Result<_, _>>()?)
                })
                .unwrap()
        }
        pub fn clean(&self) {
            let problems = self.k.check_consistency().problems;
            assert!(problems.is_empty(), "{problems:?}");
        }
    }

    pub fn names(v: &Value, list: &str, field: &str) -> Vec<String> {
        v[list]
            .as_array()
            .unwrap_or(&vec![])
            .iter()
            .map(|r| r[field].as_str().unwrap_or_default().to_owned())
            .collect()
    }
}
use support::*;

#[test]
fn concepts_are_found_by_any_name_and_merges_are_reversible() {
    let w = world();
    let space = w.read(command::SPACE_SHOW, json!({}));
    assert_eq!(space["space"]["name"], "Personal");

    let a = w.done(
        command::CONCEPT_CREATE,
        json!({"label": "  FlashAttention ", "language": "en"}),
    );
    assert_eq!(a["status"], "accepted");
    let a = a["concept_id"].clone();
    w.done(
        command::CONCEPT_ALIAS,
        json!({"concept_id": a, "alias": "FA ideas"}),
    );
    let shown = w.read(command::CONCEPT_SHOW, json!({"concept_id": a}));
    // the spaces around a name are not part of it
    assert_eq!(shown["concept"]["label"], "FlashAttention");
    assert_eq!(shown["concept"]["language"], "en");
    assert_eq!(shown["aliases"][0]["alias"], "FA ideas");
    // nobody said which language, so none is claimed
    assert_eq!(shown["aliases"][0]["language"], "und");
    assert_eq!(shown["current"], a);
    for text in ["FlashAttention", "FA ideas", " FA ideas "] {
        let found = w.read(command::CONCEPT_FIND, json!({"text": text}));
        assert_eq!(names(&found, "concepts", "id"), [a.as_str().unwrap()]);
    }

    let b = w.done(
        command::CONCEPT_CREATE,
        json!({"label": "Flash Attention notes", "candidate": true}),
    );
    assert_eq!(b["status"], "candidate");
    let b = b["concept_id"].clone();
    let about_b = w.claim("It saves memory.", &[&b]);
    let merged = w.done(command::CONCEPT_MERGE, json!({"from": b, "into": a}));
    assert_eq!(merged["merged_into"], a);
    // the merged name leads to the survivor, and its claims follow
    let shown = w.read(command::CONCEPT_SHOW, json!({"concept_id": b}));
    assert_eq!(shown["concept"]["status"], "merged");
    assert_eq!(shown["current"], a);
    let found = w.read(
        command::CONCEPT_FIND,
        json!({"text": "Flash Attention notes"}),
    );
    assert_eq!(names(&found, "concepts", "id"), [a.as_str().unwrap()]);
    let claims = w.read(command::CLAIM_LIST, json!({"concept_id": a}));
    assert_eq!(names(&claims, "claims", "id"), [about_b.as_str().unwrap()]);

    // undone exactly: still a candidate, which can then be accepted
    let back = w.done(command::CONCEPT_UNMERGE, json!({"concept_id": b}));
    assert_eq!(back["status"], "candidate");
    let accepted = w.done(command::CONCEPT_ACCEPT, json!({"concept_id": b}));
    assert_eq!(accepted["status"], "accepted");
    let claims = w.read(command::CLAIM_LIST, json!({"concept_id": a}));
    assert_eq!(names(&claims, "claims", "id"), Vec::<String>::new());
    w.clean();
}

#[test]
fn claims_keep_their_history_and_show_both_sides() {
    let w = world();
    let topic = w.concept("coffee");
    let made = w.done(
        command::CLAIM_CREATE,
        json!({"text": "Coffee keeps me awake.", "claim_type": "hypothesis",
               "subjects": [topic, topic], "confidence_permille": 700,
               "valid_from": 1000, "valid_to": 2000, "observed_at": 1500}),
    );
    let old = made["claim_id"].clone();
    let shown = w.read(command::CLAIM_SHOW, json!({"claim_id": old}));
    let c = &shown["claim"];
    let owner = w.read(command::STATE_SHOW, json!({}))["owner"]["actor_id"].clone();
    assert_eq!(c["text"], "Coffee keeps me awake.");
    assert_eq!(c["claim_type"], "hypothesis");
    assert_eq!(c["subjects"], json!([topic]));
    assert_eq!(c["confidence_permille"], 700);
    assert_eq!(c["confidence_by"], owner);
    assert_eq!(c["asserted_by"], owner);
    assert_eq!(c["valid_from"], 1000);
    assert_eq!(c["valid_to"], 2000);
    assert_eq!(c["observed_at"], 1500);

    let new = w.claim("Coffee does not keep me awake.", &[&topic]);
    let shown = w.read(command::CLAIM_SHOW, json!({"claim_id": new}));
    assert_eq!(shown["claim"]["confidence_by"], Value::Null);
    assert_eq!(shown["claim"]["observed_at"], shown["claim"]["recorded_at"]);
    let r = w.relation("contradicts", &new, &old);
    for (claim, other) in [(&old, &new), (&new, &old)] {
        let shown = w.read(command::CLAIM_SHOW, json!({"claim_id": claim}));
        assert_eq!(&shown["opposing"][0]["claim"]["id"], other);
        assert_eq!(shown["opposing"][0]["relation"]["id"], r);
        assert_eq!(shown["truncated"], false);
    }

    let done = w.done(
        command::CLAIM_SUPERSEDE,
        json!({"old_claim_id": old, "new_claim_id": new}),
    );
    assert_eq!(done["superseded_by"], new);
    let shown = w.read(command::CLAIM_SHOW, json!({"claim_id": old}));
    assert_eq!(shown["claim"]["status"], "superseded");
    assert_eq!(shown["claim"]["text"], "Coffee keeps me awake.");
    assert_eq!(shown["claim"]["valid_from"], 1000);
    w.clean();
}

#[test]
fn relations_are_shown_listed_and_reviewed() {
    let w = world();
    let (a, b) = (w.concept("wheel"), w.concept("car"));
    let made = w.done(
        command::RELATION_CREATE,
        json!({"relation_type": "part_of", "from": a, "to": b, "strength_permille": 900,
               "valid_from": 5, "valid_to": 6}),
    );
    let id = made["relation_id"].clone();
    let shown = w.read(command::RELATION_SHOW, json!({"relation_id": id}));
    let r = &shown["relation"];
    assert_eq!(r["relation_type"], "part_of");
    assert_eq!((&r["from"], &r["to"]), (&a, &b));
    assert_eq!(r["strength_permille"], 900);
    assert_eq!((&r["valid_from"], &r["valid_to"]), (&json!(5), &json!(6)));
    assert_eq!(r["origin"], "human");
    assert_eq!(r["status"], "accepted");
    for of in [&a, &b] {
        let all = w.read(command::RELATION_LIST, json!({"of": of}));
        assert_eq!(names(&all, "relations", "id"), [id.as_str().unwrap()]);
    }
    for (decision, status) in [("reject", "rejected"), ("accept", "accepted")] {
        let done = w.done(
            command::RELATION_REVIEW,
            json!({"relation_id": id, "decision": decision}),
        );
        assert_eq!(done["status"], status);
        let again = w.write(
            command::RELATION_REVIEW,
            json!({"relation_id": id, "decision": decision}),
        );
        assert_eq!(code(&again), "invalid_state", "{again:?}");
    }
    let shown = w.read(command::RELATION_SHOW, json!({"relation_id": id}));
    assert!(shown["relation"]["reviewed_by"].is_string());
    w.clean();
}

#[test]
fn a_correction_stands_beside_the_relation_it_corrects() {
    let w = world();
    let (a, b) = (
        w.concept("tea"),
        w.done(
            command::CONCEPT_CREATE,
            json!({"label": "sleep", "privacy_class": "private"}),
        )["concept_id"]
            .clone(),
    );
    let old = w.done(
        command::RELATION_CREATE,
        json!({"relation_type": "related_to", "from": a, "to": b, "strength_permille": 900,
               "valid_from": 5, "valid_to": 9, "privacy_class": "local_only"}),
    )["relation_id"]
        .clone();
    let show = |id: &Value| w.read(command::RELATION_SHOW, json!({"relation_id": id}));
    let before = show(&old);
    assert_eq!(before["corrected_by"], Value::Null);
    let mut newest = old.clone();
    let mut fix = |change: Value| {
        let mut p = change;
        p["relation_id"] = newest.clone();
        let done = w.done(command::RELATION_CORRECT, p);
        assert_eq!(done["corrects"], newest);
        assert_eq!(done["status"], "accepted");
        newest = done["relation_id"].clone();
        let shown = show(&newest);
        assert_eq!(shown["relation"]["corrects"], done["corrects"]);
        let r = &shown["relation"];
        // what no correction can touch
        for field in ["relation_type", "from", "to", "privacy_class", "space_id"] {
            assert_eq!(r[field], before["relation"][field], "{field}");
        }
        assert_ne!(r["deletion_unit"], before["relation"]["deletion_unit"]);
        json!([r["strength_permille"], r["valid_from"], r["valid_to"]])
    };
    // only what is named changes
    assert_eq!(fix(json!({"strength_permille": 300})), json!([300, 5, 9]));
    assert_eq!(fix(json!({"valid_from": 6})), json!([300, 6, 9]));
    assert_eq!(fix(json!({"valid_to": 8})), json!([300, 6, 8]));
    assert_eq!(fix(json!({"clear": ["valid_to"]})), json!([300, 6, null]));
    assert_eq!(
        fix(json!({"clear": ["strength_permille", "valid_from"], "valid_to": 4})),
        json!([null, null, 4])
    );
    // the first one is still there, crossed out, and says what replaced it
    let after = show(&old);
    assert_eq!(after["relation"]["status"], "rejected");
    assert_eq!(after["relation"]["strength_permille"], 900);
    assert!(after["corrected_by"].is_string());
    let all = w.read(command::RELATION_LIST, json!({"of": a}));
    let live = all["relations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["status"] == "accepted");
    assert_eq!(names(&all, "relations", "id").len(), 6);
    assert_eq!(live.count(), 1);

    let events = w.rows("SELECT event_id FROM events");
    let nobody = old
        .as_str()
        .unwrap()
        .replace(|c: char| c.is_ascii_digit(), "7");
    for (id, change, expected) in [
        (&old, json!({"strength_permille": 1}), "invalid_state"),
        (&newest, json!({}), "invalid_request"),
        (&newest, json!({"valid_to": 4}), "invalid_request"),
        (
            &newest,
            json!({"strength_permille": 1001}),
            "invalid_request",
        ),
        (&newest, json!({"valid_from": 5}), "invalid_request"),
        (&newest, json!({"clear": ["strength"]}), "invalid_request"),
        (
            &newest,
            json!({"valid_to": 1, "clear": ["valid_to"]}),
            "invalid_request",
        ),
        // the type and the ends are another relation's business
        (&newest, json!({"to": a}), "invalid_request"),
        (&json!(nobody), json!({"strength_permille": 1}), "not_found"),
    ] {
        let mut p = change.clone();
        p["relation_id"] = id.clone();
        let r = w.write(command::RELATION_CORRECT, p);
        assert_eq!(code(&r), expected, "{change}: {r:?}");
    }
    let revive = w.write(
        command::RELATION_REVIEW,
        json!({"relation_id": old, "decision": "accept"}),
    );
    assert_eq!(code(&revive), "invalid_state", "{revive:?}");
    assert_eq!(w.rows("SELECT event_id FROM events"), events);
    w.clean();
}

#[test]
fn lists_say_when_there_is_more() {
    let w = world();
    let ids: Vec<Value> = (0..3).map(|i| w.concept(&format!("c{i}"))).collect();
    let hub = &ids[0];
    for other in &ids[1..] {
        w.relation("related_to", hub, other);
        w.claim("x", &[hub]);
    }
    for (cmd, params, list, all) in [
        (command::CONCEPT_LIST, json!({}), "concepts", 3),
        (command::CLAIM_LIST, json!({}), "claims", 2),
        (command::CLAIM_LIST, json!({"concept_id": hub}), "claims", 2),
        (command::RELATION_LIST, json!({"of": hub}), "relations", 2),
    ] {
        for (limit, more) in [(all, false), (all - 1, true), (200, false)] {
            let mut p = params.clone();
            p["limit"] = json!(limit);
            let r = w.read(cmd, p.clone());
            assert_eq!(r["truncated"], more, "{cmd} {p}: {r}");
            let shown = r[list].as_array().map_or(0, Vec::len);
            assert_eq!(shown, limit.min(all), "{cmd} {p}");
        }
        for limit in [0, 201] {
            let mut p = params.clone();
            p["limit"] = json!(limit);
            let r = w.k.handle(&Request::new(cmd, p));
            assert_eq!(code(&r), "invalid_request", "{cmd}: {r:?}");
        }
    }
    let twins = [w.concept("twin"), w.concept("twin")];
    let r = w.read(command::CONCEPT_FIND, json!({"text": "twin", "limit": 1}));
    assert_eq!(r["concepts"][0]["id"], twins[0]);
    assert_eq!(r["truncated"], true);
}

/// Derived rows are at least as private as what they are about, without the
/// owner having to say so.
#[test]
fn privacy_is_inherited_and_cannot_be_lowered() {
    let w = world();
    let concept = |class: &str| {
        let made = w.done(
            command::CONCEPT_CREATE,
            json!({"label": class, "privacy_class": class}),
        );
        assert_eq!(made["privacy_class"], class);
        made["concept_id"].clone()
    };
    let (open, private, local) = (concept("normal"), concept("private"), concept("local_only"));
    let claim = |about: Value, class: Value| {
        w.write(
            command::CLAIM_CREATE,
            json!({"text": "t", "claim_type": "fact", "subjects": about,
                   "privacy_class": class}),
        )
    };
    let made = ok(claim(json!([private, local, open]), Value::Null));
    assert_eq!(made["privacy_class"], "local_only");
    assert_eq!(ok(claim(json!([]), Value::Null))["privacy_class"], "normal");
    assert_eq!(
        ok(claim(json!([open]), json!("secret")))["privacy_class"],
        "secret"
    );
    let lowered = claim(json!([local]), json!("private"));
    assert_eq!(code(&lowered), "invalid_request", "{lowered:?}");

    let link = |to: &Value, class: Value| {
        w.write(
            command::RELATION_CREATE,
            json!({"relation_type": "uses", "from": open, "to": to, "privacy_class": class}),
        )
    };
    assert_eq!(code(&link(&local, json!("normal"))), "invalid_request");
    assert_eq!(
        ok(link(&local, Value::Null))["privacy_class"],
        PrivacyClass::LocalOnly.as_str()
    );
    w.clean();
}

/// A row about a concept that was merged is read as being about the one it was
/// merged into, so it is as private as that one, through every step up.
#[test]
fn what_is_new_is_as_private_as_what_a_merge_leads_to() {
    let w = world();
    let concept = |label: &str, class: &str| {
        let params = json!({"label": label, "privacy_class": class});
        w.done(command::CONCEPT_CREATE, params)["concept_id"].clone()
    };
    let (a, b, c) = (
        concept("a", "normal"),
        concept("b", "local_only"),
        concept("c", "private"),
    );
    let other = concept("other", "normal");
    let before = w.relation("uses", &a, &other);
    w.done(command::CONCEPT_MERGE, json!({"from": a, "into": b}));
    w.done(command::CONCEPT_MERGE, json!({"from": b, "into": c}));
    let class = |cmd: &str, params: Value| {
        let r = w.write(cmd, params);
        match code(&r) {
            "ok" => ok(r)["privacy_class"].as_str().unwrap().to_owned(),
            other => other.to_owned(),
        }
    };
    let claim = |about: &Value, class: Value| json!({"text": "t", "claim_type": "fact", "subjects": [about], "privacy_class": class});
    let link = |kind: &str, class: Value| json!({"relation_type": kind, "from": a, "to": other, "privacy_class": class});
    // the one in the middle is the strictest
    for (cmd, params, expected) in [
        (command::CLAIM_CREATE, claim(&a, Value::Null), "local_only"),
        (
            command::CLAIM_CREATE,
            claim(&a, json!("private")),
            "invalid_request",
        ),
        (command::CLAIM_CREATE, claim(&a, json!("secret")), "secret"),
        // what was merged into it does not make a concept stricter
        (command::CLAIM_CREATE, claim(&c, Value::Null), "private"),
        (
            command::RELATION_CREATE,
            link("depends_on", json!("private")),
            "invalid_request",
        ),
        (
            command::RELATION_CREATE,
            link("depends_on", Value::Null),
            "local_only",
        ),
    ] {
        assert_eq!(class(cmd, params.clone()), expected, "{cmd} {params}");
    }
    // a correction of an older relation takes the class of what it is now
    // about; the older one never changes
    let params = json!({"relation_id": before, "strength_permille": 5});
    let new = w.done(command::RELATION_CORRECT, params)["relation_id"].clone();
    let shown = |id: &Value| {
        let r = w.read(command::RELATION_SHOW, json!({"relation_id": id}));
        r["relation"]["privacy_class"].clone()
    };
    assert_eq!(
        (shown(&before), shown(&new)),
        (json!("normal"), json!("local_only"))
    );
    // and once the merge is undone, only the concept itself counts
    w.done(command::CONCEPT_UNMERGE, json!({"concept_id": a}));
    assert_eq!(
        class(command::CLAIM_CREATE, claim(&a, Value::Null)),
        "normal"
    );
    w.clean();
}

/// A concept that is no longer in use keeps all it has, says so wherever it
/// is shown, and comes back when it is accepted.
#[test]
fn a_deprecated_concept_keeps_everything_and_can_come_back() {
    let w = world();
    let (a, b) = (w.concept("a"), w.concept("b"));
    let claim = w.claim("x", &[&a]);
    let link = w.relation("uses", &a, &b);
    let of = |id: &Value| json!({"concept_id": id});
    let done = w.done(command::CONCEPT_DEPRECATE, of(&a));
    assert_eq!(done["status"], "deprecated");
    assert_eq!(done["concept_id"], a);
    let status = |id: &Value| w.read(command::CONCEPT_SHOW, of(id))["concept"]["status"].clone();
    assert_eq!(
        (status(&a), status(&b)),
        (json!("deprecated"), json!("accepted"))
    );
    let found = w.read(command::CONCEPT_FIND, json!({"text": "a"}));
    assert_eq!(names(&found, "concepts", "status"), ["deprecated"]);
    let claims = w.read(command::CLAIM_LIST, of(&a));
    assert_eq!(names(&claims, "claims", "id"), [claim.as_str().unwrap()]);
    let links = w.read(command::RELATION_LIST, json!({"of": a}));
    assert_eq!(names(&links, "relations", "id"), [link.as_str().unwrap()]);

    // only once; not while it is merged; and a merge remembers it
    let refused = |id: &Value| code(&w.write(command::CONCEPT_DEPRECATE, of(id)));
    assert_eq!(refused(&a), "invalid_state");
    w.done(command::CONCEPT_MERGE, json!({"from": a, "into": b}));
    assert_eq!(refused(&a), "invalid_state");
    assert_eq!(
        code(&w.write(command::CONCEPT_ACCEPT, of(&a))),
        "invalid_state"
    );
    w.done(command::CONCEPT_UNMERGE, of(&a));
    assert_eq!(status(&a), "deprecated");
    assert_eq!(
        w.done(command::CONCEPT_ACCEPT, of(&a))["status"],
        "accepted"
    );

    // a candidate that will not be needed after all
    let c = w.done(
        command::CONCEPT_CREATE,
        json!({"label": "c", "candidate": true}),
    );
    w.done(command::CONCEPT_DEPRECATE, of(&c["concept_id"]));
    assert_eq!(status(&c["concept_id"]), "deprecated");
    let nobody = ConceptId::generate(&SystemIdSource::new()).unwrap();
    assert_eq!(refused(&json!(nobody)), "not_found");
    w.clean();
}

/// Every row has a deletion unit, and no two share one.
#[test]
fn every_row_can_be_forgotten_on_its_own() {
    let w = world();
    let (a, b) = (w.concept("a"), w.concept("b"));
    w.claim("one", &[&a]);
    w.claim("two", &[&a]);
    w.relation("uses", &a, &b);
    let units = w.rows(
        "SELECT deletion_unit_id FROM concept UNION ALL SELECT deletion_unit_id FROM claim
         UNION ALL SELECT deletion_unit_id FROM rel",
    );
    let distinct: std::collections::BTreeSet<_> = units.iter().collect();
    assert_eq!((units.len(), distinct.len()), (5, 5), "{units:?}");
}

/// The ledger and the idempotency records can never be edited, so the
/// owner's words must not reach them.
#[test]
fn the_owners_words_stay_out_of_history() {
    let w = initialized();
    w.done(command::SPACE_CREATE, json!({"name": "wordspace"}));
    let made = w.done(command::CONCEPT_CREATE, json!({"label": "wordlabel"}));
    let c = made["concept_id"].clone();
    w.done(
        command::CONCEPT_ALIAS,
        json!({"concept_id": c, "alias": "wordalias"}),
    );
    w.claim("wordclaim", &[&c]);
    // and a refusal does not echo a claim either
    let refused = w.write(
        command::CLAIM_CREATE,
        json!({"text": "wordclaim\u{7}", "claim_type": "fact"}),
    );
    assert_eq!(code(&refused), "invalid_request");
    let history = [
        format!("{refused:?}"),
        w.read(command::LEDGER_TAIL, json!({"limit": 1000}))
            .to_string(),
        w.rows("SELECT json_group_array(json_array(command, response)) FROM idempotency")
            .join(""),
        format!("{:?}", w.k.check_consistency()),
    ]
    .join("\n");
    assert!(history.contains("claim.created"), "{history}");
    assert!(!history.contains("word"), "{history}");
}

/// A record of a command is never deleted, so a hash of its words would
/// confirm a guess after they are forgotten (ADR 0020 §2).
#[test]
fn no_hash_of_the_owners_words_is_kept() {
    let w = world();
    let concept = json!({"label": "Anna"});
    let id = w.done(command::CONCEPT_CREATE, concept.clone())["concept_id"].clone();
    let alias = json!({"concept_id": id, "alias": "Annie"});
    w.done(command::CONCEPT_ALIAS, alias.clone());
    let claim = json!({"text": "Anna is ill.", "claim_type": "fact", "subjects": [id]});
    w.done(command::CLAIM_CREATE, claim.clone());
    let kept = w.rows("SELECT request_hash FROM idempotency");
    for (cmd, params) in [
        (command::CONCEPT_CREATE, concept),
        (command::CONCEPT_ALIAS, alias),
        (command::CLAIM_CREATE, claim),
    ] {
        let guess = rikuri_ledger::request_hash(cmd, &params);
        assert!(!kept.contains(&guess), "{cmd} confirms a guess");
    }
}

/// An earlier build put the words in the hash. A home it wrote gives those
/// hashes up when it is opened, and no file keeps them after a forget.
#[test]
fn an_older_homes_hashes_of_the_words_are_gone_too() {
    let mut w = world();
    let home = w._dir.path().join("home");
    let concept = json!({"label": "Anna"});
    let id = w.done(command::CONCEPT_CREATE, concept.clone())["concept_id"].clone();
    let alias = json!({"concept_id": id, "alias": "Annie"});
    w.done(command::CONCEPT_ALIAS, alias.clone());
    let claim = json!({"text": "Anna is ill.", "claim_type": "fact", "subjects": [id]});
    w.done(command::CLAIM_CREATE, claim.clone());
    let guesses = [
        (command::CONCEPT_CREATE, concept),
        (command::CONCEPT_ALIAS, alias),
        (command::CLAIM_CREATE, claim),
    ]
    .map(|(cmd, params)| (cmd, rikuri_ledger::request_hash(cmd, &params)));
    // as the earlier build left it
    let others = "SELECT request_hash FROM idempotency WHERE command = 'space.create'";
    let kept = w.rows(others);
    let mut sql = String::from("DROP TRIGGER idempotency_no_update;");
    for (cmd, hash) in &guesses {
        sql += &format!("UPDATE idempotency SET request_hash = '{hash}' WHERE command = '{cmd}';");
    }
    sql += "CREATE TRIGGER idempotency_no_update BEFORE UPDATE ON idempotency
            BEGIN SELECT RAISE(ABORT, 'idempotency records are append-only'); END;
            DELETE FROM schema_migrations WHERE component = 'ledger' AND version = 3;";
    w.k.store()
        .write(|tx| -> Result<(), StorageError> { Ok(tx.execute_batch(&sql)?) })
        .unwrap();
    drop(w.k);
    w.k = open_with(&home, Box::new(NoCrash));
    let done = w.done(command::CONCEPT_FORGET, json!({"concept_id": id}));
    assert_eq!(done["erased"], true);
    let state = std::fs::read_dir(home.join("state")).unwrap();
    for file in state.map(|e| e.unwrap().path()) {
        let bytes = std::fs::read(&file).unwrap();
        for (cmd, hash) in &guesses {
            let found = bytes.windows(hash.len()).any(|b| b == hash.as_bytes());
            assert!(!found, "{cmd} confirms a guess in {}", file.display());
        }
    }
    // the rest of the history is as it was, and still cannot be changed
    assert_eq!(w.rows(others), kept);
    let change = |tx: &rikuri_storage::Tx<'_>| -> Result<(), StorageError> {
        Ok(tx.execute_batch("UPDATE idempotency SET request_hash = 'x'")?)
    };
    assert!(w.k.store().write(change).is_err());
    w.clean();
}

/// What the hash leaves out is compared with what was stored.
#[test]
fn a_retry_with_other_words_is_a_conflict() {
    let w = world();
    let id = w.concept("Anna");
    w.done(
        command::CONCEPT_ALIAS,
        json!({"concept_id": id, "alias": "Anne"}),
    );
    // names are told apart by when they were added, to the millisecond
    std::thread::sleep(std::time::Duration::from_millis(5));
    let cases = [
        (command::CONCEPT_CREATE, "label", json!({"label": "Bob"})),
        (
            command::CONCEPT_ALIAS,
            "alias",
            json!({"concept_id": id, "alias": "Annie"}),
        ),
        (
            command::CLAIM_CREATE,
            "text",
            json!({"text": "Anna sings.", "claim_type": "fact", "subjects": [id]}),
        ),
    ];
    for (n, (cmd, words, params)) in cases.into_iter().enumerate() {
        let send = |params: &Value| {
            let key = format!("retry-words-{n}");
            w.k.handle(&Request::new(cmd, params.clone()).with_idempotency_key(&key))
        };
        let first = ok(send(&params));
        // spaces around the words are typing
        let mut spaced = params.clone();
        spaced[words] = json!(format!(" {} ", params[words].as_str().unwrap()));
        for same in [&params, &spaced] {
            let again = send(same);
            assert!(again.replayed && again.result.as_ref() == Some(&first));
        }
        // another name the concept has is still another name
        for other in ["Anne", "Zoe"] {
            let mut changed = params.clone();
            changed[words] = json!(other);
            assert_eq!(code(&send(&changed)), "idempotency_conflict", "{cmd}");
        }
    }
    w.clean();
}

#[test]
fn refusals_have_a_reason_and_change_nothing() {
    let w = initialized();
    // before there is a space: reads are empty, writes say what to do
    assert_eq!(w.read(command::SPACE_SHOW, json!({}))["space"], Value::Null);
    assert_eq!(
        w.read(command::CONCEPT_LIST, json!({}))["concepts"],
        json!([])
    );
    let early = w.write(command::CONCEPT_CREATE, json!({"label": "x"}));
    assert_eq!(code(&early), "invalid_state", "{early:?}");
    assert!(format!("{early:?}").contains("rikuri space create"));

    w.done(command::SPACE_CREATE, json!({"name": "Personal"}));
    let (a, b) = (w.concept("a"), w.concept("b"));
    let (x, y) = (w.claim("x", &[&a]), w.claim("y", &[]));
    w.relation("contradicts", &x, &y);
    w.done(command::CONCEPT_MERGE, json!({"from": b, "into": a}));
    let nobody = ConceptId::generate(&SystemIdSource::new()).unwrap();
    let task = "task_01ARZ3NDEKTSV4RRFFQ69G5FAV";
    let before = w.rows("SELECT event_id FROM events");

    let claim = |field: &str, v: Value| {
        let mut p = json!({"text": "t", "claim_type": "fact"});
        p[field] = v;
        (command::CLAIM_CREATE, p)
    };
    let link = |kind: &str, from: &Value, to: &Value| {
        (
            command::RELATION_CREATE,
            json!({"relation_type": kind, "from": from, "to": to}),
        )
    };
    for ((cmd, params), expected) in [
        (
            (command::SPACE_CREATE, json!({"name": "Second"})),
            "invalid_state",
        ),
        (
            (command::CONCEPT_CREATE, json!({"label": "  "})),
            "invalid_request",
        ),
        (
            (
                command::CONCEPT_CREATE,
                json!({"label": "x", "language": "English"}),
            ),
            "invalid_request",
        ),
        // a caller cannot name an author or a space
        (
            (
                command::CONCEPT_CREATE,
                json!({"label": "x", "created_by": "actor_x"}),
            ),
            "invalid_request",
        ),
        (
            (
                command::CONCEPT_CREATE,
                json!({"label": "x", "space_id": "s"}),
            ),
            "invalid_request",
        ),
        (
            (command::CONCEPT_ACCEPT, json!({"concept_id": a})),
            "invalid_state",
        ),
        (
            (command::CONCEPT_ACCEPT, json!({"concept_id": nobody})),
            "not_found",
        ),
        (
            (
                command::CONCEPT_ALIAS,
                json!({"concept_id": b, "alias": "z"}),
            ),
            "invalid_state",
        ),
        (
            (command::CONCEPT_MERGE, json!({"from": a, "into": a})),
            "invalid_request",
        ),
        (
            (command::CONCEPT_MERGE, json!({"from": a, "into": nobody})),
            "not_found",
        ),
        (
            (command::CONCEPT_UNMERGE, json!({"concept_id": a})),
            "invalid_state",
        ),
        (claim("claim_type", json!("rumour")), "invalid_request"),
        (claim("subjects", json!([nobody])), "not_found"),
        (claim("confidence_permille", json!(1001)), "invalid_request"),
        (claim("asserted_by", json!("actor_x")), "invalid_request"),
        (
            (
                command::CLAIM_SUPERSEDE,
                json!({"old_claim_id": x, "new_claim_id": x}),
            ),
            "invalid_request",
        ),
        // one edge in either direction
        (link("contradicts", &y, &x), "invalid_state"),
        (link("contradicts", &a, &x), "invalid_request"),
        (link("opposes", &x, &y), "invalid_request"),
        // a claim is not evidence
        (link("cites", &x, &y), "invalid_request"),
        (link("uses", &a, &json!(task)), "invalid_request"),
        (link("uses", &json!(task), &a), "invalid_request"),
        (link("uses", &a, &json!(nobody)), "not_found"),
    ] {
        let r = w.write(cmd, params.clone());
        assert_eq!(code(&r), expected, "{cmd} {params}: {r:?}");
    }
    let named = w.write(link("opposes", &x, &y).0, link("opposes", &x, &y).1);
    assert!(
        format!("{named:?}").contains("supports, contradicts"),
        "the refusal lists what is allowed: {named:?}"
    );
    assert_eq!(w.rows("SELECT event_id FROM events"), before);

    // reads: a mistyped ID is an error, not an empty answer
    let id = |prefix: &str| nobody.to_string().replace("concept", prefix);
    for (cmd, params, expected) in [
        (
            command::CONCEPT_SHOW,
            json!({"concept_id": nobody}),
            "not_found",
        ),
        (
            command::CLAIM_SHOW,
            json!({"claim_id": id("claim")}),
            "not_found",
        ),
        (
            command::CLAIM_LIST,
            json!({"concept_id": nobody}),
            "not_found",
        ),
        (
            command::RELATION_SHOW,
            json!({"relation_id": id("rel")}),
            "not_found",
        ),
        (command::RELATION_LIST, json!({"of": nobody}), "not_found"),
        (
            command::RELATION_LIST,
            json!({"of": id("claim")}),
            "not_found",
        ),
        (
            command::RELATION_LIST,
            json!({"of": task}),
            "invalid_request",
        ),
    ] {
        let r = w.k.handle(&Request::new(cmd, params));
        assert_eq!(code(&r), expected, "{cmd}: {r:?}");
        let keyed = Request::new(cmd, json!({"limit": 5})).with_idempotency_key("read-key-0001");
        assert_eq!(code(&w.k.handle(&keyed)), "invalid_request");
    }
    let keyless = Request::new(command::CONCEPT_CREATE, json!({"label": "x"}));
    assert_eq!(code(&w.k.handle(&keyless)), "invalid_request");
    let keyed_read =
        Request::new(command::SPACE_SHOW, json!({})).with_idempotency_key("read-key-0002");
    assert_eq!(code(&w.k.handle(&keyed_read)), "invalid_request");
    w.clean();
    // none of it counted against the store
    let health = w.read(command::SYSTEM_HEALTH, json!({}));
    assert_eq!(health["state"], "healthy", "{health}");
}

#[test]
fn nothing_works_before_init() {
    let dir = tempfile::tempdir().unwrap();
    let k = open_with(&dir.path().join("home"), Box::new(NoCrash));
    for req in [
        Request::new(command::SPACE_CREATE, json!({"name": "x"}))
            .with_idempotency_key("early-key-0001"),
        Request::new(command::CONCEPT_LIST, json!({})),
        Request::new(command::SPACE_SHOW, json!({})),
    ] {
        assert_eq!(code(&k.handle(&req)), "not_initialized", "{}", req.command);
    }
}

/// Another person's space on the same node is invisible: not listed, not
/// counted, not found, and not writable (T01.17 through the service).
#[test]
fn another_owners_space_is_invisible_through_the_service() {
    let w = world();
    let mine = w.concept("shared label");
    let theirs =
        w.k.store()
            .write(|tx| {
                use rikuri_knowledge as rk;
                let ids = SystemIdSource::new();
                let now = rikuri_domain::Timestamp(1);
                let other = rikuri_domain::ActorId::generate(&ids)?;
                let space = rk::create_personal_space(tx, &ids, now, other, "Theirs")?;
                let scope = rk::SpaceScope::for_owner(tx, other)?;
                rk::create_concept(
                    tx,
                    &scope,
                    &ids,
                    now,
                    &rk::NewConcept {
                        space_id: space.id,
                        label: "shared label",
                        language: "en",
                        status: rk::ConceptStatus::Accepted,
                        created_by: other,
                        privacy_class: PrivacyClass::Normal,
                        deletion_unit: None,
                    },
                )
            })
            .unwrap()
            .id;
    for (cmd, params) in [
        (command::CONCEPT_LIST, json!({"limit": 200})),
        (command::CONCEPT_FIND, json!({"text": "shared label"})),
    ] {
        let seen = w.read(cmd, params);
        assert_eq!(names(&seen, "concepts", "id"), [mine.as_str().unwrap()]);
        assert_eq!(seen["truncated"], false);
    }
    let missing = ConceptId::generate(&SystemIdSource::new()).unwrap();
    let probe = |id: ConceptId| {
        let shown = w.k.handle(&Request::new(
            command::CONCEPT_SHOW,
            json!({"concept_id": id}),
        ));
        let merged = w.write(command::CONCEPT_MERGE, json!({"from": mine, "into": id}));
        (shown.error, merged.error)
    };
    let (shown, merged) = probe(theirs);
    assert!(shown.is_some() && merged.is_some());
    assert_eq!((shown, merged), probe(missing));
    // the replay does see it, because no command put it there
    let problems = w.k.check_consistency().problems.join("\n");
    assert!(problems.contains(&theirs.to_string()), "{problems}");
}

// ------------------------------------------------------ crash and replay

/// Every knowledge write once, in an order each can follow. Later requests
/// use IDs from earlier answers.
fn lifecycle(send: &mut dyn FnMut(Request) -> Value) {
    let mut n = 0;
    let mut go = |cmd: &str, params: Value| {
        n += 1;
        send(Request::new(cmd, params).with_idempotency_key(&format!("life-{n:06}")))
    };
    go(command::SPACE_CREATE, json!({"name": "Personal"}));
    let mut concept = |label: &str, candidate: bool| {
        go(
            command::CONCEPT_CREATE,
            json!({"label": label, "candidate": candidate}),
        )["concept_id"]
            .clone()
    };
    let (a, b) = (concept("a", true), concept("b", false));
    go(command::CONCEPT_ACCEPT, json!({"concept_id": a}));
    go(
        command::CONCEPT_ALIAS,
        json!({"concept_id": a, "alias": "z"}),
    );
    go(command::CONCEPT_MERGE, json!({"from": a, "into": b}));
    go(command::CONCEPT_UNMERGE, json!({"concept_id": a}));
    let mut claim = |text: &str| {
        go(
            command::CLAIM_CREATE,
            json!({"text": text, "claim_type": "fact", "subjects": [a, b]}),
        )["claim_id"]
            .clone()
    };
    let (x, y) = (claim("x"), claim("y"));
    let r = go(
        command::RELATION_CREATE,
        json!({"relation_type": "contradicts", "from": x, "to": y}),
    );
    go(
        command::RELATION_REVIEW,
        json!({"relation_id": r["relation_id"], "decision": "reject"}),
    );
    go(
        command::RELATION_CORRECT,
        json!({"relation_id": r["relation_id"], "strength_permille": 5}),
    );
    go(
        command::CLAIM_SUPERSEDE,
        json!({"old_claim_id": x, "new_claim_id": y}),
    );
    go(command::CONCEPT_DEPRECATE, json!({"concept_id": a}));
    // y stays while the concept is not all it is about; x holds again
    go(command::CONCEPT_FORGET, json!({"concept_id": a}));
    go(command::CLAIM_FORGET, json!({"claim_id": y}));
}

const WRITES: [&str; 14] = [
    command::SPACE_CREATE,
    command::CONCEPT_CREATE,
    command::CONCEPT_ACCEPT,
    command::CONCEPT_DEPRECATE,
    command::CONCEPT_ALIAS,
    command::CONCEPT_MERGE,
    command::CONCEPT_UNMERGE,
    command::CLAIM_CREATE,
    command::CLAIM_SUPERSEDE,
    command::RELATION_CREATE,
    command::RELATION_REVIEW,
    command::RELATION_CORRECT,
    command::CONCEPT_FORGET,
    command::CLAIM_FORGET,
];

/// The crash points sit where Test Strategy §5 puts them for these commands
/// too, each recovers to one effect, and a replay writes nothing.
#[test]
fn every_crash_point_of_every_write_recovers_with_one_effect() {
    for &point in CrashPoint::ALL {
        let dir = tempfile::tempdir().unwrap();
        let crash = CrashInjector::new();
        let k = open_with(&dir.path().join("home"), Box::new(crash.clone()));
        ok(k.handle(&Request::new(command::SYSTEM_INIT, json!({}))));
        let mut sent = std::collections::BTreeSet::new();
        lifecycle(&mut |req| {
            let at = format!("{point}@{}", req.command);
            sent.insert(req.command.clone());
            crash.clear_seen();
            crash.arm(Some(point));
            let lost = k.handle(&req);
            assert_eq!(code(&lost), "daemon_unavailable", "{at}: {lost:?}");
            let committed = matches!(point, CrashPoint::AfterCommit | CrashPoint::BeforeResponse);
            let expected = match point {
                CrashPoint::BeforeTransaction => Progress::default(),
                CrashPoint::AfterStateWrite => Progress {
                    transaction_open: true,
                    state_written: true,
                    ..Progress::default()
                },
                _ => Progress {
                    transaction_open: false,
                    state_written: true,
                    events_appended: true,
                    idempotency_recorded: true,
                    committed: true,
                },
            };
            let reached = crash.seen().last().map(|(p, _, progress)| (*p, *progress));
            assert_eq!(reached, Some((point, expected)), "{at}");

            let retried = k.handle(&req);
            assert_eq!(retried.replayed, committed, "{at}: {retried:?}");
            let again = k.handle(&req);
            assert!(again.replayed && again.result == retried.result, "{at}");
            let problems = k.check_consistency().problems;
            assert!(problems.is_empty(), "{at}: {problems:?}");
            ok(retried)
        });
        assert_eq!(sent, WRITES.iter().map(|c| (*c).to_owned()).collect());
    }
}

#[derive(Debug, Clone)]
struct Op {
    /// Which write, and which existing rows it names.
    kind: usize,
    a: usize,
    b: usize,
    crash: Option<CrashPoint>,
    resend: bool,
}

fn op() -> impl Strategy<Value = Op> {
    let crash = prop_oneof![
        2 => Just(None),
        1 => proptest::sample::select(CrashPoint::ALL.to_vec()).prop_map(Some),
    ];
    (1..WRITES.len(), 0..8usize, 0..8usize, crash, any::<bool>()).prop_map(
        |(kind, a, b, crash, resend)| Op {
            kind,
            a,
            b,
            crash,
            resend,
        },
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Whatever the order, the crashes and the retries: one row per create
    /// that succeeded, state that agrees with history, and no row that ever
    /// changes its ID, space or author (T01.18).
    #[test]
    fn any_sequence_leaves_state_that_agrees_with_history(
        ops in proptest::collection::vec(op(), 1..40)
    ) {
        let dir = tempfile::tempdir().unwrap();
        let crash = CrashInjector::new();
        let k = open_with(&dir.path().join("home"), Box::new(crash.clone()));
        ok(k.handle(&Request::new(command::SYSTEM_INIT, json!({}))));
        let space = Request::new(command::SPACE_CREATE, json!({"name": "P"}))
            .with_idempotency_key("space-key-0001");
        ok(k.handle(&space));
        let mut made: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
        let mut identity: BTreeMap<String, Value> = BTreeMap::new();
        for (n, op) in ops.iter().enumerate() {
            let pick = |list: &str, i: usize| {
                let rows = made.get(list).filter(|r| !r.is_empty())?;
                Some(rows[i % rows.len()].clone())
            };
            let cmd = WRITES[op.kind];
            let params = (|| Some(match cmd {
                command::CONCEPT_CREATE => json!({"label": format!("c{}", op.a), "candidate": op.b % 2 == 0}),
                command::CONCEPT_ACCEPT | command::CONCEPT_DEPRECATE | command::CONCEPT_UNMERGE | command::CONCEPT_FORGET => json!({"concept_id": pick("concept_id", op.a)?}),
                command::CONCEPT_ALIAS => json!({"concept_id": pick("concept_id", op.a)?, "alias": format!("n{}", op.b)}),
                command::CONCEPT_MERGE => json!({"from": pick("concept_id", op.a)?, "into": pick("concept_id", op.b)?}),
                command::CLAIM_FORGET => json!({"claim_id": pick("claim_id", op.a)?}),
                command::CLAIM_CREATE => json!({"text": "t", "claim_type": "fact",
                    "subjects": [pick("concept_id", op.a)?, pick("concept_id", op.b)?]}),
                command::CLAIM_SUPERSEDE => json!({"old_claim_id": pick("claim_id", op.a)?, "new_claim_id": pick("claim_id", op.b)?}),
                command::RELATION_CREATE => json!({"relation_type": "contradicts",
                    "from": pick("claim_id", op.a)?, "to": pick("claim_id", op.b)?}),
                command::RELATION_CORRECT => json!({"relation_id": pick("relation_id", op.a)?,
                    "strength_permille": op.b}),
                _ => json!({"relation_id": pick("relation_id", op.a)?,
                    "decision": if op.b % 2 == 0 { "accept" } else { "reject" }}),
            }))();
            let Some(params) = params else { continue };
            let req = Request::new(cmd, params).with_idempotency_key(&format!("prop-{n:06}"));
            crash.arm(op.crash);
            let mut r = k.handle(&req);
            crash.arm(None);
            if code(&r) == "daemon_unavailable" {
                r = k.handle(&req);
            }
            prop_assert!(matches!(code(&r), "ok" | "invalid_state" | "invalid_request"), "{:?}", r);
            let Some(result) = r.result.clone() else { continue };
            if matches!(cmd, command::CONCEPT_FORGET | command::CLAIM_FORGET) {
                prop_assert_eq!(&result["erased"], true);
                // the rest of the run is about what is still there
                for (id, show) in [("concept_id", command::CONCEPT_SHOW),
                    ("claim_id", command::CLAIM_SHOW), ("relation_id", command::RELATION_SHOW)] {
                    if let Some(rows) = made.get_mut(id) {
                        rows.retain(|v| code(&k.handle(&Request::new(show, json!({id: v})))) == "ok");
                    }
                }
            }
            if op.resend {
                let again = k.handle(&req);
                prop_assert!(again.replayed && again.result == r.result);
            }
            for (create, id) in [(command::CONCEPT_CREATE, "concept_id"),
                (command::CLAIM_CREATE, "claim_id"), (command::RELATION_CREATE, "relation_id"),
                (command::RELATION_CORRECT, "relation_id")] {
                if cmd == create {
                    made.entry(id).or_default().push(result[id].clone());
                }
            }
        }
        let problems = k.check_consistency().problems;
        prop_assert!(problems.is_empty(), "{:?}", problems);
        // reading everything twice, around a rebuild of nothing: each row
        // still has the identity it was created with
        for (id, show, row) in [("concept_id", command::CONCEPT_SHOW, "concept"),
            ("claim_id", command::CLAIM_SHOW, "claim"), ("relation_id", command::RELATION_SHOW, "relation")] {
            for v in made.get(id).into_iter().flatten() {
                let shown = ok(k.handle(&Request::new(show, json!({id: v}))));
                prop_assert_eq!(&shown[row]["id"], v);
                identity.insert(v.to_string(), json!([shown[row]["space_id"], shown[row]["created_by"]]));
            }
        }
        let distinct: std::collections::BTreeSet<String> =
            identity.values().map(Value::to_string).collect();
        prop_assert!(distinct.len() <= 1, "one space and one author: {:?}", distinct);
        prop_assert_eq!(identity.len(), made.values().map(Vec::len).sum::<usize>());
    }
}

// ------------------------------------------------------------- forgetting

/// OB1's rule: what is only about a forgotten concept goes with it; what is
/// about something else too stays, loses the link, and is listed.
#[test]
fn a_forgotten_concept_takes_only_what_is_about_nothing_else() {
    let w = world();
    let (anna, bob, old) = (w.concept("Anna"), w.concept("Bob"), w.concept("Annie"));
    w.done(
        command::CONCEPT_ALIAS,
        json!({"concept_id": anna, "alias": "Anneke"}),
    );
    w.done(command::CONCEPT_MERGE, json!({"from": old, "into": anna}));
    let own = w.claim("Anna is ill.", &[&anna]);
    let merged = w.claim("Annie sings.", &[&old, &anna]);
    let shared = w.claim("Anna knows Bob.", &[&anna, &bob]);
    let bobs = w.claim("Bob is well.", &[&bob]);
    let link = w.relation("related_to", &anna, &bob);
    let against = w.relation("contradicts", &own, &bobs);

    let key = "forget-anna-01";
    let forget = Request::new(command::CONCEPT_FORGET, json!({"concept_id": anna}))
        .with_idempotency_key(key);
    let done = ok(w.k.handle(&forget));
    assert_eq!(done["concept_id"], anna);
    let counts = json!([
        done["concepts"],
        done["claims"],
        done["relations"],
        done["edits_forgotten"]
    ]);
    assert_eq!(counts, json!([2, 2, 2, 0]));
    assert_eq!(done["erased"], true, "{done}");
    assert_eq!(done["claims_left"]["count"], 1, "{done}");
    assert!(
        done["claims_left"]
            .to_string()
            .contains(shared.as_str().unwrap())
    );
    for absent in ["claims_active_again", "edits_left"] {
        assert_eq!(done[absent], Value::Null);
    }

    for (cmd, id, v) in [
        (command::CONCEPT_SHOW, "concept_id", &anna),
        (command::CONCEPT_SHOW, "concept_id", &old),
        (command::CLAIM_SHOW, "claim_id", &own),
        (command::CLAIM_SHOW, "claim_id", &merged),
        (command::RELATION_SHOW, "relation_id", &link),
        (command::RELATION_SHOW, "relation_id", &against),
    ] {
        let r = w.k.handle(&Request::new(cmd, json!({id: v})));
        assert_eq!(code(&r), "not_found", "{v}");
    }
    let left = w.read(command::CLAIM_SHOW, json!({"claim_id": shared}));
    assert_eq!(left["claim"]["subjects"], json!([bob]));
    assert_eq!(left["claim"]["text"], "Anna knows Bob.");
    w.read(command::CLAIM_SHOW, json!({"claim_id": bobs}));
    w.clean();

    // a retry says the same, and what the owner has done since
    let again = w.k.handle(&forget);
    assert!(again.replayed);
    assert_eq!(again.result.as_ref(), Some(&done));
    w.done(command::CLAIM_FORGET, json!({"claim_id": shared}));
    let again = ok(w.k.handle(&forget));
    assert_eq!(again["claims_left"]["count"], 0, "{again}");
    let gone = w.write(command::CONCEPT_FORGET, json!({"concept_id": anna}));
    assert_eq!(code(&gone), "not_found");
    w.clean();
}

/// Not in the database, its log, or anything else in the home.
#[test]
fn no_file_holds_the_forgotten_words() {
    let w = world();
    let home = w._dir.path().join("home");
    let a = w.concept("Zanzibarina");
    w.done(
        command::CONCEPT_ALIAS,
        json!({"concept_id": a, "alias": "Quagmirella"}),
    );
    w.claim("Xylophonist by trade.", &[&a]);
    let c = w.claim("Wintergreenish mood.", &[]);
    let words = [
        "Zanzibarina",
        "Quagmirella",
        "Xylophonist",
        "Wintergreenish",
    ];
    let held = |home: &Path| -> Vec<String> {
        let (mut found, mut dirs) = (vec![], vec![home.to_path_buf()]);
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    dirs.push(path);
                    continue;
                }
                let bytes = std::fs::read(&path).unwrap_or_default();
                for word in words {
                    if bytes.windows(word.len()).any(|b| b == word.as_bytes()) {
                        found.push(format!("{word} in {}", path.display()));
                    }
                }
            }
        }
        found
    };
    assert!(!held(&home).is_empty());
    w.done(command::CONCEPT_FORGET, json!({"concept_id": a}));
    let done = w.done(command::CLAIM_FORGET, json!({"claim_id": c}));
    assert_eq!(done["erased"], true, "{done}");
    assert_eq!(held(&home), Vec::<String>::new());
    w.clean();
}

/// A claim that had been replaced by the forgotten one holds again, or is
/// replaced by what replaced that.
#[test]
fn a_forgotten_claim_leaves_what_it_replaced() {
    let w = world();
    let claims: Vec<Value> = (0..3).map(|i| w.claim(&format!("v{i}"), &[])).collect();
    for i in 0..2 {
        w.done(
            command::CLAIM_SUPERSEDE,
            json!({"old_claim_id": claims[i], "new_claim_id": claims[i + 1]}),
        );
    }
    let show = |c: &Value| w.read(command::CLAIM_SHOW, json!({"claim_id": c}))["claim"].clone();
    let done = w.done(command::CLAIM_FORGET, json!({"claim_id": claims[1]}));
    assert_eq!(done["claims_active_again"], Value::Null, "{done}");
    assert_eq!(show(&claims[0])["superseded_by"], claims[2]);
    w.clean();
    let done = w.done(command::CLAIM_FORGET, json!({"claim_id": claims[2]}));
    assert_eq!(done["claims_active_again"]["count"], 1, "{done}");
    assert_eq!(show(&claims[0])["status"], "active");
    assert_eq!(show(&claims[0])["superseded_by"], Value::Null);
    w.clean();
}

/// Forgetting a merged concept leaves what it was merged into.
#[test]
fn a_forgotten_merged_concept_leaves_the_survivor() {
    let w = world();
    let (a, b) = (w.concept("a"), w.concept("b"));
    let about = w.claim("x", &[&a]);
    w.done(command::CONCEPT_MERGE, json!({"from": a, "into": b}));
    let done = w.done(command::CONCEPT_FORGET, json!({"concept_id": a}));
    assert_eq!((&done["concepts"], &done["claims"]), (&json!(1), &json!(1)));
    w.read(command::CONCEPT_SHOW, json!({"concept_id": b}));
    let r = w.k.handle(&Request::new(
        command::CLAIM_SHOW,
        json!({"claim_id": about}),
    ));
    assert_eq!(code(&r), "not_found");
    w.clean();
}

// ------------------------------------------------- state against history

/// Changes the store behind the kernel's back, then replays.
fn tampered(sql: &str) -> (World, Vec<String>) {
    tampered_after(lifecycle_in, sql)
}

fn tampered_after(life: fn(&World), sql: &str) -> (World, Vec<String>) {
    let w = world();
    life(&w);
    w.clean();
    w.k.store()
        .write(|tx| -> Result<(), StorageError> { Ok(tx.execute_batch(sql)?) })
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
    let problems = w.k.check_consistency().problems;
    (w, problems)
}

/// Two concepts, one an alias richer and one merged; two claims, one
/// superseded; one rejected relation, and one corrected; and a concept no
/// longer in use.
fn lifecycle_in(w: &World) {
    let (a, b) = (w.concept("a"), w.concept("b"));
    w.done(
        command::CONCEPT_ALIAS,
        json!({"concept_id": a, "alias": "z"}),
    );
    w.done(command::CONCEPT_MERGE, json!({"from": b, "into": a}));
    let (x, y) = (w.claim("x", &[&a]), w.claim("y", &[]));
    let r = w.relation("contradicts", &x, &y);
    w.done(
        command::RELATION_REVIEW,
        json!({"relation_id": r, "decision": "reject"}),
    );
    let part = w.relation("part_of", &x, &a);
    w.done(
        command::RELATION_CORRECT,
        json!({"relation_id": part, "strength_permille": 5}),
    );
    w.done(
        command::CLAIM_SUPERSEDE,
        json!({"old_claim_id": x, "new_claim_id": y}),
    );
    let c = w.concept("c");
    w.done(command::CONCEPT_DEPRECATE, json!({"concept_id": c}));
}

/// Each way a stored row can drift from its events is found, and stops
/// writes. The immutability triggers are dropped where they would refuse the
/// damage: a damaged file does not run triggers.
#[test]
fn the_replay_finds_every_kind_of_drift() {
    const UNGUARDED: &str = "PRAGMA defer_foreign_keys = ON;
        DROP TRIGGER space_immutable; DROP TRIGGER concept_identity_immutable;
        DROP TRIGGER claim_content_immutable;
        DROP TRIGGER concept_alias_immutable; DROP TRIGGER claim_subject_immutable;
        DROP TRIGGER rel_edge_immutable; DROP TRIGGER rel_review_kept;
        DROP TRIGGER rel_corrects_immutable; DROP TRIGGER rel_corrected_stays_rejected;";
    let other = "actor_01ARZ3NDEKTSV4RRFFQ69G5FAV";
    for (sql, expected) in [
        // the state changed without an event
        (
            "UPDATE concept SET status = 'accepted', merged_into = NULL, premerge_status = NULL WHERE status = 'merged'",
            "in: merged_into, status, status_before_merge",
        ),
        (
            "UPDATE concept SET premerge_status = 'candidate' WHERE status = 'merged'",
            "in: status_before_merge",
        ),
        (
            "UPDATE concept SET status = 'candidate' WHERE status = 'accepted'",
            "in: status",
        ),
        (
            "UPDATE concept SET status = 'accepted' WHERE status = 'deprecated'",
            "in: status",
        ),
        ("DELETE FROM concept_alias", "in: aliases"),
        // one alias, but not the one the ledger says: replaced without any
        // trigger objecting, then its author and its time
        (
            "CREATE TEMP TABLE kept AS SELECT * FROM concept_alias; DELETE FROM concept_alias; INSERT INTO concept_alias SELECT concept_id, space_id, 'other', language, 'OTHER', 1 FROM kept",
            "in: aliases",
        ),
        (
            "UPDATE concept_alias SET created_by = 'OTHER'",
            "in: aliases",
        ),
        ("UPDATE concept_alias SET created_at_ms = 1", "in: aliases"),
        (
            "INSERT INTO concept_alias SELECT concept_id, space_id, 'more', language, created_by, created_at_ms FROM concept_alias",
            "in: aliases",
        ),
        (
            "UPDATE claim SET status = 'active', superseded_by = NULL",
            "in: superseded_by",
        ),
        ("DELETE FROM claim_subject", "in: made_from"),
        (
            "UPDATE rel SET status = 'accepted' WHERE rel_type = 'contradicts'",
            "in: status",
        ),
        (
            "UPDATE rel SET reviewed_at_ms = 1 WHERE rel_type = 'contradicts'",
            "in: reviewed_at",
        ),
        (
            "UPDATE rel SET reviewed_by = 'OTHER' WHERE rel_type = 'contradicts'",
            "in: reviewed_by",
        ),
        // a corrected relation revived, and a correction of something else
        (
            "UPDATE rel SET status = 'accepted' WHERE rel_type = 'part_of' AND corrects IS NULL",
            "in: status",
        ),
        (
            "UPDATE rel SET corrects = (SELECT rel_id FROM rel WHERE rel_type = 'contradicts') WHERE corrects IS NOT NULL",
            "in: corrects",
        ),
        (
            "UPDATE rel SET from_claim_id = to_claim_id, to_claim_id = from_claim_id WHERE rel_type = 'contradicts'",
            "in: made_from",
        ),
        (
            "UPDATE concept SET created_by = 'OTHER' WHERE status = 'merged'",
            "in: created_by",
        ),
        (
            "UPDATE claim SET recorded_at_ms = 1 WHERE status = 'active'",
            "in: created_at",
        ),
        (
            "UPDATE space SET owner_actor_id = 'OTHER'",
            "in: created_by",
        ),
        // a row the ledger never created, and one it did that is gone
        (
            "INSERT INTO claim SELECT 'claim_01ARZ3NDEKTSV4RRFFQ69G5FAV', space_id, text, claim_type, asserted_by, created_by, origin_node, status, superseded_by, confidence_permille, confidence_by, valid_from_ms, valid_to_ms, observed_at_ms, recorded_at_ms, privacy_class, deletion_unit_id FROM claim WHERE status = 'active'",
            "exists but the ledger never created it",
        ),
        (
            "DELETE FROM rel WHERE rel_type = 'contradicts'",
            "which does not exist",
        ),
        // a row that no longer decodes
        (
            "UPDATE rel SET created_by = 'nobody' WHERE rel_type = 'contradicts'",
            "consistency check could not run",
        ),
    ] {
        let sql = format!("{UNGUARDED}{}", sql.replace("OTHER", other));
        let (w, problems) = tampered(&sql);
        assert_eq!(problems.len(), 1, "{sql}: {problems:?}");
        assert!(problems[0].contains(expected), "{sql}: {problems:?}");
        let refused = w.write(command::CONCEPT_CREATE, json!({"label": "later"}));
        assert_eq!(code(&refused), "quarantined", "{sql}");
    }
}

/// A correction belongs to the person who made it, not to the author of the
/// relation it corrects: with another author on record for the first, in the
/// ledger and in the row, history still adds up.
#[test]
fn the_replay_gives_a_correction_its_own_author() {
    let other = "actor_01ARZ3NDEKTSV4RRFFQ69G5FAV";
    let (_, problems) = tampered(&format!(
        "DROP TRIGGER events_no_update; DROP TRIGGER rel_edge_immutable;
         UPDATE events SET actor_id = '{other}' WHERE event_type = 'relation.created';
         UPDATE rel SET created_by = '{other}' WHERE corrects IS NULL;"
    ));
    assert!(problems.is_empty(), "{problems:?}");
}

/// The other direction: events the ledger holds that state does not follow.
#[test]
fn the_replay_finds_events_that_cannot_have_happened() {
    let event = |kind: &str, subjects: &str, metadata: &str| {
        format!(
            "INSERT INTO events (event_id, schema_version, recorded_at_ms, event_type, status,
                 actor_id, subject_ids, input_refs, result_refs, metadata)
             SELECT 'evt_01ARZ3NDEKTSV4RRFFQ69G5FAV', 1, 1, '{kind}', 'succeeded', actor_id,
                 {subjects}, '[]', '[]', '{metadata}' FROM events WHERE seq = 1"
        )
    };
    let the = |table: &str, id: &str, status: &str| {
        format!("(SELECT json_array({id}) FROM {table} WHERE status = '{status}')")
    };
    let accepted = the("concept", "concept_id", "accepted");
    let merged = the("concept", "concept_id", "merged");
    let retired = the("concept", "concept_id", "deprecated");
    let old = the("claim", "claim_id", "superseded");
    let live = the("claim", "claim_id", "active");
    let link = "(SELECT json_array(rel_id) FROM rel WHERE rel_type = 'contradicts')".to_owned();
    let corrected = "(SELECT json_array(corrects) FROM rel WHERE corrects IS NOT NULL)".to_owned();
    let pair = |second: &str, of: &str| {
        format!("(SELECT json_array({of}, {second}) FROM rel WHERE corrects IS NOT NULL)")
    };
    let new = "'rel_01ARZ3NDEKTSV4RRFFQ69G5FAV'";
    let twice = pair(new, "corrects");
    let by_itself = pair("rel_id", "rel_id");
    let by_a_concept = pair("'concept_01ARZ3NDEKTSV4RRFFQ69G5FAV'", "rel_id");
    let ghost = "'[\"concept_01ARZ3NDEKTSV4RRFFQ69G5FAV\"]'".to_owned();
    for (kind, subjects, metadata) in [
        ("concept.accepted", &accepted, "{}"),
        ("concept.accepted", &ghost, "{}"),
        ("concept.accepted", &merged, "{}"),
        ("concept.deprecated", &merged, "{}"),
        ("concept.deprecated", &retired, "{}"),
        ("concept.alias_added", &merged, "{}"),
        ("concept.merged", &merged, "{}"),
        // names no concept to merge into
        ("concept.merged", &accepted, "{}"),
        ("concept.unmerged", &accepted, "{}"),
        ("claim.superseded", &old, "{}"),
        ("claim.superseded", &live, "{}"),
        ("relation.reviewed", &link, r#"{"status":"rejected"}"#),
        ("relation.reviewed", &link, "{}"),
        ("relation.reviewed", &live, r#"{"status":"accepted"}"#),
        // a corrected relation stays rejected and is corrected once; a
        // correction names two relations, the second a new one
        ("relation.reviewed", &corrected, r#"{"status":"accepted"}"#),
        ("relation.corrected", &twice, "{}"),
        ("relation.corrected", &link, "{}"),
        ("relation.corrected", &by_itself, "{}"),
        ("relation.corrected", &by_a_concept, "{}"),
        ("relation.corrected", &live, "{}"),
        // no such event
        ("concept.vanished", &accepted, "{}"),
        ("claim.created", &"'[]'".to_owned(), "{}"),
        // an ID of another kind, no space
        ("claim.created", &ghost, "{}"),
    ] {
        let (_, problems) = tampered(&event(kind, subjects, metadata));
        assert_eq!(problems.len(), 1, "{kind} {subjects}: {problems:?}");
        assert!(
            problems[0].contains("does not follow from the events before it"),
            "{kind}: {problems:?}"
        );
    }
    // created twice, and created as another kind of thing
    let space = r#"{"space_id":"space_01ARZ3NDEKTSV4RRFFQ69G5FAV","status":"accepted"}"#;
    for (kind, subjects) in [("concept.created", &accepted), ("claim.created", &ghost)] {
        let (_, problems) = tampered(&event(kind, subjects, space));
        assert!(
            problems.iter().any(|p| p.contains("does not follow")),
            "{kind}: {problems:?}"
        );
    }
}

/// A concept with a merged one, a claim only about it, one about another
/// concept too, a relation to that other one; and a claim replaced by the
/// one that is only about it. Then the concept is forgotten.
fn forgetting_in(w: &World) {
    let (a, b, c) = (w.concept("a"), w.concept("b"), w.concept("c"));
    w.done(command::CONCEPT_MERGE, json!({"from": b, "into": a}));
    let (own, _) = (w.claim("own", &[&a]), w.claim("both", &[&a, &c]));
    let older = w.claim("older", &[&c]);
    w.done(
        command::CLAIM_SUPERSEDE,
        json!({"old_claim_id": older, "new_claim_id": own}),
    );
    w.relation("related_to", &a, &c);
    w.concept("d");
    w.claim("alone", &[&c]);
    let e = w.concept("e");
    w.done(command::CONCEPT_MERGE, json!({"from": e, "into": c}));
    w.done(command::CONCEPT_FORGET, json!({"concept_id": a}));
}

/// The replay takes nothing a forget's event says for granted.
#[test]
fn the_replay_finds_a_forget_that_does_not_add_up() {
    let event = |set: &str| {
        format!(
            "DROP TRIGGER events_no_update;
             UPDATE events SET {set} WHERE event_type = 'concept.forgotten'"
        )
    };
    let (_, problems) = tampered_after(forgetting_in, &event("status = status"));
    assert!(problems.is_empty(), "{problems:?}");
    let ghost = "concept_01ARZ3NDEKTSV4RRFFQ69G5FAV";
    // the claim that went, made before the one it is not about
    const OWN: &str = "(SELECT json_extract(e.subject_ids, '$[0]') FROM events e
        WHERE e.event_type = 'claim.created' ORDER BY e.seq LIMIT 1)";
    // one more that the rule does not take, with a unit of its own
    let more = |row: &str| {
        format!(
            "subject_ids = json_insert(subject_ids, '$[#]', {row}),
             result_refs = json_insert(result_refs, '$[#]', 'dunit_01ARZ3NDEKTSV4RRFFQ69G5FAV')"
        )
    };
    for (set, expected) in [
        // a row that never was, or one less than went
        (
            format!("subject_ids = json_insert(subject_ids, '$[#]', '{ghost}')"),
            "does not follow",
        ),
        (
            "subject_ids = json_remove(subject_ids, '$[1]'),
             result_refs = json_remove(result_refs, '$[1]')"
                .to_owned(),
            "which does not exist",
        ),
        (
            more("(SELECT concept_id FROM concept WHERE label = 'd')"),
            "does not follow",
        ),
        (
            more("(SELECT concept_id FROM concept WHERE label = 'e')"),
            "does not follow",
        ),
        (
            more("(SELECT claim_id FROM claim WHERE text = 'both')"),
            "does not follow",
        ),
        (
            more("(SELECT claim_id FROM claim WHERE text = 'alone')"),
            "does not follow",
        ),
        // a concept that is still merged into one that stays
        (
            "input_refs = json_insert(input_refs, '$[#]',
                 (SELECT concept_id FROM concept WHERE label = 'e'))"
                .to_owned(),
            "does not follow",
        ),
        // a claim about nothing else that was kept, and lost its link
        (
            format!(
                "subject_ids = (SELECT json_group_array(value) FROM json_each(subject_ids)
                     WHERE value <> {OWN}),
                 result_refs = (SELECT json_group_array(r.value) FROM json_each(result_refs) r
                     JOIN json_each(subject_ids) s ON s.key = r.key WHERE s.value <> {OWN}),
                 input_refs = json_insert('[]', '$[#]', {OWN}, '$[#]',
                     json_extract(input_refs, '$[0]')),
                 metadata = json_set(metadata, '$.unlinked', 2)"
            ),
            "does not follow",
        ),
        // the one asked for is not a concept
        (
            "subject_ids = json_array(json_extract(subject_ids, '$[#-1]'))".to_owned(),
            "does not follow",
        ),
        // as if nothing that stayed was changed
        ("input_refs = '[]'".to_owned(), "in: "),
        // as if it was changed in another way
        (
            r#"metadata = json_set(metadata, '$.unlinked', 0)"#.to_owned(),
            "does not follow",
        ),
        (
            r#"metadata = json_set(metadata, '$.unlinked', 2)"#.to_owned(),
            "does not follow",
        ),
        (
            "input_refs = json_insert(input_refs, '$[#]', json_extract(input_refs, '$[#-1]'))"
                .to_owned(),
            "does not follow",
        ),
        // fewer units than rows, or one twice
        (
            "result_refs = json_remove(result_refs, '$[0]')".to_owned(),
            "does not follow",
        ),
        (
            "result_refs = json_set(result_refs, '$[0]', json_extract(result_refs, '$[1]'))"
                .to_owned(),
            "does not follow",
        ),
        (
            "metadata = json_remove(metadata, '$.space_id')".to_owned(),
            "does not follow",
        ),
        (
            "event_type = 'claim.forgotten'".to_owned(),
            "does not follow",
        ),
    ] {
        let (_, problems) = tampered_after(forgetting_in, &event(&set));
        assert!(!problems.is_empty(), "{set}");
        assert!(
            problems.iter().any(|p| p.contains(expected)),
            "{set}: {problems:?}"
        );
    }
}

/// A home from before this change has no knowledge tables. It opens, gains
/// them, keeps its tasks and stays healthy.
#[test]
fn an_older_home_gains_the_tables_and_stays_healthy() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("home");
    let k = open_with(&home, Box::new(NoCrash));
    ok(k.handle(&Request::new(command::SYSTEM_INIT, json!({}))));
    let task =
        Request::new(command::TASK_CREATE, json!({"title": "t"})).with_idempotency_key("old-key-1");
    ok(k.handle(&task));
    k.store()
        .write(|tx| -> Result<(), StorageError> {
            Ok(tx.execute_batch(
                "DROP TABLE grant_object; DROP TABLE grant;
                 DROP TABLE rel; DROP TABLE claim_subject; DROP TABLE claim;
                 DROP TABLE concept_alias; DROP TABLE concept; DROP TABLE space;
                 DELETE FROM schema_migrations WHERE component = 'knowledge';",
            )?)
        })
        .unwrap();
    drop(k);
    let k = open_with(&home, Box::new(NoCrash));
    let state = ok(k.handle(&Request::new(command::STATE_SHOW, json!({}))));
    assert_eq!(state["schema"]["knowledge"], 5, "{state}");
    assert_eq!(state["tasks"][0]["title"], "t");
    lifecycle(&mut |req| ok(k.handle(&req)));
    let health = ok(k.handle(&Request::new(command::SYSTEM_HEALTH, json!({}))));
    assert_eq!(health["state"], "healthy", "{health}");
}
