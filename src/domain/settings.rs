//! Typed view of the platform's system settings over key/value pairs. Stored as strings in
//! `app_settings`; this module provides defaults, parsing, and serialization.
use std::collections::HashMap;

/// SMTP connection encryption mode.
/// - `None` — no encryption (port 25, local sinks 1025/2525);
/// - `StartTls` — upgrade to TLS with the STARTTLS command (submission, usually 587);
/// - `Tls` — implicit TLS / SMTPS from the start of the connection (usually 465).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmtpSecurity {
    None,
    StartTls,
    Tls,
}

impl SmtpSecurity {
    pub fn as_str(self) -> &'static str {
        match self {
            SmtpSecurity::None => "none",
            SmtpSecurity::StartTls => "starttls",
            SmtpSecurity::Tls => "tls",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "starttls" => SmtpSecurity::StartTls,
            "tls" => SmtpSecurity::Tls,
            _ => SmtpSecurity::None,
        }
    }
}

/// Current settings. Secrets (passwords/tokens) are stored here but not exposed through the API;
/// only whether a value is set is returned.
#[derive(Debug, Clone)]
pub struct Settings {
    pub org_name: String,
    pub email_enabled: bool,
    pub smtp_host: String,
    pub smtp_port: u16,
    pub smtp_security: SmtpSecurity,
    pub smtp_username: String,
    pub smtp_password: String,
    /// Sender address (From).
    pub smtp_from: String,

    // OIDC settings.
    /// OIDC issuer URL. An empty value disables provider sign-in.
    pub oidc_issuer: String,
    pub oidc_client_id: String,
    pub oidc_client_secret: String,
    /// Where Keycloak redirects the code (.../api/v1/auth/oidc/callback).
    pub oidc_redirect_uri: String,
    /// Where to redirect the browser after successful sign-in (SPA).
    pub oidc_post_login_url: String,

    // ── MDM receiver (incoming webhook) ─────────────────────────
    /// Token in the `X-MDM-Token` header.
    pub mdm_webhook_token: String,
    /// Basic Auth for the incoming webhook (username/password).
    pub mdm_basic_user: String,
    pub mdm_basic_password: String,

    // ── Outbound calls to ESB ──────────────────────────────────
    /// ESB base URL; empty disables outbound calls.
    pub esb_base_url: String,
    pub esb_username: String,
    pub esb_password: String,
    /// Our subscriber system name in MDM (`source_system_name`).
    pub esb_source_system_name: String,
    // Public display settings (footer/help page), editable in the admin UI.
    /// Link to instructions (footer + help page). Empty → frontend/config default.
    pub instructions_url: String,
    /// Support email (help page).
    pub support_email: String,
    /// Support phone (empty → do not show).
    pub support_phone: String,
    /// Internal support phone (empty → do not show).
    pub support_ext: String,

    // LLM gateway settings.
    /// Full URL of the completions endpoint (Open WebUI/Ollama-compatible).
    pub webui_url: String,
    /// LLM gateway bearer token (not exposed; only whether a value is set is returned).
    pub webui_token: String,
    /// Model identifier on the gateway.
    pub webui_model: String,
    /// System prompt (optional).
    pub webui_system_prompt: String,
    /// Logins to exclude from emails addressed to an entire role (all moderators/administrators:
    /// “new version for review” and similar). Emails addressed to a person directly (because they
    /// are the author) are sent as usual.
    pub notify_email_exclude: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            org_name: "SVOD".into(),
            email_enabled: false,
            smtp_host: String::new(),
            smtp_port: 1025, // Default local sink (MailHog/maildev).
            smtp_security: SmtpSecurity::None,
            smtp_username: String::new(),
            smtp_password: String::new(),
            smtp_from: String::new(),
            oidc_issuer: String::new(),
            oidc_client_id: String::new(),
            oidc_client_secret: String::new(),
            oidc_redirect_uri: String::new(),
            oidc_post_login_url: String::new(),
            mdm_webhook_token: String::new(),
            mdm_basic_user: String::new(),
            mdm_basic_password: String::new(),
            esb_base_url: String::new(),
            esb_username: String::new(),
            esb_password: String::new(),
            esb_source_system_name: String::new(),
            instructions_url: String::new(),
            support_email: String::new(),
            support_phone: String::new(),
            support_ext: String::new(),
            webui_url: String::new(),
            webui_token: String::new(),
            webui_model: "gemma3:12b".into(),
            webui_system_prompt: String::new(),
            notify_email_exclude: Vec::new(),
        }
    }
}

impl Settings {
    /// Build from key/value pairs, applying defaults for missing keys.
    pub fn from_map(m: &HashMap<String, String>) -> Self {
        let mut s = Settings::default();
        if let Some(v) = m.get("org_name") {
            s.org_name = v.clone();
        }
        if let Some(v) = m.get("email_enabled") {
            s.email_enabled = v == "true";
        }
        if let Some(v) = m.get("smtp_host") {
            s.smtp_host = v.clone();
        }
        if let Some(v) = m.get("smtp_port")
            && let Ok(p) = v.parse()
        {
            s.smtp_port = p;
        }
        if let Some(v) = m.get("smtp_security") {
            s.smtp_security = SmtpSecurity::parse(v);
        }
        if let Some(v) = m.get("smtp_username") {
            s.smtp_username = v.clone();
        }
        if let Some(v) = m.get("smtp_password") {
            s.smtp_password = v.clone();
        }
        if let Some(v) = m.get("smtp_from") {
            s.smtp_from = v.clone();
        }
        if let Some(v) = m.get("oidc_issuer") {
            s.oidc_issuer = v.clone();
        }
        if let Some(v) = m.get("oidc_client_id") {
            s.oidc_client_id = v.clone();
        }
        if let Some(v) = m.get("oidc_client_secret") {
            s.oidc_client_secret = v.clone();
        }
        if let Some(v) = m.get("oidc_redirect_uri") {
            s.oidc_redirect_uri = v.clone();
        }
        if let Some(v) = m.get("oidc_post_login_url") {
            s.oidc_post_login_url = v.clone();
        }
        if let Some(v) = m.get("mdm_webhook_token") {
            s.mdm_webhook_token = v.clone();
        }
        if let Some(v) = m.get("mdm_basic_user") {
            s.mdm_basic_user = v.clone();
        }
        if let Some(v) = m.get("mdm_basic_password") {
            s.mdm_basic_password = v.clone();
        }
        if let Some(v) = m.get("esb_base_url") {
            s.esb_base_url = v.clone();
        }
        if let Some(v) = m.get("esb_username") {
            s.esb_username = v.clone();
        }
        if let Some(v) = m.get("esb_password") {
            s.esb_password = v.clone();
        }
        if let Some(v) = m.get("esb_source_system_name") {
            s.esb_source_system_name = v.clone();
        }
        if let Some(v) = m.get("instructions_url") {
            s.instructions_url = v.clone();
        }
        if let Some(v) = m.get("support_email") {
            s.support_email = v.clone();
        }
        if let Some(v) = m.get("support_phone") {
            s.support_phone = v.clone();
        }
        if let Some(v) = m.get("support_ext") {
            s.support_ext = v.clone();
        }
        if let Some(v) = m.get("webui_url") {
            s.webui_url = v.clone();
        }
        if let Some(v) = m.get("webui_token") {
            s.webui_token = v.clone();
        }
        if let Some(v) = m.get("webui_model") {
            s.webui_model = v.clone();
        }
        if let Some(v) = m.get("webui_system_prompt") {
            s.webui_system_prompt = v.clone();
        }
        if let Some(v) = m.get("notify_email_exclude") {
            s.notify_email_exclude = v
                .split(',')
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .map(str::to_string)
                .collect();
        }
        s
    }

    /// Flat key/value set for storage.
    pub fn to_pairs(&self) -> Vec<(String, String)> {
        vec![
            ("org_name".into(), self.org_name.clone()),
            ("email_enabled".into(), self.email_enabled.to_string()),
            ("smtp_host".into(), self.smtp_host.clone()),
            ("smtp_port".into(), self.smtp_port.to_string()),
            (
                "smtp_security".into(),
                self.smtp_security.as_str().to_string(),
            ),
            ("smtp_username".into(), self.smtp_username.clone()),
            ("smtp_password".into(), self.smtp_password.clone()),
            ("smtp_from".into(), self.smtp_from.clone()),
            ("oidc_issuer".into(), self.oidc_issuer.clone()),
            ("oidc_client_id".into(), self.oidc_client_id.clone()),
            ("oidc_client_secret".into(), self.oidc_client_secret.clone()),
            ("oidc_redirect_uri".into(), self.oidc_redirect_uri.clone()),
            (
                "oidc_post_login_url".into(),
                self.oidc_post_login_url.clone(),
            ),
            ("mdm_webhook_token".into(), self.mdm_webhook_token.clone()),
            ("mdm_basic_user".into(), self.mdm_basic_user.clone()),
            ("mdm_basic_password".into(), self.mdm_basic_password.clone()),
            ("esb_base_url".into(), self.esb_base_url.clone()),
            ("esb_username".into(), self.esb_username.clone()),
            ("esb_password".into(), self.esb_password.clone()),
            (
                "esb_source_system_name".into(),
                self.esb_source_system_name.clone(),
            ),
            ("instructions_url".into(), self.instructions_url.clone()),
            ("support_email".into(), self.support_email.clone()),
            ("support_phone".into(), self.support_phone.clone()),
            ("support_ext".into(), self.support_ext.clone()),
            ("webui_url".into(), self.webui_url.clone()),
            ("webui_token".into(), self.webui_token.clone()),
            ("webui_model".into(), self.webui_model.clone()),
            (
                "webui_system_prompt".into(),
                self.webui_system_prompt.clone(),
            ),
            (
                "notify_email_exclude".into(),
                self.notify_email_exclude.join(","),
            ),
        ]
    }

    /// The email channel is configured (can send) when enabled and both the host and sender address
    /// are set.
    pub fn email_configured(&self) -> bool {
        self.email_enabled && !self.smtp_host.trim().is_empty() && !self.smtp_from.trim().is_empty()
    }

    /// Static OIDC needs an issuer and explicit client credentials.
    pub fn oidc_configured(&self) -> bool {
        !self.oidc_issuer.trim().is_empty()
            && !self.oidc_client_id.trim().is_empty()
            && !self.oidc_client_secret.trim().is_empty()
    }

    /// The MDM receiver is enabled when the token OR the Basic Auth pair (username+password) is
    /// set.
    pub fn mdm_configured(&self) -> bool {
        !self.mdm_webhook_token.trim().is_empty()
            || (!self.mdm_basic_user.trim().is_empty() && !self.mdm_basic_password.is_empty())
    }

    /// Outbound calls to ESB are configured when the base URL is set.
    pub fn esb_configured(&self) -> bool {
        !self.esb_base_url.trim().is_empty()
    }

    /// The LLM microservice is configured when the completions endpoint URL is set.
    pub fn llm_configured(&self) -> bool {
        !self.webui_url.trim().is_empty()
    }
}

/// Environment-based setting overrides. Set (`Some`) fields override the database and appear
/// read-only in the admin UI (“set via environment”).
#[derive(Debug, Clone, Default)]
pub struct EnvOverrides {
    pub org_name: Option<String>,
    pub email_enabled: Option<bool>,
    pub smtp_host: Option<String>,
    pub smtp_port: Option<u16>,
    pub smtp_security: Option<SmtpSecurity>,
    pub smtp_username: Option<String>,
    pub smtp_password: Option<String>,
    pub smtp_from: Option<String>,
    pub oidc_issuer: Option<String>,
    pub oidc_client_id: Option<String>,
    pub oidc_client_secret: Option<String>,
    pub oidc_redirect_uri: Option<String>,
    pub oidc_post_login_url: Option<String>,
    pub mdm_webhook_token: Option<String>,
    pub mdm_basic_user: Option<String>,
    pub mdm_basic_password: Option<String>,
    pub esb_base_url: Option<String>,
    pub esb_username: Option<String>,
    pub esb_password: Option<String>,
    pub esb_source_system_name: Option<String>,
    pub webui_url: Option<String>,
    pub webui_token: Option<String>,
    pub webui_model: Option<String>,
    pub webui_system_prompt: Option<String>,
}

impl EnvOverrides {
    /// Apply environment overrides over the settings (environment takes precedence over the
    /// database).
    pub fn apply(&self, s: &mut Settings) {
        if let Some(v) = &self.org_name {
            s.org_name = v.clone();
        }
        if let Some(v) = self.email_enabled {
            s.email_enabled = v;
        }
        if let Some(v) = &self.smtp_host {
            s.smtp_host = v.clone();
        }
        if let Some(v) = self.smtp_port {
            s.smtp_port = v;
        }
        if let Some(v) = self.smtp_security {
            s.smtp_security = v;
        }
        if let Some(v) = &self.smtp_username {
            s.smtp_username = v.clone();
        }
        if let Some(v) = &self.smtp_password {
            s.smtp_password = v.clone();
        }
        if let Some(v) = &self.smtp_from {
            s.smtp_from = v.clone();
        }
        if let Some(v) = &self.oidc_issuer {
            s.oidc_issuer = v.clone();
        }
        if let Some(v) = &self.oidc_client_id {
            s.oidc_client_id = v.clone();
        }
        if let Some(v) = &self.oidc_client_secret {
            s.oidc_client_secret = v.clone();
        }
        if let Some(v) = &self.oidc_redirect_uri {
            s.oidc_redirect_uri = v.clone();
        }
        if let Some(v) = &self.oidc_post_login_url {
            s.oidc_post_login_url = v.clone();
        }
        if let Some(v) = &self.mdm_webhook_token {
            s.mdm_webhook_token = v.clone();
        }
        if let Some(v) = &self.mdm_basic_user {
            s.mdm_basic_user = v.clone();
        }
        if let Some(v) = &self.mdm_basic_password {
            s.mdm_basic_password = v.clone();
        }
        if let Some(v) = &self.esb_base_url {
            s.esb_base_url = v.clone();
        }
        if let Some(v) = &self.esb_username {
            s.esb_username = v.clone();
        }
        if let Some(v) = &self.esb_password {
            s.esb_password = v.clone();
        }
        if let Some(v) = &self.esb_source_system_name {
            s.esb_source_system_name = v.clone();
        }
        if let Some(v) = &self.webui_url {
            s.webui_url = v.clone();
        }
        if let Some(v) = &self.webui_token {
            s.webui_token = v.clone();
        }
        if let Some(v) = &self.webui_model {
            s.webui_model = v.clone();
        }
        if let Some(v) = &self.webui_system_prompt {
            s.webui_system_prompt = v.clone();
        }
    }

    /// Field keys (DTO names) set via environment; the frontend makes them read-only.
    pub fn locked_keys(&self) -> Vec<String> {
        let mut k = Vec::new();
        let mut add = |cond: bool, key: &str| {
            if cond {
                k.push(key.to_string());
            }
        };
        add(self.org_name.is_some(), "orgName");
        add(self.email_enabled.is_some(), "emailEnabled");
        add(self.smtp_host.is_some(), "smtpHost");
        add(self.smtp_port.is_some(), "smtpPort");
        add(self.smtp_security.is_some(), "smtpSecurity");
        add(self.smtp_username.is_some(), "smtpUsername");
        add(self.smtp_password.is_some(), "smtpPassword");
        add(self.smtp_from.is_some(), "smtpFrom");
        add(self.oidc_issuer.is_some(), "oidcIssuer");
        add(self.oidc_client_id.is_some(), "oidcClientId");
        add(self.oidc_client_secret.is_some(), "oidcClientSecret");
        add(self.oidc_redirect_uri.is_some(), "oidcRedirectUri");
        add(self.oidc_post_login_url.is_some(), "oidcPostLoginUrl");
        add(self.mdm_webhook_token.is_some(), "mdmWebhookToken");
        add(self.mdm_basic_user.is_some(), "mdmBasicUser");
        add(self.mdm_basic_password.is_some(), "mdmBasicPassword");
        add(self.esb_base_url.is_some(), "esbBaseUrl");
        add(self.esb_username.is_some(), "esbUsername");
        add(self.esb_password.is_some(), "esbPassword");
        add(self.esb_source_system_name.is_some(), "esbSourceSystemName");
        add(self.webui_url.is_some(), "webuiUrl");
        add(self.webui_token.is_some(), "webuiToken");
        add(self.webui_model.is_some(), "webuiModel");
        add(self.webui_system_prompt.is_some(), "webuiSystemPrompt");
        k
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn email_exclusions_survive_settings_round_trip() {
        let s = Settings {
            notify_email_exclude: vec!["salekh".into(), "ivanov".into()],
            ..Default::default()
        };
        let m: HashMap<String, String> = s.to_pairs().into_iter().collect();
        assert_eq!(m["notify_email_exclude"], "salekh,ivanov");
        let back = Settings::from_map(&m);
        assert_eq!(back.notify_email_exclude, vec!["salekh", "ivanov"]);
        let mut m = m;
        m.insert("notify_email_exclude".into(), " a , ,b ".into());
        assert_eq!(Settings::from_map(&m).notify_email_exclude, vec!["a", "b"]);
    }
}
