//! `Store::snapshot` (S01.10): one whole database file, with what is still
//! only in the log, and nothing of what was deleted.

use rikuri_storage::{StorageError, Store};
use rikuri_testkit::{FixtureClock, T0_TIME};

#[cfg(test)]
fn open(path: &std::path::Path) -> Store {
    Store::open(path, Box::new(FixtureClock::fixed(T0_TIME)), &[]).unwrap()
}

#[test]
fn a_snapshot_is_a_whole_database() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(&dir.path().join("a/rikuri.db"));
    let sql = |s: &str| {
        store
            .write(|tx| Ok::<_, StorageError>(tx.execute_batch(s)?))
            .unwrap();
    };
    sql("CREATE TABLE t (v TEXT); INSERT INTO t VALUES ('KEPT'), ('DELETED-VALUE')");
    sql("DELETE FROM t WHERE v = 'DELETED-VALUE'");
    let bytes = store.snapshot().unwrap();
    sql("INSERT INTO t VALUES ('LATER')");
    assert!(bytes.starts_with(b"SQLite format 3\0"));
    assert!(!bytes.windows(13).any(|w| w == b"DELETED-VALUE"));

    let copy = dir.path().join("b/rikuri.db");
    // a directory and a file with the owner-only modes a store asks for
    drop(open(&copy));
    std::fs::write(&copy, bytes).unwrap();
    let all: Vec<String> = open(&copy)
        .read(|tx| {
            let mut stmt = tx.prepare("SELECT v FROM t")?;
            let rows = stmt.query_map([], |r| r.get(0))?;
            Ok::<_, StorageError>(rows.collect::<Result<_, _>>()?)
        })
        .unwrap();
    assert_eq!(all, ["KEPT"]);
}

#[test]
fn a_snapshot_inside_a_transaction_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let store = open(&dir.path().join("a/rikuri.db"));
    store
        .write(|_| {
            assert!(matches!(store.snapshot(), Err(StorageError::Reentrant)));
            Ok::<_, StorageError>(())
        })
        .unwrap();
}
