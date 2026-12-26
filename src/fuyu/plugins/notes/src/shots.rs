use std::collections::VecDeque;

use fuyu_contracts_capture::actions::{Action, Actions, Ran, Run, ScreenshotActionsV1};
use fuyu_contracts_planner::notes::Attach;
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};

use crate::book::lock;
use crate::search::ME;
use crate::serve::FULL;
use crate::{Act, Notes};

pub const NOTE: &str = "note";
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

fn report(run: u64, done: Result<&str, &str>, cx: &mut Cx<Act>) {
    let ran = match done {
        Ok(message) => Ran::new(run).with_message(message.to_owned()),
        Err(problem) => Ran::new(run).with_problem(Some(problem.to_owned())),
    };
    let shots = cx.service::<ScreenshotActionsV1>();
    cx.send(async move { shots.ran(Caller::default(), ran).await.map(drop) });
}

impl Notes {
    pub(crate) fn offer_button(&mut self, cx: &mut Cx<Act>) {
        let note = Action::new()
            .with_id(NOTE.to_owned())
            .with_title(cx.t("shot.note").to_owned())
            .with_icon("notebook".to_owned())
            .with_order(30);
        let shots = cx.service::<ScreenshotActionsV1>();
        cx.send(async move { shots.set(Caller::default(), Actions::new(vec![note])).await });
    }

    pub(crate) fn wants_button(&mut self, cx: &mut Cx<Act>) {
        self.shots.seen.clear();
        self.offer_button(cx);
    }

    pub(crate) fn shot(&mut self, run: Run, cx: &mut Cx<Act>) {
        if !run.is_for(ME, NOTE) || !self.shots.is_new(run.run) {
            return;
        }
        if lock(&self.book).db.is_none() {
            self.shots.waiting.push(run);
            self.load(cx);
        } else {
            self.keep_shot(run, cx);
        }
    }

    fn keep_shot(&self, run: Run, cx: &mut Cx<Act>) {
        let server = self.server(cx);
        let request = Attach::new(run.picture.path).with_label(cx.t("shot.label").to_owned());
        cx.run(async move { server.picture(request).await.map(drop) }, move |done| Act::ShotKept(run.run, done));
    }

    pub(crate) fn shots_can_go(&mut self, cx: &mut Cx<Act>) {
        for run in std::mem::take(&mut self.shots.waiting) {
            self.keep_shot(run, cx);
        }
    }

    pub(crate) fn shots_cannot_go(&mut self, cx: &mut Cx<Act>) {
        for run in std::mem::take(&mut self.shots.waiting) {
            let problem = cx.t("shot.unread").to_owned();
            report(run.run, Err(&problem), cx);
        }
    }

    pub(crate) fn shot_kept(run: u64, done: Result<(), Failure>, cx: &mut Cx<Act>) {
        let key = match &done {
            Ok(()) => "shot.noted",
            Err(failure) if failure.message == FULL => "shot.full",
            Err(failure) => {
                eprintln!("a screenshot was not put into the note: {failure}");
                "shot.failed"
            }
        };
        let words = cx.t(key).to_owned();
        report(run, done.map(|()| words.as_str()).map_err(|_| words.as_str()), cx);
    }
}
