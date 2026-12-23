//! The key registry and content index (ADR 0020 §2–3).

use rikuri_storage::{Migration, Migrations};

/// The content component's tables. Registered with `Store::open`.
pub const MIGRATIONS: Migrations = Migrations {
    component: "content",
    list: &[Migration {
        version: 1,
        name: "key registry and encrypted content",
        sql: "
-- One key per knowledge space, wrapped by the master key (ADR 0017 §2).
CREATE TABLE content_space_key (
    space_id      TEXT    PRIMARY KEY NOT NULL,
    format        INTEGER NOT NULL CHECK (format = 1),
    master_key_id TEXT    NOT NULL CHECK (length(master_key_id) = 32),
    nonce         BLOB    NOT NULL CHECK (length(nonce) = 24),
    wrapped_key   BLOB    NOT NULL CHECK (length(wrapped_key) = 48),
    created_at_ms INTEGER NOT NULL
) STRICT;
CREATE TRIGGER content_space_key_no_replace BEFORE INSERT ON content_space_key
    WHEN EXISTS (SELECT 1 FROM content_space_key WHERE space_id = NEW.space_id)
    BEGIN SELECT RAISE(ABORT, 'a space key is never replaced'); END;
CREATE TRIGGER content_space_key_no_update BEFORE UPDATE ON content_space_key
    BEGIN SELECT RAISE(ABORT, 'a space key is never changed'); END;
CREATE TRIGGER content_space_key_no_delete BEFORE DELETE ON content_space_key
    BEGIN SELECT RAISE(ABORT, 'a space key is never deleted'); END;

-- One key per deletion unit, wrapped by its space's key. A unit with no key
-- is forgotten: the row is its tombstone.
CREATE TABLE content_unit (
    deletion_unit_id TEXT    PRIMARY KEY NOT NULL,
    space_id         TEXT    NOT NULL,
    created_at_ms    INTEGER NOT NULL,
    format           INTEGER CHECK (format = 1),
    nonce            BLOB    CHECK (length(nonce) = 24),
    wrapped_key      BLOB    CHECK (length(wrapped_key) = 48),
    forgotten_at_ms  INTEGER,
    purged_at_ms     INTEGER,
    CHECK ((forgotten_at_ms IS NULL AND purged_at_ms IS NULL
            AND format IS NOT NULL AND nonce IS NOT NULL AND wrapped_key IS NOT NULL)
        OR (forgotten_at_ms IS NOT NULL
            AND format IS NULL AND nonce IS NULL AND wrapped_key IS NULL))
) STRICT;
CREATE INDEX content_unit_pending ON content_unit (deletion_unit_id)
    WHERE forgotten_at_ms IS NOT NULL AND purged_at_ms IS NULL;
CREATE TRIGGER content_unit_no_replace BEFORE INSERT ON content_unit
    WHEN EXISTS (SELECT 1 FROM content_unit WHERE deletion_unit_id = NEW.deletion_unit_id)
    BEGIN SELECT RAISE(ABORT, 'a deletion unit is never replaced'); END;
CREATE TRIGGER content_unit_no_delete BEFORE DELETE ON content_unit
    BEGIN SELECT RAISE(ABORT, 'a deletion unit is never deleted'); END;
-- Two changes exist: active -> forgotten, then forgotten -> purged.
CREATE TRIGGER content_unit_forward_only BEFORE UPDATE ON content_unit
    WHEN NEW.deletion_unit_id IS NOT OLD.deletion_unit_id
      OR NEW.space_id IS NOT OLD.space_id
      OR NEW.created_at_ms IS NOT OLD.created_at_ms
      OR NOT (
            (OLD.forgotten_at_ms IS NULL AND NEW.forgotten_at_ms IS NOT NULL
             AND NEW.purged_at_ms IS NULL)
         OR (OLD.forgotten_at_ms IS NOT NULL AND NEW.forgotten_at_ms IS OLD.forgotten_at_ms
             AND OLD.purged_at_ms IS NULL AND NEW.purged_at_ms IS NOT NULL))
    BEGIN SELECT RAISE(ABORT, 'a deletion unit only moves forward: active, forgotten, purged'); END;

CREATE TABLE content_item (
    content_id       TEXT    PRIMARY KEY NOT NULL,
    deletion_unit_id TEXT    NOT NULL REFERENCES content_unit (deletion_unit_id),
    space_id         TEXT    NOT NULL,
    created_by       TEXT    NOT NULL,
    privacy_class    TEXT    NOT NULL
        CHECK (privacy_class IN ('normal', 'private', 'local_only', 'secret')),
    created_at_ms    INTEGER NOT NULL,
    format           INTEGER CHECK (format = 1),
    nonce            BLOB    CHECK (length(nonce) = 24),
    ciphertext_hash  TEXT    CHECK (length(ciphertext_hash) = 64),
    CHECK ((format IS NULL) = (nonce IS NULL) AND (format IS NULL) = (ciphertext_hash IS NULL))
) STRICT;
CREATE INDEX content_item_by_unit ON content_item (deletion_unit_id, content_id);
CREATE TRIGGER content_item_insert BEFORE INSERT ON content_item
    WHEN EXISTS (SELECT 1 FROM content_item WHERE content_id = NEW.content_id)
      OR NEW.format IS NULL
      OR NOT EXISTS (SELECT 1 FROM content_unit
                     WHERE deletion_unit_id = NEW.deletion_unit_id
                       AND space_id = NEW.space_id AND forgotten_at_ms IS NULL)
    BEGIN SELECT RAISE(ABORT, 'new content needs a new ID and an active deletion unit in its space'); END;
CREATE TRIGGER content_item_no_delete BEFORE DELETE ON content_item
    BEGIN SELECT RAISE(ABORT, 'content rows are never deleted'); END;
-- The one change is erasure, and only once the unit is forgotten.
CREATE TRIGGER content_item_erase_only BEFORE UPDATE ON content_item
    WHEN NEW.content_id IS NOT OLD.content_id
      OR NEW.deletion_unit_id IS NOT OLD.deletion_unit_id
      OR NEW.space_id IS NOT OLD.space_id
      OR NEW.created_by IS NOT OLD.created_by
      OR NEW.privacy_class IS NOT OLD.privacy_class
      OR NEW.created_at_ms IS NOT OLD.created_at_ms
      OR NEW.format IS NOT NULL
      OR EXISTS (SELECT 1 FROM content_unit
                 WHERE deletion_unit_id = OLD.deletion_unit_id AND forgotten_at_ms IS NULL)
    BEGIN SELECT RAISE(ABORT, 'content is never changed, only erased when its unit is forgotten'); END;
",
    }],
};
