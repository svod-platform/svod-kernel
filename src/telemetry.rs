//! Process-local telemetry. Callers must use operation names and labels, never request data.
use std::{
    collections::HashMap,
    fmt::Write,
    future::Future,
    sync::{Arc, LazyLock, Mutex, PoisonError},
    time::Duration,
};

use serde::Serialize;
use uuid::Uuid;

const MAX_OPERATIONS: usize = 32;
const MAX_COMPONENTS: usize = 32;
const BUCKETS_MS: [u64; 8] = [1, 5, 10, 25, 100, 500, 1_000, 10_000];
static METRICS: LazyLock<Mutex<Registry>> = LazyLock::new(Mutex::default);

#[derive(Clone, Default, Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ObservabilityMetric)]
pub struct Metric {
    calls: u64,
    errors: u64,
    duration_micros: u64,
    #[schema(value_type = Vec<u64>)]
    latency_buckets: [u64; BUCKETS_MS.len()],
    counter: u64,
    gauge: Option<i64>,
}

#[derive(Default)]
struct Registry(HashMap<&'static str, HashMap<String, Metric>>);

fn label_valid(label: &str) -> bool {
    (1..=64).contains(&label.len())
        && label
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
}

impl Registry {
    fn metric(&mut self, operation: &'static str, component: &str) -> &mut Metric {
        let operation = if !label_valid(operation)
            || (self.0.len() >= MAX_OPERATIONS && !self.0.contains_key(operation))
        {
            "other"
        } else {
            operation
        };
        let components = self.0.entry(operation).or_default();
        let component = if !label_valid(component)
            || (components.len() >= MAX_COMPONENTS && !components.contains_key(component))
        {
            "other"
        } else {
            component
        };
        if components.contains_key(component) {
            match components.get_mut(component) {
                Some(metric) => metric,
                None => unreachable!("component was just found"),
            }
        } else {
            components.entry(component.to_owned()).or_default()
        }
    }
}

fn update(operation: &'static str, component: &str, f: impl FnOnce(&mut Metric)) {
    let mut registry = METRICS.lock().unwrap_or_else(PoisonError::into_inner);
    f(registry.metric(operation, component));
}

/// Record a completed call. `component` must not contain tenant IDs, input data or paths.
pub fn observe(operation: &'static str, component: &str, duration: Duration, success: bool) {
    update(operation, component, |m| {
        m.calls = m.calls.saturating_add(1);
        m.errors = m.errors.saturating_add(u64::from(!success));
        let micros = duration.as_micros().min(u128::from(u64::MAX)) as u64;
        m.duration_micros = m.duration_micros.saturating_add(micros);
        for (limit, total) in BUCKETS_MS.into_iter().zip(&mut m.latency_buckets) {
            if duration <= Duration::from_millis(limit) {
                *total = total.saturating_add(1);
            }
        }
    });
}

/// Increment an aggregate such as query cost, rows, or discarded events.
pub fn count(operation: &'static str, component: &str, value: u64) {
    update(operation, component, |m| {
        m.counter = m.counter.saturating_add(value)
    });
}

/// Set a process-level measurement, using a fixed operation and component.
pub fn gauge(operation: &'static str, component: &str, value: i64) {
    update(operation, component, |m| m.gauge = Some(value));
}

/// Change an activity gauge when a resource lease is acquired or released.
pub fn add_gauge(operation: &'static str, component: &str, delta: i64) {
    update(operation, component, |m| {
        m.gauge = Some(m.gauge.unwrap_or(0).saturating_add(delta));
    });
}

#[derive(Serialize, utoipa::ToSchema)]
#[serde(rename_all = "camelCase")]
#[schema(as = ObservabilitySnapshot)]
pub struct Snapshot {
    #[schema(value_type = Vec<u64>)]
    latency_bucket_bounds_ms: [u64; BUCKETS_MS.len()],
    series: Vec<Series>,
}

#[derive(Serialize, utoipa::ToSchema)]
#[schema(as = ObservabilitySeries)]
pub struct Series {
    operation: &'static str,
    component: String,
    #[serde(flatten)]
    metric: Metric,
}

pub fn snapshot() -> Snapshot {
    let mut series: Vec<_> = METRICS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .0
        .iter()
        .flat_map(|(&operation, components)| {
            components.iter().map(move |(component, metric)| Series {
                operation,
                component: component.clone(),
                metric: metric.clone(),
            })
        })
        .collect();
    series.sort_unstable_by(|a, b| (a.operation, &a.component).cmp(&(b.operation, &b.component)));
    Snapshot {
        latency_bucket_bounds_ms: BUCKETS_MS,
        series,
    }
}

impl Snapshot {
    pub fn prometheus(&self) -> String {
        let calls = || self.series.iter().filter(|s| s.metric.calls > 0);
        let mut text = String::from("# TYPE svod_operation_errors_total counter\n");
        for s in calls() {
            let _ = writeln!(
                text,
                "svod_operation_errors_total{{{s}}} {}",
                s.metric.errors
            );
        }
        text.push_str("# TYPE svod_operation_duration_seconds histogram\n");
        for s in calls() {
            let m = &s.metric;
            for (limit, count) in BUCKETS_MS.into_iter().zip(m.latency_buckets) {
                let _ = writeln!(
                    text,
                    "svod_operation_duration_seconds_bucket{{{s},le=\"{}\"}} {count}",
                    limit as f64 / 1000.0
                );
            }
            let _ = writeln!(
                text,
                "svod_operation_duration_seconds_bucket{{{s},le=\"+Inf\"}} {}\n\
                 svod_operation_duration_seconds_sum{{{s}}} {}.{:06}\n\
                 svod_operation_duration_seconds_count{{{s}}} {}",
                m.calls,
                m.duration_micros / 1_000_000,
                m.duration_micros % 1_000_000,
                m.calls,
            );
        }
        text.push_str("# TYPE svod_operation_value_total counter\n");
        for s in &self.series {
            if s.metric.counter > 0 {
                let _ = writeln!(
                    text,
                    "svod_operation_value_total{{{s}}} {}",
                    s.metric.counter
                );
            }
        }
        text.push_str("# TYPE svod_operation_gauge gauge\n");
        for s in &self.series {
            if let Some(value) = s.metric.gauge {
                let _ = writeln!(text, "svod_operation_gauge{{{s}}} {value}");
            }
        }
        text
    }
}

impl std::fmt::Display for Series {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "operation=\"{}\",component=\"{}\"",
            self.operation, self.component
        )
    }
}

pub use svod_tracing as trace;

/// Scope the `x-request-id` correlation ID, independent of W3C trace context.
pub async fn with_trace_id<T>(id: Uuid, future: impl Future<Output = T>) -> T {
    trace::with_request_id(Some(id), future).await
}

/// The `x-request-id` correlation ID, not the W3C trace ID. Detached tasks do not inherit it.
pub fn trace_id() -> Option<Uuid> {
    trace::request_id()
}

/// A verified department from trusted authentication middleware, if available.
/// Never construct this extension from a client-supplied header.
#[derive(Clone)]
pub struct RequestDepartment(pub Arc<str>);

/// Marks an SSE response whose connection quota is enforced by its producer.
#[derive(Clone, Copy)]
pub struct ManagedSse;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arbitrary_components_overflow_without_losing_counts() {
        let mut registry = Registry::default();
        for i in 0..MAX_COMPONENTS + 2 {
            registry.metric("redis_test", &i.to_string()).counter += 1;
        }
        registry.metric("redis_test", "0").counter += 1;
        registry.metric("redis_test", "\"\nprivate").counter += 1;
        let components = &registry.0["redis_test"];
        assert_eq!(components.len(), MAX_COMPONENTS + 1);
        assert_eq!(components["other"].counter, 3);
        assert_eq!(components["0"].counter, 2);
    }

    #[tokio::test]
    async fn concurrent_request_contexts_are_isolated() {
        let a = Uuid::new_v4();
        let b = Uuid::new_v4();
        let check = |id| {
            with_trace_id(id, async {
                tokio::task::yield_now().await;
                trace_id()
            })
        };
        assert_eq!(tokio::join!(check(a), check(b)), (Some(a), Some(b)));
        assert_eq!(trace_id(), None);
    }
}
