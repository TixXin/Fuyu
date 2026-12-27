use fuyu_contracts_agents::{
    Session,
    jump::{Goto, Landed, Reach, Terminals as _, TerminalsV1, Why},
};
use fuyu_plugin::{
    Cx, Env,
    api::{Caller, Point},
    view::{Banner, Level, Tone, icon},
};

use crate::{
    desk::{Act, Desk},
    harness::Harness,
};

pub(crate) const SAID_MS: u64 = 5_000;

#[derive(Debug, Clone)]
pub struct Said {
    pub number: u64,
    pub words: String,
    pub short: bool,
}

pub fn target(session: &Session) -> Goto {
    Goto::new()
        .with_agent(session.agent.clone())
        .with_session(session.id.clone())
        .with_folder(session.folder.clone())
        .with_title(session.title.clone())
        .with_host(session.host.clone())
        .with_remote(session.remote)
        .with_link(session.link.clone())
}

fn words(env: &Env, landed: &Landed) -> Option<String> {
    let mut parts = Vec::new();
    if landed.reach == Reach::Nowhere {
        let reason = landed.why.map(|why| match why {
            Why::Ended => "jump.ended",
            Why::NotRunning => "jump.notRunning",
            Why::Hidden => "jump.hidden",
            Why::Refused => "jump.refused",
            _ => "jump.refused",
        });
        parts.push(match reason {
            Some(key) => env.tf("jump.because", &[("why", &env.t(key))]),
            None => env.t("jump.nowhere").to_owned(),
        });
    } else if landed.why == Some(Why::Refused) {
        parts.push(env.t("jump.refused").to_owned());
    } else if landed.reach == Reach::Window {
        parts.push(env.t("jump.window").to_owned());
    }
    if !landed.extension.is_empty() {
        parts.push(env.tf("jump.extension", &[("editor", &landed.extension)]));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

impl<H: Harness> Desk<H> {
    pub(crate) fn goto(&self, id: &str) -> Option<Goto> {
        let session = self.sessions.iter().find(|one| one.id == id)?;
        Some(target(session).with_reply(self.replies.get(id).cloned().unwrap_or_default()))
    }

    pub(crate) fn jump(&mut self, id: &str, asked: bool, cx: &mut Cx<Act>) {
        let Some(goto) = self.goto(id) else { return };
        self.said = None;
        let banner = cx.surface().is_some_and(|surface| surface.point == Point::Banner);
        let (terminals, id) = (cx.client::<TerminalsV1>(), id.to_owned());
        cx.run(async move { terminals.jump(Caller::default(), goto).await }, move |done| Act::Jumped {
            id,
            banner,
            asked,
            landed: done.ok(),
        });
    }

    pub(crate) fn jumped(&mut self, id: &str, banner: bool, asked: bool, landed: Option<Landed>, cx: &mut Cx<Act>) {
        let (words, short) = match landed {
            None => (asked.then(|| cx.t("jump.missing").to_owned()), true),
            Some(landed) => {
                if landed.reach != Reach::Nowhere {
                    self.saw(id, cx);
                }
                (words(cx, &landed), landed.reach == Reach::Nowhere || landed.why.is_some())
            }
        };
        let Some(words) = words else { return };
        if banner {
            let said = Banner::new()
                .with_title(words)
                .with_icon(icon("terminal").source.into())
                .with_tone(if short { Tone::Warn } else { Tone::Accent })
                .with_level(Level::Active)
                .with_ttl_ms(SAID_MS);
            cx.banner("jump", &said);
        } else {
            self.said_count += 1;
            self.said = Some(Said { number: self.said_count, words, short });
        }
    }
}
