//! What a home knows about its backups: the folders they are in, how much of
//! what was forgotten each folder's record lists, what was forgotten that this
//! database never held, and the backup the home came from.

use std::collections::BTreeSet;

use rikuri_domain::{BackupId, DeletionUnitId, Timestamp};
use rikuri_storage::rusqlite::{OptionalExtension, params};
use rikuri_storage::{Migration, Migrations, StorageError, Tx};

use crate::BackupError;

/// The backup component's tables. Registered with `Store::open`.
pub const MIGRATIONS: Migrations = Migrations {
    component: "backup",
    list: &[Migration {
        version: 1,
        name: "backup folders and what was forgotten",
        sql: "
-- A folder with backups of this home. `told` is how many forgotten units its
-- record listed when it was last written: fewer than are known means that a
-- backup there could still bring something back.
CREATE TABLE backup_folder (
    path        TEXT    PRIMARY KEY NOT NULL CHECK (path <> ''),
    told        INTEGER NOT NULL CHECK (told >= 0),
    saved_at_ms INTEGER
) STRICT, WITHOUT ROWID;

-- Forgotten units this database may have no tombstone of: a restored home
-- learns them from the folder's record, and has to pass them on.
CREATE TABLE backup_forgotten (
    deletion_unit_id TEXT PRIMARY KEY NOT NULL
) STRICT, WITHOUT ROWID;
CREATE TRIGGER backup_forgotten_no_update BEFORE UPDATE ON backup_forgotten
    BEGIN SELECT RAISE(ABORT, 'what was forgotten stays forgotten'); END;
CREATE TRIGGER backup_forgotten_no_delete BEFORE DELETE ON backup_forgotten
    BEGIN SELECT RAISE(ABORT, 'what was forgotten stays forgotten'); END;

-- The backup this home was last restored from. Without a time, there was no
-- trustworthy record of what was forgotten.
CREATE TABLE backup_origin (
    one               INTEGER PRIMARY KEY CHECK (one = 1),
    backup_id         TEXT    NOT NULL,
    restored_at_ms    INTEGER NOT NULL,
    forgotten_as_of_ms INTEGER
) STRICT;
",
    }],
};

/// A folder the home has backups in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownFolder {
    pub path: String,
    pub told: u64,
    /// When the last backup there was finished.
    pub saved_at: Option<Timestamp>,
}

/// Where a restored home came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Origin {
    pub backup_id: BackupId,
    pub restored_at: Timestamp,
    /// The time of the record the restore followed; `None` if it had none.
    pub forgotten_as_of: Option<Timestamp>,
}

fn corrupt(kind: &'static str, id: &str) -> StorageError {
    StorageError::Corrupt {
        kind,
        id: rikuri_domain::bounded(id),
        reason: "not a valid ID".into(),
    }
}

pub fn folders(tx: &Tx<'_>) -> Result<Vec<KnownFolder>, BackupError> {
    let mut stmt = tx.prepare("SELECT path, told, saved_at_ms FROM backup_folder ORDER BY path")?;
    let rows = stmt.query_map([], |r| {
        Ok(KnownFolder {
            path: r.get(0)?,
            told: u64::try_from(r.get::<_, i64>(1)?).unwrap_or_default(),
            saved_at: r.get::<_, Option<i64>>(2)?.map(Timestamp),
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Adds a folder, or puts one back as it was in another home.
pub fn know_folder(tx: &Tx<'_>, folder: &KnownFolder) -> Result<(), BackupError> {
    tx.execute(
        "INSERT INTO backup_folder (path, told, saved_at_ms) VALUES (?1, ?2, ?3)
         ON CONFLICT (path) DO NOTHING",
        params![
            folder.path,
            i64::try_from(folder.told).unwrap_or(i64::MAX),
            folder.saved_at.map(Timestamp::millis)
        ],
    )?;
    Ok(())
}

/// Forgets a folder, not what is in it. False if it was not known.
pub fn drop_folder(tx: &Tx<'_>, path: &str) -> Result<bool, BackupError> {
    Ok(tx.execute("DELETE FROM backup_folder WHERE path = ?1", params![path])? == 1)
}

/// The folder's record now lists `told` units.
pub fn set_told(tx: &Tx<'_>, path: &str, told: u64) -> Result<(), BackupError> {
    tx.execute(
        "UPDATE backup_folder SET told = ?2 WHERE path = ?1",
        params![path, i64::try_from(told).unwrap_or(i64::MAX)],
    )?;
    Ok(())
}

/// A backup was finished in the folder.
pub fn set_saved(tx: &Tx<'_>, path: &str, at: Timestamp) -> Result<(), BackupError> {
    tx.execute(
        "UPDATE backup_folder SET saved_at_ms = ?2 WHERE path = ?1",
        params![path, at.millis()],
    )?;
    Ok(())
}

/// Units known to be forgotten from a folder's record.
pub fn forgotten_elsewhere(tx: &Tx<'_>) -> Result<BTreeSet<DeletionUnitId>, BackupError> {
    let mut stmt = tx.prepare("SELECT deletion_unit_id FROM backup_forgotten")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    let mut out = BTreeSet::new();
    for raw in rows {
        let raw = raw?;
        out.insert(raw.parse().map_err(|_| corrupt("deletion unit", &raw))?);
    }
    Ok(out)
}

pub fn remember_forgotten<'a>(
    tx: &Tx<'_>,
    units: impl IntoIterator<Item = &'a DeletionUnitId>,
) -> Result<(), BackupError> {
    let mut stmt = tx.prepare(
        "INSERT INTO backup_forgotten (deletion_unit_id) VALUES (?1) ON CONFLICT DO NOTHING",
    )?;
    for unit in units {
        stmt.execute(params![unit.to_string()])?;
    }
    Ok(())
}

pub fn set_origin(tx: &Tx<'_>, origin: &Origin) -> Result<(), BackupError> {
    tx.execute(
        "INSERT INTO backup_origin (one, backup_id, restored_at_ms, forgotten_as_of_ms)
         VALUES (1, ?1, ?2, ?3)
         ON CONFLICT (one) DO UPDATE SET backup_id = excluded.backup_id,
             restored_at_ms = excluded.restored_at_ms,
             forgotten_as_of_ms = excluded.forgotten_as_of_ms",
        params![
            origin.backup_id.to_string(),
            origin.restored_at.millis(),
            origin.forgotten_as_of.map(Timestamp::millis)
        ],
    )?;
    Ok(())
}

/// Where this home came from, if it was restored.
pub fn origin(tx: &Tx<'_>) -> Result<Option<Origin>, BackupError> {
    let row = tx
        .query_row(
            "SELECT backup_id, restored_at_ms, forgotten_as_of_ms FROM backup_origin",
            [],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get(1)?,
                    r.get::<_, Option<i64>>(2)?,
                ))
            },
        )
        .optional()?;
    row.map(|(id, at, as_of)| {
        Ok(Origin {
            backup_id: id.parse().map_err(|_| corrupt("backup", &id))?,
            restored_at: Timestamp(at),
            forgotten_as_of: as_of.map(Timestamp),
        })
    })
    .transpose()
}
