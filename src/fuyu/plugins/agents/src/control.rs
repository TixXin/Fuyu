use fuyu_contracts_agents::{
    Session, Status,
    agents::Key,
    control::{Can, Control, MAX_TEXT, Mark, No, Outcome, Say, Via},
    jump::{Line, Wire, Words},
    transcript::{Ask, Missing, Page, Transcripts},
};
use fuyu_libs_agents::record::Format;
use fuyu_plugin::Failure;
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_system_machine::process::{Follow, Keep, KeptId, Which};

use crate::serve::{Server, found};
use crate::{Act, jump};

const ID: usize = 128;
const NAME_BYTES: usize = 128;
const BUSY: &str = "busy";
const RESUMING: &str = "resume ";

pub fn format_of(agent: &str) -> Option<Format> {
    match agent {
        "claudeCode" => Some(Format::Claude),
        "codex" => Some(Format::Codex),
        _ => None,
    }
}

fn via(wire: Wire) -> Via {
    match wire {
        Wire::Tmux => Via::Tmux,
        Wire::Wezterm => Via::Wezterm,
        Wire::Editor => Via::Editor,
        _ => Via::Unknown,
    }
}

fn at_work(session: &Session) -> bool {
    !session.ended && matches!(session.status, Status::Working | Status::Waiting)
}

fn over(session: &Session, line: &Line) -> bool {
    session.ended || (!session.host.processes.is_empty() && !line.alive)
}

fn plain(id: &str) -> bool {
    (1..=ID).contains(&id.len())
        && !id.starts_with(['-', '_'])
        && !id.starts_with("local_")
        && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

fn can_resume(session: &Session) -> bool {
    format_of(&session.agent).is_some()
        && session.link.is_empty()
        && !session.folder.is_empty()
        && !matches!(session.status, Status::Working | Status::Waiting if !session.ended)
        && plain(&session.id)
}

pub fn judge(session: &Session, line: &Line) -> Can {
    if session.remote {
        return Can::new().with_send(None).with_no_send(Some(No::Remote)).with_no_interrupt(Some(No::Remote));
    }
    let unreached = if line.needs_extension { No::NoExtension } else { No::NoChannel };
    let send = match line.wire {
        _ if session.status == Status::Waiting && !session.ended => Err(No::Busy),
        _ if at_work(session) && format_of(&session.agent).is_none() => Err(No::Working),
        Some(wire) => Ok(via(wire)),
        None if over(session, line) && can_resume(session) => Ok(Via::CommandLine),
        None => Err(unreached),
    };
    let no_interrupt = match line.wire {
        _ if !at_work(session) => Some(No::Idle),
        Some(Wire::Tmux | Wire::Wezterm) => None,
        Some(Wire::Editor) => Some(No::NoChannel),
        None => Some(unreached),
    };
    Can::new().with_send(send.ok()).with_no_send(send.err()).with_no_interrupt(no_interrupt)
}

pub fn tidied(text: &str) -> Result<String, No> {
    let text = text.replace("\r\n", "\n");
    let text = text.trim_end_matches('\n');
    if text.len() > MAX_TEXT {
        return Err(No::TooLong);
    }
    let odd = text.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t'));
    if odd || text.trim().is_empty() {
        return Err(No::BadText);
    }
    Ok(text.to_owned())
}

fn runner(session: &Session) -> String {
    let mut name = format!("{RESUMING}{}/{}", session.agent, session.id);
    while name.len() > NAME_BYTES {
        name.pop();
    }
    name
}

pub fn resume(session: &Session, text: &str) -> Keep {
    let (program, args): (&str, Vec<&str>) = match session.agent.as_str() {
        "codex" => ("codex", vec!["exec", "resume", "--", &session.id, "-"]),
        _ => ("claude", vec!["--resume", &session.id, "-p"]),
    };
    Keep::new(runner(session), program.to_owned())
        .with_args(args.into_iter().map(str::to_owned).collect())
        .with_cwd(Some(session.folder.clone()))
        .with_input(Some(text.to_owned()))
}

fn refused(no: No) -> Outcome {
    Outcome::new().with_via(None).with_no(Some(no))
}

fn went(via: Via) -> Outcome {
    Outcome::new().with_via(Some(via)).with_no(None)
}

impl Server {
    async fn line(&self, session: &Session) -> Line {
        let line = self.terminals.line(Caller::default(), jump::goto(session)).await;
        line.unwrap_or_else(|_| Line::new().with_alive(!session.ended))
    }

    pub async fn what_can(&self, key: &Key) -> Can {
        let Some(session) = found(&self.shared, key) else {
            return Can::new().with_send(None).with_no_send(Some(No::Unknown)).with_no_interrupt(Some(No::Unknown));
        };
        let mut can = judge(&session, &self.line(&session).await);
        if can.send == Some(Via::CommandLine) && self.resuming(&session).await {
            (can.send, can.no_send, can.no_interrupt) = (None, Some(No::Working), None);
        }
        can
    }

    pub async fn say(&self, say: Say) -> Outcome {
        let key = Key::new(say.agent, say.id);
        let text = match tidied(&say.text) {
            Ok(text) => text,
            Err(no) => return refused(no),
        };
        let can = self.what_can(&key).await;
        let (Some(way), Some(session)) = (can.send, found(&self.shared, &key)) else {
            return refused(can.no_send.unwrap_or(No::Unknown));
        };
        if way != Via::CommandLine {
            let words = Words::new().with_goto(jump::goto(&session)).with_text(text);
            let typed = self.terminals.type_words(Caller::default(), words).await;
            return typed.ok().flatten().map_or_else(|| refused(No::Failed), |wire| went(via(wire)));
        }
        self.go_on(key, resume(&session, &text)).await
    }

    async fn resuming(&self, session: &Session) -> bool {
        let name = runner(session);
        let kept = self.process.kept(Caller::default(), ()).await.unwrap_or_default();
        kept.iter().any(|one| one.id == name && one.ended.is_none())
    }

    pub async fn tidy_resumed(&self) -> Vec<(Key, Option<Follow>)> {
        let mut found = Vec::new();
        for one in self.process.kept(Caller::default(), ()).await.unwrap_or_default() {
            let Some((agent, id)) = one.id.strip_prefix(RESUMING).and_then(|name| name.split_once('/')) else {
                continue;
            };
            let key = Key::new(agent.to_owned(), id.to_owned());
            let Some(ended) = one.ended else {
                found.push((key, Some(Follow::new(one.id, one.run).with_after(0))));
                continue;
            };
            if ended.code != Some(0) {
                found.push((key, None));
            }
            let _ = self.process.let_go(Caller::default(), KeptId::new(one.id)).await;
        }
        found
    }

    async fn go_on(&self, key: Key, keep: Keep) -> Outcome {
        let program = self.process.which(Caller::default(), Which::new(keep.program.clone())).await;
        if program.ok().flatten().is_none() {
            return refused(No::Failed);
        }
        self.tidy_resumed().await;
        let words = keep.input.clone().unwrap_or_default();
        match self.process.keep(Caller::default(), keep).await {
            Ok(kept) => {
                let follow = Follow::new(kept.id, kept.run).with_after(0);
                self.handle.post(Act::Resume(key, follow, words));
                went(Via::CommandLine)
            }
            Err(failure) => refused(if failure.code == BUSY { No::Working } else { No::Failed }),
        }
    }

    pub async fn stop(&self, key: &Key) -> Outcome {
        let can = self.what_can(key).await;
        if let Some(no) = can.no_interrupt {
            return refused(no);
        }
        let Some(session) = found(&self.shared, key) else { return refused(No::Unknown) };
        if self.resuming(&session).await {
            self.handle.post(Act::Stopping(key.clone()));
            let gone = self.process.let_go(Caller::default(), KeptId::new(runner(&session))).await;
            return if gone.unwrap_or_default() { went(Via::CommandLine) } else { refused(No::Failed) };
        }
        let pressed = self.terminals.escape(Caller::default(), jump::goto(&session)).await;
        pressed.ok().flatten().map_or_else(|| refused(No::Failed), |wire| went(via(wire)))
    }

    pub async fn read(&self, ask: Ask) -> Page {
        let missing = |why| Page::new().with_missing(Some(why));
        let Some(session) = found(&self.shared, &Key::new(ask.agent, ask.id)) else {
            return missing(Missing::Unknown);
        };
        let record = &session.record;
        match format_of(&session.agent) {
            Some(format) if !session.remote && record.ends_with(".jsonl") => {
                fuyu_libs_agents::page(self.fs.as_ref(), record, format, ask.before).await
            }
            _ => missing(Missing::Unreadable),
        }
    }
}

type Reply<'a, T> = BoxFuture<'a, Result<T, Failure>>;

impl Control for Server {
    fn can(&self, _caller: Caller, key: Key) -> Reply<'_, Can> {
        Box::pin(async move { Ok(self.what_can(&key).await) })
    }

    fn send(&self, _caller: Caller, say: Say) -> Reply<'_, Outcome> {
        Box::pin(async move { Ok(self.say(say).await) })
    }

    fn interrupt(&self, _caller: Caller, key: Key) -> Reply<'_, Outcome> {
        Box::pin(async move { Ok(self.stop(&key).await) })
    }

    fn archive(&self, _caller: Caller, mark: Mark) -> Reply<'_, ()> {
        let key = Key::new(mark.agent, mark.id);
        self.handle.post(if mark.on { Act::Archive(key) } else { Act::Restore(key) });
        Box::pin(std::future::ready(Ok(())))
    }

    fn pin(&self, _caller: Caller, mark: Mark) -> Reply<'_, ()> {
        self.handle.post(Act::Pin(Key::new(mark.agent, mark.id), mark.on));
        Box::pin(std::future::ready(Ok(())))
    }

    fn seen(&self, _caller: Caller, key: Key) -> Reply<'_, ()> {
        self.handle.post(Act::Seen(key));
        Box::pin(std::future::ready(Ok(())))
    }
}

impl Transcripts for Server {
    fn page(&self, _caller: Caller, ask: Ask) -> Reply<'_, Page> {
        Box::pin(async move { Ok(self.read(ask).await) })
    }
}
