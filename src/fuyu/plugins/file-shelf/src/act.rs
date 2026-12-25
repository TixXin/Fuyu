use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fuyu_contracts_capture::actions::Run as ShotRun;
use fuyu_contracts_clipboard::shelf::{FileShelfV1, State};
use fuyu_contracts_island::Open;
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{IconSource, Level, Trail};
use fuyu_plugin::{Cx, Env, Failure, Point};
use fuyu_system_base::timer::{After, At, TimerV1};
use fuyu_system_data::archive::ArchiveV1;
use fuyu_system_input::clipboard::{Content, Write};

use crate::item::{Item, Target, Thumb, key, native, tidy};
use crate::old::Old;
use crate::services::{ClipboardV1, FsV1, ImageV1, IslandV1, ShellIntegrationV1};
use crate::shelf::{Found, MAX_ITEMS, MIN_ITEMS, Put};
use crate::shots::{self, CopiedShot, PLUGIN_ID, SHOT_ACTION};
use crate::widget::ALL;
use crate::work::{self, Made, Seen, Trouble, thumb, until_stopped};
use crate::{Act, Busy, CLEAN_TIMER, COUNT, FileShelf, Landed, Notice, PAGE, UNDO_SECONDS, UNDO_TIMER, Undo};

const MAX_DROP_SCAN: usize = 1_000;

fn now(env: &Env) -> i64 {
    i64::try_from(env.now_ms()).unwrap_or(i64::MAX)
}

fn on_widget(cx: &Cx<Act>) -> bool {
    cx.surface().is_some_and(|surface| surface.point == Point::Widget)
}

fn targets(shelf: &FileShelf, cx: &Cx<Act>) -> Vec<Item> {
    let rows = cx.value::<Vec<String>>().or_else(|| cx.row().map(|row| vec![row.to_owned()]));
    let ids = rows.unwrap_or_else(|| shelf.screen.picked.clone());
    shelf.shelf.lock().items.iter().filter(|item| ids.contains(&item.id)).cloned().collect()
}

impl FileShelf {
    pub(crate) fn set_notice(&mut self, widget: bool, notice: Option<Notice>) {
        if widget {
            self.screen.widget_notice = notice;
        } else {
            self.screen.notice = notice;
        }
    }

    pub(crate) fn keep_picked(&mut self) {
        let shelf = self.shelf.lock();
        let pinned_only = self.screen.pinned;
        self.screen.picked.retain(|id| {
            shelf.items.iter().any(|item| &item.id == id && (!pinned_only || item.pinned))
        });
    }

    pub(crate) fn settle(&mut self, cx: &mut Cx<Act>) {
        self.keep_picked();
        self.trail(cx);
        self.arm(cx);
        self.shrink(cx);
        cx.publish(FileShelfV1::changed(), &());
    }

    pub(crate) fn trail(&self, cx: &mut Cx<Act>) {
        let count = self.shelf.lock().items.len();
        let show = self.show_count_override.unwrap_or_else(|| cx.setting::<bool>("showCount"));
        if count == 0 || !show {
            cx.hide_trail(COUNT);
            return;
        }
        let trail = Trail {
            icon: Some(IconSource::Name("inbox".to_owned())),
            text: count.to_string(),
            name: cx.tf("bar.name", &[("n", &count)]),
            level: Level::Ambient,
            ..Trail::default()
        };
        cx.trail(COUNT, &trail);
    }

    pub(crate) fn arm(&mut self, cx: &mut Cx<Act>) {
        let next = self.shelf.lock().next_clean();
        if let Some(at_ms) = next.filter(|_| next != self.armed) {
            let timer = cx.service::<TimerV1>();
            let request = At { id: CLEAN_TIMER.to_owned(), at_ms, notice: None };
            cx.send(async move { timer.at(Caller::default(), request).await });
        }
        self.armed = next;
    }

    pub(crate) fn shrink(&mut self, cx: &mut Cx<Act>) {
        if self.shrinking || !self.swept {
            return;
        }
        let next = self.shelf.lock().items.iter().find(|item| item.wants_thumb()).map(|item| (item.id.clone(), item.path.clone()));
        if let Some((id, path)) = next {
            self.shrinking = true;
            cx.run(work::shrink(cx.service::<ImageV1>(), id, path), |(id, made)| Act::Shrunk(id, made));
        }
    }

    pub(crate) fn forget(&self, items: &[Item], cx: &mut Cx<Act>) {
        for item in items.iter().filter(|item| item.thumb == Thumb::Made) {
            Self::drop_file(thumb(&item.id), cx);
        }
        let data_dir = cx.data_dir().to_owned();
        let unheld = shots::unheld(items, &self.shelf.lock().items, &data_dir);
        for path in unheld {
            Self::drop_file(path, cx);
        }
    }

    fn drop_file(path: String, cx: &mut Cx<Act>) {
        let fs = cx.service::<FsV1>();
        cx.send(async move {
            work::remove(&*fs, path).await;
            Ok(())
        });
    }

    pub(crate) fn clean(&mut self, cx: &mut Cx<Act>) -> bool {
        let gone = self.shelf.lock().clean(now(cx));
        self.forget(&gone, cx);
        self.screen.picked.retain(|id| !gone.iter().any(|item| &item.id == id));
        !gone.is_empty()
    }

    pub(crate) fn look(&mut self, cx: &mut Cx<Act>) {
        let paths: Vec<String> = self.shelf.lock().items.iter().map(|item| item.path.clone()).collect();
        if self.looking || paths.is_empty() {
            return;
        }
        self.looking = true;
        let fs = cx.service::<FsV1>();
        cx.run(async move { work::look(&*fs, paths).await }, Act::Looked);
    }

    fn dropped(&mut self, widget: bool, cx: &mut Cx<Act>) {
        let paths = cx.value::<Vec<String>>().unwrap_or_default();
        let mut refused = 0_usize;
        let mut seen = BTreeSet::new();
        let mut good = Vec::new();
        for path in &paths {
            match tidy(path) {
                Some(clean) => {
                    if seen.insert(key(&clean)) {
                        good.push(clean);
                    }
                }
                None => refused += 1,
            }
        }
        let scanned_over = good.len().saturating_sub(MAX_DROP_SCAN);
        good.truncate(MAX_DROP_SCAN);
        let over = good.len().saturating_sub(MAX_ITEMS) + scanned_over;
        good.truncate(MAX_ITEMS);
        if !widget {
            self.screen.query.clear();
            self.screen.pinned = false;
        }
        let fs = cx.service::<FsV1>();
        cx.run(
            async move {
                let found = work::look(&*fs, good.clone()).await.unwrap_or_else(|failure| {
                    eprintln!("what was dropped could not be looked at: {}", failure.code);
                    let unknown = |path| Found { path, state: State::Present, folder: false, size: 0, remote: true };
                    good.into_iter().map(unknown).collect()
                });
                Landed { found, refused, over }
            },
            move |landed| Act::Landed(landed, widget),
        );
    }

    fn put(&mut self, found: Vec<Found>, cx: &mut Cx<Act>) -> Put {
        let put = self.shelf.lock().put(found, now(cx));
        self.forget(&put.pushed_out, cx);
        self.keep_picked();
        put
    }

    pub(crate) fn landed(&mut self, landed: Landed, widget: bool, cx: &mut Cx<Act>) {
        let (missing, found): (Vec<_>, Vec<_>) = landed.found.into_iter().partition(|one| one.state == State::Missing);
        let refused = landed.refused + missing.len();
        let put = self.put(found, cx);
        let gone = put.pushed_out.len() + landed.over;
        let notice = if refused > 0 {
            Some(Notice::NotThere(refused))
        } else if gone > 0 {
            Some(Notice::Full(gone))
        } else {
            (put.fresh == 0 && !put.ids.is_empty()).then_some(Notice::Already)
        };
        self.set_notice(widget, notice);
        self.look(cx);
        self.settle(cx);
    }

    pub(crate) fn looked(&mut self, found: Result<Vec<Found>, Failure>, cx: &mut Cx<Act>) {
        self.looking = false;
        match found {
            Ok(found) => self.note(&found, cx),
            Err(failure) => eprintln!("the files could not be looked at: {}", failure.code),
        }
    }

    pub(crate) fn note(&mut self, found: &[Found], cx: &mut Cx<Act>) {
        let changed = self.shelf.lock().note(found);
        if self.clean(cx) || changed {
            self.settle(cx);
        } else {
            self.shrink(cx);
        }
    }

    fn remove(&mut self, items: Vec<Item>, arm_timer: bool, cx: &mut Cx<Act>) {
        if items.is_empty() {
            return;
        }
        self.gone(cx);
        self.screen.picked.retain(|id| !items.iter().any(|item| &item.id == id));
        self.screen.peek = None;
        self.removals += 1;
        let at_ms = now(cx);
        self.screen.undo = Some(Undo { id: format!("removed-{}", self.removals), items, at_ms });
        if arm_timer {
            let timer = cx.service::<TimerV1>();
            let after = After { id: UNDO_TIMER.to_owned(), millis: u64::from(UNDO_SECONDS) * 1_000, notice: None };
            cx.send(async move { timer.after(Caller::default(), after).await });
        }
        self.settle(cx);
    }

    pub(crate) fn expire_undo(&mut self, cx: &mut Cx<Act>) {
        let expired = self.screen.undo.as_ref().is_some_and(|undo| {
            now(cx).saturating_sub(undo.at_ms) >= i64::from(UNDO_SECONDS) * 1_000
        });
        if expired {
            self.gone(cx);
        }
    }

    pub(crate) fn gone(&mut self, cx: &mut Cx<Act>) {
        if let Some(undo) = self.screen.undo.take() {
            self.forget(&undo.items, cx);
        }
    }

    pub(crate) fn shrunk(&mut self, id: &str, made: bool, cx: &mut Cx<Act>) {
        self.shrinking = false;
        let kind = if made { Thumb::Made } else { Thumb::Failed };
        let undo = self.screen.undo.iter_mut().flat_map(|undo| &mut undo.items).find(|item| item.id == id);
        if let Some(item) = undo {
            item.thumb = kind;
        } else if !self.shelf.lock().set_thumb(id, kind) && made {
            Self::drop_file(thumb(id), cx);
        }
        self.shrink(cx);
    }

    pub(crate) fn offer_shot(&mut self, cx: &mut Cx<Act>) {
        cx.locale().clone_into(&mut self.offered_locale);
        shots::offer(cx);
    }

    pub(crate) fn queue_shot(&mut self, run: ShotRun, cx: &mut Cx<Act>) {
        if !run.is_for(PLUGIN_ID, SHOT_ACTION) {
            return;
        }
        self.pending_shots.push_back(run);
        self.next_shot(cx);
    }

    pub(crate) fn next_shot(&mut self, cx: &mut Cx<Act>) {
        if !self.swept || self.taking_shot {
            return;
        }
        let Some(run) = self.pending_shots.pop_front() else {
            return;
        };
        self.taking_shot = true;
        let data_dir = cx.data_dir().to_owned();
        let source_key = tidy(&run.picture.path).map(|p| key(&p));
        let (reuse, taken) = {
            let shelf = self.shelf.lock();
            let reuse = source_key.as_deref().and_then(|wanted| {
                shelf
                    .items
                    .iter()
                    .find(|item| !item.origin.is_empty() && key(&item.origin) == wanted)
                    .and_then(|item| shots::own_shot_name(&item.path, &data_dir))
            });
            let undo_items = self.screen.undo.iter().flat_map(|undo| &undo.items);
            let taken: Vec<String> = shelf
                .items
                .iter()
                .chain(undo_items)
                .filter_map(|item| shots::own_shot_name(&item.path, &data_dir))
                .collect();
            (reuse, taken)
        };
        let run_id = run.run;
        let work = shots::copy(cx.service::<FsV1>(), cx.service::<ImageV1>(), run, reuse, taken, data_dir);
        cx.run(work, move |outcome| Act::ShotCopied(run_id, outcome));
    }

    pub(crate) fn shot_copied(&mut self, run_id: u64, outcome: Result<CopiedShot, Failure>, cx: &mut Cx<Act>) {
        self.taking_shot = false;
        match outcome {
            Ok(copied) => {
                let found = Found { path: copied.path, state: State::Present, folder: false, size: copied.size, remote: copied.remote };
                let put = self.put(vec![found], cx);
                if let Some(id) = put.ids.first() {
                    self.shelf.lock().set_origin(id, copied.origin);
                }
                self.settle(cx);
                shots::report(run_id, None, cx.t("shot.done").to_owned(), cx);
            }
            Err(failure) => {
                eprintln!("a screenshot could not be put on the shelf: {}", failure.code);
                let key = if failure.is(Failure::NOT_FOUND) { "shot.missing" } else { "shot.failed" };
                shots::report(run_id, Some(cx.t(key).to_owned()), String::new(), cx);
            }
        }
        self.next_shot(cx);
    }

    pub(crate) fn old_read(&mut self, found: Result<Option<Old>, Failure>, cx: &mut Cx<Act>) {
        if self.imported {
            return;
        }
        let old = match found {
            Ok(Some(old)) => old,
            Ok(None) => return,
            Err(failure) => {
                eprintln!("the old file shelf could not be read: {}", failure.code);
                return;
            }
        };
        self.imported = true;
        if old.items.is_none() && old.grid.is_none() && old.written.is_empty() {
            return;
        }
        if !self.layout_chosen
            && let Some(grid) = old.grid
        {
            self.grid = grid;
        }
        for written in &old.written {
            let Some(val) = old.carried.get(written) else { continue };
            match written.as_str() {
                "maxItems" => {
                    if let Some(max) = val.as_u64() {
                        self.shelf.lock().rules.max = (max as usize).clamp(MIN_ITEMS, MAX_ITEMS);
                    }
                }
                "autoCleanupDays" => {
                    if let Some(days) = val.as_u64().and_then(|d| u32::try_from(d).ok()) {
                        self.shelf.lock().rules.days = days;
                    }
                }
                "removeMissing" => {
                    if let Some(flag) = val.as_bool() {
                        self.shelf.lock().rules.drops_missing = flag;
                    }
                }
                "showCount" => {
                    self.show_count_override = val.as_bool();
                }
                _ => {}
            }
        }
        let added = match old.items {
            Some(items) => {
                let skip = self.screen.undo.as_ref().map_or(&[][..], |undo| undo.items.as_slice());
                self.shelf.lock().adopt_old(items, skip)
            }
            None => 0,
        };
        self.clean(cx);
        if added > 0 {
            cx.start_afresh(true);
        }
        self.settle(cx);
    }

    fn begin(&mut self) -> Option<Arc<AtomicBool>> {
        if self.screen.busy.is_some() {
            return None;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.screen.busy = Some(Busy { files: 0, of: 0, stop: Arc::clone(&stop) });
        Some(stop)
    }

    fn convert(&mut self, target: Target, cx: &mut Cx<Act>) {
        let items: Vec<Item> = targets(self, cx).into_iter().filter(|item| target.takes(item)).collect();
        if items.is_empty() {
            return;
        }
        if let Some(stop) = self.begin() {
            let made = work::convert(cx.service::<FsV1>(), cx.service::<ImageV1>(), items, target);
            cx.run(until_stopped(stop, made), Act::Made);
        }
    }

    fn pack(&mut self, cx: &mut Cx<Act>) {
        let items = targets(self, cx);
        if items.is_empty() {
            return;
        }
        if let Some(stop) = self.begin() {
            let made = work::pack(cx.service::<FsV1>(), cx.service::<ArchiveV1>(), items, cx.handle());
            cx.run(until_stopped(stop, made), Act::Made);
        }
    }

    pub(crate) fn made(&mut self, seen: Seen<Made>, cx: &mut Cx<Act>) {
        self.screen.busy = None;
        self.shelf.lock().note(&seen.found);
        match seen.done {
            Ok(made) => {
                self.put(made.files, cx);
                self.screen.notice = (made.of_left_out > 0).then_some(Notice::LeftOut(made.left_out, made.of_left_out));
            }
            Err(trouble) => self.screen.notice = Some(Notice::Trouble(trouble)),
        }
        self.clean(cx);
        self.settle(cx);
    }

    fn copy_path(&mut self, widget: bool, cx: &mut Cx<Act>) {
        let paths: Vec<String> = targets(self, cx).iter().map(|item| native(&item.path)).collect();
        if paths.is_empty() {
            return;
        }
        let clipboard = cx.service::<ClipboardV1>();
        let request = Write { content: Content::text(paths.join("\n")), unrecorded: false };
        cx.run(
            async move {
                let done = clipboard.write(Caller::default(), request).await.map_err(|_| Trouble::Failed);
                Seen { found: Vec::new(), done }
            },
            move |seen| Act::Did(seen, Some(Notice::Copied), widget),
        );
    }

    pub(crate) fn user(&mut self, act: Act, cx: &mut Cx<Act>) {
        let widget = on_widget(cx);
        if !matches!(act, Act::Peek | Act::Picked) {
            self.set_notice(widget, None);
        }
        match act {
            Act::Search => self.screen.query = cx.value().unwrap_or_default(),
            Act::Filter => {
                self.screen.pinned = cx.value::<String>().as_deref() == Some("pinned");
                self.keep_picked();
            }
            Act::Layout => {
                self.grid = !self.grid;
                self.layout_chosen = true;
                self.screen.picked.clear();
                self.screen.peek = None;
            }
            Act::Picked => self.screen.picked = cx.value().unwrap_or_default(),
            Act::Peek => self.screen.peek = cx.row().filter(|_| cx.value() == Some(true)).map(str::to_owned),
            Act::Rename => {
                if let (Some(id), Some(name)) = (cx.row(), cx.value::<String>()) {
                    self.shelf.lock().call(id, &name);
                }
            }
            Act::Dropped => self.dropped(widget, cx),
            Act::Open => {
                let open = work::open(cx.service::<FsV1>(), cx.service::<ShellIntegrationV1>(), targets(self, cx));
                cx.run(open, move |seen| Act::Did(seen, None, widget));
            }
            Act::Folder => {
                let show = work::show_in_folder(cx.service::<FsV1>(), cx.service::<ShellIntegrationV1>(), targets(self, cx));
                cx.run(show, move |seen| Act::Did(seen, None, widget));
            }
            Act::Copy => {
                let copy = work::copy(cx.service::<FsV1>(), cx.service::<ClipboardV1>(), targets(self, cx));
                cx.run(copy, move |seen| Act::Did(seen, Some(Notice::Copied), widget));
            }
            Act::CopyPath => self.copy_path(widget, cx),
            Act::Convert(target) => self.convert(target, cx),
            Act::Pack => self.pack(cx),
            Act::Stop => {
                if let Some(busy) = &self.screen.busy {
                    busy.stop.store(true, Ordering::Relaxed);
                }
            }
            Act::Pin(pinned) => {
                let ids: Vec<String> = targets(self, cx).into_iter().map(|item| item.id).collect();
                self.shelf.lock().pin(&ids, pinned);
                self.clean(cx);
                self.settle(cx);
            }
            Act::Remove => {
                let ids: Vec<String> = targets(self, cx).into_iter().map(|item| item.id).collect();
                let taken = self.shelf.lock().take(|item| ids.contains(&item.id));
                self.remove(taken, false, cx);
            }
            Act::Dragged => {
                let ids = cx.value::<Vec<String>>().unwrap_or_default();
                if cx.setting::<bool>("removeAfterDragOut") {
                    let all = ids.iter().any(|id| id == ALL);
                    let went = |item: &Item| if all { item.state == State::Present } else { ids.contains(&item.id) };
                    let taken = self.shelf.lock().take(|item| !item.pinned && went(item));
                    self.remove(taken, widget, cx);
                }
            }
            Act::Page => {
                let island = cx.service::<IslandV1>();
                cx.send(async move { island.open(Caller::default(), Open { page: PAGE.to_owned() }).await });
            }
            Act::ClearMissing => {
                let taken = self.shelf.lock().take(|item| item.state == State::Missing);
                self.remove(taken, false, cx);
            }
            Act::Clear => {
                let taken = self.shelf.lock().take(|_| true);
                self.remove(taken, false, cx);
            }
            Act::Undo => {
                if let Some(undo) = self.screen.undo.take() {
                    self.shelf.lock().restore(undo.items);
                    self.settle(cx);
                }
            }
            _ => {}
        }
    }
}
