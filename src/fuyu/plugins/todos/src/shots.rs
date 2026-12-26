use std::collections::VecDeque;

use fuyu_contracts_capture::actions::{Action, Actions, Picture, Ran, Run, ScreenshotActionsV1};
use fuyu_contracts_planner::todos::Add;
use fuyu_plugin::Cx;
use fuyu_plugin::api::Caller;

use crate::item::{MAX_NOTE, units};
use crate::search::ME;
use crate::{Act, Todos, lock, now, serve};

pub const TODO: &str = "todo";
const TITLE_CHARS: usize = 80;
const SENDER_CHARS: usize = 14;
const REMEMBERED: usize = 64;

#[derive(Default)]
pub struct Shots {
    seen: VecDeque<u64>,
    waiting: Vec<Run>,
}

impl Shots {
    fn is_new(&mut self, run: u64) -> bool {
        if self.seen.contains(&run) {
            return false;
        }
        self.seen.truncate(REMEMBERED - 1);
        self.seen.push_front(run);
        true
    }
}

pub fn short_title(text: &str) -> String {
    if text.chars().count() <= TITLE_CHARS {
        return text.to_owned();
    }
    let head: String = text.chars().take(TITLE_CHARS - 1).collect();
    format!("{}…", head.trim_end())
}

fn short_note(text: &str) -> String {
    if text.encode_utf16().count() <= MAX_NOTE {
        return text.to_owned();
    }
    format!("{}…", units(text, MAX_NOTE - 1).trim_end())
}

pub fn title_and_note(text: &str) -> Option<(String, String)> {
    let lines: Vec<String> = text
        .split(['\r', '\n'])
        .map(|line| line.split(['\t', '\u{a0}', ' ']).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" "))
        .map(|line| line.trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect();
    let first = lines.first()?;
    let title = match lines.get(1) {
        Some(second) if first.chars().count() <= SENDER_CHARS => short_title(&format!("{first} · {second}")),
        _ => short_title(first),
    };
    let all = lines.join(" · ");
    let note = if all == title { String::new() } else { short_note(&all) };
    Some((title, note))
}

fn report(run: u64, done: Result<&str, &str>, cx: &mut Cx<Act>) {
    let ran = match done {
        Ok(message) => Ran { run, message: message.to_owned(), ..Ran::default() },
        Err(problem) => Ran { run, problem: Some(problem.to_owned()), ..Ran::default() },
    };
    let shots = cx.service::<ScreenshotActionsV1>();
    cx.send(async move { shots.ran(Caller::default(), ran).await.map(drop) });
}

impl Todos {
    pub(crate) fn offer_button(&mut self, cx: &mut Cx<Act>) {
        let todo = Action {
            id: TODO.to_owned(),
            title: cx.t("shot.todo").to_owned(),
            icon: "list-todo".to_owned(),
            order: 31,
            reads_text: true,
            ..Action::default()
        };
        let shots = cx.service::<ScreenshotActionsV1>();
        cx.send(async move { shots.set(Caller::default(), Actions { actions: vec![todo] }).await });
    }

    pub(crate) fn wants_button(&mut self, cx: &mut Cx<Act>) {
        self.shots.seen.clear();
        self.offer_button(cx);
    }

    pub(crate) fn shot(&mut self, run: Run, cx: &mut Cx<Act>) -> Option<Act> {
        if !run.is_for(ME, TODO) || !self.shots.is_new(run.run) {
            return None;
        }
        if self.ready() {
            return Some(Act::Shot(run));
        }
        self.shots.waiting.push(run);
        self.open(cx);
        None
    }

    pub(crate) fn shots_can_go(&mut self, cx: &mut Cx<Act>) {
        for run in std::mem::take(&mut self.shots.waiting) {
            self.add_shot(&run, cx);
        }
    }

    pub(crate) fn shots_cannot_go(&mut self, cx: &mut Cx<Act>) {
        for run in std::mem::take(&mut self.shots.waiting) {
            let problem = cx.t("shot.unread").to_owned();
            report(run.run, Err(&problem), cx);
        }
    }

    fn words_of(&self, picture: &Picture, cx: &Cx<Act>) -> (String, String) {
        if let Some(found) = title_and_note(&picture.text) {
            return found;
        }
        let from = [&picture.title, &picture.app].into_iter().map(|name| name.trim()).find(|name| !name.is_empty());
        let title = match from {
            Some(from) => short_title(&cx.tf("shot.from", &[("name", &from)])),
            None => cx.tf("shot.at", &[("time", &self.clock_time(now(cx)))]),
        };
        (title, String::new())
    }

    pub(crate) fn add_shot(&mut self, run: &Run, cx: &mut Cx<Act>) {
        let (title, note) = self.words_of(&run.picture, cx);
        let request = Add { title, note: Some(note), ..Add::default() };
        let added = serve::add(&mut lock(&self.core), request, now(cx));
        match added {
            Ok(_) => {
                let message = cx.t("shot.added").to_owned();
                report(run.run, Ok(&message), cx);
            }
            Err(failure) => {
                eprintln!("no todo was made of a screenshot: {failure}");
                let problem = cx.t("shot.failed").to_owned();
                report(run.run, Err(&problem), cx);
            }
        }
    }
}
