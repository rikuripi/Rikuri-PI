//! The source tables.

use rikuri_storage::{Migration, Migrations};

/// The sources component's tables. Registered with `Store::open`, together
/// with the `knowledge` and `content` components, whose tables they refer to.
///
/// Every row is written once: no UPDATE, no DELETE, and no insert over an
/// existing row. `INSERT OR REPLACE` deletes without firing a delete trigger
/// on a connection that does not ask for that, so each table refuses an
/// insert that collides on any of its keys, and has no hidden row number to
/// collide on (WITHOUT ROWID). References between rows are composite
/// foreign keys that carry the source or space, so a row can never join two
/// sources or two spaces. No column holds imported text.
pub const MIGRATIONS: Migrations = Migrations {
    component: "sources",
    list: &[Migration {
        version: 1,
        name: "sources, versions, conversations, messages and spans",
        sql: "
-- One conversation or one note, whatever file it arrived in. Everything
-- captured from it is one deletion unit and has one privacy class. The unit
-- and its content are of one space (content_item_insert), so content of the
-- source's unit is content of its space.
CREATE TABLE source (
    source_id        TEXT    PRIMARY KEY NOT NULL,
    space_id         TEXT    NOT NULL REFERENCES space (space_id),
    kind             TEXT    NOT NULL CHECK (kind IN ('chatgpt_conversation', 'markdown_note')),
    privacy_class    TEXT    NOT NULL CHECK (privacy_class IN ('normal', 'private', 'local_only', 'secret')),
    deletion_unit_id TEXT    NOT NULL UNIQUE,
    created_by       TEXT    NOT NULL,
    created_at_ms    INTEGER NOT NULL,
    UNIQUE (source_id, space_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX source_by_space ON source (space_id, source_id);
CREATE TRIGGER source_own_unit BEFORE INSERT ON source
    WHEN NOT EXISTS (SELECT 1 FROM content_unit
                     WHERE deletion_unit_id = NEW.deletion_unit_id AND space_id = NEW.space_id)
    BEGIN SELECT RAISE(ABORT, 'a source needs a deletion unit in its space'); END;
CREATE TRIGGER source_no_replace BEFORE INSERT ON source
    WHEN EXISTS (SELECT 1 FROM source
                 WHERE source_id = NEW.source_id OR deletion_unit_id = NEW.deletion_unit_id)
    BEGIN SELECT RAISE(ABORT, 'this source already exists'); END;
CREATE TRIGGER source_no_update BEFORE UPDATE ON source
    BEGIN SELECT RAISE(ABORT, 'a source never changes'); END;
CREATE TRIGGER source_no_delete BEFORE DELETE ON source
    BEGIN SELECT RAISE(ABORT, 'a source is never deleted'); END;

-- The original exactly as captured, and its title at that time.
CREATE TABLE source_version (
    source_version_id TEXT    PRIMARY KEY NOT NULL,
    source_id         TEXT    NOT NULL,
    space_id          TEXT    NOT NULL,
    ordinal           INTEGER NOT NULL,
    content_id        TEXT    NOT NULL UNIQUE,
    title_content_id  TEXT    UNIQUE,
    importer          TEXT    CHECK (length(importer) BETWEEN 1 AND 100),
    captured_at_ms    INTEGER NOT NULL,
    created_by        TEXT    NOT NULL,
    created_at_ms     INTEGER NOT NULL,
    UNIQUE (source_version_id, source_id),
    UNIQUE (source_id, ordinal),
    FOREIGN KEY (source_id, space_id) REFERENCES source (source_id, space_id)
) STRICT, WITHOUT ROWID;
CREATE TRIGGER source_version_next BEFORE INSERT ON source_version
    WHEN NEW.ordinal <> 1 + (SELECT count(*) FROM source_version WHERE source_id = NEW.source_id)
    BEGIN SELECT RAISE(ABORT, 'versions of a source are numbered 1, 2, 3 without a gap'); END;
CREATE TRIGGER source_version_content BEFORE INSERT ON source_version
    WHEN NOT EXISTS (SELECT 1 FROM source s JOIN content_item c USING (deletion_unit_id, privacy_class)
                     WHERE s.source_id = NEW.source_id AND c.content_id = NEW.content_id)
      OR (NEW.title_content_id IS NOT NULL AND NOT EXISTS (
            SELECT 1 FROM source s JOIN content_item c USING (deletion_unit_id, privacy_class)
            WHERE s.source_id = NEW.source_id AND c.content_id = NEW.title_content_id))
    BEGIN SELECT RAISE(ABORT, 'a version needs content of its source: same deletion unit and privacy class'); END;
CREATE TRIGGER source_version_no_replace BEFORE INSERT ON source_version
    WHEN EXISTS (SELECT 1 FROM source_version
                 WHERE source_version_id = NEW.source_version_id OR content_id = NEW.content_id
                    OR title_content_id = NEW.title_content_id)
    BEGIN SELECT RAISE(ABORT, 'this version already exists'); END;
CREATE TRIGGER source_version_no_update BEFORE UPDATE ON source_version
    BEGIN SELECT RAISE(ABORT, 'a captured version never changes'); END;
CREATE TRIGGER source_version_no_delete BEFORE DELETE ON source_version
    BEGIN SELECT RAISE(ABORT, 'a captured version is never deleted'); END;

CREATE TABLE conversation (
    conversation_id TEXT    PRIMARY KEY NOT NULL,
    source_id       TEXT    NOT NULL UNIQUE,
    space_id        TEXT    NOT NULL,
    created_by      TEXT    NOT NULL,
    created_at_ms   INTEGER NOT NULL,
    UNIQUE (conversation_id, source_id),
    FOREIGN KEY (source_id, space_id) REFERENCES source (source_id, space_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX conversation_by_space ON conversation (space_id, conversation_id);
CREATE TRIGGER conversation_no_replace BEFORE INSERT ON conversation
    WHEN EXISTS (SELECT 1 FROM conversation
                 WHERE conversation_id = NEW.conversation_id OR source_id = NEW.source_id)
    BEGIN SELECT RAISE(ABORT, 'this conversation already exists'); END;
CREATE TRIGGER conversation_no_update BEFORE UPDATE ON conversation
    BEGIN SELECT RAISE(ABORT, 'a conversation row never changes'); END;
CREATE TRIGGER conversation_no_delete BEFORE DELETE ON conversation
    BEGIN SELECT RAISE(ABORT, 'a conversation row is never deleted'); END;

-- parent_message_id makes a tree: an edited question or a second answer is
-- another child of the same parent. A parent exists before its child and
-- rows never change, so there is no loop.
CREATE TABLE message (
    message_id        TEXT    PRIMARY KEY NOT NULL,
    conversation_id   TEXT    NOT NULL,
    source_id         TEXT    NOT NULL,
    space_id          TEXT    NOT NULL,
    source_version_id TEXT    NOT NULL,
    ordinal           INTEGER NOT NULL,
    parent_message_id TEXT    CHECK (parent_message_id <> message_id),
    role              TEXT    NOT NULL CHECK (role IN ('user', 'assistant', 'system', 'tool')),
    sent_at_ms        INTEGER,
    content_id        TEXT    NOT NULL UNIQUE,
    created_by        TEXT    NOT NULL,
    created_at_ms     INTEGER NOT NULL,
    UNIQUE (message_id, conversation_id),
    UNIQUE (message_id, source_id),
    UNIQUE (conversation_id, ordinal),
    FOREIGN KEY (source_id, space_id) REFERENCES source (source_id, space_id),
    FOREIGN KEY (conversation_id, source_id) REFERENCES conversation (conversation_id, source_id),
    FOREIGN KEY (source_version_id, source_id) REFERENCES source_version (source_version_id, source_id),
    FOREIGN KEY (parent_message_id, conversation_id) REFERENCES message (message_id, conversation_id)
) STRICT, WITHOUT ROWID;
CREATE TRIGGER message_next BEFORE INSERT ON message
    WHEN NEW.ordinal <> 1 + COALESCE((SELECT max(ordinal) FROM message WHERE conversation_id = NEW.conversation_id), 0)
    BEGIN SELECT RAISE(ABORT, 'messages of a conversation are numbered 1, 2, 3 without a gap'); END;
CREATE TRIGGER message_content BEFORE INSERT ON message
    WHEN NOT EXISTS (SELECT 1 FROM source s JOIN content_item c USING (deletion_unit_id, privacy_class)
                     WHERE s.source_id = NEW.source_id AND c.content_id = NEW.content_id)
    BEGIN SELECT RAISE(ABORT, 'a message needs content of its source: same deletion unit and privacy class'); END;
CREATE TRIGGER message_no_replace BEFORE INSERT ON message
    WHEN EXISTS (SELECT 1 FROM message
                 WHERE message_id = NEW.message_id OR content_id = NEW.content_id)
    BEGIN SELECT RAISE(ABORT, 'this message already exists'); END;
CREATE TRIGGER message_no_update BEFORE UPDATE ON message
    BEGIN SELECT RAISE(ABORT, 'a message never changes'); END;
CREATE TRIGGER message_no_delete BEFORE DELETE ON message
    BEGIN SELECT RAISE(ABORT, 'a message is never deleted'); END;

-- An exact passage of one message or of one captured version. locator 1 is a
-- range of characters (Unicode scalar values), end not included.
CREATE TABLE source_span (
    source_span_id    TEXT    PRIMARY KEY NOT NULL,
    source_id         TEXT    NOT NULL,
    space_id          TEXT    NOT NULL,
    message_id        TEXT,
    source_version_id TEXT,
    locator           INTEGER NOT NULL CHECK (locator = 1),
    start_char        INTEGER NOT NULL CHECK (start_char >= 0),
    end_char          INTEGER NOT NULL,
    created_by        TEXT    NOT NULL,
    created_at_ms     INTEGER NOT NULL,
    CHECK (start_char < end_char),
    CHECK ((message_id IS NULL) <> (source_version_id IS NULL)),
    FOREIGN KEY (source_id, space_id) REFERENCES source (source_id, space_id),
    FOREIGN KEY (message_id, source_id) REFERENCES message (message_id, source_id),
    FOREIGN KEY (source_version_id, source_id) REFERENCES source_version (source_version_id, source_id)
) STRICT, WITHOUT ROWID;
CREATE TRIGGER source_span_no_replace BEFORE INSERT ON source_span
    WHEN EXISTS (SELECT 1 FROM source_span
                 WHERE source_span_id = NEW.source_span_id)
    BEGIN SELECT RAISE(ABORT, 'this span already exists'); END;
CREATE TRIGGER source_span_no_update BEFORE UPDATE ON source_span
    BEGIN SELECT RAISE(ABORT, 'a span never changes'); END;
CREATE TRIGGER source_span_no_delete BEFORE DELETE ON source_span
    BEGIN SELECT RAISE(ABORT, 'a span is never deleted'); END;
",
    }, Migration {
        version: 2,
        name: "sources and passages as evidence",
        // `rel` is the knowledge component's; this is what it cannot check
        // itself. Sources and spans never change and are never deleted, so
        // what holds when a relation is stored holds for good.
        sql: "
CREATE INDEX source_span_by_source ON source_span (source_id);
CREATE TRIGGER rel_evidence BEFORE INSERT ON rel
    WHEN COALESCE(NEW.from_span_id, NEW.from_source_id, NEW.to_span_id, NEW.to_source_id) IS NOT NULL
     AND NOT EXISTS (SELECT 1 FROM source s
        WHERE s.source_id = COALESCE(NEW.from_source_id, NEW.to_source_id,
                (SELECT source_id FROM source_span
                 WHERE source_span_id = COALESCE(NEW.from_span_id, NEW.to_span_id)))
          AND s.space_id = NEW.space_id
          AND CASE s.privacy_class WHEN 'normal' THEN 0 WHEN 'private' THEN 1
                                   WHEN 'local_only' THEN 2 ELSE 3 END
           <= CASE NEW.privacy_class WHEN 'normal' THEN 0 WHEN 'private' THEN 1
                                     WHEN 'local_only' THEN 2 ELSE 3 END)
    BEGIN SELECT RAISE(ABORT, 'evidence is a source or passage of the same space, no more private than the relation'); END;
",
    }, Migration {
        version: 3,
        name: "sources and passages named by a grant",
        // As `rel_evidence`, for the knowledge component's `grant_object`.
        sql: "
CREATE TRIGGER grant_object_evidence BEFORE INSERT ON grant_object
    WHEN (NEW.object_id GLOB 'span_*' OR NEW.object_id GLOB 'source_*')
     AND NOT EXISTS (SELECT 1 FROM source s JOIN grant g ON g.grant_id = NEW.grant_id
        WHERE s.source_id = COALESCE(
                (SELECT source_id FROM source_span WHERE source_span_id = NEW.object_id),
                NEW.object_id)
          AND s.space_id = NEW.space_id
          AND CASE s.privacy_class WHEN 'normal' THEN 0 WHEN 'private' THEN 1
                                   WHEN 'local_only' THEN 2 ELSE 3 END
           <= CASE g.privacy_class WHEN 'normal' THEN 0 WHEN 'private' THEN 1
                                   WHEN 'local_only' THEN 2 ELSE 3 END)
    BEGIN SELECT RAISE(ABORT, 'a grant names sources and passages of its own space, no more private than itself'); END;
",
    }],
};
