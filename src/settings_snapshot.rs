//! Current effective installation settings.
//!
//! Settings are stored in the database and overridden by the environment; the settings section
//! assembles them. But MANY components read them: email uses SMTP settings, the UI uses the
//! organization name and support contacts, and integrations use their own URLs.
//!
//! Previously, every reader called `svod_plugin_settings::effective_settings` directly — meaning
//! plugins depended on the settings section's crate at compile time, bypassing the service
//! registry. The “disable plugin” toggle was still an illusion: the code remained coupled.
//!
//! Here, settings are a snapshot in the registry: the owner updates it, and other components read
//! it. An added benefit: reads no longer hit the database on every request.
use std::sync::{PoisonError, RwLock};

use crate::domain::settings::Settings;

pub struct SettingsSnapshot(RwLock<Settings>);

impl SettingsSnapshot {
    pub fn new(s: Settings) -> Self {
        SettingsSnapshot(RwLock::new(s))
    }

    /// Current settings.
    pub fn get(&self) -> Settings {
        self.0
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Update the snapshot (after saving in the admin UI).
    pub fn set(&self, s: Settings) {
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = s;
    }
}

impl Default for SettingsSnapshot {
    fn default() -> Self {
        SettingsSnapshot::new(Settings::default())
    }
}

crate::port!(SettingsSnapshot, "SettingsSnapshot");

/// Application settings (defaults if the settings section is disabled).
pub fn current(p: &crate::AppState) -> Settings {
    p.get::<SettingsSnapshot>()
        .map(|s| s.get())
        .unwrap_or_default()
}
