//! Доменная модель реестра — соответствует docs/architecture/02-data-model.md.
use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// Переводы свободнотекстовых полей: локаль → поле → значение.
/// Русский — основной (в типизированных полях структур), сюда кладутся альтернативные
/// локали (например, «en»). Ключи поля — camelCase, как в DTO/фронте.
pub type Translations = BTreeMap<String, BTreeMap<String, String>>;

/// Значение поля с учётом локали: непустой перевод для локали, иначе базовое (RU).
pub fn localized<'a>(base: &'a str, tr: &'a Translations, locale: &str, field: &str) -> &'a str {
    tr.get(locale)
        .and_then(|m| m.get(field))
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(base)
}

/// Переводимые свободнотекстовые поля объекта (ключи в [`Translations`]).
/// Единый источник правды для валидации, формы и отображения EN.
pub const TRANSLATABLE_OBJECT_FIELDS: &[&str] = &["name", "shortDescription"];

/// Пары (ключ поля, базовое RU-значение) переводимых полей версии — ПО СХЕМЕ
/// продукта. Ядро не знает набор полей: он объявлен дескрипторами (`translatable`,
/// `only_for`), а значения читаются обобщённо через [`CardVersion::get_field`].
pub fn version_translatable_pairs(
    schema: &crate::domain::schema::ObjectSchema,
    object_type: &ObjectType,
    v: &CardVersion,
) -> Vec<(&'static str, String)> {
    schema
        .translatable_for(object_type.id())
        .into_iter()
        .map(|name| {
            let val = match v.get_field(name) {
                serde_json::Value::String(s) => s,
                // Поле не задано — «пусто» (иначе Null дал бы строку "null",
                // и незаполненное поле требовало бы перевода).
                serde_json::Value::Null => String::new(),
                other => other.to_string(),
            };
            (name, val)
        })
        .collect()
}

/// Слияние переданных переводов в существующие: пустое значение удаляет ключ,
/// опустевшие локали убираются. Значения тримятся.
pub fn merge_translations(into: &mut Translations, from: Translations) {
    for (locale, fields) in from {
        let slot = into.entry(locale).or_default();
        for (field, value) in fields {
            let v = value.trim();
            if v.is_empty() {
                slot.remove(&field);
            } else {
                slot.insert(field, v.to_string());
            }
        }
    }
    into.retain(|_, m| !m.is_empty());
}

/// Поля, у которых базовое (RU) значение непустое, но перевода в локали нет.
/// Двуязычность требует перевод для каждого ЗАПОЛНЕННОГО поля (пустые — не требуют).
pub fn missing_en_translations<S: AsRef<str>>(
    pairs: &[(&'static str, S)],
    tr: &Translations,
    locale: &str,
) -> Vec<&'static str> {
    let m = tr.get(locale);
    pairs
        .iter()
        .filter(|(_, base)| !base.as_ref().trim().is_empty())
        .filter(|(f, _)| {
            m.and_then(|m| m.get(*f))
                .map(|s| s.trim().is_empty())
                .unwrap_or(true)
        })
        .map(|(f, _)| *f)
        .collect()
}

/// Тип объекта — СТРОКОВЫЙ идентификатор из схемы продукта (`ai_service`/`model`
/// у реестра ИИ, `article`/`monograph` у публикаций). Ядро типы не перечисляет:
/// их состав объявляет продукт (`ObjectSchema::object_types`), а валидацию при
/// создании объекта делает каталог. В JSON/БД — та же строка, что и раньше.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(transparent)]
pub struct ObjectType(pub String);

impl ObjectType {
    pub fn new(id: impl Into<String>) -> Self {
        ObjectType(id.into())
    }
    /// Строковый идентификатор типа (совпадает с id в схеме продукта и serde).
    pub fn id(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for ObjectType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum OperationalStatus {
    Planned,
    InDevelopment,
    Pilot,
    Production,
    Suspended,
    Decommissioned,
    Archived,
}

/// Статус версии карточки (единица автомата состояний).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum VersionStatus {
    Draft,
    Submitted,
    InReview,
    NeedsRework,
    Approved,
    Published,
    Archived,
}

impl OperationalStatus {
    /// Человекочитаемая подпись (для аудита). Аудит пока RU-only — структурная
    /// локализация запланирована (см. docs/roadmap.md, нюанс i18n на сервере).
    pub fn label(self) -> &'static str {
        match self {
            OperationalStatus::Planned => "Планируется",
            OperationalStatus::InDevelopment => "Разработка",
            OperationalStatus::Pilot => "Пилот",
            OperationalStatus::Production => "Эксплуатация",
            OperationalStatus::Suspended => "Приостановлен",
            OperationalStatus::Decommissioned => "Выведен",
            OperationalStatus::Archived => "Архив",
        }
    }
}

impl VersionStatus {
    /// Человекочитаемая подпись статуса версии (для аудита).
    pub fn label(self) -> &'static str {
        match self {
            VersionStatus::Draft => "Черновик",
            VersionStatus::Submitted => "На проверке",
            VersionStatus::InReview => "Проверка",
            VersionStatus::NeedsRework => "На доработку",
            VersionStatus::Approved => "Согласовано",
            VersionStatus::Published => "Опубликовано",
            VersionStatus::Archived => "Архив",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    Public,
    Authenticated,
    InternalRestricted,
    AuthorAdminOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactType {
    Documentation,
    Repository,
    ApiSpec,
    ModelCard,
    TestReport,
    Security,
    Metrics,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactState {
    Added,
    Active,
    Invalid,
    Removed,
}

/// Уровень риска ИИ-объекта (перечисление, не переводится — локализуется метками).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    Low,
    Medium,
    High,
    Critical,
}

/// Режим участия человека в принятии решений.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum HumanOversight {
    /// Человек в контуре — подтверждает каждое решение.
    InLoop,
    /// Человек на контуре — контролирует и вмешивается выборочно.
    OnLoop,
    /// Человек вне контура — полностью автоматически.
    OutOfLoop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum NoteState {
    Open,
    Resolved,
    Rejected,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct VersionArtifact {
    pub id: Uuid,
    pub artifact_type: ArtifactType,
    pub title: String,
    pub url: String,
    pub visibility: Visibility,
    pub state: ArtifactState,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReviewNote {
    pub id: Uuid,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    pub body: String,
    pub state: NoteState,
    pub created_by: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AuditEvent {
    pub id: Uuid,
    pub action: String,
    pub actor_id: String,
    pub actor_role: String,
    pub occurred_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Версия карточки: генерик-поля жизненного цикла + ПРОДУКТОВЫЕ поля, которые
/// в JSON лежат на верхнем уровне рядом с ними. Состав продуктовых полей описан
/// эндпоинтом `GET /api/v1/schema` (он же — источник формы на фронте), поэтому
/// здесь они не перечислены.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CardVersion {
    pub id: Uuid,
    pub version_label: String,
    pub status: VersionStatus,
    pub visibility: Visibility,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub based_on_version_id: Option<Uuid>,
    /// Переводы свободнотекстовых полей версии (локаль → поле → значение).
    #[serde(default, skip_serializing_if = "Translations::is_empty")]
    #[schema(value_type = Object)]
    pub translations: Translations,
    pub created_by: String,
    pub created_at: NaiveDate,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published_at: Option<NaiveDate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<NaiveDate>,
    pub artifacts: Vec<VersionArtifact>,
    pub notes: Vec<ReviewNote>,
    /// ПРОДУКТОВЫЕ поля версии (фаза 4, шаг 7): карта camelCase-имя → значение.
    /// Ядро их не перечисляет — состав объявляет схема продукта (`ObjectSchema`),
    /// хранятся они в JSONB-колонке `data` (шаг 5). `serde(flatten)` сохраняет
    /// ПРЕЖНЮЮ форму JSON: поля лежат на верхнем уровне версии, как и раньше,
    /// поэтому фронт и внешние потребители изменений не замечают.
    #[serde(flatten)]
    #[schema(ignore)]
    pub data: serde_json::Map<String, serde_json::Value>,
}

impl Default for CardVersion {
    /// Пустая версия: генерик-поля — нейтральные заглушки (перекрываются
    /// вызывающим), продуктовых полей нет вовсе (`data` пуста).
    fn default() -> Self {
        CardVersion {
            id: Uuid::nil(),
            version_label: String::new(),
            status: VersionStatus::Draft,
            visibility: Visibility::Public,
            based_on_version_id: None,
            translations: Translations::default(),
            created_by: String::new(),
            created_at: NaiveDate::from_ymd_opt(1970, 1, 1).expect("эпоха 1970-01-01 валидна"),
            published_at: None,
            archived_at: None,
            artifacts: Vec::new(),
            notes: Vec::new(),
            data: serde_json::Map::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RegistryObject {
    pub id: Uuid,
    pub code: String,
    pub object_type: ObjectType,
    pub name: String,
    pub department: String,
    /// Кампус/институт (опционально) — из справочника `campus` (домен MDM
    /// «Кампусы/институты», ведётся вручную).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub campus: Option<String>,
    pub owner: String,
    pub operational_status: OperationalStatus,
    pub visibility: Visibility,
    pub short_description: String,
    /// Двуязычная карточка: если true, заполнены переводы всех свободнотекстовых
    /// полей объекта ([`TRANSLATABLE_OBJECT_FIELDS`]) и версий.
    pub bilingual: bool,
    /// Переводы свободнотекстовых полей объекта (локаль → поле → значение).
    #[serde(default, skip_serializing_if = "Translations::is_empty")]
    #[schema(value_type = Object)]
    pub translations: Translations,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current_published_version_id: Option<Uuid>,
    pub created_at: NaiveDate,
    pub updated_at: NaiveDate,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<NaiveDate>,
    pub versions: Vec<CardVersion>,
    pub audit: Vec<AuditEvent>,
}

impl CardVersion {
    /// Значение продуктового поля по camelCase-имени (обобщённый доступ для
    /// схема-движка: динамическая форма, валидация, хранение). Неизвестное имя
    /// или отсутствующий ключ → `Null`.
    pub fn get_field(&self, name: &str) -> serde_json::Value {
        self.data
            .get(name)
            .cloned()
            .unwrap_or(serde_json::Value::Null)
    }

    /// Записать продуктовое поле по имени. `Null` удаляет ключ (поле «не задано»).
    /// Возвращает `true` — набор полей задаёт схема продукта, а не ядро, поэтому
    /// отказывать по имени здесь нечему (валидация — по схеме, в каталоге).
    pub fn set_field(&mut self, name: &str, val: serde_json::Value) -> bool {
        if val.is_null() {
            self.data.remove(name);
        } else {
            self.data.insert(name.to_string(), val);
        }
        true
    }

    pub fn is_field_blank(&self, name: &str) -> bool {
        match self.get_field(name) {
            serde_json::Value::Null => true,
            serde_json::Value::String(s) => s.trim().is_empty(),
            serde_json::Value::Array(a) => a.is_empty(),
            _ => false,
        }
    }
}

impl RegistryObject {
    pub fn version(&self, id: Uuid) -> Option<&CardVersion> {
        self.versions.iter().find(|v| v.id == id)
    }
    pub fn version_mut(&mut self, id: Uuid) -> Option<&mut CardVersion> {
        self.versions.iter_mut().find(|v| v.id == id)
    }
    pub fn published_version(&self) -> Option<&CardVersion> {
        self.current_published_version_id
            .and_then(|id| self.version(id))
    }
}

/// Уведомление пользователя (история in-app колокольчика).
/// Материализуется по адресатам события жизненного цикла — одна строка на получателя.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Notification {
    pub id: Uuid,
    /// Логин получателя — наружу не отдаётся (выборка уже по нему).
    #[serde(skip)]
    pub recipient: String,
    pub code: String,
    pub object_id: Uuid,
    pub message: String,
    pub occurred_at: String,
    pub read: bool,
}

/// Источник записи справочника: локальная (наша БД, CRUD) или внешняя
/// (Keycloak/API ВШЭ — read-only, через провайдер).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReferenceOrigin {
    Local,
    External,
}

/// Запись открытого справочника (подразделение, контур, класс модели).
/// Системные перечисления (статусы/видимость) сюда не входят — они фиксированы.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReferenceEntry {
    pub id: Uuid,
    pub kind: String,
    pub value: String,
    pub label: String,
    /// Английская подпись (опционально). Пусто → на EN откатываемся на `label`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_en: Option<String>,
    /// Etalon ID записи в MDM (GUID) — для внешних записей от MDM (треб. 2.4).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mdm_id: Option<String>,
    pub origin: ReferenceOrigin,
    pub active: bool,
}

/// Запись журнала входящих сообщений MDM (аудит; append-only).
#[derive(Debug, Clone)]
pub struct MdmInboxRecord {
    pub id: Uuid,
    pub received_at: chrono::DateTime<chrono::Utc>,
    pub object_type: String,
    pub event_type: Option<String>,
    pub msg_key: String,
    pub raw: serde_json::Value,
    pub status: String,
    pub applied: bool,
    pub error: Option<String>,
}

/// Данные для записи входящего сообщения MDM в журнал.
#[derive(Debug, Clone)]
pub struct MdmLogWrite {
    pub object_type: String,
    pub event_type: Option<String>,
    pub msg_key: String,
    pub raw: serde_json::Value,
    pub status: String,
    pub applied: bool,
    pub error: Option<String>,
}

/// Запись журнала исходящих отчётов в ESB (2.6; append-only).
#[derive(Debug, Clone)]
pub struct EsbOutboxRecord {
    pub id: Uuid,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub object: String,
    pub etalon_id: String,
    pub result: i32,
    pub error_text: Option<String>,
    pub status: String,
    pub http_status: Option<i32>,
    pub response: Option<String>,
}

/// Данные для записи исходящего отчёта ESB в журнал.
#[derive(Debug, Clone)]
pub struct EsbLogWrite {
    pub object: String,
    pub etalon_id: String,
    pub result: i32,
    pub error_text: Option<String>,
    pub status: String,
    pub http_status: Option<i32>,
    pub response: Option<String>,
}

/// Человек из директории MDM (для выбора владельца/автора и уведомлений).
#[derive(Debug, Clone)]
pub struct Person {
    pub person_id: String,
    pub login: Option<String>,
    pub full_name: String,
    pub email_hse: Option<String>,
    pub is_active: bool,
    pub is_staff: bool,
    pub unit_id: Option<String>,
}

/// Данные ФЛ из MDM для upsert в директорию.
#[derive(Debug, Clone)]
pub struct PersonUpsert {
    pub person_id: String,
    pub login: Option<String>,
    pub corp_num: Option<String>,
    pub last_name: Option<String>,
    pub first_name: Option<String>,
    pub middle_name: Option<String>,
    pub full_name: String,
    pub email_hse: Option<String>,
    pub email_edu: Option<String>,
    pub is_active: bool,
}

/// Одноразовая ссылка регистрации локального пользователя.
#[derive(Debug, Clone)]
pub struct RegistrationToken {
    pub id: Uuid,
    pub token: String,
    pub role: String,
    pub note: Option<String>,
    pub expires_at: chrono::DateTime<chrono::Utc>,
    pub used_at: Option<chrono::DateTime<chrono::Utc>>,
    pub used_by: Option<String>,
    pub created_by: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Данные для создания ссылки регистрации.
#[derive(Debug, Clone)]
pub struct RegistrationTokenNew {
    pub token: String,
    pub role: String,
    pub note: Option<String>,
    pub expires_at: chrono::DateTime<chrono::Utc>,
    pub created_by: String,
}

/// Предназначенная роль для входа через ЕЛК: заданное заранее «логин → роль».
/// Применяется один раз при первом заведении пользователя из ЕЛК.
#[derive(Debug, Clone)]
pub struct OidcRoleGrant {
    pub id: Uuid,
    pub username: String,
    pub role: String,
    pub note: Option<String>,
    pub applied_at: Option<chrono::DateTime<chrono::Utc>>,
    pub created_by: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Данные для создания предназначенной роли ЕЛК.
#[derive(Debug, Clone)]
pub struct OidcRoleGrantNew {
    pub username: String,
    pub role: String,
    pub note: Option<String>,
    pub created_by: String,
}

/// Локальный пользователь (вход по логину/паролю), управляется админом.
#[derive(Debug, Clone)]
pub struct LocalUser {
    pub id: Uuid,
    pub username: String,
    pub name: String,
    pub email: Option<String>,
    pub role: String,
    pub active: bool,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub created_by: String,
    /// Источник учётной записи: `local` (вход по паролю) | `oidc` (вход через ЕЛК).
    pub source: String,
}

/// Данные для проверки входа локального пользователя (с хэшем пароля).
#[derive(Debug, Clone)]
pub struct LocalUserAuth {
    pub username: String,
    pub name: String,
    pub role: String,
    pub password_hash: String,
    pub active: bool,
}

/// Данные для создания локального пользователя.
#[derive(Debug, Clone)]
pub struct LocalUserNew {
    pub username: String,
    pub name: String,
    pub email: Option<String>,
    pub role: String,
    pub password_hash: String,
    pub created_by: String,
}

/// Событие входа (журнал безопасности): метаданные попытки входа.
#[derive(Debug, Clone)]
pub struct LoginEvent {
    pub id: Uuid,
    pub username: String,
    pub occurred_at: chrono::DateTime<chrono::Utc>,
    pub method: String,
    pub success: bool,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub browser: Option<String>,
    pub os: Option<String>,
}

/// Состояние двухфакторной аутентификации (TOTP) пользователя.
#[derive(Debug, Clone)]
pub struct UserTotp {
    pub username: String,
    pub secret: String,
    pub enabled: bool,
}

/// Данные для записи события входа.
#[derive(Debug, Clone)]
pub struct LoginEventNew {
    pub username: String,
    pub method: String,
    pub success: bool,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    pub browser: Option<String>,
    pub os: Option<String>,
}

/// Грант персонального доступа на редактирование объекта (делегирование).
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ObjectAccessGrant {
    pub username: String,
    pub granted_by: String,
    pub granted_at: String,
}
