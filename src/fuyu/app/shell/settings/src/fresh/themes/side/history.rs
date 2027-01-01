use gpui::{Context, Window};

use super::{Basis, FreshSettings, LookError, Outcome, Pending, SideReceipt, SideSave, SideUndo, Target, Work};
use crate::fresh::{themes::Worn, undo::{MOST, UndoOf}};

pub(super) struct Step {
    stamp: u64,
    pub(super) target: Target,
    proof: Option<SideUndo>,
}

impl FreshSettings {
    pub(super) fn side_step(&self) -> Option<&Step> {
        let stamp = self.undos.dress_stamp()?;
        self.appearance.sides.steps.iter().find(|step| step.stamp == stamp)
    }

    pub(in crate::fresh) fn dress_eligible(&self) -> bool {
        let Some(step) = self.side_step() else { return true };
        !self.worn.busy() && self.flushing.is_none() && !self.appearance.sides.busy()
            && step.proof.as_ref().zip(self.known.look.snapshot()).is_some_and(|(proof, now)| proof.is_current(now))
    }

    pub(in crate::fresh) fn undo_confirmed_dress(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(stamp) = self.undos.dress_stamp() else { return };
        let Some(step) = self.appearance.sides.steps.iter_mut().find(|step| step.stamp == stamp) else {
            self.undo_dress(window, cx);
            return;
        };
        let Some(proof) = step.proof.take() else { return };
        let target = step.target.clone();
        self.save_side(target, Basis::Undo(stamp), Work::Undo(proof), window, cx);
    }

    pub(super) fn accept_receipt(
        &mut self, item: &Pending, receipt: SideReceipt, retained: Option<SideUndo>, here: bool,
    ) -> Outcome {
        let SideReceipt { result, latest } = receipt;
        if let Basis::Undo(stamp) = item.basis
            && here && self.undos.dress_stamp() == Some(stamp)
            && let Some(step) = self.appearance.sides.steps.last_mut().filter(|step| step.stamp == stamp)
        {
            if matches!(result, SideSave::Undone) && latest.is_ok() {
                self.appearance.sides.steps.pop();
                self.dresses.pop();
                self.undid(UndoOf::Dress);
            } else {
                step.proof = retained;
            }
        }
        match result {
            SideSave::Saved(proof) => {
                let Basis::Apply(before) = &item.basis else { return Outcome::Unknown };
                let Ok(now) = latest else { return Outcome::Unknown };
                if !proof.is_current(&now) {
                    return Outcome::Changed;
                }
                if here {
                    self.dresses.push(Worn {
                        before: (**before).clone(),
                        after: now.settings().clone(),
                        prior: None,
                    });
                    let extra = self.dresses.len().saturating_sub(MOST);
                    self.dresses.drain(..extra);
                    self.can_undo(UndoOf::Dress);
                    let steps = &mut self.appearance.sides.steps;
                    steps.push(Step { stamp: self.undo_stamp, target: item.target.clone(), proof: Some(proof) });
                    steps.drain(..steps.len().saturating_sub(MOST));
                }
                Outcome::Saved
            }
            SideSave::Unchanged => Outcome::Same,
            SideSave::Undone if item.undo() && latest.is_ok() => Outcome::Undone,
            SideSave::Rejected(error) => Outcome::Rejected(error),
            SideSave::WriteFailed => Outcome::Rejected(LookError::WriteFailed),
            SideSave::ChangedAfterWrite => Outcome::Changed,
            SideSave::Unverified(_) | SideSave::Undone => Outcome::Unknown,
        }
    }
}
