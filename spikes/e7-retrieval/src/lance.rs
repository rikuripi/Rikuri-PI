//! Candidate: LanceDB, in this process, one table for each generation.

use std::path::Path;
use std::sync::{Arc, LazyLock};

use futures::TryStreamExt;
use lancedb::arrow::arrow_array::{
    Array, FixedSizeListArray, Float32Array, RecordBatch, RecordBatchIterator, StringArray,
};
use lancedb::arrow::arrow_schema::{DataType, Field, Schema, SchemaRef};
use lancedb::index::Index;
use lancedb::index::vector::{
    IvfHnswFlatIndexBuilder, IvfHnswSqIndexBuilder, IvfPqIndexBuilder,
};
use lancedb::query::{ExecutableQuery, QueryBase, Select};
use lancedb::table::{CompactionOptions, Duration, OptimizeAction, OptimizeOptions};
use lancedb::{DistanceType, Table};
use rikuri_domain::DeletionUnitId;
use rikuri_search::{Metric, VectorError, VectorHit, VectorRecord};
use tokio::runtime::Runtime;

use crate::generations::{Store, item_from, item_text, unavailable};

static RUNTIME: LazyLock<Runtime> = LazyLock::new(|| Runtime::new().expect("a runtime"));

/// From so many vectors on, an approximate index is made.
const INDEX_FROM: usize = 5_000;

pub struct Lance {
    table: Table,
    metric: DistanceType,
    dimension: usize,
    indexed: bool,
    probes: usize,
    refine: u32,
}

/// `E7_LANCE_INDEX`: `flat`, `ivf_pq`, `ivf_hnsw_flat` or `ivf_hnsw_sq`.
fn kind() -> String {
    std::env::var("E7_LANCE_INDEX").unwrap_or("ivf_hnsw_sq".into())
}

fn number(name: &str, otherwise: usize) -> usize {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(otherwise)
}

fn distance_type(metric: Metric) -> DistanceType {
    match metric {
        Metric::Cosine => DistanceType::Cosine,
        Metric::Dot => DistanceType::Dot,
        Metric::Euclidean => DistanceType::L2,
    }
}

fn schema(dimension: usize) -> SchemaRef {
    let vector = DataType::FixedSizeList(Arc::new(Field::new("item", DataType::Float32, true)), dimension as i32);
    Arc::new(Schema::new(vec![
        Field::new("key", DataType::Utf8, false),
        Field::new("item", DataType::Utf8, false),
        Field::new("span", DataType::Utf8, false),
        Field::new("class", DataType::Utf8, false),
        Field::new("unit", DataType::Utf8, true),
        Field::new("vector", vector, false),
    ]))
}

impl Lance {
    fn wrap(table: Table, dimension: usize, metric: Metric, indexed: bool) -> Lance {
        Lance {
            table,
            metric: distance_type(metric),
            dimension,
            indexed,
            probes: number("E7_PROBES", 20),
            refine: number("E7_REFINE", 5) as u32,
        }
    }

    fn batch(&self, records: &[VectorRecord]) -> Result<RecordBatch, VectorError> {
        let span = |r: &VectorRecord| r.span.map(|s| s.to_string()).unwrap_or_default();
        let text = |f: &dyn Fn(&VectorRecord) -> String| Arc::new(StringArray::from_iter_values(records.iter().map(f)));
        let vectors = Float32Array::from_iter_values(records.iter().flat_map(|r| r.vector.iter().copied()));
        let item = Arc::new(Field::new("item", DataType::Float32, true));
        RecordBatch::try_new(
            schema(self.dimension),
            vec![
                text(&|r| format!("{} {}", item_text(r.item), span(r))),
                text(&|r| item_text(r.item)),
                text(&span),
                text(&|r| r.privacy_class.as_str().into()),
                Arc::new(StringArray::from_iter(records.iter().map(|r| r.deletion_unit_id.map(|u| u.to_string())))),
                Arc::new(FixedSizeListArray::try_new(item, self.dimension as i32, Arc::new(vectors), None).map_err(unavailable)?),
            ],
        )
        .map_err(unavailable)
    }

    fn optimize(&self, action: OptimizeAction) -> Result<(), VectorError> {
        RUNTIME.block_on(self.table.optimize(action)).map(|_| ()).map_err(unavailable)
    }
}

impl Store for Lance {
    fn metrics() -> &'static [Metric] {
        &[Metric::Cosine, Metric::Dot, Metric::Euclidean]
    }

    fn create(dir: &Path, dimension: usize, metric: Metric) -> Result<Self, VectorError> {
        let made = RUNTIME.block_on(async {
            let db = lancedb::connect(&dir.to_string_lossy()).execute().await?;
            db.create_empty_table("vectors", schema(dimension)).execute().await
        });
        Ok(Lance::wrap(made.map_err(unavailable)?, dimension, metric, false))
    }

    fn open(dir: &Path, dimension: usize, metric: Metric) -> Result<Self, VectorError> {
        let made = RUNTIME.block_on(async {
            let db = lancedb::connect(&dir.to_string_lossy()).execute().await?;
            let table = db.open_table("vectors").execute().await?;
            let indexed = !table.list_indices().await?.is_empty();
            Ok::<_, lancedb::Error>((table, indexed))
        });
        let (table, indexed) = made.map_err(unavailable)?;
        Ok(Lance::wrap(table, dimension, metric, indexed))
    }

    fn insert(&mut self, records: &[VectorRecord], new: bool) -> Result<(), VectorError> {
        if records.is_empty() {
            return Ok(());
        }
        let batch = self.batch(records)?;
        RUNTIME
            .block_on(async {
                if new {
                    self.table.add(batch).execute().await.map(|_| ())
                } else {
                    let rows = RecordBatchIterator::new([Ok(batch)], schema(self.dimension));
                    let mut merge = self.table.merge_insert(&["key"]);
                    merge.when_matched_update_all(None).when_not_matched_insert_all();
                    merge.execute(Box::new(rows)).await.map(|_| ())
                }
            })
            .map_err(unavailable)
    }

    fn finish(&mut self) -> Result<(), VectorError> {
        let kind = kind();
        let rows = RUNTIME.block_on(self.table.count_rows(None)).map_err(unavailable)?;
        if kind == "flat" || rows < INDEX_FROM {
            return Ok(());
        }
        let index = match kind.as_str() {
            "ivf_pq" => Index::IvfPq(IvfPqIndexBuilder::default().distance_type(self.metric)),
            // Keeps the vectors as they are, so that a scan can see them.
            "ivf_hnsw_flat" => Index::IvfHnswFlat(IvfHnswFlatIndexBuilder::default().distance_type(self.metric)),
            _ => Index::IvfHnswSq(IvfHnswSqIndexBuilder::default().distance_type(self.metric)),
        };
        RUNTIME.block_on(self.table.create_index(&["vector"], index).execute()).map_err(unavailable)?;
        self.indexed = true;
        Ok(())
    }

    fn search(&self, vector: &[f32], k: usize) -> Result<Vec<VectorHit>, VectorError> {
        let batches: Vec<RecordBatch> = RUNTIME
            .block_on(async {
                let mut query = self
                    .table
                    .query()
                    .select(Select::columns(&["item", "span", "_distance"]))
                    .limit(k)
                    .nearest_to(vector)?
                    .column("vector")
                    .distance_type(self.metric);
                if self.indexed {
                    query = query.nprobes(self.probes)?.refine_factor(self.refine);
                }
                query.execute().await?.try_collect().await
            })
            .map_err(unavailable)?;
        let mut hits = vec![];
        for batch in &batches {
            let text = |name| {
                let column = batch.column_by_name(name)?;
                column.as_any().downcast_ref::<StringArray>()
            };
            let distances = batch.column_by_name("_distance").and_then(|c| c.as_any().downcast_ref::<Float32Array>());
            let (Some(items), Some(spans), Some(distances)) = (text("item"), text("span"), distances) else {
                return Err(unavailable("an answer of another form"));
            };
            for n in 0..batch.num_rows() {
                hits.push(VectorHit {
                    item: item_from(items.value(n))?,
                    span: match spans.value(n) {
                        "" => None,
                        s => Some(s.parse().map_err(unavailable)?),
                    },
                    distance: distances.value(n),
                });
            }
        }
        Ok(hits)
    }

    fn forget(&mut self, unit: DeletionUnitId) -> Result<(), VectorError> {
        RUNTIME.block_on(self.table.delete(format!("unit = '{unit}'").as_str())).map(|_| ()).map_err(unavailable)
    }

    /// `E7_LANCE_PURGE=default` runs LanceDB's own `optimize` with nothing
    /// set, to measure what it leaves.
    fn purge(&mut self) -> Result<(), VectorError> {
        if std::env::var("E7_LANCE_PURGE").as_deref() == Ok("default") {
            return self.optimize(OptimizeAction::All);
        }
        self.optimize(OptimizeAction::Compact {
            options: CompactionOptions {
                materialize_deletions: true,
                materialize_deletions_threshold: 0.0,
                ..Default::default()
            },
            remap_options: None,
        })?;
        if self.indexed {
            self.optimize(OptimizeAction::Index(OptimizeOptions::merge(1)))?;
        }
        self.optimize(OptimizeAction::Prune {
            older_than: Some(Duration::zero()),
            delete_unverified: Some(true),
            error_if_tagged_old_versions: None,
        })
    }
}

