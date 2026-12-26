use std::sync::Arc;

use fuyu_contracts_agents::{
    Session, Status,
    agents::Key,
    control::{Can, No, Outcome, Say},
    jump::{Landed, TerminalsV1},
    transcript::{Ask, Entry, Missing, Page, Who},
};
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{
    Button, List, Node, Row, SendWhen, Tone, badge, button, column, empty, markdown, row, row_item, text,
    textarea,
};
use fuyu_plugin::{Cx, Env, Failure, sort_few};

use crate::jump::Said;
use crate::rules::folder_name;
use crate::serve::Server;
use crate::{Act, Agents, jump, label};

pub const LIST: &str = "sessions";

const MOST_ROWS: usize = 60;
const MOST_BYTES: usize = 120 * 1024;

#[derive(Default)]
pub struct Screen {
    pub server: Option<Arc<Server>>,
    open: Option<Open>,
    archived: bool,
    visible: bool,
    boxes: u64,
}

#[derive(Default)]
struct Open {
    key: Key,
    before: u64,
    page: Option<Page>,
    can: Option<Can>,
    draft: String,
    mark: (u64, Option<Status>, bool),
    reading: bool,
    sending: bool,
    stopping: bool,
    note: Option<String>,
}

fn mark_of(session: &Session) -> (u64, Option<Status>, bool) {
    (session.updated_ms, Some(session.status), session.ended)
}

fn refusal(no: No) -> &'static str {
    match no {
        No::Unknown => "no.unknown",
        No::Remote => "no.remote",
        No::Busy => "no.busy",
        No::Working => "no.working",
        No::Idle => "no.idle",
        No::NoChannel => "no.channel",
        No::NoExtension => "no.extension",
        No::BadText => "no.badText",
        No::TooLong => "no.tooLong",
        No::Failed => "no.failed",
    }
}

fn status(session: &Session) -> &'static str {
    match session.status {
        _ if session.ended => "status.ended",
        Status::Idle => "status.idle",
        Status::Working => "status.working",
        Status::Waiting => "status.waiting",
        Status::Done => "status.done",
        Status::Failed => "status.failed",
    }
}

fn title(session: &Session) -> &str {
    let shown = jump::shown_title(session);
    if shown.is_empty() { label(&session.agent) } else { shown }
}

fn key(session: &Session) -> Key {
    Key { agent: session.agent.clone(), id: session.id.clone() }
}

fn pin_button(env: &Env, session: &Session) -> Button {
    let (icon, name) = if session.pinned { ("pin-off", "page.unpin") } else { ("pin", "page.pin") };
    Button::icon_only(icon, env.t(name)).on(Act::Pin(key(session), !session.pinned))
}

fn archive_button(env: &Env, session: &Session) -> Button {
    if session.archived {
        Button::icon_only("archive-restore", env.t("page.restore")).on(Act::Restore(key(session)))
    } else {
        Button::icon_only("archive", env.t("page.archive")).on(Act::Archive(key(session)))
    }
}

fn line(env: &Env, session: &Session) -> String {
    let parts = [label(&session.agent), folder_name(&session.folder), env.t(status(session))];
    parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ")
}

fn item(env: &Env, session: &Session) -> Row {
    let mut item = row_item(crate::book::name(session), title(session))
        .meta(text(line(env, session)).dim())
        .on(Act::Open(key(session)));
    if session.status == Status::Waiting && !session.ended {
        item = item.trail(badge(env.t("status.waiting")).tone(Tone::Warn));
    } else if session.unseen {
        item = item.trail(badge(env.t("page.unseen")));
    }
    item.button(pin_button(env, session)).button(archive_button(env, session))
}

fn sessions(env: &Env, known: &[Session], archived: bool) -> Node {
    let mut shown: Vec<&Session> = known
        .iter()
        .filter(|session| if archived { session.archived } else { session.listed })
        .collect();
    sort_few(&mut shown, |a, b| b.pinned.cmp(&a.pinned));
    shown.truncate(MOST_ROWS);
    let pinned = shown.iter().filter(|session| session.pinned && !session.archived).count();
    let hidden = known.iter().filter(|session| session.archived).count();
    let mut table = List::of(LIST, shown.iter().map(|session| item(env, session))).name(env.t("page.list"));
    if !archived && pinned > 0 && pinned < shown.len() {
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        table = table.group("pinned", env.t("page.pinned"), count(pinned)).group(
            "others",
            env.t("page.others"),
            count(shown.len() - pinned),
        );
    }
    let nothing = if archived {
        empty(env.t("page.noArchived"))
    } else {
        empty(env.t("page.emptyTitle")).hint(env.t("page.emptyHint"))
    };
    let mut page: Vec<Node> = Vec::new();
    if archived {
        page.push(button(env.t("page.back")).icon("arrow-left").ghost().on(Act::Archived(false)).into());
    }
    page.push(table.empty(nothing).into());
    if !archived && hidden > 0 {
        let count = env.tf("page.archivedCount", &[("n", &hidden)]);
        page.push(button(count).icon("archive").ghost().on(Act::Archived(true)).into());
    }
    column(page).into()
}

fn newest_that_fit(entries: &[Entry]) -> &[Entry] {
    let mut bytes = 0;
    let fit = entries.iter().rev().take_while(|entry| {
        bytes += entry.text.len();
        bytes <= MOST_BYTES
    });
    &entries[entries.len() - fit.count()..]
}

fn said(env: &Env, agent: &str, entry: &Entry) -> Node {
    let who = match entry.who {
        Who::User => env.t("page.you"),
        Who::Agent => label(agent),
    };
    let mut block: Vec<Node> = vec![text(who).dim().into(), markdown(entry.text.clone()).into()];
    if entry.cut {
        block.push(text(env.t("page.cut")).dim().into());
    }
    let block = column(block);
    if entry.who == Who::User { block.card().into() } else { block.into() }
}

fn transcript(env: &Env, open: &Open) -> Vec<Node> {
    let Some(found) = &open.page else {
        return vec![text(env.t("page.reading")).dim().into()];
    };
    if let Some(missing) = found.missing {
        let why = match missing {
            Missing::Unknown => "no.unknown",
            Missing::Unreadable => "page.unreadable",
            Missing::Gone => "page.gone",
        };
        return vec![empty(env.t(why)).into()];
    }
    let shown = newest_that_fit(&found.entries);
    let older = match shown.first() {
        Some(first) if shown.len() < found.entries.len() => first.pos,
        _ => found.before,
    };
    let mut body: Vec<Node> = Vec::new();
    if older > 0 {
        body.push(button(env.t("page.older")).ghost().busy(open.reading).on(Act::Older(older)).into());
    }
    if shown.is_empty() {
        body.push(empty(env.t("page.nothingSaid")).into());
    }
    body.extend(shown.iter().map(|entry| said(env, &open.key.agent, entry)));
    if open.before > 0 {
        body.push(button(env.t("page.newest")).ghost().on(Act::Older(0)).into());
    }
    body
}

fn controls(env: &Env, open: &Open, boxes: u64) -> Vec<Node> {
    let mut body: Vec<Node> = Vec::new();
    let Some(can) = &open.can else { return body };
    if can.no_interrupt.is_none() {
        let stop = button(env.t("page.stop")).icon("square").danger().busy(open.stopping).on(Act::Stop);
        body.push(row([stop]).into());
    } else if let Some(no) = can.no_interrupt.filter(|no| *no != No::Idle && can.no_send != Some(*no)) {
        body.push(text(env.tf("page.noStop", &[("why", &env.t(refusal(no)))])).dim().into());
    }
    match can.no_send {
        None => {
            let field = textarea(format!("say-{}-{boxes}", open.key.id), env.t("page.say"))
                .placeholder(env.t("page.say"))
                .send(SendWhen::Pause)
                .lines(1, 6)
                .enter_submits()
                .on(Act::Draft)
                .submit(Act::Send);
            let send = button(env.t("page.send")).icon("send").primary().busy(open.sending).on(Act::Send);
            body.push(field.into());
            body.push(row([send]).into());
        }
        Some(no) => body.push(text(env.t(refusal(no))).dim().into()),
    }
    if let Some(note) = &open.note {
        body.push(text(note.clone()).dim().into());
    }
    body
}

fn session_page(env: &Env, screen: &Screen, open: &Open, session: Option<&Session>) -> Node {
    let back = Button::icon_only("arrow-left", env.t("page.back")).on(Act::Close);
    let mut head: Vec<Node> = vec![back.into()];
    if let Some(session) = session {
        head.push(text(title(session)).grow().into());
        head.push(Button::icon_only("external-link", env.t("page.jump")).on(Act::Jump(key(session))).into());
        head.push(pin_button(env, session).into());
        head.push(archive_button(env, session).into());
    }
    let mut page: Vec<Node> = vec![row(head).into()];
    if let Some(session) = session {
        page.push(text(line(env, session)).dim().into());
    }
    page.extend(transcript(env, open));
    page.extend(controls(env, open, screen.boxes));
    column(page).on_escape(Act::Close).into()
}

impl Agents {
    pub(crate) fn page(&self, env: &Env) -> Node {
        let known = self.sent.as_deref().unwrap_or_default();
        match &self.screen.open {
            Some(open) => {
                let session = known.iter().find(|one| one.agent == open.key.agent && one.id == open.key.id);
                session_page(env, &self.screen, open, session)
            }
            None => sessions(env, known, self.screen.archived),
        }
    }

    fn session_of(&self, key: &Key) -> Option<&Session> {
        self.sent.as_deref()?.iter().find(|one| one.agent == key.agent && one.id == key.id)
    }

    fn read(&mut self, before: u64, cx: &mut Cx<Act>) {
        let (Some(server), Some(open)) = (self.screen.server.clone(), self.screen.open.as_mut()) else { return };
        open.reading = true;
        open.before = before;
        let ask = Ask { agent: open.key.agent.clone(), id: open.key.id.clone(), before };
        let key = open.key.clone();
        cx.run(async move { server.read(ask).await }, move |page| Act::Read(key, before, page));
    }

    fn ask_can(&mut self, cx: &mut Cx<Act>) {
        let (Some(server), Some(open)) = (self.screen.server.clone(), self.screen.open.as_ref()) else { return };
        let key = open.key.clone();
        let asked = key.clone();
        cx.run(async move { server.what_can(&asked).await }, move |can| Act::Could(key, can));
    }

    pub(crate) fn follow(&mut self, cx: &mut Cx<Act>) {
        let Some(open) = &self.screen.open else { return };
        let Some(session) = self.session_of(&open.key) else { return };
        let (mark, before) = (mark_of(session), open.before);
        if !self.screen.visible || open.mark == mark {
            return;
        }
        if let Some(open) = self.screen.open.as_mut() {
            open.mark = mark;
        }
        if before == 0 {
            self.read(0, cx);
        }
        self.ask_can(cx);
    }

    pub(crate) fn shown(&mut self, visible: bool, cx: &mut Cx<Act>) {
        self.screen.visible = visible;
        if visible {
            self.follow(cx);
        }
    }

    pub(crate) fn show(&mut self, key: Key, cx: &mut Cx<Act>) {
        self.book.see(&key);
        let mark = self.session_of(&key).map(mark_of).unwrap_or_default();
        self.screen.open = Some(Open { key, mark, ..Open::default() });
        self.screen.visible = true;
        self.read(0, cx);
        self.ask_can(cx);
        self.refresh(cx);
    }

    pub(crate) fn close(&mut self) {
        self.screen.open = None;
    }

    pub(crate) fn show_archived(&mut self, archived: bool) {
        self.screen.archived = archived;
    }

    pub(crate) fn got_page(&mut self, key: &Key, before: u64, page: Page) {
        let Some(open) = self.screen.open.as_mut().filter(|open| open.key == *key && open.before == before) else {
            return;
        };
        open.reading = false;
        open.page = Some(page);
    }

    pub(crate) fn could(&mut self, key: &Key, can: Can) {
        if let Some(open) = self.screen.open.as_mut().filter(|open| open.key == *key) {
            open.can = Some(can);
        }
    }

    pub(crate) fn older(&mut self, before: u64, cx: &mut Cx<Act>) {
        self.read(before, cx);
    }

    pub(crate) fn draft(&mut self, cx: &mut Cx<Act>) {
        if let (Some(open), Some(text)) = (self.screen.open.as_mut(), cx.value::<String>()) {
            open.draft = text;
        }
    }

    pub(crate) fn send(&mut self, cx: &mut Cx<Act>) {
        let typed = cx.value::<String>();
        let (Some(server), Some(open)) = (self.screen.server.clone(), self.screen.open.as_mut()) else { return };
        if let Some(text) = typed {
            open.draft = text;
        }
        if open.sending || open.draft.trim().is_empty() {
            return;
        }
        open.sending = true;
        open.note = None;
        let say = Say { agent: open.key.agent.clone(), id: open.key.id.clone(), text: open.draft.clone() };
        let key = open.key.clone();
        cx.run(async move { server.say(say).await }, move |outcome| Act::Sent(key, outcome));
    }

    pub(crate) fn sent(&mut self, key: &Key, outcome: Outcome, cx: &mut Cx<Act>) {
        let Some(open) = self.screen.open.as_mut().filter(|open| open.key == *key) else { return };
        open.sending = false;
        match outcome.no {
            Some(no) => open.note = Some(cx.t(refusal(no)).to_owned()),
            None => {
                open.draft.clear();
                open.note = Some(cx.t("page.sent").to_owned());
                self.screen.boxes += 1;
            }
        }
        self.ask_can(cx);
    }

    pub(crate) fn stop(&mut self, cx: &mut Cx<Act>) {
        let (Some(server), Some(open)) = (self.screen.server.clone(), self.screen.open.as_mut()) else { return };
        if open.stopping {
            return;
        }
        open.stopping = true;
        open.note = None;
        let key = open.key.clone();
        let asked = key.clone();
        cx.run(async move { server.stop(&asked).await }, move |outcome| Act::Stopped(key, outcome));
    }

    pub(crate) fn stopped(&mut self, key: &Key, outcome: Outcome, cx: &mut Cx<Act>) {
        if let Some(open) = self.screen.open.as_mut().filter(|open| open.key == *key) {
            open.stopping = false;
            open.note = Some(cx.t(outcome.no.map_or("page.stopped", refusal)).to_owned());
        }
    }

    pub(crate) fn jump_to(&mut self, key: Key, cx: &mut Cx<Act>) {
        let Some(goto) = self.session_of(&key).map(jump::goto) else { return };
        self.book.see(&key);
        let terminals = cx.service::<TerminalsV1>();
        cx.run(async move { terminals.jump(Caller::default(), goto).await }, move |landed| Act::Jumped(key, landed));
        self.refresh(cx);
    }

    pub(crate) fn jumped(&mut self, key: &Key, landed: Result<Landed, Failure>, cx: &mut Cx<Act>) {
        let said = match landed {
            Ok(landed) => jump::said(&landed, cx),
            Err(_) => Said::Problem(cx.t("jump.noTerminals").to_owned()),
        };
        if let Some(open) = self.screen.open.as_mut().filter(|open| open.key == *key) {
            open.note = match said {
                Said::Nothing => None,
                Said::Message(text) | Said::Problem(text) => Some(text),
            };
        }
    }
}
