use app_kit::Theme;
use gpui::{Context, Window};

use super::{Before, Done, FreshSettings, Stage, Topics, UndoOf, gestures, pages, wheel};
use crate::Word;

impl Topics {
    pub(in crate::fresh) const fn batch(&self) -> u64 {
        self.batch
    }

    pub(in crate::fresh) const fn open_batch(&mut self) {
        self.batches += 1;
        self.batch = self.batches;
    }

    pub(in crate::fresh) const fn close_batch(&mut self) {
        self.batch = 0;
    }
}

fn waits_for_reply(done: &Done) -> bool {
    wheel::handles(&done.key) || gestures::handles(&done.key) && done.gesture.is_some()
}

impl FreshSettings {
    pub(super) fn undo_batch(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let live = |done: &&Done| !done.undone && !done.status_only();
        let Some(batch) = self.topics.done.as_ref().filter(live).or_else(|| self.topics.older.last()).map(|done| done.batch) else {
            return false;
        };
        let same = |done: &Done| done.batch == batch && done.page == self.at;
        let many = self.topics.older.iter().chain(self.topics.done.as_ref().filter(live)).filter(|done| same(done)).count() > 1;
        if batch == 0 || !many {
            return false;
        }
        let mut all = std::mem::take(&mut self.topics.older);
        all.extend(self.topics.done.take().filter(|done| !done.undone && !done.status_only()));
        let (picked, mut kept): (Vec<_>, Vec<_>) = all.into_iter().partition(|done| done.batch == batch && done.page == self.at);
        let (later, now): (Vec<_>, Vec<_>) = picked.into_iter().partition(waits_for_reply);
        let serial = self.changes;
        let mut last = None;
        for mut done in now.into_iter().rev() {
            let Some(from) = done.from.take() else { continue };
            self.undid(UndoOf::Topic);
            if !self.return_to(&done.key, from, window, cx) && self.problem.is_none() {
                self.say_problem(Word::UndoFailed, "", cx);
            }
            last.get_or_insert(done);
        }
        let sent: Vec<_> = later.iter().map(|done| {
            let from = match &done.from {
                Some(Before::Value(value)) => Some(value.clone()),
                _ => None,
            };
            let gesture = done.gesture.clone().zip(match &done.from {
                Some(Before::Gesture(original)) => Some(original.clone()),
                _ => None,
            });
            (done.key.clone(), from, gesture, done.stamp)
        }).collect();
        if later.is_empty() {
            if let Some(mut done) = last {
                if pages::is_tab(&self.at) && serial != self.changes {
                    done.stage = Stage::Writing(self.changes);
                }
                self.topics.done = Some(Done { undone: true, ..done });
            }
        } else {
            kept.extend(later);
            self.topics.done = kept.pop();
        }
        self.topics.older = kept;
        for (key, from, gesture, stamp) in sent {
            if let Some((saved, original)) = gesture {
                self.undo_gesture_to(key, saved, original, window, cx);
            } else if wheel::handles(&key) {
                self.send_wheel(key, from, Some(stamp), window, cx);
            } else {
                let lang = Theme::of(cx).lang;
                self.say_problem(Word::UndoFailed, Word::GestureUnknown.text(lang), cx);
            }
        }
        cx.notify();
        true
    }
}
