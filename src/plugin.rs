//! The platform plugin system (Phase 0).
//!
//! A plugin is a module/crate that implements the [`Plugin`] trait. It contributes its own HTTP
//! routes and navigation items, and the host (`app::build_app`) builds the router from **enabled**
//! plugins. Plugins can be enabled or disabled at runtime through configuration
//! (`PLUGINS_DISABLED`), without changing the code; adding a NEW plugin requires a rebuild (the
//! agreed compiled model).
//!
//! For now, plugins live as modules within the crate (`crate::plugins::*`). The trait is the
//! boundary; physically extracting them into separate crates will be a mechanical step once the
//! shared core (domain/bus/auth session) moves to `svod-kernel`. OpenAPI and migrations remain
//! centralized for this iteration (aggregation from plugins is a later stage).
use std::collections::{BTreeMap, HashMap, HashSet};

use axum::Router;

use crate::AppState;

#[derive(Clone, Copy, Debug)]
pub struct Permission {
    pub key: &'static str,
    pub description: &'static str,
}

impl Permission {
    pub const fn new(key: &'static str, description: &'static str) -> Self {
        Self { key, description }
    }
}

/// Each active action has exactly one owner in this application.
#[derive(Default)]
pub struct StaticPermissions(BTreeMap<&'static str, (&'static str, &'static str)>);
crate::port!(StaticPermissions, "StaticPermissions");

impl StaticPermissions {
    pub fn new<'a>(
        entries: impl IntoIterator<Item = (&'static str, &'a [Permission])>,
    ) -> anyhow::Result<Self> {
        let mut registry = Self::default();
        for (owner, declarations) in entries {
            for &Permission { key, description } in declarations {
                anyhow::ensure!(
                    key.len() <= 128
                        && key != crate::authz::caps::ADMIN
                        && !key.starts_with("integrations.")
                        && key.split('.').all(|segment| !segment.is_empty()
                            && segment
                                .bytes()
                                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')))
                        && !description.is_empty()
                        && description.len() <= 512
                        && description.trim() == description
                        && !description.chars().any(char::is_control),
                    "Invalid permission '{key}' declared by {owner}"
                );
                if let Some((previous, _)) = registry.0.insert(key, (owner, description)) {
                    anyhow::bail!("Permission '{key}' declared by both {previous} and {owner}");
                }
            }
        }
        Ok(registry)
    }

    pub fn contains(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&'static str, Permission)> + '_ {
        self.0
            .iter()
            .map(|(&key, &(owner, description))| (owner, Permission { key, description }))
    }
}

/// Plugin manifest: identifier, dependencies, and whether it is enabled by default.
#[derive(Clone, Debug)]
pub struct PluginDep {
    /// The identifier of the required plugin.
    pub id: &'static str,
    /// The range of versions of that plugin that this plugin is compatible with.
    pub version: &'static str,
}

pub struct PluginManifest {
    /// Stable identifier (Latin characters, kebab/snake case), used by the toggle and `/config`.
    pub id: &'static str,
    /// Human-readable name (for logs/admin UI).
    pub name: &'static str,
    /// The plugin's own version (`env!("CARGO_PKG_VERSION")`).
    ///
    /// Plugins are versioned INDEPENDENTLY: each has its own release cycle, and the application is
    /// built from compatible versions. This field is also checked for dependencies.
    pub version: &'static str,
    /// Core version requirement—a semver range (`">=0.1, <0.2"`).
    ///
    /// The core is the plugin contract: incompatible changes must be caught at STARTUP with a clear
    /// message, not turn into unexpected behavior.
    pub kernel: &'static str,
    /// Plugins this one depends on, with a version range for each.
    pub deps: &'static [PluginDep],
    /// Whether enabled by default (unless explicitly disabled).
    pub default_enabled: bool,
    /// Ports the plugin requires: names (`ObjectRepo`, `BlobStore`…). Checked at STARTUP against
    /// the service registry—an unsatisfied dependency fails startup with a clear message instead of
    /// surfacing in production.
    pub requires: &'static [&'static str],
    /// PORTS the plugin adds to the service registry. Checked against reality at startup: the
    /// manifest must not promise anything that is not there.
    pub provides: &'static [&'static str],
    /// Module capability labels for the log, such as `config` and `settings`. Unlike ports, they do
    /// not need to be registered in the service registry.
    pub features: &'static [&'static str],
}

/// Per-request contributions to the product specification from live connections.
#[async_trait::async_trait]
pub trait LiveOpenApi: Send + Sync {
    async fn extend(
        &self,
        state: &AppState,
        user: &crate::domain::access::AuthUser,
        spec: &mut utoipa::openapi::OpenApi,
    ) -> crate::error::ApiResult<()>;
}
crate::port!(dyn LiveOpenApi, "LiveOpenApi");

/// The plugin's contribution to navigation (menu item metadata for the frontend).
///
/// The frontend gets the list of enabled plugins from `/config` and builds the menu itself; this is
/// the server-side declaration for server-driven navigation/auditing.
#[derive(Clone, Debug)]
pub struct NavContribution {
    /// SPA path (e.g. `/notifications`).
    pub path: &'static str,
    /// Icon (PrimeIcons class).
    pub icon: &'static str,
    /// Label i18n key.
    pub label_key: &'static str,
    /// Menu group (e.g. `showcase`/`work`).
    pub group: &'static str,
    /// Minimum role required to show the item (`None` means any authenticated user).
    pub requires_role: Option<&'static str>,
}

/// Platform plugin contract. Plugin lifecycle: phases run in this order, and each phase has its own
/// available resources.
///
/// The order was previously undocumented, and mistakes fail silently: a plugin that read another
/// plugin's port too early got a startup panic rather than an error—or worse, a default value.
///
/// | Phase | What is available | What is not available yet |
/// |---|---|---|
/// | [`Plugin::provide_ports`] | Register its OWN ports, read what the application provided (schema, role model, installation facts), populate empty storage | Ports from OTHER plugins: they register in this same phase, with no guaranteed order |
/// | [`Plugin::wire`] | Everything in the registry: the registry is built and validated | Effective settings—they are read from the database later |
/// | [`Plugin::configure`] | Settings (and again after each save in the admin UI) | — |
///
/// Between `provide_ports` and `wire`, the host validates manifests: declared `requires` must be
/// provided, and declared `provides` must actually be registered.
#[async_trait::async_trait]
pub trait Plugin: Send + Sync {
    /// Plugin manifest.
    fn manifest(&self) -> PluginManifest;
    /// Actions that can be assigned through RBAC while this module is enabled.
    fn permissions(&self) -> &'static [Permission] {
        &[]
    }
    /// Plugin sub-router (without applied state—the host applies one shared state).
    fn routes(&self) -> Router<AppState>;
    /// Navigation contribution (empty by default).
    fn nav(&self) -> Vec<NavContribution> {
        Vec::new()
    }

    /// Connect storage, run its migrations, and register ports. A plugin using host storage
    /// declares `HostStorage` in `requires`. Called once at startup, before `wire`.
    async fn provide_ports(&self, _platform: &mut crate::platform::Platform) -> anyhow::Result<()> {
        Ok(())
    }

    /// Connect its own platform SHIMS.
    ///
    /// Shims (`directory`, `suggestions`, `authorship`, `events::notify`) are core contracts that
    /// must be implemented by something. The host used to implement them, which meant it knew that
    /// the catalog provided value suggestions and the sign-in plugin provided the people directory.
    /// Now the plugin declares this itself, and the host simply calls the hook.
    ///
    /// Called exactly ONCE at startup, after ports have been registered in the service registry.
    fn wire(&self, _platform: &crate::AppState) {}

    /// Apply platform settings to itself.
    ///
    /// At startup and after settings are saved, each plugin reads its own fields.
    fn configure(&self, _platform: &AppState, _settings: &crate::domain::settings::Settings) {}

    /// Plugin SQL migrations for PostgreSQL managed by the host.
    fn migrations(&self) -> &'static [crate::migrations::Migration] {
        &[]
    }

    /// Plugin-contributed OpenAPI: paths and schemas.
    ///
    /// Each module describes its routes and DTOs; the host combines the descriptions.
    fn openapi(&self) -> Option<utoipa::openapi::OpenApi> {
        None
    }
}

/// Plugin registry: stores registered plugins and the set of disabled plugins, resolves effective
/// enabled status (including dependencies), and builds the router.
pub struct PluginRegistry {
    plugins: Vec<Box<dyn Plugin>>,
    disabled: HashSet<String>,
}

impl PluginRegistry {
    /// Create a new registry. `disabled` contains IDs explicitly disabled in the config.
    pub fn new(disabled: impl IntoIterator<Item = String>) -> Self {
        Self {
            plugins: Vec::new(),
            disabled: disabled.into_iter().collect(),
        }
    }

    /// Register a plugin.
    pub fn register(&mut self, plugin: Box<dyn Plugin>) -> &mut Self {
        self.plugins.push(plugin);
        self
    }

    /// Whether a plugin is effectively disabled: explicitly disabled, disabled by default, or
    /// disabled because any of its dependencies is disabled (transitively).
    fn is_effectively_disabled(&self, id: &str) -> bool {
        let mut off: HashSet<String> = self.disabled.clone();
        for p in &self.plugins {
            let m = p.manifest();
            if !m.default_enabled {
                off.insert(m.id.to_string());
            }
        }
        // Propagate to dependents until stable (the number of plugins is small).
        loop {
            let mut changed = false;
            for p in &self.plugins {
                let m = p.manifest();
                if off.contains(m.id) {
                    continue;
                }
                if m.deps.iter().any(|d| off.contains(d.id)) {
                    off.insert(m.id.to_string());
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        off.contains(id)
    }

    /// Enabled plugins.
    pub fn enabled(&self) -> Vec<&dyn Plugin> {
        self.plugins
            .iter()
            .filter(|p| !self.is_effectively_disabled(p.manifest().id))
            .map(|b| b.as_ref())
            .collect()
    }

    /// IDs of enabled plugins (for `/config` → frontend).
    pub fn enabled_ids(&self) -> Vec<String> {
        self.enabled()
            .iter()
            .map(|p| p.manifest().id.to_string())
            .collect()
    }

    /// Router built from routes of all enabled plugins (the host applies state).
    pub fn router(&self) -> Router<AppState> {
        let mut r = Router::new();
        for p in self.enabled() {
            r = r.merge(p.routes());
        }
        r
    }

    /// Full validation of the plugin set and registered services.
    pub fn check_requirements(&self, platform: &crate::platform::Platform) -> Vec<String> {
        let mut problems = self.check_manifests();
        problems.extend(self.check_ports(platform));
        problems
    }

    /// Check enabled plugins' declarations against the registry after services are registered.
    pub fn check_ports(&self, platform: &crate::platform::Platform) -> Vec<String> {
        let mut problems = Vec::new();
        for p in self.enabled() {
            let m = p.manifest();
            for port in m.requires {
                if !platform.has(port) {
                    problems.push(format!(
                        "plugin “{}” requires port “{}”, but none was provided",
                        m.id, port
                    ));
                }
            }
            // A manifest must not lie: everything promised in `provides` must be registered.
            // Previously, this field was never checked against reality—a plugin could declare a
            // port without providing it.
            for port in m.provides {
                if !platform.has(port) {
                    problems.push(format!(
                        "plugin “{}” declared port “{}” in `provides`, but did not register it",
                        m.id, port
                    ));
                }
            }
        }
        problems
    }

    fn permissions(&self) -> anyhow::Result<StaticPermissions> {
        StaticPermissions::new(
            self.enabled()
                .into_iter()
                .map(|p| (p.manifest().id, p.permissions())),
        )
    }

    /// Validate the plugin set against manifests before opening storage and running migrations.
    pub fn check_manifests(&self) -> Vec<String> {
        let mut problems = Vec::new();
        if let Err(error) = self.permissions() {
            problems.push(error.to_string());
        }
        let mut ids = HashSet::new();
        for plugin in &self.plugins {
            let id = plugin.manifest().id;
            if !ids.insert(id) {
                problems.push(format!("plugin ID “{id}” is duplicated"));
            }
        }

        let enabled: Vec<_> = self.enabled().into_iter().map(|p| p.manifest()).collect();
        let mut providers = HashMap::new();
        for m in &enabled {
            for &port in m.provides {
                let first = *providers.entry(port).or_insert(m.id);
                if first != m.id {
                    problems.push(format!(
                        "port “{port}” declared by plugins “{first}” and “{}”",
                        m.id
                    ));
                }
            }
            match version_matches(crate::VERSION, m.kernel) {
                Ok(true) => {}
                Ok(false) => problems.push(format!(
                    "plugin “{}” {} requires core {}, but {} was built",
                    m.id,
                    m.version,
                    m.kernel,
                    crate::VERSION
                )),
                Err(e) => problems.push(format!("plugin “{}”: {e}", m.id)),
            }
            for dep in m.deps {
                match enabled.iter().find(|p| p.id == dep.id) {
                    None => problems.push(format!(
                        "plugin “{}” requires plugin “{}”, but it is disabled",
                        m.id, dep.id
                    )),
                    Some(provider) => match version_matches(provider.version, dep.version) {
                        Ok(true) => {}
                        Ok(false) => problems.push(format!(
                            "plugin “{}” requires “{}” {}, but {} is enabled",
                            m.id, dep.id, dep.version, provider.version
                        )),
                        Err(e) => problems.push(format!("plugin “{}”: {e}", m.id)),
                    },
                }
            }
        }
        problems
    }

    /// Let enabled plugins connect their seams. Build the service registry: each enabled plugin
    /// puts its ports there.
    ///
    /// Order follows plugin enablement; there must be no overlaps (a port has one owner);
    /// re-registration overwrites the previous entry.
    pub async fn provide_ports_all(
        &self,
        platform: &mut crate::platform::Platform,
    ) -> anyhow::Result<()> {
        platform.provide(std::sync::Arc::new(self.permissions()?));
        for p in self.enabled() {
            p.provide_ports(platform)
                .await
                .map_err(|e| anyhow::anyhow!("plugin “{}”: {e}", p.manifest().id))?;
        }
        Ok(())
    }

    pub fn wire_all(&self, platform: &crate::AppState) {
        for p in self.enabled() {
            p.wire(platform);
        }
    }

    /// Distribute settings to all enabled plugins.
    pub fn configure_all(&self, platform: &AppState, settings: &crate::domain::settings::Settings) {
        for p in self.enabled() {
            p.configure(platform, settings);
        }
    }

    /// Merged spec for all REGISTERED plugins (not just enabled ones: the contract describes the
    /// build surface, not the current configuration).
    pub fn openapi(&self) -> utoipa::openapi::OpenApi {
        Self::collect_openapi(self.plugins.iter().map(Box::as_ref))
    }

    /// Contract of the running server, without disabled modules and their dependents.
    pub fn enabled_openapi(&self) -> utoipa::openapi::OpenApi {
        Self::collect_openapi(self.enabled())
    }

    fn collect_openapi<'a>(
        plugins: impl IntoIterator<Item = &'a dyn Plugin>,
    ) -> utoipa::openapi::OpenApi {
        let mut doc = utoipa::openapi::OpenApiBuilder::new().build();
        for p in plugins {
            if let Some(part) = p.openapi() {
                doc.merge(part);
            }
        }
        complete_responses(&mut doc);
        doc
    }

    /// Migrations for enabled plugins: (plugin ID, its migrations). A disabled plugin does not
    /// apply its tables.
    pub fn migrations(&self) -> Vec<(&'static str, &'static [crate::migrations::Migration])> {
        self.enabled()
            .into_iter()
            .map(|p| (p.manifest().id, p.migrations()))
            .filter(|(_, m)| !m.is_empty())
            .collect()
    }

    /// Contribution of enabled plugins to navigation.
    pub fn nav(&self) -> Vec<NavContribution> {
        self.enabled().into_iter().flat_map(|p| p.nav()).collect()
    }
}

/// Common `AppError` format for Swagger and client generation. Explicit response formats in
/// individual handlers take precedence.
pub fn complete_responses(doc: &mut utoipa::openapi::OpenApi) {
    use utoipa::PartialSchema;
    use utoipa::openapi::{Content, Ref, RefOr};

    let mut uses_error_body = false;
    for item in doc.paths.paths.values_mut() {
        let ops = [
            &mut item.get,
            &mut item.put,
            &mut item.post,
            &mut item.delete,
            &mut item.options,
            &mut item.patch,
            &mut item.trace,
            &mut item.query,
        ];
        let ops = ops
            .into_iter()
            .flatten()
            .chain(item.additional_operations.values_mut())
            .map(|op| (op, true))
            .chain(item.head.iter_mut().map(|op| (op, false)));
        for (op, has_body) in ops {
            for (code, r) in op.responses.responses.iter_mut() {
                let RefOr::T(r) = r else { continue };
                if r.description.is_empty() {
                    r.description = status_description(code).to_string();
                }
                if has_body
                    && r.content.is_empty()
                    && matches!(
                        code.as_str(),
                        "400" | "401" | "403" | "404" | "409" | "422" | "500" | "502" | "503"
                    )
                {
                    uses_error_body = true;
                    r.content.insert(
                        "application/json".into(),
                        RefOr::T(Content::new(Some(Ref::from_schema_name("ErrorBody")))),
                    );
                }
            }
        }
    }
    if uses_error_body {
        doc.components
            .get_or_insert_default()
            .schemas
            .entry("ErrorBody".into())
            .or_insert_with(crate::error::ErrorBody::schema);
    }
}

fn status_description(code: &str) -> &'static str {
    match code {
        "200" => "Success",
        "201" => "Created",
        "204" => "Completed, no response body",
        "400" => "Bad request",
        "401" => "Authentication required",
        "403" => "Insufficient permissions",
        "404" => "Not found",
        "409" => "Conflict with the current state",
        "422" => "Validation failed",
        "500" => "Internal server error",
        _ => "Response",
    }
}

/// Whether the version satisfies the range (`">=0.1, <0.2"`).
fn version_matches(version: &str, req: &str) -> Result<bool, String> {
    let v: semver::Version = version
        .parse()
        .map_err(|e| format!("cannot parse version “{version}”: {e}"))?;
    let r: semver::VersionReq = req
        .parse()
        .map_err(|e| format!("cannot parse requirement “{req}”: {e}"))?;
    Ok(r.matches(&v))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dummy(PluginManifest);
    impl Plugin for Dummy {
        fn permissions(&self) -> &'static [Permission] {
            if self.0.id.starts_with("reader-") {
                const ACTIONS: &[Permission] = &[Permission::new("examples.read", "Read examples")];
                ACTIONS
            } else {
                &[]
            }
        }
        fn manifest(&self) -> PluginManifest {
            PluginManifest { ..self.0 }
        }
        fn routes(&self) -> Router<AppState> {
            Router::new()
        }
    }
    fn plug(
        id: &'static str,
        deps: &'static [PluginDep],
        default_enabled: bool,
    ) -> Box<dyn Plugin> {
        Box::new(Dummy(PluginManifest {
            id,
            name: id,
            version: "0.1.0",
            kernel: crate::VERSION,
            deps,
            default_enabled,
            requires: &[],
            provides: &[],
            features: &[],
        }))
    }

    #[test]
    fn only_enabled_owners_contribute_permissions() -> anyhow::Result<()> {
        let mut modules = PluginRegistry::new(["dependency".to_string()]);
        modules.register(plug("dependency", &[], true));
        modules.register(plug(
            "reader-dependent",
            &[PluginDep {
                id: "dependency",
                version: "0.1",
            }],
            true,
        ));
        assert!(!modules.permissions()?.contains("examples.read"));
        modules.register(plug("reader-first", &[], true));
        assert!(modules.permissions()?.contains("examples.read"));
        modules.register(plug("reader-second", &[], true));
        assert!(modules.permissions().is_err());
        assert!(!modules.check_manifests().is_empty());
        Ok(())
    }

    #[test]
    fn reserved_or_invalid_permission_keys_are_rejected() {
        for declarations in [
            &[Permission::new("admin", "Grant administration")][..],
            &[Permission::new(
                "integrations.another.view",
                "Foreign owner",
            )],
            &[Permission::new("read..all", "Invalid key")],
        ] {
            assert!(StaticPermissions::new([("examples", declarations)]).is_err());
        }
    }

    /// Incompatibilities with the core and with another plugin's version are caught at startup.
    /// This is the only check that will remain effective once plugins move to their own
    /// repositories and versioning. The phase order is fixed by a test: it is implicit, and errors
    /// in it fail silently—a plugin that accessed another plugin's port too early would get a
    /// startup panic or a default value, not an error.
    #[tokio::test]
    async fn lifecycle_phases_run_in_order() -> anyhow::Result<()> {
        use std::sync::{Arc, Mutex};

        struct Spy(Arc<Mutex<Vec<&'static str>>>);

        #[async_trait::async_trait]
        impl Plugin for Spy {
            fn manifest(&self) -> PluginManifest {
                PluginManifest {
                    id: "spy",
                    name: "spy",
                    version: "0.1.0",
                    kernel: crate::VERSION,
                    deps: &[],
                    default_enabled: true,
                    requires: &[],
                    provides: &[],
                    features: &[],
                }
            }
            fn routes(&self) -> Router<AppState> {
                Router::new()
            }
            async fn provide_ports(
                &self,
                _p: &mut crate::platform::Platform,
            ) -> anyhow::Result<()> {
                self.0
                    .lock()
                    .map_err(|e| anyhow::anyhow!("{e}"))?
                    .push("provide_ports");
                Ok(())
            }
            fn wire(&self, _p: &AppState) {
                assert!(self.0.lock().map(|mut log| log.push("wire")).is_ok());
            }
            fn configure(&self, _p: &AppState, _s: &crate::domain::settings::Settings) {
                assert!(self.0.lock().map(|mut log| log.push("configure")).is_ok());
            }
        }

        let log = Arc::new(Mutex::new(Vec::new()));
        let mut reg = PluginRegistry::new(std::iter::empty());
        reg.register(Box::new(Spy(log.clone())));

        let mut platform = crate::platform::Platform::new();
        reg.provide_ports_all(&mut platform).await?;
        assert!(
            reg.check_requirements(&platform).is_empty(),
            "manifest is checked between port registration and seam wiring"
        );
        let state: AppState = Arc::new(platform);
        reg.wire_all(&state);
        reg.configure_all(&state, &crate::domain::settings::Settings::default());

        assert_eq!(
            *log.lock().map_err(|e| anyhow::anyhow!("{e}"))?,
            ["provide_ports", "wire", "configure"],
            "phases run in the declared order"
        );
        Ok(())
    }

    /// A manifest must not promise what it does not provide: `provides` is checked against the
    /// registry.
    #[test]
    fn manifest_must_not_promise_unregistered_port() {
        let platform = crate::platform::Platform::new();
        let mut reg = PluginRegistry::new(std::iter::empty());
        reg.register(Box::new(Dummy(PluginManifest {
            id: "liar",
            name: "liar",
            version: "0.1.0",
            kernel: crate::VERSION,
            deps: &[],
            default_enabled: true,
            requires: &[],
            provides: &["Greeter"],
            features: &[],
        })));
        let problems = reg.check_requirements(&platform);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("did not register"), "{}", problems[0]);
    }

    #[test]
    fn incompatible_versions_are_reported() {
        let platform = crate::platform::Platform::new();

        let mut reg = PluginRegistry::new(std::iter::empty());
        reg.register(Box::new(Dummy(PluginManifest {
            id: "future",
            name: "future",
            version: "0.1.0",
            kernel: ">=99.0, <100.0",
            deps: &[],
            default_enabled: true,
            requires: &[],
            provides: &[],
            features: &[],
        })));
        let problems = reg.check_requirements(&platform);
        assert_eq!(problems.len(), 1, "core incompatibility — one issue");
        assert!(problems[0].contains("requires core"), "{}", problems[0]);

        let mut reg = PluginRegistry::new(std::iter::empty());
        reg.register(plug("b", &[], true));
        reg.register(Box::new(Dummy(PluginManifest {
            id: "c",
            name: "c",
            version: "0.1.0",
            kernel: crate::VERSION,
            deps: &[PluginDep {
                id: "b",
                version: ">=5.0, <6.0",
            }],
            default_enabled: true,
            requires: &[],
            provides: &[],
            features: &[],
        })));
        let problems = reg.check_requirements(&platform);
        assert_eq!(problems.len(), 1, "plugin incompatibility — one issue");
        assert!(
            problems[0].contains("but 0.1.0 is enabled"),
            "{}",
            problems[0]
        );
    }

    #[test]
    fn duplicate_plugin_id_is_rejected_even_if_disabled() {
        let mut reg = PluginRegistry::new(["duplicate".to_string()]);
        reg.register(plug("duplicate", &[], true));
        reg.register(plug("duplicate", &[], true));

        let problems = reg.check_requirements(&crate::platform::Platform::new());
        assert_eq!(problems, ["plugin ID “duplicate” is duplicated"]);
    }

    #[test]
    fn only_active_plugins_can_conflict_as_port_providers() {
        struct Store;
        crate::port!(Store, "ExampleStore");
        let mut platform = crate::platform::Platform::new();
        platform.provide(std::sync::Arc::new(Store));

        for disabled in [vec![], vec!["s3".to_string()]] {
            let expects_conflict = disabled.is_empty();
            let mut reg = PluginRegistry::new(disabled);
            for id in ["files", "s3"] {
                reg.register(Box::new(Dummy(PluginManifest {
                    provides: &["ExampleStore"],
                    ..plug(id, &[], true).manifest()
                })));
            }

            let problems = reg.check_requirements(&platform);
            if expects_conflict {
                assert_eq!(
                    problems,
                    ["port “ExampleStore” declared by plugins “files” and “s3”"]
                );
            } else {
                assert!(problems.is_empty(), "{problems:?}");
            }
        }
    }

    #[test]
    fn disabled_plugin_is_excluded() {
        let mut reg = PluginRegistry::new(["b".to_string()]);
        reg.register(plug("a", &[], true));
        reg.register(plug("b", &[], true));
        assert_eq!(reg.enabled_ids(), vec!["a".to_string()]);
    }

    #[test]
    fn default_disabled_is_excluded_unless_enabled() {
        let mut reg = PluginRegistry::new(std::iter::empty());
        reg.register(plug("a", &[], true));
        reg.register(plug("beta", &[], false));
        assert_eq!(reg.enabled_ids(), vec!["a".to_string()]);
    }

    #[test]
    fn dependent_disabled_when_dependency_off() {
        // c depends on b; b is disabled → c is disabled too.
        let mut reg = PluginRegistry::new(["b".to_string()]);
        reg.register(plug("a", &[], true));
        reg.register(plug("b", &[], true));
        reg.register(plug(
            "c",
            &[PluginDep {
                id: "b",
                version: ">=0.1, <0.2",
            }],
            true,
        ));
        assert_eq!(reg.enabled_ids(), vec!["a".to_string()]);
    }

    #[test]
    fn missing_response_description_defaults_to_status_text() {
        use utoipa::openapi::path::{HttpMethod, OperationBuilder, PathItem};
        use utoipa::openapi::{OpenApiBuilder, PathsBuilder, RefOr, ResponseBuilder};
        let op = OperationBuilder::new()
            .response("404", ResponseBuilder::new().build())
            .response(
                "200",
                ResponseBuilder::new().description("Object list").build(),
            )
            .build();
        let mut doc = OpenApiBuilder::new()
            .paths(PathsBuilder::new().path("/x", PathItem::new(HttpMethod::Get, op)))
            .build();
        super::complete_responses(&mut doc);
        let d = |c: &str| {
            let op = doc.paths.paths.get("/x")?.get.as_ref()?;
            match op.responses.responses.get(c)? {
                RefOr::T(r) => Some(r.description.as_str()),
                RefOr::Ref(_) => None,
            }
        };
        assert_eq!(d("404"), Some("Not found"));
        assert_eq!(
            d("200"),
            Some("Object list"),
            "leave the specified description unchanged"
        );
    }
}

crate::port!(PluginRegistry, "PluginRegistry");
