//! Доменная модель реестра — соответствует docs/architecture/02-data-model.md.
use std::collections::BTreeMap;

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
