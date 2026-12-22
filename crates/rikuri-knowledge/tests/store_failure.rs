//! Which knowledge errors count against the store's health: failures of the
//! store or a damaged row do, refusing a request does not.

use rikuri_domain::IdError;
use rikuri_knowledge::KnowledgeError;
use rikuri_storage::{StorageError, StoreFailure};

#[test]
fn a_damaged_store_counts_and_a_refusal_does_not() {
    let failures: Vec<(KnowledgeError, &str)> = vec![
        (KnowledgeError::Corrupt("bad row".into()), "bad row"),
        (KnowledgeError::Storage(StorageError::Poisoned), "poisoned"),
        (
            KnowledgeError::from(IdError::SourceUnavailable("clock".into())),
            "clock",
        ),
    ];
    for (error, says) in failures {
        let reported = error.store_failure();
        assert!(
            reported.as_deref().is_some_and(|text| text.contains(says)),
            "{error:?} is a store failure: {reported:?}"
        );
    }
    for refusal in [
        KnowledgeError::Invalid("x".into()),
        KnowledgeError::NotFound { kind: "claim" },
        KnowledgeError::Conflict("x".into()),
        KnowledgeError::AlreadyExists("x".into()),
        KnowledgeError::Unsupported("x".into()),
        KnowledgeError::Storage(StorageError::NotFound {
            kind: "task",
            id: "t".into(),
        }),
    ] {
        assert_eq!(refusal.store_failure(), None, "{refusal:?} is a refusal");
    }
}
