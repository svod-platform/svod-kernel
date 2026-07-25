//! Миграции, принадлежащие плагину (фаза 6, шаг 4).
//!
//! Плагин, у которого есть свои таблицы, должен привозить их с собой — иначе
//! новый проект вынужден дописывать чужие таблицы в общий каталог миграций.
//! Здесь только КОНТРАКТ: версия + SQL. Применяет их реализация хранилища
//! (у нас Postgres), она же ведёт учёт применённого.
//!
//! **Ограничение, принятое осознанно.** Существующие таблицы (карточки, учётки,
//! очередь MDM, справочники, уведомления) остаются в общих миграциях продукта:
//! боевая база уже накачена, и переписывать историю миграций нельзя. Механизм
//! введён для НОВЫХ таблиц — их плагин объявляет у себя.
use std::fmt;

/// Одна миграция плагина: версия и SQL наката.
///
/// Версия — произвольная строка, уникальная в рамках плагина; порядок применения
/// — лексикографический, поэтому удобен формат даты (`2026-07-25-000000_init`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Migration {
    pub version: &'static str,
    pub sql: &'static str,
}

impl fmt::Display for Migration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.version)
    }
}

/// Отобрать неприменённые миграции в порядке версий.
///
/// Вынесено отдельно от исполнения, чтобы логика выбора проверялась без базы.
pub fn pending<'a>(all: &'a [Migration], applied: &[String]) -> Vec<&'a Migration> {
    let mut out: Vec<&Migration> = all
        .iter()
        .filter(|m| !applied.iter().any(|a| a == m.version))
        .collect();
    out.sort_by_key(|m| m.version);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Migration = Migration {
        version: "2026-01-01-000000_a",
        sql: "select 1",
    };
    const B: Migration = Migration {
        version: "2026-02-01-000000_b",
        sql: "select 2",
    };

    #[test]
    fn pending_skips_applied_and_sorts() {
        // Порядок в объявлении не важен — применяем по версии.
        let all = [B, A];
        let got = pending(&all, &[]);
        assert_eq!(got, vec![&A, &B]);

        let got = pending(&all, &["2026-01-01-000000_a".to_string()]);
        assert_eq!(got, vec![&B]);

        let got = pending(&all, &[A.version.to_string(), B.version.to_string()]);
        assert!(got.is_empty(), "всё применено — накатывать нечего");
    }
}
