//! Candidate: sqlite-vec, exact search, in a SQLite file of its own.

use std::path::Path;
use std::sync::Once;

use rikuri_domain::DeletionUnitId;
use rikuri_search::{Metric, VectorError, VectorHit, VectorRecord};
use rusqlite::{Connection, OptionalExtension, params};

use crate::generations::{Store, item_from, item_text, refused, unavailable};

pub struct SqliteVec {
    db: Connection,
    /// Set by `E7_SQLITE_L2`: vectors of length 1 are compared by distance,
    /// which gives the same order as the angle and is the only comparison
    /// sqlite-vec has faster code for (`-DSQLITE_VEC_ENABLE_AVX`).
    by_length: bool,
}

fn by_length(metric: Metric) -> bool {
    metric == Metric::Cosine && std::env::var("E7_SQLITE_L2").is_ok()
}

/// The most `k` a query of sqlite-vec takes.
const MOST: usize = 4096;

fn register() {
    static ONCE: Once = Once::new();
    // The extension's entry point has the type SQLite calls it with; the
    // crate declares it without one.
    ONCE.call_once(|| unsafe {
        type Entry = unsafe extern "C" fn(
            *mut rusqlite::ffi::sqlite3,
            *mut *mut std::ffi::c_char,
            *const rusqlite::ffi::sqlite3_api_routines,
        ) -> std::ffi::c_int;
        let entry = std::mem::transmute::<*const (), Entry>(sqlite_vec::sqlite3_vec_init as *const ());
        rusqlite::ffi::sqlite3_auto_extension(Some(entry));
    });
}

fn bytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

impl SqliteVec {
    fn connect(dir: &Path) -> Result<Connection, VectorError> {
        register();
        let db = Connection::open(dir.join("vectors.db")).map_err(unavailable)?;
        // E7_SECURE_DELETE=OFF measures what SQLite leaves without it.
        let secure = std::env::var("E7_SECURE_DELETE").unwrap_or("ON".into());
        db.execute_batch(&format!(
            "PRAGMA secure_delete={secure}; PRAGMA synchronous=FULL; PRAGMA cache_size=-65536;"
        ))
        .map_err(unavailable)?;
        Ok(db)
    }
}

impl Store for SqliteVec {
    fn metrics() -> &'static [Metric] {
        &[Metric::Cosine, Metric::Euclidean]
    }

    fn create(dir: &Path, dimension: usize, metric: Metric) -> Result<Self, VectorError> {
        let db = Self::connect(dir)?;
        let by_length = by_length(metric);
        let metric = if metric == Metric::Cosine && !by_length { "cosine" } else { "L2" };
        db.execute_batch(&format!(
            "CREATE VIRTUAL TABLE vec USING vec0(id INTEGER PRIMARY KEY, v float[{dimension}] distance_metric={metric});
             CREATE TABLE rec(id INTEGER PRIMARY KEY, item TEXT NOT NULL, span TEXT NOT NULL, class TEXT NOT NULL, unit TEXT, UNIQUE(item, span));
             CREATE INDEX rec_unit ON rec(unit);"
        ))
        .map_err(unavailable)?;
        Ok(SqliteVec { db, by_length })
    }

    fn open(dir: &Path, _: usize, metric: Metric) -> Result<Self, VectorError> {
        let db = Self::connect(dir)?;
        db.query_row("SELECT count(*) FROM rec", [], |r| r.get::<_, i64>(0)).map_err(unavailable)?;
        Ok(SqliteVec { db, by_length: by_length(metric) })
    }

    fn insert(&mut self, records: &[VectorRecord], new: bool) -> Result<(), VectorError> {
        let write = |db: &mut Connection| -> rusqlite::Result<()> {
            let tx = db.transaction()?;
            {
                let mut old = tx.prepare_cached("SELECT id FROM rec WHERE item = ?1 AND span = ?2")?;
                let mut drop_vec = tx.prepare_cached("DELETE FROM vec WHERE id = ?1")?;
                let mut drop_rec = tx.prepare_cached("DELETE FROM rec WHERE id = ?1")?;
                let mut rec = tx.prepare_cached("INSERT INTO rec(item, span, class, unit) VALUES (?1, ?2, ?3, ?4)")?;
                let mut vec = tx.prepare_cached("INSERT INTO vec(id, v) VALUES (?1, ?2)")?;
                for r in records {
                    let (item, span) = (item_text(r.item), r.span.map(|s| s.to_string()).unwrap_or_default());
                    if !new && let Some(id) = old.query_row([&item, &span], |r| r.get::<_, i64>(0)).optional()? {
                        drop_vec.execute([id])?;
                        drop_rec.execute([id])?;
                    }
                    rec.execute(params![item, span, r.privacy_class.as_str(), r.deletion_unit_id.map(|u| u.to_string())])?;
                    vec.execute(params![tx.last_insert_rowid(), bytes(&r.vector)])?;
                }
            }
            tx.commit()
        };
        write(&mut self.db).map_err(unavailable)
    }

    fn finish(&mut self) -> Result<(), VectorError> {
        Ok(())
    }

    fn search(&self, vector: &[f32], k: usize) -> Result<Vec<VectorHit>, VectorError> {
        if k > MOST {
            return refused(format!("sqlite-vec gives at most {MOST}"));
        }
        let mut found = self
            .db
            .prepare_cached("SELECT rec.item, rec.span, near.distance FROM (SELECT id, distance FROM vec WHERE v MATCH ?1 AND k = ?2) near JOIN rec ON rec.id = near.id ORDER BY near.distance, rec.item, rec.span")
            .map_err(unavailable)?;
        let rows = found
            .query_map(params![bytes(vector), k as i64], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, f64>(2)?))
            })
            .map_err(unavailable)?;
        rows.map(|row| {
            let (item, span, distance) = row.map_err(unavailable)?;
            Ok(VectorHit {
                item: item_from(&item)?,
                span: match span.as_str() {
                    "" => None,
                    s => Some(s.parse().map_err(unavailable)?),
                },
                distance: if self.by_length { (distance * distance / 2.0) as f32 } else { distance as f32 },
            })
        })
        .collect()
    }

    fn forget(&mut self, unit: DeletionUnitId) -> Result<(), VectorError> {
        let write = |db: &mut Connection| -> rusqlite::Result<()> {
            let tx = db.transaction()?;
            let unit = unit.to_string();
            tx.execute("DELETE FROM vec WHERE id IN (SELECT id FROM rec WHERE unit = ?1)", [&unit])?;
            tx.execute("DELETE FROM rec WHERE unit = ?1", [&unit])?;
            tx.commit()
        };
        write(&mut self.db).map_err(unavailable)
    }

    fn purge(&mut self) -> Result<(), VectorError> {
        self.db.execute_batch("VACUUM").map_err(unavailable)
    }
}
