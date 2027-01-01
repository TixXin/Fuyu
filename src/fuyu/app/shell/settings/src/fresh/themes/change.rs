use app_kit::{Theme, form::Value};
use app_shell_core::settings::{LookSettings, Side};
use gpui::{Context, Window};

use super::Worn;
use crate::{Word, desk::theme_edit::Dress, fresh::{FreshSettings, pages, undo::UndoOf}};

impl FreshSettings {
    fn save_dress(&mut self, before: LookSettings, after: LookSettings, clear_defaults: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.stage.pending_edits += 1;
        self.save(move |source| {
            if before != after {
                source.change_look(&before, &after)?;
            }
            if !clear_defaults.is_empty() {
                let mut latest = source.read_look().map_err(|error| format!("{error:?}"))?;
                for key in &clear_defaults {
                    let receipt = source.reset_look(&latest, key);
                    receipt.result.map_err(|error| format!("{error:?}"))?;
                    if let Ok(next_snapshot) = receipt.latest {
                        latest = next_snapshot;
                    }
                }
            }
            Ok::<(), String>(())
        }, |this, result, _, cx| {
            this.stage.pending_edits -= 1;
            if let Err(why) = result {
                if let Some(prior) = this.dresses.last_mut().and_then(|step| step.prior.take()) {
                    this.worn = prior;
                }
                this.dresses.clear();
                this.cannot_undo(UndoOf::Dress);
                this.say_problem(Word::NotSaved, &why, cx);
                this.reload(cx);
            }
            cx.notify();
        }, window, cx);
    }

    fn dress_change(&mut self, next: LookSettings, reset: bool, clear_defaults: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        if next == self.known.look.shown && clear_defaults.is_empty() {
            return;
        }
        let changed = next != self.known.look.shown;
        let prior = (reset && self.theme_waits()).then(|| std::mem::take(&mut self.worn));
        let before = std::mem::replace(&mut self.known.look.shown, next.clone());
        if changed {
            self.known.look.preview(&before, &next);
        }
        self.known.look.preview_clear(&clear_defaults);
        if changed {
            self.dresses.push(Worn { before: before.clone(), after: next.clone(), prior });
            let extra = self.dresses.len().saturating_sub(crate::fresh::undo::MOST);
            self.dresses.drain(..extra);
            self.can_undo(UndoOf::Dress);
        }
        self.changes += 1;
        self.problem = None;
        self.save_dress(before, next, clear_defaults, window, cx);
        self.fill(window, cx);
        self.reload(cx);
        cx.notify();
    }

    fn usual_dress(&self) -> LookSettings {
        let mut next = LookSettings::default();
        let current = &self.known.look.shown;
        next.face = current.face;
        next.font.clone_from(&current.font);
        next.custom_font.clone_from(&current.custom_font);
        next.font_scale = current.font_scale;
        for (saved, target) in [(&current.when_closed, &mut next.when_closed), (&current.when_peek, &mut next.when_peek)] {
            for (key, value) in saved {
                if !app_shell_core::settings::APART.contains(&key.as_str()) {
                    target.insert(key.clone(), value.clone());
                }
            }
        }
        next
    }

    pub(in crate::fresh) fn dress_changed(&self) -> bool {
        self.usual_dress() != self.known.look.shown
    }

    pub(in crate::fresh) fn reset_dress(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        const STYLE_KEYS: [&str; 18] = [
            "look/shade", "look/accent_from_system", "look/accent", "look/base", "look/ink",
            "look/material", "look/opacity", "look/island_opacity",
            "look/fade", "look/fade_start", "look/fade_end", "look/fade_floor",
            "look/fade_curve", "look/fade_toward", "look/fade_color",
            "look/idle_dim", "look/idle_dim_seconds", "look/idle_dim_opacity",
        ];
        if !self.loaded || self.worn.busy() || self.stage.pending_edits > 0 {
            return;
        }
        let next = self.usual_dress();
        let clear_defaults = self.known.look.explicit_defaults(&STYLE_KEYS);
        self.appearance.set_all_aside();
        self.show_tried(None, cx);
        self.dress_change(next, true, clear_defaults, window, cx);
    }

    pub(super) fn choose_dress(&mut self, dress: Dress, window: &mut Window, cx: &mut Context<Self>) {
        if !self.loaded || !pages::is_look(&self.at) || self.worn.busy() || self.known.theme.latest.is_err() {
            return;
        }
        let side = self.side_shown();
        if self.wears(dress, &self.shown_look().on(side)) {
            return;
        }
        self.problem = None;
        if side == Side::Open {
            self.put_on(dress, window, cx);
            return;
        }
        self.show_tried(None, cx);
        self.worn.reveal.set(Some(dress));
        let mut next = self.known.look.shown.clone();
        next.change(side, |look| dress.put_on(look));
        self.appearance.set_all_aside();
        self.dress_change(next, false, Vec::new(), window, cx);
    }

    fn reject_side(&mut self, error: crate::LookError, window: &mut Window, cx: &mut Context<Self>) {
        let word = match error {
            crate::LookError::InvalidColor => Word::LookBadColor,
            crate::LookError::NonFinite | crate::LookError::OutOfRange => Word::LookRange,
            _ => Word::LookInput,
        };
        let lang = Theme::of(cx).lang;
        self.say_problem(Word::NotSaved, word.text(lang), cx);
        self.fill(window, cx);
        cx.notify();
    }

    pub(in crate::fresh) fn apply_side(&mut self, side: Side, key: &str, name: String, value: Option<Value>, window: &mut Window, cx: &mut Context<Self>) {
        let mut next = self.known.look.shown.clone();
        match value {
            Some(value) => {
                let mut current = next.on(side);
                if let Err(error) = crate::look::validate(&current, key, &value) {
                    self.reject_side(error, window, cx);
                    return;
                }
                if !crate::look::store(&mut current, key, &value) {
                    self.reject_side(crate::LookError::InvalidInput, window, cx);
                    return;
                }
                next.change(side, |own| {
                    *own = current;
                });
            }
            None => next.follow(side, &name),
        }
        self.dress_change(next, false, Vec::new(), window, cx);
    }

    pub(super) fn change_side(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_replay();
        self.end_act(window, cx);
        self.stage.opacity = None;
        self.stage.dimmed = false;
        self.stage.side = side;
        self.show_tried(None, cx);
        self.worn.reveal.set(None);
        self.scroll.set_offset(Default::default());
        if pages::is_size(&self.at) && self.at != pages::size_of(side) {
            self.go(pages::size_of(side).into(), window, cx);
        } else {
            self.turn_stage(window, cx);
            self.fill(window, cx);
        }
        cx.notify();
    }

    pub(in crate::fresh) fn undo_dress(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Worn { before, after, prior }) = self.dresses.pop() else { return };
        self.undid(UndoOf::Dress);
        if let Some(prior) = prior {
            self.worn = prior;
        }
        self.show_tried(None, cx);
        if self.known.look.shown == after {
            self.known.look.shown.clone_from(&before);
            self.known.look.preview(&after, &before);
        }
        self.changes += 1;
        self.save_dress(after, before, Vec::new(), window, cx);
        self.fill(window, cx);
        self.reload(cx);
        cx.notify();
    }

    pub(super) fn wears(&self, dress: Dress, look: &LookSettings) -> bool {
        if self.side_shown() == Side::Open {
            return self.known.theme.latest.as_ref().is_ok_and(|snapshot| snapshot.wears(dress));
        }
        match dress {
            Dress::Colors(preset) => look.wears(preset),
            Dress::Material(material) => look.material() == material,
            Dress::Fade(preset) => look.fades_like(preset),
        }
    }
}
