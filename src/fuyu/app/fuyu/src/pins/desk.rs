use std::{
    cell::RefCell,
    collections::BTreeSet,
    path::PathBuf,
    rc::{Rc, Weak},
    sync::Arc,
};

use app_shell_native::{Moment, Point as Native};
use app_shell_ui::{Eyes, Pin, PinChange, PinDeed, PinSpec, PinState, open_pin};
use app_system_base::{Error, Result, flow::PerPlugin};
use futures::StreamExt;
use fuyu_system_capture::{
    pin_window::{Listed, MAX_WINDOWS, PinEvent, Show, Shown, Update},
    screen::Point,
};
use gpui::{App, AsyncApp, Context, Subscription, Window, WindowHandle};

use super::{Inbox, Order, Picture, file};

struct Up {
    plugin: String,
    id: String,
    window: WindowHandle<Pin>,
    keeping: Option<(PathBuf, String)>,
    _heard: Subscription,
}

pub(super) struct Desk {
    up: Vec<Up>,
    hidden: BTreeSet<String>,
    sinks: PerPlugin<PinEvent>,
    eyes: Eyes,
}

pub(super) type Held = Rc<RefCell<Desk>>;

pub fn run(inbox: Inbox, cx: &mut App) {
    let Inbox { mut orders, sinks } = inbox;
    let desk = Desk::held(sinks, Eyes::system());
    cx.spawn(async move |cx| {
        while let Some(order) = orders.next().await {
            hear(&desk, order, cx).await;
        }
    })
    .detach();
}

fn shown(id: &str, state: PinState) -> Shown {
    Shown {
        id: id.to_owned(),
        at: Point {
            x: state.at.x,
            y: state.at.y,
        },
        zoom: state.zoom,
        opacity: state.opacity,
        folded: state.folded,
        scale: state.scale,
    }
}

fn gone(id: &str) -> Error {
    Error::not_found(format!("there is no window {id}"))
}

impl Desk {
    pub(super) fn held(sinks: PerPlugin<PinEvent>, eyes: Eyes) -> Held {
        Rc::new(RefCell::new(Self {
            up: Vec::new(),
            hidden: BTreeSet::new(),
            sinks,
            eyes,
        }))
    }

    fn window(&self, plugin: &str, id: &str) -> Option<WindowHandle<Pin>> {
        self.up
            .iter()
            .find(|up| up.plugin == plugin && up.id == id)
            .map(|up| up.window)
    }

    fn of(&self, plugin: &str) -> Vec<(String, WindowHandle<Pin>)> {
        self.up
            .iter()
            .filter(|up| up.plugin == plugin)
            .map(|up| (up.id.clone(), up.window))
            .collect()
    }

    fn take(&mut self, plugin: &str, id: &str) -> Option<Up> {
        let at = self
            .up
            .iter()
            .position(|up| up.plugin == plugin && up.id == id)?;
        Some(self.up.remove(at))
    }

    fn mine(&mut self, plugin: &str, id: &str) -> Option<&mut Up> {
        self.up
            .iter_mut()
            .find(|up| up.plugin == plugin && up.id == id)
    }
}

fn with<R>(
    window: WindowHandle<Pin>,
    cx: &mut AsyncApp,
    work: impl FnOnce(&mut Pin, &mut Window, &mut Context<Pin>) -> R,
) -> Option<R> {
    window.update(cx, work).ok()
}

fn on<R>(
    desk: &Held,
    plugin: &str,
    id: &str,
    cx: &mut AsyncApp,
    work: impl FnOnce(&mut Pin, &mut Window, &mut Context<Pin>) -> R,
) -> Result<R> {
    let window = desk.borrow().window(plugin, id).ok_or_else(|| gone(id))?;
    with(window, cx, work).ok_or_else(|| gone(id))
}

fn close(desk: &Held, plugin: &str, id: &str, cx: &mut AsyncApp) -> bool {
    let Some(up) = desk.borrow_mut().take(plugin, id) else {
        return false;
    };
    let last = desk.borrow().up.is_empty();
    with(up.window, cx, |pin, window, cx| pin.close(last, window, cx));
    true
}

pub(super) async fn hear(desk: &Held, order: Order, cx: &mut AsyncApp) {
    match order {
        Order::Show {
            plugin,
            request,
            picture,
            answer,
        } => drop(answer.send(show(desk, plugin, request, picture, cx).await)),
        Order::Update {
            plugin,
            request,
            picture,
            answer,
        } => drop(answer.send(update(desk, &plugin, request, picture, cx))),
        Order::Close { plugin, id, answer } => drop(answer.send(Ok(close(desk, &plugin, &id, cx)))),
        Order::Say {
            plugin,
            id,
            text,
            answer,
        } => {
            let _ = on(desk, &plugin, &id, cx, |pin, _, cx| pin.say(text, cx));
            drop(answer.send(Ok(())));
        }
        Order::Hide {
            plugin,
            hidden,
            answer,
        } => {
            let windows = {
                let mut desk = desk.borrow_mut();
                if hidden {
                    desk.hidden.insert(plugin.clone());
                } else {
                    desk.hidden.remove(&plugin);
                }
                desk.of(&plugin)
            };
            for (_, window) in windows {
                with(window, cx, |pin, window, cx| pin.hide(hidden, window, cx));
            }
            drop(answer.send(Ok(())));
        }
        Order::Annotate {
            plugin,
            id,
            to,
            written,
            answer,
        } => {
            let asked = on(desk, &plugin, &id, cx, |pin, window, cx| {
                pin.annotate(window, cx)
            })
            .and_then(|began| {
                if !began {
                    return Err(Error::invalid(
                        "the window is hidden or lets the mouse through",
                    ));
                }
                if let Some(up) = desk.borrow_mut().mine(&plugin, &id) {
                    up.keeping = Some((to, written));
                }
                Ok(())
            });
            drop(answer.send(asked));
        }
        Order::List { plugin, answer } => {
            let (windows, hidden) = {
                let desk = desk.borrow();
                (desk.of(&plugin), desk.hidden.contains(&plugin))
            };
            let pins = windows
                .into_iter()
                .filter_map(|(id, window)| with(window, cx, |pin, _, _| shown(&id, pin.state())))
                .collect();
            drop(answer.send(Ok(Listed { pins, hidden })));
        }
        Order::Release { plugin } => {
            let windows = desk.borrow().of(&plugin);
            for (id, _) in windows {
                close(desk, &plugin, &id, cx);
            }
            desk.borrow_mut().hidden.remove(&plugin);
        }
        Order::ScreensChanged => {
            let windows: Vec<_> = desk.borrow().up.iter().map(|up| up.window).collect();
            for window in windows {
                with(window, cx, |pin, window, cx| {
                    pin.hear(Moment::ScreensChanged, window, cx)
                });
            }
        }
    }
}

async fn show(
    desk: &Held,
    plugin: String,
    request: Show,
    picture: Picture,
    cx: &mut AsyncApp,
) -> Result<Shown> {
    let id = request.id;
    let (before, hidden, eyes) = {
        let desk = desk.borrow();
        let before = desk.window(&plugin, &id);
        if before.is_none() && desk.of(&plugin).len() >= MAX_WINDOWS {
            return Err(Error::busy(format!(
                "there are already {MAX_WINDOWS} windows"
            )));
        }
        (before, desk.hidden.contains(&plugin), desk.eyes.clone())
    };
    let stood = before.and_then(|window| with(window, cx, |pin, _, _| pin.state().at));
    let spec = PinSpec {
        source: Arc::new(file::FileSource(picture.path)),
        natural: picture.natural,
        name: request.name.into(),
        at: request.at.map(|at| Native { x: at.x, y: at.y }).or(stood),
        zoom: request.zoom,
        opacity: request.opacity,
        folded: request.folded,
        focus: request.focus,
        hidden,
        menu: request.menu,
    };
    let opening = cx.update(|cx| open_pin(spec, eyes, cx));
    let window = opening
        .await
        .map_err(|error| Error::failed(format!("the window did not open: {error:#}")))?;
    let pin = window.entity(cx).map_err(|_| gone(&id))?;
    let heard = {
        let (desk, plugin, id) = (Rc::downgrade(desk), plugin.clone(), id.clone());
        cx.update(|cx| {
            cx.subscribe(&pin, move |_, deed: &PinDeed, cx| {
                done(&desk, &plugin, &id, deed, cx)
            })
        })
    };
    let up = Up {
        plugin: plugin.clone(),
        id: id.clone(),
        window,
        keeping: None,
        _heard: heard,
    };
    let old = {
        let mut desk = desk.borrow_mut();
        match desk
            .up
            .iter()
            .position(|held| held.plugin == plugin && held.id == id)
        {
            Some(at) => Some(std::mem::replace(&mut desk.up[at], up)),
            None => {
                desk.up.push(up);
                None
            }
        }
    };
    if let Some(old) = old {
        with(old.window, cx, |pin, window, cx| {
            pin.close(false, window, cx)
        });
    }
    on(desk, &plugin, &id, cx, |pin, _, _| shown(&id, pin.state()))
}

fn update(
    desk: &Held,
    plugin: &str,
    request: Update,
    picture: Option<Picture>,
    cx: &mut AsyncApp,
) -> Result<Shown> {
    let change = PinChange {
        zoom: request.zoom,
        opacity: request.opacity,
        folded: request.folded,
        click_through: request.click_through,
        menu: request.menu,
    };
    let id = request.id;
    on(desk, plugin, &id, cx, |pin, window, cx| {
        if let Some(picture) = picture {
            pin.swap(
                Arc::new(file::FileSource(picture.path)),
                picture.natural,
                window,
                cx,
            );
        }
        pin.set(change, window, cx);
        shown(&id, pin.state())
    })
}

fn done(desk: &Weak<RefCell<Desk>>, plugin: &str, id: &str, deed: &PinDeed, cx: &mut App) {
    let Some(desk) = desk.upgrade() else { return };
    let sinks = desk.borrow().sinks.clone();
    let told = |event: PinEvent| {
        if !sinks.send(plugin, &event) {
            log::debug!("{plugin} did not hear what happened to its window {id}");
        }
    };
    match deed {
        PinDeed::Changed(state) => told(PinEvent::Changed(shown(id, *state))),
        PinDeed::Chosen(entry) => told(PinEvent::Chosen {
            id: id.to_owned(),
            entry: entry.clone(),
        }),
        PinDeed::Annotated(picture) => {
            let Some((to, written)) = desk
                .borrow_mut()
                .mine(plugin, id)
                .and_then(|up| up.keeping.take())
            else {
                return;
            };
            let (picture, plugin, id) = (picture.clone(), plugin.to_owned(), id.to_owned());
            cx.background_executor()
                .spawn(async move {
                    match file::write(&to, &picture) {
                        Ok(()) => {
                            let _ = sinks.send(&plugin, &PinEvent::Annotated { id, path: written });
                        }
                        Err(error) => {
                            log::warn!("the marked up picture of {plugin} was not saved: {error}")
                        }
                    }
                })
                .detach();
        }
        PinDeed::Closed => {
            let Some(up) = desk.borrow_mut().take(plugin, id) else {
                return;
            };
            let last = desk.borrow().up.is_empty();
            told(PinEvent::Closed { id: id.to_owned() });
            cx.defer(move |cx| {
                drop(
                    up.window
                        .update(cx, |pin, window, cx| pin.close(last, window, cx)),
                )
            });
        }
    }
}
