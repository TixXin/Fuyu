use app_kernel::{News, Status};
use app_render::Page;
use app_shell_ui::{PageEntry, Standing, board::Board};
use fuyu_api::Point;
use gpui::{AnyElement, App, InteractiveElement, IntoElement, ParentElement, Pixels, Size, Styled, Window, div};

use super::{bridge::{At, Bridge, Msg}, home::HOME};

pub(super) fn missing() -> AnyElement {
    div().size_full().flex().items_center().justify_center().child("—").into_any_element()
}

pub(super) fn in_settings(window: &Window) -> bool {
    window.window_handle().downcast::<app_shell_settings::FreshSettings>().is_some()
}

impl Bridge {
    pub(super) fn watch_previews(&self, cx: &mut App) {
        let bridge = self.me.clone();
        cx.on_window_closed(move |_, id| {
            let Some(bridge) = bridge.upgrade() else { return };
            let mut faces = bridge.faces.borrow_mut();
            if faces.previews.remove(&id) && faces.previews.is_empty() {
                faces.clear_previews();
            }
        }).detach();
    }

    pub(super) fn invalidate_previews(&self, msg: &Msg, cx: &mut App) {
        let Msg::News(News::Status { plugin, status }) = msg else { return };
        if matches!(status, Status::Running | Status::Idle) {
            return;
        }
        self.faces.borrow_mut().forget_previews(plugin, matches!(status, Status::Starting), cx);
        for (at, page) in self.views.borrow().iter() {
            if at.plugin == *plugin && matches!(at.surface.point, Point::IslandPage | Point::Header) {
                page.update(cx, Page::forget_picture);
            }
        }
    }

    pub(super) fn preview_ready(&self, at: &At) -> bool {
        !self.failed.borrow().contains(at)
            && self.kernel().is_none_or(|kernel| matches!(kernel.status(&at.plugin), Some(Status::Running | Status::Idle)))
    }

    pub(super) fn preview(&self, page: &PageEntry, size: Size<Pixels>, window: &mut Window, cx: &mut App) -> AnyElement {
        self.faces.borrow_mut().previews.insert(window.window_handle().window_id());
        let frame = div().w(size.width).min_h(size.height).capture_key_down(|event, _, cx| {
            if !matches!(event.keystroke.key.as_str(), "tab" | "escape") {
                cx.stop_propagation();
            }
        });
        if page.key == HOME {
            let board = self.board().map(|real| Board::picture_of(&real, size.map(f32::from), window, cx));
            return frame.h(size.height).children(board).into_any_element();
        }
        if page.key == super::home::glance::GLANCE {
            return frame.child(missing()).into_any_element();
        }
        let inside = if page.standing == Standing::Ready {
            self.preview_content(Point::IslandPage, &page.key, &page.plugin, window, cx)
        } else {
            None
        };
        frame.child(inside.unwrap_or_else(missing)).into_any_element()
    }

    pub(super) fn preview_content(&self, point: Point, key: &str, plugin: &str, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let at = At::of(point, key)?;
        if &*at.plugin != plugin || !self.preview_ready(&at) {
            return None;
        }
        Page::picture_of(&self.element(&at)?, window, cx)
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use app_render::PagePicture;
    use app_shell_ui::Host;
    use gpui::{AppContext, Context, Render, TestAppContext, px, size};

    use super::*;

    struct Picture(Rc<Bridge>, PageEntry);

    impl Render for Picture {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            self.0.page_picture(&self.1, size(px(250.0), px(160.0)), window, cx)
        }
    }

    #[gpui::test]
    fn a_picture_keeps_the_owner_and_room_and_discards_the_previous_run(cx: &mut TestAppContext) {
        cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
        let (bridge, _) = Bridge::new(false);
        let mut entry = bridge.home_entry();
        entry.key = "one#main".into();
        entry.plugin = "one".into();
        let at = At::of(Point::IslandPage, &entry.key).unwrap();
        let owner = cx.add_window(|_, _| Page::new(|_| {}));
        let real = cx.update(|cx| {
            bridge.bind_window(&at, owner.into(), cx);
            bridge.measured(&at, (720, 480), cx);
            let real = cx.new(|_| Page::new(|_| {}));
            owner.update(cx, |_, window, cx| {
                real.update(cx, |page, cx| page.set(fuyu_view::text("正文").into(), window, cx));
            }).unwrap();
            bridge.views.borrow_mut().insert(at.clone(), real.clone());
            real
        });
        let picture = Picture(bridge.clone(), entry);
        let (_, cx) = cx.add_window_view(move |_, _| picture);
        cx.run_until_parked();
        cx.update(|_, cx| {
            assert_eq!(bridge.owners.borrow().get(&at).copied(), Some(owner.into()));
            assert_eq!(bridge.rooms.borrow().get(&at), Some(&(720, 480)));
            assert!(!bridge.active(&at));
            assert!(PagePicture::of(&real, cx).is_some());
            let change = Msg::News(News::Status { plugin: at.plugin.clone(), status: Status::Updating });
            bridge.invalidate_previews(&change, cx);
            assert!(PagePicture::of(&real, cx).is_none());
            assert_eq!(bridge.element(&at).unwrap().entity_id(), real.entity_id());
        });
    }
}
