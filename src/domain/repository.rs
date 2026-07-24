//! Порт хранилища (domain): абстракция персистентности.
//! Реализации живут в `infrastructure` (Postgres, in-memory).
use std::collections::HashMap;

use async_trait::async_trait;
use uuid::Uuid;

use crate::domain::models::{
    EsbLogWrite, EsbOutboxRecord, LocalUser, LocalUserAuth, LocalUserNew, LoginEvent,
    LoginEventNew, MdmInboxRecord, MdmLogWrite, Notification, ObjectAccessGrant, OidcRoleGrant,
    OidcRoleGrantNew, Person, PersonUpsert, ReferenceEntry, RegistrationToken,
    RegistrationTokenNew, RegistryObject, UserTotp,
};
use crate::error::ApiResult;

// Порт хранилища раскладывается на суб-порты по фиче (см. `Repo`). Пока вынесены
// три ведущих: объекты/каталог, уведомления, настройки. Остальные фичи мигрируют
// в свои суб-порты тем же паттерном (некоторые требуют перегруппировки методов в
// реализациях). Плагин зависит от своего суб-порта, а не от всего `Repo`.

/// Суб-порт: объекты/каталог (агрегат объект+версии+артефакты+замечания+аудит).
#[async_trait]
pub trait ObjectRepo: Send + Sync {
    async fn list(&self) -> ApiResult<Vec<RegistryObject>>;
    async fn get(&self, id: Uuid) -> ApiResult<Option<RegistryObject>>;
    async fn code_exists(&self, code: &str) -> ApiResult<bool>;
    /// Коды объектов, начинающиеся с `prefix` (например, `SVC-2026-`). Грузит только
    /// строки-коды, а не весь агрегат — для генерации следующего порядкового номера.
    async fn codes_with_prefix(&self, prefix: &str) -> ApiResult<Vec<String>>;
    async fn insert(&self, obj: RegistryObject) -> ApiResult<()>;
    /// Полная перезапись агрегата (объект + версии/артефакты/замечания/аудит).
    async fn save(&self, obj: RegistryObject) -> ApiResult<()>;
    /// Полное удаление объекта (каскадом — версии/артефакты/замечания/аудит/доступы).
    /// Возвращает `true`, если объект существовал. Только для админ-раздела.
    async fn delete_object(&self, id: Uuid) -> ApiResult<bool>;
}

/// Суб-порт: in-app уведомления (порт плагина `notifications`).
#[async_trait]
pub trait NotificationRepo: Send + Sync {
    /// Сохранить уведомления (по одному на получателя). Best-effort на стороне вызова.
    async fn insert_notifications(&self, rows: Vec<Notification>) -> ApiResult<()>;
    /// Уведомления получателя — свежие сначала.
    async fn list_notifications(&self, recipient: &str) -> ApiResult<Vec<Notification>>;
    /// Пометить все уведомления получателя прочитанными.
    async fn mark_notifications_read(&self, recipient: &str) -> ApiResult<()>;
    /// Удалить все уведомления получателя.
    async fn clear_notifications(&self, recipient: &str) -> ApiResult<()>;
}

/// Суб-порт: системные настройки (key/value).
#[async_trait]
pub trait SettingsRepo: Send + Sync {
    /// Все системные настройки (key/value). Отсутствующие ключи → дефолты в домене.
    async fn get_settings(&self) -> ApiResult<HashMap<String, String>>;
    /// Upsert набора настроек (по ключу).
    async fn put_settings(&self, kv: Vec<(String, String)>) -> ApiResult<()>;
}

/// Суб-порт: справочники (локальные + приём внешних из MDM).
#[async_trait]
pub trait ReferenceRepo: Send + Sync {
    /// Локальные записи справочника (origin=Local). `kind=None` — все виды.
    async fn list_reference_entries(&self, kind: Option<&str>) -> ApiResult<Vec<ReferenceEntry>>;
    /// Поиск активных записей справочника вида `kind` по подстроке подписи — для
    /// поля-подсказки (напр. ~1300 подразделений из MDM, которые не помещаются в
    /// обычный выпадающий список).
    async fn search_reference_entries(
        &self,
        kind: &str,
        query: &str,
        limit: i64,
    ) -> ApiResult<Vec<ReferenceEntry>>;
    /// Страница записей справочника вида `kind` (локальные + внешние) с необязательным
    /// поиском по подстроке подписи/значения — для админки с пагинацией (справочники
    /// MDM бывают на тысячи записей). Сортировка: локальные вперёд, затем по подписи.
    async fn page_reference_entries(
        &self,
        kind: &str,
        query: Option<&str>,
        offset: i64,
        limit: i64,
    ) -> ApiResult<Vec<ReferenceEntry>>;
    /// Число записей вида `kind` (с тем же фильтром `query`) — для пагинации.
    async fn count_reference_entries(&self, kind: &str, query: Option<&str>) -> ApiResult<i64>;
    /// Проставить/очистить английскую подпись записи по id (в т.ч. внешней MDM-записи —
    /// админ вручную дополняет EN там, где MDM его не прислал). Возвращает обновлённую.
    async fn set_reference_label_en(
        &self,
        id: Uuid,
        label_en: Option<String>,
    ) -> ApiResult<Option<ReferenceEntry>>;
    /// Создать локальную запись. Конфликт (kind,value) → ошибка.
    async fn insert_reference_entry(&self, entry: ReferenceEntry) -> ApiResult<()>;
    /// Обновить label/label_en/active локальной записи. Возвращает обновлённую (или None).
    async fn update_reference_entry(
        &self,
        id: Uuid,
        label: String,
        label_en: Option<String>,
        active: bool,
    ) -> ApiResult<Option<ReferenceEntry>>;
    /// Удалить локальную запись. true — если была.
    async fn delete_reference_entry(&self, id: Uuid) -> ApiResult<bool>;
    /// Апсерт ВНЕШНЕЙ записи (origin=External) по (kind,value) — для приёма
    /// данных MDM по подписке. Локальные записи не трогает. `label_en` — если MDM
    /// прислал английскую подпись (name_en/label_en). `mdm_id` — etalon id записи.
    async fn upsert_external_reference_entry(
        &self,
        kind: &str,
        value: &str,
        label: &str,
        label_en: Option<String>,
        mdm_id: Option<String>,
        active: bool,
    ) -> ApiResult<()>;
    /// Удалить ВНЕШНЮЮ запись (WipeDelete из MDM) по (kind, mdm_id ЛИБО value).
    /// Локальные записи не трогает. true — если что-то удалено.
    async fn delete_external_reference_entry(
        &self,
        kind: &str,
        mdm_id: Option<&str>,
        value: Option<&str>,
    ) -> ApiResult<bool>;
}

/// Суб-порт: приём данных MDM по подписке (входящее, журнал/очередь).
#[async_trait]
pub trait MdmRepo: Send + Sync {
    /// Записать входящее сообщение MDM в журнал (append-only, аудит).
    async fn log_mdm_request(&self, w: MdmLogWrite) -> ApiResult<()>;
    /// Поставить входящее сообщение MDM в очередь (status=queued) — быстрый insert
    /// перед ACK. Возвращает id строки журнала для последующего finish.
    async fn enqueue_mdm_request(
        &self,
        object_type: &str,
        event_type: Option<&str>,
        msg_key: &str,
        raw: serde_json::Value,
    ) -> ApiResult<Uuid>;
    /// Зафиксировать итог обработки поставленного в очередь сообщения (по id).
    async fn finish_mdm_request(
        &self,
        id: Uuid,
        status: &str,
        applied: bool,
        error: Option<&str>,
    ) -> ApiResult<()>;
    /// Необработанные сообщения (status=queued) — для дренажа очереди на старте.
    async fn list_queued_mdm(&self) -> ApiResult<Vec<MdmInboxRecord>>;
    /// Статистика приёма MDM: (время последнего полученного сообщения, всего записей
    /// в журнале). Для панели статуса в админке.
    async fn mdm_ingest_stats(&self) -> ApiResult<(Option<chrono::DateTime<chrono::Utc>>, i64)>;
    /// Последние N входящих сообщений MDM (свежие сначала) — для аудита в админке.
    async fn list_mdm_requests(&self, limit: i64) -> ApiResult<Vec<MdmInboxRecord>>;
}

/// Суб-порт: исходящие отчёты в ESB (журнал).
#[async_trait]
pub trait EsbRepo: Send + Sync {
    /// Записать исходящий отчёт ESB (2.6) в журнал.
    async fn log_esb_report(&self, w: EsbLogWrite) -> ApiResult<()>;
    /// Последние N исходящих отчётов ESB (свежие сначала) — для аудита в админке.
    async fn list_esb_requests(&self, limit: i64) -> ApiResult<Vec<EsbOutboxRecord>>;
}

/// Суб-порт: локальные пользователи (управление учётками).
#[async_trait]
pub trait UserRepo: Send + Sync {
    /// Все локальные пользователи (без хэшей), свежие сначала.
    async fn list_local_users(&self) -> ApiResult<Vec<LocalUser>>;
    /// Данные для входа локального пользователя по логину (с хэшем), если есть.
    async fn find_local_user_auth(&self, username: &str) -> ApiResult<Option<LocalUserAuth>>;
    /// Email локального пользователя по логину (для уведомлений).
    async fn local_user_email(&self, username: &str) -> ApiResult<Option<String>>;
    /// Создать локального пользователя. Конфликт по username → ошибка.
    async fn create_local_user(&self, u: LocalUserNew) -> ApiResult<LocalUser>;
    /// Завести/обновить пользователя ЕЛК (OIDC) при входе. Новый — роль `reader`,
    /// без пароля, source=`oidc`; существующему обновляем имя/почту, РОЛЬ НЕ трогаем
    /// (её задаёт админ). Возвращает актуальную запись (с ролью).
    async fn upsert_oidc_user(
        &self,
        username: &str,
        name: &str,
        email: Option<&str>,
    ) -> ApiResult<LocalUser>;
    /// Обновить имя/роль/активность. Возвращает обновлённого (или None).
    async fn update_local_user(
        &self,
        id: Uuid,
        username: String,
        name: String,
        email: Option<String>,
        role: String,
        active: bool,
    ) -> ApiResult<Option<LocalUser>>;
    /// Сменить пароль (по хэшу). true — если пользователь найден.
    async fn set_local_user_password(&self, id: Uuid, password_hash: String) -> ApiResult<bool>;
    /// Удалить локального пользователя. true — если был.
    async fn delete_local_user(&self, id: Uuid) -> ApiResult<bool>;
}

/// Суб-порт: журнал входов (антиперебор).
#[async_trait]
pub trait LoginEventRepo: Send + Sync {
    /// Записать событие входа в журнал (best-effort на стороне вызова).
    async fn log_login_event(&self, ev: LoginEventNew) -> ApiResult<()>;
    /// Журнал входов по идентификатору (свежие сначала).
    async fn list_login_events(&self, username: &str, limit: i64) -> ApiResult<Vec<LoginEvent>>;
    /// Число неудачных попыток входа за последние `minutes` минут (для антиперебора).
    async fn recent_failed_logins(&self, username: &str, minutes: i64) -> ApiResult<i64>;
}

/// Суб-порт: двухфакторная аутентификация (TOTP + резервные коды).
#[async_trait]
pub trait TotpRepo: Send + Sync {
    /// TOTP-состояние пользователя (secret + включена ли 2FA).
    async fn get_user_totp(&self, username: &str) -> ApiResult<Option<UserTotp>>;
    /// Создать/обновить секрет TOTP и флаг включённости (upsert по username).
    async fn set_user_totp(&self, username: &str, secret: &str, enabled: bool) -> ApiResult<()>;
    /// Полностью убрать 2FA пользователя (секрет + резервные коды).
    async fn delete_user_totp(&self, username: &str) -> ApiResult<()>;
    /// Заменить резервные коды (sha256-хэши) пользователя.
    async fn set_recovery_codes(&self, username: &str, hashes: Vec<String>) -> ApiResult<()>;
    /// Погасить один резервный код по хэшу; true — если непогашенный код найден.
    async fn consume_recovery_code(&self, username: &str, code_hash: &str) -> ApiResult<bool>;
    /// Число оставшихся (непогашенных) резервных кодов.
    async fn count_recovery_codes(&self, username: &str) -> ApiResult<i64>;
}

/// Суб-порт: одноразовые ссылки регистрации.
#[async_trait]
pub trait RegistrationRepo: Send + Sync {
    /// Создать одноразовую ссылку регистрации.
    async fn create_registration_token(
        &self,
        t: RegistrationTokenNew,
    ) -> ApiResult<RegistrationToken>;
    /// Все ссылки регистрации (свежие сначала) — для админки.
    async fn list_registration_tokens(&self) -> ApiResult<Vec<RegistrationToken>>;
    /// Ссылка по токену (для проверки перед показом формы).
    async fn find_registration_token(&self, token: &str) -> ApiResult<Option<RegistrationToken>>;
    /// Атомарно «занять» токен (пометить использованным), если он валиден и не
    /// использован и не истёк. Возвращает роль из токена, иначе None.
    async fn reserve_registration_token(
        &self,
        token: &str,
        used_by: &str,
    ) -> ApiResult<Option<String>>;
    /// Освободить токен (откат брони), если создание пользователя не удалось.
    async fn release_registration_token(&self, token: &str) -> ApiResult<()>;
    /// Отозвать (удалить) ссылку регистрации. true — если была.
    async fn delete_registration_token(&self, id: Uuid) -> ApiResult<bool>;
}

/// Суб-порт: предназначенные роли ЕЛК (логин → роль до первого входа).
#[async_trait]
pub trait OidcGrantRepo: Send + Sync {
    /// Создать предназначенную роль ЕЛК («логин → роль»).
    async fn create_oidc_role_grant(&self, g: OidcRoleGrantNew) -> ApiResult<OidcRoleGrant>;
    /// Все предназначенные роли ЕЛК (свежие сначала) — для админки.
    async fn list_oidc_role_grants(&self) -> ApiResult<Vec<OidcRoleGrant>>;
    /// Удалить предназначенную роль ЕЛК. true — если была.
    async fn delete_oidc_role_grant(&self, id: Uuid) -> ApiResult<bool>;
}

/// Суб-порт: директория людей MDM (ФЛ/сотрудники).
#[async_trait]
pub trait PeopleRepo: Send + Sync {
    /// Апсерт человека (ФЛ) в директорию MDM по etalon id.
    async fn upsert_person(&self, p: PersonUpsert) -> ApiResult<()>;
    /// Апсерт трудового отношения (Сотрудники): помечает человека сотрудником и
    /// проставляет подразделение. Если человека ещё нет — создаёт заглушку.
    async fn upsert_employment(
        &self,
        person_id: &str,
        unit_id: Option<&str>,
        is_staff: bool,
    ) -> ApiResult<()>;
    /// Поиск людей по подстроке (ФИО/почта/логин), только активные сотрудники.
    async fn search_people(&self, query: &str, limit: i64) -> ApiResult<Vec<Person>>;
    /// Почта человека по логину (для уведомлений).
    async fn person_email(&self, login: &str) -> ApiResult<Option<String>>;
    /// Счётчики директории: (всего, активных сотрудников).
    async fn people_counts(&self) -> ApiResult<(i64, i64)>;
    /// Пометить человека неактивным (WipeDelete из MDM). true — если найден.
    async fn deactivate_person(&self, person_id: &str) -> ApiResult<bool>;
}

/// Суб-порт: персональный доступ к объекту + миграция идентичности (эти операции
/// затрагивают версии/замечания/аудит/доступ, поэтому в одном порту).
#[async_trait]
pub trait AccessRepo: Send + Sync {
    /// Гранты персонального доступа объекта (свежие сначала).
    async fn list_object_access(&self, object_id: Uuid) -> ApiResult<Vec<ObjectAccessGrant>>;
    /// Выдать доступ (идемпотентно).
    async fn grant_object_access(
        &self,
        object_id: Uuid,
        username: &str,
        granted_by: &str,
    ) -> ApiResult<()>;
    /// Отозвать доступ. true — если был.
    async fn revoke_object_access(&self, object_id: Uuid, username: &str) -> ApiResult<bool>;

    /// Перенести идентичность `from` → `to` (миграция локального логина в ЕЛК):
    /// автор версий/замечаний, актор аудита, персональный доступ. Возвращает число
    /// затронутых записей версий.
    async fn reassign_identity(&self, from: &str, to: &str) -> ApiResult<u64>;
}

/// Порт хранилища — агрегат всех суб-портов. Инфраструктура (`MemoryRepo`/`PgRepo`)
/// реализует каждый суб-порт отдельным `impl`. Потребители всего хранилища берут
/// `Arc<dyn Repo>`; плагин может зависеть только от своего суб-порта.
#[async_trait]
pub trait Repo:
    ObjectRepo
    + NotificationRepo
    + SettingsRepo
    + ReferenceRepo
    + MdmRepo
    + EsbRepo
    + UserRepo
    + LoginEventRepo
    + TotpRepo
    + RegistrationRepo
    + OidcGrantRepo
    + PeopleRepo
    + AccessRepo
    + Send
    + Sync
{
}
