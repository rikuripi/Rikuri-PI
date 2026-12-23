//! What is stored about units and items, without their keys or content: for
//! the daemon's checks of its own writes and of state against history.

use rikuri_domain::{ActorId, ContentId, DeletionUnitId, PrivacyClass, SpaceId, Timestamp};
use rikuri_storage::Tx;
use rikuri_storage::rusqlite::{Row, params};
use serde::Serialize;

use crate::ContentError;

/// A deletion unit's row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitRow {
    pub id: DeletionUnitId,
    pub space_id: SpaceId,
    pub created_at: Timestamp,
    /// Whether its wrapped key is still stored.
    pub has_key: bool,
    pub forgotten_at: Option<Timestamp>,
    pub purged_at: Option<Timestamp>,
}

/// A content item's row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItemRow {
    pub id: ContentId,
    pub deletion_unit_id: DeletionUnitId,
    pub space_id: SpaceId,
    pub created_by: ActorId,
    pub privacy_class: PrivacyClass,
    pub created_at: Timestamp,
    /// Whether forgetting erased what is needed to read it.
    pub erased: bool,
}

/// A row given to [`audit`].
#[derive(Debug)]
pub enum AuditRow {
    Unit(UnitRow),
    Item(ItemRow),
}

const UNITS: &str = "SELECT deletion_unit_id, space_id, created_at_ms,
        sealed IS NOT NULL AND sealed <> zeroblob(72), forgotten_at_ms, purged_at_ms
    FROM content_unit LEFT JOIN content_unit_key ON slot = key_slot";

const ITEMS: &str = "SELECT content_id, deletion_unit_id, space_id, created_by, privacy_class,
        created_at_ms, format IS NULL
    FROM content_item";

fn parsed<T: std::str::FromStr>(r: &Row<'_>, column: usize) -> Result<T, ContentError> {
    let text: String = r.get(column)?;
    text.parse().map_err(|_| ContentError::Corrupt {
        what: rikuri_domain::bounded(&text),
        reason: "not a valid value for its column",
    })
}

fn unit_row(r: &Row<'_>) -> Result<UnitRow, ContentError> {
    Ok(UnitRow {
        id: parsed(r, 0)?,
        space_id: parsed(r, 1)?,
        created_at: Timestamp(r.get(2)?),
        has_key: r.get(3)?,
        forgotten_at: r.get::<_, Option<i64>>(4)?.map(Timestamp),
        purged_at: r.get::<_, Option<i64>>(5)?.map(Timestamp),
    })
}

fn item_row(r: &Row<'_>) -> Result<ItemRow, ContentError> {
    Ok(ItemRow {
        id: parsed(r, 0)?,
        deletion_unit_id: parsed(r, 1)?,
        space_id: parsed(r, 2)?,
        created_by: parsed(r, 3)?,
        privacy_class: parsed(r, 4)?,
        created_at: Timestamp(r.get(5)?),
        erased: r.get(6)?,
    })
}

/// The unit's row, in whatever space it is.
pub fn unit(tx: &Tx<'_>, id: DeletionUnitId) -> Result<Option<UnitRow>, ContentError> {
    let mut stmt = tx.prepare(&format!("{UNITS} WHERE deletion_unit_id = ?1"))?;
    let mut rows = stmt.query(params![id.to_string()])?;
    rows.next()?.map(unit_row).transpose()
}

/// The item's row, in whatever space it is.
pub fn item(tx: &Tx<'_>, id: ContentId) -> Result<Option<ItemRow>, ContentError> {
    let mut stmt = tx.prepare(&format!("{ITEMS} WHERE content_id = ?1"))?;
    let mut rows = stmt.query(params![id.to_string()])?;
    rows.next()?.map(item_row).transpose()
}

/// Whether the space has a key yet: its first content makes one.
pub fn has_space_key(tx: &Tx<'_>, space: SpaceId) -> Result<bool, ContentError> {
    Ok(tx.query_row(
        "SELECT EXISTS (SELECT 1 FROM content_space_key WHERE space_id = ?1)",
        params![space.to_string()],
        |r| r.get(0),
    )?)
}

/// The unit's items, oldest ID first.
pub fn items(tx: &Tx<'_>, unit: DeletionUnitId) -> Result<Vec<ItemRow>, ContentError> {
    let mut stmt = tx.prepare(&format!(
        "{ITEMS} WHERE deletion_unit_id = ?1 ORDER BY content_id"
    ))?;
    let mut rows = stmt.query(params![unit.to_string()])?;
    let mut out = vec![];
    while let Some(r) = rows.next()? {
        out.push(item_row(r)?);
    }
    Ok(out)
}

/// Gives every unit, then every item, of every space to `each`.
pub fn audit(tx: &Tx<'_>, mut each: impl FnMut(AuditRow)) -> Result<(), ContentError> {
    let mut stmt = tx.prepare(UNITS)?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        each(AuditRow::Unit(unit_row(r)?));
    }
    let mut stmt = tx.prepare(ITEMS)?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        each(AuditRow::Item(item_row(r)?));
    }
    Ok(())
}
