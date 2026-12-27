//! Work queue port: defer work and retry it if it fails.
//!
//! Why. Deferred work currently uses `tokio::spawn` + `warn!` on failure. That's “fire and forget”:
//! if an email fails to send, there's just a log line nobody reads, and the person never gets their
//! reminder. A process restart loses anything still in flight.
//!
//! That's exactly how a queue differs from a bus. A bus ([`crate::events`]) reports a fact to many
//! listeners and guarantees nothing to any one of them. A queue gives ONE job to ONE worker and
//! makes sure it gets done: if it fails, retry; if it fails N times, defer it and make it visible.
//!
//! This distinction matters because it's tempting to cover both with one interface, and their only
//! commonality is “pass bytes.” Everything else differs: a bus has subscribers and history; a queue
//! has attempts and a single worker.
//!
//! Usage. On startup, a plugin registers a handler for its kind of work; where `spawn` used to be,
//! call [`enqueue`]. If the queue plugin is connected, work survives restarts and gets retried; if
//! not, it runs here and now, as before. Callers don't need to know which.
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use async_trait::async_trait;
use diesel_async::AsyncPgConnection;
use serde::Serialize;
use serde_json::Value;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::error::ApiResult;

/// How to handle a job. Returning an error means it will be retried.
pub type JobHandler =
    Arc<dyn Fn(Vec<u8>) -> Pin<Box<dyn Future<Output = anyhow::Result<()>> + Send>> + Send + Sync>;

#[async_trait]
pub trait JobQueue: Send + Sync {
    /// Enqueue a job. Returning `Ok` means “accepted for execution,” not “completed.”
    async fn enqueue(&self, kind: &str, payload: Vec<u8>) -> ApiResult<()>;

    /// Insert a job using the caller's PostgreSQL transaction without committing it.
    async fn enqueue_in_transaction(
        &self,
        conn: &mut AsyncPgConnection,
        kind: &str,
        payload: Vec<u8>,
    ) -> ApiResult<()>;

    /// Wake a worker after the caller has committed transactional jobs.
    fn wake_after_commit(&self);

    /// Register a handler for this kind of work. Called on startup.
    ///
    /// Without a handler, jobs pile up: the queue accepts them, but nobody can execute them. This
    /// is visible in the log; they aren't silently discarded.
    fn register(&self, kind: &'static str, handler: JobHandler);
}

crate::port!(dyn JobQueue, "JobQueue");

/// Origin-less live hint: its sole audience_users entry is an immutable UID, not a login.
pub const TRACKED_JOB_CHANGED: &str = "jobs.changed";

pub type TrackedHandler =
    Arc<dyn Fn(TrackedRun) -> Pin<Box<dyn Future<Output = JobOutcome> + Send>> + Send + Sync>;

pub struct TrackedRun {
    pub id: Uuid,
    pub owner: String,
    pub payload: Vec<u8>,
    pub attempts: i32,
    pub progress: u64,
}

pub enum JobOutcome {
    Complete(Value),
    /// Store the page at the current progress, then checkpoint with progress incremented by one.
    Page {
        payload: Vec<u8>,
        progress: u64,
        rows: Value,
    },
    Retry {
        /// Minimum delay before the next attempt; a queue can add retry jitter.
        delay_secs: u32,
        error: String,
    },
    /// Wait this many seconds without charging an attempt or changing the checkpoint.
    Defer(u32),
    Fail(String),
}

pub struct Submission {
    pub kind: &'static str,
    pub owner: String,
    pub connection: String,
    pub payload: Vec<u8>,
    /// Prefer the interactive lane for foreground work without a dedicated execution class.
    pub interactive: bool,
    pub policy: JobPolicy,
}

#[derive(Clone, Copy)]
pub struct JobPolicy {
    pub capacity: u32,
    pub max_attempts: u32,
    pub timeout_secs: u32,
}

#[derive(Clone, Debug, Serialize, ToSchema)]
pub struct TrackedStatus {
    pub id: Uuid,
    pub owner: String,
    pub connection: String,
    pub state: String,
    /// Failed or abandoned runs. Successful pages and deferrals do not count.
    pub attempts: i32,
    pub progress: u64,
    pub result: Option<Value>,
    pub error: Option<String>,
}

#[async_trait]
pub trait TrackedJobs: Send + Sync {
    fn register_tracked(&self, kind: &'static str, handler: TrackedHandler);
    async fn submit(&self, job: Submission) -> ApiResult<Uuid>;
    /// Reuse the job for the same kind, owner and key, or return a conflict if its fingerprint differs.
    async fn submit_once(&self, job: Submission, key: &str, fingerprint: &str) -> ApiResult<Uuid>;
    async fn tracked(&self, id: Uuid, owner: &str) -> ApiResult<TrackedStatus>;
    async fn tracked_input(&self, id: Uuid, owner: &str) -> ApiResult<Vec<u8>>;
    async fn cancel_tracked(&self, id: Uuid, owner: &str) -> ApiResult<TrackedStatus>;
    async fn retry_tracked(
        &self,
        id: Uuid,
        owner: &str,
        policy: JobPolicy,
    ) -> ApiResult<TrackedStatus>;
    async fn page(&self, id: Uuid, owner: &str, page: u64) -> ApiResult<Value>;
}

crate::port!(dyn TrackedJobs, "TrackedJobs");

/// Enqueue the job, or execute it immediately if there's no queue.
///
/// The fallback works this way, not by “silently dropping” the job: an application without a queue
/// plugin should work as before, not worse.
pub async fn enqueue<F, Fut>(platform: &crate::AppState, kind: &str, payload: Vec<u8>, inline: F)
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = anyhow::Result<()>>,
{
    if let Some(q) = platform.get::<dyn JobQueue>() {
        match q.enqueue(kind, payload).await {
            Ok(()) => return,
            // The queue is available but couldn't accept the job (the database failed). Handle it
            // ourselves; that's better than losing work because of a middleman.
            Err(e) => tracing::warn!("queue did not accept {kind}: {e}; running immediately"),
        }
    }
    if let Err(e) = inline().await {
        tracing::warn!("{kind}: {e}");
    }
}
