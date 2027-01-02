use std::collections::BTreeSet;

use app_kernel::{Plugin, Status};
use app_shell_core::taskbar::{Slots, Target};
use app_shell_native::{Pixels, Screen, keeps_out_of_pictures, screens};
use fuyu_api::{Frame, Point};
use fuyu_contracts_island::{TaskbarScreens, TaskbarWindow, WindowKind};
use fuyu_system_capture::screen::{Display, ScreenV1};
use futures::future::{Either, select};
use gpui::Context;

use super::{
    AnyElement, AnyWindowHandle, App, AppContext, Arc, At, Bridge, Cell, Entity, Failure, Inside,
    Kernel, Native, Rc, Rect, RefCell, State, StreamExt, Strip, StripHost, StripSpec, Task,
    UpdateWindow, Window, WindowInfo, missing, mpsc,
};
use super::super::refresh::Request;

const MAX_DISMISSED: usize = 256;
const MAX_DISMISSED_KEY_BYTES: usize = 256;

fn clean_dismissed(set: BTreeSet<String>) -> BTreeSet<String> {
    set.into_iter()
        .filter(|key| !key.is_empty() && key.len() <= MAX_DISMISSED_KEY_BYTES && key.contains('#'))
        .take(MAX_DISMISSED)
        .collect()
}

pub(super) fn refusal(state: State, supported: bool) -> Failure {
    if state == State::Upright || (state == State::NoBar && !supported) {
        super::unsupported()
    } else if state == State::NoBar {
        Failure::new(Failure::NOT_FOUND, "taskbar display not found")
    } else {
        super::busy()
    }
}

#[derive(Default)]
struct Monitor {
    requested: String,
    device: Option<String>,
}

impl Monitor {
    fn locate(&mut self, id: &str, displays: &[Display], native: &[Screen]) -> Option<Rect> {
        if self.requested != id {
            self.requested = id.to_owned();
            self.device = None;
        }
        if let Some(device) = &self.device {
            let area = native
                .iter()
                .find(|screen| screen.id.eq_ignore_ascii_case(device))?
                .area;
            return Some(Rect::new(area.left, area.top, area.width(), area.height()));
        }
        let bounds = displays
            .iter()
            .find(|d| d.id.eq_ignore_ascii_case(id))?
            .bounds;
        let area = Pixels::new(bounds.x, bounds.y, bounds.width, bounds.height);
        self.device = native
            .iter()
            .find(|screen| screen.area == area && !screen.id.eq_ignore_ascii_case(id))
            .map(|screen| screen.id.clone());
        Some(Rect::new(bounds.x, bounds.y, bounds.width, bounds.height))
    }
}

struct Host {
    inside: Rc<Inside>,
    kernel: Arc<Kernel>,
    declared: TaskbarWindow,
    owner: String,
    slots: Rc<RefCell<Slots>>,
    monitor: Rc<RefCell<Monitor>>,
    frame: Cell<Option<Frame>>,
}

fn resolve_declared(
    declared: &TaskbarWindow,
    kernel: &Kernel,
    plugin: &str,
) -> Result<TaskbarScreens, Failure> {
    let Some(key) = &declared.screen_setting else {
        return Ok(declared.screens.clone());
    };
    let settings = kernel
        .settings(plugin)
        .map_err(|_| Failure::new(Failure::NOT_READY, "could not read the taskbar screen setting"))?;
    declared.resolve_screens(settings.get(key))
}

fn initial_target(screens: &TaskbarScreens) -> Target {
    match screens {
        TaskbarScreens::All => Target::All,
        _ => Target::Primary,
    }
}

pub(super) fn create(
    bridge: &Bridge,
    declared: TaskbarWindow,
    inside: Rc<Inside>,
    cx: &mut App,
) -> Result<Entity<Strip>, Failure> {
    let (spec, private) = {
        let info = inside.info.borrow();
        (
            StripSpec {
                name: info.title.clone().into(),
                width: f64::from(info.bounds.width),
                target: initial_target(&declared.screens),
            },
            info.hide_from_capture,
        )
    };
    if private && !keeps_out_of_pictures() {
        return Err(super::unsupported());
    }
    let owner = inside.at.name();
    let host = Rc::new(Host {
        kernel: bridge.kernel().ok_or_else(missing)?,
        inside,
        declared,
        owner,
        slots: Rc::clone(&bridge.places.taskbar_slots),
        monitor: Rc::default(),
        frame: Cell::default(),
    });
    #[cfg(test)]
    let custom_eyes = bridge.places.taskbar_eyes.borrow().clone();
    Ok(cx.new(|cx| {
        #[cfg(test)]
        let mut strip = match custom_eyes {
            Some(eyes) => Strip::seeing(eyes, spec, host, cx),
            None => Strip::new(spec, host, cx),
        };
        #[cfg(not(test))]
        let mut strip = Strip::new(spec, host, cx);
        strip.hide_from_capture(private);
        strip
    }))
}

pub(super) fn update(
    strip: &mut Strip,
    next: &WindowInfo,
    request: &UpdateWindow,
    cx: &mut Context<Strip>,
) {
    if request.title.is_none() && request.bounds.is_none() {
        if request.visible.is_none() && request.hide_from_capture.is_none() {
            strip.refresh_screen(cx);
        }
        return;
    }
    let mut spec = strip.spec().clone();
    spec.name = next.title.clone().into();
    if let Some(bounds) = request.bounds {
        spec.width = f64::from(bounds.width);
    }
    strip.set_spec(spec, cx);
}

impl Bridge {
    pub fn keeps_taskbar_dismissed(
        &self,
        dismissed: BTreeSet<String>,
        keep: impl Fn(BTreeSet<String>, &mut App) + 'static,
    ) {
        *self.places.taskbar_dismissed.borrow_mut() = clean_dismissed(dismissed);
        *self.places.keep_dismissed.borrow_mut() = Some(Rc::new(keep));
    }

    pub(super) fn dismiss_taskbar(&self, at: &At, cx: &mut App) {
        let key = at.name();
        if key.is_empty() || key.len() > MAX_DISMISSED_KEY_BYTES || !key.contains('#') {
            return;
        }
        let changed = {
            let mut set = self.places.taskbar_dismissed.borrow_mut();
            if set.contains(&key) {
                false
            } else {
                while set.len() >= MAX_DISMISSED {
                    set.pop_first();
                }
                set.insert(key)
            }
        };
        if changed {
            self.save_taskbar_dismissed(cx);
        }
    }

    pub(super) fn undismiss_taskbar(&self, at: &At, cx: &mut App) {
        let key = at.name();
        if self.places.taskbar_dismissed.borrow_mut().remove(&key) {
            self.save_taskbar_dismissed(cx);
        }
    }

    fn save_taskbar_dismissed(&self, cx: &mut App) {
        self.places.dismissed_dirty.set(true);
        let latest = self.places.taskbar_dismissed.borrow().clone();
        let keep = self.places.keep_dismissed.borrow().clone();
        if let Some(keep) = keep {
            keep(latest, cx);
        }
    }

    pub(super) fn is_declared_taskbar(&self, at: &At) -> bool {
        let Some(kernel) = self.kernel() else { return false };
        let plugins = kernel.plugins();
        let Some(owner) = plugins.iter().find(|plugin| plugin.id == at.plugin) else {
            return false;
        };
        let Some(manifest) = &owner.manifest else { return false };
        let Some(id) = at.surface.id.split('#').next() else { return false };
        manifest
            .points
            .iter()
            .find(|point| point.kind == Point::Window && point.id == id)
            .is_some_and(|point| WindowKind::of(point) == Some(WindowKind::Taskbar))
    }

    pub(super) fn taskbar_supported(&self) -> bool {
        #[cfg(test)]
        if let Some(supported) = self.places.taskbar_supported.get() {
            return supported;
        }
        cfg!(windows)
    }

    pub(super) fn conflicts_with_existing(&self, at: &At, declared: &TaskbarWindow) -> bool {
        if declared.screen_setting.is_some() {
            return false;
        }
        self.popups.borrow().iter().any(|(key, held)| {
            if key == at || !matches!(held.native, Native::Strip(_)) {
                return false;
            }
            let Some(other) = &held.host.taskbar else { return false };
            if other.screen_setting.is_some() {
                return false;
            }
            match (&declared.screens, &other.screens) {
                (TaskbarScreens::Primary, TaskbarScreens::Primary) => true,
                (TaskbarScreens::Display(a), TaskbarScreens::Display(b)) => a.eq_ignore_ascii_case(b),
                (TaskbarScreens::Primary | TaskbarScreens::All, TaskbarScreens::All) => {
                    !held.host.hidden.get() && held.host.ready.get()
                }
                _ => false,
            }
        })
    }

    pub(super) fn sync_auto_taskbars(&self, plugins: &[Plugin], cx: &mut App) {
        if !self.taskbar_supported() {
            return;
        }
        let active_plugins: BTreeSet<&str> = plugins
            .iter()
            .filter(|plugin| matches!(plugin.status, Status::Idle | Status::Running))
            .map(|plugin| plugin.id.as_ref())
            .collect();
        self.places.taskbar_auto_tried.borrow_mut().retain(|key| {
            key.split_once('#')
                .is_some_and(|(plugin, _)| active_plugins.contains(plugin))
        });
        for plugin in plugins {
            if !matches!(plugin.status, Status::Idle | Status::Running) {
                continue;
            }
            let Some(manifest) = &plugin.manifest else { continue };
            for point in &manifest.points {
                let Ok(Some(declared)) = TaskbarWindow::of(point) else { continue };
                if !declared.auto_open {
                    continue;
                }
                let at = At::new(&plugin.id, Point::Window, &point.id);
                let key = at.name();
                if self.popups.borrow().contains_key(&at)
                    || self.places.taskbar_dismissed.borrow().contains(&key)
                    || !self.chosen(&at)
                {
                    continue;
                }
                if !self.places.taskbar_auto_tried.borrow_mut().insert(key) {
                    continue;
                }
                if let Ok(mut checked) = self.check_window(at, None, cx) {
                    checked.auto_opened = true;
                    if let Err(error) = self.show_checked(checked, None, false, None, None, cx) {
                        log::debug!("plugins: skipped auto-open taskbar {}: {error}", point.id);
                    }
                }
            }
        }
    }

    pub(super) fn taskbar_screens_changed(&self, cx: &mut App) {
        self.places.taskbar_auto_tried.borrow_mut().clear();
        if let Some(kernel) = self.kernel() {
            self.sync_auto_taskbars(&kernel.plugins(), cx);
        }
    }

    pub(super) fn notify_other_strips(&self, cx: &mut App) {
        self.places.taskbar_auto_tried.borrow_mut().clear();
        let strips: Vec<_> = self
            .popups
            .borrow()
            .values()
            .filter_map(|held| match &held.native {
                Native::Strip(strip) => Some(strip.clone()),
                Native::Popup(_) | Native::Page(_) => None,
            })
            .collect();
        for strip in strips {
            strip.update(cx, |strip, cx| strip.resit(cx));
        }
    }

    pub(super) fn strip_windows(&self, at: &At, cx: &App) -> Vec<AnyWindowHandle> {
        match self.popups.borrow().get(at).map(|held| &held.native) {
            Some(Native::Strip(strip)) => strip.read(cx).windows(),
            _ => Vec::new(),
        }
    }

    pub(in super::super) fn taskbar_dark(&self, at: &At, cx: &App) -> Option<bool> {
        match &self.popups.borrow().get(at)?.native {
            Native::Strip(strip) => Some(strip.read(cx).dark()),
            Native::Popup(_) | Native::Page(_) => None,
        }
    }
}

impl StripHost for Host {
    fn content(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        StripHost::content(&*self.inside, window, cx)
    }

    fn claim(&self, screens: &[Rect]) -> Vec<Rect> {
        self.slots.borrow_mut().claim(&self.owner, screens)
    }

    fn release_slots(&self) {
        self.slots.borrow_mut().release(&self.owner);
    }

    fn follow_screen(&self, cx: &mut Context<Strip>) -> Option<Task<()>> {
        if self.declared.screen_setting.is_none()
            && !matches!(self.declared.screens, TaskbarScreens::Display(_))
        {
            return None;
        }
        let kernel = Arc::clone(&self.kernel);
        let declared = self.declared.clone();
        let inside = Rc::clone(&self.inside);
        let monitor = Rc::clone(&self.monitor);
        Some(cx.spawn(async move |strip, cx| {
            let reader = Arc::clone(&kernel);
            let plugin = Arc::clone(&inside.at.plugin);
            let choice = cx
                .background_spawn(async move { resolve_declared(&declared, &reader, &plugin) })
                .await;
            let id = match choice {
                Ok(TaskbarScreens::Display(id)) => id,
                Ok(TaskbarScreens::All) => {
                    monitor.take();
                    drop(strip.update(cx, |strip, cx| strip.select_target(Target::All, cx)));
                    return;
                }
                Ok(_) => {
                    monitor.take();
                    drop(strip.update(cx, |strip, cx| strip.select_target(Target::Primary, cx)));
                    return;
                }
                Err(error) => return cx.update(|cx| inside.fail(error, cx)),
            };
            let (send, mut events) = mpsc::unbounded();
            let _watch = match kernel.listen(ScreenV1::displays(), &(), move |list| {
                _ = send.unbounded_send(list.displays);
            }) {
                Ok(watch) => watch,
                Err(error) => return cx.update(|cx| inside.fail(error, cx)),
            };
            let timeout = cx
                .background_executor()
                .timer(std::time::Duration::from_secs(3));
            let mut displays = match select(events.next(), timeout).await {
                Either::Left((Some(displays), _)) => displays,
                _ => {
                    return cx.update(|cx| {
                        inside.fail(
                            Failure::new(Failure::NOT_READY, "no display list from screen/v1"),
                            cx,
                        )
                    });
                }
            };
            loop {
                let native = cx.background_spawn(async { screens() }).await;
                let target = match monitor.borrow_mut().locate(&id, &displays, &native) {
                    Some(rect) => Target::Screen(rect),
                    None => Target::Missing,
                };
                if strip
                    .update(cx, |strip, cx| strip.select_target(target, cx))
                    .is_err()
                {
                    return;
                }
                let Some(next) = events.next().await else { return };
                displays = next;
            }
        }))
    }

    fn placed(&self, state: State, shown: Option<(AnyWindowHandle, Rect)>, cx: &mut App) {
        let host = &self.inside;
        let Some((window, rect)) = shown.filter(|_| !host.hidden.get()) else {
            self.frame.set(None);
            if !host.auto_opened.get() && matches!(state, State::BarHidden | State::Covered) {
                host.ready.set(true);
            }
            return StripHost::placed(&**host, state, None, cx);
        };
        let Some(bridge) = host.bridge() else { return };
        let at = &host.at;
        let Some(dark) = bridge.taskbar_dark(at, cx) else { return };
        let frame = Frame::new(rect.width as u32, rect.height as u32, dark);
        let changed = host.window.get() != Some(window);
        host.frame(&bridge, rect, false, cx);
        host.seen(&bridge, Some(window), cx);
        if self.frame.replace(Some(frame)) != Some(frame) || changed {
            bridge
                .rooms
                .borrow_mut()
                .insert(at.clone(), (frame.width, frame.height));
            let request = Request {
                frame,
                escaped: bridge.escaped(at),
                widget: None,
                retry: false,
            };
            bridge.request(at.clone(), request, cx);
        }
        for one in bridge.strip_windows(at, cx) {
            drop(one.update(cx, |_, window, _| window.refresh()));
        }
    }

    fn failed(&self, cx: &mut App) {
        StripHost::failed(&*self.inside, cx);
    }
}

#[cfg(test)]
#[path = "taskbar/tests.rs"]
mod tests;
