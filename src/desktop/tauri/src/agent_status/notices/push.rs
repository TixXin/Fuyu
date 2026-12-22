use fuyu_base::log_redact::redact_sensitive;
use fuyu_kernel::agent_status::notices::{
    detect::AlertKind,
    push::{chat_body, chat_text, detail_of, takeover_commands, takeover_hint, ChatHeading, Push},
    toast::{heading, title_of},
};

use crate::{kernel::Locale, plugin_kernel::builtins};

use super::super::quota::{
    provider_label, send_bark, send_cc_connect, AgentPushChannel, AgentPushSettings, CC_CONNECT_PLUGIN,
};

async fn send_one(push: Push, settings: &AgentPushSettings, locale: Locale) -> Result<(), crate::user_error::UserError> {
    let host = push.session.remote_host.clone().unwrap_or_default();
    if push.kind == AlertKind::Started || settings.muted_hosts.contains(&host) {
        return Ok(());
    }
    let agent = provider_label(push.session.provider);
    let title = title_of(&push.session).unwrap_or_else(|| agent.to_owned());
    let what = heading(push.kind, agent, locale);
    if settings.channel == AgentPushChannel::Bark {
        return send_bark(settings, redact_sensitive(&title), what).await;
    }
    if !builtins::is_enabled(CC_CONNECT_PLUGIN) {
        eprintln!("an agent session was not pushed to the phone: the cc-connect plugin is off");
        return Ok(());
    }
    let session = push.session.clone();
    let detail = tauri::async_runtime::spawn_blocking(move || detail_of(&session)).await.unwrap_or_default();
    if detail.entrypoint.as_deref() == Some("sdk-cli") {
        return Ok(());
    }
    let body = chat_body(&push, &detail, settings.title_only);
    let route = settings.route(&host);
    let mut failed = None;
    for chat in route.chats {
        let commands = if route.takeover { takeover_commands(&push.session, chat.agent.as_deref()) } else { Vec::new() };
        let platform = chat.key.split(':').next().unwrap_or_default().to_owned();
        let heading = ChatHeading { title: &title, what: &what };
        let text = chat_text(&push, heading, &body, &commands, takeover_hint(locale), &platform);
        if let Err(error) = send_cc_connect(route.via.clone(), chat.project, chat.key, text).await {
            failed.get_or_insert(error);
        }
    }
    failed.map_or(Ok(()), Err)
}

pub(super) fn send(pushes: Vec<Push>, settings: AgentPushSettings, locale: Locale) {
    if pushes.is_empty() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        for push in pushes {
            if let Err(error) = send_one(push, &settings, locale).await {
                eprintln!("failed to push an agent session to the phone: {error}");
            }
        }
    });
}
