//! Порт отправки почты.
//!
//! Ядро описывает ЧТО умеет канал рассылки, но не КАК он устроен: SMTP через
//! lettre — лишь одна реализация (плагин `email`), у другого проекта это может
//! быть корпоративный сервис рассылок. Раньше реализация лежала прямо здесь, и
//! ядро тащило lettre со стеком TLS в любой проект, даже в тот, где почты нет.
use crate::domain::settings::Settings;

#[async_trait::async_trait]
pub trait Mailer: Send + Sync {
    /// Отправить одно письмо. Ошибка возвращается вызывающему (логируется на
    /// месте): недоставленное письмо не должно валить уже выполненное действие.
    async fn send(
        &self,
        settings: &Settings,
        to: &str,
        subject: &str,
        body: &str,
    ) -> anyhow::Result<()>;
}

crate::port!(dyn Mailer, "Mailer");

/// Отправить письмо каналом приложения. Без канала — внятная ошибка, а не
/// молчаливое «отправлено».
pub async fn send(
    p: &crate::AppState,
    settings: &Settings,
    to: &str,
    subject: &str,
    body: &str,
) -> anyhow::Result<()> {
    match p.get::<dyn Mailer>() {
        Some(m) => m.send(settings, to, subject, body).await,
        None => anyhow::bail!("канал почты не подключён (плагин email выключен)"),
    }
}
