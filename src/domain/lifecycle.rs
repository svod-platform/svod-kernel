//! Автомат состояний версии карточки и серверная валидация (концепция §2.7, §9).
//! Зеркалит airegistry-frontend/src/lifecycle.ts.
use crate::domain::access::Role;
use crate::domain::models::{CardVersion, ObjectType, VersionStatus};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum VersionAction {
    Submit,
    Withdraw,
    StartReview,
    Return,
    Approve,
    Publish,
    Unpublish,
    Archive,
}

pub struct ActionSpec {
    pub label: &'static str,
    pub from: &'static [VersionStatus],
    pub to: VersionStatus,
    pub roles: &'static [Role],
    pub requires_note: bool,
    pub requires_validation: bool,
}

use VersionStatus::*;

pub fn spec(action: VersionAction) -> ActionSpec {
    match action {
        VersionAction::Submit => ActionSpec {
            label: "Передать на проверку",
            from: &[Draft, NeedsRework],
            to: Submitted,
            roles: &[Role::Author, Role::Admin],
            requires_note: false,
            requires_validation: true,
        },
        VersionAction::Withdraw => ActionSpec {
            label: "Отозвать с проверки",
            from: &[Submitted],
            to: Draft,
            roles: &[Role::Author, Role::Admin],
            requires_note: false,
            requires_validation: false,
        },
        VersionAction::StartReview => ActionSpec {
            label: "Начать проверку",
            from: &[Submitted],
            to: InReview,
            roles: &[Role::Moderator, Role::Admin],
            requires_note: false,
            requires_validation: false,
        },
        VersionAction::Return => ActionSpec {
            label: "Вернуть на доработку",
            from: &[InReview],
            to: NeedsRework,
            roles: &[Role::Moderator, Role::Admin],
            requires_note: true,
            requires_validation: false,
        },
        VersionAction::Approve => ActionSpec {
            label: "Согласовать",
            from: &[InReview],
            to: Approved,
            roles: &[Role::Moderator, Role::Admin],
            requires_note: false,
            requires_validation: false,
        },
        VersionAction::Publish => ActionSpec {
            label: "Опубликовать",
            from: &[Approved],
            to: Published,
            roles: &[Role::Moderator, Role::Admin],
            requires_note: false,
            requires_validation: false,
        },
        VersionAction::Unpublish => ActionSpec {
            label: "Снять с публикации",
            from: &[Published],
            to: Archived,
            roles: &[Role::Admin],
            requires_note: false,
            requires_validation: false,
        },
        VersionAction::Archive => ActionSpec {
            label: "Архивировать версию",
            from: &[Draft, NeedsRework, Approved],
            to: Archived,
            roles: &[Role::Admin],
            requires_note: false,
            requires_validation: false,
        },
    }
}

pub fn is_editable(status: VersionStatus) -> bool {
    matches!(status, VersionStatus::Draft | VersionStatus::NeedsRework)
}

/// Доступные действия для статуса и роли (используется фронтом/будущим эндпоинтом).
#[allow(dead_code)]
pub fn available_actions(status: VersionStatus, role: Role) -> Vec<VersionAction> {
    use VersionAction::*;
    [
        Submit,
        Withdraw,
        StartReview,
        Return,
        Approve,
        Publish,
        Unpublish,
        Archive,
    ]
    .into_iter()
    .filter(|a| {
        let s = spec(*a);
        s.from.contains(&status) && s.roles.contains(&role)
    })
    .collect()
}

/// Проверка обязательных полей перед передачей версии на проверку.
/// При двуязычной карточке (`bilingual`) английские варианты свободнотекстовых
/// полей версии также обязательны.
pub fn missing_required_fields(
    object_type: ObjectType,
    bilingual: bool,
    v: &CardVersion,
) -> Vec<String> {
    let mut miss = Vec::new();
    let blank = |s: &str| s.trim().is_empty();
    if blank(&v.purpose) {
        miss.push("Назначение".into());
    }
    // При двуязычной карточке английский вариант обязателен для каждого ЗАПОЛНЕННОГО
    // переводимого поля версии.
    if bilingual {
        for f in crate::domain::models::missing_en_translations(
            &crate::domain::models::version_translatable_pairs(v),
            &v.translations,
            "en",
        ) {
            miss.push(format!("{} (англ.)", crate::domain::models::field_label(f)));
        }
    }
    if blank(&v.business_owner) {
        miss.push("Бизнес-владелец".into());
    }
    if blank(&v.technical_owner) {
        miss.push("Технический владелец".into());
    }
    if blank(&v.deployment_zone) {
        miss.push("Контур размещения".into());
    }
    match object_type {
        ObjectType::AiService => {
            if v.exposure_type.as_deref().unwrap_or("").trim().is_empty() {
                miss.push("Тип экспонирования".into());
            }
            if v.interfaces.is_empty() {
                miss.push("Используемые интерфейсы".into());
            }
        }
        ObjectType::Model => {
            if v.model_class.as_deref().unwrap_or("").trim().is_empty() {
                miss.push("Класс модели".into());
            }
            if v.model_origin.as_deref().unwrap_or("").trim().is_empty() {
                miss.push("Происхождение модели".into());
            }
        }
    }
    miss
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::models::*;
    use uuid::Uuid;

    fn blank_version() -> CardVersion {
        CardVersion {
            id: Uuid::new_v4(),
            version_label: "0.1".into(),
            status: VersionStatus::Draft,
            visibility: Visibility::AuthorAdminOnly,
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
            supported_languages: vec![],
            supported_modalities: vec![],
            tags: vec![],
            change_reason: String::new(),
            support_process: String::new(),
            security_requirements: String::new(),
            external_component_constraints: String::new(),
            critical_dependencies: vec![],
            model_usage_mode: String::new(),
            service_user_roles: vec![],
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
            interfaces: vec![],
            exposure_type: None,
            used_models: vec![],
            model_class: None,
            model_origin: None,
            used_by_services: vec![],
            based_on_version_id: None,
            translations: Translations::new(),
            created_by: "u".into(),
            created_at: chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            published_at: None,
            archived_at: None,
            artifacts: vec![],
            notes: vec![],
        }
    }

    #[test]
    fn editable_only_in_draft_and_rework() {
        assert!(is_editable(VersionStatus::Draft));
        assert!(is_editable(VersionStatus::NeedsRework));
        assert!(!is_editable(VersionStatus::Published));
        assert!(!is_editable(VersionStatus::InReview));
    }

    #[test]
    fn submit_requires_validation_and_author_role() {
        let s = spec(VersionAction::Submit);
        assert_eq!(s.to, VersionStatus::Submitted);
        assert!(s.requires_validation);
        assert!(s.roles.contains(&Role::Author));
        assert!(!s.roles.contains(&Role::Reader));
    }

    #[test]
    fn return_requires_note() {
        assert!(spec(VersionAction::Return).requires_note);
    }

    #[test]
    fn available_actions_by_status_and_role() {
        // Автор в черновике может отправить на проверку, но не согласовать.
        let a = available_actions(VersionStatus::Draft, Role::Author);
        assert!(a.contains(&VersionAction::Submit));
        assert!(!a.contains(&VersionAction::Approve));
        // Модератор на проверке: согласовать и вернуть.
        let m = available_actions(VersionStatus::InReview, Role::Moderator);
        assert!(m.contains(&VersionAction::Approve));
        assert!(m.contains(&VersionAction::Return));
        // Гость и читатель — никаких действий.
        assert!(available_actions(VersionStatus::Draft, Role::Guest).is_empty());
        assert!(available_actions(VersionStatus::InReview, Role::Reader).is_empty());
    }

    #[test]
    fn missing_fields_for_service() {
        let mut v = blank_version();
        // пустой сервис — не хватает всех обязательных + типоспецифичных
        let miss = missing_required_fields(ObjectType::AiService, false, &v);
        assert!(miss.contains(&"Назначение".to_string()));
        assert!(miss.contains(&"Используемые интерфейсы".to_string()));
        assert!(miss.contains(&"Тип экспонирования".to_string()));
        // заполнили — пусто
        v.purpose = "p".into();
        v.business_owner = "b".into();
        v.technical_owner = "t".into();
        v.deployment_zone = "d".into();
        v.exposure_type = Some("ext".into());
        v.interfaces = vec!["REST".into()];
        assert!(missing_required_fields(ObjectType::AiService, false, &v).is_empty());
    }

    #[test]
    fn missing_fields_for_model_type_specific() {
        let v = blank_version();
        let miss = missing_required_fields(ObjectType::Model, false, &v);
        assert!(miss.contains(&"Класс модели".to_string()));
        assert!(miss.contains(&"Происхождение модели".to_string()));
        // у модели НЕ требуются интерфейсы/экспонирование
        assert!(!miss.contains(&"Тип экспонирования".to_string()));
    }

    #[test]
    fn bilingual_requires_english_purpose() {
        let mut v = blank_version();
        v.purpose = "p".into();
        v.business_owner = "b".into();
        v.technical_owner = "t".into();
        v.deployment_zone = "d".into();
        v.model_class = Some("cls".into());
        v.model_origin = Some("orig".into());
        // русские поля заполнены → при одноязычной карточке пусто
        assert!(missing_required_fields(ObjectType::Model, false, &v).is_empty());
        // при двуязычной — не хватает английского назначения
        let miss = missing_required_fields(ObjectType::Model, true, &v);
        assert!(miss.contains(&"Назначение (англ.)".to_string()));
        v.translations
            .entry("en".into())
            .or_default()
            .insert("purpose".into(), "p-en".into());
        assert!(missing_required_fields(ObjectType::Model, true, &v).is_empty());
        // Заполнили новое поле блока 04 по-русски → при двуязычной карточке нужен его EN.
        v.target_users = "абитуриенты".into();
        let miss = missing_required_fields(ObjectType::Model, true, &v);
        assert!(miss.contains(&"Целевые пользователи (англ.)".to_string()));
        // пустые поля EN не требуют
        assert!(!miss.contains(&"Основные сценарии использования (англ.)".to_string()));
        v.translations
            .get_mut("en")
            .unwrap()
            .insert("targetUsers".into(), "applicants".into());
        assert!(missing_required_fields(ObjectType::Model, true, &v).is_empty());
    }
}
