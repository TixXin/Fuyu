use app_kit::{Size, Theme, stack::{Fill, Stack}, toggle::Toggle};
use gpui::{AnyElement, AppContext, Context, IntoElement, ParentElement, SharedString, Window};

use super::super::{FreshSettings, changes::Problem, try_update::TryUpdate};
use crate::{Card, Source, Word};

type Save = fn(&dyn Source, &str, bool) -> Result<(), String>;

impl FreshSettings {
    pub(in crate::fresh) fn plugin_look(&self, card: &Card, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let lang = theme.lang;
        let measured = self.known.facts.shop.as_ref()
            .and_then(|shop| shop.goods.iter().find(|good| good.id == card.plugin))
            .and_then(|good| good.web_window?.mb);
        let help: SharedString = match measured {
            Some(mb) => Word::WebPageMeasured.text(lang).replace("{}", &mb.to_string()).into(),
            None => Word::WebPageHelp.shared(lang),
        };
        let page = card.web_page.map(|on| self.pick(card, Word::WebPage, help, on, |source, id, on| source.set_web_page(id, on), cx));
        let native = card.native_page.map(|on| {
            self.pick(card, Word::NativePage, Word::NativePageHelp.shared(lang), on, |source, id, on| source.set_web_page(id, on), cx)
        });
        let look = card.own_look.map(|on| {
            self.pick(card, Word::OwnLook, Word::OwnLookHelp.shared(lang), on, |source, id, on| source.set_own_look(id, on), cx)
        });
        if page.is_none() && native.is_none() && look.is_none() {
            return None;
        }
        Some(Stack::new("look").fill(Fill::Card).padded(Size::L).gap(Size::L).children(page).children(native).children(look).into_any_element())
    }

    fn pick(&self, card: &Card, what: Word, help: SharedString, on: bool, save: Save, cx: &Context<Self>) -> Toggle {
        let (this, plugin) = (cx.weak_entity(), card.plugin.clone());
        let id = match what {
            Word::WebPage => "web-page",
            Word::NativePage => "native-page",
            _ => "own-look",
        };
        Toggle::new(id, what.shared(Theme::of(cx).lang), on)
            .hint(help)
            .disabled(self.busy.contains_key(&card.plugin))
            .on_change(move |on, window, cx| {
                let _ = this.update(cx, |this, cx| this.save_pick(plugin.clone(), what, on, save, window, cx));
            })
    }

    fn save_pick(&mut self, plugin: String, what: Word, on: bool, save: Save, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.contains_key(&plugin) {
            return;
        }
        self.busy.insert(plugin.clone(), true);
        self.problem = None;
        cx.notify();
        let (source, id) = (self.source.clone(), plugin.clone());
        cx.spawn_in(window, async move |this, cx| {
            let saved = cx.background_spawn(async move { save(&*source, &id, on) }).await;
            let read = this.try_update(cx, |this, cx| {
                this.changes += 1;
                if let Err(error) = saved {
                    log::warn!("a choice for {plugin} was not saved: {error}");
                    let lang = Theme::of(cx).lang;
                    this.problem = Some(Problem { what: what.shared(lang), why: Word::NotSaved.shared(lang), is_note: false });
                }
                this.read(cx)
            });
            let Some(read) = read else { return };
            read.await;
            this.try_update(cx, |this, cx| {
                this.busy.remove(&plugin);
                cx.notify();
            });
        }).detach();
    }
}
