//! What both candidates need alike: which generations there are, which one is
//! searched, and one store of vectors for each (ADR 0018 rules 1, 2, 7, 10).
//! A generation holds one space, so no search can meet another space's.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use rikuri_domain::{DeletionUnitId, PrivacyClass, SpaceId};
use rikuri_knowledge::SpaceScope;
use rikuri_search::{
    Generation, Metric, Modality, VectorError, VectorHit, VectorIndex, VectorRecord,
};

pub fn unavailable(why: impl ToString) -> VectorError {
    VectorError::Unavailable(why.to_string())
}

pub fn refused<T>(why: impl Into<String>) -> Result<T, VectorError> {
    Err(VectorError::Refused(why.into()))
}

/// The vectors of one generation, in one folder.
pub trait Store: Sized {
    fn metrics() -> &'static [Metric];
    fn create(dir: &Path, dimension: usize, metric: Metric) -> Result<Self, VectorError>;
    fn open(dir: &Path, dimension: usize, metric: Metric) -> Result<Self, VectorError>;
    /// `new` says that none of the records is there yet.
    fn insert(&mut self, records: &[VectorRecord], new: bool) -> Result<(), VectorError>;
    /// Called once, when the generation is complete.
    fn finish(&mut self) -> Result<(), VectorError>;
    fn search(&self, vector: &[f32], k: usize) -> Result<Vec<VectorHit>, VectorError>;
    fn forget(&mut self, unit: DeletionUnitId) -> Result<(), VectorError>;
    fn purge(&mut self) -> Result<(), VectorError>;
}

struct Kept<S> {
    number: u64,
    made: Generation,
    promoted: Option<u64>,
    store: S,
    /// The records of a build of this process, to tell new ones; `None` if
    /// it was opened again.
    seen: Option<HashSet<(rikuri_search::Item, Option<rikuri_domain::SourceSpanId>)>>,
}

pub struct Generational<S> {
    dir: PathBuf,
    kept: Vec<Kept<S>>,
}

impl<S: Store> Generational<S> {
    pub fn open(dir: &Path) -> Result<Self, VectorError> {
        let mut index = Generational { dir: dir.into(), kept: vec![] };
        let catalog = dir.join("catalog");
        if catalog.exists() {
            let text = fs::read_to_string(&catalog).map_err(unavailable)?;
            let lines = text.strip_suffix("end\n").ok_or_else(|| unavailable("catalog damaged"))?;
            for line in lines.lines() {
                let (number, made, promoted) =
                    parse(line).ok_or_else(|| unavailable("catalog damaged"))?;
                let store = S::open(&index.folder(number), made.dimension, made.metric)?;
                index.kept.push(Kept { number, made, promoted, store, seen: None });
            }
        }
        index.sweep()?;
        Ok(index)
    }

    pub fn folder(&self, number: u64) -> PathBuf {
        self.dir.join(format!("g{number}"))
    }

    /// Writes which generations there are, all at once.
    fn save(&self) -> Result<(), VectorError> {
        let mut text = String::new();
        for k in &self.kept {
            let g = &k.made;
            text += &format!(
                "{}\t{}\t{:?}\t{}\t{}\t{}\t{:?}\t{}\n",
                k.number, g.space_id, g.modality, g.model, g.model_version, g.dimension, g.metric,
                k.promoted.map(|s| s.to_string()).unwrap_or_default()
            );
        }
        text += "end\n";
        let write = || {
            let new = self.dir.join("catalog.new");
            let mut file = fs::File::create(&new)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            fs::rename(&new, self.dir.join("catalog"))?;
            fs::File::open(&self.dir)?.sync_all()
        };
        write().map_err(unavailable)
    }

    /// Removes the folders no generation has: replaced or stopped ones.
    fn sweep(&self) -> Result<(), VectorError> {
        let mine: HashSet<_> = self.kept.iter().map(|k| self.folder(k.number)).collect();
        for entry in fs::read_dir(&self.dir).map_err(unavailable)? {
            let path = entry.map_err(unavailable)?.path();
            if path.is_dir() && !mine.contains(&path) {
                fs::remove_dir_all(path).map_err(unavailable)?;
            }
        }
        Ok(())
    }
}

fn parse(line: &str) -> Option<(u64, Generation, Option<u64>)> {
    let f: Vec<&str> = line.split('\t').collect();
    let [number, space, modality, model, version, dimension, metric, promoted] = f[..] else {
        return None;
    };
    let made = Generation {
        space_id: space.parse().ok()?,
        modality: match modality {
            "Text" => Modality::Text,
            "Image" => Modality::Image,
            _ => return None,
        },
        model: model.into(),
        model_version: version.into(),
        dimension: dimension.parse().ok()?,
        metric: match metric {
            "Cosine" => Metric::Cosine,
            "Dot" => Metric::Dot,
            "Euclidean" => Metric::Euclidean,
            _ => return None,
        },
    };
    let promoted = match promoted {
        "" => None,
        s => Some(s.parse().ok()?),
    };
    Some((number.parse().ok()?, made, promoted))
}

impl<S: Store> VectorIndex for Generational<S> {
    fn begin(&mut self, generation: &Generation) -> Result<(), VectorError> {
        if !S::metrics().contains(&generation.metric) {
            return refused(format!("no {:?} here", generation.metric));
        }
        self.kept.retain(|k| k.promoted.is_some() || k.made != *generation);
        let number = self.kept.iter().map(|k| k.number).max().unwrap_or(0) + 1;
        // Left by a build that was stopped: not in the catalog, so nobody's.
        let folder = self.folder(number);
        if folder.exists() {
            fs::remove_dir_all(&folder).map_err(unavailable)?;
        }
        fs::create_dir(&folder).map_err(unavailable)?;
        let store = S::create(&folder, generation.dimension, generation.metric)?;
        self.kept.push(Kept {
            number,
            made: generation.clone(),
            promoted: None,
            store,
            seen: Some(HashSet::new()),
        });
        self.save()?;
        self.sweep()
    }

    fn insert(&mut self, generation: &Generation, records: &[VectorRecord]) -> Result<(), VectorError> {
        for r in records {
            if r.privacy_class == PrivacyClass::Secret {
                return refused("a Secret record");
            }
            if r.vector.len() != generation.dimension || r.vector.iter().any(|x| !x.is_finite()) {
                return refused("a vector of another dimension, or not of numbers");
            }
        }
        let mut found: Vec<_> = self.kept.iter_mut().filter(|k| k.made == *generation).collect();
        found.sort_by_key(|k| k.promoted.is_some());
        let Some(kept) = found.into_iter().next() else {
            return refused("no such generation");
        };
        // The last of the same item and passage wins.
        let mut last = HashMap::new();
        for (n, r) in records.iter().enumerate() {
            last.insert((r.item, r.span), n);
        }
        let new = kept.seen.as_ref().is_some_and(|seen| last.keys().all(|key| !seen.contains(key)));
        if last.len() == records.len() {
            kept.store.insert(records, new)?;
        } else {
            let mut order: Vec<_> = last.values().copied().collect();
            order.sort_unstable();
            let one_each: Vec<_> = order.into_iter().map(|n| records[n].clone()).collect();
            kept.store.insert(&one_each, new)?;
        }
        if let Some(seen) = &mut kept.seen {
            seen.extend(last.into_keys());
        }
        Ok(())
    }

    fn promote(&mut self, generation: &Generation, state: u64) -> Result<(), VectorError> {
        let there = |k: &Kept<S>| k.promoted.is_none() && k.made == *generation;
        let Some(new) = self.kept.iter_mut().find(|k| there(k)) else {
            return refused("no such generation");
        };
        new.store.finish()?;
        self.kept.retain(|k| {
            k.promoted.is_none()
                || (k.made.space_id, k.made.modality) != (generation.space_id, generation.modality)
        });
        for k in &mut self.kept {
            if there(k) {
                k.promoted = Some(state);
            }
        }
        self.save()?;
        self.sweep()
    }

    fn is_current(&self, space: SpaceId, modality: Modality, state: u64) -> bool {
        self.kept.iter().any(|k| {
            (k.made.space_id, k.made.modality, k.promoted) == (space, modality, Some(state))
        })
    }

    fn search(&self, scope: &SpaceScope, modality: Modality, model: (&str, &str), vector: &[f32], k: usize) -> Result<Vec<VectorHit>, VectorError> {
        let mut hits = vec![];
        for space in scope.spaces() {
            let searched = |s: &&Kept<S>| {
                s.promoted.is_some() && (s.made.space_id, s.made.modality) == (space, modality)
            };
            let Some(kept) = self.kept.iter().find(searched) else {
                return Err(unavailable("nothing is built for this space"));
            };
            if (kept.made.model.as_str(), kept.made.model_version.as_str()) != model {
                return refused("another model");
            }
            if kept.made.dimension != vector.len() || vector.iter().any(|x| !x.is_finite()) {
                return refused("another dimension, or not of numbers");
            }
            if k > 0 {
                hits.extend(kept.store.search(vector, k)?);
            }
        }
        hits.sort_by(|a, b| a.distance.total_cmp(&b.distance));
        hits.truncate(k);
        Ok(hits)
    }

    fn forget(&mut self, unit: DeletionUnitId) -> Result<(), VectorError> {
        self.kept.iter_mut().try_for_each(|k| k.store.forget(unit))
    }

    fn purge(&mut self) -> Result<(), VectorError> {
        self.sweep()?;
        self.kept.iter_mut().try_for_each(|k| k.store.purge())
    }
}

/// An item as text, and back.
pub fn item_text(item: rikuri_search::Item) -> String {
    use rikuri_search::Item::*;
    match item {
        Message(id) => id.to_string(),
        Note(id) | Title(id) => format!("{}:{id}", item.kind()),
        Content(id) => id.to_string(),
        Concept(id) => id.to_string(),
        Claim(id) => id.to_string(),
        Idea(id) => id.to_string(),
        Artifact(id) => id.to_string(),
    }
}

pub fn item_from(text: &str) -> Result<rikuri_search::Item, VectorError> {
    use rikuri_search::Item;
    let (kind, id) = text.split_once(':').unwrap_or(("", text));
    let prefix = id.split('_').next().unwrap_or("");
    Ok(match (kind, prefix) {
        ("note", _) => Item::Note(id.parse().map_err(unavailable)?),
        ("title", _) => Item::Title(id.parse().map_err(unavailable)?),
        (_, "msg") => Item::Message(id.parse().map_err(unavailable)?),
        (_, "content") => Item::Content(id.parse().map_err(unavailable)?),
        (_, "concept") => Item::Concept(id.parse().map_err(unavailable)?),
        (_, "claim") => Item::Claim(id.parse().map_err(unavailable)?),
        (_, "idea") => Item::Idea(id.parse().map_err(unavailable)?),
        (_, "artifact") => Item::Artifact(id.parse().map_err(unavailable)?),
        _ => return Err(unavailable("an item that is none")),
    })
}
