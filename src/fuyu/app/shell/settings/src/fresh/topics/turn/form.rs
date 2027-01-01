use std::{cell::Cell, rc::Rc};

use app_kit::form::FormReset;

use super::{Context, FIELDS, FreshSettings, Intent, Theme, TurnField, TurnValue, Window, Word, pages, text};

impl FreshSettings {
    pub(in crate::fresh::topics) fn watch_turns(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let reset = cx.subscribe_in(&self.form, window, |this, form, event: &FormReset, window, cx| {
            if form == &this.form && let Some(field) = TurnField::from_key(&event.key) {
                this.submit_turn(field, Intent::Reset, window, cx);
            }
        });
        let registering = Rc::new(Cell::new(false));
        let watch = cx.observe_in(&self.form, window, move |this, form, window, cx| {
            if this.at != pages::GESTURES || form != this.form || registering.replace(true) {
                return;
            }
            this.register_turns(window, cx);
            let registering = Rc::clone(&registering);
            cx.defer(move |_| registering.set(false));
        });
        self.topics.turn.subscriptions = Some([reset, watch]);
        self.register_turns(window, cx);
    }

    fn register_turns(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.loaded {
            return;
        }
        let mut redraw = false;
        if let (Some(previous), Some(latest)) = (&self.topics.turn.shown, &self.known.gestures) {
            for field in FIELDS {
                if self.topics.turn.pending[field.index()].is_some() {
                    continue;
                }
                let shown = field.flag(&mut self.known.island);
                if let Some(next) = field.displayed(latest)
                    && *shown != next && field.displayed(previous) == Some(*shown)
                {
                    *shown = next;
                    redraw = true;
                }
            }
        }
        self.topics.turn.shown.clone_from(&self.known.gestures);
        if redraw {
            self.fill(window, cx);
        }
        let keys = FIELDS.map(|field| {
            let original = self.turn_value(field);
            if original.stored().is_err() && self.problem.is_none()
                && self.topics.turn.warned != Some(self.known.stamp)
            {
                self.topics.turn.warned = Some(self.known.stamp);
                self.turn_read_only(field, original, cx);
            }
            (field.key().into(), matches!(original, TurnValue::Stored(_)))
        });
        self.form.update(cx, |form, cx| form.set_reset_keys(keys, cx));
    }

    pub(super) fn turn_read_only(&mut self, field: TurnField, original: TurnValue, cx: &mut Context<Self>) {
        let lang = Theme::of(cx).lang;
        if original == TurnValue::Unreadable && FIELDS.iter().all(|&one| self.turn_value(one) == TurnValue::Unreadable) {
            let title = text(lang, "翻页箭头和滑动翻页", "Page arrows and swiping");
            let why = text(lang, "读不到原值，暂时只读。", "Values unavailable. Both switches are read-only.");
            return self.say_problem_of(&title, Word::BarReviewOnly, &why, cx);
        }
        let why = match original {
            TurnValue::Invalid => text(lang, "原值无效，暂时只读。", "Invalid value. This switch is read-only."),
            TurnValue::Unreadable => text(lang, "读不到原值，暂时只读。", "Can’t read the value. This switch is read-only."),
            _ => text(lang, "原值已变，请重新读取。", "The value changed. Please reload."),
        };
        self.say_problem_of(&field.title(lang), Word::BarReviewOnly, &why, cx);
    }
}
