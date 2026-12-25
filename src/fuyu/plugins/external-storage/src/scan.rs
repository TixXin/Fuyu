use fuyu_contracts_island::Open as IslandOpen;
use fuyu_plugin::Cx;
use fuyu_plugin::api::Caller;
use fuyu_system_base::timer::{After, Cancel, Due, Every};
use fuyu_system_data::fs::Watch as FsWatch;

use crate::drives::{list_external_drives, mac_volume_names};
use crate::model::{ExternalDrive, PendingPrompt, PromptAnswer};
use crate::ops::list_directory;
use crate::page::{BANNER_ID, PAGE_ID, TRAIL_ID, build_banner, build_trail};
use crate::paths::{base_name, is_inside_root, normalize_path};
use crate::prompts::PROMPT_DURATION_MS;
use crate::services::{FsV1, IslandV1, ProcessV1, TimerV1};
use crate::{
    Act, ExternalStorage, IDLE_STOP_MS, IDLE_STOP_TIMER, MAX_RETRIES, POLL_MS, POLL_TIMER, PROMPT_TIMEOUT_TIMER,
    RETRY_MS, RETRY_TIMER, SNOOZE_PREFIX,
};

impl ExternalStorage {
    pub(crate) fn sync_trail(&self, cx: &mut Cx<Act>) {
        if self.config.show_on_bar
            && let Some(trail) = build_trail(&self.drives, cx)
        {
            cx.trail(TRAIL_ID, &trail);
        } else {
            cx.hide_trail(TRAIL_ID);
        }
    }

    pub(crate) fn sync_monitor(&mut self, cx: &mut Cx<Act>) {
        let needed = self.config.prompt_on_insert || self.visible || self.config.show_on_bar;
        if needed {
            if self.idle_stop_armed {
                self.idle_stop_armed = false;
                self.cancel_timer(IDLE_STOP_TIMER, cx);
            }
            if !self.watching {
                self.start_watching(cx);
            }
            return;
        }
        if !self.watching || self.idle_stop_armed {
            return;
        }
        self.idle_stop_armed = true;
        self.schedule_after(IDLE_STOP_TIMER, IDLE_STOP_MS, cx);
    }

    fn start_watching(&mut self, cx: &mut Cx<Act>) {
        self.watching = true;
        let timer = cx.service::<TimerV1>();
        cx.send(async move {
            timer
                .every(Caller::default(), Every { id: POLL_TIMER.to_owned(), millis: POLL_MS })
                .await
        });
        if self.is_mac() && self.mac_watch.is_none() {
            let watch = cx.watch(
                FsV1::changed(),
                FsWatch { path: "/Volumes".to_owned(), recursive: false },
                Act::VolumesChanged,
            );
            self.mac_watch = Some(watch);
        }
        self.request_scan(false, cx);
    }

    pub(crate) fn stop_watching(&mut self, cx: &mut Cx<Act>) {
        self.watching = false;
        self.idle_stop_armed = false;
        self.cancel_timer(POLL_TIMER, cx);
        self.cancel_timer(IDLE_STOP_TIMER, cx);
        if let Some(watch) = self.mac_watch.take() {
            cx.unwatch(watch);
        }
    }

    pub(crate) fn schedule_after(&self, id: &str, millis: u64, cx: &mut Cx<Act>) {
        let timer = cx.service::<TimerV1>();
        let id = id.to_owned();
        cx.send(async move {
            timer
                .after(Caller::default(), After { id, millis, notice: None })
                .await
        });
    }

    pub(crate) fn cancel_timer(&self, id: &str, cx: &mut Cx<Act>) {
        let timer = cx.service::<TimerV1>();
        let id = id.to_owned();
        cx.send(async move {
            let _ = timer.cancel(Caller::default(), Cancel { id }).await?;
            Ok(())
        });
    }

    pub(crate) fn request_scan(&mut self, polled: bool, cx: &mut Cx<Act>) {
        if self.scanning {
            if !polled {
                self.scan_again = true;
            }
            return;
        }
        self.scanning = true;
        self.scan_again = false;
        let system = self.system.clone();
        let process = cx.service::<ProcessV1>();
        let fs = cx.service::<FsV1>();
        cx.run(
            async move { list_external_drives(&system, &*process, &*fs).await },
            Act::Scanned,
        );
    }

    pub(crate) fn on_scanned(&mut self, found: Option<Vec<ExternalDrive>>, cx: &mut Cx<Act>) {
        self.scanning = false;
        let Some(next_drives) = found else {
            self.scan_failed = !self.initialized;
            if !self.initialized && self.retries < MAX_RETRIES {
                self.retries += 1;
                self.schedule_after(RETRY_TIMER, RETRY_MS, cx);
            }
            if self.scan_again {
                self.scan_again = false;
                self.request_scan(false, cx);
            }
            return;
        };
        self.scan_failed = false;
        self.retries = 0;
        let next_ids: Vec<&str> = next_drives.iter().map(|d| d.id.as_str()).collect();
        if let Some(clip) = &self.clipboard
            && !next_ids.contains(&clip.drive_id.as_str())
        {
            self.clipboard = None;
        }
        if let Some(del) = &self.pending_delete
            && !next_ids.contains(&del.drive_id.as_str())
        {
            self.pending_delete = None;
        }
        self.drives = next_drives;
        if self.is_mac() {
            let mut names: Vec<String> = self
                .drives
                .iter()
                .map(|drive| base_name(&drive.root).to_owned())
                .collect();
            names.sort();
            self.last_mac_volumes = Some(names);
        }
        let initial = !self.initialized;
        self.initialized = true;
        let effect = self
            .prompts
            .sync(&self.drives, initial, self.config.prompt_on_insert, cx.now_ms());
        for removed in &effect.removed_ids {
            self.cancel_timer(&format!("{SNOOZE_PREFIX}{removed}"), cx);
        }
        if let Some(prompt) = &effect.shown {
            self.show_prompt(prompt, cx);
        } else if effect.hide_banner {
            self.hide_prompt(cx);
        }
        self.sync_trail(cx);
        self.reload_current_dir(cx);
        if self.scan_again {
            self.scan_again = false;
            self.request_scan(false, cx);
        }
    }

    pub(crate) fn show_prompt(&self, prompt: &PendingPrompt, cx: &mut Cx<Act>) {
        cx.banner(BANNER_ID, &build_banner(prompt, cx));
        self.schedule_after(PROMPT_TIMEOUT_TIMER, PROMPT_DURATION_MS, cx);
    }

    pub(crate) fn hide_prompt(&self, cx: &mut Cx<Act>) {
        cx.hide_banner(BANNER_ID);
        self.cancel_timer(PROMPT_TIMEOUT_TIMER, cx);
    }

    pub(crate) fn reload_current_dir(&mut self, cx: &mut Cx<Act>) {
        let Some(drive) = self.active_drive().cloned() else {
            self.active_drive_id.clear();
            self.current_path.clear();
            self.can_go_up = false;
            self.breadcrumbs.clear();
            self.entries.clear();
            self.safe_for_drag = false;
            return;
        };
        let windows = self.windows();
        self.active_drive_id = drive.id.clone();
        let target = if !self.current_path.is_empty() && is_inside_root(&self.current_path, &drive.root, windows) {
            normalize_path(&self.current_path, windows)
        } else {
            normalize_path(&drive.root, windows)
        };
        self.dir_gen = self.dir_gen.wrapping_add(1);
        let seq = self.dir_gen;
        let drive_id = drive.id.clone();
        let show_hidden = self.config.show_hidden;
        let sort_by = self.config.sort_by;
        let fs = cx.service::<FsV1>();
        let timer = cx.service::<TimerV1>();
        cx.run(
            async move { list_directory(&*fs, timer, &drive, &target, show_hidden, sort_by, windows).await },
            move |view| Act::DirLoaded { seq, drive_id, view },
        );
    }

    pub(crate) fn handle_prompt_answer(&mut self, drive_id: String, answer: PromptAnswer, cx: &mut Cx<Act>) {
        self.cancel_timer(&format!("{SNOOZE_PREFIX}{drive_id}"), cx);
        let snooze_ms = u64::from(self.config.snooze_minutes) * 60_000;
        let effect = self.prompts.respond(&drive_id, answer, snooze_ms, cx.now_ms());
        if !effect.accepted {
            return;
        }
        if let Some(delay) = effect.snooze_ms {
            self.schedule_after(&format!("{SNOOZE_PREFIX}{drive_id}"), delay, cx);
        }
        if let Some(next) = &effect.next_prompt {
            self.show_prompt(next, cx);
        } else if effect.hide_banner {
            self.hide_prompt(cx);
        }
        if answer == PromptAnswer::Yes {
            if let Some(drive) = self.drives.iter().find(|d| d.id == drive_id).cloned() {
                self.active_drive_id = drive.id;
                self.current_path = drive.root;
                self.notice = None;
                self.reload_current_dir(cx);
            }
            let island = cx.service::<IslandV1>();
            cx.send(async move {
                island
                    .open(Caller::default(), IslandOpen { page: PAGE_ID.to_owned() })
                    .await
            });
        }
    }

    pub(crate) fn handle_due(&mut self, due: Due, cx: &mut Cx<Act>) {
        if due.id == POLL_TIMER {
            if !self.watching {
                return;
            }
            if self.is_mac() {
                let fs = cx.service::<FsV1>();
                cx.run(async move { mac_volume_names(&*fs).await }, Act::MacVolumesChecked);
            } else {
                self.request_scan(true, cx);
            }
            return;
        }
        if due.id == IDLE_STOP_TIMER {
            if self.idle_stop_armed && !(self.config.prompt_on_insert || self.visible || self.config.show_on_bar) {
                self.stop_watching(cx);
            }
            return;
        }
        if due.id == RETRY_TIMER {
            if !self.initialized {
                self.request_scan(false, cx);
            }
            return;
        }
        if due.id == PROMPT_TIMEOUT_TIMER {
            let (expired, next) = self.prompts.expire_current(None, cx.now_ms());
            if let Some(prompt) = &next {
                self.show_prompt(prompt, cx);
            } else if expired {
                self.hide_prompt(cx);
            }
            return;
        }
        if let Some(drive_id) = due.id.strip_prefix(SNOOZE_PREFIX)
            && let Some(prompt) =
                self.prompts
                    .due_snooze(drive_id, &self.drives, self.config.prompt_on_insert, cx.now_ms())
        {
            self.show_prompt(&prompt, cx);
        }
    }
}
