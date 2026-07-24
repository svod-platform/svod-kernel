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

/// Переводимые свободнотекстовые поля версии, общие для всех типов объектов.
/// Типоспецифичные добавляются в [`translatable_version_fields`].
pub const TRANSLATABLE_VERSION_FIELDS: &[&str] = &[
    "purpose",
    "targetUsers",
    "useCases",
    "prohibitedUses",
    "expectedOutcome",
    "applicabilityBounds",
    // Блок «Данные»: переводятся только текстовые (флаг personalData — нет).
    "inputDataTypes",
    "inputDataDescription",
    "outputDataTypes",
    "outputDataDescription",
    "sensitiveDataCategories",
    // Блок «Общие» (фаза 2): переводимые тексты (списки tags/critical_dependencies — нет).
    "changeReason",
    "supportProcess",
    "securityRequirements",
    "externalComponentConstraints",
];

/// Переводимые текстовые поля, специфичные для модели (блок «ИИ-модель»).
pub const TRANSLATABLE_MODEL_FIELDS: &[&str] = &[
    "architecture",
    "licenseConstraints",
    "infrastructureRequirements",
    "trainingData",
    "testData",
    "modelMetrics",
    "biasNotes",
];

/// Переводимые текстовые поля, специфичные для сервиса (блок «ИИ-сервис», фаза 2).
pub const TRANSLATABLE_SERVICE_FIELDS: &[&str] = &[
    "modelUsageMode",
    "inputValidation",
    "modelFailureBehavior",
    "userActionLogging",
    "capacityLimits",
];

/// Полный список переводимых полей версии с учётом типа объекта: у модели —
/// плюс модельные тексты, у сервиса — плюс сервисные.
pub fn translatable_version_fields(object_type: ObjectType) -> Vec<&'static str> {
    let mut v = TRANSLATABLE_VERSION_FIELDS.to_vec();
    match object_type {
        ObjectType::Model => v.extend_from_slice(TRANSLATABLE_MODEL_FIELDS),
        ObjectType::AiService => v.extend_from_slice(TRANSLATABLE_SERVICE_FIELDS),
    }
    v
}

/// Пары (ключ поля, базовое RU-значение) для переводимых полей версии.
pub fn version_translatable_pairs(v: &CardVersion) -> Vec<(&'static str, &str)> {
    vec![
        ("purpose", v.purpose.as_str()),
        ("targetUsers", v.target_users.as_str()),
        ("useCases", v.use_cases.as_str()),
        ("prohibitedUses", v.prohibited_uses.as_str()),
        ("expectedOutcome", v.expected_outcome.as_str()),
        ("applicabilityBounds", v.applicability_bounds.as_str()),
        ("inputDataTypes", v.input_data_types.as_str()),
        ("inputDataDescription", v.input_data_description.as_str()),
        ("outputDataTypes", v.output_data_types.as_str()),
        ("outputDataDescription", v.output_data_description.as_str()),
        (
            "sensitiveDataCategories",
            v.sensitive_data_categories.as_str(),
        ),
        ("architecture", v.architecture.as_str()),
        ("licenseConstraints", v.license_constraints.as_str()),
        ("changeReason", v.change_reason.as_str()),
        ("supportProcess", v.support_process.as_str()),
        ("securityRequirements", v.security_requirements.as_str()),
        (
            "externalComponentConstraints",
            v.external_component_constraints.as_str(),
        ),
        ("modelUsageMode", v.model_usage_mode.as_str()),
        ("inputValidation", v.input_validation.as_str()),
        ("modelFailureBehavior", v.model_failure_behavior.as_str()),
        ("userActionLogging", v.user_action_logging.as_str()),
        ("capacityLimits", v.capacity_limits.as_str()),
        (
            "infrastructureRequirements",
            v.infrastructure_requirements.as_str(),
        ),
        ("trainingData", v.training_data.as_str()),
        ("testData", v.test_data.as_str()),
        ("modelMetrics", v.model_metrics.as_str()),
        ("biasNotes", v.bias_notes.as_str()),
    ]
}

/// Русская метка переводимого поля (для сообщений валидации). Неизвестный ключ
/// возвращается как есть.
pub fn field_label(field: &str) -> &str {
    match field {
        "name" => "Наименование",
        "shortDescription" => "Краткое описание",
        "purpose" => "Назначение",
        "targetUsers" => "Целевые пользователи",
        "useCases" => "Основные сценарии использования",
        "prohibitedUses" => "Запрещённые и нежелательные сценарии",
        "expectedOutcome" => "Ожидаемый результат использования",
        "applicabilityBounds" => "Границы применимости",
        "inputDataTypes" => "Типы входных данных",
        "inputDataDescription" => "Описание входных данных",
        "outputDataTypes" => "Типы выходных данных",
        "outputDataDescription" => "Описание выходных данных",
        "sensitiveDataCategories" => "Категории чувствительных данных",
        "architecture" => "Семейство / архитектура",
        "licenseConstraints" => "Ограничения лицензии",
        "changeReason" => "Причина изменения версии",
        "supportProcess" => "Порядок поддержки",
        "securityRequirements" => "Требования ИБ",
        "externalComponentConstraints" => "Ограничения по внешним компонентам",
        "modelUsageMode" => "Режим работы модели в сервисе",
        "inputValidation" => "Требования к входному контролю",
        "modelFailureBehavior" => "Поведение при отказе модели",
        "userActionLogging" => "Логирование действий пользователя",
        "capacityLimits" => "Ограничения нагрузки",
        "infrastructureRequirements" => "Требования к инфраструктуре",
        "trainingData" => "Данные обучения",
        "testData" => "Данные тестирования",
        "modelMetrics" => "Метрики модели",
        "biasNotes" => "Известные смещения / bias",
        other => other,
    }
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
pub fn missing_en_translations(
    pairs: &[(&'static str, &str)],
    tr: &Translations,
    locale: &str,
) -> Vec<&'static str> {
    let m = tr.get(locale);
    pairs
        .iter()
        .filter(|(_, base)| !base.trim().is_empty())
        .filter(|(f, _)| {
            m.and_then(|m| m.get(*f))
                .map(|s| s.trim().is_empty())
                .unwrap_or(true)
        })
        .map(|(f, _)| *f)
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ObjectType {
    AiService,
    Model,
}

impl ObjectType {
    /// Строковый идентификатор типа (совпадает с id в схеме продукта и serde).
    pub fn id(self) -> &'static str {
        match self {
            ObjectType::AiService => "ai_service",
            ObjectType::Model => "model",
        }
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

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CardVersion {
    pub id: Uuid,
    pub version_label: String,
    pub status: VersionStatus,
    pub visibility: Visibility,
    pub purpose: String,
    // Блок «Назначение и применение» (фаза 1). Свободнотекстовые, переводимые.
    #[serde(default)]
    pub target_users: String,
    #[serde(default)]
    pub use_cases: String,
    #[serde(default)]
    pub prohibited_uses: String,
    #[serde(default)]
    pub expected_outcome: String,
    #[serde(default)]
    pub applicability_bounds: String,
    // Блок «Данные, входы и выходы» (фаза 1). Тексты переводимые; personal_data — флаг.
    #[serde(default)]
    pub input_data_types: String,
    #[serde(default)]
    pub input_data_description: String,
    #[serde(default)]
    pub output_data_types: String,
    #[serde(default)]
    pub output_data_description: String,
    #[serde(default)]
    pub sensitive_data_categories: String,
    #[serde(default)]
    pub personal_data: bool,
    // Блок «Риски» (фаза 1). Перечисления, не переводятся.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub risk_level: Option<RiskLevel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub human_oversight: Option<HumanOversight>,
    // Блок «ИИ-модель: происхождение/архитектура/лицензия» (фаза 1, только для моделей).
    // architecture и license_constraints — переводимые; остальное — нет.
    #[serde(default)]
    pub architecture: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_license: Option<String>,
    #[serde(default)]
    pub license_constraints: String,
    #[serde(default)]
    pub supported_languages: Vec<String>,
    #[serde(default)]
    pub supported_modalities: Vec<String>,
    // Блок «Общие поля» (фаза 2). Тексты переводимые; tags/critical_dependencies — списки.
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub change_reason: String,
    #[serde(default)]
    pub support_process: String,
    #[serde(default)]
    pub security_requirements: String,
    #[serde(default)]
    pub external_component_constraints: String,
    #[serde(default)]
    pub critical_dependencies: Vec<String>,
    // Блок «ИИ-сервис» (фаза 2, только для сервисов). Тексты переводимые; роли — список.
    #[serde(default)]
    pub model_usage_mode: String,
    #[serde(default)]
    pub service_user_roles: Vec<String>,
    #[serde(default)]
    pub input_validation: String,
    #[serde(default)]
    pub model_failure_behavior: String,
    #[serde(default)]
    pub user_action_logging: String,
    #[serde(default)]
    pub capacity_limits: String,
    // Блок «ИИ-модель: артефакт» (фаза 2, только для моделей).
    #[serde(default)]
    pub model_artifact_version: String,
    #[serde(default)]
    pub artifact_location: String,
    #[serde(default)]
    pub artifact_format: String,
    #[serde(default)]
    pub infrastructure_requirements: String,
    // Блок «ИИ-модель: обучение и оценка» (фаза 2, только для моделей).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub training_date: Option<NaiveDate>,
    #[serde(default)]
    pub training_data: String,
    #[serde(default)]
    pub test_data: String,
    #[serde(default)]
    pub model_metrics: String,
    #[serde(default)]
    pub bias_notes: String,
    pub business_owner: String,
    pub technical_owner: String,
    pub deployment_zone: String,
    // типоспецифика ИИ-сервиса
    #[serde(default)]
    pub interfaces: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exposure_type: Option<String>,
    #[serde(default)]
    pub used_models: Vec<String>,
    // типоспецифика модели
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_class: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_origin: Option<String>,
    #[serde(default)]
    pub used_by_services: Vec<String>,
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
}

impl Default for CardVersion {
    /// Пустая версия: генерик-поля — нейтральные заглушки (перекрываются вызывающим),
    /// все продуктовые поля — «пусто». Нужен для сборки версии из обобщённого JSONB
    /// `data` (фаза 4, шаг 5): `CardVersion { генерик из колонок, ..default() }`, затем
    /// продуктовые поля накатываются через [`CardVersion::set_field`]. `status`/
    /// `visibility` здесь произвольны — вызывающий всегда задаёт их из своих данных.
    fn default() -> Self {
        CardVersion {
            id: Uuid::nil(),
            version_label: String::new(),
            status: VersionStatus::Draft,
            visibility: Visibility::Public,
            purpose: String::new(),
            target_users: String::new(),
            use_cases: String::new(),
            prohibited_uses: String::new(),
            expected_outcome: String::new(),
            applicability_bounds: String::new(),
            input_data_types: String::new(),
            input_data_description: String::new(),
            output_data_types: String::new(),
            output_data_description: String::new(),
            sensitive_data_categories: String::new(),
            personal_data: false,
            risk_level: None,
            human_oversight: None,
            architecture: String::new(),
            base_model: None,
            model_provider: None,
            model_license: None,
            license_constraints: String::new(),
            supported_languages: Vec::new(),
            supported_modalities: Vec::new(),
            tags: Vec::new(),
            change_reason: String::new(),
            support_process: String::new(),
            security_requirements: String::new(),
            external_component_constraints: String::new(),
            critical_dependencies: Vec::new(),
            model_usage_mode: String::new(),
            service_user_roles: Vec::new(),
            input_validation: String::new(),
            model_failure_behavior: String::new(),
            user_action_logging: String::new(),
            capacity_limits: String::new(),
            model_artifact_version: String::new(),
            artifact_location: String::new(),
            artifact_format: String::new(),
            infrastructure_requirements: String::new(),
            training_date: None,
            training_data: String::new(),
            test_data: String::new(),
            model_metrics: String::new(),
            bias_notes: String::new(),
            business_owner: String::new(),
            technical_owner: String::new(),
            deployment_zone: String::new(),
            interfaces: Vec::new(),
            exposure_type: None,
            used_models: Vec::new(),
            model_class: None,
            model_origin: None,
            used_by_services: Vec::new(),
            based_on_version_id: None,
            translations: Translations::default(),
            created_by: String::new(),
            created_at: NaiveDate::from_ymd_opt(1970, 1, 1).expect("эпоха 1970-01-01 валидна"),
            published_at: None,
            archived_at: None,
            artifacts: Vec::new(),
            notes: Vec::new(),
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
    /// Значение продуктового поля по camelCase-имени как JSON (обобщённый доступ для
    /// схема-движка: динамическая форма, валидация). Пока читает типизированные поля;
    /// когда продуктовые поля переедут в JSONB `data`, тело станет `self.data[name]`.
    /// Неизвестное имя → `Null`.
    pub fn get_field(&self, name: &str) -> serde_json::Value {
        use serde_json::to_value as v;
        let r = match name {
            "purpose" => v(&self.purpose),
            "targetUsers" => v(&self.target_users),
            "useCases" => v(&self.use_cases),
            "prohibitedUses" => v(&self.prohibited_uses),
            "expectedOutcome" => v(&self.expected_outcome),
            "applicabilityBounds" => v(&self.applicability_bounds),
            "inputDataTypes" => v(&self.input_data_types),
            "inputDataDescription" => v(&self.input_data_description),
            "outputDataTypes" => v(&self.output_data_types),
            "outputDataDescription" => v(&self.output_data_description),
            "sensitiveDataCategories" => v(&self.sensitive_data_categories),
            "personalData" => v(self.personal_data),
            "riskLevel" => v(self.risk_level),
            "humanOversight" => v(self.human_oversight),
            "architecture" => v(&self.architecture),
            "baseModel" => v(&self.base_model),
            "modelProvider" => v(&self.model_provider),
            "modelLicense" => v(&self.model_license),
            "licenseConstraints" => v(&self.license_constraints),
            "supportedLanguages" => v(&self.supported_languages),
            "supportedModalities" => v(&self.supported_modalities),
            "changeReason" => v(&self.change_reason),
            "supportProcess" => v(&self.support_process),
            "securityRequirements" => v(&self.security_requirements),
            "externalComponentConstraints" => v(&self.external_component_constraints),
            "criticalDependencies" => v(&self.critical_dependencies),
            "tags" => v(&self.tags),
            "modelUsageMode" => v(&self.model_usage_mode),
            "serviceUserRoles" => v(&self.service_user_roles),
            "inputValidation" => v(&self.input_validation),
            "modelFailureBehavior" => v(&self.model_failure_behavior),
            "userActionLogging" => v(&self.user_action_logging),
            "capacityLimits" => v(&self.capacity_limits),
            "interfaces" => v(&self.interfaces),
            "exposureType" => v(&self.exposure_type),
            "usedModels" => v(&self.used_models),
            "modelArtifactVersion" => v(&self.model_artifact_version),
            "artifactLocation" => v(&self.artifact_location),
            "artifactFormat" => v(&self.artifact_format),
            "infrastructureRequirements" => v(&self.infrastructure_requirements),
            "trainingDate" => v(self.training_date),
            "trainingData" => v(&self.training_data),
            "testData" => v(&self.test_data),
            "modelMetrics" => v(&self.model_metrics),
            "biasNotes" => v(&self.bias_notes),
            "businessOwner" => v(&self.business_owner),
            "technicalOwner" => v(&self.technical_owner),
            "deploymentZone" => v(&self.deployment_zone),
            "modelClass" => v(&self.model_class),
            "modelOrigin" => v(&self.model_origin),
            "usedByServices" => v(&self.used_by_services),
            _ => Ok(serde_json::Value::Null),
        };
        r.unwrap_or(serde_json::Value::Null)
    }

    /// Записать продуктовое поле по camelCase-имени из JSON. `true` — если имя
    /// известно и значение подошло по типу. Обобщённый setter для схема-движка.
    pub fn set_field(&mut self, name: &str, val: serde_json::Value) -> bool {
        use serde_json::from_value as fv;
        macro_rules! set {
            ($f:expr) => {
                match fv(val) {
                    Ok(x) => {
                        $f = x;
                        true
                    }
                    Err(_) => false,
                }
            };
        }
        match name {
            "purpose" => set!(self.purpose),
            "targetUsers" => set!(self.target_users),
            "useCases" => set!(self.use_cases),
            "prohibitedUses" => set!(self.prohibited_uses),
            "expectedOutcome" => set!(self.expected_outcome),
            "applicabilityBounds" => set!(self.applicability_bounds),
            "inputDataTypes" => set!(self.input_data_types),
            "inputDataDescription" => set!(self.input_data_description),
            "outputDataTypes" => set!(self.output_data_types),
            "outputDataDescription" => set!(self.output_data_description),
            "sensitiveDataCategories" => set!(self.sensitive_data_categories),
            "personalData" => set!(self.personal_data),
            "riskLevel" => set!(self.risk_level),
            "humanOversight" => set!(self.human_oversight),
            "architecture" => set!(self.architecture),
            "baseModel" => set!(self.base_model),
            "modelProvider" => set!(self.model_provider),
            "modelLicense" => set!(self.model_license),
            "licenseConstraints" => set!(self.license_constraints),
            "supportedLanguages" => set!(self.supported_languages),
            "supportedModalities" => set!(self.supported_modalities),
            "changeReason" => set!(self.change_reason),
            "supportProcess" => set!(self.support_process),
            "securityRequirements" => set!(self.security_requirements),
            "externalComponentConstraints" => set!(self.external_component_constraints),
            "criticalDependencies" => set!(self.critical_dependencies),
            "tags" => set!(self.tags),
            "modelUsageMode" => set!(self.model_usage_mode),
            "serviceUserRoles" => set!(self.service_user_roles),
            "inputValidation" => set!(self.input_validation),
            "modelFailureBehavior" => set!(self.model_failure_behavior),
            "userActionLogging" => set!(self.user_action_logging),
            "capacityLimits" => set!(self.capacity_limits),
            "interfaces" => set!(self.interfaces),
            "exposureType" => set!(self.exposure_type),
            "usedModels" => set!(self.used_models),
            "modelArtifactVersion" => set!(self.model_artifact_version),
            "artifactLocation" => set!(self.artifact_location),
            "artifactFormat" => set!(self.artifact_format),
            "infrastructureRequirements" => set!(self.infrastructure_requirements),
            "trainingDate" => set!(self.training_date),
            "trainingData" => set!(self.training_data),
            "testData" => set!(self.test_data),
            "modelMetrics" => set!(self.model_metrics),
            "biasNotes" => set!(self.bias_notes),
            "businessOwner" => set!(self.business_owner),
            "technicalOwner" => set!(self.technical_owner),
            "deploymentZone" => set!(self.deployment_zone),
            "modelClass" => set!(self.model_class),
            "modelOrigin" => set!(self.model_origin),
            "usedByServices" => set!(self.used_by_services),
            _ => false,
        }
    }

    /// Пусто ли поле по имени — обобщённо через `get_field` (для проверки
    /// обязательных полей из схемы). Пусто = null / пустая строка / пустой список.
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
