//! Knowledge spaces, concepts, claims and typed relations (Stage Plan
//! S01.14, [ADR 0017](../../docs/architecture/adr/0017-proposed-concept-layer-and-knowledge-spaces.md)).
//!
//! Every row belongs to a space and names its author (a claim's subject links
//! are written with the claim and share its author). Every read and write
//! takes a [`SpaceScope`], applied before any ranking, counting or limit, so
//! one person's query cannot see, count or cite another space's rows. See
//! `README.md` for the Module Contract.

mod error;
mod forget;
mod grants;
mod model;
mod ops;
mod scope;

pub use error::KnowledgeError;
pub use forget::{Forget, Forgetting, forget, to_forget, units_here};
pub use grants::{
    Grant, GrantUse, MAX_GRANT_OBJECTS, NewGrant, RecipientKind, audit_grants, create_grant,
    get_grant, list_grants, revoke_grant,
};
pub use model::*;
pub use ops::*;
pub use scope::SpaceScope;

use rikuri_storage::{Migration, Migrations};

/// The knowledge tables. Registered with `Store::open`.
///
/// Same-space integrity is enforced by the schema, not only by the code:
/// every reference between two knowledge rows is a composite foreign key
/// `(id, space_id)`, so a row can never point into another space. Identity
/// columns are immutable (triggers), so no write, including raw SQL on the
/// store's connection, can move a row to another space or another author.
/// `INSERT OR REPLACE` deletes the old row without an UPDATE, so each table
/// also refuses an insert that would collide with a row it already holds.
pub const MIGRATIONS: Migrations = Migrations {
    component: "knowledge",
    list: &[Migration {
        version: 1,
        name: "spaces, concepts, claims and relations",
        sql: "
CREATE TABLE space (
    space_id       TEXT    PRIMARY KEY NOT NULL,
    owner_actor_id TEXT    NOT NULL,
    kind           TEXT    NOT NULL CHECK (kind = 'personal'),
    name           TEXT    NOT NULL CHECK (length(name) BETWEEN 1 AND 200),
    created_at_ms  INTEGER NOT NULL
) STRICT;
CREATE UNIQUE INDEX space_one_personal_per_owner ON space (owner_actor_id) WHERE kind = 'personal';
CREATE TRIGGER space_immutable BEFORE UPDATE ON space
    BEGIN SELECT RAISE(ABORT, 'spaces are immutable'); END;
CREATE TRIGGER space_no_replace BEFORE INSERT ON space
    WHEN EXISTS (SELECT 1 FROM space WHERE space_id = NEW.space_id)
      OR EXISTS (SELECT 1 FROM space WHERE owner_actor_id = NEW.owner_actor_id AND kind = 'personal')
    BEGIN SELECT RAISE(ABORT, 'this space already exists'); END;

CREATE TABLE concept (
    concept_id       TEXT    PRIMARY KEY NOT NULL,
    space_id         TEXT    NOT NULL REFERENCES space (space_id),
    label            TEXT    NOT NULL CHECK (length(label) BETWEEN 1 AND 200),
    language         TEXT    NOT NULL CHECK (length(language) BETWEEN 2 AND 35),
    status           TEXT    NOT NULL CHECK (status IN ('candidate', 'accepted', 'merged', 'deprecated')),
    merged_into      TEXT,
    premerge_status  TEXT    CHECK (premerge_status IN ('candidate', 'accepted', 'deprecated')),
    created_by       TEXT    NOT NULL,
    created_at_ms    INTEGER NOT NULL,
    privacy_class    TEXT    NOT NULL CHECK (privacy_class IN ('normal', 'private', 'local_only', 'secret')),
    deletion_unit_id TEXT,
    UNIQUE (concept_id, space_id),
    FOREIGN KEY (merged_into, space_id) REFERENCES concept (concept_id, space_id),
    CHECK ((status = 'merged') = (merged_into IS NOT NULL)),
    CHECK ((merged_into IS NULL) = (premerge_status IS NULL)),
    CHECK (merged_into IS NULL OR merged_into <> concept_id)
) STRICT;
CREATE INDEX concept_by_space ON concept (space_id, concept_id);
CREATE INDEX concept_by_label ON concept (space_id, label);
CREATE INDEX concept_merged_into ON concept (space_id, merged_into);
CREATE TRIGGER concept_identity_immutable BEFORE UPDATE ON concept
    WHEN NEW.concept_id IS NOT OLD.concept_id
      OR NEW.space_id IS NOT OLD.space_id
      OR NEW.label IS NOT OLD.label
      OR NEW.language IS NOT OLD.language
      OR NEW.created_by IS NOT OLD.created_by
      OR NEW.created_at_ms IS NOT OLD.created_at_ms
      OR NEW.privacy_class IS NOT OLD.privacy_class
      OR NEW.deletion_unit_id IS NOT OLD.deletion_unit_id
    BEGIN SELECT RAISE(ABORT, 'concept identity, label and classification are immutable'); END;
CREATE TRIGGER concept_no_replace BEFORE INSERT ON concept
    WHEN EXISTS (SELECT 1 FROM concept WHERE concept_id = NEW.concept_id)
    BEGIN SELECT RAISE(ABORT, 'this concept already exists'); END;

CREATE TABLE concept_alias (
    concept_id    TEXT    NOT NULL,
    space_id      TEXT    NOT NULL,
    alias         TEXT    NOT NULL CHECK (length(alias) BETWEEN 1 AND 200),
    language      TEXT    NOT NULL CHECK (length(language) BETWEEN 2 AND 35),
    created_by    TEXT    NOT NULL,
    created_at_ms INTEGER NOT NULL,
    PRIMARY KEY (concept_id, alias, language),
    FOREIGN KEY (concept_id, space_id) REFERENCES concept (concept_id, space_id)
) STRICT;
CREATE INDEX concept_alias_lookup ON concept_alias (space_id, alias);
CREATE TRIGGER concept_alias_immutable BEFORE UPDATE ON concept_alias
    BEGIN SELECT RAISE(ABORT, 'aliases are immutable'); END;
CREATE TRIGGER concept_alias_no_replace BEFORE INSERT ON concept_alias
    WHEN EXISTS (SELECT 1 FROM concept_alias
                 WHERE concept_id = NEW.concept_id AND alias = NEW.alias AND language = NEW.language)
    BEGIN SELECT RAISE(ABORT, 'this alias already exists'); END;

CREATE TABLE claim (
    claim_id            TEXT    PRIMARY KEY NOT NULL,
    space_id            TEXT    NOT NULL REFERENCES space (space_id),
    text                TEXT    NOT NULL CHECK (length(text) BETWEEN 1 AND 4000),
    claim_type          TEXT    NOT NULL CHECK (claim_type IN ('fact', 'hypothesis', 'definition', 'result', 'position', 'question')),
    asserted_by         TEXT    NOT NULL,
    created_by          TEXT    NOT NULL,
    origin_node         TEXT    CHECK (origin_node IS NULL OR length(origin_node) BETWEEN 1 AND 100),
    status              TEXT    NOT NULL CHECK (status IN ('active', 'superseded')),
    superseded_by       TEXT,
    confidence_permille INTEGER CHECK (confidence_permille IS NULL OR confidence_permille BETWEEN 0 AND 1000),
    confidence_by       TEXT,
    valid_from_ms       INTEGER,
    valid_to_ms         INTEGER,
    observed_at_ms      INTEGER NOT NULL,
    recorded_at_ms      INTEGER NOT NULL,
    privacy_class       TEXT    NOT NULL CHECK (privacy_class IN ('normal', 'private', 'local_only', 'secret')),
    deletion_unit_id    TEXT,
    UNIQUE (claim_id, space_id),
    FOREIGN KEY (superseded_by, space_id) REFERENCES claim (claim_id, space_id),
    CHECK ((status = 'superseded') = (superseded_by IS NOT NULL)),
    CHECK (superseded_by IS NULL OR superseded_by <> claim_id),
    CHECK (valid_from_ms IS NULL OR valid_to_ms IS NULL OR valid_from_ms <= valid_to_ms),
    CHECK ((confidence_permille IS NULL) = (confidence_by IS NULL))
) STRICT;
CREATE INDEX claim_by_space ON claim (space_id, claim_id);
CREATE TRIGGER claim_content_immutable BEFORE UPDATE ON claim
    WHEN NEW.claim_id IS NOT OLD.claim_id
      OR NEW.space_id IS NOT OLD.space_id
      OR NEW.text IS NOT OLD.text
      OR NEW.claim_type IS NOT OLD.claim_type
      OR NEW.asserted_by IS NOT OLD.asserted_by
      OR NEW.created_by IS NOT OLD.created_by
      OR NEW.origin_node IS NOT OLD.origin_node
      OR NEW.confidence_permille IS NOT OLD.confidence_permille
      OR NEW.confidence_by IS NOT OLD.confidence_by
      OR NEW.valid_from_ms IS NOT OLD.valid_from_ms
      OR NEW.valid_to_ms IS NOT OLD.valid_to_ms
      OR NEW.observed_at_ms IS NOT OLD.observed_at_ms
      OR NEW.recorded_at_ms IS NOT OLD.recorded_at_ms
      OR NEW.privacy_class IS NOT OLD.privacy_class
      OR NEW.deletion_unit_id IS NOT OLD.deletion_unit_id
    BEGIN SELECT RAISE(ABORT, 'a claim never changes; only its supersession pointer can be set'); END;
CREATE TRIGGER claim_no_replace BEFORE INSERT ON claim
    WHEN EXISTS (SELECT 1 FROM claim WHERE claim_id = NEW.claim_id)
    BEGIN SELECT RAISE(ABORT, 'this claim already exists'); END;

CREATE TABLE claim_subject (
    claim_id   TEXT NOT NULL,
    concept_id TEXT NOT NULL,
    space_id   TEXT NOT NULL,
    PRIMARY KEY (claim_id, concept_id),
    FOREIGN KEY (claim_id, space_id) REFERENCES claim (claim_id, space_id),
    FOREIGN KEY (concept_id, space_id) REFERENCES concept (concept_id, space_id)
) STRICT;
CREATE INDEX claim_subject_by_concept ON claim_subject (space_id, concept_id, claim_id);
CREATE TRIGGER claim_subject_immutable BEFORE UPDATE ON claim_subject
    BEGIN SELECT RAISE(ABORT, 'claim subjects are immutable'); END;
CREATE TRIGGER claim_subject_no_replace BEFORE INSERT ON claim_subject
    WHEN EXISTS (SELECT 1 FROM claim_subject
                 WHERE claim_id = NEW.claim_id AND concept_id = NEW.concept_id)
    BEGIN SELECT RAISE(ABORT, 'this claim subject already exists'); END;

CREATE TABLE rel (
    rel_id            TEXT    PRIMARY KEY NOT NULL,
    space_id          TEXT    NOT NULL REFERENCES space (space_id),
    rel_type          TEXT    NOT NULL CHECK (rel_type IN (
        'supports', 'contradicts', 'qualifies', 'supersedes', 'cites', 'derived_from',
        'instance_of', 'part_of', 'broader_than', 'related_to', 'uses', 'depends_on',
        'applies_to', 'decided_in')),
    from_concept_id   TEXT,
    from_claim_id     TEXT,
    to_concept_id     TEXT,
    to_claim_id       TEXT,
    strength_permille INTEGER CHECK (strength_permille IS NULL OR strength_permille BETWEEN 0 AND 1000),
    origin            TEXT    NOT NULL CHECK (origin IN ('human', 'imported', 'derived')),
    status            TEXT    NOT NULL CHECK (status IN ('proposed', 'accepted', 'rejected')),
    asserted_by       TEXT    NOT NULL,
    created_by        TEXT    NOT NULL,
    derived_by        TEXT    CHECK (derived_by IS NULL OR length(derived_by) BETWEEN 1 AND 100),
    reviewed_by       TEXT,
    reviewed_at_ms    INTEGER,
    valid_from_ms     INTEGER,
    valid_to_ms       INTEGER,
    created_at_ms     INTEGER NOT NULL,
    privacy_class     TEXT    NOT NULL CHECK (privacy_class IN ('normal', 'private', 'local_only', 'secret')),
    deletion_unit_id  TEXT,
    FOREIGN KEY (from_concept_id, space_id) REFERENCES concept (concept_id, space_id),
    FOREIGN KEY (from_claim_id, space_id)   REFERENCES claim (claim_id, space_id),
    FOREIGN KEY (to_concept_id, space_id)   REFERENCES concept (concept_id, space_id),
    FOREIGN KEY (to_claim_id, space_id)     REFERENCES claim (claim_id, space_id),
    CHECK ((from_concept_id IS NULL) <> (from_claim_id IS NULL)),
    CHECK ((to_concept_id IS NULL) <> (to_claim_id IS NULL)),
    CHECK (from_concept_id IS NULL OR from_concept_id IS NOT to_concept_id),
    CHECK (from_claim_id IS NULL OR from_claim_id IS NOT to_claim_id),
    CHECK ((origin = 'derived') = (derived_by IS NOT NULL)),
    CHECK (origin <> 'human' OR status <> 'proposed'),
    CHECK (origin = 'human' OR status = 'proposed' OR reviewed_by IS NOT NULL),
    CHECK (status <> 'proposed' OR reviewed_by IS NULL),
    CHECK ((reviewed_by IS NULL) = (reviewed_at_ms IS NULL)),
    CHECK (valid_from_ms IS NULL OR valid_to_ms IS NULL OR valid_from_ms <= valid_to_ms),
    CHECK (rel_type NOT IN ('supports', 'contradicts', 'qualifies', 'supersedes')
           OR (from_claim_id IS NOT NULL AND to_claim_id IS NOT NULL))
) STRICT;
CREATE UNIQUE INDEX rel_one_edge ON rel (
    space_id, rel_type,
    COALESCE(from_concept_id, ''), COALESCE(from_claim_id, ''),
    COALESCE(to_concept_id, ''), COALESCE(to_claim_id, ''));
CREATE INDEX rel_from_claim   ON rel (space_id, from_claim_id, rel_type)   WHERE from_claim_id IS NOT NULL;
CREATE INDEX rel_to_claim     ON rel (space_id, to_claim_id, rel_type)     WHERE to_claim_id IS NOT NULL;
CREATE INDEX rel_from_concept ON rel (space_id, from_concept_id, rel_type) WHERE from_concept_id IS NOT NULL;
CREATE INDEX rel_to_concept   ON rel (space_id, to_concept_id, rel_type)   WHERE to_concept_id IS NOT NULL;
CREATE INDEX rel_derived_unreviewed ON rel (space_id, derived_by) WHERE origin = 'derived' AND status = 'proposed';
CREATE TRIGGER rel_edge_immutable BEFORE UPDATE ON rel
    WHEN NEW.rel_id IS NOT OLD.rel_id
      OR NEW.space_id IS NOT OLD.space_id
      OR NEW.rel_type IS NOT OLD.rel_type
      OR NEW.from_concept_id IS NOT OLD.from_concept_id
      OR NEW.from_claim_id IS NOT OLD.from_claim_id
      OR NEW.to_concept_id IS NOT OLD.to_concept_id
      OR NEW.to_claim_id IS NOT OLD.to_claim_id
      OR NEW.strength_permille IS NOT OLD.strength_permille
      OR NEW.origin IS NOT OLD.origin
      OR NEW.asserted_by IS NOT OLD.asserted_by
      OR NEW.created_by IS NOT OLD.created_by
      OR NEW.derived_by IS NOT OLD.derived_by
      OR NEW.valid_from_ms IS NOT OLD.valid_from_ms
      OR NEW.valid_to_ms IS NOT OLD.valid_to_ms
      OR NEW.created_at_ms IS NOT OLD.created_at_ms
      OR NEW.privacy_class IS NOT OLD.privacy_class
      OR NEW.deletion_unit_id IS NOT OLD.deletion_unit_id
    BEGIN SELECT RAISE(ABORT, 'a relation never changes; only its review can be set'); END;
CREATE TRIGGER rel_review_kept BEFORE UPDATE ON rel
    WHEN OLD.reviewed_by IS NOT NULL AND NEW.reviewed_by IS NULL
    BEGIN SELECT RAISE(ABORT, 'a review can be changed, not erased'); END;
-- One edge once; a mutual relation (RelationType::is_mutual) is the same edge
-- in either direction. The COALESCE terms match rel_one_edge, so it is used.
CREATE TRIGGER rel_no_replace BEFORE INSERT ON rel
    WHEN EXISTS (SELECT 1 FROM rel WHERE rel_id = NEW.rel_id)
      OR EXISTS (SELECT 1 FROM rel WHERE space_id = NEW.space_id AND rel_type = NEW.rel_type
          AND COALESCE(from_concept_id, '') = COALESCE(NEW.from_concept_id, '')
          AND COALESCE(from_claim_id, '') = COALESCE(NEW.from_claim_id, '')
          AND COALESCE(to_concept_id, '') = COALESCE(NEW.to_concept_id, '')
          AND COALESCE(to_claim_id, '') = COALESCE(NEW.to_claim_id, ''))
      OR (NEW.rel_type IN ('contradicts', 'related_to') AND EXISTS (SELECT 1 FROM rel WHERE space_id = NEW.space_id AND rel_type = NEW.rel_type
          AND COALESCE(from_concept_id, '') = COALESCE(NEW.to_concept_id, '')
          AND COALESCE(from_claim_id, '') = COALESCE(NEW.to_claim_id, '')
          AND COALESCE(to_concept_id, '') = COALESCE(NEW.from_concept_id, '')
          AND COALESCE(to_claim_id, '') = COALESCE(NEW.from_claim_id, '')))
    BEGIN SELECT RAISE(ABORT, 'this relation already exists'); END;
",
    }, Migration {
        version: 2,
        name: "relation corrections",
        // A correction is a row of its own that points at the row it
        // corrects. `rel_one_edge` now covers the first row of each edge
        // (`corrects` is null), so an edge is still found, and proposed, once;
        // each row is corrected at most once, so an edge is one chain; and
        // every row but the last of a chain is rejected, so at most one counts.
        sql: "
ALTER TABLE rel ADD COLUMN corrects TEXT REFERENCES rel (rel_id)
    CHECK (corrects IS NULL OR (origin = 'human' AND corrects <> rel_id));
DROP INDEX rel_one_edge;
CREATE UNIQUE INDEX rel_one_edge ON rel (
    space_id, rel_type,
    COALESCE(from_concept_id, ''), COALESCE(from_claim_id, ''),
    COALESCE(to_concept_id, ''), COALESCE(to_claim_id, '')) WHERE corrects IS NULL;
CREATE UNIQUE INDEX rel_one_correction ON rel (corrects) WHERE corrects IS NOT NULL;
CREATE TRIGGER rel_corrects_immutable BEFORE UPDATE ON rel
    WHEN NEW.corrects IS NOT OLD.corrects
    BEGIN SELECT RAISE(ABORT, 'what a relation corrects never changes'); END;
CREATE TRIGGER rel_correction_valid BEFORE INSERT ON rel
    WHEN NEW.corrects IS NOT NULL AND NOT EXISTS (SELECT 1 FROM rel
        WHERE rel_id = NEW.corrects AND space_id = NEW.space_id AND rel_type = NEW.rel_type
          AND from_concept_id IS NEW.from_concept_id AND from_claim_id IS NEW.from_claim_id
          AND to_concept_id IS NEW.to_concept_id AND to_claim_id IS NEW.to_claim_id
          AND status = 'rejected')
    BEGIN SELECT RAISE(ABORT, 'a correction needs a rejected relation of the same edge'); END;
CREATE TRIGGER rel_corrected_stays_rejected BEFORE UPDATE ON rel
    WHEN NEW.status <> 'rejected' AND EXISTS (SELECT 1 FROM rel WHERE corrects = OLD.rel_id)
    BEGIN SELECT RAISE(ABORT, 'a corrected relation stays rejected'); END;
DROP TRIGGER rel_no_replace;
CREATE TRIGGER rel_no_replace BEFORE INSERT ON rel
    WHEN EXISTS (SELECT 1 FROM rel WHERE rel_id = NEW.rel_id)
      OR (NEW.corrects IS NOT NULL AND EXISTS (SELECT 1 FROM rel WHERE corrects = NEW.corrects))
      OR (NEW.corrects IS NULL AND EXISTS (SELECT 1 FROM rel
          WHERE corrects IS NULL AND space_id = NEW.space_id AND rel_type = NEW.rel_type
          AND COALESCE(from_concept_id, '') = COALESCE(NEW.from_concept_id, '')
          AND COALESCE(from_claim_id, '') = COALESCE(NEW.from_claim_id, '')
          AND COALESCE(to_concept_id, '') = COALESCE(NEW.to_concept_id, '')
          AND COALESCE(to_claim_id, '') = COALESCE(NEW.to_claim_id, '')))
      OR (NEW.corrects IS NULL AND NEW.rel_type IN ('contradicts', 'related_to') AND EXISTS (SELECT 1 FROM rel
          WHERE corrects IS NULL AND space_id = NEW.space_id AND rel_type = NEW.rel_type
          AND COALESCE(from_concept_id, '') = COALESCE(NEW.to_concept_id, '')
          AND COALESCE(from_claim_id, '') = COALESCE(NEW.to_claim_id, '')
          AND COALESCE(to_concept_id, '') = COALESCE(NEW.from_concept_id, '')
          AND COALESCE(to_claim_id, '') = COALESCE(NEW.from_claim_id, '')))
    BEGIN SELECT RAISE(ABORT, 'this relation already exists'); END;
",
    }, Migration {
        version: 3,
        name: "find what a claim superseded",
        // Forgetting a claim looks for the claims it superseded, and SQLite
        // does too for each deleted row, to keep the reference whole.
        sql: "CREATE INDEX claim_superseded_by ON claim (space_id, superseded_by);",
    }, Migration {
        version: 4,
        name: "relations with a source or a passage at one end",
        // The rules for the two ends are CHECKs, which SQLite cannot change
        // in place, so the table is written anew, row for row. `rel_new`
        // refers to itself until the rename, so dropping the old table leaves
        // nothing pointing at it. That a source or passage exists, is in the
        // same space and is no more private than the relation is checked by the
        // component that owns them (rikuri-sources, `rel_evidence`): whoever
        // rebuilds this table again must have that trigger created again.
        sql: "
CREATE TABLE rel_new (
    rel_id            TEXT    PRIMARY KEY NOT NULL,
    space_id          TEXT    NOT NULL REFERENCES space (space_id),
    rel_type          TEXT    NOT NULL CHECK (rel_type IN (
        'supports', 'contradicts', 'qualifies', 'supersedes', 'cites', 'derived_from',
        'instance_of', 'part_of', 'broader_than', 'related_to', 'uses', 'depends_on',
        'applies_to', 'decided_in')),
    from_concept_id   TEXT,
    from_claim_id     TEXT,
    from_span_id      TEXT,
    from_source_id    TEXT,
    to_concept_id     TEXT,
    to_claim_id       TEXT,
    to_span_id        TEXT,
    to_source_id      TEXT,
    strength_permille INTEGER CHECK (strength_permille IS NULL OR strength_permille BETWEEN 0 AND 1000),
    origin            TEXT    NOT NULL CHECK (origin IN ('human', 'imported', 'derived')),
    status            TEXT    NOT NULL CHECK (status IN ('proposed', 'accepted', 'rejected')),
    asserted_by       TEXT    NOT NULL,
    created_by        TEXT    NOT NULL,
    derived_by        TEXT    CHECK (derived_by IS NULL OR length(derived_by) BETWEEN 1 AND 100),
    reviewed_by       TEXT,
    reviewed_at_ms    INTEGER,
    valid_from_ms     INTEGER,
    valid_to_ms       INTEGER,
    created_at_ms     INTEGER NOT NULL,
    privacy_class     TEXT    NOT NULL CHECK (privacy_class IN ('normal', 'private', 'local_only', 'secret')),
    deletion_unit_id  TEXT,
    corrects          TEXT    REFERENCES rel_new (rel_id)
        CHECK (corrects IS NULL OR (origin = 'human' AND corrects <> rel_id)),
    FOREIGN KEY (from_concept_id, space_id) REFERENCES concept (concept_id, space_id),
    FOREIGN KEY (from_claim_id, space_id)   REFERENCES claim (claim_id, space_id),
    FOREIGN KEY (to_concept_id, space_id)   REFERENCES concept (concept_id, space_id),
    FOREIGN KEY (to_claim_id, space_id)     REFERENCES claim (claim_id, space_id),
    CHECK ((from_concept_id IS NOT NULL) + (from_claim_id IS NOT NULL)
         + (from_span_id IS NOT NULL) + (from_source_id IS NOT NULL) = 1),
    CHECK ((to_concept_id IS NOT NULL) + (to_claim_id IS NOT NULL)
         + (to_span_id IS NOT NULL) + (to_source_id IS NOT NULL) = 1),
    CHECK (from_concept_id IS NULL OR from_concept_id IS NOT to_concept_id),
    CHECK (from_claim_id IS NULL OR from_claim_id IS NOT to_claim_id),
    CHECK ((origin = 'derived') = (derived_by IS NOT NULL)),
    CHECK (origin <> 'human' OR status <> 'proposed'),
    CHECK (origin = 'human' OR status = 'proposed' OR reviewed_by IS NOT NULL),
    CHECK (status <> 'proposed' OR reviewed_by IS NULL),
    CHECK ((reviewed_by IS NULL) = (reviewed_at_ms IS NULL)),
    CHECK (valid_from_ms IS NULL OR valid_to_ms IS NULL OR valid_from_ms <= valid_to_ms),
    CHECK (rel_type <> 'supersedes'
           OR (from_claim_id IS NOT NULL AND to_claim_id IS NOT NULL)),
    CHECK (rel_type NOT IN ('supports', 'contradicts', 'qualifies')
           OR (from_concept_id IS NULL AND to_claim_id IS NOT NULL)),
    CHECK ((from_span_id IS NULL AND from_source_id IS NULL)
           OR rel_type IN ('supports', 'contradicts', 'qualifies')),
    CHECK ((to_span_id IS NOT NULL OR to_source_id IS NOT NULL)
           = (rel_type IN ('cites', 'derived_from')))
) STRICT;
INSERT INTO rel_new (rel_id, space_id, rel_type, from_concept_id, from_claim_id, to_concept_id,
        to_claim_id, strength_permille, origin, status, asserted_by, created_by, derived_by,
        reviewed_by, reviewed_at_ms, valid_from_ms, valid_to_ms, created_at_ms, privacy_class,
        deletion_unit_id, corrects)
    SELECT rel_id, space_id, rel_type, from_concept_id, from_claim_id, to_concept_id,
        to_claim_id, strength_permille, origin, status, asserted_by, created_by, derived_by,
        reviewed_by, reviewed_at_ms, valid_from_ms, valid_to_ms, created_at_ms, privacy_class,
        deletion_unit_id, corrects FROM rel;
DROP TABLE rel;
ALTER TABLE rel_new RENAME TO rel;
CREATE UNIQUE INDEX rel_one_edge ON rel (
    space_id, rel_type,
    COALESCE(from_concept_id, from_claim_id, from_span_id, from_source_id),
    COALESCE(to_concept_id, to_claim_id, to_span_id, to_source_id)) WHERE corrects IS NULL;
CREATE UNIQUE INDEX rel_one_correction ON rel (corrects) WHERE corrects IS NOT NULL;
CREATE INDEX rel_from_claim   ON rel (space_id, from_claim_id, rel_type)   WHERE from_claim_id IS NOT NULL;
CREATE INDEX rel_to_claim     ON rel (space_id, to_claim_id, rel_type)     WHERE to_claim_id IS NOT NULL;
CREATE INDEX rel_from_concept ON rel (space_id, from_concept_id, rel_type) WHERE from_concept_id IS NOT NULL;
CREATE INDEX rel_to_concept   ON rel (space_id, to_concept_id, rel_type)   WHERE to_concept_id IS NOT NULL;
CREATE INDEX rel_from_span    ON rel (space_id, from_span_id)   WHERE from_span_id IS NOT NULL;
CREATE INDEX rel_to_span      ON rel (space_id, to_span_id)     WHERE to_span_id IS NOT NULL;
CREATE INDEX rel_from_source  ON rel (space_id, from_source_id) WHERE from_source_id IS NOT NULL;
CREATE INDEX rel_to_source    ON rel (space_id, to_source_id)   WHERE to_source_id IS NOT NULL;
CREATE INDEX rel_derived_unreviewed ON rel (space_id, derived_by) WHERE origin = 'derived' AND status = 'proposed';
CREATE TRIGGER rel_edge_immutable BEFORE UPDATE ON rel
    WHEN NEW.rel_id IS NOT OLD.rel_id
      OR NEW.space_id IS NOT OLD.space_id
      OR NEW.rel_type IS NOT OLD.rel_type
      OR NEW.from_concept_id IS NOT OLD.from_concept_id
      OR NEW.from_claim_id IS NOT OLD.from_claim_id
      OR NEW.from_span_id IS NOT OLD.from_span_id
      OR NEW.from_source_id IS NOT OLD.from_source_id
      OR NEW.to_concept_id IS NOT OLD.to_concept_id
      OR NEW.to_claim_id IS NOT OLD.to_claim_id
      OR NEW.to_span_id IS NOT OLD.to_span_id
      OR NEW.to_source_id IS NOT OLD.to_source_id
      OR NEW.strength_permille IS NOT OLD.strength_permille
      OR NEW.origin IS NOT OLD.origin
      OR NEW.asserted_by IS NOT OLD.asserted_by
      OR NEW.created_by IS NOT OLD.created_by
      OR NEW.derived_by IS NOT OLD.derived_by
      OR NEW.valid_from_ms IS NOT OLD.valid_from_ms
      OR NEW.valid_to_ms IS NOT OLD.valid_to_ms
      OR NEW.created_at_ms IS NOT OLD.created_at_ms
      OR NEW.privacy_class IS NOT OLD.privacy_class
      OR NEW.deletion_unit_id IS NOT OLD.deletion_unit_id
    BEGIN SELECT RAISE(ABORT, 'a relation never changes; only its review can be set'); END;
CREATE TRIGGER rel_review_kept BEFORE UPDATE ON rel
    WHEN OLD.reviewed_by IS NOT NULL AND NEW.reviewed_by IS NULL
    BEGIN SELECT RAISE(ABORT, 'a review can be changed, not erased'); END;
CREATE TRIGGER rel_corrects_immutable BEFORE UPDATE ON rel
    WHEN NEW.corrects IS NOT OLD.corrects
    BEGIN SELECT RAISE(ABORT, 'what a relation corrects never changes'); END;
CREATE TRIGGER rel_correction_valid BEFORE INSERT ON rel
    WHEN NEW.corrects IS NOT NULL AND NOT EXISTS (SELECT 1 FROM rel
        WHERE rel_id = NEW.corrects AND space_id = NEW.space_id AND rel_type = NEW.rel_type
          AND from_concept_id IS NEW.from_concept_id AND from_claim_id IS NEW.from_claim_id
          AND from_span_id IS NEW.from_span_id AND from_source_id IS NEW.from_source_id
          AND to_concept_id IS NEW.to_concept_id AND to_claim_id IS NEW.to_claim_id
          AND to_span_id IS NEW.to_span_id AND to_source_id IS NEW.to_source_id
          AND status = 'rejected')
    BEGIN SELECT RAISE(ABORT, 'a correction needs a rejected relation of the same edge'); END;
CREATE TRIGGER rel_corrected_stays_rejected BEFORE UPDATE ON rel
    WHEN NEW.status <> 'rejected' AND EXISTS (SELECT 1 FROM rel WHERE corrects = OLD.rel_id)
    BEGIN SELECT RAISE(ABORT, 'a corrected relation stays rejected'); END;
-- One edge once; a mutual relation (RelationType::is_mutual) is the same edge
-- in either direction. The COALESCE terms match rel_one_edge, so it is used.
CREATE TRIGGER rel_no_replace BEFORE INSERT ON rel
    WHEN EXISTS (SELECT 1 FROM rel WHERE rel_id = NEW.rel_id)
      OR (NEW.corrects IS NOT NULL AND EXISTS (SELECT 1 FROM rel WHERE corrects = NEW.corrects))
      OR (NEW.corrects IS NULL AND EXISTS (SELECT 1 FROM rel
          WHERE corrects IS NULL AND space_id = NEW.space_id AND rel_type = NEW.rel_type
          AND COALESCE(from_concept_id, from_claim_id, from_span_id, from_source_id)
            = COALESCE(NEW.from_concept_id, NEW.from_claim_id, NEW.from_span_id, NEW.from_source_id)
          AND COALESCE(to_concept_id, to_claim_id, to_span_id, to_source_id)
            = COALESCE(NEW.to_concept_id, NEW.to_claim_id, NEW.to_span_id, NEW.to_source_id)))
      OR (NEW.corrects IS NULL AND NEW.rel_type IN ('contradicts', 'related_to') AND EXISTS (SELECT 1 FROM rel
          WHERE corrects IS NULL AND space_id = NEW.space_id AND rel_type = NEW.rel_type
          AND COALESCE(from_concept_id, from_claim_id, from_span_id, from_source_id)
            = COALESCE(NEW.to_concept_id, NEW.to_claim_id, NEW.to_span_id, NEW.to_source_id)
          AND COALESCE(to_concept_id, to_claim_id, to_span_id, to_source_id)
            = COALESCE(NEW.from_concept_id, NEW.from_claim_id, NEW.from_span_id, NEW.from_source_id)))
    BEGIN SELECT RAISE(ABORT, 'this relation already exists'); END;
",
    }, Migration {
        version: 5,
        name: "grants, which nothing honors yet",
        // Its trigger on `grant_object` names `concept`, `claim` and `rel`:
        // whoever rebuilds one of those must drop and create it again.
        sql: grants::TABLES,
    }],
};
