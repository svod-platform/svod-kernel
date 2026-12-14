//! Системные настройки платформы (типизированный вид над key/value).
//! Хранятся как строки в `app_settings`; здесь — дефолты, парсинг и сериализация.
use std::collections::HashMap;

/// Режим шифрования SMTP-соединения.
/// - `None` — без шифрования (порт 25, локальные sink'и 1025/2525);
/// - `StartTls` — апгрейд до TLS командой STARTTLS (submission, обычно 587);
/// - `Tls` — implicit TLS / SMTPS с начала соединения (обычно 465).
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

/// Текущие настройки. Секреты (пароли/токены) хранятся здесь, но наружу (в API)
/// не отдаются — только признак «задано».
#[derive(Debug, Clone)]
pub struct Settings {
    pub org_name: String,
    pub email_enabled: bool,
    pub smtp_host: String,
    pub smtp_port: u16,
    pub smtp_security: SmtpSecurity,
    pub smtp_username: String,
    pub smtp_password: String,
    /// Адрес отправителя (From).
    pub smtp_from: String,

    // ── ЕЛК (OIDC) ──────────────────────────────────────────────
    /// URL realm-а Keycloak; пусто — вход через ЕЛК выключен.
    pub oidc_issuer: String,
    pub oidc_client_id: String,
    pub oidc_client_secret: String,
    /// Куда Keycloak вернёт код (.../api/v1/auth/oidc/callback).
    pub oidc_redirect_uri: String,
    /// Куда увести браузер после успешного входа (SPA).
    pub oidc_post_login_url: String,

    // ── Приёмник MDM (входящий webhook) ─────────────────────────
    /// Токен в заголовке `X-MDM-Token`.
    pub mdm_webhook_token: String,
    /// Basic Auth для входящего webhook'а (логин/пароль).
    pub mdm_basic_user: String,
    pub mdm_basic_password: String,

    // ── Исходящие вызовы в ESB ──────────────────────────────────
    /// База ESB; пусто — исходящие выключены.
    pub esb_base_url: String,
    pub esb_username: String,
    pub esb_password: String,
    /// Наше имя системы-подписчика в MDM (`source_system_name`).
    pub esb_source_system_name: String,
    // Публичные настройки отображения (footer/страница помощи), редактируются в админке.
    /// Ссылка на инструкции (footer + страница помощи). Пусто → дефолт на фронте/в config.
    pub instructions_url: String,
    /// Почта поддержки (страница помощи).
    pub support_email: String,
    /// Телефон поддержки (пусто → не показывать).
    pub support_phone: String,
    /// Внутренний телефон поддержки (пусто → не показывать).
    pub support_ext: String,

    // ── LLM-микросервис (расширение терсовых отчётов) ───────────
    /// Полный URL completions-эндпоинта (Open WebUI/Ollama-совместимый).
    pub webui_url: String,
    /// Bearer-токен LLM-шлюза (наружу не отдаётся, только признак «задан»).
    pub webui_token: String,
    /// Имя модели (напр. `gemma3:12b`).
    pub webui_model: String,
    /// Системный промпт (опционально).
    pub webui_system_prompt: String,
    /// Логины, которым НЕ слать письма, адресованные роли целиком (всем
    /// модераторам/администраторам: «новая версия на проверку» и подобное).
    /// Письма, адресованные человеку лично (он автор), уходят как обычно.
    pub notify_email_exclude: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            org_name: "Реестр ИИ-сервисов и моделей НИУ ВШЭ".into(),
            email_enabled: false,
            smtp_host: String::new(),
            smtp_port: 1025, // дефолт локального sink (MailHog/maildev)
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
    /// Сборка из key/value с применением дефолтов для отсутствующих ключей.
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

    /// Плоский набор key/value для записи.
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

    /// Email-канал считается настроенным (можно отправлять), если он включён
    /// и заданы хост и адрес отправителя.
    pub fn email_configured(&self) -> bool {
        self.email_enabled && !self.smtp_host.trim().is_empty() && !self.smtp_from.trim().is_empty()
    }

    /// Вход через ЕЛК настроен, если задан issuer.
    pub fn oidc_configured(&self) -> bool {
        !self.oidc_issuer.trim().is_empty()
    }

    /// Приёмник MDM включён, если задан токен ИЛИ пара Basic (логин+пароль).
    pub fn mdm_configured(&self) -> bool {
        !self.mdm_webhook_token.trim().is_empty()
            || (!self.mdm_basic_user.trim().is_empty() && !self.mdm_basic_password.is_empty())
    }

    /// Исходящие вызовы в ESB настроены, если задана база.
    pub fn esb_configured(&self) -> bool {
        !self.esb_base_url.trim().is_empty()
    }

    /// LLM-микросервис настроен, если задан URL completions-эндпоинта.
    pub fn llm_configured(&self) -> bool {
        !self.webui_url.trim().is_empty()
    }
}

/// Переопределения настроек из окружения. Заданные (`Some`) поля перекрывают БД
/// и показываются в админке read-only («задано через окружение»).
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
    /// Применить env-переопределения поверх настроек (env побеждает БД).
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

    /// Ключи полей (имена в DTO), заданных через env — фронт делает их read-only.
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
