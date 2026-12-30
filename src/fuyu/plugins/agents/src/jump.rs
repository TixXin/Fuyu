use fuyu_contracts_agents::{
    Session,
    jump::{Goto, Host, Landed, Reach, Why},
};
use fuyu_plugin::Env;

use crate::rules::folder_name;

pub fn shown_title(session: &Session) -> &str {
    if session.title.trim().is_empty() {
        folder_name(&session.folder)
    } else {
        &session.title
    }
}

pub fn agent_name(session: &Session) -> &str {
    if session.agent_name.is_empty() { crate::label(&session.agent) } else { &session.agent_name }
}

pub fn goto(session: &Session) -> Goto {
    Goto::new()
        .with_agent(session.agent.clone())
        .with_session(session.id.clone())
        .with_folder(session.folder.clone())
        .with_title(shown_title(session).to_owned())
        .with_reply(session.reply_end.clone())
        .with_host(if session.remote {
            Host::default()
        } else {
            session.host.clone()
        })
        .with_remote(session.remote)
        .with_link(session.link.clone())
        .with_apps(session.apps.clone())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    Nothing,
    Message(String),
    Problem(String),
}

pub fn said(landed: &Landed, env: &Env) -> Said {
    if !landed.extension.is_empty() {
        return Said::Message(env.tf("jump.extension", &[("app", &landed.extension)]));
    }
    let why = |fallback: &str| {
        let key = match landed.why {
            Some(Why::Ended) => "jump.ended",
            Some(Why::NotRunning) => "jump.notRunning",
            Some(Why::Hidden) => "jump.hidden",
            Some(Why::Refused) => "jump.refused",
            None => fallback,
            Some(_) => fallback,
        };
        env.t(key).to_owned()
    };
    match landed.reach {
        Reach::Nowhere => Said::Problem(why("jump.nowhere")),
        _ if landed.why == Some(Why::Refused) => Said::Message(env.t("jump.behind").to_owned()),
        Reach::Window => Said::Message(env.t("jump.window").to_owned()),
        Reach::Session => Said::Nothing,
        _ => Said::Problem(why("jump.nowhere")),
    }
}
