//! Email-канал уведомлений (SMTP). Включается настройками (`Settings`).
//! Транспорт без нативного TLS — для локального sink (MailHog/maildev) и
//! внутренних релеев. Отправка асинхронная, вызывается из фоновой задачи.
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};

use crate::domain::settings::{Settings, SmtpSecurity};

/// Отправить одно письмо по текущим настройкам. Ошибки возвращаются вызывающему
/// (логируются на месте). Предполагается, что `settings.email_configured()` true.
pub async fn send(settings: &Settings, to: &str, subject: &str, body: &str) -> anyhow::Result<()> {
    // Транспорт по выбранному режиму шифрования:
    //   None     — открытое соединение (порт 25 / локальный sink);
    //   StartTls — апгрейд по STARTTLS (submission 587);
    //   Tls      — implicit TLS / SMTPS (465).
    let host = settings.smtp_host.as_str();
    let mut builder = match settings.smtp_security {
        SmtpSecurity::None => AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(host),
        SmtpSecurity::StartTls => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(host)?,
        SmtpSecurity::Tls => AsyncSmtpTransport::<Tokio1Executor>::relay(host)?,
    }
    .port(settings.smtp_port);
    if !settings.smtp_username.is_empty() {
        builder = builder.credentials(Credentials::new(
            settings.smtp_username.clone(),
            settings.smtp_password.clone(),
        ));
    }
    let mailer = builder.build();

    let email = Message::builder()
        .from(settings.smtp_from.parse()?)
        .to(to.parse()?)
        .subject(subject)
        .body(body.to_string())?;

    mailer.send(email).await?;
    Ok(())
}
