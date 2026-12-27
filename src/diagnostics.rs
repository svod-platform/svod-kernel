//! Optional, read-only operational probes registered by static plugin ID.
use std::collections::BTreeMap;

use serde::Serialize;
use utoipa::ToSchema;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
#[schema(as = OperationalStatus)]
pub enum Status {
    Healthy,
    Degraded,
    Down,
    Quarantined,
    Stopped,
    Stale,
    NotLoaded,
    Unknown,
}

/// Use stable identifiers and numeric readings only, never raw errors, credentials or payloads.
#[derive(Serialize, ToSchema)]
#[schema(as = OperationalCheck)]
pub struct Check {
    pub target: String,
    pub status: Status,
    pub metrics: BTreeMap<String, i64>,
}

impl Check {
    pub fn new(target: impl Into<String>, status: Status) -> Self {
        Self {
            target: target.into(),
            status,
            metrics: BTreeMap::new(),
        }
    }

    pub fn measure(mut self, name: &str, value: i64) -> Self {
        self.metrics.insert(name.into(), value);
        self
    }

    pub fn freshness(target: impl Into<String>, age: i64, max_age: i64) -> Self {
        let status = if age < 0 {
            Status::Unknown
        } else if age > max_age {
            Status::Stale
        } else {
            Status::Healthy
        };
        Self::new(target, status)
            .measure("age_seconds", age)
            .measure("max_age_seconds", max_age)
    }
}

#[async_trait::async_trait]
pub trait Probe: Send + Sync {
    async fn check(&self, max_age_seconds: i64) -> anyhow::Result<Vec<Check>>;
}

crate::port!(dyn Probe, "OperationalProbe");
