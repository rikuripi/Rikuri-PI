//! Full-text search in the kernel (Stage Plan S01.07): `search.run`, taking
//! what is forgotten out of the index, and the index's health.
//!
//! Search reads. The index is `rikuri-search`'s, in memory, and is empty when
//! the daemon starts.

use std::sync::Mutex;

use rikuri_api::command as api;
use rikuri_api::{ApiError, ErrorCode, Request};
use rikuri_content::ContentStore;
use rikuri_domain::{DeletionUnitId, Timestamp};
use rikuri_knowledge as knowledge;
use rikuri_search::{Found, Hit, Item, Query, SearchError, SearchIndex, View};
use rikuri_sources::{self as sources, Reader};
use rikuri_storage::Tx;
use serde_json::{Value, json};

use super::knowledge::{listed, not_found, owner_scope};
use super::sources::{title, with};
use super::{Applied, Fail, Kernel, artifacts, brief, ideas, no_client_key, params, read_only};
use crate::health::{ComponentHealth, HealthState};

impl From<SearchError> for Fail {
    fn from(e: SearchError) -> Fail {
        let code = match e {
            SearchError::Knowledge(e) => return e.into(),
            SearchError::Source(e) => return e.into(),
            SearchError::Content(e) => return e.into(),
            SearchError::Invalid(_) => ErrorCode::InvalidRequest,
            SearchError::Index(_) => ErrorCode::Internal,
        };
        Fail::Api(ApiError::new(code, e.to_string()))
    }
}

pub(super) struct Service {
    index: Mutex<SearchIndex>,
    health: Mutex<ComponentHealth>,
}

impl Default for Service {
    fn default() -> Service {
        // Not built is not a failure: nothing was asked of it yet.
        let mut health = ComponentHealth::new("search");
        health.state = HealthState::Healthy;
        health.detail = "not used since the start; the first search builds the index".into();
        Service {
            index: Mutex::default(),
            health: Mutex::new(health),
        }
    }
}

impl Service {
    /// Runs `f` on the index. If an earlier use of it panicked, it starts
    /// again from nothing.
    fn with_index<T>(&self, f: impl FnOnce(&mut SearchIndex) -> T) -> T {
        let mut index = self.index.lock().unwrap_or_else(|poisoned| {
            self.index.clear_poison();
            let mut index = poisoned.into_inner();
            *index = SearchIndex::default();
            index
        });
        f(&mut index)
    }

    /// Takes a forgotten unit out at once. The next search would too.
    pub(super) fn forget(&self, unit: DeletionUnitId) {
        self.with_index(|index| index.forget(unit));
    }

    /// Empties the index, which the next search builds again: a forgotten
    /// name can be in the entry of the concept it was merged into.
    pub(super) fn forget_all(&self) {
        self.with_index(|index| *index = SearchIndex::default());
    }

    pub(super) fn health(&self) -> ComponentHealth {
        self.health
            .lock()
            .map(|h| h.clone())
            .unwrap_or_else(|_| ComponentHealth::new("search"))
    }

    /// Records how a search went. Search only reads, and its index can be
    /// built again, so its failure is never critical.
    fn record(&self, at: Timestamp, done: &Result<Value, Fail>) {
        let failed = match done {
            Err(Fail::Api(e))
                if matches!(e.code, ErrorCode::StorageFailure | ErrorCode::Internal) =>
            {
                Some(brief(&e.message))
            }
            // a refused request says nothing about the index
            Err(_) => return,
            Ok(_) => None,
        };
        let status = self.with_index(|index| index.status());
        let (items, unreadable) = status.map_or((0, 0), |s| (s.items, s.unreadable));
        let (state, detail) = match (failed, unreadable) {
            (Some(why), _) => (
                HealthState::Degraded,
                format!("the last search failed: {why}"),
            ),
            (None, 0) => (
                HealthState::Healthy,
                format!("{items} item(s) in the index"),
            ),
            (None, n) => (
                HealthState::Degraded,
                format!("{n} stored text(s) cannot be read, so are not searched; {items} are"),
            ),
        };
        if let Ok(mut h) = self.health.lock() {
            h.record_state(at, state, detail, items);
        }
    }
}

/// A result: the row of what was found, with its kind, the passage that
/// matched and where the text came from. Its privacy class is that of the
/// text shown, not of the row, which for a concept knows only its own names.
fn hit(tx: &Tx<'_>, view: &View<'_, '_>, hit: Hit) -> Result<Value, Fail> {
    let scope = view.scope;
    let reader = Reader {
        tx,
        scope,
        content: view.content,
    };
    let found = json!({
        "kind": hit.item.kind(),
        "passage": {"text": hit.passage.text, "start": hit.passage.start, "end": hit.passage.end},
        "privacy_class": hit.provenance.privacy_class(),
        "provenance": hit.provenance,
    });
    match hit.item {
        Item::Message(id) => {
            let message = sources::get_message(tx, scope, id)?;
            let latest = sources::versions(tx, scope, message.source_id)?.pop();
            let title = latest.map_or(Value::Null, |v| title(&reader, &v));
            with(with(message, title)?, found)
        }
        Item::Note(id) | Item::Title(id) => {
            let version = sources::get_version(tx, scope, id)?;
            let title = title(&reader, &version);
            with(with(version, title)?, found)
        }
        Item::Content(id) => {
            let row = rikuri_content::item(tx, id)?.ok_or_else(|| not_found("content"))?;
            with(
                json!({"id": id, "deletion_unit_id": row.deletion_unit_id,
                       "created_by": row.created_by, "created_at": row.created_at}),
                found,
            )
        }
        Item::Idea(id) => {
            let row = ideas::get(tx, scope, id)?.ok_or_else(|| not_found("idea"))?;
            with(row.value, found)
        }
        Item::Artifact(id) => {
            let row = artifacts::get(tx, scope, id)?.ok_or_else(|| not_found("artifact"))?;
            with(row.value, found)
        }
        Item::Concept(id) => {
            let row = knowledge::get_concept(tx, scope, id)?.ok_or_else(|| not_found("concept"))?;
            with(row, found)
        }
        Item::Claim(id) => {
            let row = knowledge::get_claim(tx, scope, id)?.ok_or_else(|| not_found("claim"))?;
            with(row, found)
        }
    }
}

impl Kernel {
    pub(super) fn run_search(&self, req: &Request) -> Result<Applied, Fail> {
        let p: api::SearchRun = params(req)?;
        no_client_key(req, "changes nothing")?;
        let done = self
            .content
            .get()
            .and_then(|content| {
                self.store
                    .read(|tx| match search(tx, content, &self.search, &p) {
                        // the index is not the store, whose health this read counts for
                        Err(Failed::Index(e)) => Ok(Err(e)),
                        Err(Failed::Read(e)) => Err(e),
                        Ok(found) => Ok(Ok(found)),
                    })
            })
            .and_then(|found| found.map_err(Fail::Api));
        self.search.record(self.store.now(), &done);
        done.map(read_only)
    }
}

/// Why a search failed: the index itself, or anything else.
enum Failed {
    Index(ApiError),
    Read(Fail),
}

impl<E: Into<Fail>> From<E> for Failed {
    fn from(e: E) -> Failed {
        Failed::Read(e.into())
    }
}

fn search(
    tx: &Tx<'_>,
    content: &ContentStore,
    service: &Service,
    p: &api::SearchRun,
) -> Result<Value, Failed> {
    let limit = listed(p.limit)?;
    let query = Query::parse(&p.query)?;
    let scope = owner_scope(tx)?.1;
    let mut objects = ideas::searchable(tx, &scope)?;
    objects.extend(artifacts::searchable(tx, &scope)?);
    let view = View {
        tx,
        scope: &scope,
        content,
        objects: &objects,
        state: rikuri_ledger::tail(tx, 1)?.last().map_or(0, |e| e.seq),
    };
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let Found {
        hits,
        truncated,
        unreadable,
    } = service.with_index(|index| {
        index.search(&view, &query, limit).map_err(|e| match e {
            SearchError::Index(_) => {
                Failed::Index(ApiError::new(ErrorCode::Internal, e.to_string()))
            }
            other => Failed::Read(other.into()),
        })
    })?;
    let hits = hits
        .into_iter()
        .map(|h| hit(tx, &view, h))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(json!({"hits": hits, "truncated": truncated, "unreadable": unreadable}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Idempotency, KernelConfig, crash::NoCrash};
    use rikuri_api::command;
    use rikuri_domain::{SystemClock, SystemIdSource};

    /// The next search would find it gone as well, so look at the index.
    #[test]
    fn a_forget_empties_the_index_without_another_search() {
        let dir = tempfile::tempdir().unwrap();
        let config = KernelConfig {
            ids: Box::new(SystemIdSource::new()),
            clock: Box::new(SystemClock),
            crash: Box::new(NoCrash),
            idempotency: Idempotency::Enforced,
        };
        let kernel = Kernel::open(dir.path(), config).unwrap();
        let run = |name: &str, params: Value| {
            let mut request = Request::new(name, params);
            if command::is_consequential(name) && name != command::SYSTEM_INIT {
                request = request.with_idempotency_key(&format!("search-unit-{name}"));
            }
            let answer = kernel.handle(&request);
            assert!(answer.error.is_none(), "{answer:?}");
            answer.result.unwrap()
        };
        run(command::SYSTEM_INIT, json!({}));
        run(command::SPACE_CREATE, json!({"name": "Personal"}));
        let put = run(command::CONTENT_PUT, json!({"text": "zeppelin"}));
        run(command::SEARCH_RUN, json!({"query": "zeppelin"}));
        let items = || kernel.search.with_index(|i| i.status()).unwrap().items;
        assert_eq!(items(), 1);
        let unit = json!({"deletion_unit_id": put["deletion_unit_id"]});
        run(command::CONTENT_FORGET, unit);
        assert_eq!(items(), 0);
        for (made, forget, params, id) in [
            (
                command::CONCEPT_CREATE,
                command::CONCEPT_FORGET,
                json!({"label": "zeppelin"}),
                "concept_id",
            ),
            (
                command::CLAIM_CREATE,
                command::CLAIM_FORGET,
                json!({"text": "A zeppelin.", "claim_type": "fact"}),
                "claim_id",
            ),
        ] {
            let made = run(made, params);
            run(command::SEARCH_RUN, json!({"query": "zeppelin"}));
            assert_eq!(items(), 1);
            run(forget, json!({ id: made[id] }));
            let left = kernel.search.with_index(|i| i.status());
            assert_eq!(left.map_or(0, |s| s.items), 0);
        }
    }
}
