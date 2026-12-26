use app_shell_core::{arbiter::attention::Cause, open::session::OpenedBy};
use app_shell_ui::Island;
use gpui::{App, Context, Window};

use super::{
    bridge::{At, Bridge},
    convert,
};

impl Bridge {
    pub(super) fn open(&self, plugin: &str, page: &str, by_user: bool, island: &mut Island, window: &mut Window, cx: &mut Context<Island>) {
        let key = convert::key(plugin, page);
        if island.is_hidden() && !by_user {
            return log::debug!("plugins: {plugin} may not open an island that is switched off");
        }
        if by_user
            && (island.is_hidden() || island.is_behind())
            && let Some(show) = &*self.wanted.borrow()
        {
            show();
        }
        if by_user {
            island.open_at(Some(&key), OpenedBy::Shortcut, window, cx);
        } else if let Err(why) = island.jump(plugin, &key, Cause::Plugin, window, cx) {
            log::debug!("plugins: {plugin} may not open the island now: {why:?}");
        }
    }

    pub(super) fn hold(&self, at: At, held: bool, island: &mut Island, cx: &mut Context<Island>) {
        island.hold_page(&convert::key(&at.plugin, &at.surface.id), held, cx);
        if held {
            self.held.borrow_mut().insert(at);
        } else {
            self.held.borrow_mut().remove(&at);
        }
    }

    pub(super) fn release(&self, plugin: &str, island: &mut Island, cx: &mut Context<Island>) {
        let held: Vec<At> = self.held.borrow().iter().filter(|at| &*at.plugin == plugin).cloned().collect();
        for at in held {
            self.hold(at, false, island, cx);
        }
    }

    pub(super) fn retry(&self, plugin: String, cx: &mut App) {
        let Some(kernel) = self.kernel() else { return };
        cx.spawn(async move |_| {
            if let Err(why) = kernel.turn_on(&plugin).await {
                log::warn!("plugins: {plugin} would not start again: {why}");
            }
        })
        .detach();
    }
}
