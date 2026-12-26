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

    pub(super) fn pick_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let version = match self.facts.updates.as_ref().map(|news| &news.stage) {
            Some(crate::Stage::Idle) => None,
            Some(crate::Stage::Ready(version) | crate::Stage::Portable(version)) => Some(version.clone()),
            _ => return,
        };
        self.send(window, cx, move |source| {
            source.pick_update(version);
            Ok(())
        });
    }

    pub(super) fn take_update_channel(&mut self, beta: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(news) = &mut self.facts.updates {
            news.beta = beta;
        }
        self.send(window, cx, move |source| source.take_beta_updates(beta));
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

    pub(super) fn check_market(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let looking = self.source.check_market();
        cx.spawn_in(window, async move |this, cx| {
            let _ = cx.background_spawn(looking).await;
            let _ = this.update_in(cx, |this, window, cx| this.reload(window, cx));
        })
        .detach();
    }

    pub(super) fn update_by_itself(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let done = self.source.update_by_itself(on);
        self.kept_or_not(done, window, cx);
    }

    pub(super) fn take_betas(&mut self, plugin: String, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let done = self.source.take_betas(&plugin, on);
        self.kept_or_not(done, window, cx);
    }

    fn kept_or_not(&mut self, done: Result<(), String>, window: &mut Window, cx: &mut Context<Self>) {
        self.problem = None;
        if let Err(why) = done {
            self.say_problem(Word::NotSaved, &why);
        }
        self.reload(window, cx);
        cx.notify();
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
