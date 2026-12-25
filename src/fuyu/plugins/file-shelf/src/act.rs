use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fuyu_contracts_clipboard::shelf::{FileShelfV1, State};
use fuyu_contracts_island::{IslandV1, Open};
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{IconSource, Level, Trail};
use fuyu_plugin::{Cx, Env, Failure};
use fuyu_system_base::timer::{At, TimerV1};
use fuyu_system_data::archive::ArchiveV1;
use fuyu_system_data::fs::FsV1;
use fuyu_system_image::image::ImageV1;
use fuyu_system_input::clipboard::{ClipboardV1, Content, Write};
use fuyu_system_integration::shell::ShellIntegrationV1;

use crate::item::{Item, Target, Thumb, native, tidy};
use crate::shelf::{Found, MAX_ITEMS, Put};
use crate::widget::ALL;
use crate::work::{self, Made, Seen, Trouble, thumb, until_stopped};
use crate::{Act, Busy, CLEAN_TIMER, COUNT, FileShelf, Landed, Notice, PAGE, Undo};

fn now(env: &Env) -> i64 {
    i64::try_from(env.now_ms()).unwrap_or(i64::MAX)
}

fn targets(shelf: &FileShelf, cx: &Cx<Act>) -> Vec<Item> {
    let rows = cx.value::<Vec<String>>().or_else(|| cx.row().map(|row| vec![row.to_owned()]));
    let ids = rows.unwrap_or_else(|| shelf.screen.picked.clone());
    shelf.shelf.lock().items.iter().filter(|item| ids.contains(&item.id)).cloned().collect()
}

impl FileShelf {
    pub(crate) fn settle(&mut self, cx: &mut Cx<Act>) {
        self.trail(cx);
        self.arm(cx);
        self.shrink(cx);
        cx.publish(FileShelfV1::changed(), &());
    }

    pub(crate) fn trail(&self, cx: &mut Cx<Act>) {
        let count = self.shelf.lock().items.len();
        if count == 0 || !cx.setting::<bool>("showCount") {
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
            Self::drop_thumb(&item.id, cx);
        }
    }

    fn drop_thumb(id: &str, cx: &mut Cx<Act>) {
        let (fs, path) = (cx.service::<FsV1>(), thumb(id));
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

    fn dropped(&mut self, cx: &mut Cx<Act>) {
        let paths = cx.value::<Vec<String>>().unwrap_or_default();
        let given = paths.len();
        let mut good: Vec<String> = paths.iter().filter_map(|path| tidy(path)).collect();
        let refused = given - good.len();
        let over = good.len().saturating_sub(MAX_ITEMS);
        good.truncate(MAX_ITEMS);
        self.screen.query.clear();
        self.screen.pinned = false;
        let fs = cx.service::<FsV1>();
        cx.run(
            async move {
                let found = work::look(&*fs, good.clone()).await.unwrap_or_else(|failure| {
                    eprintln!("what was dropped could not be looked at: {}", failure.code);
                    let unknown = |path| Found { path, state: State::Present, folder: false, size: 0 };
                    good.into_iter().map(unknown).collect()
                });
                Landed { found, refused, over }
            },
            Act::Landed,
        );
    }

    fn put(&mut self, found: Vec<Found>, cx: &mut Cx<Act>) -> Put {
        let put = self.shelf.lock().put(found, now(cx));
        self.forget(&put.pushed_out, cx);
        put
    }

    pub(crate) fn landed(&mut self, landed: Landed, cx: &mut Cx<Act>) {
        let (missing, found): (Vec<_>, Vec<_>) = landed.found.into_iter().partition(|one| one.state == State::Missing);
        let refused = landed.refused + missing.len();
        let put = self.put(found, cx);
        let gone = put.pushed_out.len() + landed.over;
        self.screen.notice = if refused > 0 {
            Some(Notice::NotThere(refused))
        } else if gone > 0 {
            Some(Notice::Full(gone))
        } else {
            (put.fresh == 0 && !put.ids.is_empty()).then_some(Notice::Already)
        };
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

    fn remove(&mut self, items: Vec<Item>, cx: &mut Cx<Act>) {
        if items.is_empty() {
            return;
        }
        self.gone(cx);
        self.screen.picked.retain(|id| !items.iter().any(|item| &item.id == id));
        self.screen.peek = None;
        self.removals += 1;
        self.screen.undo = Some(Undo { id: format!("removed-{}", self.removals), items });
        self.settle(cx);
    }

    pub(crate) fn gone(&mut self, cx: &mut Cx<Act>) {
        if let Some(undo) = self.screen.undo.take() {
            self.forget(&undo.items, cx);
        }
    }

    pub(crate) fn shrunk(&mut self, id: &str, made: bool, cx: &mut Cx<Act>) {
        self.shrinking = false;
        let thumb = if made { Thumb::Made } else { Thumb::Failed };
        let undo = self.screen.undo.iter_mut().flat_map(|undo| &mut undo.items).find(|item| item.id == id);
        if let Some(item) = undo {
            item.thumb = thumb;
        } else if !self.shelf.lock().set_thumb(id, thumb) && made {
            Self::drop_thumb(id, cx);
        }
        self.shrink(cx);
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

    fn copy_path(&mut self, cx: &mut Cx<Act>) {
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
            |seen| Act::Did(seen, Some(Notice::Copied)),
        );
    }

    pub(crate) fn user(&mut self, act: Act, cx: &mut Cx<Act>) {
        self.screen.notice = None;
        match act {
            Act::Search => self.screen.query = cx.value().unwrap_or_default(),
            Act::Filter => self.screen.pinned = cx.value::<String>().as_deref() == Some("pinned"),
            Act::Layout => {
                self.grid = !self.grid;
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
            Act::Dropped => self.dropped(cx),
            Act::Open => {
                let open = work::open(cx.service::<FsV1>(), cx.service::<ShellIntegrationV1>(), targets(self, cx));
                cx.run(open, |seen| Act::Did(seen, None));
            }
            Act::Folder => {
                let show = work::show_in_folder(cx.service::<FsV1>(), cx.service::<ShellIntegrationV1>(), targets(self, cx));
                cx.run(show, |seen| Act::Did(seen, None));
            }
            Act::Copy => {
                let copy = work::copy(cx.service::<FsV1>(), cx.service::<ClipboardV1>(), targets(self, cx));
                cx.run(copy, |seen| Act::Did(seen, Some(Notice::Copied)));
            }
            Act::CopyPath => self.copy_path(cx),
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
                self.remove(taken, cx);
            }
            Act::Dragged => {
                let ids = cx.value::<Vec<String>>().unwrap_or_default();
                if cx.setting::<bool>("removeAfterDragOut") {
                    let all = ids.iter().any(|id| id == ALL);
                    let went = |item: &Item| if all { item.state == State::Present } else { ids.contains(&item.id) };
                    let taken = self.shelf.lock().take(|item| !item.pinned && went(item));
                    self.remove(taken, cx);
                }
            }
            Act::Page => {
                let island = cx.service::<IslandV1>();
                cx.send(async move { island.open(Caller::default(), Open { page: PAGE.to_owned() }).await });
            }
            Act::ClearMissing => {
                let taken = self.shelf.lock().take(|item| item.state == State::Missing);
                self.remove(taken, cx);
            }
            Act::Clear => {
                let taken = self.shelf.lock().take(|_| true);
                self.remove(taken, cx);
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
