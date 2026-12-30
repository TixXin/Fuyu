use std::rc::Rc;

use app_kit::form::{FormSearched, Request, SEARCH_SETTLES};
use gpui::{App, Context, SharedString, Subscription, Task, WeakFocusHandle, Window};

use super::{OptionForm, Query, Read, Refresh, Source, State, Wait};
use crate::spec;

const LONGEST: usize = 200;

struct Input {
    key: SharedString,
    slot: SharedString,
    request: Request,
    focus: Option<WeakFocusHandle>,
    source: Rc<Source>,
    query: Query,
}

pub(super) struct Search {
    input: Rc<Input>,
    wait: Option<Wait>,
    _task: Task<()>,
    _blur: Option<Subscription>,
}

impl Input {
    fn here(&self, state: &State, now: &OptionForm<'_>, window: &Window, cx: &App) -> bool {
        window.window_handle().window_id() == state.owner && now.installed
            && now.form.entity_id() == state.form.entity_id()
            && self.focus.as_ref().is_none_or(|origin| window.focused(cx).is_some_and(|focus| focus == *origin))
            && state.source.borrow().as_ref().is_some_and(|source| Rc::ptr_eq(source, &self.source))
            && state.jobs.borrow().get(&self.slot).is_some_and(|job| job.request == self.request && !job.deferred)
            && now.form.read(cx).value(&self.key).is_some()
    }

    fn current(&self, state: &State, now: &OptionForm<'_>, window: &Window, cx: &App) -> bool {
        self.here(state, now, window, cx) && self.query.can_suggest(now.entry, &self.source)
    }
}

impl State {
    pub(super) fn leave_search(&self, slot: &SharedString) {
        self.typing.borrow_mut().take_if(|search| search.input.slot == *slot);
    }

    pub(super) fn check_search(&self, now: &OptionForm<'_>, window: &Window, cx: &App) {
        self.typing.borrow_mut().take_if(|search| !search.input.current(self, now, window, cx));
    }

    fn end_search(&self, input: &Rc<Input>) -> bool {
        self.typing.borrow_mut().take_if(|search| Rc::ptr_eq(&search.input, input)).is_some()
    }

    pub(super) fn search<V: 'static>(
        self: &Rc<Self>, this: &mut V, read: Read<V>, refresh: Refresh<V>, event: &FormSearched,
        window: &mut Window, cx: &mut Context<V>,
    ) {
        if self.closed.get() || self.owner != window.window_handle().window_id() { return; }
        self.typing.take();
        let text = event.query.trim();
        if text.is_empty() || text.chars().count() > LONGEST || text.contains(char::is_control) { return; }
        let Some((plugin, field)) = spec::parts(&event.key) else { return };
        let Some(source) = self.ready() else { return };
        let slot = spec::key(plugin, &format!("{}{field}", spec::OPTIONS));
        let Some(request) = self.jobs.borrow().get(&slot).map(|job| job.request) else { return };
        let Some(now) = read(this, window).filter(|now| {
            now.form.entity_id() == self.form.entity_id() && now.installed && now.entry.plugin == plugin
                && now.entry.suggests(field)
                && now.entry.settings.iter().any(|s| s.key == field && now.entry.ready(s))
        }) else { return };
        let Some(query) = Query::new(now.entry, field, &source) else { return };
        let focus = window.focused(cx);
        let input = Rc::new(Input {
            key: event.key.clone(), slot, request, focus: focus.as_ref().map(|f| f.downgrade()),
            source, query: query.typed(text.to_owned()),
        });
        let blur = focus.map(|focus| {
            let (weak, input) = (Rc::downgrade(self), input.clone());
            cx.on_blur(&focus, window, move |_, _, _| {
                if let Some(active) = weak.upgrade() { active.end_search(&input); }
            })
        });
        let asked = SharedString::from(text.to_owned());
        let (weak, pending) = (Rc::downgrade(self), input.clone());
        let task = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SEARCH_SETTLES).await;
            let Ok(Some(answer)) = this.update_in(cx, |this, window, cx| {
                let active = weak.upgrade()?;
                if active.ready().is_none()
                    || active.jobs.borrow().get(&pending.slot).is_none_or(|job| job.pending.is_some())
                    || !read(this, window).is_some_and(|now| pending.current(&active, &now, window, cx))
                {
                    active.end_search(&pending);
                    return None;
                }
                let mut typing = active.typing.borrow_mut();
                let search = typing.as_mut().filter(|search| Rc::ptr_eq(&search.input, &pending))?;
                let wait = pending.query.start(&pending.source, active.owner, cx);
                let answer = wait.answer();
                search.wait = Some(wait);
                Some(answer)
            }) else { return };
            let answer = answer.await;
            let Some(active) = weak.upgrade() else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                if !active.end_search(&pending) || active.ready().is_none() { return; }
                let Some(now) = read(this, window).filter(|now| pending.here(&active, now, window, cx)) else { return };
                let Some((field, items)) = pending.query.suggest(now.entry, &pending.source, answer) else { return };
                now.entry.add_options(&field, &items);
                active.watches.review(Some(now.entry));
                let form = now.form.clone();
                form.update(cx, |form, cx| form.set_matches(pending.key.clone(), asked, spec::choice_ids(&items), cx));
                refresh(this, window, cx);
            });
        });
        self.typing.replace(Some(Search { input, wait: None, _task: task, _blur: blur }));
    }
}
