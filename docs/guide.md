# Kernel developer guide

## Composition model

A product is the composition root. The [Product trait](../src/product.rs) supplies the stable ID, display name, field schema (`ObjectSchema`), role model (`RoleModel`), storage mode and a vector of boxed static plugins. The product can also wrap the combined API with its own middleware.

```mermaid
flowchart TD
    Product --> Registry[PluginRegistry]
    Registry --> Manifests[Manifest checks]
    Manifests --> Platform[Platform services]
    Plugins[Enabled plugins] --> Platform
    Platform --> State[Arc of Platform / AppState]
    State --> Routes[Application routes and services]
```

Static plugins are linked at build time. Configuration can disable a registered module, but cannot load new static Rust code. Use [the dynamic plugin host](https://github.com/svod-platform/svod-plugin-host) and [SDK](https://github.com/svod-platform/svod-plugin-sdk) for the separate process-based extension model.

## Typed ports

Register an implementation by type rather than storing global references to a plugin. Define the trait near the owner of the contract; use a core port when the kernel already defines the vocabulary.

```rust
use std::sync::Arc;
use svod_kernel::{platform::{Platform, Port}, port};

trait Greeting: Send + Sync {
    fn hello(&self) -> &'static str;
}
port!(dyn Greeting, "Greeting");

struct English;
impl Greeting for English {
    fn hello(&self) -> &'static str { "Hello" }
}

let mut platform = Platform::new();
platform.provide::<dyn Greeting>(Arc::new(English));
assert!(platform.has(<dyn Greeting as Port>::NAME));
assert_eq!(platform.require::<dyn Greeting>().hello(), "Hello");
```

The example is a registry-only fragment (not a server). `provide` replaces an earlier implementation of the same type; avoid overlap between providers. `get` returns an optional `Arc`; `require` panics if absent and belongs at startup/context construction rather than on untrusted request paths. Declare the required port in the plugin manifest so startup can report a missing dependency explicitly.

`provide_named`, `get_named` and `select_named` support multiple implementations with stable names. Store the chosen name with a persisted reference; changing a backend must not silently reinterpret its old keys. Named implementations are distinct from the ordinary singleton registration. See [platform.rs](../src/platform.rs).

## Static plugin lifecycle

Every static plugin implements [Plugin](../src/plugin.rs). Its manifest declares:

| Field | Meaning |
| --- | --- |
| `id`, `name`, `version` | Stable identity, display name and plugin version |
| `kernel` | SemVer requirement on the kernel |
| `deps` | Required plugin IDs and compatible versions |
| `default_enabled` | Initial enablement |
| `requires`, `provides` | Named ports required and registered |
| `features` | Informational capability labels |

`PluginRegistry::new(disabled)` receives explicit disabled IDs. Disabled-by-default plugins and plugins whose dependency is disabled are omitted transitively. A missing dependency that is not registered, incompatible versions, duplicate IDs, duplicate declared providers and invalid permissions cause validation errors. The host checks manifests before connecting storage and validates port presence after registration.

| Phase | Plugin responsibility |
| --- | --- |
| `provide_ports(&mut Platform)` | Build and register own services, using product/host ports already available; do not assume other plugins have registered yet. |
| `wire(&AppState)` | Connect cross-plugin seams after registry validation. Called once by the host. |
| `configure(&AppState, &Settings)` | Apply effective settings; may also be invoked after changes by the settings plugin. |
| `routes()` | Supply an Axum `Router<AppState>` without applying state; define paths relative to the host's API prefix. |

Other hooks declare `permissions()`, `nav()`, `migrations()` and `openapi()`. Permission keys are owned by one active plugin and must pass validation. For the entire registered build surface use `PluginRegistry::openapi()`; for the live enabled set use `enabled_openapi()`. Registering a route does not authorize requests: implement authentication and resource-specific authorization using the appropriate contracts.

### A minimal plugin

```rust
use axum::{Router, routing::get};
use svod_kernel::{AppState, plugin::{Plugin, PluginManifest}};

struct HelloPlugin;
#[async_trait::async_trait]
impl Plugin for HelloPlugin {
    fn manifest(&self) -> PluginManifest {
        PluginManifest {
            id: "hello",
            name: "Hello",
            version: env!("CARGO_PKG_VERSION"),
            kernel: ">=0.4, <0.5",
            deps: &[],
            default_enabled: true,
            requires: &[],
            provides: &[],
            features: &[],
        }
    }

    fn routes(&self) -> Router<AppState> {
        Router::new().route("/hello", get(|| async { "Hello" }))
    }
}
```

This intentionally public route has no protected data. The product returns `Box::new(HelloPlugin)` in its `plugins()` list and the SVOD host mounts it at `/api/v1/hello`. Adding `hello` to `PLUGINS_DISABLED` skips the routes and hooks. This fragment requires direct dependencies on `axum` (0.8), `async-trait` (0.1) and the shared kernel. See the [complete host example](https://github.com/svod-platform/svod-host/blob/main/tests/startup.rs).

## Shared contracts and extension points

| Module | Responsibility |
| --- | --- |
| [domain](../src/domain/mod.rs) | Product field schema, common data types, repository and settings vocabulary |
| [authz](../src/authz.rs), [session](../src/session.rs) | Role model, capability and session contracts, current-user extractor |
| [storage](../src/storage.rs), [migrations](../src/migrations.rs) | Host storage handle and plugin migration declarations |
| [events](../src/events.rs), [jobs](../src/jobs.rs) | Event bus/routing and background job contracts |
| [cache](../src/cache.rs), [key_value](../src/key_value.rs), [blobs](../src/blobs.rs) | Shared cache/quota, key-value and streaming blob storage contracts |
| [settings_snapshot](../src/settings_snapshot.rs) | Instance-local effective settings; defaults if no snapshot is provided |
| [telemetry](../src/telemetry.rs), [diagnostics](../src/diagnostics.rs) | Bounded process-local metrics and diagnostics probes |
| [runtime](../src/runtime.rs) | Fixed process role and one-way draining signal |

The registry, enabled-plugin list and role model belong to each application instance. Process role, draining and telemetry are process-wide; do not assume these can be independently reset for multiple applications in the same process.

`CurrentUser` resolves a validated session first, then an API token or OIDC Bearer token through registered resolvers, otherwise returns a guest identity. Application handlers must still check access. Do not equate guest or an existing token with authorization. Login and server-session validation are implemented by [svod-plugin-auth](https://github.com/svod-platform/svod-plugin-auth).

## Configuration

[Config::from_env(default_product)](../src/config.rs) reads the following core settings; plugins may read additional configuration.

| Variable | Default / behavior |
| --- | --- |
| `PRODUCT` | Caller-supplied default; explicit value is trimmed and lowercased |
| `BIND_ADDR` | `0.0.0.0:8080`; invalid socket address fails |
| `DATABASE_URL` | Unset; host-managed storage may use memory in development |
| `DB_POOL_MAX_SIZE` | Unset (pool default); positive integer if supplied |
| `REDIS_URL` | Unset; interpreted by the selected components |
| `PROD_MODE` | False; legacy `REQUIRE_DATABASE` also enables production mode |
| `CORS_ALLOWED_ORIGINS` | Unset (permissive); use an explicit origin list for production |
| `SEED_DEMO_DATA` | True outside production, false in production; an explicit value overrides |
| `PLUGINS_DISABLED` | Empty; comma-separated plugin IDs |

Flags accept `1`, `true`, `yes`, and `on` (case-insensitive, surrounding whitespace ignored). Keep credentials outside source control. The config parser is not a full production policy validator; the host and individual plugins enforce their own requirements.

Call `runtime::configure()` once during product process initialization if using process roles. `SVOD_MODE` accepts `all` (default), `api`, `worker`, and `scheduler`; a role cannot change in the running process. The runtime exposes helpers for worker/scheduler enablement and a drain signal, not a process supervisor.

## Development and troubleshooting

From the repository directory, with `svod-tracing` as a sibling:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all
cargo doc --no-deps
```

- A missing path dependency means sibling layout or revision selection is wrong.
- Native PostgreSQL build errors: install the development library listed in the [README](../README.md); unit tests do not require a live PostgreSQL server.
- Duplicate kernel types or missing trait implementations: run `cargo tree -i svod-kernel` and `cargo tree -d` from the product. Check path and revision consistency.
- A manifest failure should be fixed by composing compatible modules, not loosening the version range without checking the contract.
- Missing ports: declare the dependencies, register the actual implementation in `provide_ports`, and consume cross-plugin ports only after registration/validation.

For behavior reference, inspect the unit tests alongside [plugin.rs](../src/plugin.rs) and [platform.rs](../src/platform.rs). Test products and PostgreSQL migration behavior in [svod-host](https://github.com/svod-platform/svod-host).
