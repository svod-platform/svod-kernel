//! Схема объектов приложения.
//!
//! [`ObjectSchema`] описывает типы и группы полей. Для каждого поля
//! [`FieldDescriptor`] задаёт имя, тип, обязательность и правила перевода.
//! Имена полей совпадают с ключами DTO и `translations`.

use serde::Serialize;
use utoipa::ToSchema;

/// Тип поля — определяет компонент ввода и формат значения.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    /// Однострочный текст.
    Text,
    /// Многострочный текст (свободное описание).
    TextArea,
    /// Флажок (да/нет).
    Bool,
    /// Дата.
    Date,
    /// Список строк (теги/значения через запятую).
    List,
    /// Выбор из фиксированного набора (`enum_options`).
    Enum,
    /// Значение из справочника (`reference_kind`).
    Reference,
}

/// Описание одного поля версии объекта.
#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FieldDescriptor {
    /// Имя поля в camelCase, общее для DTO, `translations` и JSONB `data`.
    pub name: &'static str,
    pub kind: FieldKind,
    /// Группа полей формы, например `data`.
    pub group: &'static str,
    /// Идентификаторы типов объекта, для которых поле ОБЯЗАТЕЛЬНО (пусто — необязательное).
    pub required_for: Vec<&'static str>,
    /// Показывать поле только для этих типов объекта (пусто — для всех).
    pub only_for: Vec<&'static str>,
    /// Свободнотекстовое переводимое поле (при двуязычной карточке нужен EN).
    pub translatable: bool,
    pub label_ru: &'static str,
    /// Английская метка (заполняется на шаге динамической формы; пока может быть пустой).
    pub label_en: &'static str,
    /// Варианты для `FieldKind::Enum`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enum_options: Option<Vec<&'static str>>,
    /// Вид справочника для `FieldKind::Reference`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference_kind: Option<&'static str>,
    /// Поле содержит коды связанных объектов каталога. Например, `relatedObjects`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub refs_objects: bool,
    /// ФИО или логин в этом поле определяет владельца карточки.
    /// Схема приложения помечает поля, которые учитывает `domain::access::owns`.
    #[serde(default)]
    pub owner: bool,
}

impl FieldDescriptor {
    /// Простое текстовое/областное/списочное поле без обязательности и enum-опций.
    pub fn new(name: &'static str, kind: FieldKind, group: &'static str) -> Self {
        FieldDescriptor {
            name,
            kind,
            group,
            required_for: Vec::new(),
            only_for: Vec::new(),
            translatable: false,
            label_ru: name,
            label_en: "",
            enum_options: None,
            reference_kind: None,
            refs_objects: false,
            owner: false,
        }
    }
    pub fn label(mut self, ru: &'static str) -> Self {
        self.label_ru = ru;
        self
    }
    /// Английская подпись поля. Без неё интерфейс на английском показывает
    /// русскую: `label_en` пуст, и остаётся только откат на `label_ru`.
    pub fn label_en(mut self, en: &'static str) -> Self {
        self.label_en = en;
        self
    }
    /// Значения поля — коды связанных объектов (см. [`FieldDescriptor::refs_objects`]).
    pub fn refs_objects(mut self) -> Self {
        self.refs_objects = true;
        self
    }
    pub fn translatable(mut self) -> Self {
        self.translatable = true;
        self
    }
    pub fn required_for(mut self, types: &[&'static str]) -> Self {
        self.required_for = types.to_vec();
        self
    }
    pub fn only_for(mut self, types: &[&'static str]) -> Self {
        self.only_for = types.to_vec();
        self
    }
    pub fn enum_options(mut self, opts: &[&'static str]) -> Self {
        self.enum_options = Some(opts.to_vec());
        self
    }
    /// Пометить поле как «владельческое» (значение даёт права на объект).
    pub fn owner(mut self) -> Self {
        self.owner = true;
        self
    }
    /// Пометить поле как значение из справочника `kind` (kind = `FieldKind::Reference`).
    pub fn reference(mut self, kind: &'static str) -> Self {
        self.kind = FieldKind::Reference;
        self.reference_kind = Some(kind);
        self
    }
}

/// Тип объекта каталога, например `resource` для ресурса данных.
#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ObjectTypeDescriptor {
    pub id: &'static str,
    pub label_ru: &'static str,
    pub label_en: &'static str,
    /// Префикс кода объекта, например `RES` в `RES-2026-001`.
    pub code_prefix: &'static str,
}

/// Группа полей формы (блок карточки): идентификатор + метки.
/// Нужна, чтобы заголовки блоков тоже приходили из схемы, а не из словаря
/// фронта — иначе новый продукт требовал бы правки i18n.
#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GroupDescriptor {
    pub id: &'static str,
    pub label_ru: &'static str,
    pub label_en: &'static str,
}

/// Схема объекта продукта: типы объектов + описание полей версии.
#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ObjectSchema {
    /// Стабильный идентификатор приложения.
    pub product: &'static str,
    pub object_types: Vec<ObjectTypeDescriptor>,
    /// Группы полей в порядке отображения (блоки карточки/формы).
    #[serde(default)]
    pub groups: Vec<GroupDescriptor>,
    pub fields: Vec<FieldDescriptor>,
}

impl ObjectSchema {
    /// Дескриптор поля по имени.
    pub fn field(&self, name: &str) -> Option<&FieldDescriptor> {
        self.fields.iter().find(|f| f.name == name)
    }
    /// Дескриптор типа объекта по id.
    pub fn object_type(&self, id: &str) -> Option<&ObjectTypeDescriptor> {
        self.object_types.iter().find(|t| t.id == id)
    }
    /// Метка поля (RU) — имя поля, если дескриптора нет.
    pub fn label_of<'a>(&'a self, name: &'a str) -> &'a str {
        self.field(name).map(|f| f.label_ru).unwrap_or(name)
    }
    /// Дескриптор группы по id.
    pub fn group(&self, id: &str) -> Option<&GroupDescriptor> {
        self.groups.iter().find(|g| g.id == id)
    }
    /// Имена полей, задающих владельца объекта.
    pub fn owner_fields(&self) -> Vec<&'static str> {
        self.fields
            .iter()
            .filter(|f| f.owner)
            .map(|f| f.name)
            .collect()
    }
    /// Имена переводимых полей, видимых для типа объекта (`only_for` пуст = для всех).
    pub fn translatable_for(&self, type_id: &str) -> Vec<&'static str> {
        self.fields
            .iter()
            .filter(|f| f.translatable && (f.only_for.is_empty() || f.only_for.contains(&type_id)))
            .map(|f| f.name)
            .collect()
    }
    /// Имена переводимых полей.
    pub fn translatable_fields(&self) -> Vec<&'static str> {
        self.fields
            .iter()
            .filter(|f| f.translatable)
            .map(|f| f.name)
            .collect()
    }
}

crate::port!(ObjectSchema, "ObjectSchema");
