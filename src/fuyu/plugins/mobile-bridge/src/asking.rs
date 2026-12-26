use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{Banner, Button, IconSource, Level, Tone};
use fuyu_plugin::{Closed, Cx, Env};
use fuyu_system_base::timer::Wait;
use serde_json::json;

use crate::gate::Answer;
use crate::hello::{Asks, Hello};
use crate::pairing::{ANSWER_MS, REVEAL_MS, WINDOW_MS, check_code, commit, commit_holds, is_commit, pair_nonce};
use crate::rpc::{Refused, Request, answer, event};
use crate::services::TimerV1;
use crate::state::{Asking, Out};
use crate::wire::read_json;
use crate::{Act, MobileBridge};

pub const PAIR_BANNER: &str = "pair";
pub const OUTDATED_BANNER: &str = "outdated";
pub const OTHER_KEY_BANNER: &str = "otherKey";

const READ_FIRST_MS: u32 = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Reveal,
    Prompt,
    Window,
}

impl MobileBridge {
    fn may_ask(&self) -> bool {
        self.config.lan && self.config.discoverable
    }

    pub fn ask(&mut self, hello: &Hello, link: u64, cx: &mut Cx<Act>) -> Answer {
        let shared = self.live.links.get(&link).is_none_or(|link| link.kind.is_shared());
        if !self.may_ask() || shared {
            return Answer::No("pair-closed");
        }
        let now = cx.now_ms();
        let sources = self.sources(link, &hello.device);
        if hello.asks != Asks::Pairing {
            if self.live.limits.cooling(&sources, now) {
                return Answer::No("rate-limited");
            }
            self.live.limits.deny(&sources, now);
            let title = cx.tf("pair.outdatedTitle", &[("name", &hello.label())]);
            let body = cx.t("pair.outdatedBody").to_owned();
            cx.banner(OUTDATED_BANNER, &Banner::new().with_title(title).with_body(body).with_icon(icon()).with_tone(Tone::Warn).with_ttl_ms(ANSWER_MS));
            return Answer::No("upgrade-required");
        }
        if !hello.commit.as_deref().is_some_and(is_commit) {
            return Answer::No("rejected");
        }
        if self.live.limits.cooling(&sources, now) || self.live.limits.drawn_out(now) {
            return Answer::No("rate-limited");
        }
        if self.run.asking.is_some() {
            return Answer::No("busy");
        }
        if self.book.is_full() {
            return Answer::No("too-many-devices");
        }
        let Some(nonce) = pair_nonce() else { return Answer::No("rejected") };
        self.run.last_asking += 1;
        let no = self.run.last_asking;
        self.run.asking =
            Some(Asking { no, link, hello: hello.clone(), sources, nonce, code: None, approved: false, confirm: None, talk: None });
        wait(no, Stage::Reveal, REVEAL_MS, cx);
        Answer::Ask(no)
    }

    pub fn promise(&self) -> Option<String> {
        let identity = self.live.identity.as_ref()?;
        Some(commit("desktop", &identity.public, &self.run.asking.as_ref()?.nonce))
    }

    pub fn asked(&mut self, talk: u64, request: Request, cx: &mut Cx<Act>) {
        let Some(asking) = self.run.asking.as_mut().filter(|asking| asking.talk == Some(talk)) else {
            self.refuse(talk, request.id, not_paired(), cx);
            return;
        };
        match request.m.as_str() {
            "pair.reveal" if asking.code.is_none() => {
                let nonce = request.p.get("n").and_then(|nonce| nonce.as_str()).unwrap_or_default().to_owned();
                self.reveal(talk, request.id, &nonce, cx);
            }
            "pair.reveal" => self.refuse(talk, request.id, Refused::new("BAD_STATE", "the nonce was already revealed"), cx),
            "pair.confirm" if asking.code.is_some() && asking.confirm.is_none() => {
                asking.confirm = Some(request.id);
                self.settle(cx);
            }
            "pair.confirm" => self.refuse(talk, request.id, Refused::new("BAD_STATE", "reveal the nonce first"), cx),
            "pair.cancel" => {
                self.reply(talk, request.id, Ok(json!({})), cx);
                self.end_asking(false, cx);
                self.leave(talk, "cancelled", cx);
            }
            _ => self.refuse(talk, request.id, not_paired(), cx),
        }
    }

    fn reveal(&mut self, talk: u64, id: i64, nonce: &str, cx: &mut Cx<Act>) {
        let Some((asking, identity)) = self.run.asking.as_mut().zip(self.live.identity.as_ref()) else { return };
        let now = cx.now_ms();
        if !commit_holds(&asking.hello.public, nonce, asking.hello.commit.as_deref().unwrap_or_default()) {
            let sources = asking.sources.clone();
            self.live.limits.deny(&sources, now);
            self.refuse(talk, id, Refused::new("PAIR_COMMIT", "the revealed nonce does not match the commitment"), cx);
            self.end_asking(false, cx);
            self.leave(talk, "commit", cx);
            return;
        }
        let code = check_code(&identity.public, &asking.hello.public, nonce, &asking.nonce);
        asking.code = Some(code.clone());
        let (no, own, name) = (asking.no, asking.nonce.clone(), asking.hello.label());
        self.live.limits.draw(now);
        wait(no, Stage::Window, WINDOW_MS, cx);
        wait(no, Stage::Prompt, ANSWER_MS, cx);
        self.reply(talk, id, Ok(json!({ "n": own })), cx);
        let banner = prompt(no, &name, &code, cx);
        cx.banner(PAIR_BANNER, &banner);
    }

    pub fn answer_pair(&mut self, no: u64, allow: bool, cx: &mut Cx<Act>) {
        let Some(asking) = self.run.asking.as_mut().filter(|asking| asking.no == no && asking.code.is_some() && !asking.approved) else {
            return;
        };
        if !allow {
            self.turn_away("rejected", true, cx);
            return;
        }
        asking.approved = true;
        cx.hide_banner(PAIR_BANNER);
        self.settle(cx);
    }

    pub fn pair_banner_closed(&mut self, why: Closed, cx: &mut Cx<Act>) {
        let waiting = self.run.asking.as_ref().is_some_and(|asking| asking.code.is_some() && !asking.approved);
        if waiting && why == Closed::Dismissed {
            self.turn_away("rejected", true, cx);
        }
    }

    pub fn asking_due(&mut self, no: u64, stage: Stage, cx: &mut Cx<Act>) {
        let Some(asking) = self.run.asking.as_ref().filter(|asking| asking.no == no) else { return };
        match stage {
            Stage::Reveal if asking.code.is_none() => self.turn_away("timeout", true, cx),
            Stage::Prompt if !asking.approved => self.turn_away("rejected", true, cx),
            Stage::Window => self.turn_away("timeout", true, cx),
            _ => {}
        }
    }

    pub fn stop_asking(&mut self, cx: &mut Cx<Act>) {
        self.turn_away("rejected", false, cx);
    }

    fn turn_away(&mut self, reason: &'static str, penalize: bool, cx: &mut Cx<Act>) {
        let Some(asking) = &self.run.asking else { return };
        let (talk, link, sources) = (asking.talk, asking.link, asking.sources.clone());
        if penalize {
            self.live.limits.deny(&sources, cx.now_ms());
        }
        self.end_asking(false, cx);
        match talk {
            Some(talk) => {
                self.say(talk, Out::Say(event("pair.result", &json!({ "ok": false, "reason": reason }))), cx);
                self.leave(talk, reason, cx);
            }
            None => self.close_direct(link, 4403, reason, cx),
        }
    }

    fn leave(&mut self, talk: u64, reason: &'static str, cx: &mut Cx<Act>) {
        self.say(talk, Out::Close(4403, reason), cx);
        if let Some(talk) = self.talk_mut(talk) {
            talk.closing = true;
        }
    }

    pub fn end_asking(&mut self, left: bool, cx: &mut Cx<Act>) {
        let Some(asking) = self.run.asking.take() else { return };
        if left && asking.code.is_some() {
            self.live.limits.deny(&asking.sources, cx.now_ms());
        }
        cx.hide_banner(PAIR_BANNER);
    }

    fn settle(&mut self, cx: &mut Cx<Act>) {
        let Some(asking) = self.run.asking.as_ref().filter(|asking| asking.approved) else { return };
        let Some((talk, id)) = asking.talk.zip(asking.confirm) else { return };
        let (hello, sources) = (asking.hello.clone(), asking.sources.clone());
        if self.has_seen(&hello.nonce) {
            self.turn_away("replayed", true, cx);
            return;
        }
        if self.book.find(&hello.device).is_some() || self.book.is_full() {
            self.turn_away("too-many-devices", true, cx);
            return;
        }
        self.end_asking(false, cx);
        self.remember_nonce(&hello.nonce, cx.now_ms());
        self.live.limits.forgive(&sources);
        if let Some(talk) = self.talk_mut(talk) {
            talk.pairing = false;
        }
        self.add_device(&hello, cx);
        self.verify(talk, cx);
        let welcome = read_json(&self.welcome(None, false)).unwrap_or_default();
        self.reply(talk, id, Ok(Reply { welcome }), cx);
    }

    pub fn refuse(&mut self, talk: u64, id: i64, refused: Refused, cx: &mut Cx<Act>) {
        self.reply(talk, id, Err::<(), _>(refused), cx);
    }

    pub fn reply<T: serde::Serialize>(&mut self, talk: u64, id: i64, reply: Result<T, Refused>, cx: &mut Cx<Act>) {
        self.say(talk, Out::Say(answer(id, &reply)), cx);
    }
}

#[derive(serde::Serialize)]
struct Reply {
    welcome: Box<serde_json::value::RawValue>,
}

fn not_paired() -> Refused {
    Refused::new("NOT_PAIRED", "this phone is not paired")
}

fn wait(no: u64, stage: Stage, millis: u64, cx: &mut Cx<Act>) {
    let timer = cx.service::<TimerV1>();
    cx.run(async move { timer.wait(Caller::default(), Wait::new(millis)).await }, move |_| Act::AskingDue { no, stage });
}

pub fn icon() -> Option<IconSource> {
    Some(IconSource::Name("smartphone".to_owned()))
}

pub fn prompt(no: u64, name: &str, code: &str, env: &Env) -> Banner {
    Banner::new()
        .with_title(env.tf("pair.askTitle", &[("name", &name)]))
        .with_body(env.tf("pair.askBody", &[("code", &code)]))
        .with_icon(icon())
        .with_level(Level::Urgent)
        .with_buttons(buttons(no, env).into())
        .with_ttl_ms(ANSWER_MS)
}

pub fn buttons(no: u64, env: &Env) -> [Button; 2] {
    let allow = fuyu_plugin::view::button(env.t("pair.allow")).primary().on(Act::AnswerPair { no, allow: true });
    let deny = fuyu_plugin::view::button(env.t("pair.deny")).on(Act::AnswerPair { no, allow: false });
    [allow.with_delay_ms(READ_FIRST_MS), deny]
}
