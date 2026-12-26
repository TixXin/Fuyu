use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Env, Failure};
use fuyu_system_capture::pick::{Button, Chosen, Fill, Finish, Level, LongShot, Open, Picked, SAVE, ScreenPickV1, Shot, Style, Then, Tool, What};
use fuyu_system_capture::screen::{Displays, ScreenV1};
use fuyu_system_desktop::windows::{Window, WindowsV1};
use fuyu_system_input::clipboard::{ClipboardV1, Content, Write};

use crate::deliver::Job;
use crate::save::Origin;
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
const NO_PERMISSION: &str = "os-permission";
const MAX_SOURCE_CHARS: usize = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Region,
    Copy,
    Text,
    Fullscreen,
    Last,
    Long,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Long {
    No,
    Choosing,
    Rolling,
}

#[derive(Clone, Debug)]
pub struct Want {
    pub quick: bool,
    pub done: Job,
    pub long: Long,
    pub origin: Origin,
}

pub fn want(after: &str, mode: Mode) -> Want {
    let chosen = match (mode, after) {
        (Mode::Region | Mode::Last, "copy") => Some(Job::Copy),
        (Mode::Region | Mode::Last, "save") => Some(Job::Save { copy: false }),
        (Mode::Region | Mode::Last, "both") => Some(Job::Save { copy: true }),
        _ => None,
    };
    let (quick, done) = match mode {
        Mode::Copy | Mode::Long => (true, Job::Copy),
        Mode::Text => (true, Job::Text),
        _ => (chosen.is_some(), chosen.unwrap_or(Job::Copy)),
    };
    let long = if mode == Mode::Long { Long::Choosing } else { Long::No };
    Want { quick, done, long, origin: Origin::default() }
}

fn origin(window: Window) -> Origin {
    let Some(app) = window.app.filter(|app| !app.own) else { return Origin::default() };
    let clipped = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(MAX_SOURCE_CHARS).collect::<String>();
    let app = clipped(&app.name);
    if app.is_empty() {
        return Origin::default();
    }
    let title = Some(clipped(&window.title)).filter(|title| *title != app).unwrap_or_default();
    Origin { app, title }
}

fn built_in_buttons(env: &Env) -> Vec<Button> {
    [(SAVE, "download", Some("ctrl-s")), ("text", "scan-text", None), ("translate", "languages", None), ("redact", "eye-off", None), ("long", "square-bottom-dashed-scissors", None)]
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
    pub(crate) fn configured_style(&self, env: &Env) -> Style {
        let color: String = self.setting(env, "color");
        let level: String = self.setting(env, "level");
        let fill: String = self.setting(env, "fill");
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
            boxed: self.setting(env, "boxed"),
        }
    }

    fn toolbar_buttons(&self, env: &Env) -> Vec<Button> {
        let mut buttons = built_in_buttons(env);
        let extras = self.toolbar_extras(buttons.len());
        buttons.extend(extras);
        buttons
    }

    pub(crate) fn follow_style(&mut self, env: &Env) {
        let chosen = self.configured_style(env);
        if let (Some(before), Some(used)) = (self.style_setting, self.style.as_mut()) {
            if before.color != chosen.color {
                used.color = chosen.color;
            }
            if before.level != chosen.level {
                used.level = chosen.level;
            }
            if before.fill != chosen.fill {
                used.fill = chosen.fill;
            }
            if before.boxed != chosen.boxed {
                used.boxed = chosen.boxed;
            }
        }
        self.style_setting = Some(chosen);
    }

    pub(crate) fn shoot(&mut self, mode: Mode, cx: &mut Cx<Act>) {
        if self.opening.is_some() {
            return;
        }
        let chosen = match mode {
            Mode::Fullscreen => Some(Chosen::PointerDisplay),
            Mode::Last => return self.look_for_last(cx),
            _ => None,
        };
        self.open_cover(mode, chosen, cx);
    }

    fn look_for_last(&mut self, cx: &mut Cx<Act>) {
        if self.last.is_empty() {
            return self.notice("notice.noLast", cx);
        }
        let screen = cx.service::<ScreenV1>();
        cx.run(async move { screen.displays(Caller::default(), ()).await }, Act::Displays);
    }

    pub(crate) fn told_displays(&mut self, told: Result<Displays, Failure>, cx: &mut Cx<Act>) {
        if self.opening.is_some() {
            return;
        }
        let area = match told {
            Ok(told) => self.last.on(&told.displays),
            Err(failure) => {
                eprintln!("the displays could not be told: {failure}");
                self.last.newest()
            }
        };
        match area {
            Some(area) => self.open_cover(Mode::Last, Some(Chosen::Area(area)), cx),
            None => self.notice("notice.noLast", cx),
        }
    }

    fn open_cover(&mut self, mode: Mode, chosen: Option<Chosen>, cx: &mut Cx<Act>) {
        let after: String = self.setting(cx, "afterSelect");
        let want = want(&after, mode);
        let toolbar = !want.quick;
        let open = Open {
            quick: want.quick,
            windows_only: false,
            guides: self.setting(cx, "guides"),
            hints: self.hints.unwrap_or_else(|| self.setting(cx, "shortcutPanel")),
            tools: if toolbar { TOOLS.to_vec() } else { Vec::new() },
            style: Some(self.style.unwrap_or_else(|| self.configured_style(cx))),
            buttons: if toolbar { self.toolbar_buttons(cx) } else { Vec::new() },
            chosen,
        };
        self.opening = Some(want);
        let template: String = self.setting(cx, "fileName");
        let needs_origin = template.contains("{app}")
            || template.contains("{title}")
            || (mode != Mode::Text && self.actions.lock().has_any_live());
        if needs_origin {
            let windows = cx.service::<WindowsV1>();
            cx.run(async move { windows.front(Caller::default(), ()).await }, move |front| Act::Front(Box::new(open), front));
        } else {
            self.cover(open, cx);
        }
    }

    pub(crate) fn front(&mut self, open: Open, front: Result<Option<Window>, Failure>, cx: &mut Cx<Act>) {
        match front {
            Ok(front) => {
                if let Some((want, window)) = self.opening.as_mut().zip(front) {
                    want.origin = origin(window);
                }
            }
            Err(failure) => eprintln!("the window in front could not be told: {failure}"),
        }
        self.cover(open, cx);
    }

    fn cover(&self, open: Open, cx: &mut Cx<Act>) {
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
                let long = self.opening.take().is_some_and(|want| want.long == Long::Rolling);
                if failure.code != "busy" {
                    eprintln!("the screen was not covered: {failure}");
                    if failure.code == NO_PERMISSION {
                        self.no_permission(cx);
                    } else {
                        self.notice(if long { "notice.noLong" } else { "notice.noCover" }, cx);
                    }
                }
            }
        }
    }

    fn wanted(&mut self, session: u64) -> Option<Want> {
        if self.current.as_ref().is_none_or(|(current, _)| *current != session) {
            self.current = Some((session, self.opening.take()?));
        }
        self.current.as_ref().map(|(_, want)| want.clone())
    }

    pub(crate) fn finish(&self, session: u64, then: Then, cx: &mut Cx<Act>) {
        let pick = cx.service::<ScreenPickV1>();
        cx.send(async move { pick.finish(Caller::default(), Finish { session, then }).await });
    }

    pub(crate) fn go_on(&self, session: u64, notice: String, cx: &mut Cx<Act>) {
        self.finish(session, Then::GoOn { notice }, cx);
    }

    pub(crate) fn close(&mut self, session: u64, cx: &mut Cx<Act>) {
        self.current.take_if(|(current, _)| *current == session);
        self.forget_translation(session);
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
            What::Done(shot) if want.long == Long::Choosing => self.roll(session, shot, want.origin, cx),
            What::Done(shot) => self.take(session, want.done, shot, want.origin, cx),
            What::Button { button, shot } => match button.as_str() {
                SAVE if want.long == Long::Rolling => self.take(session, Job::Stitched, shot, want.origin, cx),
                SAVE => self.take(session, Job::Save { copy: false }, shot, want.origin, cx),
                "long" => self.roll(session, shot, want.origin, cx),
                "text" => self.take(session, Job::Text, shot, want.origin, cx),
                "redact" => self.redact(session, shot, cx),
                "translate" => self.translate(session, shot, cx),
                other => match other.rsplit_once('/') {
                    Some((plugin, action)) => self.run_toolbar_action(session, plugin, action, shot, want.origin, cx),
                    None => {
                        self.release(shot.blob, cx);
                        self.go_on(session, String::new(), cx);
                    }
                },
            },
            What::Color { color } => self.color(session, color, cx),
            What::Hints { shown } => self.hints = Some(shown),
            What::Styled { style } => self.style = Some(style),
            What::Cancelled => {
                self.current = None;
                self.forget_translation(session);
            }
            What::Failed { reason, open } => {
                eprintln!("the pick failed: {reason}");
                if !open {
                    self.current = None;
                }
                self.notice(if want.long == Long::Rolling { "notice.noLong" } else { "notice.noCover" }, cx);
            }
        }
    }

    fn take(&mut self, session: u64, job: Job, shot: Shot, origin: Origin, cx: &mut Cx<Act>) {
        self.last.remember(&shot.display, shot.area);
        if !matches!(job, Job::Save { .. }) {
            self.close(session, cx);
        }
        self.deliver(session, job, shot, origin, cx);
    }

    fn roll(&mut self, session: u64, shot: Shot, origin: Origin, cx: &mut Cx<Act>) {
        self.last.remember(&shot.display, shot.area);
        self.release(shot.blob, cx);
        self.current = None;
        self.opening = Some(Want { quick: true, done: Job::Copy, long: Long::Rolling, origin });
        let pick = cx.service::<ScreenPickV1>();
        let area = shot.area;
        cx.run(
            async move {
                pick.finish(Caller::default(), Finish { session, then: Then::Close }).await?;
                pick.long(Caller::default(), LongShot { area }).await
            },
            |opened| Act::Opened(opened.map(|opened| opened.session)),
        );
    }

    fn color(&mut self, session: u64, color: String, cx: &mut Cx<Act>) {
        let clipboard = cx.service::<ClipboardV1>();
        let write = Write { content: Content::text(color.clone()), unrecorded: false };
        cx.run(async move { clipboard.write(Caller::default(), write).await }, move |written| Act::Colored(session, color, written));
    }
}
