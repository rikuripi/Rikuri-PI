//! What a home knows about its backups: the folders they are in, how much of
//! what was forgotten each folder's record lists, what was forgotten that this
//! database never held, and the backup the home came from.

use std::collections::BTreeSet;

use rikuri_domain::{BackupFolderId, BackupId, DeletionUnitId, Timestamp};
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
-- A folder with backups of this home, and where it is connected. Two can have
-- been connected at one place. `told` is how many forgotten units its
-- record listed when it was last written: fewer than are known means that a
-- backup there could still bring something back. `mark` is what tells that
-- record from any copy of it; without one it is not known.
CREATE TABLE backup_folder (
    folder_id   TEXT    PRIMARY KEY NOT NULL,
    path        TEXT    NOT NULL CHECK (path <> ''),
    told        INTEGER NOT NULL CHECK (told >= 0),
    saved_at_ms INTEGER,
    mark        INTEGER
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

-- When something may have been forgotten that this home cannot know: from the
-- time of the record a restore followed to that restore.
CREATE TABLE backup_unheard (
    from_ms INTEGER NOT NULL,
    to_ms   INTEGER NOT NULL,
    PRIMARY KEY (from_ms, to_ms)
) STRICT, WITHOUT ROWID;

-- The backup this home was last restored from, and the time of the record it
-- followed. With a gap, that restore or an earlier one had no trustworthy
-- record of what was forgotten.
CREATE TABLE backup_origin (
    one               INTEGER PRIMARY KEY CHECK (one = 1),
    backup_id         TEXT    NOT NULL,
    restored_at_ms    INTEGER NOT NULL,
    forgotten_as_of_ms INTEGER,
    gap                TEXT
) STRICT;
",
    }],
};

/// A folder the home has backups in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownFolder {
    pub id: BackupFolderId,
    pub path: String,
    pub told: u64,
    /// When the last backup there was finished.
    pub saved_at: Option<Timestamp>,
    /// [`crate::BackupFolder::mark`], as this home left it. Without one the
    /// home never saw the folder, and cannot tell it from a copy.
    pub mark: Option<i64>,
}

/// Where a restored home came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Origin {
    pub backup_id: BackupId,
    pub restored_at: Timestamp,
    /// The time of the record the restore followed; `None` if it had none.
    pub forgotten_as_of: Option<Timestamp>,
    /// Names what this home cannot know: what was forgotten before a restore
    /// that had no trustworthy record. Later restores keep it.
    pub gap: Option<BackupId>,
}

fn corrupt(kind: &'static str, id: &str) -> StorageError {
    StorageError::Corrupt {
        kind,
        id: rikuri_domain::bounded(id),
        reason: "not a valid ID".into(),
    }
}

pub fn folders(tx: &Tx<'_>) -> Result<Vec<KnownFolder>, BackupError> {
    let mut stmt = tx.prepare(
        "SELECT folder_id, path, told, saved_at_ms, mark FROM backup_folder
         ORDER BY path, folder_id",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, Option<i64>>(3)?,
            r.get(4)?,
        ))
    })?;
    let mut folders = vec![];
    for row in rows {
        let (id, path, told, saved_at, mark) = row?;
        folders.push(KnownFolder {
            id: id.parse().map_err(|_| corrupt("backup folder", &id))?,
            path,
            told: u64::try_from(told).unwrap_or_default(),
            saved_at: saved_at.map(Timestamp),
            mark,
        });
    }
    Ok(folders)
}

/// Adds a folder.
pub fn know_folder(tx: &Tx<'_>, folder: &KnownFolder) -> Result<(), BackupError> {
    tx.execute(
        "INSERT INTO backup_folder (folder_id, path, told, saved_at_ms, mark)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            folder.id.to_string(),
            folder.path,
            i64::try_from(folder.told).unwrap_or(i64::MAX),
            folder.saved_at.map(Timestamp::millis),
            folder.mark
        ],
    )?;
    Ok(())
}

/// Forgets a folder, not what is in it.
pub fn drop_folder(tx: &Tx<'_>, id: BackupFolderId) -> Result<(), BackupError> {
    tx.execute(
        "DELETE FROM backup_folder WHERE folder_id = ?1",
        params![id.to_string()],
    )?;
    Ok(())
}

/// The folder is this one, wherever it was, and lists `told` units.
pub fn found_at(
    tx: &Tx<'_>,
    id: BackupFolderId,
    path: &str,
    told: u64,
    mark: i64,
) -> Result<(), BackupError> {
    tx.execute(
        "UPDATE backup_folder SET path = ?2 WHERE folder_id = ?1",
        params![id.to_string(), path],
    )?;
    set_told(tx, id, told, mark)
}

/// The folder's record now lists `told` units, and has this mark.
pub fn set_told(tx: &Tx<'_>, id: BackupFolderId, told: u64, mark: i64) -> Result<(), BackupError> {
    tx.execute(
        "UPDATE backup_folder SET told = ?2, mark = ?3 WHERE folder_id = ?1",
        params![
            id.to_string(),
            i64::try_from(told).unwrap_or(i64::MAX),
            mark
        ],
    )?;
    Ok(())
}

/// A backup was finished in the folder.
pub fn set_saved(tx: &Tx<'_>, id: BackupFolderId, at: Timestamp) -> Result<(), BackupError> {
    tx.execute(
        "UPDATE backup_folder SET saved_at_ms = ?2 WHERE folder_id = ?1",
        params![id.to_string(), at.millis()],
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

/// When something may have been forgotten that this home does not know.
pub fn unheard(tx: &Tx<'_>) -> Result<BTreeSet<(Timestamp, Timestamp)>, BackupError> {
    let mut stmt = tx.prepare("SELECT from_ms, to_ms FROM backup_unheard")?;
    let rows = stmt.query_map([], |r| Ok((Timestamp(r.get(0)?), Timestamp(r.get(1)?))))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn remember_unheard<'a>(
    tx: &Tx<'_>,
    times: impl IntoIterator<Item = &'a (Timestamp, Timestamp)>,
) -> Result<(), BackupError> {
    for (from, to) in times {
        tx.execute(
            "INSERT INTO backup_unheard (from_ms, to_ms) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
            params![from.millis(), to.millis()],
        )?;
    }
    Ok(())
}

pub fn set_origin(tx: &Tx<'_>, origin: &Origin) -> Result<(), BackupError> {
    tx.execute(
        "INSERT OR REPLACE INTO backup_origin
             (one, backup_id, restored_at_ms, forgotten_as_of_ms, gap)
         VALUES (1, ?1, ?2, ?3, ?4)",
        params![
            origin.backup_id.to_string(),
            origin.restored_at.millis(),
            origin.forgotten_as_of.map(Timestamp::millis),
            origin.gap.map(|g| g.to_string())
        ],
    )?;
    Ok(())
}

/// Where this home came from, if it was restored.
pub fn origin(tx: &Tx<'_>) -> Result<Option<Origin>, BackupError> {
    let row = tx
        .query_row(
            "SELECT backup_id, restored_at_ms, forgotten_as_of_ms, gap FROM backup_origin",
            [],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                ))
            },
        )
        .optional()?;
    let id = |raw: String| raw.parse().map_err(|_| corrupt("backup", &raw));
    row.map(|(backup, at, as_of, gap)| {
        Ok(Origin {
            backup_id: id(backup)?,
            restored_at: Timestamp(at),
            forgotten_as_of: as_of.map(Timestamp),
            gap: gap.map(id).transpose()?,
        })
    })
    .transpose()
}
