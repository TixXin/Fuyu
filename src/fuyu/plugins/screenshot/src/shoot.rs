use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Env, Failure};
use fuyu_system_capture::pick::{Button, Chosen, Fill, Level, Open, Picked, ScreenPickV1, Shot, Style, Then, Tool, What};
use fuyu_system_input::clipboard::{ClipboardV1, Content, Write};

use crate::deliver::Job;
use crate::{Act, Screenshot};

const TOOLS: [Tool; 12] = [
    Tool::Rect,
    Tool::Ellipse,
    Tool::Line,
    Tool::Arrow,
    Tool::Pen,
    Tool::Highlighter,
    Tool::Text,
    Tool::Mosaic,
    Tool::Blur,
    Tool::Spotlight,
    Tool::Magnify,
    Tool::Number,
];
const DEFAULT_COLOR: u32 = 0x00ff_3b30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Region,
    Copy,
    Text,
    Fullscreen,
    Last,
}

#[derive(Clone, Copy, Debug)]
pub struct Want {
    pub quick: bool,
    pub done: Job,
}

pub fn want(mode: Mode, env: &Env) -> Want {
    let after: String = env.setting("afterSelect");
    let chosen = match (mode, after.as_str()) {
        (Mode::Region | Mode::Last, "copy") => Some(Job::Copy),
        (Mode::Region | Mode::Last, "save") => Some(Job::Save { copy: false }),
        (Mode::Region | Mode::Last, "both") => Some(Job::Save { copy: true }),
        _ => None,
    };
    match mode {
        Mode::Copy => Want { quick: true, done: Job::Copy },
        Mode::Text => Want { quick: true, done: Job::Text },
        _ => Want { quick: chosen.is_some(), done: chosen.unwrap_or(Job::Copy) },
    }
}

fn style(env: &Env) -> Style {
    let color: String = env.setting("color");
    let level: String = env.setting("level");
    let fill: String = env.setting("fill");
    Style {
        color: u32::from_str_radix(&color, 16).ok().filter(|color| *color <= 0x00ff_ffff).unwrap_or(DEFAULT_COLOR),
        level: match level.as_str() {
            "thin" => Level::Thin,
            "thick" => Level::Thick,
            _ => Level::Medium,
        },
        fill: match fill.as_str() {
            "soft" => Fill::Soft,
            "solid" => Fill::Solid,
            _ => Fill::None,
        },
        boxed: env.setting("boxed"),
    }
}

fn buttons(env: &Env) -> Vec<Button> {
    [("save", "download", Some("ctrl-s")), ("pin", "pin", Some("t")), ("text", "scan-text", None), ("redact", "eye-off", None)]
        .into_iter()
        .map(|(id, icon, key)| Button {
            id: id.to_owned(),
            icon: icon.to_owned(),
            name: env.t(&format!("cover.{id}")).to_owned(),
            key: key.map(str::to_owned),
        })
        .collect()
}

impl Screenshot {
    pub(crate) fn shoot(&mut self, mode: Mode, cx: &mut Cx<Act>) {
        if self.opening.is_some() {
            return;
        }
        let chosen = match mode {
            Mode::Fullscreen => Some(Chosen::PointerDisplay),
            Mode::Last => match self.last {
                Some(area) => Some(Chosen::Area(area)),
                None => return self.notice("notice.noLast", cx),
            },
            _ => None,
        };
        let want = want(mode, cx);
        let toolbar = !want.quick;
        let open = Open {
            quick: want.quick,
            windows_only: false,
            guides: cx.setting("guides"),
            hints: self.hints.unwrap_or_else(|| cx.setting("shortcutPanel")),
            tools: if toolbar { TOOLS.to_vec() } else { Vec::new() },
            style: Some(style(cx)),
            buttons: if toolbar { buttons(cx) } else { Vec::new() },
            chosen,
        };
        self.opening = Some(want);
        let pick = cx.service::<ScreenPickV1>();
        cx.run(async move { pick.open(Caller::default(), open).await }, move |opened| Act::Opened(opened.map(|opened| opened.session)));
    }

    pub(crate) fn opened(&mut self, opened: Result<u64, Failure>, cx: &mut Cx<Act>) {
        match opened {
            Ok(session) => {
                if let Some(want) = self.opening.take() {
                    self.current = Some((session, want));
                }
            }
            Err(failure) => {
                self.opening = None;
                if failure.code != "busy" {
                    eprintln!("the screen was not covered: {failure}");
                    self.notice("notice.noCover", cx);
                }
            }
        }
    }

    fn wanted(&mut self, session: u64) -> Option<Want> {
        if self.current.is_none_or(|(current, _)| current != session) {
            self.current = Some((session, self.opening.take()?));
        }
        self.current.map(|(_, want)| want)
    }

    pub(crate) fn finish(&self, session: u64, then: Then, cx: &mut Cx<Act>) {
        let pick = cx.service::<ScreenPickV1>();
        cx.send(async move { pick.finish(Caller::default(), fuyu_system_capture::pick::Finish { session, then }).await });
    }

    pub(crate) fn go_on(&self, session: u64, notice: String, cx: &mut Cx<Act>) {
        self.finish(session, Then::GoOn { notice }, cx);
    }

    pub(crate) fn close(&mut self, session: u64, cx: &mut Cx<Act>) {
        self.current = self.current.filter(|(current, _)| *current != session);
        self.finish(session, Then::Close, cx);
    }

    pub(crate) fn picked(&mut self, picked: Picked, cx: &mut Cx<Act>) {
        let session = picked.session;
        let Some(want) = self.wanted(session) else {
            if let What::Done(shot) | What::Button { shot, .. } = picked.what {
                self.release(shot.blob, cx);
                self.finish(session, Then::Close, cx);
            }
            return;
        };
        match picked.what {
            What::Done(shot) => self.take(session, want.done, shot, cx),
            What::Button { button, shot } => match button.as_str() {
                "save" => self.take(session, Job::Save { copy: false }, shot, cx),
                "pin" => self.take(session, Job::Pin, shot, cx),
                "text" => self.take(session, Job::Text, shot, cx),
                "redact" => self.redact(session, shot, cx),
                _ => {
                    self.release(shot.blob, cx);
                    self.go_on(session, String::new(), cx);
                }
            },
            What::Color { color } => self.color(session, color, cx),
            What::Hints { shown } => self.hints = Some(shown),
            What::Cancelled => self.current = None,
            What::Failed { reason, open } => {
                eprintln!("the pick failed: {reason}");
                if !open {
                    self.current = None;
                }
                self.notice("notice.noCover", cx);
            }
        }
    }

    fn take(&mut self, session: u64, job: Job, shot: Shot, cx: &mut Cx<Act>) {
        self.last = Some(shot.area);
        if !matches!(job, Job::Save { .. }) {
            self.close(session, cx);
        }
        self.deliver(session, job, shot, cx);
    }

    fn color(&mut self, session: u64, color: String, cx: &mut Cx<Act>) {
        let clipboard = cx.service::<ClipboardV1>();
        let write = Write { content: Content::text(color.clone()), unrecorded: false };
        cx.run(async move { clipboard.write(Caller::default(), write).await }, move |written| Act::Colored(session, color, written));
    }
}
