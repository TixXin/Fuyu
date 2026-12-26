use std::rc::Rc;

use app_kernel::{Plugin, Status};
use app_shell_ui::{Popup, Stays};
use fuyu_api::{Failure, Point, PointEntry};
use fuyu_contracts_island::{EdgeWindow, UpdateWindow, WindowKind};
use gpui::App;

use super::{At, Bridge, Held, Inside, Native, busy, menu_anchor, missing};

pub(super) struct Checked {
    pub(super) at: At,
    pub(super) point: PointEntry,
    pub(super) edge: Option<EdgeWindow>,
    pub(super) existing: Option<Held>,
    replaced_hidden: bool,
}

fn point<'a>(owner: Option<&'a Plugin>, at: &At) -> Result<&'a PointEntry, Failure> {
    let owner = owner.ok_or_else(missing)?;
    if matches!(owner.status, Status::Off { .. } | Status::NotNeeded | Status::Broken { .. }) {
        return Err(missing());
    }
    let manifest = owner.manifest.as_ref().ok_or_else(missing)?;
    let id = at.surface.id.split('#').next().ok_or_else(missing)?;
    let point = manifest.points.iter().find(|point| point.kind == Point::Window && point.id == id).ok_or_else(missing)?;
    if WindowKind::of(point) == Some(WindowKind::Taskbar)
        && manifest.points.iter().find(|one| WindowKind::of(one) == Some(WindowKind::Taskbar)).is_some_and(|one| one.id != id)
    {
        return Err(busy());
    }
    Ok(point)
}

type Declaration<'a> = Result<(&'a PointEntry, Option<EdgeWindow>), Failure>;

fn declaration<'a>(owner: Option<&'a Plugin>, at: &At) -> Declaration<'a> {
    let point = point(owner, at)?;
    let mut edge = EdgeWindow::of(point)?;
    if let Some(bar) = &mut edge && bar.display.as_deref() == Some("primary") {
        bar.display = None;
    }
    Ok((point, edge))
}

fn changing(owner: &Plugin) -> bool {
    matches!(owner.status, Status::Starting | Status::Waiting { .. } | Status::Updating)
}

fn reopen() -> Failure {
    Failure::new(Failure::NOT_FOUND, concat!(
        "找不到窗口。请在用户操作时用原实例名重新打开。 / ",
        "Window not found. On a user action, call open_instance (Rust) or open_window (Node) with the same instance."
    ))
}

pub(super) fn closed() -> Failure {
    Failure::new(Failure::CANCELLED, "window closed")
}

impl Inside {
    fn matches(&self, declared: &Declaration<'_>) -> bool {
        declared.as_ref().is_ok_and(|(_, edge)| *edge == self.edge)
    }

    fn stale(&self, plugins: &[Plugin]) -> bool {
        let owner = plugins.iter().find(|plugin| plugin.id == self.at.plugin);
        !owner.is_some_and(changing) && !self.matches(&declaration(owner, &self.at))
    }

    pub(super) fn confirm_popup(&self, bridge: &Bridge, cx: &mut App) -> bool {
        if bridge.kernel().is_some_and(|kernel| self.stale(&kernel.plugins())) {
            bridge.remove_window(&self.at, cx);
            return false;
        }
        true
    }
}

impl Bridge {
    pub fn sync_windows(&self, cx: &mut App) {
        let Some(kernel) = self.kernel() else { return };
        self.set_taskbar(self.places.taskbar.take(), cx);
        if self.popups.borrow().is_empty() {
            return;
        }
        self.sync_declarations(&kernel.plugins(), cx);
    }

    fn sync_declarations(&self, plugins: &[Plugin], cx: &mut App) {
        let stale: Vec<_> = self.popups.borrow().values()
            .filter(|held| held.host.stale(plugins))
            .map(|held| held.host.at.clone())
            .collect();
        for at in stale {
            self.remove_window(&at, cx);
        }
    }

    pub(super) fn check_declared(&self, at: &At) -> Result<(), Failure> {
        let plugins = self.kernel().ok_or_else(missing)?.plugins();
        point(plugins.iter().find(|plugin| plugin.id == at.plugin), at).map(|_| ())
    }

    pub(super) fn check_window(
        &self, at: At, menu: Option<&menu_anchor::Click<'_>>, cx: &mut App,
    ) -> Result<Checked, Failure> {
        let plugins = self.kernel().ok_or_else(missing)?.plugins();
        let owner = plugins.iter().find(|plugin| plugin.id == at.plugin);
        if let Some(click) = menu {
            click.check(owner.ok_or_else(missing)?)?;
        }
        self.reconcile_window(at, owner, cx)
    }

    fn reconcile_window(&self, at: At, owner: Option<&Plugin>, cx: &mut App) -> Result<Checked, Failure> {
        let declared = declaration(owner, &at);
        let mut existing = self.popups.borrow().get(&at).cloned();
        let mut replaced_hidden = false;
        if let Some(held) = &existing && !held.host.matches(&declared) {
            if owner.is_some_and(changing) {
                return Err(Failure::new(Failure::NOT_READY, "插件还没准备好，请稍后再试 / Plugin not ready. Try again shortly."));
            }
            replaced_hidden = held.host.hidden.get();
            self.remove_window(&at, cx);
            existing = None;
        }
        let (point, edge) = declared?;
        Ok(Checked { at, point: point.clone(), edge, existing, replaced_hidden })
    }

    pub(super) fn restore_replaced(
        &self, checked: Checked, request: &UpdateWindow, by_user: bool, cx: &mut App,
    ) -> Result<Option<Rc<Inside>>, Failure> {
        if request.visible != Some(true) {
            return Err(missing());
        }
        if !checked.replaced_hidden {
            return Err(reopen());
        }
        self.show_checked(checked, None, false, None, Some((request, by_user)), cx).map(Some)
    }

    pub(super) fn remove_window(&self, at: &At, cx: &mut App) {
        let Some(held) = self.popups.borrow_mut().remove(at) else { return };
        self.close_previews(at, cx);
        let host = held.host;
        if let Native::Popup(popup) = held.native {
            if host.stays == Stays::UntilClosedWhereItWasPut && popup.read(cx).is_open()
                && let Some(frame) = popup.read(cx).frame_on_screen()
            {
                self.put_down(at, Some((frame.left, frame.top)), cx);
            }
            popup.update(cx, Popup::close);
        }
        self.hold_parent(&host, cx);
        host.info.borrow_mut().closed = true;
        host.answered(Err(closed()));
        if host.info.borrow().visible {
            host.seen(self, None, cx);
        } else {
            self.rooms.borrow_mut().remove(at);
            host.publish(self);
        }
        self.views.borrow_mut().remove(at);
        self.failed.borrow_mut().remove(at);
        self.drawn.borrow_mut().remove(at);
        self.escaped.borrow_mut().remove(at);
        self.escape_forgotten(at);
    }
}

#[cfg(test)]
mod tests;
