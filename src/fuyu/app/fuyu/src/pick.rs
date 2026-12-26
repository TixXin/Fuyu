use std::{cell::RefCell, rc::Rc, sync::Arc};

use app_kit::{
    image_annotate::{Cut, Fill, Level, Mark, Picture, Span, Style, Tool},
    screen_pick::{LongAct, LongPhase, LongShown, Patch, PickButton, PickEvent, PickScreen, PickSpec, PickWindow, Picked},
};
use app_shell_core::place::Rect;
use app_shell_native::{Screen, Spot, cursor, nearest, screens};
use app_shell_ui::{CoverScreen, Covers, CoversEvent, Longs};
use app_system_all::{Area, Ear, Found, Frozen, Grab, Heard, Order, Phase, Progress, Selection, Stage, Steer, picking as contract};
use futures::channel::mpsc::UnboundedSender;
use gpui::{AsyncApp, Entity, Subscription};

use crate::app::Event;

struct Orders(UnboundedSender<Event>);

impl Stage for Orders {
    fn order(&self, order: Order) {
        drop(self.0.unbounded_send(Event::Pick(order)));
    }
}

pub fn stage(events: UnboundedSender<Event>) -> Arc<dyn Stage> {
    Arc::new(Orders(events))
}

struct Shown {
    session: u64,
    covers: Entity<Covers>,
    _heard: Subscription,
}

struct Scrolled {
    session: u64,
    longs: Entity<Longs>,
    _heard: Subscription,
}

#[derive(Default)]
pub struct Picking(Rc<RefCell<Option<Shown>>>, RefCell<Option<Scrolled>>);

impl Picking {
    pub fn hear(&self, order: Order, cx: &mut AsyncApp) {
        match order {
            Order::Open { session, open, screens, ear } => self.open(session, &open, screens, ear, cx),
            Order::Windows { session, screen, windows } => self.on(session, cx, |covers, cx| covers.set_windows(screen, windows.into_iter().map(window).collect(), cx)),
            Order::Mark { session, areas } => self.on(session, cx, |covers, cx| covers.add(areas.into_iter().map(redaction).collect(), cx)),
            Order::Patch { session, patches } => self.on(session, cx, |covers, cx| covers.patch(patches.into_iter().map(patch).collect(), cx)),
            Order::GoOn { session, notice } => self.on(session, cx, |covers, cx| covers.go_on(notice, cx)),
            Order::Close { session } => {
                self.on(session, cx, |covers, cx| covers.close(cx).detach());
                let done = self.1.borrow_mut().take_if(|shown| shown.session == session);
                if let Some(done) = done {
                    done.longs.update(cx, |longs, cx| longs.close(cx));
                }
            }
            Order::Escape { session } => self.on(session, cx, |covers, cx| covers.escape(false, cx)),
            Order::Long { session, area, ear, live } => {
                if live.upgrade().is_some() {
                    self.scroll(session, area, ear, cx);
                }
            }
            Order::Progress { session, progress } => {
                let longs = self.1.borrow().as_ref().filter(|shown| shown.session == session).map(|shown| shown.longs.clone());
                if let Some(longs) = longs {
                    longs.update(cx, |longs, cx| longs.show(shown_of(*progress), cx));
                }
            }
        }
    }

    fn scroll(&self, session: u64, area: Area, ear: Ear, cx: &mut AsyncApp) {
        let area = Rect::new(area.x, area.y, area.width, area.height);
        let shown = cx.update(|cx| {
            let longs = Longs::open(area, cx);
            let heard = cx.subscribe(&longs, move |_, act: &LongAct, _| ear(Heard::Steer(steer_of(*act))));
            Scrolled { session, longs, _heard: heard }
        });
        let before = self.1.borrow_mut().replace(shown);
        if let Some(before) = before {
            before.longs.update(cx, |longs, cx| longs.close(cx));
        }
    }

    fn on(&self, session: u64, cx: &mut AsyncApp, work: impl FnOnce(&mut Covers, &mut gpui::Context<Covers>)) {
        let covers = self.0.borrow().as_ref().filter(|shown| shown.session == session).map(|shown| shown.covers.clone());
        if let Some(covers) = covers {
            covers.update(cx, work);
        }
    }

    fn open(&self, session: u64, open: &contract::Open, frozen: Vec<Frozen>, ear: Ear, cx: &mut AsyncApp) {
        let native = screens();
        let pointed = cursor().and_then(|at| nearest(&native, Spot::At(at)).map(|screen| screen.id.clone()));
        let chooses_pointed = open.chosen == Some(contract::Chosen::PointerDisplay);
        let shots: Vec<CoverScreen> = frozen.into_iter().filter_map(|frozen| cover(frozen, &native, pointed.as_deref(), chooses_pointed)).collect();
        let spec = spec(open);
        let held = Rc::downgrade(&self.0);
        let shown = cx.update(|cx| {
            let covers = Covers::open(spec, shots, cx);
            let heard = cx.subscribe(&covers, move |_, event: &CoversEvent, _| {
                if matches!(event, CoversEvent::Closed)
                    && let Some(held) = held.upgrade()
                {
                    let gone = held.borrow_mut().take_if(|shown| shown.session == session);
                    drop(gone);
                }
                ear(heard_of(event));
            });
            Shown { session, covers, _heard: heard }
        });
        let before = self.0.borrow_mut().replace(shown);
        if let Some(before) = before {
            before.covers.update(cx, |covers, cx| covers.close(cx).detach());
        }
    }
}

fn steer_of(act: LongAct) -> Steer {
    match act {
        LongAct::Toggle => Steer::Toggle,
        LongAct::Turn => Steer::Turn,
        LongAct::Copy => Steer::Copy,
        LongAct::Save => Steer::Save,
        LongAct::Cancel => Steer::Cancel,
    }
}

fn shown_of(progress: Progress) -> LongShown {
    LongShown {
        phase: match progress.phase {
            Phase::Ready => LongPhase::Ready,
            Phase::Scrolling => LongPhase::Scrolling,
            Phase::Paused => LongPhase::Paused,
            Phase::End => LongPhase::End,
            Phase::Fast => LongPhase::Fast,
            Phase::Full => LongPhase::Full,
            Phase::Barred => LongPhase::Barred,
        },
        length: progress.length,
        frames: progress.frames,
        sideways: progress.sideways,
        paused: progress.paused,
        preview: progress.preview.map(|picture| (picture.width, picture.height, picture.rgba.to_vec())),
    }
}

fn cover(frozen: Frozen, native: &[Screen], pointed: Option<&str>, chooses_pointed: bool) -> Option<CoverScreen> {
    let bounds = frozen.display.bounds;
    let matching = native.iter().find(|screen| (screen.area.left, screen.area.top) == (bounds.x, bounds.y));
    let area = match matching {
        Some(screen) => Rect::new(screen.area.left, screen.area.top, screen.area.width(), screen.area.height()),
        None => Rect::new(bounds.x, bounds.y, bounds.width, bounds.height),
    };
    let under_pointer = matching.is_some_and(|screen| pointed == Some(screen.id.as_str()));
    let Grab { width, height, rgba } = frozen.picture;
    let picture = Picture::kept_in(width, height, rgba, |width, height| Grab::blank(width, height).rgba)?;
    let chosen = frozen.chosen.map(cut).or_else(|| (chooses_pointed && under_pointer).then(|| picture.whole()));
    let shot = PickScreen {
        id: frozen.screen,
        picture,
        scale: frozen.display.scale,
        windows: frozen.windows.into_iter().map(window).collect(),
        chosen,
        under_pointer,
    };
    Some(CoverScreen { area, shot })
}

fn spec(open: &contract::Open) -> PickSpec {
    let style = open.style.map(|style| Style {
        color: style.color,
        level: match style.level {
            contract::Level::Thin => Level::Thin,
            contract::Level::Medium => Level::Medium,
            contract::Level::Thick => Level::Thick,
        },
        fill: match style.fill {
            contract::Fill::None => Fill::None,
            contract::Fill::Soft => Fill::Soft,
            contract::Fill::Solid => Fill::Solid,
        },
        boxed: style.boxed,
    });
    let buttons = open.buttons.iter().map(|button| {
        let made = PickButton::new(button.id.clone(), button.icon.clone(), button.name.clone());
        match &button.key {
            Some(key) => made.key(key.clone()),
            None => made,
        }
    });
    PickSpec {
        quick: open.quick,
        windows_only: open.windows_only,
        guides: open.guides,
        hints: open.hints,
        tools: open.tools.iter().copied().map(tool).collect(),
        style: style.unwrap_or_default(),
        buttons: buttons.collect(),
        letters: None,
    }
}

fn styled(style: Style) -> contract::Style {
    contract::Style {
        color: style.color,
        level: match style.level {
            Level::Thin => contract::Level::Thin,
            Level::Medium => contract::Level::Medium,
            Level::Thick => contract::Level::Thick,
        },
        fill: match style.fill {
            Fill::None => contract::Fill::None,
            Fill::Soft => contract::Fill::Soft,
            Fill::Solid => contract::Fill::Solid,
        },
        boxed: style.boxed,
    }
}

fn tool(tool: contract::Tool) -> Tool {
    match tool {
        contract::Tool::Rect => Tool::Rect,
        contract::Tool::Ellipse => Tool::Ellipse,
        contract::Tool::Line => Tool::Line,
        contract::Tool::Arrow => Tool::Arrow,
        contract::Tool::Pen => Tool::Pen,
        contract::Tool::Highlighter => Tool::Highlighter,
        contract::Tool::Text => Tool::Text,
        contract::Tool::Mosaic => Tool::Mosaic,
        contract::Tool::Blur => Tool::Blur,
        contract::Tool::Spotlight => Tool::Spotlight,
        contract::Tool::Magnify => Tool::Magnify,
        contract::Tool::Number => Tool::Number,
    }
}

fn cut(area: Area) -> Cut {
    Cut { x: area.x, y: area.y, width: area.width.max(0) as u32, height: area.height.max(0) as u32 }
}

fn window(found: Found) -> PickWindow {
    PickWindow { id: found.id, bounds: cut(found.bounds), parts: found.parts.into_iter().map(cut).collect() }
}

fn redaction(area: Area) -> Mark {
    Mark::redaction(Span { x: area.x as f32, y: area.y as f32, width: area.width as f32, height: area.height as f32 })
}

fn patch(patch: app_system_all::picking::Patch) -> Patch {
    let area = patch.area;
    Patch { area: Span { x: area.x as f32, y: area.y as f32, width: area.width as f32, height: area.height as f32 }, text: patch.text, size: patch.size as f32 }
}

fn selection(button: Option<String>, picked: &Picked) -> Box<Selection> {
    let area = picked.area;
    let rgba = picked.picture.rgba_in(|width, height| Grab::blank(width, height).rgba);
    Box::new(Selection {
        button,
        screen: picked.screen,
        area: Area { x: area.x, y: area.y, width: area.width as i32, height: area.height as i32 },
        window: picked.window,
        picture: Grab { width: picked.picture.width(), height: picked.picture.height(), rgba },
    })
}

fn heard_of(event: &CoversEvent) -> Heard {
    match event {
        CoversEvent::Picked(PickEvent::Done(picked)) => Heard::Picked(selection(None, picked)),
        CoversEvent::Picked(PickEvent::Button(id, picked)) => Heard::Picked(selection(Some(id.to_string()), picked)),
        CoversEvent::Picked(PickEvent::Color(color)) => Heard::Color(color.to_string()),
        CoversEvent::Picked(PickEvent::Hints(shown)) => Heard::Hints(*shown),
        CoversEvent::Picked(PickEvent::Styled(style)) => Heard::Styled(styled(*style)),
        CoversEvent::Picked(PickEvent::Cancelled) => Heard::Cancelled,
        CoversEvent::NeedsEscape(on) => Heard::NeedsEscape(*on),
        CoversEvent::Closed => Heard::Closed,
    }
}

#[cfg(test)]
mod tests;
