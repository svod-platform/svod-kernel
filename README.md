# SVOD Kernel

The shared contracts and composition layer of [SVOD](https://github.com/svod-platform). Build a product as a Rust application from a kernel, a host and the plugins that supply its business capabilities. Plugins depend on typed service contracts rather than on a central repository implementation.

## What it provides

- `Product` and `Plugin` contracts, manifest validation, lifecycle hooks and OpenAPI aggregation.
- A per-application service registry (`Platform`) with typed ports and named implementations.
- Common domain schemas, roles, authorization and session contracts.
- Ports for storage, events, jobs, cache, blobs, diagnostics and other platform services.
- Environment configuration, settings snapshots, process roles and telemetry.

The kernel does not ship a ready-to-run server, a login implementation, Redis or PostgreSQL repositories. Those belong to the host and selected plugins. The core uses common Axum types for routes and errors, but leaves HTTP server assembly to the host.

## Get started

Use a current stable Rust toolchain supporting edition 2024. On Debian/Ubuntu, install the native PostgreSQL development library (`sudo apt-get install libpq-dev` after updating package lists). A running database is not needed for the kernel unit tests.

Check out the repositories side by side:

```sh
mkdir svod && cd svod
git clone https://github.com/svod-platform/svod-tracing.git
git clone https://github.com/svod-platform/svod-kernel.git
cargo test --manifest-path svod-kernel/Cargo.toml
```

All modules in a product must share the same kernel checkout. Pin compatible repository revisions together for repeatable builds; package versions and manifest compatibility ranges are independent.

Add the kernel to your product's Cargo manifest, adjusting the path to your checkout:

```toml
[dependencies]
svod-kernel = { version = "0.4", path = "../svod-kernel" }
```

For a runnable product, continue with [svod-host](https://github.com/svod-platform/svod-host).

## Documentation

- [Developer guide](docs/guide.md): composition, ports, plugin lifecycle, configuration and common failures.
- [Service migration guide](SERVICE-MIGRATION.md): moving an existing product to modular SVOD.
- [Source API](src/lib.rs) and local Rustdoc: `cargo doc --no-deps --open`.

See the [SVOD workspace setup and dependency map](https://github.com/svod-platform/.github/blob/main/docs/workspace.md) for the full source checkout.

## License

Licensed under the [Apache License 2.0](LICENSE). See [NOTICE](NOTICE) for attribution.

Applications built on SVOD may optionally include the attribution **Powered by SVOD**.
