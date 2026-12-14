# Перенос сервиса на модульный СВОД

Задача агента: подготовить один PR в репозиторий продукта. Обновить зависимости, сборку модулей, клиент входа и проверки доступа. Сохранить UUID пользователей, назначения, объектные права, историю и очереди. Не менять рабочую БД, не включать CI, не сливать PR и не выкатывать сервис.

## 1. Зафиксировать исходное поведение

Найдите `impl Product`, `Product::plugins`, сборку роутера и Swagger, хранилища, собственные реализации `Session`, `JobQueue`, `EventBus`, `NotificationRepo`, вызовы `user.can`, `authorize` и клиент HTTP. Сверьте конфигурацию развёртывания, миграции, фоновые процессы и зарегистрированные пакеты. Не выводите секреты или значения cookie в отчёт.

Составьте таблицу: операция, старая роль, область данных, требуемое разрешение, ожидаемый отказ. Согласуйте неоднозначные назначения с владельцем сервиса. Не делайте всех пользователей администраторами и не выдавайте `*` для прохождения тестов.

- В `airegistry` отдельно проверьте доступ к карточкам сервисов, назначение ответственных, модерацию, справочники и уведомления. Не подключайте файловое хранилище ради полей со ссылками.
- В `hserepo` отдельно проверьте чтение закрытых объектов, публикацию версий, загрузку, удаление и доступ к ранее сохранённым файлам. Не меняйте ключи объектов, бакет и выделенный префикс загрузок. Если продукт использует другой поставщик данных, сохраните его контракт.

Это список для проверки по исходникам продукта, а не утверждение, что каждый из этих модулей подключён.

## 2. Собрать согласованный набор репозиториев

Используйте ветки из PR в `svod-platform`. Перед переносом закрепите **полные SHA** выбранных ревизий в сабмодулях или файле зависимостей продукта. Запишите исходные SHA для отката. Название ветки `feat/product-role-compat` историческое: актуальная вершина уже не включает старую аутентификацию.

| Репозитории | Ветка до слияния |
|---|---|
| `svod-kernel` | `feat/product-role-compat` |
| `svod-host`, `svod-plugin-{cache-redis,catalog,eventbus,files-s3,jobs-pg}` | `feat/reusable-platform-services` |
| `svod-plugin-auth` | `feat/shared-account-store`, не `feat/role-compat` |
| `svod-plugin-{files,mdm,notifications,platform-api}` | `refactor/english-rust-identifiers` |
| `svod-plugin-settings` | `feat/settings-storage-profile` |
| `svod-plugin-{protocol,sdk,rbac,host,host-ui,graphql,history,event-notifications}` | `feat/modular-svod-v2` |

Разместите выбранные репозитории рядом, без вложенных копий `svod-kernel`. Пример: в `vendor/svod-plugin-auth/Cargo.toml` путь `../svod-kernel` должен вести в тот же `vendor/svod-kernel`, что и у хоста. Продукт подключает крейты через `path`. Прямые зависимости этого набора не требуют приватного Cargo registry. Дополнительные крейты продукта проверьте отдельно. Не подключайте `compat/v0.3` и не копируйте реализации в сервис.

Используйте Rust stable с edition 2024, Diesel 2.4, diesel-async 0.10 и `protoc` для gRPC. Обновите только затронутые записи Cargo.lock. Убедитесь через `cargo tree -i svod-kernel` и `cargo tree -d`, что у продукта одно ядро. Проверьте версии и фичи Diesel, включая `jiff`, `uuid`, `serde_json` при использовании соответствующих типов. До слияния зависимых PR не берите произвольные `main` разных репозиториев.

## 3. Переписать регистрацию

Пример порядка для сервиса с локальным входом, подписками и интеграциями. Сохраните `Product::role_model()`, доменную схему и необходимые плагины продукта. Если функция не нужна, исключайте модуль вместе с его потребителями. Не отключайте фактически используемый способ входа или второй фактор.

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
        Box::new(svod_plugin_platform_api::PlatformApiPlugin),
        Box::new(svod_plugin_notifications::NotificationsPlugin::core()),
        Box::new(svod_plugin_event_notifications::EventNotifications),
        Box::new(svod_plugin_host::PluginHost::core(root)),
        Box::new(svod_plugin_graphql::GraphqlPlugin),
    ]
}
```

Замените `product:events` отдельным каналом продукта и окружения. Один канал используют только реплики одного сервиса. `CacheRedisPlugin::optional()` подходит, только если сервис действительно работает без Redis. ASOC использует `required()`.

| Старое подключение или вызов | Как переносить |
|---|---|
| `AuthPlugin`, `local()`, `managed()` | `AuthPlugin::core()` и нужные `PasswordPlugin`, `TotpPlugin`, `GeoIpPlugin`, `OidcPlugin`, `ApiTokenPlugin`, `OAuthPlugin`. TOTP требует Password, OAuth требует API Tokens. |
| Самостоятельный разбор JWT-cookie, `session_user`, `Session::encode/decode` | `CurrentUser` для сессии или Bearer. Только для серверной сессии берите `SessionUser` из extensions. Не подставляйте логин вместо UID. Хост должен подключить `SessionLayer` и его CORS-заголовки. |
| `RbacPlugin`, `Roles`, `Hybrid`, `Scoped`, `SVOD_RBAC_MODE` | Только `RbacPlugin::core()`. Внешние группы и ограничители областей подключайте явно после основного модуля. |
| `SettingsPlugin`, `storage_only()`, глобальные env-обработчики | `SettingsPlugin::core()`, отдельно `SettingsEnvPlugin` для env и `SettingsAdminPlugin` для HTTP-управления. Обновляйте через `SettingsRuntime::update/reload`. Проверьте значения SMTP, OIDC, ESB и MDM после запуска. |
| `CatalogPlugin`, сводный `PluginApi` | `CatalogPlugin::core()` плюс выбранные `CatalogModerationPlugin`, `CatalogRequestsPlugin`, `CatalogNotesPlugin`, `CatalogArtifactsPlugin`. Для описания активных маршрутов используйте `PluginRegistry::enabled_openapi()`. |
| `FilesPlugin` | `FilesPlugin::core()` с `FILES_ROOT` либо портом `BlobStore`. Для отдельного хранилища сначала зарегистрируйте именованный backend, затем `FilesPlugin::with_store("media")`. Для S3/RustFS используйте `FilesS3Plugin`. |
| `MdmPlugin`, глобальные `init`, `drain_queued` | `MdmPlugin::core()`, затем `MdmEsbPlugin` или `MdmJsonSourcePlugin::new(path)`. Обработку очереди запускает реестр. |
| `NotificationsPlugin` | `NotificationsPlugin::core()` плюс выбранные `WebPushNotificationsPlugin`, `EmailNotificationsPlugin` с `Mailer`, `TelegramNotificationsPlugin::new(token, chat_ids)`. Для персональных правил отдельно `EventNotifications`. Свой `NotificationRepo` реализует `insert_once` и операции `*_for(uid, login)`. |
| `EventBusPlugin`, `.with_outbox()` | `JobsPgPlugin` и `EventBusPlugin::with_channel(...)`. Собственная шина возвращает `&dyn EventRouter` без `Option`. Очередь реализует `enqueue_in_transaction` на переданном соединении и `wake_after_commit`. Для периодических заданий отдельно `JobSchedulerPlugin`. |
| `PluginHost::new(root)` | `PluginHost::core(root)` требует Session, RBAC, Jobs PG и EventBus. `ObjectStoreGateway` и `PluginHostUi::new(project_css)` подключайте отдельно. Удалите `Product::live_openapi`: хост сам подключает порт `LiveOpenApi` с правами пользователя. |
| Произвольные строки действий RBAC | Объявите действия в `Plugin::permissions()` или `permissions` динамического манифеста. Проверьте прежние назначения по `GET /api/v1/rbac/permissions` и `GET /api/v1/rbac/policy`. Старые назначения для незарегистрированных ключей не действуют, но возобновятся при регистрации. Для литералов `Query` укажите `required_permissions`. |
| История и GraphQL | `HistoryPlugin::core()` и `GraphqlPlugin` после хоста. Для архива, BlobStore и статических источников используйте `HistoryArchivePlugin`, `HistoryBlobStoragePlugin` и `GraphqlSourcesPlugin::new` только при необходимости. |

## 4. Перенести учётные записи и права

1. На изолированной копии PostgreSQL снимите число пользователей по источникам, UUID, роли и активность. Проверьте, что есть действующий локальный администратор с возможностью `admin`. Сохраните хеши паролей, TOTP и существующие ID. Не рассчитывайте на `BOOTSTRAP_ADMIN_*`: за создание первого администратора отвечает продукт. Не добавляйте пароль по умолчанию.
2. Задайте общий `AUTH_SECRET` не короче 32 байт через хранилище секретов. Откройте трафик только после миграций всех включённых модулей. Для OIDC перед первым входом привяжите проверенные пары `(issuer, sub)` к UUID прежних OIDC-аккаунтов в `auth_oidc_subjects`. Не связывайте по почте. Для OIDC Bearer проверьте `OIDC_BEARER_AUDIENCE`. Передавайте состояние приложения в `oidc::enabled`, `auto_redirect_enabled`, `reconfigure`.
3. Перевыпустите API-токены с `legacy=true` и токены встроенных аккаунтов без UUID. Они больше не дают доступа. Сохраните историю. JWT-cookie больше не устанавливает личность, пользователям нужен повторный вход. Проверяйте `GET /api/v1/auth/providers`, затем `/api/v1/me`. Для изменяющих запросов с сессией берите свежий `X-CSRF-Token` из cookie `svod_csrf`. Выход через `POST /api/v1/auth/logout` или `POST /api/v1/auth/oidc/logout`. Проверьте вызовы из iframe и доверенные источники CORS.
4. Сопоставьте доменные роли и операции по сущностям с `RoleModel`. Не заменяйте ими доступ к интеграциям. Для действий в области ресурса используйте `authorize`, для списков `allowed_scopes`. Администратор продукта имеет полный доступ при подключённом RBAC. Обычный пользователь без назначения не видит ресурс. Сервисная роль плагина не наследует права инициатора.
5. Сохраните исходный `GET /api/v1/rbac/policy`, если он есть. После миграций создайте роль через `PUT /api/v1/rbac/roles/reader`. Пример двух отдельных `POST /api/v1/rbac/grants` для доступа к одному ресурсу:

```json
{"kind":"permission","role":"reader","action":"queries.execute","scope":"catalog"}
```

```json
{"kind":"user_role","role":"reader","uid":"UUID пользователя из БД"}
```

Подставьте фактический ID подключения и UID. Для групп используйте `membership` и `group_role`. Сверьте итоговый `policy` с картой доступа. Для отзыва передайте ровно соответствующую запись в `POST /api/v1/rbac/revocations`.

## 5. Остановить старые задания и обновить интеграции

До переключения остановите производителей. Дождитесь обработки старых заданий, включая отложенные и неуспешные. Если в продукте есть эти очереди, проверьте:

```sql
SELECT kind, attempts, count(*) FROM jobs
WHERE kind IN ('plugin-host.dispatch', 'eventbus.deliver', 'notifications.email')
GROUP BY kind, attempts;
```

Разберите ошибки старыми воркерами, не очищайте таблицу. У старых `plugin-host.dispatch` есть поле `route`, новый воркер отклоняет такой формат. Старая почтовая задача без `card` не читается. Не смешивайте воркеры разных версий. Снимите проверяемую резервную копию БД и каталога пакетов после остановки записи.

- Пересоберите хост и все динамические плагины с `svod_plugin_protocol::v2`, `asoc.plugin.v2` и новой версией SDK. Не меняйте HTTP-префикс `/api/v1`. Не редактируйте сгенерированный код. Поднимите semver каждого пакета, обновите `requires`. Одной правки `protocol` недостаточно.
- Перенесите `services.publishes/subscribes` на верхний уровень `events`. В `services` остаются `requires`, `consumes`, `commands`, `jobs`, `storage`. Пример фрагмента манифеста:

```json
{
  "protocol": 2,
  "events": {
    "publishes": [{"type":"record.changed","version":1,"schema":{"type":"object","required":["id"],"properties":{"id":{"type":"string"}}}}],
    "subscribes": [{"source":"svod.auth","type":"user.created","version":1,"handler":"on_user_created"}]
  }
}
```

- `HandlerList.topics` содержит имена обработчиков. Проверяйте `Delivery.topic`, `version`, `name` и учитывайте повтор `Delivery.id`. Вместо `publish` вызывайте `publish_event(name, version, idempotency_key, payload)`. Для одного логического события ключ неизменен. Одинаковый ключ с другими данными даёт конфликт. При изменении схемы увеличьте версию события.
- Запустите обновлённый хост без пользовательского трафика. Старый пакет не запустится. Для существующих подключений используйте `POST /api/v1/plugin-host/connections/{id}/update` с новой `version` сначала для поставщиков, затем для потребителей. Оставьте неизменённые старые файлы для проверки контрольных сумм. Не пересоздавайте подключения: это сменит UUID, видимость хранилища и права.
- Для UID `plugin:<UUID установки>` назначьте `events.subscribe` на каждый источник и `events.publish` на своё подключение для публикации из обработчика. Даже подписка плагина на себя требует разрешения. Проверьте `GET /api/v1/events/definitions`. Не передавайте содержимое приватных событий в SSE.
- Outbox фиксирует публикацию, маршруты и задания вместе. Отдельная запись бизнес-объекта не становится автоматически частью этой транзакции. При отказе публикации `user.created` или `object.created` сверяйте данные с источником. Сбой после обработки до подтверждения может вызвать повтор.

## 6. Условия приёмки PR продукта

- Запустите команды сборки и проверок из репозитория сервиса. Для Cargo проверьте `cargo fmt --check`, `cargo check --locked --all-targets` и целевые тесты с изолированной PostgreSQL. Приведите команды, SHA, результаты и пропущенные сценарии.
- Проверьте вход каждого включённого провайдера, отказ старой cookie, отказ записи без CSRF, выход, отзыв сессии и вход администратора при отключённом OIDC. Протестируйте пользователя до назначения, после назначения и после отзыва, отдельно чужой ресурс. Сверьте права REST, Swagger и вложенного GraphQL.
- Сравните UUID, количество объектов и версий, файлы и назначения с копией до перехода. Повторно запустите миграции. Убедитесь, что отсутствующие расширения не публикуют маршруты, а действующие клиенты находят нужные операции. Проверьте установку и обновление пакета, отказ v1, повтор события, отзыв подписки, перезапуск воркера и отсутствие дубликатов персонального уведомления.
- Сформируйте для владельца список изменённых настроек, остановок, действий с учётными записями и расхождений. При расхождении UUID, прав или недоставленных заданиях остановите перенос. Не разрешайте трафик до решения владельца.

Откат до возобновления записи: остановить новый сервис и воркеры, восстановить согласованные БД, пакеты, конфигурацию и прежние SHA. Сменить секрет сессий при возврате на JWT, чтобы прежние cookie не стали действительными. После появления новых записей сначала согласовать их перенос: восстановление старого снимка поверх рабочей БД потеряет изменения. Операция отката пакета в хосте v2 не запускает gRPC v1.
