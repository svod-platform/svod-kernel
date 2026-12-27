//! User directory.
//!
//! Plugins need to know “does this user exist?” and “what are they called?” — for example, when a
//! catalog grants personal access. Only the product knows where people come from: built-in
//! accounts, local database users, or an MDM directory. So this is just the MINIMAL contract, and
//! the host registers the source at startup ([`set_provider`]). If none is registered, the
//! directory is empty.
//!
//! The provider is asynchronous because sources access the database. The seam used to be
//! synchronous, forcing the catalog to access the account port directly — coupling that the shared
//! storage aggregate had hidden.

/// Directory entry: login and display name.
#[derive(Clone, Debug)]
pub struct DirectoryEntry {
    /// Stable identity identifier (see [`crate::domain::access::AuthUser::uid`]): plugins use it to
    /// resolve a domain actor to a login/full name for display. Not exposed externally (in HTTP
    /// account responses).
    pub uid: String,
    pub username: String,
    pub name: String,
    /// Email address, if known: needed for notification delivery and SMTP checks.
    pub email: Option<String>,
    /// Role (identifier from the product's model), used to address notifications.
    pub role: String,
    /// Avatar (image key/URL in shared storage), if set. Plugins use it to show the actor's face
    /// beside their name. None means show initials.
    pub avatar_url: Option<String>,
    /// Time zone (IANA, e.g. `Europe/Moscow`), if set by the user.
    ///
    /// Needed by background jobs with no request or browser: they calculate CALENDAR days (“due
    /// tomorrow”), and each person has their own calendar. None means use the server's default.
    pub timezone: Option<String>,
}

/// People directory: everyone known to the installation.
///
/// Core contract; the source is a plugin (our accounts come from built-in accounts ∪ local users ∪
/// the MDM directory). The provider used to live in a global `OnceLock`: a second application in
/// the process silently overwrote the first one's directory, and `entries()` returned someone
/// else's data from anywhere in the code.
#[async_trait::async_trait]
pub trait Directory: Send + Sync {
    /// All known accounts.
    async fn entries(&self) -> Vec<DirectoryEntry>;

    /// Display name for a login, or the login itself if not found.
    async fn name_of(&self, username: &str) -> String {
        self.entries()
            .await
            .into_iter()
            .find(|u| u.username == username)
            .map(|u| u.name)
            .unwrap_or_else(|| username.to_string())
    }

    /// Whether this account exists in the directory.
    async fn contains(&self, username: &str) -> bool {
        self.entries().await.iter().any(|u| u.username == username)
    }

    /// Directory entry by stable `uid` (domain actor), if known.
    async fn entry_by_uid(&self, uid: &str) -> Option<DirectoryEntry> {
        if uid.is_empty() {
            return None;
        }
        self.entries().await.into_iter().find(|u| u.uid == uid)
    }

    /// Login for a stable `uid` (domain actor), used to resolve uid→username for display. `None` if
    /// the actor is not in the directory.
    async fn username_of_uid(&self, uid: &str) -> Option<String> {
        self.entry_by_uid(uid).await.map(|u| u.username)
    }

    /// Email address for the username, if known.
    async fn email_of(&self, username: &str) -> Option<String> {
        self.entries()
            .await
            .into_iter()
            .find(|u| u.username == username)
            .and_then(|u| u.email)
    }
}

/// The application's user directory (empty if no provider is registered).
///
/// Convenient where the user directory is optional: code does not need to know whether this build
/// includes an account plugin.
pub async fn entries_of(p: &crate::AppState) -> Vec<DirectoryEntry> {
    match p.get::<dyn Directory>() {
        Some(d) => d.entries().await,
        None => Vec::new(),
    }
}

pub async fn name_of(p: &crate::AppState, username: &str) -> String {
    match p.get::<dyn Directory>() {
        Some(d) => d.name_of(username).await,
        None => username.to_string(),
    }
}

pub async fn contains(p: &crate::AppState, username: &str) -> bool {
    match p.get::<dyn Directory>() {
        Some(d) => d.contains(username).await,
        None => false,
    }
}

pub async fn email_of(p: &crate::AppState, username: &str) -> Option<String> {
    match p.get::<dyn Directory>() {
        Some(d) => d.email_of(username).await,
        None => None,
    }
}

/// Username for the stable `uid` (domain actor), if a provider is registered.
pub async fn username_of_uid(p: &crate::AppState, uid: &str) -> Option<String> {
    match p.get::<dyn Directory>() {
        Some(d) => d.username_of_uid(uid).await,
        None => None,
    }
}

crate::port!(dyn Directory, "Directory");
