use std::sync::Arc;

use gpui::{AppContext, Context, Window};

use super::SettingsWindow;
use crate::{Act, Word};

impl SettingsWindow {
    pub(super) fn act(
        &mut self,
        plugin: String,
        act: Act,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.busy.insert(plugin.clone()) {
            return;
        }
        self.problem = None;
        cx.notify();
        let source = Arc::clone(&self.source);
        cx.spawn_in(window, async move |this, cx| {
            let doing = source.act(&plugin, act);
            let done = cx.background_spawn(doing).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy.remove(&plugin);
                if let Err(why) = done {
                    this.say_problem(Word::NotDone, &why);
                }
                this.reload(window, cx);
                cx.notify();
            });
        })
        .detach();
    }
}
