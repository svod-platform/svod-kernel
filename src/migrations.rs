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
    /// Таблица-признак: если она уже есть, миграция считается применённой и НЕ
    /// выполняется.
    ///
    /// Нужно там, где плагин забирает себе таблицы, которые в существующих
    /// установках уже созданы общими миграциями продукта. Боевую базу трогать
    /// нельзя: она просто отмечает миграцию как пройденную. А в НОВОМ проекте,
    /// где этих таблиц нет, плагин создаёт их сам — ради этого перенос и
    /// делается.
    pub baseline: Option<&'static str>,
}

impl fmt::Display for Migration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.version)
    }
}

impl Migration {
    /// Миграция без отметки-признака (обычный случай: новая таблица плагина).
    pub const fn new(version: &'static str, sql: &'static str) -> Self {
        Migration {
            version,
            sql,
            baseline: None,
        }
    }

    /// Миграция, которая пропускается, если таблица уже существует.
    pub const fn baseline(version: &'static str, table: &'static str, sql: &'static str) -> Self {
        Migration {
            version,
            sql,
            baseline: Some(table),
        }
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

    const A: Migration = Migration::new("2026-01-01-000000_a", "select 1");
    const B: Migration = Migration::new("2026-02-01-000000_b", "select 2");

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
