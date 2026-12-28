//! The contract of a semantic index (Architecture §23.1; ADR 0018 §1).
//!
//! Declared only. No backend is chosen, nothing calls this, and full-text
//! search does not depend on it. Whether one is built is experiment E7's
//! answer (S01.16). Every backend must pass the suite in
//! `tests/vector_contract/`.
//!
//! The rules a backend must keep, by their number in ADR 0018 §1:
//!
//! 1. The scope applies inside the index: vectors are kept apart by space, or
//!    filtered before the nearest are chosen. Choosing from everybody's
//!    vectors and filtering afterwards is refused.
//! 2. Each vector says what it was made from and by ([`VectorRecord`]), and a
//!    [`Generation`] holds one model's vectors of one space and modality.
//! 3. Everything can be built again from canonical data, and doing so changes
//!    no canonical row.
//! 4. [`VectorIndex::forget`] and [`VectorIndex::purge`] remove the bytes, not
//!    only the entry.
//! 5. Files are encrypted, or inside an encrypted volume, and obey the
//!    privacy class of what they were made from.
//! 6. Local Only content is embedded only by a local model without network;
//!    Secret content never. The caller embeds, so the caller keeps this;
//!    [`VectorIndex::insert`] refuses a Secret record all the same.
//! 7. Files live in `indexes/`, never in `rikuri.db`.
//! 8. Text and images share a generation only if one model embeds both.
//! 9. Vectors are never sent to another node.
//! 10. An index that is unavailable or stale says so
//!     ([`VectorError::Unavailable`], [`VectorIndex::is_current`]), and the
//!     caller answers from full-text search and says that it did.

use rikuri_domain::{DeletionUnitId, PrivacyClass, SourceSpanId, SpaceId};
use rikuri_knowledge::SpaceScope;
use thiserror::Error;

use crate::Item;

/// What kind of thing was embedded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Modality {
    Text,
    Image,
}

/// How the distance between two vectors is measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Metric {
    Cosine,
    Dot,
    Euclidean,
}

/// The vectors of one space, modality and model (rules 2 and 8). A new model
/// makes a new generation beside the old one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Generation {
    pub space_id: SpaceId,
    pub modality: Modality,
    pub model: String,
    pub model_version: String,
    pub dimension: usize,
    pub metric: Metric,
}

/// One vector and what it was made from.
#[derive(Clone, PartialEq)]
pub struct VectorRecord {
    pub item: Item,
    /// The passage, if the item was embedded in parts.
    pub span: Option<SourceSpanId>,
    pub privacy_class: PrivacyClass,
    pub deletion_unit_id: Option<DeletionUnitId>,
    pub vector: Vec<f32>,
}

/// One result, nearest first.
#[derive(Debug, Clone, PartialEq)]
pub struct VectorHit {
    pub item: Item,
    pub span: Option<SourceSpanId>,
    pub distance: f32,
}

#[derive(Debug, Error)]
pub enum VectorError {
    /// Wrong dimension or model, a number that is not finite, a Secret
    /// record, or a generation that is not there. A refused batch leaves
    /// nothing behind.
    #[error("refused: {0}")]
    Refused(String),
    /// It cannot answer now; full-text search still can.
    #[error("the vector index is unavailable: {0}")]
    Unavailable(String),
}

/// A semantic index. See the module's rules.
pub trait VectorIndex {
    /// Starts an empty generation, which is not searched until
    /// [`VectorIndex::promote`]. Interrupted, it is started again.
    fn begin(&mut self, generation: &Generation) -> Result<(), VectorError>;

    /// Adds or replaces vectors of a generation.
    fn insert(
        &mut self,
        generation: &Generation,
        records: &[VectorRecord],
    ) -> Result<(), VectorError>;

    /// Makes a generation the one that is searched for its space and
    /// modality, all at once, and removes the one before it. `state` is the
    /// canonical state it was built from.
    fn promote(&mut self, generation: &Generation, state: u64) -> Result<(), VectorError>;

    /// Whether what is searched for this space and modality agrees with
    /// `state`.
    fn is_current(&self, space: SpaceId, modality: Modality, state: u64) -> bool;

    /// The up to `k` nearest of the scope, whatever other spaces hold. The
    /// query's vector must be of `model`, the model the promoted generation
    /// was made with. A space of the scope that has no promoted generation is
    /// an error, never an empty answer (rule 10).
    fn search(
        &self,
        scope: &SpaceScope,
        modality: Modality,
        model: (&str, &str),
        vector: &[f32],
        k: usize,
    ) -> Result<Vec<VectorHit>, VectorError>;

    /// Removes the vectors of a deletion unit from every generation. No
    /// search finds them after this returns.
    fn forget(&mut self, unit: DeletionUnitId) -> Result<(), VectorError>;

    /// Removes the bytes that [`VectorIndex::forget`] and
    /// [`VectorIndex::promote`] left behind. Safe to repeat; "erased" is said
    /// only after it succeeds.
    fn purge(&mut self) -> Result<(), VectorError>;
}
