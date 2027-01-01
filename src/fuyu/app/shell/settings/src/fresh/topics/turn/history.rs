use super::{
    Before, Context, Done, FreshSettings, Intent, Saved, Theme, TurnReceipt, TurnSave,
    UndoOf, Window, pages,
};

impl FreshSettings {
    pub(in crate::fresh::topics) fn next_turn(&self) -> Option<&Saved> {
        let done = self.topics.done.as_ref()?;
        let next = if done.undone || done.status_only() { self.topics.older.last()? } else { done };
        let Before::Turn(saved) = next.from.as_ref()? else { return None };
        (next.page == pages::GESTURES && next.key == saved.change.field.key()).then_some(saved)
    }

    pub(super) fn turn_matches(&self, saved: &Saved) -> bool {
        let field = saved.change.field;
        self.at == pages::GESTURES && self.rows.iter().any(|key| key == field.key())
            && saved.id.turn_receipt() == Some(TurnReceipt::Written)
            && saved.proof.turn_receipt() == Some(TurnReceipt::Written)
            && !saved.proof.superseded() && self.turn_value(field) == saved.change.action.target()
    }

    pub(in crate::fresh::topics) fn turn_blocks_undo(&self) -> bool {
        self.next_turn().is_some_and(|saved| !self.turn_matches(saved))
    }

    pub(in crate::fresh::topics) fn undo_turn(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(saved) = self.next_turn().cloned() else { return false };
        self.submit_turn(saved.change.field, Intent::Undo(saved), window, cx);
        true
    }

    pub(super) fn record_turn(&mut self, intent: &Intent, save: &TurnSave, cx: &mut Context<Self>) {
        let field = save.change.field;
        let Intent::Undo(original) = intent else {
            let saved = Saved { id: save.id.clone(), proof: save.id.clone(), change: save.change };
            self.remember(field.key().into(), field.title(Theme::of(cx).lang), Some(Before::Turn(saved)), cx);
            return;
        };
        if self.next_turn().is_none_or(|saved| saved.id != original.id) {
            return;
        }
        let topics = &mut self.topics;
        let Some(done) = topics.done.take().filter(|d| !d.undone && !d.status_only()).or_else(|| topics.older.pop()) else {
            return;
        };
        if let Some(prior) = topics.older.iter_mut().rev().find(|prior| prior.key == done.key && prior.page == done.page)
            && let Some(Before::Turn(saved)) = &mut prior.from
            && saved.change.action.target() == save.change.action.target()
        {
            saved.proof = save.id.clone();
        }
        topics.done = Some(Done { from: None, undone: true, ..done });
        self.undid(UndoOf::Topic);
    }
}
