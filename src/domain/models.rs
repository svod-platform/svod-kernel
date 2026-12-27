//! Shared SVOD domain types.
use std::collections::BTreeMap;

/// Translations of free-text fields, indexed by locale and camelCase field name. The typed fields
/// store the base values.
pub type Translations = BTreeMap<String, BTreeMap<String, String>>;

/// Use a nonempty translation for the requested locale, or fall back to the base value.
pub fn localized<'a>(base: &'a str, tr: &'a Translations, locale: &str, field: &str) -> &'a str {
    tr.get(locale)
        .and_then(|m| m.get(field))
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(base)
}

/// Translatable free-text fields on an object (keys in [`Translations`]). The single source of
/// truth for validation, forms, and EN display.
pub const TRANSLATABLE_OBJECT_FIELDS: &[&str] = &["name", "shortDescription"];

/// Merge submitted translations into existing ones: an empty value removes the key, and empty
/// locales are removed. Values are trimmed.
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

/// Fields whose base value is non-empty but lack a translation for the locale. Bilingual content
/// requires a translation for every POPULATED field (empty fields do not).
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
