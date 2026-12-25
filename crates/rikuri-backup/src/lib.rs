//! Backups of a Rikuri home, and the record of what was forgotten that
//! outlives every one of them (Stage Plan S01.10, S01.11; ADR 0014).
//!
//! A backup folder holds any number of backups, each complete in itself, and
//! one record, shared by all, of every deletion unit ever forgotten. A
//! backup made before a forget still holds what was forgotten; the record is
//! what keeps a restore from bringing it back. Everything but the file names
//! is encrypted with a key made from the master key.

mod disk;
mod error;
mod folder;
mod known;
mod saved;

pub use disk::Step;
pub use error::BackupError;
pub use folder::{BackupFolder, Forgotten, Heard, NewBackup, OtherFolder, RECORD, Trusted};
pub use known::{
    KnownFolder, MIGRATIONS, Origin, drop_folder, folders, forgotten_elsewhere, found_at,
    know_folder, origin, remember_forgotten, remember_unheard, set_origin, set_saved, set_told,
    unheard,
};
pub use saved::{Backup, ContentFile, Each, MANIFEST, Manifest, PART_BYTES};
