//! SVOD service registry.
//!
//! The core does NOT know about ports belonging to specific plugins. The owner declares the port
//! trait (`ObjectRepo` for the catalog, `UserRepo` for authentication, …), and the host registers
//! its implementation at startup. A plugin retrieves the implementation by type.
//!
//! Previously, the aggregate trait `Repo` inherited all 13 ports. This forced the core to know the
//! domains of every plugin and made moving ports impossible. The registry breaks that coupling: the
//! core uses only `TypeId` and the port's string name from the manifest.
use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::Arc;

use crate::authorship::Authorship;

type Services = HashMap<TypeId, Box<dyn Any + Send + Sync>>;

/// Service registry: port implementations registered by the host at startup.
///
/// Stores `Arc<dyn Port>` under the key `TypeId::of::<dyn Port>()`. Also tracks the NAMES of
/// provided ports; plugin manifests declare dependencies by these names, and
/// [`PluginRegistry`](crate::plugin::PluginRegistry) checks them at startup.
#[derive(Default)]
pub struct Platform {
    services: Services,
    named_services: HashMap<String, Services>,
    authorship: Vec<Arc<dyn Authorship>>,
    provided: Vec<&'static str>,
    readiness_probes: Vec<Arc<dyn ReadinessProbe>>,
}

/// Check a required dependency. The host enforces the timeout.
#[async_trait::async_trait]
pub trait ReadinessProbe: Send + Sync {
    async fn is_ready(&self) -> bool;
}

/// Platform port: declare the service type and its name ONCE.
///
/// Previously, a port was registered twice: the implementation by type (`provide::<dyn UserRepo>`)
/// and its name as a separate string, repeated in the manifest. They could silently diverge—and
/// already had: a string literal had appeared among the entry manifest constants. Now the name is
/// derived from the type, so “declared one, registered another” does not compile.
pub trait Port: Send + Sync + 'static {
    /// Port name, used in both the registry and plugin manifests.
    const NAME: &'static str;
}

/// Declare a type as a platform port: `port!(dyn UserRepo, "UserRepo");`
#[macro_export]
macro_rules! port {
    ($t:ty, $name:literal) => {
        impl $crate::platform::Port for $t {
            const NAME: &'static str = $name;
        }
    };
}

impl Platform {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_readiness_probe(&mut self, probe: Arc<dyn ReadinessProbe>) {
        self.readiness_probes.push(probe);
    }

    pub fn readiness_probes(&self) -> &[Arc<dyn ReadinessProbe>] {
        &self.readiness_probes
    }

    /// Register a port implementation. Its name comes from the type (`Port::NAME`).
    pub fn provide<T: ?Sized + Port>(&mut self, svc: Arc<T>) -> &mut Self {
        Self::record_authorship(&mut self.authorship, &svc);
        self.services.insert(TypeId::of::<T>(), Box::new(svc));
        self.provided.push(T::NAME);
        self
    }

    /// Return the port implementation if registered.
    pub fn get<T: ?Sized + Send + Sync + 'static>(&self) -> Option<Arc<T>> {
        self.services
            .get(&TypeId::of::<T>())
            .and_then(|b| b.downcast_ref::<Arc<T>>())
            .cloned()
    }

    /// Register a named implementation. The name must remain stable once it has been stored in data
    /// references.
    pub fn provide_named<T: ?Sized + Port>(
        &mut self,
        name: impl Into<String>,
        svc: Arc<T>,
    ) -> anyhow::Result<()> {
        let name = name.into();
        anyhow::ensure!(
            !name.trim().is_empty(),
            "port implementation name “{}” is empty",
            T::NAME
        );
        match self
            .named_services
            .entry(name.clone())
            .or_default()
            .entry(TypeId::of::<T>())
        {
            Entry::Vacant(entry) => {
                Self::record_authorship(&mut self.authorship, &svc);
                entry.insert(Box::new(svc));
                Ok(())
            }
            Entry::Occupied(_) => anyhow::bail!(
                "port implementation “{name}” “{}” is already registered",
                T::NAME
            ),
        }
    }

    fn record_authorship<T: ?Sized + Port>(providers: &mut Vec<Arc<dyn Authorship>>, svc: &Arc<T>) {
        if let Some(svc) = (svc as &dyn Any).downcast_ref::<Arc<dyn Authorship>>() {
            providers.push(Arc::clone(svc));
        }
    }

    pub(crate) fn authorship_providers(&self) -> &[Arc<dyn Authorship>] {
        &self.authorship
    }

    /// Get a specific implementation by the name in a saved reference.
    pub fn get_named<T: ?Sized + Port>(&self, name: &str) -> Option<Arc<T>> {
        self.named_services
            .get(name)?
            .get(&TypeId::of::<T>())?
            .downcast_ref::<Arc<T>>()
            .cloned()
    }

    /// Select an implementation for a new record, in preference order. Returns the name to save
    /// alongside the record key.
    pub fn select_named<'a, T: ?Sized + Port>(
        &self,
        candidates: &[&'a str],
    ) -> Option<(&'a str, Arc<T>)> {
        candidates
            .iter()
            .find_map(|&name| self.get_named::<T>(name).map(|svc| (name, svc)))
    }

    /// Port implementation; panics with a clear message if none is registered.
    ///
    /// Called while building the plugin context—that is, at STARTUP, not in a request handler. A
    /// missing dependency must fail startup, not surface in production. The set is also checked
    /// against the manifest.
    pub fn require<T: ?Sized + Send + Sync + 'static>(&self) -> Arc<T> {
        self.get::<T>().unwrap_or_else(|| {
            panic!(
                "port {} not provided: host did not register an implementation (available: {})",
                std::any::type_name::<T>(),
                self.provided.join(", ")
            )
        })
    }

    /// Names of registered ports (for manifest checks and `/config`).
    pub fn provided(&self) -> &[&'static str] {
        &self.provided
    }

    /// Whether a port with this name is provided.
    pub fn has(&self, name: &str) -> bool {
        self.provided.contains(&name)
    }
}

// ── Startup facts queried by plugins and the interface ────────────────────

/// Installation facts: values that hold for the entire run and that ANY plugin can query.
///
/// Previously, this lived in the host configuration, so the plugin had to receive the fields it
/// needed as parameters—in other words, the shell knew what mattered to whom (the initial setup
/// screen required ten arguments from it). Now the plugin asks for itself.
#[derive(Debug, Clone, Copy, Default)]
pub struct Install {
    /// Production mode (`PROD_MODE=true`): strict invariants, no demo stubs.
    pub prod_mode: bool,
    /// Whether to seed the installation with initial data.
    pub demo_data: bool,
    /// The host provided a shared PostgreSQL pool.
    pub database: bool,
    /// CORS is restricted to an explicit list of origins.
    pub cors_locked: bool,
}

/// The set of enabled plugins—for `/config` and checks like “is this enabled?”
///
/// A service, not a global: two applications in one process may be built with different plugin
/// sets, and a shared list would make `/config` return false information for one of them.
#[derive(Debug, Clone, Default)]
pub struct EnabledPlugins(pub Vec<String>);

impl Platform {
    /// Installation facts (defaults, unless the application provides them).
    pub fn install(&self) -> Install {
        self.get::<Install>().map(|i| *i).unwrap_or_default()
    }

    /// Whether this is a demo installation.
    pub fn demo_data(&self) -> bool {
        self.install().demo_data
    }

    /// Whether the installation is in production mode.
    pub fn prod_mode(&self) -> bool {
        self.install().prod_mode
    }

    /// Enabled plugins.
    pub fn enabled_plugins(&self) -> Vec<String> {
        self.get::<EnabledPlugins>()
            .map(|p| p.0.clone())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    trait Greeter: Send + Sync {
        fn hi(&self) -> &'static str;
    }
    // The port name is declared alongside the type—there is no second source of truth.
    crate::port!(dyn Greeter, "Greeter");

    struct Ru;
    impl Greeter for Ru {
        fn hi(&self) -> &'static str {
            "hi"
        }
    }

    #[test]
    fn port_name_comes_from_the_type() {
        // The registry name is the same as the one declared on the type; they cannot drift apart.
        assert_eq!(<dyn Greeter as Port>::NAME, "Greeter");
        let mut p = Platform::new();
        p.provide::<dyn Greeter>(Arc::new(Ru));
        assert_eq!(p.provided(), [<dyn Greeter as Port>::NAME]);
    }

    #[test]
    fn provides_and_resolves_by_type() {
        let mut p = Platform::new();
        p.provide::<dyn Greeter>(Arc::new(Ru));
        assert_eq!(p.require::<dyn Greeter>().hi(), "hi");
        assert!(p.has("Greeter"));
    }

    #[test]
    fn replacing_an_ordinary_port_drops_the_old_provider() {
        let mut p = Platform::new();
        let first: Arc<dyn Greeter> = Arc::new(Ru);
        let old = Arc::downgrade(&first);
        p.provide(first);
        p.provide::<dyn Greeter>(Arc::new(Ru));
        assert!(old.upgrade().is_none());
    }

    #[test]
    fn missing_port_is_absent() {
        let p = Platform::new();
        assert!(p.get::<dyn Greeter>().is_none());
        assert!(!p.has("Greeter"));
    }

    #[test]
    fn named_choice_keeps_identity_after_preference_changes() -> anyhow::Result<()> {
        struct En;
        impl Greeter for En {
            fn hi(&self) -> &'static str {
                "hello"
            }
        }

        let mut p = Platform::new();
        p.provide_named::<dyn Greeter>("ru", Arc::new(Ru))?;
        p.provide_named::<dyn Greeter>("en", Arc::new(En))?;
        assert!(p.get::<dyn Greeter>().is_none());
        assert!(!p.has("Greeter"));
        assert!(p.get_named::<dyn Greeter>("missing").is_none());
        assert!(p.provide_named::<dyn Greeter>("ru", Arc::new(En)).is_err());

        let (saved_name, first) = p
            .select_named::<dyn Greeter>(&["missing", "ru", "en"])
            .ok_or_else(|| anyhow::anyhow!("no Russian greeter"))?;
        assert_eq!((saved_name, first.hi()), ("ru", "hi"));
        let (new_name, new) = p
            .select_named::<dyn Greeter>(&["en", "ru"])
            .ok_or_else(|| anyhow::anyhow!("no English greeter"))?;
        assert_eq!((new_name, new.hi()), ("en", "hello"));
        assert_eq!(
            p.get_named::<dyn Greeter>(saved_name).map(|g| g.hi()),
            Some("hi")
        );
        Ok(())
    }
}

crate::port!(Install, "Install");
crate::port!(EnabledPlugins, "EnabledPlugins");
