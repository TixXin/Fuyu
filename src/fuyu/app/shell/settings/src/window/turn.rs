use std::sync::Arc;

use futures::{StreamExt, channel::mpsc::unbounded};
use gpui::{AppContext, Context, Window};

use super::SettingsWindow;
use crate::{Act, Word, pages::PERMISSIONS};

impl SettingsWindow {
    pub(super) fn watch_permissions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != PERMISSIONS {
            self.watching = None;
            return;
        }
        if self.watching.is_some() {
            return;
        }
        let (tell, mut told) = unbounded();
        let tell = Box::new(move || drop(tell.unbounded_send(())));
        let Some(watching) = self.source.watch_permissions(tell) else {
            return;
        };
        let follow = cx.spawn_in(window, async move |this, cx| {
            while told.next().await.is_some() {
                let shown = this.update_in(cx, |this, window, cx| this.reload(window, cx));
                if shown.is_err() {
                    return;
                }
            }
        });
        self.watching = Some((watching, follow));
    }

    pub(super) fn open_permission(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.problem = None;
        cx.notify();
        let source = Arc::clone(&self.source);
        cx.spawn_in(window, async move |this, cx| {
            let opening = async move { source.open_permission(&name) };
            let opened = cx.background_spawn(opening).await;
            let _ = this.update_in(cx, |this, _, cx| {
                if let Err(why) = opened {
                    this.say_problem(Word::NotDone, &why);
                }
                cx.notify();
            });
        })
        .detach();
    }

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
