use std::{rc::Rc, time::Duration};

use app_kit::form::FormSearched;
use gpui::{Context, SharedString, Window};

use super::{Read, Refresh, State, query::Query};
use crate::spec;

const LONGEST: usize = 200;
const SETTLE: Duration = Duration::from_millis(250);

impl State {
    pub(super) fn search<V: 'static>(
        self: &Rc<Self>, this: &mut V, read: Read<V>, refresh: Refresh<V>, event: &FormSearched,
        window: &mut Window, cx: &mut Context<V>,
    ) {
        self.typing.take();
        if self.closed.get() || self.owner != window.window_handle().window_id() { return; }
        let text = event.query.trim();
        if text.is_empty() || text.chars().count() > LONGEST || text.contains(char::is_control) { return; }
        let Some((plugin, field)) = spec::parts(&event.key) else { return };
        let Some(source) = self.ready() else { return };
        let Some(now) = read(this, window).filter(|now| {
            now.form.entity_id() == self.form.entity_id() && now.entry.plugin == plugin && now.installed
                && now.entry.suggests(field)
                && now.entry.settings.iter().any(|s| s.key == field && now.entry.ready(s))
        }) else { return };
        let Some(query) = Query::new(now.entry, field, &source) else { return };
        let query = query.typed(text.to_owned());
        let asked = SharedString::from(text.to_owned());
        let (weak, owner, key) = (Rc::downgrade(self), self.owner, event.key.clone());
        let task = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            let Ok(wait) = cx.update(|_, cx| query.start(&source, owner, cx)) else { return };
            let answer = wait.answer().await;
            let Some(active) = weak.upgrade() else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                if active.ready().is_none_or(|now| !Rc::ptr_eq(&now, &source)) { return; }
                let Some(now) = read(this, window).filter(|now| now.form.entity_id() == active.form.entity_id()) else { return };
                let Some((field, items)) = query.suggest(now.entry, &source, answer) else { return };
                now.entry.add_options(&field, &items);
                let form = now.form.clone();
                form.update(cx, |form, cx| form.set_matches(key, asked, spec::choice_ids(&items), cx));
                refresh(this, window, cx);
            });
        });
        self.typing.replace(Some(task));
    }
}
