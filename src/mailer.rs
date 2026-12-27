//! Mail delivery port.
//!
//! The kernel defines WHAT a mail delivery channel can do, but not HOW it's implemented: SMTP via
//! lettre is just one implementation (the `email` plugin); another project might use a corporate
//! mail delivery service. The implementation used to live here, which forced the kernel to pull in
//! lettre and a TLS stack for every project, even one that doesn't send email.
use crate::domain::settings::Settings;

#[async_trait::async_trait]
pub trait Mailer: Send + Sync {
    fn configured(&self, settings: &Settings) -> bool {
        settings.email_configured()
    }

    /// Send a single email. Return errors to the caller (and log them here): a delivery failure
    /// must not undo an action that has already completed.
    async fn send(
        &self,
        settings: &Settings,
        to: &str,
        subject: &str,
        body: &str,
    ) -> anyhow::Result<()>;

    /// Send an email with an HTML version alongside the text version. By default, send only text,
    /// so adding this method does not break channels that do not support HTML.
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

/// Send an email through the application's channel. If no channel is configured, return a clear
/// error instead of silently reporting success.
pub async fn send(
    p: &crate::AppState,
    settings: &Settings,
    to: &str,
    subject: &str,
    body: &str,
) -> anyhow::Result<()> {
    match p.get::<dyn Mailer>() {
        Some(m) => m.send(settings, to, subject, body).await,
        None => anyhow::bail!("mail channel is not connected (email plugin is disabled)"),
    }
}

/// Send a card email with HTML and text versions of the same content. Use the card title as the
/// email subject.
pub async fn send_letter(
    p: &crate::AppState,
    settings: &Settings,
    to: &str,
    letter: &Letter,
) -> anyhow::Result<()> {
    send_letter_as(p, settings, to, &letter.title, letter).await
}

/// Same, but with a custom subject, for cases where the email list needs context that the card
/// already shows as a line above its title.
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
        None => anyhow::bail!("mail channel is not connected (email plugin is disabled)"),
    }
}

/// Email content. All emails have the same structure and differ only in text. Fields are plain
/// text: they are escaped when building HTML, so a user-provided card title cannot become markup.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Letter {
    /// Sender name: the installation name (the line above the title).
    pub product: String,
    /// Title, also used as the email subject.
    pub title: String,
    /// Description below the title; omitted when empty.
    pub lead: String,
    /// Button: (label, URL); omitted if no URL is provided.
    pub action: Option<(String, String)>,
    /// Small text at the bottom; omitted when empty.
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

    /// Table-based layout, inline styles, and `bgcolor` support email clients with limited CSS
    /// support. The email does not load images or fonts from the network.
    pub fn html(&self) -> String {
        const PAGE: &str = "#F4F7FC";
        const CARD: &str = "#FFFFFF";
        const BORDER: &str = "#DDE4F0";
        const BRAND: &str = "#0F2D69";
        const TEXT: &str = "#0E1A2F";
        const TEXT2: &str = "#4A5A75";
        const TEXT3: &str = "#62748F";
        const FONT: &str = "system-ui,-apple-system,'Segoe UI',Roboto,Helvetica,Arial,sans-serif";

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
            "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\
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
            // Preview text in the email list. Without it, the client uses the start of the card,
            // which is the same installation name in every email. A tail of invisible characters
            // prevents the card text from being pulled into the preview.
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
            product: "Catalog".into(),
            title: "“<b>X</b>” (SVC-1) published".into(),
            lead: String::new(),
            action: Some(("Open".into(), "https://r.example/objects/1?a=1&b=2".into())),
            footnote: "No reply needed.".into(),
        }
    }

    #[test]
    fn user_text_is_escaped_in_html() {
        let h = letter().html();
        assert!(h.contains("“&lt;b&gt;X&lt;/b&gt;” (SVC-1) published"));
        assert!(!h.contains("<b>X</b>"));
        assert!(h.contains("href=\"https://r.example/objects/1?a=1&amp;b=2\""));
    }

    #[test]
    fn empty_sections_are_omitted() {
        let mut l = letter();
        l.action = None;
        l.footnote.clear();
        let h = l.html();
        assert!(!h.contains("<a href"));
        assert!(!h.contains("border-top"));
        assert_eq!(l.text(), "“<b>X</b>” (SVC-1) published\n\nCatalog");
    }

    #[test]
    fn preview_shows_message_instead_of_instance_name() {
        let mut l = letter();
        l.lead = "Action performed by: <Ivanov>".into();
        let h = l.html();
        assert!(
            h.split_once("mso-hide:all").is_some_and(
                |(_, pre)| pre.contains("\">Action performed by: &lt;Ivanov&gt;&#847;")
            )
        );
        l.lead.clear();
        assert!(
            l.html()
                .contains("\">“&lt;b&gt;X&lt;/b&gt;” (SVC-1) published&#847;")
        );
    }

    #[test]
    fn plain_text_version_includes_link() {
        assert!(
            letter()
                .text()
                .contains("Open: https://r.example/objects/1?a=1&b=2")
        );
    }
}
