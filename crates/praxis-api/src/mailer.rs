//! Correo saliente. Solo se usa para invitaciones. Sin `RESEND_API_KEY` no se envía nada:
//! el enlace de la invitación se muestra en la interfaz y se puede compartir a mano.

use serde_json::json;

use crate::state::AppState;

pub fn send_invitation(
    state: &AppState,
    to: String,
    organization: String,
    project: Option<String>,
    inviter: String,
    link: String,
) {
    let Some(key) = state.config.resend_api_key.clone() else {
        tracing::info!("mailer disabled; invitation link for {to}: {link}");
        return;
    };
    let from = state.config.email_from.clone();
    let http = state.http.clone();
    tokio::spawn(async move {
        let target = match &project {
            Some(p) => format!("{p} ({organization})"),
            None => organization.clone(),
        };
        let subject = format!("{inviter} te invitó a {target} · invited you to {target}");
        let html = format!(
            "<p><b>{inviter}</b> te invitó a <b>{target}</b> en Praxis.</p>\
             <p><b>{inviter}</b> invited you to <b>{target}</b> on Praxis.</p>\
             <p><a href=\"{link}\">{link}</a></p>"
        );
        let res = http
            .post("https://api.resend.com/emails")
            .bearer_auth(key)
            .json(&json!({ "from": from, "to": [to], "subject": subject, "html": html }))
            .send()
            .await;
        match res {
            Ok(r) if r.status().is_success() => {}
            Ok(r) => tracing::warn!("resend returned {}", r.status()),
            Err(e) => tracing::warn!("resend failed: {e}"),
        }
    });
}
