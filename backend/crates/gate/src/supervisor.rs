//! Lazy `ConnectorSupervisor`: no connector runs until an admin approves its source; then
//! exactly one tokio task per approved source polls incrementally. Idle cost is zero tasks.
//! Every batch goes through an [`EnvelopeSink`] (the server's System 0 write path), which also
//! answers the kill switch before each poll.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use matchpay_collect::connector::log_tailer::LogTailer;
use matchpay_collect::connector::odoo::OdooJsonRpc;
use matchpay_collect::connector::sqlite_journal::SqliteJournal;
use matchpay_collect::connector::tabular::TabularFs;
use matchpay_collect::{Connector, RawRecordEnvelope, TargetSpec};
use serde_json::{json, Value};
use tokio::task::JoinHandle;

/// Where polled envelopes go.
pub trait EnvelopeSink: Send + Sync + 'static {
    /// Collection still allowed (kill switch, approval).
    fn allowed(&self, source_id: &str) -> bool;
    /// Stored cursor of a source.
    fn cursor(&self, source_id: &str) -> Option<String>;
    /// Persist a batch and its new cursor; returns how many were new.
    fn accept(
        &self,
        source_id: &str,
        batch: Vec<RawRecordEnvelope>,
        cursor: Option<String>,
    ) -> Result<usize, String>;
}

/// The connector for a registry `connector_kind`.
pub fn connector_for(kind: &str) -> Option<Arc<dyn Connector>> {
    Some(match kind {
        "tabular_fs" => Arc::new(TabularFs { sample_rows: 30 }),
        "log_tailer" => Arc::new(LogTailer::default()),
        "sqlite_journal" => Arc::new(SqliteJournal { sample_rows: 30 }),
        "odoo_jsonrpc" => Arc::new(OdooJsonRpc::default()),
        _ => return None,
    })
}

/// Target spec of a registry location (`path#table` for SQLite).
pub fn target_for(
    source_id: &str,
    kind: &str,
    location: &str,
    host_id: &str,
    options: Value,
) -> TargetSpec {
    let (location, options) = match (kind, location.rsplit_once('#')) {
        ("sqlite_journal", Some((path, table))) => (path.to_string(), json!({"table": table})),
        _ => (location.to_string(), options),
    };
    TargetSpec {
        source_id: source_id.into(),
        host_id: host_id.into(),
        location,
        options,
    }
}

/// Poll until the source is drained (or `max_batches` reached). Returns envelopes newly staged.
pub async fn sync_once(
    connector: &dyn Connector,
    target: &TargetSpec,
    sink: &dyn EnvelopeSink,
    batch: usize,
    max_batches: usize,
) -> Result<usize, String> {
    let mut added = 0;
    for _ in 0..max_batches.max(1) {
        if !sink.allowed(&target.source_id) {
            break;
        }
        let cursor = sink.cursor(&target.source_id).filter(|c| !c.is_empty());
        let (records, next) = connector
            .poll_batch(target, cursor.clone(), batch)
            .await
            .map_err(|e| e.to_string())?;
        let done = records.is_empty() || next == cursor;
        added += sink.accept(&target.source_id, records, next)?;
        if done {
            break;
        }
    }
    Ok(added)
}

struct Worker {
    stop: Arc<AtomicBool>,
    handle: JoinHandle<()>,
    kind: String,
}

/// Supervisor of the running connector tasks.
#[derive(Default)]
pub struct ConnectorSupervisor {
    workers: Mutex<BTreeMap<String, Worker>>,
}

impl ConnectorSupervisor {
    /// Start polling `target` every `interval` (idempotent per source).
    pub fn activate(
        &self,
        kind: &str,
        target: TargetSpec,
        sink: Arc<dyn EnvelopeSink>,
        interval: Duration,
    ) -> bool {
        let Some(connector) = connector_for(kind) else {
            return false;
        };
        let mut workers = self.workers.lock().unwrap_or_else(|p| p.into_inner());
        if workers
            .get(&target.source_id)
            .is_some_and(|w| !w.handle.is_finished())
        {
            return true;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let id = target.source_id.clone();
        let handle = tokio::spawn(async move {
            while !flag.load(Ordering::Relaxed) && sink.allowed(&target.source_id) {
                if let Err(e) = sync_once(connector.as_ref(), &target, sink.as_ref(), 500, 20).await
                {
                    tracing::warn!(source = %target.source_id, error = %e, "connector poll failed");
                }
                tokio::time::sleep(interval).await;
            }
        });
        workers.insert(
            id,
            Worker {
                stop,
                handle,
                kind: kind.into(),
            },
        );
        true
    }

    /// Stop one source's task.
    pub fn deactivate(&self, source_id: &str) -> bool {
        let mut workers = self.workers.lock().unwrap_or_else(|p| p.into_inner());
        match workers.remove(source_id) {
            Some(w) => {
                w.stop.store(true, Ordering::Relaxed);
                w.handle.abort();
                true
            }
            None => false,
        }
    }

    /// Stop everything (kill switch).
    pub fn stop_all(&self) -> usize {
        let mut workers = self.workers.lock().unwrap_or_else(|p| p.into_inner());
        let n = workers.len();
        for (_, w) in std::mem::take(&mut *workers) {
            w.stop.store(true, Ordering::Relaxed);
            w.handle.abort();
        }
        n
    }

    /// Running tasks: `source_id → connector kind`.
    pub fn active(&self) -> BTreeMap<String, String> {
        self.workers
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .iter()
            .filter(|(_, w)| !w.handle.is_finished())
            .map(|(k, w)| (k.clone(), w.kind.clone()))
            .collect()
    }
}
