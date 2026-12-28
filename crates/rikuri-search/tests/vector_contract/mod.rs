//! The contract suite of [`VectorIndex`]: what every backend must pass before
//! it may be used (ADR 0018 §1, Follow-up tests; Stage Plan S01.16).
//!
//! A backend's own test calls [`broken_rules`] with a function that opens an
//! index in a folder, and expects an empty list. `tests/vector_index.rs` runs
//! it on an exact index and on that index with defects planted.
//!
//! It judges the rules of ADR 0018 that an index can break by itself: 1, 2,
//! 3, 4, 6 (Secret), 8 and 10. It does not judge how near an approximate
//! index comes to the exact answer, nor rule 5 (encryption), 7 (where the
//! folder is) and 9 (never sent): these are for whoever calls the index, and
//! for the measurements of E7.
//!
//! Its largest index has 300 vectors. A backend that makes an approximate
//! index only from some size on must also be run with that index forced on.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use rikuri_domain::{
    ActorId, ContentId, DeletionUnitId, MessageId, PrivacyClass, SourceSpanId, SpaceId,
};
use rikuri_knowledge::{KnowledgeError, MIGRATIONS, SpaceScope, create_personal_space};
use rikuri_search::{
    Generation, Item, Metric, Modality, VectorError, VectorHit, VectorIndex, VectorRecord,
};
use rikuri_storage::Store;
use rikuri_testkit::{FixtureClock, FixtureIds, T0, T0_TIME};

/// Opens the index in a folder: a new one if it is empty, or else the one
/// that was there.
pub type Open<'a> = &'a dyn Fn(&Path) -> Result<Box<dyn VectorIndex>, VectorError>;

type Check = Result<(), Box<dyn Error>>;
type Rule = (&'static str, fn(Open<'_>) -> Check);

/// Every rule, by the name [`broken_rules`] gives it.
pub const RULES: &[Rule] = &[
    ("1 only its own space", only_its_own_space),
    ("1 others change nothing", others_change_nothing),
    ("1 k beyond the space", k_beyond_the_space),
    ("2 what it was made from", what_it_was_made_from),
    ("2 one model", one_model),
    ("2 the metric", the_metric),
    ("2 a new generation swaps in", a_new_generation_swaps_in),
    ("2 an interrupted build", an_interrupted_build),
    ("2 a record replaces its own", a_record_replaces_its_own),
    ("3 built again", built_again),
    ("4 forgotten at once", forgotten_at_once),
    ("4 no byte stays", no_byte_stays),
    (
        "4 no byte of an old generation",
        no_byte_of_an_old_generation,
    ),
    ("6 never Secret", never_secret),
    ("8 text is not image", text_is_not_image),
    ("10 no index is no answer", no_index_is_no_answer),
    ("10 stale says so", stale_says_so),
    ("10 damage is seen", damage_is_seen),
];

/// The rules this backend breaks, each with what went wrong.
pub fn broken_rules(open: Open<'_>) -> Vec<(&'static str, String)> {
    RULES
        .iter()
        .filter_map(|(name, rule)| rule(open).err().map(|e| (*name, e.to_string())))
        .collect()
}

macro_rules! ensure {
    ($holds:expr, $($said:tt)+) => {
        let holds: bool = $holds;
        if !holds {
            return Err(format!($($said)+).into());
        }
    };
}

const DIM: usize = 32;
const MODEL: (&str, &str) = ("contract-model", "1");
/// So many floats next to each other are nobody else's by chance.
const WINDOW: usize = 4;

/// Two people with a space each, and vectors that are the same every time.
struct World {
    dir: tempfile::TempDir,
    ids: FixtureIds,
    mine: SpaceScope,
    theirs: SpaceScope,
    seed: u64,
}

impl World {
    fn new() -> Result<World, Box<dyn Error>> {
        let dir = tempfile::tempdir()?;
        let ids = FixtureIds::sequential(T0);
        let store = Store::open(
            &dir.path().join("state/rikuri.db"),
            Box::new(FixtureClock::fixed(T0_TIME)),
            &[&MIGRATIONS],
        )?;
        let person = |name| {
            let owner = ActorId::generate(&ids)?;
            let scope = store.write(|tx| {
                create_personal_space(tx, &ids, T0_TIME, owner, name)?;
                SpaceScope::for_owner(tx, owner)
            });
            Ok::<_, Box<dyn Error>>(scope.map_err(|e: KnowledgeError| e.to_string())?)
        };
        let (mine, theirs) = (person("mine")?, person("theirs")?);
        fs::create_dir(dir.path().join("indexes"))?;
        Ok(World {
            dir,
            ids,
            mine,
            theirs,
            seed: 1,
        })
    }

    fn folder(&self) -> PathBuf {
        self.dir.path().join("indexes")
    }

    /// A vector of length 1 in no particular direction.
    fn vector(&mut self) -> Vec<f32> {
        let raw: Vec<f32> = (0..DIM)
            .map(|_| {
                // xorshift64*
                self.seed ^= self.seed >> 12;
                self.seed ^= self.seed << 25;
                self.seed ^= self.seed >> 27;
                let bits = self.seed.wrapping_mul(0x2545_F491_4F6C_DD1D);
                (bits >> 40) as f32 / (1u64 << 23) as f32 - 1.0
            })
            .collect();
        unit(&raw)
    }

    fn record(&mut self) -> Result<VectorRecord, Box<dyn Error>> {
        Ok(VectorRecord {
            item: Item::Message(MessageId::generate(&self.ids)?),
            span: Some(SourceSpanId::generate(&self.ids)?),
            privacy_class: PrivacyClass::Private,
            deletion_unit_id: Some(DeletionUnitId::generate(&self.ids)?),
            vector: self.vector(),
        })
    }

    fn records(&mut self, n: usize) -> Result<Vec<VectorRecord>, Box<dyn Error>> {
        (0..n).map(|_| self.record()).collect()
    }
}

fn unit(v: &[f32]) -> Vec<f32> {
    let length = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    v.iter().map(|x| x / length).collect()
}

/// `v` moved a little towards `to`: near to `v`, and not the same.
fn near(v: &[f32], to: &[f32], share: f32) -> Vec<f32> {
    let mixed: Vec<f32> = v.iter().zip(to).map(|(a, b)| a + share * b).collect();
    unit(&mixed)
}

fn space(scope: &SpaceScope) -> Result<SpaceId, Box<dyn Error>> {
    Ok(scope.spaces().next().ok_or("the scope has no space")?)
}

fn generation(space_id: SpaceId, modality: Modality) -> Generation {
    Generation {
        space_id,
        modality,
        model: MODEL.0.into(),
        model_version: MODEL.1.into(),
        dimension: DIM,
        metric: Metric::Cosine,
    }
}

/// Builds and promotes one generation of text.
fn build(index: &mut dyn VectorIndex, scope: &SpaceScope, records: &[VectorRecord]) -> Check {
    let made = generation(space(scope)?, Modality::Text);
    index.begin(&made)?;
    index.insert(&made, records)?;
    Ok(index.promote(&made, 1)?)
}

fn search(
    index: &dyn VectorIndex,
    scope: &SpaceScope,
    vector: &[f32],
    k: usize,
) -> Result<Vec<VectorHit>, VectorError> {
    index.search(scope, Modality::Text, MODEL, vector, k)
}

fn items(hits: &[VectorHit]) -> Vec<Item> {
    hits.iter().map(|h| h.item).collect()
}

fn sorted(mut items: Vec<Item>) -> Vec<Item> {
    items.sort();
    items
}

fn all_items(records: &[VectorRecord]) -> Vec<Item> {
    sorted(records.iter().map(|r| r.item).collect())
}

// ---- 1: the scope applies inside the index ----

/// Everything of the other space is nearer, and still only my own is found,
/// and as much of it as was asked for.
fn only_its_own_space(open: Open<'_>) -> Check {
    let mut w = World::new()?;
    let mut index = open(&w.folder())?;
    let query = w.vector();
    let mine = w.records(20)?;
    let mut theirs = w.records(200)?;
    for r in &mut theirs {
        r.vector = near(&query, &r.vector, 0.01);
    }
    build(index.as_mut(), &w.mine, &mine)?;
    build(index.as_mut(), &w.theirs, &theirs)?;
    let hits = search(index.as_ref(), &w.mine, &query, 10)?;
    let own = all_items(&mine);
    ensure!(
        hits.iter().all(|h| own.binary_search(&h.item).is_ok()),
        "a search in one space found something of another"
    );
    ensure!(hits.len() == 10, "10 were asked for, {} came", hits.len());
    let hits = search(index.as_ref(), &w.theirs, &query, 10)?;
    ensure!(hits.len() == 10, "the other space gave {}", hits.len());
    Ok(())
}

/// The answer is the same, to the last bit of a distance, whether another
/// space is there or not; also when the other one forgets.
fn others_change_nothing(open: Open<'_>) -> Check {
    let mut w = World::new()?;
    let mut index = open(&w.folder())?;
    let query = w.vector();
    let mine = w.records(50)?;
    let mut theirs = w.records(300)?;
    for r in theirs.iter_mut().take(100) {
        r.vector = near(&query, &r.vector, 0.01);
    }
    build(index.as_mut(), &w.mine, &mine)?;
    let alone = search(index.as_ref(), &w.mine, &query, 10)?;
    build(index.as_mut(), &w.theirs, &theirs)?;
    let together = search(index.as_ref(), &w.mine, &query, 10)?;
    ensure!(alone == together, "another space changed the answer");
    let unit = theirs[0].deletion_unit_id.ok_or("no unit")?;
    index.forget(unit)?;
    index.purge()?;
    let after = search(index.as_ref(), &w.mine, &query, 10)?;
    ensure!(alone == after, "another space's forget changed the answer");
    Ok(())
}

/// More than there is gives all there is, each once, nearest first; an empty
/// space gives nothing; and `k` of 0 is not an error.
fn k_beyond_the_space(open: Open<'_>) -> Check {
    let mut w = World::new()?;
    let mut index = open(&w.folder())?;
    let query = w.vector();
    let (mine, theirs) = (w.records(7)?, w.records(100)?);
    build(index.as_mut(), &w.mine, &mine)?;
    build(index.as_mut(), &w.theirs, &theirs)?;
    let hits = search(index.as_ref(), &w.mine, &query, 50)?;
    ensure!(
        sorted(items(&hits)) == all_items(&mine),
        "50 of 7 gave {} and not each of the 7 once",
        hits.len()
    );
    ensure!(
        hits.windows(2)
            .all(|two| two[0].distance <= two[1].distance),
        "the nearest was not first"
    );
    ensure!(
        search(index.as_ref(), &w.mine, &query, 0)?.is_empty(),
        "0 were asked for, some came"
    );
    build(index.as_mut(), &w.mine, &[])?;
    ensure!(
        search(index.as_ref(), &w.mine, &query, 10)?.is_empty(),
        "an empty space gave something"
    );
    Ok(())
}

// ---- 2: what a vector was made from, and by ----

/// A hit names the item and the passage; two passages of one item are two
/// vectors, and one without a passage is a third.
fn what_it_was_made_from(open: Open<'_>) -> Check {
    let mut w = World::new()?;
    let mut index = open(&w.folder())?;
    let mut records = w.records(3)?;
    let item = Item::Content(ContentId::generate(&w.ids)?);
    for r in &mut records {
        r.item = item;
    }
    records[2].span = None;
    build(index.as_mut(), &w.mine, &records)?;
    for (n, r) in records.iter().enumerate() {
        let hits = search(index.as_ref(), &w.mine, &r.vector, 3)?;
        ensure!(hits.len() == 3, "3 passages gave {} hits", hits.len());
        ensure!(
            (hits[0].item, hits[0].span) == (item, r.span),
            "vector {n} was not found as what it was made from"
        );
        ensure!(
            hits[0].distance.abs() < 1e-3,
            "a vector is {} from itself",
            hits[0].distance
        );
    }
    Ok(())
}

fn refused<T>(what: &str, answer: Result<T, VectorError>) -> Check {
    match answer {
        Err(VectorError::Refused(_)) => Ok(()),
        Err(other) => Err(format!("{what} gave another error: {other}").into()),
        Ok(_) => Err(format!("{what} was not refused").into()),
    }
}

/// A vector of another model, version or dimension is neither stored nor
/// compared, and nothing is put into a generation that was not begun.
fn one_model(open: Open<'_>) -> Check {
    let mut w = World::new()?;
    let mut index = open(&w.folder())?;
    let records = w.records(5)?;
    let query = w.vector();
    build(index.as_mut(), &w.mine, &records)?;
    for model in [("other-model", MODEL.1), (MODEL.0, "2")] {
        let answer = index.search(&w.mine, Modality::Text, model, &query, 3);
        ensure!(
            answer.is_err(),
            "a query of {model:?} was compared with vectors of {MODEL:?}"
        );
    }
    refused(
        "a query of another dimension",
        search(index.as_ref(), &w.mine, &query[1..], 3),
    )?;
    let mut next = generation(space(&w.mine)?, Modality::Text);
    next.model_version = "2".into();
    refused(
        "a generation that was not begun",
        index.insert(&next, &records),
    )?;
    refused(
        "promoting a generation that was not begun",
        index.promote(&next, 2),
    )?;
    index.begin(&next)?;
    let (good, mut bad) = (w.record()?, w.record()?);
    bad.vector.pop();
    refused(
        "a vector of another dimension",
        index.insert(&next, &[good.clone(), bad.clone()]),
    )?;
    bad.vector.push(f32::NAN);
    refused("a vector that is no number", index.insert(&next, &[bad]))?;
    index.promote(&next, 2)?;
    let hits = index.search(&w.mine, Modality::Text, (MODEL.0, "2"), &query, 3)?;
    ensure!(hits.is_empty(), "half of a refused batch was stored");
    Ok(())
}

/// Distances are those of the generation's metric. Cosine must be there; a
/// backend may refuse the others, but not take one for another.
fn the_metric(open: Open<'_>) -> Check {
    let mut w = World::new()?;
    let mut index = open(&w.folder())?;
    let axis = |x: f32, y: f32| {
        let mut v = vec![0.0; DIM];
        (v[0], v[1]) = (x, y);
        v
    };
    // From (1, 0): the first is nearest by angle, the second by length of
    // the product, the third by distance.
    let mut records = w.records(3)?;
    records[0].vector = axis(9.0, 0.0);
    records[1].vector = axis(30.0, 20.0);
    records[2].vector = axis(1.0, 0.5);
    for (nearest, metric) in [
        (0, Metric::Cosine),
        (1, Metric::Dot),
        (2, Metric::Euclidean),
    ] {
        let mut made = generation(space(&w.mine)?, Modality::Text);
        made.metric = metric;
        match index.begin(&made) {
            Err(VectorError::Refused(_)) if metric != Metric::Cosine => continue,
            other => other?,
        }
        index.insert(&made, &records)?;
        index.promote(&made, 1)?;
        let hits = search(index.as_ref(), &w.mine, &axis(1.0, 0.0), 1)?;
        ensure!(
            items(&hits) == [records[nearest].item],
            "{metric:?} did not find the nearest by {metric:?}"
        );
    }
    Ok(())
}

/// The new generation is not searched before it is promoted, the old one not
/// after, and that is so after a restart too.
fn a_new_generation_swaps_in(open: Open<'_>) -> Check {
    let mut w = World::new()?;
    let mut index = open(&w.folder())?;
    let query = w.vector();
    let (old, new) = (w.records(10)?, w.records(12)?);
    build(index.as_mut(), &w.mine, &old)?;
    let mut next = generation(space(&w.mine)?, Modality::Text);
    next.model_version = "2".into();
    index.begin(&next)?;
    index.insert(&next, &new)?;
    for restarted in [false, true] {
        if restarted {
            drop(index);
            index = open(&w.folder())?;
        }
        let hits = search(index.as_ref(), &w.mine, &query, 30)?;
        ensure!(
            sorted(items(&hits)) == all_items(&old),
            "a generation being built changed what is searched (restarted: {restarted})"
        );
        ensure!(
            index
                .search(&w.mine, Modality::Text, (MODEL.0, "2"), &query, 30)
                .is_err(),
            "a generation answered before it was promoted (restarted: {restarted})"
        );
    }
    index.begin(&next)?;
    index.insert(&next, &new)?;
    index.promote(&next, 2)?;
    for restarted in [false, true] {
        if restarted {
            drop(index);
            index = open(&w.folder())?;
        }
        let hits = index.search(&w.mine, Modality::Text, (MODEL.0, "2"), &query, 30)?;
        ensure!(
            sorted(items(&hits)) == all_items(&new),
            "the promoted generation is not what is searched (restarted: {restarted})"
        );
        ensure!(
            search(index.as_ref(), &w.mine, &query, 30).is_err(),
            "the old generation still answers (restarted: {restarted})"
        );
    }
    Ok(())
}

/// A build that was stopped is begun again from nothing.
fn an_interrupted_build(open: Open<'_>) -> Check {
    let mut w = World::new()?;
    let made = generation(space(&w.mine)?, Modality::Text);
    let (stopped, whole) = (w.records(6)?, w.records(5)?);
    let mut index = open(&w.folder())?;
    index.begin(&made)?;
    index.insert(&made, &stopped)?;
    drop(index);
    let mut index = open(&w.folder())?;
    ensure!(
        !index.is_current(made.space_id, made.modality, 1),
        "a build that was stopped says it is current"
    );
    build(index.as_mut(), &w.mine, &whole)?;
    let hits = search(index.as_ref(), &w.mine, &whole[0].vector, 30)?;
    ensure!(
        sorted(items(&hits)) == all_items(&whole),
        "a build begun again has {} of {} records",
        hits.len(),
        whole.len()
    );
    Ok(())
}

/// The same item and passage again is the new vector, not a second one; also
/// in the generation that is searched.
fn a_record_replaces_its_own(open: Open<'_>) -> Check {
    let mut w = World::new()?;
    let mut index = open(&w.folder())?;
    let mut records = w.records(5)?;
    records[1].span = None;
    build(index.as_mut(), &w.mine, &records)?;
    let made = generation(space(&w.mine)?, Modality::Text);
    for n in [0, 1] {
        let before = records[n].vector.clone();
        records[n].vector = before.iter().map(|x| -x).collect();
        index.insert(&made, &records[n..=n])?;
        let hits = search(index.as_ref(), &w.mine, &before, 30)?;
        ensure!(hits.len() == 5, "5 records gave {} hits", hits.len());
        ensure!(
            hits[4].item == records[n].item,
            "the vector before is still the one compared"
        );
    }
    Ok(())
}

// ---- 3: everything can be built again ----

/// With the folder gone, the same records give the same answers.
fn built_again(open: Open<'_>) -> Check {
    let mut w = World::new()?;
    let records = w.records(200)?;
    let queries: Vec<_> = (0..10).map(|_| w.vector()).collect();
    let mut answers = vec![];
    for _ in 0..2 {
        let mut index = open(&w.folder())?;
        build(index.as_mut(), &w.mine, &records)?;
        let found: Result<Vec<_>, _> = queries
            .iter()
            .map(|q| search(index.as_ref(), &w.mine, q, 10))
            .collect();
        answers.push(found?);
        drop(index);
        fs::remove_dir_all(w.folder())?;
        fs::create_dir(w.folder())?;
    }
    ensure!(
        answers[0] == answers[1],
        "an index built again answers otherwise"
    );
    Ok(())
}

// ---- 4: forgetting ----

/// Once forget returns, no search finds the unit: not in the generation that
/// is searched, not in the one being built, not after a restart. Everything
/// else is still found.
fn forgotten_at_once(open: Open<'_>) -> Check {
    let mut w = World::new()?;
    let mut index = open(&w.folder())?;
    let mut records = w.records(30)?;
    // One unit with several vectors, as a conversation has.
    let unit = records[0].deletion_unit_id;
    for r in &mut records[1..4] {
        r.deletion_unit_id = unit;
    }
    records[29].deletion_unit_id = None;
    build(index.as_mut(), &w.mine, &records)?;
    let mut next = generation(space(&w.mine)?, Modality::Text);
    next.model_version = "2".into();
    index.begin(&next)?;
    index.insert(&next, &records)?;
    let image = generation(space(&w.mine)?, Modality::Image);
    index.begin(&image)?;
    index.insert(&image, &records)?;
    index.promote(&image, 1)?;

    let unit = unit.ok_or("no unit")?;
    index.forget(unit)?;
    let left = all_items(&records[4..]);
    let query = records[0].vector.clone();
    for (when, restart, purge) in [
        ("at once", false, false),
        ("after a restart", true, false),
        ("after a purge", false, true),
        ("after both", true, false),
    ] {
        if restart {
            drop(index);
            index = open(&w.folder())?;
        }
        if purge {
            index.purge()?;
        }
        for modality in [Modality::Text, Modality::Image] {
            let hits = index.search(&w.mine, modality, MODEL, &query, 50)?;
            ensure!(
                sorted(items(&hits)) == left,
                "{when}, {} of {} records are found in {modality:?}",
                hits.len(),
                left.len()
            );
        }
    }
    index.promote(&next, 2)?;
    let hits = index.search(&w.mine, Modality::Text, (MODEL.0, "2"), &query, 50)?;
    ensure!(
        sorted(items(&hits)) == left,
        "what was forgotten is back with the generation that was being built"
    );
    index.forget(unit)?;
    index.purge()?;
    index.purge()?;
    Ok(())
}

/// Every file below `dir`.
pub fn files(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut found = vec![];
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            found.extend(files(&path)?);
        } else {
            found.push(path);
        }
    }
    Ok(found)
}

/// How many of the needles, all equally long, are in a file below `dir`.
fn needles_in_files(dir: &Path, needles: &[Vec<u8>]) -> std::io::Result<usize> {
    let set: std::collections::HashSet<&[u8]> = needles.iter().map(|n| n.as_slice()).collect();
    let Some(length) = needles.first().map(Vec::len) else {
        return Ok(0);
    };
    let mut found = std::collections::HashSet::new();
    for file in files(dir)? {
        for window in fs::read(file)?.windows(length) {
            if let Some(needle) = set.get(window) {
                found.insert(*needle);
            }
        }
    }
    Ok(found.len())
}

/// Every run of [`WINDOW`] floats of a vector, as they lie in memory.
fn vector_needles(vector: &[f32]) -> Vec<Vec<u8>> {
    vector
        .windows(WINDOW)
        .map(|run| run.iter().flat_map(|x| x.to_le_bytes()).collect())
        .collect()
}

/// How much of these records can be read in the files below `dir`: runs of
/// their vectors, and the IDs of their items. A backend that packs its files
/// can hide both; then this counts nothing before a forget either, and
/// proves nothing after it.
pub fn traces(dir: &Path, records: &[VectorRecord]) -> std::io::Result<(usize, usize)> {
    let vectors: Vec<_> = records
        .iter()
        .flat_map(|r| vector_needles(&r.vector))
        .collect();
    let ids: Vec<_> = records
        .iter()
        .filter_map(|r| match r.item {
            Item::Message(id) => Some(id.ulid().to_string().into_bytes()),
            _ => None,
        })
        .collect();
    Ok((
        needles_in_files(dir, &vectors)?,
        needles_in_files(dir, &ids)?,
    ))
}

/// After forget and purge, no file has a piece of the vectors or an ID.
fn no_byte_stays(open: Open<'_>) -> Check {
    let mut w = World::new()?;
    let mut index = open(&w.folder())?;
    let mut records = w.records(300)?;
    let unit = records[100].deletion_unit_id;
    for r in &mut records[100..110] {
        r.deletion_unit_id = unit;
    }
    build(index.as_mut(), &w.mine, &records)?;
    let gone = &records[100..110];
    let (vectors, ids) = traces(&w.folder(), gone)?;
    ensure!(
        vectors > 0 && ids > 0,
        "nothing can be judged: before the forget, the files show {vectors} pieces of vectors and {ids} IDs"
    );
    index.forget(unit.ok_or("no unit")?)?;
    index.purge()?;
    let (vectors, ids) = traces(&w.folder(), gone)?;
    ensure!(
        (vectors, ids) == (0, 0),
        "after the purge, the files still show {vectors} pieces of vectors and {ids} IDs"
    );
    let hits = search(index.as_ref(), &w.mine, &records[0].vector, 400)?;
    ensure!(hits.len() == 290, "290 are left, {} are found", hits.len());
    Ok(())
}

/// Nor has any file what an older generation had, or a build that was
/// stopped and begun again.
fn no_byte_of_an_old_generation(open: Open<'_>) -> Check {
    let mut w = World::new()?;
    let mut index = open(&w.folder())?;
    let (old, stopped, new) = (w.records(50)?, w.records(50)?, w.records(50)?);
    build(index.as_mut(), &w.mine, &old)?;
    let made = generation(space(&w.mine)?, Modality::Text);
    index.begin(&made)?;
    index.insert(&made, &stopped)?;
    drop(index);
    let mut index = open(&w.folder())?;
    build(index.as_mut(), &w.mine, &new)?;
    index.purge()?;
    for (what, records) in [("an old generation", &old), ("a stopped build", &stopped)] {
        let (vectors, ids) = traces(&w.folder(), records)?;
        ensure!(
            (vectors, ids) == (0, 0),
            "the files still show {vectors} pieces of vectors and {ids} IDs of {what}"
        );
    }
    let hits = search(index.as_ref(), &w.mine, &new[0].vector, 100)?;
    ensure!(
        sorted(items(&hits)) == all_items(&new),
        "the purge took more than what was old"
    );
    Ok(())
}

// ---- 6: privacy ----

/// A Secret record is refused, and with it the batch it came in.
fn never_secret(open: Open<'_>) -> Check {
    let mut w = World::new()?;
    let mut index = open(&w.folder())?;
    let made = generation(space(&w.mine)?, Modality::Text);
    let mut records = w.records(5)?;
    records[3].privacy_class = PrivacyClass::Secret;
    index.begin(&made)?;
    refused("a Secret record", index.insert(&made, &records))?;
    index.promote(&made, 1)?;
    let hits = search(index.as_ref(), &w.mine, &records[3].vector, 10)?;
    ensure!(hits.is_empty(), "part of a refused batch was stored");
    Ok(())
}

// ---- 8: more than one modality ----

/// Text and images of one space are searched apart, and promoted apart.
fn text_is_not_image(open: Open<'_>) -> Check {
    let mut w = World::new()?;
    let mut index = open(&w.folder())?;
    let query = w.vector();
    let (text, images) = (w.records(8)?, w.records(9)?);
    build(index.as_mut(), &w.mine, &text)?;
    let made = generation(space(&w.mine)?, Modality::Image);
    index.begin(&made)?;
    index.insert(&made, &images)?;
    index.promote(&made, 5)?;
    for (modality, records) in [(Modality::Text, &text), (Modality::Image, &images)] {
        let hits = index.search(&w.mine, modality, MODEL, &query, 30)?;
        ensure!(
            sorted(items(&hits)) == all_items(records),
            "a search of {modality:?} did not give exactly what is {modality:?}"
        );
    }
    let at = |m, state| index.is_current(made.space_id, m, state);
    ensure!(
        at(Modality::Text, 1) && at(Modality::Image, 5) && !at(Modality::Text, 5),
        "one modality's state was taken for the other's"
    );
    Ok(())
}

// ---- 10: visible failure ----

/// A space that has no promoted generation gives an error, so that the
/// caller says it fell back. It never gives an empty answer.
fn no_index_is_no_answer(open: Open<'_>) -> Check {
    let mut w = World::new()?;
    let mut index = open(&w.folder())?;
    let query = w.vector();
    let asked = |index: &dyn VectorIndex, when: &str| -> Check {
        ensure!(
            search(index, &w.mine, &query, 5).is_err(),
            "{when}, a search gave an answer"
        );
        ensure!(
            !index.is_current(space(&w.mine)?, Modality::Text, 0),
            "{when}, the index says it is current"
        );
        Ok(())
    };
    asked(index.as_ref(), "with nothing built")?;
    let records = [w_record(&w.ids, &query)?];
    build(index.as_mut(), &w.theirs, &records)?;
    asked(index.as_ref(), "with only another space built")?;
    index.begin(&generation(space(&w.mine)?, Modality::Text))?;
    asked(index.as_ref(), "with a build begun")
}

fn w_record(ids: &FixtureIds, vector: &[f32]) -> Result<VectorRecord, Box<dyn Error>> {
    Ok(VectorRecord {
        item: Item::Message(MessageId::generate(ids)?),
        span: None,
        privacy_class: PrivacyClass::Normal,
        deletion_unit_id: None,
        vector: vector.to_vec(),
    })
}

/// It is current for the state it was built from and for no other, also
/// after a restart.
fn stale_says_so(open: Open<'_>) -> Check {
    let mut w = World::new()?;
    let records = w.records(3)?;
    let made = generation(space(&w.mine)?, Modality::Text);
    let mut index = open(&w.folder())?;
    index.begin(&made)?;
    index.insert(&made, &records)?;
    index.promote(&made, 41)?;
    for restarted in [false, true] {
        if restarted {
            drop(index);
            index = open(&w.folder())?;
        }
        let at = |state| index.is_current(made.space_id, made.modality, state);
        ensure!(
            at(41),
            "it does not know its state (restarted: {restarted})"
        );
        ensure!(
            !at(40) && !at(42),
            "it says it is current when it is stale (restarted: {restarted})"
        );
    }
    Ok(())
}

/// With all its files overwritten or cut in half, it gives an error or the
/// right answer, never a wrong or shorter one. Smaller damage is not tried.
fn damage_is_seen(open: Open<'_>) -> Check {
    for (what, damage) in [
        ("overwritten", overwrite as fn(&Path) -> std::io::Result<()>),
        ("cut short", cut),
    ] {
        let mut w = World::new()?;
        let records = w.records(100)?;
        let query = w.vector();
        let mut index = open(&w.folder())?;
        build(index.as_mut(), &w.mine, &records)?;
        let before = search(index.as_ref(), &w.mine, &query, 10)?;
        drop(index);
        for file in files(&w.folder())? {
            damage(&file)?;
        }
        let after = open(&w.folder()).and_then(|i| search(i.as_ref(), &w.mine, &query, 10));
        if let Ok(after) = after {
            ensure!(
                after == before,
                "with its files {what}, it gave {} hits, and not those from before",
                after.len()
            );
        }
    }
    Ok(())
}

fn overwrite(file: &Path) -> std::io::Result<()> {
    let length = fs::read(file)?.len();
    fs::write(file, vec![0xA5; length])
}

fn cut(file: &Path) -> std::io::Result<()> {
    let bytes = fs::read(file)?;
    fs::write(file, &bytes[..bytes.len() / 2])
}
