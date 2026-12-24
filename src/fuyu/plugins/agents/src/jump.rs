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

pub fn goto(session: &Session) -> Goto {
    Goto {
        agent: session.agent.clone(),
        session: session.id.clone(),
        folder: session.folder.clone(),
        title: shown_title(session).to_owned(),
        reply: String::new(),
        host: if session.remote {
            Host::default()
        } else {
            session.host.clone()
        },
        remote: session.remote,
        link: session.link.clone(),
        apps: Vec::new(),
    }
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
        };
        env.t(key).to_owned()
    };
    match landed.reach {
        Reach::Nowhere => Said::Problem(why("jump.nowhere")),
        _ if landed.why == Some(Why::Refused) => Said::Message(env.t("jump.behind").to_owned()),
        Reach::Window => Said::Message(env.t("jump.window").to_owned()),
        Reach::Session => Said::Nothing,
    }
}
