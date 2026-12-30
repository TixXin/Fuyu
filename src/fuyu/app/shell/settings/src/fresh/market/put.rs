use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

use app_kit::{Lang, Theme};
use gpui::{AppContext, Context, SharedString};

use super::notes::{hitch_text, moved_to};
use crate::{Act, Doing, PutError, Source, Word, fresh::{FreshSettings, plugins::views::say, try_update::TryUpdate}};

fn put_error_text(error: &PutError, lang: Lang) -> SharedString {
    match error {
        PutError::Unavailable => say(lang, ("市场现在不可用，请稍后再试", "The market is unavailable right now. Try again later")),
        PutError::Missing => say(lang, ("市场里已经找不到这个插件，已刷新列表", "This plugin is no longer listed in the market")),
        PutError::Ambiguous => say(lang, ("市场存在重复条目，无法安全安装", "Duplicate market entries prevent safe installation")),
        PutError::Stale => say(lang, ("报价已过期或插件状态刚变过，请刷新后再试", "This offer is stale or the plugin just changed. Refresh and try again")),
        PutError::Busy => say(lang, ("这个插件正在处理中，请稍候", "This plugin is already busy. Please wait")),
        PutError::NeedsConfirmation(moved) => moved_to(*moved).shared(lang),
        PutError::WriteFailed(why) => format!("{}: {why}", say(lang, ("写入失败", "Write failed"))).into(),
        PutError::Failed(item) => hitch_text(item, lang),
    }
}

impl FreshSettings {
    fn finish_market_put(&mut self, id: String, cancelled: Arc<AtomicBool>, result: Result<(), SharedString>, cx: &mut Context<Self>) {
        if self.market.cancels.get(&id).is_some_and(|now| Arc::ptr_eq(now, &cancelled)) {
            self.market.cancels.remove(&id);
            self.busy.remove(&id);
        }
        if !cancelled.load(Ordering::Acquire) {
            if let Err(why) = result {
                let title = self.good_title(&id, Theme::of(cx).lang);
                self.say_problem_of(&title, Word::NotDone, &why, cx);
            }
            self.reload(cx);
        }
    }

    pub(super) fn cancel_in_market(&mut self, id: String, cx: &mut Context<Self>) {
        if let Some(flag) = self.market.cancels.remove(&id) {
            flag.store(true, Ordering::Release);
        }
        self.busy.remove(&id);
        self.source.cancel_put(&id);
        cx.notify();
        self.reload(cx);
    }

    pub(super) fn put_in_market(&mut self, id: String, also_moved: bool, cx: &mut Context<Self>) {
        if self.busy.contains_key(&id) {
            return;
        }
        let lang = Theme::of(cx).lang;
        if let Some(offered) = &self.known.offered_shop {
            let offer = match offered.for_plugin(&id).and_then(|row| row.offer.cloned()) {
                Ok(offer) => offer,
                Err(why) => {
                    let title = self.good_title(&id, lang);
                    self.say_problem_of(&title, Word::NotDone, &put_error_text(&why, lang), cx);
                    self.reload(cx);
                    return;
                }
            };
            let cancelled = Arc::new(AtomicBool::new(false));
            self.market.cancels.insert(id.clone(), Arc::clone(&cancelled));
            self.busy.insert(id.clone(), true);
            self.problem = None;
            cx.notify();
            cx.spawn(async move |this, cx| {
                let done = cx.background_spawn(async move {
                    if also_moved { offer.put_confirmed().await } else { offer.put().await }
                }).await;
                this.try_update(cx, |this, cx| {
                    let result = done.map(drop).map_err(|why| put_error_text(&why, Theme::of(cx).lang));
                    this.finish_market_put(id, cancelled, result, cx);
                });
            }).detach();
            return;
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        self.market.cancels.insert(id.clone(), Arc::clone(&cancelled));
        self.busy.insert(id.clone(), true);
        self.problem = None;
        cx.notify();
        let source = Arc::clone(&self.source);
        let name = id.clone();
        cx.spawn(async move |this, cx| {
            let done = cx.background_spawn(async move { source.act(&name, Act::Put { also_moved }).await }).await;
            this.try_update(cx, |this, cx| {
                let result = done.map_err(SharedString::from);
                this.finish_market_put(id, cancelled, result, cx);
            });
        }).detach();
    }

    pub(in crate::fresh) fn do_in_market(&mut self, plugin: Option<String>, work: impl FnOnce(&dyn Source) -> Doing + Send + 'static, cx: &mut Context<Self>) {
        if let Some(plugin) = &plugin {
            if self.busy.contains_key(plugin) {
                return;
            }
            self.busy.insert(plugin.clone(), true);
        } else {
            if self.market.checking {
                return;
            }
            self.market.checking = true;
        }
        self.problem = None;
        cx.notify();
        let source = Arc::clone(&self.source);
        cx.spawn(async move |this, cx| {
            let done = cx.background_spawn(async move { work(source.as_ref()).await }).await;
            this.try_update(cx, |this, cx| {
                if let Some(plugin) = &plugin {
                    this.busy.remove(plugin);
                } else {
                    this.market.checking = false;
                }
                if let Err(why) = done {
                    this.say_problem(Word::NotDone, &why, cx);
                }
                this.reload(cx);
            });
        }).detach();
    }
}
