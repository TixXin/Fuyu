use std::{cell::RefCell, rc::{Rc, Weak}, sync::Arc};

use app_kernel::{Kernel, Listening};
use app_shell_ui::Popup;
use fuyu_api::{Failure, Signal, SignalKind};
use fuyu_system_capture::screen::ScreenV1;
use futures::{FutureExt, StreamExt, channel::mpsc, future::Fuse};
use gpui::{Context, Task};

use sample::{Sample, Samples, Selection};
use super::{Declaration, Inside, selected};

mod sample;

#[cfg(test)]
mod tests;

pub(in super::super) struct Dock {
    pub(in super::super) declared: Declaration,
    reading: RefCell<Rc<()>>,
    samples: Samples,
    watch: RefCell<Option<Watch>>,
}

struct Watch {
    current: Option<Selection>,
    _live: Rc<()>,
    _screens: Option<Listening>,
    _power: Option<Listening>,
    _events: Task<()>,
}

pub(in super::super) struct Target {
    display: Option<String>,
    read: Option<Sample>,
}

enum Event {
    Changed,
    Wake(u64),
    Resumed(Sample),
}

pub(super) struct PendingRead {
    pub(super) declared: Declaration,
    pending: Weak<()>,
    samples: Samples,
}

impl PendingRead {
    pub(super) fn active(&self) -> bool {
        self.pending.upgrade().is_some()
    }

    pub(super) async fn target(&self, kernel: &Kernel, plugin: &str) -> Result<Target, Failure> {
        let display = self.declared.resolve(kernel, plugin).await?;
        let read = if display.is_some() && self.active() {
            Some(Sample::read(kernel, self.samples.begin()).await)
        } else {
            None
        };
        Ok(Target { display, read })
    }
}

impl Dock {
    pub(in super::super) fn new(declared: Declaration) -> Self {
        Self { declared, reading: RefCell::default(), samples: Samples::default(), watch: RefCell::default() }
    }

    pub(super) fn waiting(&self) -> bool {
        self.declared.dynamic() || self.declared.window.display.is_some()
    }

    pub(super) fn next_read(&self) -> PendingRead {
        let ticket = Rc::new(());
        let pending = Rc::downgrade(&ticket);
        self.reading.replace(ticket);
        PendingRead { declared: self.declared.clone(), pending, samples: self.samples.clone() }
    }

    pub(in super::super) fn stop(&self) {
        self.reading.take();
        self.watch.take();
    }

    pub(super) fn start(&self, kernel: Arc<Kernel>, host: &Rc<Inside>, cx: &mut Context<Popup>) {
        self.listen(Arc::clone(&kernel), host, cx);
        if !self.waiting() {
            return;
        }
        let plugin = host.at.plugin.clone();
        let pending = self.next_read();
        let weak = Rc::downgrade(host);
        let task = cx.spawn(async move |popup, cx| {
            let target = pending.target(&kernel, &plugin).await;
            let Some(host) = weak.upgrade().filter(|_| pending.active()) else { return };
            let Some(dock) = &host.edge else { return };
            cx.update(|cx| {
                let Some(bridge) = host.callback(cx) else { return };
                if !pending.declared.current(&kernel, &plugin) {
                    bridge.remove_window(&host.at, cx);
                    return;
                }
                if !pending.declared.dynamic() && !host.confirm_popup(&bridge, cx) {
                    return;
                }
                match target {
                    Ok(target) => drop(popup.update(cx, |popup, cx| dock.apply(target, popup, cx))),
                    Err(error) => host.reject(&bridge, error, cx),
                }
            });
        });
        cx.on_release(move |_, _| drop(task)).detach();
    }

    pub(super) fn apply(&self, target: Target, popup: &mut Popup, cx: &mut Context<Popup>) {
        if let Some(read) = target.read {
            self.samples.finish(read);
        }
        self.place(target.display, popup, cx);
    }

    fn place(&self, display: Option<String>, popup: &mut Popup, cx: &mut Context<Popup>) {
        let next = self.samples.select(display);
        let area = next.area;
        let same = {
            let mut watch = self.watch.borrow_mut();
            let Some(watch) = watch.as_mut() else { return };
            if watch.current.as_ref() == Some(&next) {
                return;
            }
            let same = watch.current.as_ref().is_some_and(|old| old.display == next.display);
            watch.current = Some(next);
            same
        };
        if same {
            popup.edge_screen(area, cx);
        } else {
            popup.retarget_edge(area, cx);
        }
    }

    fn listen(&self, kernel: Arc<Kernel>, host: &Rc<Inside>, cx: &mut Context<Popup>) {
        let (send, mut events) = mpsc::unbounded();
        let changed = send.clone();
        let samples = self.samples.clone();
        let screens = kernel.listen(ScreenV1::displays(), &(), move |all| {
            samples.changed(all);
            _ = changed.unbounded_send(Event::Changed);
        }).inspect_err(|_| log::warn!("cannot watch displays for edge windows")).ok();
        let wake = Signal::<(), ()>::new("power/v1", "wake", SignalKind::Event);
        let samples = self.samples.clone();
        let power = kernel.listen(wake, &(), move |()| {
            _ = send.unbounded_send(Event::Wake(samples.begin()));
        }).inspect_err(|_| log::warn!("cannot watch resume for edge windows")).ok();
        let live = Rc::new(());
        let active = Rc::downgrade(&live);
        let weak = Rc::downgrade(host);
        let task = cx.spawn(async move |popup, cx| {
            let mut resume = Fuse::terminated();
            loop {
                let event = futures::select_biased! {
                    next = events.next().fuse() => match next {
                        Some(event) => event,
                        None => break,
                    },
                    read = resume => Event::Resumed(read),
                };
                let Some(host) = weak.upgrade().filter(|_| active.upgrade().is_some()) else { break };
                let Some(dock) = &host.edge else { break };
                if !dock.declared.current(&kernel, &host.at.plugin) || host.bridge().is_none() {
                    continue;
                }
                let current = dock.watch.borrow().as_ref().and_then(|watch| watch.current.clone());
                let primary = current.as_ref().is_some_and(|selection| selection.display.is_none());
                match event {
                    Event::Changed => {}
                    Event::Wake(number) => {
                        if !primary || Rc::weak_count(&dock.reading.borrow()) > 0 {
                            resume = Box::pin(Sample::read(&kernel, number)).fuse();
                        }
                        if primary && popup.update(cx, |popup, cx| popup.edge_screen(None, cx)).is_err() {
                            break;
                        }
                        continue;
                    }
                    Event::Resumed(read) => {
                        dock.samples.finish(read);
                        if primary {
                            continue;
                        }
                    }
                }
                let Some(current) = current else { continue };
                if popup.update(cx, |popup, cx| dock.place(current.display, popup, cx)).is_err() {
                    break;
                }
            }
        });
        let current = (!self.waiting()).then(|| self.samples.select(None));
        self.watch.replace(Some(Watch { current, _live: live, _screens: screens, _power: power, _events: task }));
    }
}
