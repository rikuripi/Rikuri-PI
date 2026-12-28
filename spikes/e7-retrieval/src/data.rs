//! Vectors: read from a file of 32-bit floats, or made up in clusters.
//! Everything is the same at every run.

use std::path::Path;

use rikuri_domain::{ActorId, DeletionUnitId, MessageId, PrivacyClass, SpaceId};
use rikuri_knowledge::{MIGRATIONS, SpaceScope, create_personal_space};
use rikuri_search::{Generation, Item, Metric, Modality, VectorRecord};
use rikuri_storage::Store;
use rikuri_testkit::{FixtureClock, FixtureIds, T0, T0_TIME};

pub const DIM: usize = 384;
pub const MODEL: (&str, &str) = ("all-MiniLM-L6-v2", "1");
/// So many vectors are forgotten together, as those of a conversation are.
pub const UNIT: usize = 100;

pub enum Vectors {
    File(Vec<f32>),
    Clusters { centers: Vec<f32>, seed: u64 },
}

/// xorshift64*, and from it numbers with a normal distribution.
struct Random(u64);
impl Random {
    fn at(seed: u64, n: u64) -> Random {
        // splitmix64, so that neighbours have nothing in common.
        let mut z = seed.wrapping_add(n.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        Random((z ^ (z >> 31)) | 1)
    }
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11) as f64 / (1u64 << 53) as f64
    }
    fn normal(&mut self) -> f32 {
        let (u, v) = (self.next().max(1e-300), self.next());
        ((-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()) as f32
    }
}

fn unit(v: &mut [f32]) {
    let length = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    v.iter_mut().for_each(|x| *x /= length);
}

impl Vectors {
    pub fn file(path: &Path) -> Vectors {
        let bytes = std::fs::read(path).expect("a file of vectors");
        Vectors::File(bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect())
    }

    /// 1,000 clusters; `seed` tells stored vectors and queries apart.
    pub fn clusters(seed: u64) -> Vectors {
        let mut centers = vec![];
        for c in 0..1000 {
            let mut r = Random::at(7, c);
            let mut v: Vec<f32> = (0..DIM).map(|_| r.normal()).collect();
            unit(&mut v);
            centers.extend(v);
        }
        Vectors::Clusters { centers, seed }
    }

    pub fn len(&self) -> usize {
        match self {
            Vectors::File(all) => all.len() / DIM,
            Vectors::Clusters { .. } => usize::MAX,
        }
    }

    pub fn get(&self, n: usize) -> Vec<f32> {
        match self {
            Vectors::File(all) => all[n * DIM..(n + 1) * DIM].to_vec(),
            Vectors::Clusters { centers, seed } => {
                let mut r = Random::at(*seed, n as u64);
                let c = (r.next() * 1000.0) as usize;
                let spread = 1.0 / (DIM as f32).sqrt();
                let mut v: Vec<f32> =
                    centers[c * DIM..(c + 1) * DIM].iter().map(|x| x + spread * r.normal()).collect();
                unit(&mut v);
                v
            }
        }
    }
}

/// People with a space each, and records to put there.
pub struct World {
    pub ids: FixtureIds,
    pub scopes: Vec<SpaceScope>,
    _dir: tempfile::TempDir,
}

impl World {
    pub fn new(people: usize) -> World {
        let dir = tempfile::tempdir().expect("a folder");
        let ids = FixtureIds::sequential(T0);
        let clock = Box::new(FixtureClock::fixed(T0_TIME));
        let store = Store::open(&dir.path().join("state/rikuri.db"), clock, &[&MIGRATIONS]).expect("a store");
        let scopes = (0..people)
            .map(|n| {
                let owner = ActorId::generate(&ids).expect("an ID");
                store
                    .write(|tx| {
                        create_personal_space(tx, &ids, T0_TIME, owner, &format!("person {n}"))?;
                        SpaceScope::for_owner(tx, owner)
                    })
                    .expect("a space")
            })
            .collect();
        World { ids, scopes, _dir: dir }
    }

    pub fn space(&self, person: usize) -> SpaceId {
        self.scopes[person].spaces().next().expect("a space")
    }

    pub fn generation(&self, person: usize) -> Generation {
        Generation {
            space_id: self.space(person),
            modality: Modality::Text,
            model: MODEL.0.into(),
            model_version: MODEL.1.into(),
            dimension: DIM,
            metric: Metric::Cosine,
        }
    }

    /// Records `from..to`, [`UNIT`] to a deletion unit.
    pub fn records(&self, vectors: &Vectors, from: usize, to: usize) -> Vec<VectorRecord> {
        let mut unit = None;
        (from..to)
            .map(|n| {
                if n % UNIT == 0 || unit.is_none() {
                    unit = Some(DeletionUnitId::generate(&self.ids).expect("an ID"));
                }
                VectorRecord {
                    item: Item::Message(MessageId::generate(&self.ids).expect("an ID")),
                    span: None,
                    privacy_class: PrivacyClass::Private,
                    deletion_unit_id: unit,
                    vector: vectors.get(n),
                }
            })
            .collect()
    }
}

/// All vectors one after another in memory, compared one by one: what is
/// exact, and what no package is needed for.
pub struct Flat {
    all: Vec<f32>,
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    let mut sums = [0.0f32; 16];
    let ((a, _), (b, _)) = (a.as_chunks::<16>(), b.as_chunks::<16>());
    for (x, y) in a.iter().zip(b) {
        for i in 0..16 {
            sums[i] += x[i] * y[i];
        }
    }
    sums.iter().sum()
}

impl Flat {
    pub fn new(vectors: &Vectors, n: usize) -> Flat {
        let mut all = Vec::with_capacity(n * DIM);
        (0..n).for_each(|i| all.extend(vectors.get(i)));
        Flat { all }
    }

    /// The numbers of the `k` nearest by angle, and how near, with so many threads.
    pub fn nearest(&self, query: &[f32], k: usize, threads: usize) -> Vec<(usize, f32)> {
        let share = (self.all.len() / DIM).div_ceil(threads).max(1);
        let mut best: Vec<(usize, f32)> = std::thread::scope(|s| {
            let parts: Vec<_> = self
                .all
                .chunks(share * DIM)
                .enumerate()
                .map(|(part, vectors)| s.spawn(move || top(vectors, query, k, part * share)))
                .collect();
            parts.into_iter().flat_map(|p| p.join().expect("a thread")).collect()
        });
        best.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
        best.truncate(k);
        best
    }
}

fn top(vectors: &[f32], query: &[f32], k: usize, first: usize) -> Vec<(usize, f32)> {
    let mut best: Vec<(usize, f32)> = Vec::with_capacity(k + 1);
    for (n, v) in vectors.chunks_exact(DIM).enumerate() {
        let near = dot(v, query);
        if best.len() < k || near > best[k - 1].1 {
            let at = best.partition_point(|b| b.1 >= near);
            best.insert(at, (first + n, near));
            best.truncate(k);
        }
    }
    best
}
