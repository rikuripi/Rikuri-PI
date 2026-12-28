//! S01.16: the `VectorIndex` contract suite tells a good index from bad ones.
//!
//! No backend is chosen, so the suite is tried on an exact index that lives
//! only here, and on the same index with one defect planted at a time.

mod vector_contract;

use std::fs;
use std::path::{Path, PathBuf};

use rikuri_domain::{DeletionUnitId, PrivacyClass, SpaceId};
use rikuri_knowledge::SpaceScope;
use rikuri_search::{
    Generation, Item, Metric, Modality, VectorError, VectorHit, VectorIndex, VectorRecord,
};
use vector_contract::{RULES, broken_rules};

/// What can be wrong with an index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Defect {
    /// The nearest of everybody are chosen, and then those of the scope.
    FiltersAfterwards,
    /// A distance is told as a share of the largest there is, of anybody.
    ScalesByEverybody,
    ReturnsOneTooFew,
    ForgetsTheSpan,
    ComparesOtherModels,
    TakesAnyDimension,
    TakesNoNumbers,
    StoresHalfABatch,
    AlwaysCosine,
    SearchesWhatIsBeingBuilt,
    KeepsTheOldGeneration,
    KeepsAStoppedBuild,
    AddsInsteadOfReplacing,
    AnswersInAnotherOrderEachTime,
    ForgetsOnlyWhatIsSearched,
    ForgetsUntilTheRestart,
    ForgetsOneOfAUnit,
    HidesInsteadOfErasing,
    TakesSecret,
    MixesTextAndImages,
    AnswersNothingWithoutAnIndex,
    AlwaysCurrent,
    TakesDamageForEmpty,
}

/// Each defect and a rule that must notice it.
const PLANTED: &[(Defect, &str)] = &[
    (Defect::FiltersAfterwards, "1 only its own space"),
    (Defect::ScalesByEverybody, "1 others change nothing"),
    (Defect::ReturnsOneTooFew, "1 k beyond the space"),
    (Defect::ForgetsTheSpan, "2 what it was made from"),
    (Defect::ComparesOtherModels, "2 one model"),
    (Defect::TakesAnyDimension, "2 one model"),
    (Defect::TakesNoNumbers, "2 one model"),
    (Defect::StoresHalfABatch, "6 never Secret"),
    (Defect::AlwaysCosine, "2 the metric"),
    (
        Defect::SearchesWhatIsBeingBuilt,
        "2 a new generation swaps in",
    ),
    (
        Defect::KeepsTheOldGeneration,
        "4 no byte of an old generation",
    ),
    (Defect::KeepsAStoppedBuild, "2 an interrupted build"),
    (
        Defect::AddsInsteadOfReplacing,
        "2 a record replaces its own",
    ),
    (Defect::AnswersInAnotherOrderEachTime, "3 built again"),
    (Defect::ForgetsOnlyWhatIsSearched, "4 forgotten at once"),
    (Defect::ForgetsUntilTheRestart, "4 forgotten at once"),
    (Defect::ForgetsOneOfAUnit, "4 forgotten at once"),
    (Defect::HidesInsteadOfErasing, "4 no byte stays"),
    (Defect::TakesSecret, "6 never Secret"),
    (Defect::MixesTextAndImages, "8 text is not image"),
    (
        Defect::AnswersNothingWithoutAnIndex,
        "10 no index is no answer",
    ),
    (Defect::AlwaysCurrent, "10 stale says so"),
    (Defect::TakesDamageForEmpty, "10 damage is seen"),
];

#[derive(Clone)]
struct Kept {
    made: Generation,
    /// The canonical state it was promoted with.
    promoted: Option<u64>,
    records: Vec<VectorRecord>,
}

/// Compares every vector. One file holds everything, written whole.
struct Exact {
    file: PathBuf,
    kept: Vec<Kept>,
    hidden: Vec<DeletionUnitId>,
    defect: Option<Defect>,
}

fn unavailable(why: impl ToString) -> VectorError {
    VectorError::Unavailable(why.to_string())
}

fn refuse<T>(why: &str) -> Result<T, VectorError> {
    Err(VectorError::Refused(why.into()))
}

impl Exact {
    fn open(dir: &Path, defect: Option<Defect>) -> Result<Exact, VectorError> {
        let mut index = Exact {
            file: dir.join("vectors"),
            kept: vec![],
            hidden: vec![],
            defect,
        };
        if index.file.exists() {
            match index.load() {
                Err(_) if defect == Some(Defect::TakesDamageForEmpty) => {
                    for kept in &mut index.kept {
                        kept.records.clear();
                    }
                    // As if the generation had been there with nothing in it.
                    index.defect = Some(Defect::AnswersNothingWithoutAnIndex);
                }
                other => other?,
            }
        }
        Ok(index)
    }

    fn is(&self, defect: Defect) -> bool {
        self.defect == Some(defect)
    }

    /// One line for each generation and record, and one that ends the file.
    fn save(&self) -> Result<(), VectorError> {
        let mut out: Vec<u8> = vec![];
        for kept in &self.kept {
            let g = &kept.made;
            let line = format!(
                "G\t{}\t{:?}\t{}\t{}\t{}\t{:?}\t{}\n",
                g.space_id,
                g.modality,
                g.model,
                g.model_version,
                g.dimension,
                g.metric,
                kept.promoted.map(|s| s.to_string()).unwrap_or_default()
            );
            out.extend(line.bytes());
            for r in &kept.records {
                let id = match r.item {
                    Item::Message(id) => id.to_string(),
                    Item::Content(id) => id.to_string(),
                    _ => return refuse("an item this test does not use"),
                };
                let line = format!(
                    "R\t{id}\t{}\t{}\t{}\t",
                    r.span.map(|s| s.to_string()).unwrap_or_default(),
                    r.privacy_class.as_str(),
                    r.deletion_unit_id
                        .map(|u| u.to_string())
                        .unwrap_or_default(),
                );
                out.extend(line.bytes());
                out.extend(r.vector.iter().flat_map(|x| x.to_le_bytes()));
                out.push(b'\n');
            }
        }
        out.extend(b"END\n");
        fs::write(&self.file, out).map_err(unavailable)
    }

    fn load(&mut self) -> Result<(), VectorError> {
        let bytes = fs::read(&self.file).map_err(unavailable)?;
        let mut rest = bytes.as_slice();
        loop {
            if rest == b"END\n" {
                return Ok(());
            }
            let kind = field(&mut rest)?;
            if kind == "G" {
                let space_id = field(&mut rest)?.parse().map_err(unavailable)?;
                let modality = match field(&mut rest)?.as_str() {
                    "Text" => Modality::Text,
                    "Image" => Modality::Image,
                    _ => return Err(unavailable("modality")),
                };
                let (model, model_version) = (field(&mut rest)?, field(&mut rest)?);
                let dimension = field(&mut rest)?.parse().map_err(unavailable)?;
                let metric = match field(&mut rest)?.as_str() {
                    "Cosine" => Metric::Cosine,
                    "Dot" => Metric::Dot,
                    "Euclidean" => Metric::Euclidean,
                    _ => return Err(unavailable("metric")),
                };
                let state = field(&mut rest)?;
                let promoted = match state.as_str() {
                    "" => None,
                    s => Some(s.parse().map_err(unavailable)?),
                };
                self.kept.push(Kept {
                    made: Generation {
                        space_id,
                        modality,
                        model,
                        model_version,
                        dimension,
                        metric,
                    },
                    promoted,
                    records: vec![],
                });
            } else if kind == "R" {
                let id = field(&mut rest)?;
                let item = match id.parse() {
                    Ok(id) => Item::Message(id),
                    Err(_) => Item::Content(id.parse().map_err(unavailable)?),
                };
                let optional = |s: String| (!s.is_empty()).then_some(s);
                let span = optional(field(&mut rest)?)
                    .map(|s| s.parse())
                    .transpose()
                    .map_err(unavailable)?;
                let privacy_class = match field(&mut rest)?.as_str() {
                    "private" => PrivacyClass::Private,
                    "secret" => PrivacyClass::Secret,
                    _ => PrivacyClass::Normal,
                };
                let deletion_unit_id = optional(field(&mut rest)?)
                    .map(|s| s.parse())
                    .transpose()
                    .map_err(unavailable)?;
                let kept = self.kept.last_mut().ok_or_else(|| unavailable("order"))?;
                let length = kept.made.dimension * 4;
                let (vector, after) = rest
                    .split_at_checked(length)
                    .ok_or_else(|| unavailable("cut short"))?;
                rest = after
                    .strip_prefix(b"\n")
                    .ok_or_else(|| unavailable("line"))?;
                kept.records.push(VectorRecord {
                    item,
                    span,
                    privacy_class,
                    deletion_unit_id,
                    vector: vector
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|b| f32::from_le_bytes(*b))
                        .collect(),
                });
            } else {
                return Err(unavailable("damaged"));
            }
        }
    }
}

/// Takes the text up to the next tab or line end.
fn field(rest: &mut &[u8]) -> Result<String, VectorError> {
    let end = rest
        .iter()
        .position(|b| matches!(b, b'\t' | b'\n'))
        .ok_or_else(|| unavailable("cut short"))?;
    let text = std::str::from_utf8(&rest[..end]).map_err(unavailable)?;
    let text = text.to_owned();
    *rest = &rest[end + 1..];
    Ok(text)
}

fn distance(metric: Metric, a: &[f32], b: &[f32]) -> f32 {
    let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
    match metric {
        Metric::Cosine => 1.0 - dot(a, b) / (dot(a, a).sqrt() * dot(b, b).sqrt()),
        Metric::Dot => -dot(a, b),
        Metric::Euclidean => a.iter().zip(b).map(|(x, y)| (x - y) * (x - y)).sum::<f32>(),
    }
}

impl VectorIndex for Exact {
    fn begin(&mut self, generation: &Generation) -> Result<(), VectorError> {
        if !self.is(Defect::KeepsAStoppedBuild) {
            self.kept
                .retain(|k| k.promoted.is_some() || k.made != *generation);
        }
        let there = |k: &Kept| k.promoted.is_none() && k.made == *generation;
        if !self.kept.iter().any(there) {
            self.kept.push(Kept {
                made: generation.clone(),
                promoted: None,
                records: vec![],
            });
        }
        self.save()
    }

    fn insert(
        &mut self,
        generation: &Generation,
        records: &[VectorRecord],
    ) -> Result<(), VectorError> {
        let secret = !self.is(Defect::TakesSecret);
        let dimension = !self.is(Defect::TakesAnyDimension);
        let finite = !self.is(Defect::TakesNoNumbers);
        let bad = |r: &VectorRecord| {
            (secret && r.privacy_class == PrivacyClass::Secret)
                || (dimension && r.vector.len() != generation.dimension)
                || (finite && r.vector.iter().any(|x| !x.is_finite()))
        };
        let good = records.iter().position(bad).unwrap_or(records.len());
        if good < records.len() && !self.is(Defect::StoresHalfABatch) {
            return refuse("a record");
        }
        let replaces = !self.is(Defect::AddsInsteadOfReplacing);
        // The one being built, or else the one that is searched.
        let of = |k: &&mut Kept| k.made == *generation;
        let mut found: Vec<_> = self.kept.iter_mut().filter(of).collect();
        found.sort_by_key(|k| k.promoted.is_some());
        let Some(kept) = found.into_iter().next() else {
            return refuse("no such generation");
        };
        for r in &records[..good] {
            if replaces {
                kept.records
                    .retain(|old| (old.item, old.span) != (r.item, r.span));
            }
            kept.records.push(r.clone());
        }
        self.save()?;
        if good < records.len() {
            return refuse("a record");
        }
        Ok(())
    }

    fn promote(&mut self, generation: &Generation, state: u64) -> Result<(), VectorError> {
        let there = |k: &Kept| k.promoted.is_none() && k.made == *generation;
        if !self.kept.iter().any(there) {
            return refuse("no such generation");
        }
        if self.is(Defect::KeepsTheOldGeneration) {
            // Out of the way of every search, and still in the file.
            for k in &mut self.kept {
                if k.promoted.is_some()
                    && (k.made.space_id, k.made.modality)
                        == (generation.space_id, generation.modality)
                {
                    k.promoted = None;
                    k.made.model = "old".into();
                }
            }
        }
        self.kept.retain(|k| {
            k.promoted.is_none()
                || (k.made.space_id, k.made.modality) != (generation.space_id, generation.modality)
        });
        for k in &mut self.kept {
            if there(k) {
                k.promoted = Some(state);
            }
        }
        self.save()
    }

    fn is_current(&self, space: SpaceId, modality: Modality, state: u64) -> bool {
        self.kept.iter().any(|k| {
            (k.made.space_id, k.made.modality) == (space, modality)
                && (k.promoted == Some(state)
                    || (k.promoted.is_some() && self.is(Defect::AlwaysCurrent)))
        })
    }

    fn search(
        &self,
        scope: &SpaceScope,
        modality: Modality,
        model: (&str, &str),
        vector: &[f32],
        k: usize,
    ) -> Result<Vec<VectorHit>, VectorError> {
        let early = self.is(Defect::SearchesWhatIsBeingBuilt);
        let mixed = self.is(Defect::MixesTextAndImages);
        let searched = |kept: &&Kept| {
            (kept.promoted.is_some() || early) && (kept.made.modality == modality || mixed)
        };
        let inside = |kept: &Kept| scope.contains(kept.made.space_id);
        for space in scope.spaces() {
            let mut own = self.kept.iter().filter(searched);
            let Some(kept) = own.find(|k| k.made.space_id == space) else {
                if self.is(Defect::AnswersNothingWithoutAnIndex) {
                    return Ok(vec![]);
                }
                return Err(unavailable("not built"));
            };
            let made = (kept.made.model.as_str(), kept.made.model_version.as_str());
            if made != model && !self.is(Defect::ComparesOtherModels) && !early {
                return refuse("another model");
            }
            if kept.made.dimension != vector.len() {
                return refuse("another dimension");
            }
        }
        let everybody = self.is(Defect::FiltersAfterwards) || self.is(Defect::ScalesByEverybody);
        let mut hits: Vec<(bool, VectorHit)> = vec![];
        for kept in self.kept.iter().filter(searched) {
            if !everybody && !inside(kept) {
                continue;
            }
            let metric = match self.is(Defect::AlwaysCosine) {
                true => Metric::Cosine,
                false => kept.made.metric,
            };
            for r in &kept.records {
                if r.deletion_unit_id.is_some_and(|u| self.hidden.contains(&u)) {
                    continue;
                }
                let hit = VectorHit {
                    item: r.item,
                    span: r.span.filter(|_| !self.is(Defect::ForgetsTheSpan)),
                    distance: distance(metric, &r.vector, vector),
                };
                hits.push((inside(kept), hit));
            }
        }
        hits.sort_by(|(_, a), (_, b)| {
            (a.distance.total_cmp(&b.distance)).then_with(|| a.item.cmp(&b.item))
        });
        if self.is(Defect::FiltersAfterwards) {
            hits.truncate(k);
        }
        if self.is(Defect::ScalesByEverybody) {
            let largest = hits.last().map_or(1.0, |(_, h)| h.distance);
            for (_, h) in &mut hits {
                h.distance /= largest;
            }
        }
        hits.retain(|(own, _)| *own);
        hits.truncate(k);
        if self.is(Defect::ReturnsOneTooFew) && hits.len() < k {
            hits.pop();
        }
        if self.is(Defect::AnswersInAnotherOrderEachTime) && hits.len() > 1 {
            static TIMES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            // Ten queries for each index: the second index begins elsewhere.
            let turn = TIMES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) / 10;
            let length = hits.len();
            hits.rotate_left(turn % length);
        }
        Ok(hits.into_iter().map(|(_, h)| h).collect())
    }

    fn forget(&mut self, unit: DeletionUnitId) -> Result<(), VectorError> {
        if self.is(Defect::HidesInsteadOfErasing) || self.is(Defect::ForgetsUntilTheRestart) {
            self.hidden.push(unit);
            return Ok(());
        }
        let only_searched = self.is(Defect::ForgetsOnlyWhatIsSearched);
        let only_one = self.is(Defect::ForgetsOneOfAUnit);
        for kept in &mut self.kept {
            if only_searched && kept.promoted.is_none() {
                continue;
            }
            if only_one {
                let first = |r: &VectorRecord| r.deletion_unit_id == Some(unit);
                if let Some(at) = kept.records.iter().position(first) {
                    kept.records.remove(at);
                }
                continue;
            }
            kept.records.retain(|r| r.deletion_unit_id != Some(unit));
        }
        self.save()
    }

    fn purge(&mut self) -> Result<(), VectorError> {
        Ok(())
    }
}

#[test]
fn an_exact_index_keeps_every_rule() {
    let broken = broken_rules(&|dir| Ok(Box::new(Exact::open(dir, None)?)));
    assert_eq!(broken, []);
}

/// Without this, a rule that never fails would look like a rule that is kept.
#[test]
fn each_planted_defect_is_noticed_by_its_rule() {
    for (defect, name) in PLANTED {
        let rule = RULES.iter().find(|(n, _)| n == name).map(|(_, rule)| rule);
        let kept = rule.map(|rule| rule(&|dir| Ok(Box::new(Exact::open(dir, Some(*defect))?))));
        assert!(
            matches!(kept, Some(Err(_))),
            "{defect:?} was not noticed by \"{name}\": {kept:?}"
        );
    }
}

/// And each rule notices at least one of them.
#[test]
fn each_rule_has_a_defect() {
    for (rule, _) in RULES {
        assert!(
            PLANTED.iter().any(|(_, by)| by == rule),
            "no planted defect shows that \"{rule}\" can fail"
        );
    }
}
