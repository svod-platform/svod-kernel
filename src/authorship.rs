//! Transfer authorship when a login changes.
//!
//! Each module updates its own records: the catalog transfers objects, and the notification module
//! changes the recipient.

/// Transfer authorship when a login changes, for example when switching from a password to OIDC.
///
/// Core contract; the data owner (catalog) provides the implementation.
#[async_trait::async_trait]
pub trait Authorship: Send + Sync {
    /// Transfer authorship from one identity to another. Returns the number of affected records.
    async fn reassign(&self, from: String, to: String) -> u64;
}

/// Call all providers in registration order and sum their results. Returns 0 if there are no
/// providers. Returns `u64::MAX` if the sum does not fit in `u64`.
pub async fn reassign(p: &crate::AppState, from: String, to: String) -> u64 {
    let Some((last, rest)) = p.authorship_providers().split_last() else {
        return 0;
    };
    let mut moved = 0u64;
    for provider in rest {
        moved = moved.saturating_add(provider.reassign(from.clone(), to.clone()).await);
    }
    moved.saturating_add(last.reassign(from, to).await)
}

crate::port!(dyn Authorship, "Authorship");

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tokio::sync::Mutex;

    use super::*;
    use crate::platform::{Platform, Port};

    type Calls = Arc<Mutex<Vec<(&'static str, String, String)>>>;

    struct Recorder {
        id: &'static str,
        moved: u64,
        calls: Calls,
    }

    #[async_trait::async_trait]
    impl Authorship for Recorder {
        async fn reassign(&self, from: String, to: String) -> u64 {
            self.calls.lock().await.push((self.id, from, to));
            self.moved
        }
    }

    fn recorder(calls: &Calls, id: &'static str, moved: u64) -> Arc<dyn Authorship> {
        Arc::new(Recorder {
            id,
            moved,
            calls: Arc::clone(calls),
        })
    }

    async fn rename(p: &crate::AppState) -> u64 {
        reassign(p, "old".into(), "new".into()).await
    }

    #[tokio::test]
    async fn reassign_with_no_provider_or_one_provider() {
        assert_eq!(rename(&Arc::new(Platform::new())).await, 0);

        let calls = Calls::default();
        let mut p = Platform::new();
        p.provide(recorder(&calls, "catalog", 2));
        assert_eq!(rename(&Arc::new(p)).await, 2);
        assert_eq!(
            *calls.lock().await,
            [("catalog", String::from("old"), String::from("new"))],
        );
    }

    #[tokio::test]
    async fn reassign_visits_all_registrations_without_changing_lookup() -> anyhow::Result<()> {
        let calls = Calls::default();
        let mut p = Platform::new();
        let named = recorder(&calls, "named", 0);
        let last = recorder(&calls, "notifications", 3);
        let name = <dyn Authorship as Port>::NAME;
        p.provide(recorder(&calls, "catalog", 2));
        p.provide_named("custom", Arc::clone(&named))?;
        assert!(
            p.provide_named("custom", recorder(&calls, "rejected", 10))
                .is_err()
        );
        p.provide(Arc::clone(&last));

        assert_eq!(p.provided(), [name, name]);
        assert!(Arc::ptr_eq(&p.require::<dyn Authorship>(), &last));
        assert!(
            p.get_named::<dyn Authorship>("custom")
                .is_some_and(|svc| Arc::ptr_eq(&svc, &named))
        );
        assert_eq!(rename(&Arc::new(p)).await, 5);
        assert_eq!(
            *calls.lock().await,
            [
                ("catalog", String::from("old"), String::from("new")),
                ("named", String::from("old"), String::from("new")),
                ("notifications", String::from("old"), String::from("new")),
            ],
        );
        Ok(())
    }

    #[tokio::test]
    async fn reassign_saturates_overflow_without_skipping_later_providers() {
        let calls = Calls::default();
        let mut p = Platform::new();
        p.provide(recorder(&calls, "first", u64::MAX));
        p.provide(recorder(&calls, "second", 1));
        p.provide(recorder(&calls, "last", 1));

        assert_eq!(rename(&Arc::new(p)).await, u64::MAX);
        assert_eq!(calls.lock().await.last().map(|call| call.0), Some("last"));
    }
}
