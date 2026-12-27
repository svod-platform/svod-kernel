//! Application object schema.
//!
//! [`ObjectSchema`] describes field types and groups. For each field, [`FieldDescriptor`] defines
//! its name, type, requiredness, and translation rules. Field names match DTO keys and
//! `translations`.

use serde::Serialize;
use utoipa::ToSchema;

/// Field type — determines the input component and value format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    /// Single-line text.
    Text,
    /// Multiline text (free-form description).
    TextArea,
    /// Checkbox (yes/no).
    Bool,
    /// Date.
    Date,
    /// List of strings (tags/values separated by commas).
    List,
    /// Selection from a fixed set (`enum_options`).
    Enum,
    /// Value from a catalog (`reference_kind`).
    Reference,
}

/// Description of one field in an object version.
#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FieldDescriptor {
    /// Field name in camelCase, shared by the DTO, `translations`, and JSONB `data`.
    pub name: &'static str,
    pub kind: FieldKind,
    /// Form field group, for example `data`.
    pub group: &'static str,
    /// Object type IDs for which the field is REQUIRED (empty means optional).
    pub required_for: Vec<&'static str>,
    /// Show the field only for these object types (empty means all).
    pub only_for: Vec<&'static str>,
    /// Translatable free-text field (required in EN for a bilingual record).
    pub translatable: bool,
    pub label_ru: &'static str,
    /// English label (set in the dynamic form step; may be empty for now).
    pub label_en: &'static str,
    /// Options for `FieldKind::Enum`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub enum_options: Option<Vec<&'static str>>,
    /// Catalog kind for `FieldKind::Reference`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(nullable = false)]
    pub reference_kind: Option<&'static str>,
    /// This field holds codes of related catalog objects.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub refs_objects: bool,
    /// A full name or username in this field determines the record owner. The application schema
    /// marks fields checked by `domain::access::owns`.
    #[serde(default)]
    #[schema(required = true)]
    pub owner: bool,
}

impl FieldDescriptor {
    /// Simple text, textarea, or list field with no requiredness or enum options.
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
    /// Label used in English forms, validation errors and audit logs.
    pub fn label_en(mut self, en: &'static str) -> Self {
        self.label_en = en;
        self
    }

    pub fn display_label(&self) -> &'static str {
        if self.label_en.is_empty() {
            self.name
        } else {
            self.label_en
        }
    }
    /// Field values are codes of related objects (see [`FieldDescriptor::refs_objects`]).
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
    /// Mark the field as an owner field (its value grants access to the object).
    pub fn owner(mut self) -> Self {
        self.owner = true;
        self
    }
    /// Mark the field as a value from the `kind` catalog (`kind` = `FieldKind::Reference`).
    pub fn reference(mut self, kind: &'static str) -> Self {
        self.kind = FieldKind::Reference;
        self.reference_kind = Some(kind);
        self
    }
}

/// A catalog object type defined by the application.
#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ObjectTypeDescriptor {
    pub id: &'static str,
    pub label_ru: &'static str,
    pub label_en: &'static str,
    /// Object code prefix, for example `RES` in `RES-2026-001`.
    pub code_prefix: &'static str,
}

/// Form field group (record section): ID + labels. Needed so section headings also come from the
/// schema rather than the frontend dictionary; otherwise, adding a new application would require an
/// i18n change.
#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct GroupDescriptor {
    pub id: &'static str,
    pub label_ru: &'static str,
    pub label_en: &'static str,
}

/// Application object schema: object types + versioned field descriptions.
#[derive(Clone, Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ObjectSchema {
    /// Application identifier.
    pub product: &'static str,
    pub object_types: Vec<ObjectTypeDescriptor>,
    /// Field groups in display order (record/form sections).
    #[serde(default)]
    #[schema(required = true)]
    pub groups: Vec<GroupDescriptor>,
    pub fields: Vec<FieldDescriptor>,
}

impl ObjectSchema {
    /// Field descriptor by name.
    pub fn field(&self, name: &str) -> Option<&FieldDescriptor> {
        self.fields.iter().find(|f| f.name == name)
    }
    /// Object type descriptor by ID.
    pub fn object_type(&self, id: &str) -> Option<&ObjectTypeDescriptor> {
        self.object_types.iter().find(|t| t.id == id)
    }
    /// Use the display label if the schema contains the field, otherwise use its name.
    pub fn label_of<'a>(&'a self, name: &'a str) -> &'a str {
        self.field(name)
            .map(FieldDescriptor::display_label)
            .unwrap_or(name)
    }
    /// Group descriptor by ID.
    pub fn group(&self, id: &str) -> Option<&GroupDescriptor> {
        self.groups.iter().find(|g| g.id == id)
    }
    /// Field names that define object ownership.
    pub fn owner_fields(&self) -> Vec<&'static str> {
        self.fields
            .iter()
            .filter(|f| f.owner)
            .map(|f| f.name)
            .collect()
    }
    /// Names of translatable fields visible for the object type (`only_for` empty = all).
    pub fn translatable_for(&self, type_id: &str) -> Vec<&'static str> {
        self.fields
            .iter()
            .filter(|f| f.translatable && (f.only_for.is_empty() || f.only_for.contains(&type_id)))
            .map(|f| f.name)
            .collect()
    }
    /// Names of translatable fields.
    pub fn translatable_fields(&self) -> Vec<&'static str> {
        self.fields
            .iter()
            .filter(|f| f.translatable)
            .map(|f| f.name)
            .collect()
    }
}

crate::port!(ObjectSchema, "ObjectSchema");
