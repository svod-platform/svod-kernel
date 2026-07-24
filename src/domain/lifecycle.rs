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
///
/// Набор обязательных полей и их метки берутся из СХЕМЫ продукта (`schema`):
/// поле обязательно, если его `required_for` содержит тип объекта. При двуязычной
/// карточке (`bilingual`) английские варианты заполненных переводимых полей версии
/// также обязательны. Проверка «пусто» — через `CardVersion::is_field_blank` (шаг 3
/// обобщит её на JSONB `data`).
pub fn missing_required_fields(
    schema: &crate::domain::schema::ObjectSchema,
    object_type: ObjectType,
    bilingual: bool,
    v: &CardVersion,
) -> Vec<String> {
    let type_id = object_type.id().to_string();
    let type_id = type_id.as_str();
    let mut miss: Vec<String> = schema
        .fields
        .iter()
        .filter(|f| f.required_for.contains(&type_id) && v.is_field_blank(f.name))
        .map(|f| f.label_ru.to_string())
        .collect();
    // При двуязычной карточке английский вариант обязателен для каждого ЗАПОЛНЕННОГО
    // переводимого поля версии.
    if bilingual {
        let pairs = crate::domain::models::version_translatable_pairs(schema, &object_type, v);
        for f in crate::domain::models::missing_en_translations(&pairs, &v.translations, "en") {
            miss.push(format!("{} (англ.)", schema.label_of(f)));
        }
    }
    miss
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::models::*;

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

    // Тесты `missing_required_fields` (зависят от схемы продукта) вынесены в
    // `airegistry-api/tests/validation.rs`, где доступна `ai_schema`.
}
