//! Module migrations.
//!
//! A plugin with its own tables should ship them itself; otherwise, a new project has to add
//! someone else's tables to the shared migration catalog. This defines only the CONTRACT: version +
//! SQL. The storage implementation (Postgres in our case) applies them and tracks which ones have
//! been applied.
//!
//! **Deliberate limitation.** Existing tables (cards, accounts, MDM queue, reference data,
//! notifications) remain in the product's shared migrations: the production database has already
//! been populated, and migration history cannot be rewritten. This mechanism is for NEW tables,
//! which the plugin declares itself.
use std::fmt;

/// One plugin migration: version and SQL to apply.
///
/// The version is an arbitrary string, unique within the plugin; migrations are applied in
/// lexicographic order, so a date-based format is convenient (`2026-07-25-000000_init`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Migration {
    pub version: &'static str,
    pub sql: &'static str,
    /// Marker table: if it already exists, the migration is considered applied and is NOT run.
    ///
    /// Needed when a plugin takes ownership of tables already created by the product's shared
    /// migrations in existing installations. The production database must not be changed: just mark
    /// the migration as applied. In a NEW project without these tables, the plugin creates them
    /// itself—that is the reason for the move.
    pub baseline: Option<&'static str>,
}

impl fmt::Display for Migration {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.version)
    }
}

impl Migration {
    /// Migration without a marker table (the usual case: a new plugin table).
    pub const fn new(version: &'static str, sql: &'static str) -> Self {
        Migration {
            version,
            sql,
            baseline: None,
        }
    }

    /// Migration skipped if the table already exists.
    pub const fn baseline(version: &'static str, table: &'static str, sql: &'static str) -> Self {
        Migration {
            version,
            sql,
            baseline: Some(table),
        }
    }
}

/// Select unapplied migrations in version order.
///
/// Kept separate from execution so selection logic can be tested without a database.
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
        // Declaration order does not matter; migrations are applied by version.
        let all = [B, A];
        let got = pending(&all, &[]);
        assert_eq!(got, vec![&A, &B]);

        let got = pending(&all, &["2026-01-01-000000_a".to_string()]);
        assert_eq!(got, vec![&B]);

        let got = pending(&all, &[A.version.to_string(), B.version.to_string()]);
        assert!(got.is_empty(), "Everything is applied — nothing to apply");
    }
}
