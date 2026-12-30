use std::sync::Arc;

use gpui::{AppContext, Context, Window};

use super::{FreshSettings, try_update::TryUpdate};
use crate::{Standing, pages::PERMISSIONS, permissions};

impl FreshSettings {
    pub(super) fn read_permissions(&self, request: u64, window: &Window, cx: &mut Context<Self>) {
        let source = Arc::clone(&self.source);
        cx.spawn_in(window, async move |this, cx| {
            let Some(now) = cx.background_spawn(async move { source.slow_permissions() }).await else { return };
            this.try_update_in(cx, |this, window, cx| {
                if request == this.reading.get() {
                    this.show_permissions(permissions::heard(now), window, cx);
                }
            });
        }).detach();
    }

    pub(super) fn check_permissions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let waiting = self.known.facts.permissions.iter().map(|(name, _)| (*name, None)).collect();
        self.show_permissions(waiting, window, cx);
        let (source, request) = (Arc::clone(&self.source), self.reading.get());
        cx.spawn_in(window, async move |this, cx| {
            let now = cx.background_spawn(async move { source.slow_permissions() }).await;
            this.try_update_in(cx, |this, window, cx| match now {
                Some(now) if request == this.reading.get() => this.show_permissions(permissions::heard(now), window, cx),
                Some(_) => {}
                None => this.reload(cx),
            });
        }).detach();
    }

    fn show_permissions(&mut self, now: Vec<Standing>, window: &mut Window, cx: &mut Context<Self>) {
        if now == self.known.facts.permissions {
            return;
        }
        Arc::make_mut(&mut self.known.facts).permissions = now;
        if self.at == PERMISSIONS {
            self.fill(window, cx);
        }
        self.panels.look_again(cx);
        cx.notify();
    }
}
