//! `Store::clear_log` and `secure_delete` (S01.01, ADR 0020 §3): what was
//! overwritten or deleted is in neither the database file nor its log.

use rikuri_storage::{StorageError, Store, rusqlite};
use rikuri_testkit::{FixtureClock, T0_TIME};

#[cfg(test)]
fn open(dir: &tempfile::TempDir) -> Store {
    Store::open(
        &dir.path().join("state/rikuri.db"),
        Box::new(FixtureClock::fixed(T0_TIME)),
        &[],
    )
    .unwrap()
}

#[test]
fn deleted_and_overwritten_values_leave_both_files() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(&dir);
    let sql = |s: &str| {
        store
            .write(|tx| -> Result<_, StorageError> { Ok(tx.execute_batch(s)?) })
            .unwrap();
    };
    let holds = |needle: &str| {
        ["rikuri.db", "rikuri.db-wal"].iter().any(|f| {
            std::fs::read(dir.path().join("state").join(f))
                .unwrap()
                .windows(needle.len())
                .any(|w| w == needle.as_bytes())
        })
    };
    sql("CREATE TABLE t (k INTEGER PRIMARY KEY, v TEXT);
         INSERT INTO t VALUES (1, 'DELETED-VALUE'), (2, 'OVERWRITTEN-VALUE'), (3, 'KEPT-VALUE')");
    store.clear_log().unwrap();
    assert!(holds("DELETED-VALUE") && holds("OVERWRITTEN-VALUE"));
    sql("DELETE FROM t WHERE k = 1; UPDATE t SET v = NULL WHERE k = 2");
    assert!(
        std::fs::metadata(dir.path().join("state/rikuri.db-wal"))
            .unwrap()
            .len()
            > 0
    );
    store.clear_log().unwrap();
    assert_eq!(
        std::fs::metadata(dir.path().join("state/rikuri.db-wal"))
            .unwrap()
            .len(),
        0
    );
    assert!(!holds("DELETED-VALUE") && !holds("OVERWRITTEN-VALUE"));
    assert!(holds("KEPT-VALUE"));
}

#[test]
fn a_log_something_else_is_reading_is_reported_not_called_clear() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(&dir);
    let other = rusqlite::Connection::open(dir.path().join("state/rikuri.db")).unwrap();
    other
        .execute_batch("BEGIN; SELECT count(*) FROM objects;")
        .unwrap();
    store
        .write(|tx| -> Result<_, StorageError> { Ok(tx.execute_batch("CREATE TABLE t (k)")?) })
        .unwrap();
    assert!(matches!(store.clear_log(), Err(StorageError::LogBusy)));
    let health = store.health();
    assert_eq!(health.writes.consecutive_failures, 1);
    assert!(health.last_error.unwrap().contains("log"));
    drop(other);
    store.clear_log().unwrap();
}

#[test]
fn clearing_inside_a_transaction_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(&dir);
    let r = store.read(|_| store.clear_log());
    assert!(matches!(r, Err(StorageError::Reentrant)));
}

/// SQLite can leave copies of a row in unused page space when it moves rows
/// between pages (`rikuri-content`'s tests know such a case). It is rare, so
/// here a connection that does not zero what it deletes leaves them.
#[test]
fn a_rewrite_leaves_nothing_deleted_in_unused_space() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(&dir);
    let copies = |needle: &str| -> usize {
        let count = |file: &str| {
            std::fs::read(dir.path().join("state").join(file))
                .unwrap()
                .windows(needle.len())
                .filter(|w| *w == needle.as_bytes())
                .count()
        };
        count("rikuri.db") + count("rikuri.db-wal")
    };
    store
        .write(|tx| -> Result<_, StorageError> {
            Ok(tx.execute_batch(
                "CREATE TABLE t (k INTEGER PRIMARY KEY, v TEXT);
                 INSERT INTO t VALUES (1, 'DELETED-VALUE'), (2, 'KEPT-VALUE')",
            )?)
        })
        .unwrap();
    let other = rusqlite::Connection::open(dir.path().join("state/rikuri.db")).unwrap();
    other
        .execute_batch("PRAGMA secure_delete = OFF; DELETE FROM t WHERE k = 1;")
        .unwrap();
    store.clear_log().unwrap();
    assert_eq!(copies("DELETED-VALUE"), 1, "nothing was left to rewrite");
    // it cannot be sure while something else reads the old pages
    other
        .execute_batch("BEGIN; SELECT count(*) FROM t;")
        .unwrap();
    assert!(matches!(store.rewrite(), Err(StorageError::LogBusy)));
    assert_eq!(store.health().writes.consecutive_failures, 1);
    drop(other);
    store.rewrite().unwrap();
    assert_eq!(copies("DELETED-VALUE"), 0);
    assert_eq!(copies("KEPT-VALUE"), 1);
    assert!(matches!(
        store.read(|_| store.rewrite()),
        Err(StorageError::Reentrant)
    ));
}
