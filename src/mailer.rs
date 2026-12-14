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

    /// Письмо с HTML-версией рядом с текстовой. По умолчанию уходит только
    /// текст: канал, который HTML не умеет, от появления метода не ломается.
    async fn send_html(
        &self,
        settings: &Settings,
        to: &str,
        subject: &str,
        text: &str,
        _html: &str,
    ) -> anyhow::Result<()> {
        self.send(settings, to, subject, text).await
    }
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

/// Отправить письмо-карточку: HTML и текстовая версия того же содержания.
/// Тема письма — заголовок карточки.
pub async fn send_letter(
    p: &crate::AppState,
    settings: &Settings,
    to: &str,
    letter: &Letter,
) -> anyhow::Result<()> {
    send_letter_as(p, settings, to, &letter.title, letter).await
}

/// То же, но со своей темой: когда в списке писем нужен контекст, который
/// в самой карточке уже стоит строкой над заголовком.
pub async fn send_letter_as(
    p: &crate::AppState,
    settings: &Settings,
    to: &str,
    subject: &str,
    letter: &Letter,
) -> anyhow::Result<()> {
    match p.get::<dyn Mailer>() {
        Some(m) => {
            m.send_html(settings, to, subject, &letter.text(), &letter.html())
                .await
        }
        None => anyhow::bail!("канал почты не подключён (плагин email выключен)"),
    }
}

/// Содержимое письма. Строение у всех писем одно, различаются они текстом.
/// Поля — обычный текст: в HTML они экранируются при сборке, поэтому название
/// карточки, введённое пользователем, разметкой не станет.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Letter {
    /// Чьё письмо — название установки (строка над заголовком).
    pub product: String,
    /// Заголовок, он же тема письма.
    pub title: String,
    /// Пояснение под заголовком; пустое не выводится.
    pub lead: String,
    /// Кнопка: (подпись, адрес); без адреса кнопки нет.
    pub action: Option<(String, String)>,
    /// Мелкий текст внизу; пустой не выводится.
    pub footnote: String,
}

impl Letter {
    pub fn text(&self) -> String {
        let mut out = vec![self.title.clone()];
        if !self.lead.is_empty() {
            out.push(self.lead.clone());
        }
        if let Some((label, url)) = &self.action {
            out.push(format!("{label}: {url}"));
        }
        if !self.footnote.is_empty() {
            out.push(format!("—\n{}", self.footnote));
        }
        if !self.product.is_empty() {
            out.push(self.product.clone());
        }
        out.join("\n\n")
    }

    /// Письмо — не веб-страница: раскладка таблицами (Outlook рисует движком
    /// Word и не знает flex), стили строчными атрибутами, фон продублирован
    /// `bgcolor`, ни внешних картинок, ни подгружаемых шрифтов. Цвета и
    /// скругления — светлой темы интерфейса (тема HSE оболочки).
    pub fn html(&self) -> String {
        const PAGE: &str = "#F4F7FC";
        const CARD: &str = "#FFFFFF";
        const BORDER: &str = "#DDE4F0";
        const BRAND: &str = "#0F2D69";
        const TEXT: &str = "#0E1A2F";
        const TEXT2: &str = "#4A5A75";
        const TEXT3: &str = "#62748F";
        const FONT: &str = "'HSE Sans',-apple-system,'Segoe UI',Roboto,Helvetica,Arial,sans-serif";

        let e = escape;
        let mut body = format!(
            "<div style=\"font-family:{FONT};font-size:14px;font-weight:700;color:{BRAND};\">{}</div>\
<div style=\"font-family:{FONT};font-size:22px;line-height:1.3;font-weight:700;color:{TEXT};padding-top:16px;\">{}</div>",
            e(&self.product),
            e(&self.title),
        );
        if !self.lead.is_empty() {
            body += &format!(
                "<div style=\"font-family:{FONT};font-size:15px;line-height:1.5;color:{TEXT2};padding-top:12px;\">{}</div>",
                e(&self.lead)
            );
        }
        if let Some((label, url)) = &self.action {
            body += &format!(
                "<table role=\"presentation\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" style=\"margin-top:24px;\"><tr>\
<td bgcolor=\"{BRAND}\" style=\"background-color:{BRAND};border-radius:11px;\">\
<a href=\"{}\" style=\"display:inline-block;padding:11px 20px;font-family:{FONT};font-size:15px;font-weight:700;color:#FFFFFF;text-decoration:none;border-radius:11px;\">{}</a>\
</td></tr></table>",
                e(url),
                e(label)
            );
        }
        if !self.footnote.is_empty() {
            body += &format!(
                "<table role=\"presentation\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" style=\"width:100%;margin-top:28px;\"><tr>\
<td style=\"border-top:1px solid {BORDER};padding-top:16px;font-family:{FONT};font-size:13px;line-height:1.5;color:{TEXT3};\">{}</td>\
</tr></table>",
                e(&self.footnote)
            );
        }
        format!(
            "<!doctype html>\n<html lang=\"ru\"><head><meta charset=\"utf-8\">\
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
<meta name=\"color-scheme\" content=\"light\"><meta name=\"supported-color-schemes\" content=\"light\">\
<title>{title}</title></head>\
<body style=\"margin:0;padding:0;background-color:{PAGE};\">\
<div style=\"display:none;font-size:1px;line-height:1px;max-height:0;max-width:0;opacity:0;overflow:hidden;mso-hide:all;\">{preview}{filler}</div>\
<table role=\"presentation\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" bgcolor=\"{PAGE}\" style=\"background-color:{PAGE};\"><tr>\
<td align=\"center\" style=\"padding:32px 12px;\">\
<!--[if mso]><table role=\"presentation\" width=\"560\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\"><tr><td><![endif]-->\
<table role=\"presentation\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" bgcolor=\"{CARD}\" style=\"width:100%;max-width:560px;background-color:{CARD};border:1px solid {BORDER};border-radius:16px;\"><tr>\
<td style=\"padding:28px 32px;\">{body}</td></tr></table>\
<!--[if mso]></td></tr></table><![endif]-->\
</td></tr></table></body></html>\n",
            title = e(&self.title),
            // Строка предпросмотра в списке писем. Без неё клиент берёт начало
            // карточки — название установки, одно и то же во всех письмах.
            // Хвост из невидимых символов не даёт дотянуть туда текст карточки.
            preview = e(if self.lead.is_empty() {
                &self.title
            } else {
                &self.lead
            }),
            filler = "&#847;&zwnj;&nbsp;".repeat(60),
        )
    }
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letter() -> Letter {
        Letter {
            product: "Реестр".into(),
            title: "«<b>X</b>» (SVC-1) опубликован".into(),
            lead: String::new(),
            action: Some((
                "Открыть".into(),
                "https://r.example/objects/1?a=1&b=2".into(),
            )),
            footnote: "Отвечать не нужно.".into(),
        }
    }

    #[test]
    fn пользовательский_текст_не_становится_разметкой() {
        let h = letter().html();
        assert!(h.contains("«&lt;b&gt;X&lt;/b&gt;» (SVC-1) опубликован"));
        assert!(!h.contains("<b>X</b>"));
        assert!(h.contains("href=\"https://r.example/objects/1?a=1&amp;b=2\""));
    }

    #[test]
    fn пустые_части_не_выводятся() {
        let mut l = letter();
        l.action = None;
        l.footnote.clear();
        let h = l.html();
        assert!(!h.contains("<a href"));
        assert!(!h.contains("border-top"));
        assert_eq!(l.text(), "«<b>X</b>» (SVC-1) опубликован\n\nРеестр");
    }

    #[test]
    fn предпросмотр_показывает_суть_а_не_название_установки() {
        let mut l = letter();
        l.lead = "Автор действия: <Иванов>".into();
        let h = l.html();
        assert!(
            h.split_once("mso-hide:all")
                .is_some_and(|(_, pre)| pre.contains("\">Автор действия: &lt;Иванов&gt;&#847;"))
        );
        l.lead.clear();
        assert!(
            l.html()
                .contains("\">«&lt;b&gt;X&lt;/b&gt;» (SVC-1) опубликован&#847;")
        );
    }

    #[test]
    fn текстовая_версия_несёт_ссылку() {
        assert!(
            letter()
                .text()
                .contains("Открыть: https://r.example/objects/1?a=1&b=2")
        );
    }
}
