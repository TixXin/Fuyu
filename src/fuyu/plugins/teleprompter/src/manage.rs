use fuyu_plugin::api::Edit;
use fuyu_plugin::{Cx, Failure};

use crate::model::{
    MAX_SCRIPTS, PrompterScript, clean_body, clean_title, move_script, place_script, sample_scripts,
};
use crate::{Act, BODY_INPUT, Notice, Rollback, ScriptEditor, TITLE_INPUT, Teleprompter};

impl Teleprompter {
    pub(crate) fn select_script(&mut self, id: &str, cx: &mut Cx<Act>) {
        if self.file_locked || !self.loaded || self.saving {
            return;
        }
        if !self.scripts.iter().any(|item| item.id == id) {
            return;
        }
        if self.active_id.as_deref() == Some(id) && !self.playback.playing && self.playback.position_ms == 0 {
            return;
        }
        let rollback = self.snapshot_for_rollback(false);
        self.active_id = Some(id.to_owned());
        self.reset_playback(cx);
        self.persist(rollback, cx);
    }

    pub(crate) fn start_add(&mut self, open_manager: bool, cx: &mut Cx<Act>) {
        if self.file_locked || self.scripts.len() >= MAX_SCRIPTS {
            return;
        }
        if open_manager {
            self.managing = true;
        }
        self.editor = Some(ScriptEditor::default());
        self.clear_editor_inputs(cx);
    }

    pub(crate) fn start_edit(&mut self, id: &str, cx: &mut Cx<Act>) {
        if self.file_locked {
            return;
        }
        let Some(script) = self.scripts.iter().find(|item| item.id == id).cloned() else {
            return;
        };
        self.editor = Some(ScriptEditor {
            editing_id: Some(script.id),
            title: script.title,
            body: script.body,
            error: String::new(),
        });
        self.sync_editor_inputs(cx);
    }

    fn clear_editor_inputs(&self, cx: &mut Cx<Act>) {
        if let Some(surface) = cx.surface().cloned() {
            cx.edit(&surface, TITLE_INPUT, Edit::Clear);
            cx.edit(&surface, BODY_INPUT, Edit::Clear);
        }
    }

    fn sync_editor_inputs(&self, cx: &mut Cx<Act>) {
        let Some(editor) = &self.editor else {
            return;
        };
        if let Some(surface) = cx.surface().cloned() {
            cx.edit(&surface, TITLE_INPUT, Edit::Set(editor.title.clone()));
            cx.edit(&surface, BODY_INPUT, Edit::Set(editor.body.clone()));
        }
    }

    pub(crate) fn save_editor(&mut self, cx: &mut Cx<Act>) {
        if self.saving || !self.loaded {
            return;
        }
        if self.file_locked {
            self.notice = Some(Notice::FileUnreadable);
            return;
        }
        let Some(editor) = self.editor.clone() else {
            return;
        };
        let title = clean_title(&editor.title);
        let body = clean_body(&editor.body);
        if title.is_empty() && body.trim().is_empty() {
            if let Some(ed) = &mut self.editor {
                ed.error = cx.t("form.needContent").to_owned();
            }
            return;
        }
        let now = cx.now_ms();
        match editor.editing_id {
            Some(id) => {
                let Some(pos) = self.scripts.iter().position(|item| item.id == id) else {
                    return;
                };
                let rollback = self.snapshot_for_rollback(true);
                let final_title = if title.is_empty() { self.scripts[pos].title.clone() } else { title };
                self.scripts[pos].title = final_title;
                self.scripts[pos].body = body;
                self.scripts[pos].updated_at = now;
                self.sample = false;
                if let Some(ed) = &mut self.editor {
                    ed.error.clear();
                }
                self.persist(rollback, cx);
            }
            None => {
                if self.scripts.len() >= MAX_SCRIPTS {
                    if let Some(ed) = &mut self.editor {
                        ed.error = cx.tf("scripts.max", &[("max", &MAX_SCRIPTS)]);
                    }
                    return;
                }
                let rollback = self.snapshot_for_rollback(true);
                self.next_seq = self.next_seq.saturating_add(1);
                let id = format!("script-{now}-{}", self.next_seq);
                let idx_num = self.scripts.len() + 1;
                let final_title = if title.is_empty() {
                    cx.tf("scripts.defaultTitle", &[("n", &idx_num)])
                } else {
                    title
                };
                self.scripts.push(PrompterScript {
                    id: id.clone(),
                    title: final_title,
                    body,
                    updated_at: now,
                });
                self.active_id = Some(id);
                self.sample = false;
                self.reset_playback(cx);
                if let Some(ed) = &mut self.editor {
                    ed.error.clear();
                }
                self.persist(rollback, cx);
            }
        }
    }

    pub(crate) fn remove_script(&mut self, id: &str, cx: &mut Cx<Act>) {
        if self.file_locked || !self.loaded || self.saving {
            return;
        }
        if !self.scripts.iter().any(|item| item.id == id) {
            return;
        }
        let rollback = self.snapshot_for_rollback(false);
        self.scripts.retain(|item| item.id != id);
        self.sample = false;
        if self.editor.as_ref().and_then(|ed| ed.editing_id.as_deref()) == Some(id) {
            self.editor = None;
        }
        if self.active_id.as_deref() == Some(id) {
            self.active_id = self.scripts.first().map(|item| item.id.clone());
            self.reset_playback(cx);
        }
        self.persist(rollback, cx);
    }

    pub(crate) fn move_script_by(&mut self, id: &str, delta: i8, cx: &mut Cx<Act>) {
        if self.file_locked || !self.loaded || self.saving {
            return;
        }
        let Some(pos) = self.scripts.iter().position(|item| item.id == id) else {
            return;
        };
        let target = pos as isize + isize::from(delta);
        if target < 0 || target >= self.scripts.len() as isize {
            return;
        }
        let rollback = self.snapshot_for_rollback(false);
        self.scripts = move_script(&self.scripts, id, target);
        self.sample = false;
        self.persist(rollback, cx);
    }

    pub(crate) fn reorder_script(&mut self, id: &str, before: Option<&str>, cx: &mut Cx<Act>) {
        if self.file_locked || !self.loaded || self.saving {
            return;
        }
        if !self.scripts.iter().any(|item| item.id == id) {
            return;
        }
        let rollback = self.snapshot_for_rollback(false);
        self.scripts = place_script(&self.scripts, id, before);
        self.sample = false;
        self.persist(rollback, cx);
    }

    pub(crate) fn restore_samples(&mut self, cx: &mut Cx<Act>) {
        if !self.loaded || self.file_locked || self.saving {
            return;
        }
        if !self.scripts.is_empty() && !self.sample {
            return;
        }
        let rollback = self.snapshot_for_rollback(false);
        let zh = cx.locale().starts_with("zh");
        let samples = sample_scripts(zh, cx.now_ms());
        self.active_id = samples.first().map(|item| item.id.clone());
        self.scripts = samples;
        self.sample = true;
        self.reset_playback(cx);
        self.persist(rollback, cx);
    }

    pub(crate) fn on_saved(&mut self, rollback: Rollback, result: Result<(), Failure>, cx: &mut Cx<Act>) {
        self.saving = false;
        match result {
            Ok(()) => {
                self.notice = None;
                if rollback.close_editor_on_ok {
                    self.editor = None;
                }
            }
            Err(failure) => {
                self.scripts = rollback.scripts;
                self.active_id = rollback.active_id;
                self.sample = rollback.sample;
                self.playback = rollback.playback;
                self.notice = Some(Notice::SaveFailed(failure.message));
            }
        }
        self.sync_bar(cx);
    }
}
