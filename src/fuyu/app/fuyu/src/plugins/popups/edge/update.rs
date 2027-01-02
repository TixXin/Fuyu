use std::{rc::Rc, sync::Arc};

use app_shell_ui::Popup;
use fuyu_api::{Failure, Point};
use fuyu_contracts_island::{UpdateWindow, WindowInfo};
use gpui::{App, Entity};

use super::{At, Bridge, Inside, Target, fixed, missing, unsupported};
use super::super::{Answer, reconcile, requested_frame};

fn answer(send: Answer<()>, result: Result<Option<Rc<Inside>>, Failure>) {
    match result {
        Ok(Some(host)) => host.answer_when_shown(send),
        Ok(None) => _ = send.send(Ok(())),
        Err(error) => _ = send.send(Err(error)),
    }
}

impl Bridge {
    pub(in super::super) fn update_order(
        &self, plugin: &str, request: UpdateWindow, by_user: bool, send: Answer<()>, cx: &mut App,
    ) {
        let at = At::new(plugin, Point::Window, &request.id);
        let host = self.popups.borrow().get(&at).map(|held| Rc::clone(&held.host));
        let refresh = host.as_ref().and_then(|host| {
            let dock = host.edge.as_ref().filter(|dock| dock.declared.dynamic())?;
            let kernel = self.kernel()?;
            dock.declared.current(&kernel, plugin).then_some((host, dock, kernel))
        });
        let Some((host, dock, kernel)) = refresh else {
            return answer(send, self.change_window(plugin, request, by_user, cx));
        };
        if let Err(error) = host.validate_change(&request, by_user) {
            return answer(send, Err(error));
        }
        let pending = dock.next_read();
        let weak = Rc::downgrade(host);
        cx.spawn(async move |cx| {
            let target = pending.target(&kernel, &at.plugin).await;
            if send.is_canceled() {
                return;
            }
            let result = cx.update(|cx| {
                let host = weak.upgrade().ok_or_else(reconcile::closed)?;
                let bridge = host.bridge().ok_or_else(reconcile::closed)?;
                if !pending.active() {
                    return Err(Failure::new(Failure::CANCELLED, "已有更新的选屏请求 / Edge screen update superseded"));
                }
                if !bridge.kernel().is_some_and(|active| Arc::ptr_eq(&active, &kernel))
                    || !pending.declared.current(&kernel, &at.plugin)
                {
                    return Err(reconcile::closed());
                }
                let target = target?;
                if !kernel.accepts_ui_requests(&at.plugin) {
                    return Err(Failure::new(Failure::NOT_READY, "插件还没准备好 / Plugin not ready"));
                }
                let held = bridge.popups.borrow().get(&at).cloned().ok_or_else(missing)?;
                bridge.apply_change(held, request, by_user, Some(target), cx)
            });
            answer(send, result);
        }).detach();
    }
}

pub(in super::super) fn reject_page_attributes(
    request: &UpdateWindow,
    has_page: bool,
    is_native_page: bool,
) -> Result<(), Failure> {
    if (has_page && (request.click_through.is_some() || request.hide_from_capture.is_some()))
        || (is_native_page && request.topmost.is_some())
    {
        return Err(unsupported());
    }
    Ok(())
}

impl Inside {
    pub(in super::super) fn validate_change(&self, request: &UpdateWindow, by_user: bool) -> Result<WindowInfo, Failure> {
        if request.bounds.is_some() && self.edge.is_some() {
            return Err(fixed());
        }
        let is_native_page = self.page.borrow().as_ref().is_some_and(|page| page.is_native) || self.trouble.get().is_some();
        let has_page = is_native_page || self.page.borrow().is_some();
        reject_page_attributes(request, has_page, is_native_page)?;
        let next = self.info.borrow().updated(request, by_user)?;
        if !self.ready.get() {
            return Err(Failure::new("busy", "window is opening"));
        }
        Ok(next)
    }

    pub(in super::super) fn update_popup(
        self: &Rc<Self>, popup: Entity<Popup>, request: &UpdateWindow, current: &WindowInfo, next: &WindowInfo,
        target: Option<Target>, cx: &mut App,
    ) -> Result<(), Failure> {
        let dock = target.map(|target| self.edge.as_ref().map(|dock| (dock, target)).ok_or_else(missing)).transpose()?;
        popup.update(cx, |popup, cx| {
            if next.topmost != current.topmost && !popup.topmost(next.topmost) {
                if next.hide_from_capture != current.hide_from_capture {
                    popup.hide_from_capture(current.hide_from_capture);
                }
                return Err(unsupported());
            }
            if next.title != current.title {
                popup.title(next.title.clone().into(), cx);
            }
            if next.click_through != current.click_through {
                popup.click_through(next.click_through, cx);
            }
            if request.visible == Some(false) {
                popup.close(cx);
            }
            if let Some(frame) = requested_frame(request) {
                popup.move_resize(frame, cx);
            }
            if let Some((dock, target)) = dock {
                dock.apply(target, popup, cx);
            }
            if request.visible == Some(true) && self.hidden.get() {
                popup.open(cx);
            }
            Ok(())
        })
    }
}
