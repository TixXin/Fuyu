use std::{
    cell::{Cell, RefCell},
    sync::Arc,
    time::Duration,
};

use app_kit::Motion;
use futures::{FutureExt, future::Shared};
use gpui::{AppContext, AsyncApp, Context, Task, WeakEntity, Window};

use super::{FreshSettings, home, known::Known, panels::Found};
use crate::{OfferedShop, shop::Shifted};

const SHOP_GAP: Duration = Motion::STANDARD.echo;

#[derive(Default)]
pub(super) struct Reads {
    all: RefCell<Option<Shared<Task<()>>>>,
    shop: RefCell<Option<Task<()>>>,
    shop_moved: Cell<bool>,
    restocked: u64,
}

struct Taken {
    request: u64,
    restocked: u64,
    known: Known,
    found: Found,
    is_bar_unreadable: bool,
    layouts: home::Layouts,
}

async fn once_written(this: &WeakEntity<FreshSettings>, cx: &mut AsyncApp) -> Option<u64> {
    loop {
        let (writing, changes) = this.update(cx, |this, _| (this.writing.clone(), this.changes)).ok()?;
        writing.await;
        let is_settled = this.update(cx, |this, _| this.changes == changes && this.writing.peek().is_some()).ok()?;
        if is_settled {
            return Some(changes);
        }
    }
}

impl FreshSettings {
    pub fn reload(&self, cx: &Context<Self>) {
        drop(self.read(cx));
    }

    pub(super) fn read(&self, cx: &Context<Self>) -> Shared<Task<()>> {
        self.reading.set(self.reading.get() + 1);
        self.appearance.begin_read();
        self.worn.begin_read();
        if let Some(running) = &*self.reads.all.borrow() {
            return running.clone();
        }
        let window = self.window;
        let task = cx.spawn(async move |this, cx| loop {
            let Some(changes) = once_written(&this, cx).await else { return };
            let begun = this.update(cx, |this, _| {
                (Arc::clone(&this.source), this.kept.clone(), this.panels.ask(), this.reading.get(), this.reads.restocked)
            });
            let Ok((source, kept, ask, request, restocked)) = begun else { return };
            let taken = cx.background_spawn(async move {
                let known = Known::read(&*source).checked(&kept);
                let found = ask.read(&known);
                Taken { request, restocked, known, found, is_bar_unreadable: source.island().1.is_some(), layouts: home::load_layouts(&kept) }
            }).await;
            let done = window.update(cx, |_, window, cx| {
                this.update(cx, |this, cx| {
                    let is_current = this.reading.get() == request && this.changes == changes;
                    if is_current {
                        this.take_in(taken, window, cx);
                    }
                    let is_last = is_current && this.reading.get() == request;
                    if is_last {
                        this.reads.all.take();
                    }
                    is_last
                })
            });
            if !matches!(done, Ok(Ok(false))) {
                return;
            }
        }).shared();
        self.reads.all.replace(Some(task.clone()));
        task
    }

    fn take_in(&mut self, taken: Taken, window: &mut Window, cx: &mut Context<Self>) {
        let Taken { request, restocked, known, found, is_bar_unreadable, layouts } = taken;
        if super::pages::is_look(&self.at) {
            self.appearance.capture_focus(window, cx);
        }
        self.stage.set_layouts(layouts);
        self.general.reloaded(&known);
        if let Some(review) = &mut self.issues {
            review.read(&known);
        }
        self.appearance.reloaded(&known.look);
        self.notices.reloaded(&known.notices);
        self.plugin_edit.reloaded(request, &self.known, &known);
        self.actions.reloaded(&known.facts);
        let mut before = std::mem::replace(&mut self.known, known);
        self.known.stamp = before.stamp + 1;
        self.known.same_draft(&before);
        let is_shop_newer = self.reads.restocked != restocked;
        if is_shop_newer {
            self.known.offered_shop = before.offered_shop.take();
            Arc::make_mut(&mut self.known.facts).shop.clone_from(&before.facts.shop);
        }
        if !std::mem::replace(&mut self.loaded, true) {
            self.filled.start(0.0, cx);
        }
        self.plugin_form.reloaded(cx);
        self.leave_gone_plugin(window, cx);
        self.home_reloaded(is_bar_unreadable, window, cx);
        self.themes_reloaded(cx);
        if self.stage.touring().is_some() && self.quiet_preview(cx) {
            self.end_act(window, cx);
        }
        self.tour(window, cx);
        self.prepare_appearance(window, cx);
        self.fill(window, cx);
        self.flush_plugin_submitted(window, cx);
        self.restore_look_focus(window, cx);
        self.fill_trail(cx);
        self.panels.adopt(found, &self.known, cx);
        if is_shop_newer || !self.known.is_proxy_saved() {
            self.panels.look_again(cx);
        }
        self.restore_scroll(cx);
        self.arrive_at_target(window, cx);
        self.read_permissions(request, window, cx);
    }

    pub fn market_moved(&self, cx: &Context<Self>) {
        self.reads.shop_moved.set(true);
        if self.reads.shop.borrow().is_some() {
            return;
        }
        let task = cx.spawn(async move |this, cx| loop {
            let Some(changes) = once_written(&this, cx).await else { return };
            let begun = this.update(cx, |this, _| {
                this.reads.shop_moved.set(!this.loaded);
                this.loaded.then(|| (Arc::clone(&this.source), this.known.stamp))
            });
            let Ok(begun) = begun else { return };
            if let Some((source, stamp)) = begun {
                let offered = cx.background_spawn(async move { source.shop_with_offers() }).await;
                let taken = this.update(cx, |this, cx| match offered {
                    _ if this.changes != changes || this.known.stamp != stamp => this.reads.shop_moved.set(true),
                    Some(offered) => this.restock(offered, cx),
                    None => this.reload(cx),
                });
                if taken.is_err() {
                    return;
                }
            }
            cx.background_executor().timer(SHOP_GAP).await;
            let is_last = this.update(cx, |this, _| {
                let is_last = !this.reads.shop_moved.get();
                if is_last {
                    this.reads.shop.take();
                }
                is_last
            });
            if is_last.unwrap_or(true) {
                return;
            }
        });
        self.reads.shop.replace(Some(task));
    }

    fn restock(&mut self, offered: OfferedShop, cx: &mut Context<Self>) {
        let now = offered.shop();
        let shifted = self.known.facts.shop.as_ref().map_or(Shifted::Installed(Vec::new()), |before| before.shifted(now));
        Arc::make_mut(&mut self.known.facts).shop = Some(now.clone());
        self.known.offered_shop = Some(offered);
        self.reads.restocked += 1;
        match shifted {
            Shifted::Nothing => {}
            Shifted::Listing => {
                self.known.stamp += 1;
                self.panels.look_again(cx);
            }
            Shifted::Installed(plugins) => {
                self.known.stamp += 1;
                if plugins.is_empty() || !plugins.iter().all(|plugin| self.market.is_putting(plugin)) {
                    self.reload(cx);
                }
            }
        }
        cx.notify();
    }
}
