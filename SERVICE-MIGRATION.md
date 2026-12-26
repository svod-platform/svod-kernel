# Migrating a service to modular SVOD

Prepare one MR in the product repository. Update dependencies, module assembly, the login client, and access checks. Preserve user UUIDs, assignments, object permissions, history, and queues. Do not change the production database, enable CI, merge the MR, or deploy the service.

## 1. Record the current behavior

Find `impl Product`, `Product::plugins`, router and Swagger assembly, storage, custom implementations of `Session`, `JobQueue`, `EventBus`, `NotificationRepo`, calls to `user.can`, `authorize`, and the HTTP client. Check deployment configuration, migrations, background processes, and registered packages. Do not include secrets or cookie values in the report.

Create a table: operation, current role, data scope, required permission, expected denial. Confirm ambiguous assignments with the service owner. Do not make all users administrators or grant `*` to pass tests.

For the application, separately check permissions for connecting integrations, making internal requests, reading the catalog, receiving events, and accessing previously saved files.

## 2. Assemble a consistent set of repositories

Check out the required [svod-platform](https://github.com/svod-platform) repositories side by side, including `svod-tracing` for the kernel and SDK. Pin each revision by its full commit SHA. If the application uses submodules, save the previous application commit for rollback and run `git submodule update --init --recursive` from its root.

All modules must refer to the same copy of `svod-kernel`. For `svod/svod-plugin-auth`, this is `../svod-kernel`. Do not add a second copy through the registry or an external repository.

Use Rust stable with edition 2024, Diesel 2.4, diesel-async 0.10, and `protoc` for gRPC. Update only the affected entries in the root `Cargo.lock`. Check Diesel versions and features, and run `cargo tree -i svod-kernel` and `cargo tree -d`.

## 3. Rewrite registration

Example order for a service with local login, subscriptions, and integrations. Preserve `Product::role_model()`, the domain schema, and the product's required plugins. If a function is not needed, exclude the module along with its consumers. Do not disable a login method or second factor that is actually in use.

```rust
use svod_kernel::plugin::Plugin;
use svod_plugin_auth::{AuthPlugin, PasswordPlugin, TotpPlugin};

fn plugins(root: std::path::PathBuf) -> Vec<Box<dyn Plugin>> {
    vec![
        Box::new(svod_plugin_cache_redis::CacheRedisPlugin::required()),
        Box::new(svod_plugin_jobs_pg::JobsPgPlugin),
        Box::new(svod_plugin_eventbus::EventBusPlugin::with_channel("product:events")),
        Box::new(svod_plugin_settings::SettingsPlugin::core()),
        Box::new(AuthPlugin::core()),
        Box::new(PasswordPlugin),
        Box::new(TotpPlugin),
        Box::new(svod_plugin_rbac::RbacPlugin::core()),
        Box::new(svod_plugin_sse::SsePlugin),
        Box::new(svod_plugin_platform_api::PlatformApiPlugin),
        Box::new(svod_plugin_notifications::NotificationsPlugin::core()),
        Box::new(svod_plugin_event_notifications::EventNotifications),
        Box::new(svod_plugin_host::PluginHost::core(root)),
        Box::new(svod_plugin_graphql::GraphqlPlugin),
    ]
}
```

Replace `product:events` with a separate channel for the product and environment. Only replicas of the same service use one channel. `CacheRedisPlugin::optional()` is suitable only if the service actually works without Redis. Use `CacheRedisPlugin::required()` if the service depends on Redis.

| Old plugin or call | Migration approach |
|---|---|
| SSE inside `PlatformApiPlugin` | Add `svod-plugin-sse` and register `SsePlugin` after EventBus, Auth, and RBAC. The `/api/v1/events` path and `onmessage` remain unchanged. Handle `reset` by rereading the data. For custom events, use `Event::broadcast` or `Event::admin`: they assign the UUID before sending through Redis. |
| `AuthPlugin`, `local()`, `managed()` | `AuthPlugin::core()` and the required `PasswordPlugin`, `TotpPlugin`, `GeoIpPlugin`, `OidcPlugin`, `ApiTokenPlugin`, `OAuthPlugin`. TOTP requires Password; OAuth requires API Tokens. |
| Custom JWT-cookie parsing, `session_user`, `Session::encode/decode` | Use `CurrentUser` for the session or Bearer. For a server session only, get `SessionUser` from extensions. Do not substitute the login for the UID. The host must add `SessionLayer` and its CORS headers. |
| `RbacPlugin`, `Roles`, `Hybrid`, `Scoped`, `SVOD_RBAC_MODE` | Only `RbacPlugin::core()`. Add external groups and scope restrictions explicitly after the main module. |
| `SettingsPlugin`, `storage_only()`, global env handlers | `SettingsPlugin::core()`, with `SettingsEnvPlugin` separately for env and `SettingsAdminPlugin` for HTTP management. Update via `SettingsRuntime::update/reload`. Check SMTP, OIDC, ESB, and MDM values after startup. |
| `CatalogPlugin`, consolidated `PluginApi` | `CatalogPlugin::core()` plus the selected `CatalogModerationPlugin`, `CatalogRequestsPlugin`, `CatalogNotesPlugin`, `CatalogArtifactsPlugin`. To describe active routes, use `PluginRegistry::enabled_openapi()`. |
| `FilesPlugin` | `FilesPlugin::core()` with `FILES_ROOT` or a `BlobStore` port. For separate storage, first register a named backend, then use `FilesPlugin::with_store("media")`. For S3/RustFS, use `FilesS3Plugin`. |
| `MdmPlugin`, global `init`, `drain_queued` | `MdmPlugin::core()`, then `MdmEsbPlugin` or `MdmJsonSourcePlugin::new(path)`. The registry starts queue processing. |
| `NotificationsPlugin` | `NotificationsPlugin::core()` plus the selected `WebPushNotificationsPlugin`, `EmailNotificationsPlugin` with `Mailer`, `TelegramNotificationsPlugin::new(token, chat_ids)`. For personal rules, use `EventNotifications` separately. A custom `NotificationRepo` implements `insert_once` and `*_for(uid, login)` operations. |
| `EventBusPlugin`, `.with_outbox()` | `JobsPgPlugin` and `EventBusPlugin::with_channel(...)`. A custom bus returns `&dyn EventRouter` without `Option`. The queue implements `enqueue_in_transaction` on the provided connection and `wake_after_commit`. For scheduled jobs, use `JobSchedulerPlugin` separately. |
| `PluginHost::new(root)` | `PluginHost::core(root)` requires Session, RBAC, Jobs PG, and EventBus. Connect `ObjectStoreGateway` and `PluginHostUi::new(project_css)` separately. Remove `Product::live_openapi`: the host connects the `LiveOpenApi` port with user permissions itself. |
| Arbitrary RBAC action strings | Declare actions in `Plugin::permissions()` or the dynamic manifest's `permissions`. Check existing grants with `GET /api/v1/rbac/permissions` and `GET /api/v1/rbac/policy`. Old grants for unregistered keys are inactive, but resume when the keys are registered. For `Query` literals, specify `required_permissions`. |
| History and GraphQL | `HistoryPlugin::core()` and `GraphqlPlugin` after the host. Use `HistoryArchivePlugin`, `HistoryBlobStoragePlugin`, and `GraphqlSourcesPlugin::new` for archives, BlobStore, and static sources only when needed. |

## 4. Migrate accounts and permissions|

1. On an isolated PostgreSQL copy, record the number of users by source, UUIDs, roles, and activity. Verify that there is an active local administrator with the `admin` capability. Preserve password hashes, TOTP, and existing IDs. Do not rely on `BOOTSTRAP_ADMIN_*`: the application is responsible for creating the first administrator. Do not add a default password.|
2. Set a shared `AUTH_SECRET` of at least 32 bytes through a secrets store. Expose traffic only after migrations for all enabled modules are complete. For OIDC, before the first login, bind verified `(issuer, sub)` pairs to the UUIDs of existing OIDC accounts in `auth_oidc_subjects`. Do not link by email. For OIDC Bearer, verify `OIDC_BEARER_AUDIENCE`. Pass application state to `oidc::enabled`, `auto_redirect_enabled`, `reconfigure`.|
3. Reissue API tokens with `legacy=true` and tokens for built-in accounts without UUIDs. They no longer grant access. Preserve history. JWT cookies no longer establish identity; users must log in again. Check `GET /api/v1/auth/providers`, then `/api/v1/me`. For session-based modifying requests, get a fresh `X-CSRF-Token` from the `svod_csrf` cookie. Log out with `POST /api/v1/auth/logout` or `POST /api/v1/auth/oidc/logout`. Check calls from iframes and trusted CORS origins.|
4. Map domain roles and operations on entities to `RoleModel`. Do not use them to replace integration access. Use `authorize` for resource-scoped actions and `allowed_scopes` for lists. The application administrator has full access when RBAC is connected. An ordinary user without a grant cannot see the resource. A plugin service role does not inherit the initiating user's permissions.|
5. Save the original `GET /api/v1/rbac/policy`, if present. After migrations, create a role with `PUT /api/v1/rbac/roles/reader`. Example of two separate `POST /api/v1/rbac/grants` requests to access one resource:|

```json
{"kind":"permission","role":"reader","action":"queries.execute","scope":"catalog"}
```

```json
{"kind":"user_role","role":"reader","uid":"user UUID from the database"}|
```

Substitute the actual connection ID and UID. For groups, use `membership` and `group_role`. Compare the resulting `policy` with the access map. To revoke access, pass the exact corresponding record to `POST /api/v1/rbac/revocations`.

## 5. Stop old jobs and update integrations

Stop producers before switching. Wait for old jobs to be processed, including delayed and failed jobs. If the application has these queues, check:

```sql
SELECT kind, attempts, count(*) FROM jobs
WHERE kind IN ('plugin-host.dispatch', 'eventbus.deliver', 'notifications.email')
GROUP BY kind, attempts;
```

Resolve errors with the old workers; do not clear the table. Old `plugin-host.dispatch` entries have a `route` field, which the new worker rejects. An old mail job without `card` cannot be read. Do not mix workers of different versions. Take a verifiable backup of the database and package directory after stopping writes.

- Apply the RBAC, directory and event notification migrations before restarting workers. The second migration in each module renames its existing tables in place. Do not run old workers against the renamed tables.
- Rebuild the host and all dynamic plugins with `svod_plugin_protocol::v3`, `svod.plugin.v3`, and the matching SDK. The socket variables are `SVOD_PLUGIN_SOCKET` and `SVOD_HOST_SOCKET`; the callback metadata key is `x-svod-call`. The v3 host rejects v2 manifests. Keep the HTTP prefix `/api/v1`. Bump each package version and update `requires`. Changing only `protocol` is not enough.
- Move `services.publishes/subscribes` to the top-level `events`. `services` retains `requires`, `consumes`, `commands`, `jobs`, `storage`. Example manifest fragment:

```json
{
  "protocol": 3,
  "events": {
    "publishes": [{"type":"record.changed","version":1,"schema":{"type":"object","required":["id"],"properties":{"id":{"type":"string"}}}}],
    "subscribes": [{"source":"svod.auth","type":"user.created","version":1,"handler":"on_user_created"}]
  }
}
```

- `HandlerList.topics` contains handler names. Check `Delivery.topic`, `version`, `name`, and account for repeated `Delivery.id`. Call `publish_event(name, version, idempotency_key, payload)` instead of `publish`. The key stays unchanged for the same logical event. The same key with different data causes a conflict. Increment the event version when the schema changes.
- Start the updated host without user traffic. An old package will not start. For existing connections, use `POST /api/v1/plugin-host/connections/{id}/update` with the new `version`, first for providers, then for consumers. Keep unchanged old files for checksum verification. Do not recreate connections: this changes the UUID, storage visibility, and permissions.
- For UID `plugin:<installation UUID>`, assign `events.subscribe` for each source and `events.publish` on its own connection for publishing from a handler. Even a plugin subscribing to itself requires permission. Check `GET /api/v1/events/definitions`. Do not pass private event contents through SSE.
- The outbox commits publications, routes, and jobs together. A separate business-object write does not automatically become part of this transaction. If publishing `user.created` or `object.created` fails, reconcile the data with the source. A failure after processing but before acknowledgment can cause a repeat.

## 6. Acceptance criteria for the application's MR

- Run the build and check commands from the service repository. For Cargo, check `cargo fmt --check`, `cargo check --locked --all-targets`, and targeted tests with isolated PostgreSQL. Provide the commands, SHA, results, and skipped scenarios.
- Check login through each enabled provider, rejection of an old cookie, rejection of writes without CSRF, logout, session revocation, and administrator login with OIDC disabled. Test a user before assignment, after assignment, and after revocation, plus a separate test for another user's resource. Compare REST, Swagger, and nested GraphQL permissions.
- Compare UUIDs, object and version counts, files, and assignments with the pre-migration backup. Run migrations again. Ensure missing extensions do not publish routes and active clients can find the required operations. Check package installation and update, v1 rejection, event replay, subscription revocation, worker restart, and no duplicate personal notifications.
- Prepare a list for the owner of changed settings, downtime, account actions, and discrepancies. If UUIDs or permissions differ, or jobs were not delivered, stop the migration. Do not allow traffic until the owner decides.

Rollback before resuming writes: stop the new service and workers, restore the consistent database, packages, configuration, and previous SHAs. When reverting to JWT, change the session secret so previous cookies do not become valid. If new writes have occurred, first agree on how to migrate them: restoring an old snapshot over the live database will lose changes. A package rollback in the v3 host cannot launch a v2 binary.
