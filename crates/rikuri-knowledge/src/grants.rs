//! Grants: the owner's written permission to share objects of a space (ADR
//! 0017 §6). In Foundation-0 a grant is a record and nothing more. No other
//! module of this crate reads these tables, and [`SpaceScope`] is built
//! without them, so a grant cannot widen what anyone sees.
//!
//! A grant names its recipient and its objects by ID only. It holds no words,
//! and there is no register of other people yet that could give an ID a name.

use std::collections::BTreeSet;

use rikuri_domain::{
    ActorId, AnyId, DeletionUnitId, GrantId, IdSource, PrivacyClass, SpaceId, Timestamp, bounded,
    wire_enum,
};
use rikuri_storage::Tx;
use rikuri_storage::rusqlite::{OptionalExtension, Row, params};
use serde::Serialize;

use crate::ops::{need_claim, need_concept, need_relation, parse};
use crate::{KnowledgeError, SpaceScope};

/// Most objects one grant names.
pub const MAX_GRANT_OBJECTS: usize = 100;

/// What a grant can name: a concept, a claim, a relation, a passage or a
/// source.
const GRANTABLE: [&str; 5] = ["concept", "claim", "rel", "span", "source"];

/// Migration 5.
///
/// The uses are a column each, so a further use is an additive change that no
/// stored grant has. `object_count` is written with the grant, so nothing can
/// be added to it afterwards. An object is no foreign key: forgetting it works
/// as if there were no grant, which then names something that is gone. That a
/// span or source exists is checked by the component that owns them
/// (rikuri-sources, `grant_object_evidence`).
pub(crate) const TABLES: &str = "
CREATE TABLE grant (
    grant_id         TEXT    PRIMARY KEY NOT NULL,
    space_id         TEXT    NOT NULL REFERENCES space (space_id),
    recipient_kind   TEXT    NOT NULL CHECK (recipient_kind IN ('person', 'agent', 'space', 'project_space')),
    recipient_id     TEXT    NOT NULL,
    may_read         INTEGER NOT NULL CHECK (may_read IN (0, 1)),
    may_suggest      INTEGER NOT NULL CHECK (may_suggest IN (0, 1)),
    may_see_history  INTEGER NOT NULL CHECK (may_see_history IN (0, 1)),
    may_export       INTEGER NOT NULL CHECK (may_export IN (0, 1)),
    may_reshare      INTEGER NOT NULL CHECK (may_reshare IN (0, 1)),
    object_count     INTEGER NOT NULL CHECK (object_count BETWEEN 1 AND 100),
    expires_at_ms    INTEGER,
    created_by       TEXT    NOT NULL,
    created_at_ms    INTEGER NOT NULL,
    privacy_class    TEXT    NOT NULL CHECK (privacy_class IN ('normal', 'private', 'local_only', 'secret')),
    deletion_unit_id TEXT    NOT NULL UNIQUE,
    revoked_by       TEXT,
    revoked_at_ms    INTEGER,
    UNIQUE (grant_id, space_id),
    CHECK (may_read + may_suggest + may_see_history + may_export + may_reshare > 0),
    CHECK (expires_at_ms IS NULL OR expires_at_ms > created_at_ms),
    CHECK (recipient_id NOT IN (space_id, created_by)),
    CHECK (recipient_id GLOB CASE WHEN recipient_kind IN ('person', 'agent')
                                  THEN 'actor_*' ELSE 'space_*' END),
    CHECK ((revoked_by IS NULL) = (revoked_at_ms IS NULL))
) STRICT;
CREATE INDEX grant_by_space ON grant (space_id, grant_id);
CREATE TRIGGER grant_immutable BEFORE UPDATE ON grant
    WHEN OLD.revoked_by IS NOT NULL
      OR NEW.grant_id IS NOT OLD.grant_id
      OR NEW.space_id IS NOT OLD.space_id
      OR NEW.recipient_kind IS NOT OLD.recipient_kind
      OR NEW.recipient_id IS NOT OLD.recipient_id
      OR NEW.may_read IS NOT OLD.may_read
      OR NEW.may_suggest IS NOT OLD.may_suggest
      OR NEW.may_see_history IS NOT OLD.may_see_history
      OR NEW.may_export IS NOT OLD.may_export
      OR NEW.may_reshare IS NOT OLD.may_reshare
      OR NEW.object_count IS NOT OLD.object_count
      OR NEW.expires_at_ms IS NOT OLD.expires_at_ms
      OR NEW.created_by IS NOT OLD.created_by
      OR NEW.created_at_ms IS NOT OLD.created_at_ms
      OR NEW.privacy_class IS NOT OLD.privacy_class
      OR NEW.deletion_unit_id IS NOT OLD.deletion_unit_id
    BEGIN SELECT RAISE(ABORT, 'a grant is immutable, except that it can be revoked once'); END;
CREATE TRIGGER grant_no_replace BEFORE INSERT ON grant
    WHEN EXISTS (SELECT 1 FROM grant
                 WHERE grant_id = NEW.grant_id OR deletion_unit_id = NEW.deletion_unit_id)
    BEGIN SELECT RAISE(ABORT, 'this grant already exists'); END;
CREATE TRIGGER grant_no_delete BEFORE DELETE ON grant
    BEGIN SELECT RAISE(ABORT, 'a grant is never deleted'); END;

CREATE TABLE grant_object (
    grant_id  TEXT NOT NULL,
    object_id TEXT NOT NULL,
    space_id  TEXT NOT NULL,
    PRIMARY KEY (grant_id, object_id),
    FOREIGN KEY (grant_id, space_id) REFERENCES grant (grant_id, space_id)
) STRICT, WITHOUT ROWID;
CREATE TRIGGER grant_object_known BEFORE INSERT ON grant_object
    WHEN NEW.object_id NOT GLOB 'span_*' AND NEW.object_id NOT GLOB 'source_*'
     AND NOT EXISTS (SELECT 1 FROM grant g WHERE g.grant_id = NEW.grant_id
          AND CASE COALESCE(
                (SELECT privacy_class FROM concept WHERE concept_id = NEW.object_id AND space_id = NEW.space_id),
                (SELECT privacy_class FROM claim WHERE claim_id = NEW.object_id AND space_id = NEW.space_id),
                (SELECT privacy_class FROM rel WHERE rel_id = NEW.object_id AND space_id = NEW.space_id))
                WHEN 'normal' THEN 0 WHEN 'private' THEN 1 WHEN 'local_only' THEN 2 WHEN 'secret' THEN 3 END
           <= CASE g.privacy_class WHEN 'normal' THEN 0 WHEN 'private' THEN 1
                                   WHEN 'local_only' THEN 2 ELSE 3 END)
    BEGIN SELECT RAISE(ABORT, 'a grant names objects of its own space, no more private than itself'); END;
CREATE TRIGGER grant_object_complete BEFORE INSERT ON grant_object
    WHEN (SELECT count(*) FROM grant_object WHERE grant_id = NEW.grant_id)
      >= (SELECT object_count FROM grant WHERE grant_id = NEW.grant_id)
    BEGIN SELECT RAISE(ABORT, 'nothing is added to a grant'); END;
CREATE TRIGGER grant_object_no_replace BEFORE INSERT ON grant_object
    WHEN EXISTS (SELECT 1 FROM grant_object
                 WHERE grant_id = NEW.grant_id AND object_id = NEW.object_id)
    BEGIN SELECT RAISE(ABORT, 'the grant already names this object'); END;
CREATE TRIGGER grant_object_immutable BEFORE UPDATE ON grant_object
    BEGIN SELECT RAISE(ABORT, 'the objects of a grant are immutable'); END;
CREATE TRIGGER grant_object_no_delete BEFORE DELETE ON grant_object
    BEGIN SELECT RAISE(ABORT, 'the objects of a grant are never deleted'); END;
";

wire_enum! {
    /// Whom a grant is for.
    pub enum RecipientKind {
        Person => "person",
        Agent => "agent",
        Space => "space",
        ProjectSpace => "project_space",
    }
}

impl RecipientKind {
    /// What kind of ID names such a recipient.
    fn prefix(self) -> &'static str {
        match self {
            RecipientKind::Person | RecipientKind::Agent => ActorId::PREFIX,
            RecipientKind::Space | RecipientKind::ProjectSpace => SpaceId::PREFIX,
        }
    }
}

wire_enum! {
    /// One thing a grant allows. None implies another.
    pub enum GrantUse {
        Read => "read",
        Suggest => "suggest",
        History => "history",
        Export => "export",
        Reshare => "reshare",
    }
}

/// A grant row with its objects.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Grant {
    pub id: GrantId,
    pub space_id: SpaceId,
    pub recipient_kind: RecipientKind,
    pub recipient: AnyId,
    /// In ID order. One may have been forgotten since.
    pub objects: BTreeSet<AnyId>,
    pub uses: BTreeSet<GrantUse>,
    /// None: until it is revoked.
    pub expires_at: Option<Timestamp>,
    pub created_by: ActorId,
    pub created_at: Timestamp,
    /// The strictest class among its objects.
    pub privacy_class: PrivacyClass,
    pub deletion_unit: DeletionUnitId,
    pub revoked_by: Option<ActorId>,
    pub revoked_at: Option<Timestamp>,
}

/// Input for a grant.
#[derive(Debug, Clone)]
pub struct NewGrant {
    pub space_id: SpaceId,
    pub recipient_kind: RecipientKind,
    pub recipient: AnyId,
    pub objects: BTreeSet<AnyId>,
    pub uses: BTreeSet<GrantUse>,
    pub expires_at: Option<Timestamp>,
    pub created_by: ActorId,
    /// At least that of every object.
    pub privacy_class: PrivacyClass,
    pub deletion_unit: DeletionUnitId,
}

impl NewGrant {
    /// What can be refused without looking at a stored row.
    fn validate(&self, now: Timestamp) -> Result<(), KnowledgeError> {
        let invalid = |why: String| Err(KnowledgeError::Invalid(why));
        let (kind, prefix) = (self.recipient_kind, self.recipient_kind.prefix());
        if self.recipient.prefix() != prefix {
            return invalid(format!(
                "a {kind} is named by an ID that starts with {prefix}_, not {}",
                self.recipient
            ));
        }
        if self.recipient == self.created_by.into() || self.recipient == self.space_id.into() {
            return invalid("a grant to yourself or to the same space shares nothing".into());
        }
        let count = self.objects.len();
        if !(1..=MAX_GRANT_OBJECTS).contains(&count) {
            return invalid(format!(
                "a grant names 1 to {MAX_GRANT_OBJECTS} objects, got {count}"
            ));
        }
        if let Some(id) = self
            .objects
            .iter()
            .find(|id| !GRANTABLE.contains(&id.prefix()))
        {
            return invalid(format!(
                "a grant names concepts, claims, relations, spans and sources, not {id}"
            ));
        }
        if self.uses.is_empty() {
            return invalid("a grant allows at least one use".into());
        }
        if self.expires_at.is_some_and(|at| at <= now) {
            return invalid("a grant expires after now".into());
        }
        Ok(())
    }
}

/// Records a grant. That its spans and sources exist, and are no more private
/// than the grant, the caller has checked; the schema refuses others.
pub fn create_grant(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    ids: &dyn IdSource,
    now: Timestamp,
    new: &NewGrant,
) -> Result<Grant, KnowledgeError> {
    scope.require(new.space_id)?;
    new.validate(now)?;
    for object in &new.objects {
        let class = if let Ok(id) = object.downcast() {
            need_concept(tx, scope, id)?.privacy_class
        } else if let Ok(id) = object.downcast() {
            need_claim(tx, scope, id)?.privacy_class
        } else if let Ok(id) = object.downcast() {
            need_relation(tx, scope, id)?.privacy_class
        } else {
            continue;
        };
        if new.privacy_class < class {
            return Err(KnowledgeError::Invalid(format!(
                "a grant cannot be less private ({}) than {object} ({class})",
                new.privacy_class
            )));
        }
    }
    let grant = Grant {
        id: GrantId::generate(ids)?,
        space_id: new.space_id,
        recipient_kind: new.recipient_kind,
        recipient: new.recipient,
        objects: new.objects.clone(),
        uses: new.uses.clone(),
        expires_at: new.expires_at,
        created_by: new.created_by,
        created_at: now,
        privacy_class: new.privacy_class,
        deletion_unit: new.deletion_unit,
        revoked_by: None,
        revoked_at: None,
    };
    let (id, space) = (grant.id.to_string(), grant.space_id.to_string());
    let may = |u| grant.uses.contains(&u);
    tx.execute(
        "INSERT INTO grant (grant_id, space_id, recipient_kind, recipient_id, may_read,
             may_suggest, may_see_history, may_export, may_reshare, object_count, expires_at_ms,
             created_by, created_at_ms, privacy_class, deletion_unit_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        params![
            id,
            space,
            grant.recipient_kind.as_str(),
            grant.recipient.to_string(),
            may(GrantUse::Read),
            may(GrantUse::Suggest),
            may(GrantUse::History),
            may(GrantUse::Export),
            may(GrantUse::Reshare),
            u32::try_from(grant.objects.len()).unwrap_or(u32::MAX),
            grant.expires_at.map(Timestamp::millis),
            grant.created_by.to_string(),
            grant.created_at.millis(),
            grant.privacy_class.as_str(),
            grant.deletion_unit.to_string(),
        ],
    )?;
    for object in &grant.objects {
        tx.execute(
            "INSERT INTO grant_object (grant_id, object_id, space_id) VALUES (?1, ?2, ?3)",
            params![id, object.to_string(), space],
        )?;
    }
    Ok(grant)
}

/// A grant of the scope, or `None`.
pub fn get_grant(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    id: GrantId,
) -> Result<Option<Grant>, KnowledgeError> {
    let grant = tx
        .query_row(
            "SELECT * FROM grant WHERE grant_id = ?1",
            params![id.to_string()],
            |r| Ok(decode(tx, r)),
        )
        .optional()?
        .transpose()?;
    Ok(grant.filter(|g| scope.contains(g.space_id)))
}

/// Up to `limit` grants of the scope whose ID is above `after`, oldest first,
/// also those that were revoked or have expired.
pub fn list_grants(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    after: Option<GrantId>,
    limit: u32,
) -> Result<Vec<Grant>, KnowledgeError> {
    let after = after.map(|id| id.to_string()).unwrap_or_default();
    let mut all = vec![];
    for space in scope.spaces() {
        let mut stmt = tx.prepare(
            "SELECT * FROM grant WHERE space_id = ?1 AND grant_id > ?2 ORDER BY grant_id LIMIT ?3",
        )?;
        let mut rows = stmt.query(params![space.to_string(), after, limit])?;
        while let Some(r) = rows.next()? {
            all.push(decode(tx, r)?);
        }
    }
    all.sort_by_key(|g| g.id);
    all.truncate(usize::try_from(limit).unwrap_or(usize::MAX));
    Ok(all)
}

/// Revokes a grant, once and for good. It stays, with who did it and when.
/// One that has expired can be revoked too.
pub fn revoke_grant(
    tx: &Tx<'_>,
    scope: &SpaceScope,
    now: Timestamp,
    id: GrantId,
    by: ActorId,
) -> Result<Grant, KnowledgeError> {
    let grant = get_grant(tx, scope, id)?.ok_or(KnowledgeError::NotFound { kind: "grant" })?;
    if grant.revoked_at.is_some() {
        return Err(KnowledgeError::Conflict(
            "this grant is revoked already".into(),
        ));
    }
    tx.execute(
        "UPDATE grant SET revoked_by = ?2, revoked_at_ms = ?3 WHERE grant_id = ?1",
        params![id.to_string(), by.to_string(), now.millis()],
    )?;
    Ok(Grant {
        revoked_by: Some(by),
        revoked_at: Some(now),
        ..grant
    })
}

/// Reads every grant of every space, as [`crate::audit`] does the rest and
/// for the same caller.
pub fn audit_grants(tx: &Tx<'_>, mut each: impl FnMut(Grant)) -> Result<(), KnowledgeError> {
    let mut stmt = tx.prepare("SELECT * FROM grant")?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        each(decode(tx, r)?);
    }
    Ok(())
}

fn decode(tx: &Tx<'_>, r: &Row<'_>) -> Result<Grant, KnowledgeError> {
    let text = |column: &str| r.get::<_, String>(column);
    let id: GrantId = parse("grant ID", &text("grant_id")?)?;
    let mut objects = BTreeSet::new();
    let mut stmt = tx.prepare("SELECT object_id FROM grant_object WHERE grant_id = ?1")?;
    for object in stmt.query_map(params![id.to_string()], |r| r.get::<_, String>(0))? {
        objects.insert(parse("object of a grant", &object?)?);
    }
    let named: u32 = r.get("object_count")?;
    if usize::try_from(named) != Ok(objects.len()) {
        return Err(KnowledgeError::Corrupt(format!(
            "grant {} is over {named} objects but names {}",
            bounded(&id.to_string()),
            objects.len()
        )));
    }
    let mut uses = BTreeSet::new();
    for (u, column) in [
        (GrantUse::Read, "may_read"),
        (GrantUse::Suggest, "may_suggest"),
        (GrantUse::History, "may_see_history"),
        (GrantUse::Export, "may_export"),
        (GrantUse::Reshare, "may_reshare"),
    ] {
        if r.get(column)? {
            uses.insert(u);
        }
    }
    let revoked_by: Option<String> = r.get("revoked_by")?;
    Ok(Grant {
        id,
        space_id: parse("grant space", &text("space_id")?)?,
        recipient_kind: parse("recipient kind", &text("recipient_kind")?)?,
        recipient: parse("recipient", &text("recipient_id")?)?,
        objects,
        uses,
        expires_at: r.get::<_, Option<i64>>("expires_at_ms")?.map(Timestamp),
        created_by: parse("grant author", &text("created_by")?)?,
        created_at: Timestamp(r.get("created_at_ms")?),
        privacy_class: parse("grant privacy class", &text("privacy_class")?)?,
        deletion_unit: parse("grant deletion unit", &text("deletion_unit_id")?)?,
        revoked_by: revoked_by
            .map(|by| parse("who revoked a grant", &by))
            .transpose()?,
        revoked_at: r.get::<_, Option<i64>>("revoked_at_ms")?.map(Timestamp),
    })
}
