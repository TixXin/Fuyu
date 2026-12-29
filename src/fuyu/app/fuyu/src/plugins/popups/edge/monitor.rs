use std::{cell::RefCell, rc::{Rc, Weak}, sync::Arc};

use app_kernel::{Kernel, Listening};
use app_shell_core::place::Rect;
use app_shell_ui::Popup;
use fuyu_api::{Caller, Failure, Signal, SignalKind};
use fuyu_system_capture::screen::ScreenV1;
use futures::{StreamExt, channel::mpsc};
use gpui::{Context, Task};

use super::{Declaration, Inside, selected};

#[cfg(test)]
mod tests;

pub(in super::super) struct Dock {
    pub(in super::super) declared: Declaration,
    reading: RefCell<Rc<()>>,
    watch: RefCell<Option<Watch>>,
}

struct Watch {
    display: Option<String>,
    _live: Rc<()>,
    _screens: Option<Listening>,
    _power: Option<Listening>,
    _events: Task<()>,
}

pub(in super::super) struct Target {
    display: Option<String>,
    area: Option<Rect>,
}

async fn locate(kernel: &Kernel, id: &str) -> Option<Rect> {
    let all = kernel.service::<ScreenV1>().displays(Caller::new(), ()).await.ok()?;
    selected(&all, id)
}

impl Declaration {
    pub(super) async fn target(&self, kernel: &Kernel, plugin: &str) -> Result<Target, Failure> {
        let display = self.resolve(kernel, plugin).await?;
        let area = match &display {
            Some(id) => locate(kernel, id).await,
            None => None,
        };
        Ok(Target { display, area })
    }
}

impl Dock {
    pub(in super::super) fn new(declared: Declaration) -> Self {
        Self { declared, reading: RefCell::default(), watch: RefCell::default() }
    }

    pub(super) fn waiting(&self) -> bool {
        self.declared.dynamic() || self.declared.window.display.is_some()
    }

    pub(super) fn next_read(&self) -> Weak<()> {
        let ticket = Rc::new(());
        let pending = Rc::downgrade(&ticket);
        self.reading.replace(ticket);
        pending
    }

    pub(in super::super) fn stop(&self) {
        self.reading.take();
        self.watch.take();
    }

    pub(super) fn start(&self, kernel: Arc<Kernel>, host: &Rc<Inside>, cx: &mut Context<Popup>) {
        if !self.waiting() {
            self.listen(kernel, host, None, cx);
            return;
        }
        let declared = self.declared.clone();
        let plugin = host.at.plugin.clone();
        let pending = self.next_read();
        let weak = Rc::downgrade(host);
        let task = cx.spawn(async move |popup, cx| {
            let target = declared.target(&kernel, &plugin).await;
            let Some(host) = weak.upgrade().filter(|_| pending.upgrade().is_some()) else { return };
            let Some(dock) = &host.edge else { return };
            cx.update(|cx| {
                let Some(bridge) = host.callback(cx) else { return };
                if !declared.current(&kernel, &plugin) {
                    bridge.remove_window(&host.at, cx);
                    return;
                }
                if !declared.dynamic() && !host.confirm_popup(&bridge, cx) {
                    return;
                }
                match target {
                    Ok(target) => drop(popup.update(cx, |popup, cx| dock.apply(kernel, &host, target, popup, cx))),
                    Err(error) => host.reject(&bridge, error, cx),
                }
            });
        });
        cx.on_release(move |_, _| drop(task)).detach();
    }

    pub(super) fn apply(
        &self, kernel: Arc<Kernel>, host: &Rc<Inside>, target: Target, popup: &mut Popup, cx: &mut Context<Popup>,
    ) {
        if self.watch.borrow().as_ref().is_some_and(|watch| watch.display == target.display) {
            if target.display.is_some() {
                popup.edge_screen(target.area, cx);
            }
            return;
        }
        self.listen(kernel, host, target.display, cx);
        popup.retarget_edge(target.area, cx);
    }

    fn listen(&self, kernel: Arc<Kernel>, host: &Rc<Inside>, display: Option<String>, cx: &mut Context<Popup>) {
        self.watch.take();
        let (send, mut events) = mpsc::unbounded();
        let changed = send.clone();
        let screens = kernel.listen(ScreenV1::displays(), &(), move |all| {
            _ = changed.unbounded_send(Some(all));
        }).inspect_err(|_| log::warn!("cannot watch displays for edge windows")).ok();
        let wake = Signal::<(), ()>::new("power/v1", "wake", SignalKind::Event);
        let power = kernel.listen(wake, &(), move |()| {
            _ = send.unbounded_send(None);
        }).inspect_err(|_| log::warn!("cannot watch resume for edge windows")).ok();
        let live = Rc::new(());
        let active = Rc::downgrade(&live);
        let weak = Rc::downgrade(host);
        let id = display.clone();
        let task = cx.spawn(async move |popup, cx| {
            while let Some(event) = events.next().await {
                let area = match (&id, event) {
                    (Some(id), Some(all)) => selected(&all, id),
                    (Some(id), None) => locate(&kernel, id).await,
                    (None, _) => None,
                };
                let Some(host) = weak.upgrade().filter(|_| active.upgrade().is_some()) else { break };
                let Some(dock) = &host.edge else { break };
                if !dock.declared.current(&kernel, &host.at.plugin) || host.bridge().is_none() {
                    continue;
                }
                if popup.update(cx, |popup, cx| popup.edge_screen(area, cx)).is_err() {
                    break;
                }
            }
        });
        self.watch.replace(Some(Watch { display, _live: live, _screens: screens, _power: power, _events: task }));
    }
}
