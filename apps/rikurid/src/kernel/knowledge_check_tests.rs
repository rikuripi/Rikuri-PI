//! A defect in a knowledge command is refused before it commits (S01.14;
//! ADR 0005's candidate check). Each test plants one through `plant`: the
//! plan carries out something other than the request, or changes a row, the
//! event or the answer. The command must be refused for that reason, keep
//! nothing, leave the daemon serving, and succeed once the defect is gone.

use rikuri_api::{ErrorCode, Request, Response, command};
use rikuri_domain::{ConceptId, PrivacyClass, SystemClock, SystemIdSource, Timestamp};
use rikuri_knowledge::{ClaimType, ConceptStatus, Forget, Node, RelationType, ReviewDecision};
use rikuri_storage::{StorageError, Tx};
use serde_json::{Value, json};

use super::knowledge::{Change, Write};
use super::plant;
use super::{Idempotency, Kernel, KernelConfig, Planned};
use crate::crash::NoCrash;

fn ok(r: Response) -> Value {
    assert!(r.error.is_none(), "refused: {r:?}");
    r.result.unwrap_or(Value::Null)
}

struct World {
    _dir: tempfile::TempDir,
    k: Kernel,
    /// Candidate, accepted, and merged into the accepted one.
    candidate: ConceptId,
    accepted: ConceptId,
    merged: ConceptId,
    claims: [Value; 3],
    relation: Value,
}

fn id<T: serde::de::DeserializeOwned>(v: &Value) -> T {
    serde_json::from_value(v.clone()).expect("an ID")
}

fn world() -> World {
    let dir = tempfile::tempdir().expect("tempdir");
    let k = Kernel::open(
        &dir.path().join("home"),
        KernelConfig {
            ids: Box::new(SystemIdSource::new()),
            clock: Box::new(SystemClock),
            crash: Box::new(NoCrash),
            idempotency: Idempotency::Enforced,
        },
    )
    .expect("kernel opens");
    ok(k.handle(&Request::new(command::SYSTEM_INIT, json!({}))));
    let mut n = 0;
    let mut go = |cmd: &str, params: Value| {
        n += 1;
        ok(k.handle(&Request::new(cmd, params).with_idempotency_key(&format!("seed-key-{n:04}"))))
    };
    go(command::SPACE_CREATE, json!({"name": "Personal"}));
    let mut concept = |label: &str, candidate: bool, class: &str| {
        go(
            command::CONCEPT_CREATE,
            json!({"label": label, "candidate": candidate, "privacy_class": class}),
        )["concept_id"]
            .clone()
    };
    let candidate = concept("candidate", true, "normal");
    let accepted = concept("accepted", false, "private");
    let merged = concept("merged", true, "normal");
    go(
        command::CONCEPT_ALIAS,
        json!({"concept_id": accepted, "alias": "first"}),
    );
    go(
        command::CONCEPT_MERGE,
        json!({"from": merged, "into": accepted}),
    );
    let claims = ["x", "y", "z"].map(|t| {
        go(
            command::CLAIM_CREATE,
            json!({"text": t, "claim_type": "fact"}),
        )["claim_id"]
            .clone()
    });
    let relation = go(
        command::RELATION_CREATE,
        json!({"relation_type": "supports", "from": claims[0], "to": claims[1]}),
    )["relation_id"]
        .clone();
    World {
        candidate: id(&candidate),
        accepted: id(&accepted),
        merged: id(&merged),
        claims,
        relation,
        k,
        _dir: dir,
    }
}

/// Every row of every table a command writes.
fn snapshot(k: &Kernel) -> Vec<String> {
    k.store()
        .read(|tx| -> Result<Vec<String>, StorageError> {
            let mut all = vec![];
            for table in [
                "objects",
                "events",
                "idempotency",
                "space",
                "concept",
                "concept_alias",
                "claim",
                "claim_subject",
                "rel",
                "content_unit",
            ] {
                let mut st = tx.prepare(&format!("SELECT * FROM {table} ORDER BY rowid"))?;
                let width = st.column_count();
                let mut rows = st.query([])?;
                while let Some(r) = rows.next()? {
                    let cells: Result<Vec<_>, _> = (0..width)
                        .map(|i| r.get_ref(i).map(|v| format!("{v:?}")))
                        .collect();
                    all.push(format!("{table}: {}", cells?.join("|")));
                }
            }
            Ok(all)
        })
        .expect("snapshot reads")
}

/// Sends `req` with the planted defect; it must be refused for `reason`.
fn refused(k: &Kernel, req: &Request, what: &str, reason: &str) {
    let before = snapshot(k);
    let r = k.handle(req);
    plant::clear();
    let e = r.error.unwrap_or_else(|| panic!("{what}: not refused"));
    assert_eq!(e.code, ErrorCode::Internal, "{what}: {e:?}");
    assert!(
        e.message.contains("candidate refused before promotion") && e.message.contains(reason),
        "{what}: expected {reason:?} in {e:?}"
    );
    assert!(snapshot(k) == before, "{what}: something was promoted");
    assert!(k.quarantined().is_none(), "{what}: quarantined");
}

fn honest(k: &Kernel, req: &Request) {
    ok(k.handle(req));
    let problems = k.check_consistency().problems;
    assert!(problems.is_empty(), "{}: {problems:?}", req.command);
}

fn keyed(cmd: &str, params: Value) -> Request {
    Request::new(cmd, params).with_idempotency_key(&format!("key-of-{cmd}"))
}

fn create_claim(w: &World) -> Request {
    keyed(
        command::CLAIM_CREATE,
        json!({"text": "t", "claim_type": "fact", "subjects": [w.accepted],
               "confidence_permille": 5, "valid_from": 1, "valid_to": 9, "observed_at": 4}),
    )
}

fn create_relation(w: &World) -> Request {
    keyed(
        command::RELATION_CREATE,
        json!({"relation_type": "uses", "from": w.accepted, "to": w.candidate,
               "strength_permille": 5, "valid_from": 1, "valid_to": 9}),
    )
}

/// The plan is given a different write from the one requested, one field
/// at a time.
#[test]
fn a_plan_that_does_something_else_is_refused() {
    let w = world();
    let t = Some(Timestamp(2));
    let concept = |label: &str, language: &str, status, privacy| Write::CreateConcept {
        label: label.into(),
        language: language.into(),
        status,
        privacy,
    };
    let claim = |edit: &dyn Fn(&mut Write)| {
        let mut c = Write::CreateClaim {
            text: "t".into(),
            claim_type: ClaimType::Fact,
            subjects: vec![w.accepted],
            confidence: Some(5),
            valid_from: Some(Timestamp(1)),
            valid_to: Some(Timestamp(9)),
            observed_at: Some(Timestamp(4)),
            privacy: None,
        };
        edit(&mut c);
        c
    };
    let link = |edit: &dyn Fn(&mut Write)| {
        let mut r = Write::CreateRelation {
            kind: RelationType::Uses,
            from: Node::Concept(w.accepted),
            to: Node::Concept(w.candidate),
            strength: Some(5),
            valid_from: Some(Timestamp(1)),
            valid_to: Some(Timestamp(9)),
            privacy: None,
        };
        edit(&mut r);
        r
    };
    macro_rules! set {
        ($make:ident, $variant:ident, $field:ident, $value:expr) => {
            $make(&|w: &mut Write| {
                if let Write::$variant { $field, .. } = w {
                    *$field = $value;
                }
            })
        };
    }
    let accepted = ConceptStatus::Accepted;
    let (x, y, z) = (&w.claims[0], &w.claims[1], &w.claims[2]);
    let cases: Vec<(Request, Vec<(Write, &str)>)> = vec![
        (
            keyed(command::CONCEPT_CREATE, json!({"label": "l"})),
            vec![
                (concept("other", "und", accepted, None), "in: label"),
                (concept("l", "en", accepted, None), "in: language"),
                (
                    concept("l", "und", ConceptStatus::Candidate, None),
                    "in: status",
                ),
                (
                    concept("l", "und", accepted, Some(PrivacyClass::Secret)),
                    "in: privacy_class",
                ),
                // another command altogether
                (
                    Write::AcceptConcept {
                        concept: w.candidate,
                    },
                    "differs from its spec",
                ),
            ],
        ),
        (
            keyed(
                command::CONCEPT_ALIAS,
                json!({"concept_id": w.accepted, "alias": "a"}),
            ),
            vec![
                (
                    Write::AddAlias {
                        concept: w.accepted,
                        alias: "b".into(),
                        language: "und".into(),
                    },
                    "are not the earlier ones and this one",
                ),
                (
                    Write::AddAlias {
                        concept: w.accepted,
                        alias: "a".into(),
                        language: "en".into(),
                    },
                    "are not the earlier ones and this one",
                ),
                (
                    Write::AddAlias {
                        concept: w.candidate,
                        alias: "a".into(),
                        language: "und".into(),
                    },
                    "are not the earlier ones and this one",
                ),
            ],
        ),
        (
            keyed(
                command::CONCEPT_MERGE,
                json!({"from": w.candidate, "into": w.accepted}),
            ),
            vec![(
                Write::Merge {
                    from: w.accepted,
                    into: w.candidate,
                },
                "in: merged_into, status, status_before_merge",
            )],
        ),
        (
            keyed(
                command::CONCEPT_DEPRECATE,
                json!({"concept_id": w.candidate}),
            ),
            vec![
                (
                    Write::AcceptConcept {
                        concept: w.candidate,
                    },
                    "in: status",
                ),
                (
                    Write::DeprecateConcept {
                        concept: w.accepted,
                    },
                    "in: status",
                ),
            ],
        ),
        (
            keyed(command::CONCEPT_UNMERGE, json!({"concept_id": w.merged})),
            vec![(
                Write::AcceptConcept {
                    concept: w.candidate,
                },
                "in: merged_into",
            )],
        ),
        (
            create_claim(&w),
            vec![
                (set!(claim, CreateClaim, text, "u".into()), "in: text"),
                (
                    set!(claim, CreateClaim, claim_type, ClaimType::Question),
                    "in: claim_type",
                ),
                (
                    set!(claim, CreateClaim, subjects, vec![w.candidate]),
                    "in: privacy_class, subjects",
                ),
                (
                    set!(claim, CreateClaim, confidence, Some(6)),
                    "in: confidence_permille",
                ),
                (
                    set!(claim, CreateClaim, confidence, None),
                    "in: confidence_by, confidence_permille",
                ),
                (set!(claim, CreateClaim, valid_from, t), "in: valid_from"),
                (set!(claim, CreateClaim, valid_to, t), "in: valid_to"),
                (set!(claim, CreateClaim, observed_at, t), "in: observed_at"),
                (
                    set!(claim, CreateClaim, privacy, Some(PrivacyClass::Secret)),
                    "in: privacy_class",
                ),
            ],
        ),
        (
            keyed(
                command::CLAIM_SUPERSEDE,
                json!({"old_claim_id": x, "new_claim_id": y}),
            ),
            vec![
                (
                    Write::Supersede {
                        old: id(y),
                        new: id(x),
                    },
                    "in: status, superseded_by",
                ),
                (
                    Write::Supersede {
                        old: id(x),
                        new: id(z),
                    },
                    "in: superseded_by",
                ),
            ],
        ),
        (
            create_relation(&w),
            vec![
                (
                    set!(link, CreateRelation, kind, RelationType::PartOf),
                    "in: relation_type",
                ),
                (
                    link(&|r| {
                        if let Write::CreateRelation { from, to, .. } = r {
                            std::mem::swap(from, to);
                        }
                    }),
                    "in: from, to",
                ),
                (
                    set!(link, CreateRelation, strength, None),
                    "in: strength_permille",
                ),
                (set!(link, CreateRelation, valid_from, t), "in: valid_from"),
                (set!(link, CreateRelation, valid_to, t), "in: valid_to"),
                (
                    set!(link, CreateRelation, privacy, Some(PrivacyClass::Secret)),
                    "in: privacy_class",
                ),
            ],
        ),
        (
            keyed(
                command::RELATION_REVIEW,
                json!({"relation_id": w.relation, "decision": "reject"}),
            ),
            vec![(
                Write::AcceptConcept {
                    concept: w.candidate,
                },
                "in: reviewed_at",
            )],
        ),
    ];
    for (req, wrong) in &cases {
        for (write, reason) in wrong {
            let what = format!("{} did {write:?}", req.command);
            plant::swap(write.clone());
            refused(&w.k, req, &what, reason);
        }
    }
    // last first: a merge would refuse the relation and claim cases
    for (req, _) in cases.iter().rev() {
        honest(&w.k, req);
    }
    // the merge took the candidate, so accepting one needs a fresh home
    let w = world();
    let accept = keyed(command::CONCEPT_ACCEPT, json!({"concept_id": w.candidate}));
    plant::swap(Write::Review {
        relation: id(&w.relation),
        decision: ReviewDecision::Reject,
    });
    refused(&w.k, &accept, "accept did a review", "in: status");
    honest(&w.k, &accept);
}

fn correct(w: &World) -> Request {
    keyed(
        command::RELATION_CORRECT,
        json!({"relation_id": w.relation, "strength_permille": 5, "valid_from": 1, "valid_to": 9}),
    )
}

/// Both rows of a correction, the event's two IDs and the answer.
#[test]
fn a_correction_that_differs_from_its_spec_is_refused() {
    let w = world();
    let req = correct(&w);
    let t = Timestamp;
    let did = |strength, valid_from, valid_to| Write::Correct {
        relation: id(&w.relation),
        strength,
        valid_from,
        valid_to,
    };
    let (five, one, nine) = (Change::Set(5), Change::Set(t(1)), Change::Set(t(9)));
    for (write, reason) in [
        (did(Change::Set(6), one, nine), "in: strength_permille"),
        (did(Change::Keep, one, nine), "in: strength_permille"),
        (did(five, Change::Clear, nine), "in: valid_from"),
        (did(five, one, Change::Set(t(8))), "in: valid_to"),
        // the right relation was only rejected, or not touched at all
        (
            Write::Review {
                relation: id(&w.relation),
                decision: ReviewDecision::Reject,
            },
            "rows it could have written",
        ),
        (
            Write::AcceptConcept {
                concept: w.candidate,
            },
            "rows it could have written",
        ),
    ] {
        let what = format!("{write:?}");
        plant::swap(write);
        refused(&w.k, &req, &what, reason);
    }
    let other = "'actor_01ARZ3NDEKTSV4RRFFQ69G5FAV'";
    let new = |set: &str| format!("UPDATE rel SET {set} WHERE corrects IS NOT NULL");
    let old = |set: &str| format!("UPDATE rel SET {set} WHERE corrects IS NULL");
    for (statement, reason) in [
        (old(&format!("reviewed_by = {other}")), "in: reviewed_by"),
        (old("reviewed_at_ms = 7"), "in: reviewed_at"),
        (old("strength_permille = 5"), "in: strength_permille"),
        (new("status = 'rejected'"), "in: status"),
        (new(&format!("asserted_by = {other}")), "in: asserted_by"),
        (new(&format!("created_by = {other}")), "in: created_by"),
        (new("created_at_ms = 7"), "in: created_at"),
        (new("privacy_class = 'secret'"), "in: privacy_class"),
        (new("rel_type = 'qualifies'"), "in: relation_type"),
        (
            new("from_claim_id = to_claim_id, to_claim_id = from_claim_id"),
            "in: from, to",
        ),
        (
            new("deletion_unit_id = NULL"),
            "has no deletion unit of its own",
        ),
        (
            new("deletion_unit_id = (SELECT deletion_unit_id FROM rel WHERE corrects IS NULL)"),
            "has no deletion unit of its own",
        ),
        (
            "UPDATE claim SET text = 'z' WHERE text = 'x'".into(),
            "but 5 rows changed",
        ),
    ] {
        let s = statement.clone();
        plant::alter(move |tx, _| sql(tx, &s));
        refused(&w.k, &req, &statement, reason);
    }
    type Defect = (fn(&mut Planned), &'static str);
    let defects: [Defect; 4] = [
        (
            |p| {
                p.events[0].subject_ids.pop();
            },
            "rows it could have written",
        ),
        (|p| p.events[0].result_refs.clear(), "in: result_refs"),
        (
            |p| {
                p.events[0].metadata.insert("strength".into(), json!(5));
            },
            "in: metadata",
        ),
        (
            |p| p.result["corrects"] = p.result["relation_id"].clone(),
            "the answer differs from what the command wrote in: corrects",
        ),
    ];
    for (defect, reason) in defects {
        plant::alter(move |_, p| defect(p));
        refused(&w.k, &req, reason, reason);
    }
    honest(&w.k, &req);
}

/// What a forget takes, what it changes and leaves, its tombstones, its event
/// and its answer.
#[test]
fn a_forget_that_differs_from_its_spec_is_refused() {
    let w = world();
    let go = |cmd: &str, params: Value, key: &str| {
        ok(w.k.handle(&Request::new(cmd, params).with_idempotency_key(&format!("before-{key}"))))
    };
    let claim = |text: &str, about: &[ConceptId]| {
        let params = json!({"text": text, "claim_type": "fact", "subjects": about});
        go(command::CLAIM_CREATE, params, &text.replace(' ', "-"))["claim_id"].clone()
    };
    let own = claim("own claim", &[w.accepted]);
    claim("both claim", &[w.accepted, w.candidate]);
    let next = claim("next claim", &[]);
    let old = json!({"old_claim_id": w.claims[0], "new_claim_id": own});
    go(command::CLAIM_SUPERSEDE, old, "supersede");
    let link = json!({"relation_type": "uses", "from": w.accepted, "to": w.candidate});
    let link = go(command::RELATION_CREATE, link, "link")["relation_id"].clone();

    let req = keyed(command::CONCEPT_FORGET, json!({"concept_id": w.accepted}));
    let claim_req = keyed(command::CLAIM_FORGET, json!({"claim_id": own}));
    for (req, did, reason) in [
        (
            &req,
            Write::Forget(Forget::Concept(w.candidate)),
            "a forget is wrong about",
        ),
        (
            &req,
            Write::Forget(Forget::Claim(id(&own))),
            "a forget is wrong about",
        ),
        (
            &claim_req,
            Write::Forget(Forget::Claim(id(&next))),
            "a forget is wrong about",
        ),
        (
            &claim_req,
            Write::Forget(Forget::Concept(w.accepted)),
            "in: event_type",
        ),
    ] {
        plant::swap(did.clone());
        refused(&w.k, req, &format!("{} did {did:?}", req.command), reason);
    }
    // each row that is still there is named
    plant::swap(Write::Forget(Forget::Claim(id(&next))));
    let r = w.k.handle(&req);
    plant::clear();
    let said = r.error.expect("refused").message;
    for id in [json!(w.accepted), json!(w.merged), own.clone(), link] {
        assert!(said.contains(id.as_str().expect("an ID")), "{id}: {said}");
    }
    let gone = "(SELECT deletion_unit_id FROM content_unit LIMIT 1)";
    for (statement, reason) in [
        // the claim about both keeps its other subject, and everything else
        ("DELETE FROM claim_subject".to_owned(), "in: subjects"),
        (
            "UPDATE claim SET text = 'z' WHERE text = 'both claim'".into(),
            "in: text",
        ),
        // the claim that was replaced holds again
        (
            format!(
                "UPDATE claim SET status = 'superseded', superseded_by = {next} WHERE text = 'x'"
            )
            .replace('"', "'"),
            "in: status, superseded_by",
        ),
        (
            "UPDATE claim SET confidence_permille = 3, confidence_by = created_by WHERE text = 'x'"
                .into(),
            "in: confidence_by, confidence_permille",
        ),
        // a tombstone each
        (
            format!("UPDATE content_unit SET forgotten_at_ms = 7 WHERE deletion_unit_id = {gone}"),
            "in: forgotten_at",
        ),
        (
            format!("UPDATE content_unit SET purged_at_ms = 7 WHERE deletion_unit_id = {gone}"),
            "in: purged_at",
        ),
        // and nothing else
        (
            "UPDATE claim SET text = 'z' WHERE text = 'y'".into(),
            "rows changed",
        ),
    ] {
        let s = statement.clone();
        plant::alter(move |tx, _| {
            tx.execute_batch("DROP TRIGGER content_unit_forward_only;")
                .expect("trigger dropped");
            sql(tx, &s);
        });
        refused(&w.k, &req, &statement, reason);
    }
    type Defect = (fn(&mut Planned), &'static str);
    let defects: [Defect; 6] = [
        (
            |p| {
                p.events[0].subject_ids.pop();
            },
            "in: subject_ids",
        ),
        (
            |p| {
                p.events[0].input_refs.pop();
            },
            "in: input_refs",
        ),
        (
            |p| {
                p.events[0].result_refs.pop();
            },
            "in: result_refs",
        ),
        (
            |p| {
                p.events[0].metadata.insert("unlinked".into(), json!(0));
            },
            "in: metadata",
        ),
        (
            |p| p.result["claims"] = json!(0),
            "the answer differs from what the command wrote in: claims",
        ),
        (
            |p| p.result["edits_forgotten"] = json!(1),
            "the answer differs from what the command wrote in: edits_forgotten",
        ),
    ];
    for (defect, reason) in defects {
        plant::alter(move |_, p| defect(p));
        refused(&w.k, &req, reason, reason);
    }
    honest(&w.k, &claim_req);
    honest(&w.k, &req);
}

/// Changes a row the way a defect in the plan would, past the triggers.
fn sql(tx: &Tx<'_>, statement: &str) {
    tx.execute_batch(
        "DROP TRIGGER concept_identity_immutable; DROP TRIGGER claim_content_immutable;
         DROP TRIGGER rel_edge_immutable; DROP TRIGGER rel_review_kept;
         DROP TRIGGER concept_alias_immutable; DROP TRIGGER space_immutable;",
    )
    .expect("triggers dropped");
    assert!(
        tx.execute(statement, []).expect(statement) > 0,
        "changed nothing: {statement}"
    );
}

/// Columns the request does not decide, on the row each command wrote.
#[test]
fn a_row_that_differs_from_its_spec_is_refused() {
    let other = "'actor_01ARZ3NDEKTSV4RRFFQ69G5FAV'";
    let w = world();
    let newest = |table: &str, set: &str| {
        format!("UPDATE {table} SET {set} WHERE rowid = (SELECT max(rowid) FROM {table})")
    };
    let concept = keyed(command::CONCEPT_CREATE, json!({"label": "l"}));
    let alias = keyed(
        command::CONCEPT_ALIAS,
        json!({"concept_id": w.accepted, "alias": "a"}),
    );
    let accept = keyed(command::CONCEPT_ACCEPT, json!({"concept_id": w.candidate}));
    let review = keyed(
        command::RELATION_REVIEW,
        json!({"relation_id": w.relation, "decision": "reject"}),
    );
    let mut cases: Vec<(&Request, String, &str)> = vec![];
    let (claim, relation) = (create_claim(&w), create_relation(&w));
    for (req, table, time) in [
        (&concept, "concept", "created_at_ms"),
        (&claim, "claim", "recorded_at_ms"),
        (&relation, "rel", "created_at_ms"),
    ] {
        cases.push((req, newest(table, &format!("{time} = 7")), "_at"));
        cases.push((
            req,
            newest(table, &format!("created_by = {other}")),
            "in: created_by",
        ));
        // no deletion unit, and one that another row already has
        cases.push((
            req,
            newest(table, "deletion_unit_id = NULL"),
            "has no deletion unit of its own",
        ));
        if table != "concept" {
            cases.push((
                req,
                newest(
                    table,
                    "deletion_unit_id = (SELECT deletion_unit_id FROM concept WHERE label = 'accepted')",
                ),
                "has no deletion unit of its own",
            ));
        }
    }
    cases.extend([
        (
            &claim,
            newest("claim", &format!("asserted_by = {other}")),
            "in: asserted_by",
        ),
        (
            &claim,
            newest("claim", &format!("confidence_by = {other}")),
            "in: confidence_by",
        ),
        (
            &claim,
            newest("claim", "origin_node = 'n'"),
            "in: origin_node",
        ),
        (
            &relation,
            newest("rel", &format!("asserted_by = {other}")),
            "in: asserted_by",
        ),
        (
            &relation,
            newest(
                "rel",
                "origin = 'derived', derived_by = 'm', status = 'proposed'",
            ),
            "in: derived_by, origin, status",
        ),
        (
            &alias,
            newest("concept_alias", &format!("created_by = {other}")),
            "are not the earlier ones and this one",
        ),
        (
            &alias,
            newest("concept_alias", "created_at_ms = 7"),
            "are not the earlier ones and this one",
        ),
        // the concept that got the alias also changed
        (
            &alias,
            "UPDATE concept SET status = 'candidate' WHERE label = 'accepted'".into(),
            "in: status",
        ),
        (
            &accept,
            "UPDATE concept SET label = 'z' WHERE label = 'candidate'".into(),
            "in: label",
        ),
        (
            &review,
            format!("UPDATE rel SET reviewed_by = {other}"),
            "in: reviewed_by",
        ),
        (
            &review,
            "UPDATE rel SET reviewed_at_ms = 7".into(),
            "in: reviewed_at",
        ),
        // right rows, and one more that nobody asked for
        (
            &accept,
            "UPDATE claim SET text = 'z' WHERE text = 'x'".into(),
            "but 4 rows changed",
        ),
        (
            &concept,
            "DELETE FROM concept_alias".into(),
            "but 4 rows changed",
        ),
    ]);
    for (req, statement, reason) in cases {
        let s = statement.clone();
        plant::alter(move |tx, _| sql(tx, &s));
        refused(&w.k, req, &format!("{}: {statement}", req.command), reason);
    }
    for (i, req) in [&concept, &alias, &accept, &claim, &relation, &review]
        .into_iter()
        .enumerate()
    {
        let req = Request::new(&req.command, req.params.clone())
            .with_idempotency_key(&format!("honest-key-{i:03}"));
        honest(&w.k, &req);
    }
}

/// The event and the answer must say exactly what was done.
#[test]
fn an_event_or_answer_that_misreports_is_refused() {
    type Defect = (&'static str, fn(&mut Planned), &'static str);
    let w = world();
    let req = keyed(
        command::CONCEPT_MERGE,
        json!({"from": w.candidate, "into": w.accepted}),
    );
    let defects: [Defect; 8] = [
        (
            "ends swapped",
            |p| p.events[0].subject_ids.reverse(),
            "in: subject_ids",
        ),
        (
            "an end missing",
            |p| {
                p.events[0].subject_ids.pop();
            },
            "in: subject_ids",
        ),
        (
            "extra metadata",
            |p| {
                p.events[0].metadata.insert("label".into(), json!("words"));
            },
            "in: metadata",
        ),
        (
            "extra result",
            |p| {
                let id = p.events[0].subject_ids[0];
                p.events[0].result_refs.push(id);
            },
            "in: result_refs",
        ),
        (
            "another type",
            |p| {
                p.events[0].event_type =
                    rikuri_ledger::EventType::new("concept.unmerged").expect("type");
            },
            "in: event_type",
        ),
        (
            "failed",
            |p| p.events[0].status = rikuri_ledger::EventStatus::Failed,
            "in: status",
        ),
        (
            "a wrong answer",
            |p| p.result["merged_into"] = p.result["concept_id"].clone(),
            "the answer differs from what the command wrote in: merged_into",
        ),
        (
            "an answer that says more",
            |p| p.result["label"] = json!("words"),
            "the answer differs from what the command wrote in: label",
        ),
    ];
    for (what, defect, reason) in defects {
        plant::alter(move |_, p| defect(p));
        refused(&w.k, &req, what, reason);
    }
    honest(&w.k, &req);
}

/// A second space, or a space for someone else, is refused too.
#[test]
fn a_wrong_space_is_refused() {
    let dir = tempfile::tempdir().expect("tempdir");
    let k = Kernel::open(
        &dir.path().join("home"),
        KernelConfig {
            ids: Box::new(SystemIdSource::new()),
            clock: Box::new(SystemClock),
            crash: Box::new(NoCrash),
            idempotency: Idempotency::Enforced,
        },
    )
    .expect("kernel opens");
    ok(k.handle(&Request::new(command::SYSTEM_INIT, json!({}))));
    let req = keyed(command::SPACE_CREATE, json!({"name": "Mine"}));
    plant::swap(Write::CreateSpace {
        name: "Other".into(),
    });
    refused(&k, &req, "another name", "in: name");
    for (statement, reason) in [
        (
            "UPDATE space SET owner_actor_id = 'actor_01ARZ3NDEKTSV4RRFFQ69G5FAV'",
            "is not in a space of the owner",
        ),
        ("UPDATE space SET created_at_ms = 7", "in: created_at"),
    ] {
        plant::alter(move |tx, _| sql(tx, statement));
        refused(&k, &req, statement, reason);
    }
    honest(&k, &req);
}

/// The check judges for itself whether the command was allowed. Here the
/// library's own refusal is bypassed: each request is one it would refuse,
/// and the plan does something harmless instead.
#[test]
fn a_command_the_earlier_rows_do_not_allow_is_refused() {
    let w = world();
    let [x, y, z] = &w.claims;
    ok(w.k.handle(&keyed(
        command::CLAIM_SUPERSEDE,
        json!({"old_claim_id": x, "new_claim_id": y}),
    )));
    let merge = |from, into| (command::CONCEPT_MERGE, json!({"from": from, "into": into}));
    let supersede = |old: &Value, new: &Value| {
        (
            command::CLAIM_SUPERSEDE,
            json!({"old_claim_id": old, "new_claim_id": new}),
        )
    };
    for (i, ((cmd, params), reason)) in [
        (merge(w.accepted, w.accepted), "cannot be merged into"),
        (merge(w.merged, w.candidate), "cannot be merged into"),
        (merge(w.candidate, w.merged), "cannot be merged into"),
        (supersede(y, y), "cannot be superseded by"),
        (supersede(x, z), "cannot be superseded by"),
        (supersede(z, x), "cannot be superseded by"),
        (
            (command::CONCEPT_ACCEPT, json!({"concept_id": w.accepted})),
            "was accepted but was accepted",
        ),
        (
            (command::CONCEPT_DEPRECATE, json!({"concept_id": w.merged})),
            "was deprecated but was merged",
        ),
        (
            (
                command::CONCEPT_ALIAS,
                json!({"concept_id": w.merged, "alias": "a"}),
            ),
            "is merged but got an alias",
        ),
        (
            (
                command::RELATION_REVIEW,
                json!({"relation_id": w.relation, "decision": "accept"}),
            ),
            "was already accepted",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let req =
            Request::new(cmd, params.clone()).with_idempotency_key(&format!("not-allowed-{i:02}"));
        plant::swap(Write::AddAlias {
            concept: w.accepted,
            alias: "harmless".into(),
            language: "und".into(),
        });
        refused(&w.k, &req, &format!("{cmd} {params}"), reason);
    }
}

/// A request about a row that is not there, answered by writing one about
/// rows that are.
#[test]
fn a_write_about_a_missing_row_is_refused() {
    let w = world();
    let nobody = ConceptId::generate(&SystemIdSource::new()).expect("an ID");
    let link = |from, to| {
        keyed(
            command::RELATION_CREATE,
            json!({"relation_type": "uses", "from": from, "to": to}),
        )
    };
    let relation = Write::CreateRelation {
        kind: RelationType::Uses,
        from: Node::Concept(w.accepted),
        to: Node::Concept(w.candidate),
        strength: None,
        valid_from: None,
        valid_to: None,
        privacy: None,
    };
    let claim = Write::CreateClaim {
        text: "t".into(),
        claim_type: ClaimType::Fact,
        subjects: vec![w.accepted],
        confidence: None,
        valid_from: None,
        valid_to: None,
        observed_at: None,
        privacy: None,
    };
    let about = keyed(
        command::CLAIM_CREATE,
        json!({"text": "t", "claim_type": "fact", "subjects": [w.accepted, nobody]}),
    );
    for (req, did) in [
        (link(w.accepted, nobody), &relation),
        (link(nobody, w.candidate), &relation),
        (about, &claim),
    ] {
        plant::swap(did.clone());
        let what = format!("{} {}", req.command, req.params);
        refused(&w.k, &req, &what, "rows it could have written");
    }
}

/// A note, with a passage of its words, and its deletion unit.
fn note(k: &Kernel, n: u32, class: &str) -> [Value; 3] {
    let go = |cmd: &str, params: Value| {
        ok(k.handle(&Request::new(cmd, params).with_idempotency_key(&format!("{cmd}-{n:04}"))))
    };
    let kept = go(
        command::SOURCE_CAPTURE,
        json!({"kind": "markdown_note", "text": "words", "privacy_class": class}),
    );
    let span = go(
        command::SPAN_CREATE,
        json!({"of": kept["source_version_id"], "start": 0, "end": 5}),
    );
    [
        &kept["source_id"],
        &span["source_span_id"],
        &kept["deletion_unit_id"],
    ]
    .map(Value::clone)
}

/// A link to evidence is judged like any other: its ends, its class, its own
/// deletion unit, and that the evidence is there and was not forgotten.
#[test]
fn a_link_to_evidence_that_differs_from_its_spec_is_refused() {
    let w = world();
    let [source, span, unit] = note(&w.k, 1, "private");
    let [other, _, _] = note(&w.k, 2, "local_only");
    let [gone, gone_span, gone_unit] = note(&w.k, 3, "normal");
    let forget = json!({"deletion_unit_id": gone_unit});
    ok(w.k.handle(&keyed(command::CONTENT_FORGET, forget)));
    let link = |from: &Value| {
        keyed(
            command::RELATION_CREATE,
            json!({"relation_type": "supports", "from": from, "to": w.claims[2]}),
        )
    };
    let did = |from: Node, privacy| Write::CreateRelation {
        kind: RelationType::Supports,
        from,
        to: Node::Claim(id(&w.claims[2])),
        strength: None,
        valid_from: None,
        valid_to: None,
        privacy,
    };
    let (source_n, span_n) = (Node::Source(id(&source)), Node::Span(id(&span)));
    let secret = Some(PrivacyClass::Secret);
    for (write, reason) in [
        (did(source_n, None), "in: from"),
        (
            did(Node::Source(id(&other)), None),
            "in: from, privacy_class",
        ),
        (
            did(Node::Claim(id(&w.claims[0])), None),
            "in: from, privacy_class",
        ),
        (did(span_n, secret), "in: privacy_class"),
    ] {
        plant::swap(write.clone());
        refused(&w.k, &link(&span), &format!("{write:?}"), reason);
    }
    // the unit of a source, whose words it would take along
    let taken = format!(
        "UPDATE rel SET deletion_unit_id = '{}' WHERE rowid = (SELECT max(rowid) FROM rel)",
        id::<String>(&unit)
    );
    plant::alter(move |tx, _| sql(tx, &taken));
    let reason = "has no deletion unit of its own";
    refused(&w.k, &link(&span), "the source's unit", reason);
    // evidence that is gone, or never was, whatever was done instead
    let nobody = json!(format!("span_{}", "01ARZ3NDEKTSV4RRFFQ69G5FAV"));
    for (end, reason) in [
        (&gone, "was forgotten but is used"),
        (&gone_span, "was forgotten but is used"),
        (&nobody, "rows it could have written"),
    ] {
        plant::swap(did(span_n, None));
        refused(&w.k, &link(end), &format!("{end}"), reason);
    }
    honest(&w.k, &link(&span));
}
