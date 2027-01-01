use app_kit::{Lang, Theme};
use gpui::{Context, Window};

use super::{FreshSettings, List, PAGE};
use crate::{AppListEdit, AppListReceipt, AppListSave, AppListUndo, IslandError, fresh::before::Before, row};

#[derive(Clone, Copy)]
pub(super) enum Notice {
    Waiting,
    Saved,
    Undone,
    Unchanged,
    Conflict,
    Failed,
    Unverified,
    Invalid,
    Changed,
}

impl Notice {
    pub(super) fn text(self, lang: Lang) -> gpui::SharedString {
        row::say(match self {
            Self::Waiting => ("正在保存…", "Saving…"),
            Self::Saved => ("已保存", "Saved"),
            Self::Undone => ("已撤销", "Undone"),
            Self::Unchanged => ("没有变化", "No change"),
            Self::Conflict => ("名单已变，请核对后重试", "List changed. Review and retry."),
            Self::Failed => ("保存失败，请重试", "Save failed. Try again."),
            Self::Unverified => ("无法核实，请重新读取名单", "Could not verify. Reload the list."),
            Self::Invalid => ("请检查进程名、重复项和 50 项上限", "Check names, duplicates and the 50-app limit."),
            Self::Changed => ("保存后又有改动，请核对", "Changed again after saving. Check the list."),
        }, lang)
    }
}

enum Request {
    Edit(AppListEdit),
    Undo(Box<AppListUndo>),
}

impl FreshSettings {
    pub(in crate::fresh) fn edit_apps(
        &mut self, list: List, plan: impl FnOnce(&crate::IslandSnapshot, &str) -> Result<AppListEdit, IslandError>,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        if self.at != PAGE || self.apps_busy() {
            return;
        }
        let result = self.known.gestures.as_deref().filter(|_| self.apps_ready(list))
            .ok_or(IslandError::Conflict).and_then(|snapshot| plan(snapshot, &row::key(list.path())));
        match result {
            Ok(edit) => self.queue_apps(list, Request::Edit(edit), window, cx),
            Err(error) => {
                let message = match error {
                    IslandError::Invalid => Notice::Invalid,
                    IslandError::Conflict => Notice::Conflict,
                    _ => Notice::Unverified,
                };
                self.app_notice(list, message, window, cx);
                if error != IslandError::Invalid { self.reload(cx); }
            }
        }
    }

    pub(in crate::fresh) fn undo_apps(&mut self, list: List, undo: Box<AppListUndo>, window: &mut Window, cx: &mut Context<Self>) {
        self.queue_apps(list, Request::Undo(undo), window, cx);
    }

    fn app_notice(&mut self, list: List, notice: Notice, window: &mut Window, cx: &mut Context<Self>) {
        self.open_apps.notice = Some((self.changes, self.known.stamp, list, notice));
        self.fill(window, cx);
        cx.notify();
    }

    fn queue_apps(&mut self, list: List, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        self.changes += 1;
        self.problem = None;
        let serial = self.changes;
        let visit = self.open_apps.epoch;
        self.open_apps.pending = Some(serial);
        self.app_notice(list, Notice::Waiting, window, cx);
        self.save(move |source| match request {
            Request::Edit(edit) => edit.save(source),
            Request::Undo(undo) => undo.undo(),
        }, move |this, receipt, window, cx| {
            if this.open_apps.pending != Some(serial) { return; }
            this.open_apps.pending = None;
            this.open_apps.notice = None;
            if this.at != PAGE || this.open_apps.epoch != visit || this.changes != serial {
                this.reload(cx);
                return;
            }
            this.finish_apps(list, receipt, window, cx);
        }, window, cx);
    }

    fn finish_apps(&mut self, list: List, receipt: AppListReceipt, window: &mut Window, cx: &mut Context<Self>) {
        let refresh = !receipt.latest.as_ref().is_ok_and(|snapshot| snapshot.trouble.is_none() && snapshot.raw.is_ok());
        if let Ok(snapshot) = receipt.latest && !refresh {
            self.known.island.clone_from(&snapshot.shown);
            self.known.gestures = Some(std::sync::Arc::new(snapshot));
        }
        let title = list.title(Theme::of(cx).lang);
        let key = row::key(list.path());
        let message = match receipt.result {
            AppListSave::Saved(proof) => {
                self.remember(key, title, Some(Before::Apps(Box::new(proof))), cx);
                Notice::Saved
            }
            AppListSave::Undone => {
                self.apps_undone(key, title, cx);
                Notice::Undone
            }
            AppListSave::Unchanged => Notice::Unchanged,
            AppListSave::Rejected(IslandError::Conflict) => Notice::Conflict,
            AppListSave::Rejected(IslandError::Invalid) => Notice::Invalid,
            AppListSave::WriteFailed | AppListSave::Rejected(IslandError::WriteFailed) => Notice::Failed,
            AppListSave::ChangedAfterWrite => Notice::Changed,
            AppListSave::Unverified(_) | AppListSave::Rejected(_) => Notice::Unverified,
        };
        self.app_notice(list, message, window, cx);
        self.panels.look_again(cx);
        if refresh { self.reload(cx); }
    }
}
