# svod-kernel

[Agent guide: migrating a service to modular SVOD](SERVICE-MIGRATION.md). Update the core, host, and selected plugins together.

Platform vocabulary and loader: types, ports, service registry, plugin lifecycle.
No implementations — no email, search, or database, only contracts.
There is no mutable global state.

Check out `svod-kernel` and `svod-tracing` as sibling directories from [svod-platform](https://github.com/svod-platform). All modules in an application must use the same copy of the kernel. Pin the revisions of the kernel and its dependent modules together.
