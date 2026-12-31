use app_kit::{Size, Theme, stack::{Fill, Stack}, toggle::Toggle};
use gpui::{AnyElement, AppContext, Context, IntoElement, ParentElement, Window};

use super::super::{FreshSettings, changes::Problem, try_update::TryUpdate};
use crate::{Card, Word};

impl FreshSettings {
    pub(in crate::fresh) fn plugin_look(&self, card: &Card, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let on = card.own_look?;
        let (this, plugin) = (cx.weak_entity(), card.plugin.clone());
        let toggle = Toggle::new("own-look", Word::OwnLook.shared(theme.lang), on)
            .hint(Word::OwnLookHelp.shared(theme.lang))
            .disabled(self.busy.contains_key(&card.plugin))
            .on_change(move |on, window, cx| {
                let _ = this.update(cx, |this, cx| this.set_own_look(plugin.clone(), on, window, cx));
            });
        Some(Stack::new("look").fill(Fill::Card).padded(Size::L).child(toggle).into_any_element())
    }

    fn set_own_look(&mut self, plugin: String, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.contains_key(&plugin) {
            return;
        }
        self.busy.insert(plugin.clone(), true);
        self.problem = None;
        cx.notify();
        let (source, id) = (self.source.clone(), plugin.clone());
        cx.spawn_in(window, async move |this, cx| {
            let saved = cx.background_spawn(async move { source.set_own_look(&id, on) }).await;
            let read = this.try_update(cx, |this, cx| {
                this.changes += 1;
                if let Err(error) = saved {
                    log::warn!("the look of {plugin} was not saved: {error}");
                    let lang = Theme::of(cx).lang;
                    this.problem = Some(Problem { what: Word::OwnLook.shared(lang), why: Word::NotSaved.shared(lang), is_note: false });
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
