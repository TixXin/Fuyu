use std::collections::HashSet;

use fuyu_contracts_capture::actions::{MAX_TEXT, Picture, Place, RUN_MS, Run, ScreenshotActionsV1};
use fuyu_plugin::Cx;
use fuyu_plugin::api::Caller;
use fuyu_system_base::blob::{BlobV1, Id, Save};
use fuyu_system_base::timer::{After, Cancel, TimerV1};
use fuyu_system_capture::pick::Shot;
use fuyu_system_capture::screen::Point;
use fuyu_system_data::fs::{At, FsV1, Kind, Remove};
use fuyu_system_image::Source;
use fuyu_system_image::image::ImageV1;
use fuyu_system_image::ocr::{Look, OcrV1};

use crate::actions::{PreparedRun, RunSlot, TMP_FOLDER, timer_id};
use crate::history::{self, Entry, FOLDER, full_path};
use crate::notice::CardInfo;
use crate::save::{self, Origin};
use crate::{Act, Screenshot, deliver};

impl Screenshot {
    pub(crate) fn sweep_tmp(&self, cx: &mut Cx<Act>) {
        let fs = cx.service::<FsV1>();
        let book = self.actions.clone();
        cx.send(async move {
            let Ok(listing) = fs.list(Caller::default(), At::new(TMP_FOLDER.to_owned())).await else {
                return Ok(());
            };
            let active: HashSet<String> = book.lock().runs.values().filter_map(|slot| slot.tmp_file.clone()).collect();
            for item in listing.entries {
                let rel = format!("{TMP_FOLDER}/{}", item.name);
                if !active.contains(&rel) {
                    let remove = Remove::new(rel).with_recursive(item.kind == Kind::Dir).with_permanent(true);
                    let _ = fs.remove(Caller::default(), remove).await;
                }
            }
            Ok(())
        });
    }

    pub(crate) fn remove_tmp(tmp_file: Option<String>, cx: &mut Cx<Act>) {
        let Some(path) = tmp_file else { return };
        let fs = cx.service::<FsV1>();
        cx.send(async move {
            match fs.remove(Caller::default(), Remove::new(path).with_recursive(false).with_permanent(true)).await {
                Err(failure) if failure.code != fuyu_plugin::Failure::NOT_FOUND => Err(failure),
                _ => Ok(()),
            }
        });
    }

    pub(crate) fn cancel_run_timer(run: u64, cx: &mut Cx<Act>) {
        let timer = cx.service::<TimerV1>();
        cx.send(async move { timer.cancel(Caller::default(), Cancel::new(timer_id(run))).await.map(drop) });
    }

    fn is_action_busy(&self, key: &(String, String, String)) -> bool {
        if self.preparing.contains(key) {
            return true;
        }
        self.actions
            .lock()
            .runs
            .values()
            .any(|slot| (slot.path.as_str(), slot.plugin.as_str(), slot.action.as_str()) == (key.0.as_str(), key.1.as_str(), key.2.as_str()))
    }

    pub(crate) fn run_toolbar_action(&mut self, session: u64, plugin: &str, action: &str, shot: Shot, origin: Origin, cx: &mut Cx<Act>) {
        let Some(found) = self.actions.lock().find_live(plugin, action, Place::Toolbar) else {
            self.release(shot.blob, cx);
            self.go_on(session, String::new(), cx);
            return;
        };
        self.last.remember(&shot.display, shot.area);
        self.close(session, cx);
        self.hide_card(cx);
        let run = self.actions.lock().alloc_run();
        let wanted = save::Wanted {
            folder: self.setting(cx, "saveFolder"),
            folder_name: cx.t("save.folderName").to_owned(),
            format: self.setting(cx, "saveFormat"),
            template: self.setting(cx, "fileName"),
            local_ms: cx.local_ms(),
            origin: origin.clone(),
        };
        let (entry, guard) = self.new_entry(shot.area, &wanted, cx);
        let (rel, tmp_file) = match &entry {
            Some(entry) => (entry.file(), None),
            None => {
                let rel = format!("{TMP_FOLDER}/run-{run}.png");
                (rel.clone(), Some(rel))
            }
        };
        let path = full_path(cx.data_dir(), &rel);
        let key = (path.clone(), plugin.to_owned(), action.to_owned());
        self.preparing.insert(key.clone());
        let (fs, blobs, ocr, image) = (cx.service::<FsV1>(), cx.service::<BlobV1>(), cx.service::<OcrV1>(), cx.service::<ImageV1>());
        let (plugin, action) = (plugin.to_owned(), action.to_owned());
        let reads_text = found.reads_text;
        let side = |length: i32| u32::try_from(length).unwrap_or(0);
        let (mut width, mut height) = (side(shot.area.width), side(shot.area.height));
        let at = Some(Point::new(shot.area.x, shot.area.y));
        let blob = shot.blob;
        cx.run(
            async move {
                let folder = if tmp_file.is_some() { TMP_FOLDER } else { FOLDER };
                let saved = match fs.create_dir(Caller::default(), At::new(folder.to_owned())).await {
                    Ok(()) => blobs.save(Caller::default(), Save::new(blob, rel)).await.map(drop),
                    Err(failure) => Err(failure),
                };
                let mut entry = entry;
                let text = if saved.is_ok() && reads_text {
                    match ocr.recognize(Caller::default(), Look::new(Source::Blob(blob)).with_region(None)).await {
                        Ok(recognized) => {
                            if let Some(item) = &mut entry {
                                item.text = Some(recognized.text.chars().take(history::MAX_TEXT).collect());
                            }
                            recognized.text.chars().take(MAX_TEXT).collect()
                        }
                        Err(_) => String::new(),
                    }
                } else {
                    String::new()
                };
                let _ = blobs.release(Caller::default(), Id::new(blob)).await;
                if saved.is_ok() {
                    let known = entry.clone().unwrap_or(Entry { width, height, ..Entry::default() });
                    let sized = deliver::measured(&*image, known, path.clone()).await;
                    (width, height) = (sized.width, sized.height);
                    entry = entry.map(|_| sized);
                }
                let picture = saved.map(|()| Picture::new().with_path(path).with_width(width).with_height(height).with_at(at).with_app(origin.app).with_title(origin.title).with_text(text));
                if picture.is_err() {
                    entry = None;
                }
                PreparedRun { run, plugin, action, place: Place::Toolbar, key, entry, tmp_file, card: None, picture, _guard: guard }
            },
            |prepared| Act::PreparedRun(Box::new(prepared)),
        );
    }

    pub(crate) fn run_card_action(&mut self, plugin: String, action: String, cx: &mut Cx<Act>) {
        let Some(card) = self.card.clone() else { return };
        let Some(path) = card.file.clone() else { return };
        let Some(found) = self.actions.lock().find_live(&plugin, &action, Place::Card) else { return };
        let history_name = card.history_name.clone();
        let (width, height, origin) = (card.width, card.height, card.origin.clone());
        self.start_existing_action(Place::Card, plugin, action, found.reads_text, path, history_name.as_deref(), width, height, origin, Some(card), cx);
    }

    pub(crate) fn run_history_action(&mut self, name: String, plugin: String, action: String, cx: &mut Cx<Act>) {
        let Some(entry) = self.history.iter().find(|entry| entry.name == name).cloned() else { return };
        let Some(found) = self.actions.lock().find_live(&plugin, &action, Place::History) else { return };
        let path = full_path(cx.data_dir(), &entry.file());
        let origin = Origin { app: entry.app, title: entry.title };
        self.start_existing_action(Place::History, plugin, action, found.reads_text, path, Some(&entry.name), entry.width, entry.height, origin, None, cx);
    }

    #[allow(clippy::too_many_arguments)]
    fn start_existing_action(
        &mut self,
        place: Place,
        plugin: String,
        action: String,
        reads_text: bool,
        path: String,
        history_name: Option<&str>,
        width: u32,
        height: u32,
        origin: Origin,
        card: Option<CardInfo>,
        cx: &mut Cx<Act>,
    ) {
        let key = (path.clone(), plugin.clone(), action.clone());
        if self.is_action_busy(&key) {
            return;
        }
        let cached = history_name
            .and_then(|name| self.history.iter().find(|entry| entry.name == name))
            .and_then(|entry| entry.text.as_deref())
            .filter(|text| text.chars().count() < history::MAX_TEXT && !text.ends_with(history::CUT));
        let run = self.actions.lock().alloc_run();
        if !reads_text || cached.is_some() {
            let text = if reads_text { cached.unwrap_or_default().chars().take(MAX_TEXT).collect() } else { String::new() };
            let picture = Picture::new().with_path(path.clone()).with_width(width).with_height(height).with_at(None).with_app(origin.app).with_title(origin.title).with_text(text);
            return self.emit_run(run, plugin, action, place, picture, None, card, cx);
        }
        self.preparing.insert(key.clone());
        let ocr = cx.service::<OcrV1>();
        cx.run(
            async move {
                let look = Look::new(Source::Path(path.clone())).with_region(None);
                let text = ocr.recognize(Caller::default(), look).await.map(|r| r.text.chars().take(MAX_TEXT).collect()).unwrap_or_default();
                let picture = Ok(Picture::new().with_path(path).with_width(width).with_height(height).with_at(None).with_app(origin.app).with_title(origin.title).with_text(text));
                PreparedRun { run, plugin, action, place, key, entry: None, tmp_file: None, card, picture, _guard: None }
            },
            |prepared| Act::PreparedRun(Box::new(prepared)),
        );
    }

    pub(crate) fn prepared_run(&mut self, prepared: PreparedRun, cx: &mut Cx<Act>) {
        self.preparing.remove(&prepared.key);
        if let Some(entry) = prepared.entry {
            self.history.retain(|known| known.name != entry.name);
            self.history.insert(0, entry);
            self.prune(cx);
            self.read_next(cx);
        }
        let picture = match prepared.picture {
            Ok(picture) => picture,
            Err(failure) => {
                eprintln!("the picture for an action was not prepared: {failure}");
                Self::remove_tmp(prepared.tmp_file, cx);
                let message = cx.t("notice.actionFailed").to_owned();
                return self.show_action_problem(message, prepared.card, cx);
            }
        };
        if !self.actions.lock().is_on(&prepared.plugin) {
            Self::remove_tmp(prepared.tmp_file, cx);
            let message = cx.t("notice.actionFailed").to_owned();
            return self.show_action_problem(message, prepared.card, cx);
        }
        self.emit_run(prepared.run, prepared.plugin, prepared.action, prepared.place, picture, prepared.tmp_file, prepared.card, cx);
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_run(
        &mut self,
        run: u64,
        plugin: String,
        action: String,
        place: Place,
        picture: Picture,
        tmp_file: Option<String>,
        card: Option<CardInfo>,
        cx: &mut Cx<Act>,
    ) {
        let slot = RunSlot { run, plugin: plugin.clone(), action: action.clone(), path: picture.path.clone(), tmp_file, card };
        self.actions.lock().runs.insert(run, slot);
        cx.publish(ScreenshotActionsV1::run(), &Run::new(run, plugin, action, place, picture));
        let timer = cx.service::<TimerV1>();
        let after = After::new(timer_id(run), u64::from(RUN_MS));
        cx.send(async move { timer.after(Caller::default(), after).await });
    }

    pub(crate) fn action_ran(&mut self, slot: RunSlot, problem: Option<String>, message: String, cx: &mut Cx<Act>) {
        Self::cancel_run_timer(slot.run, cx);
        Self::remove_tmp(slot.tmp_file, cx);
        if let Some(problem) = problem {
            return self.show_action_problem(problem, slot.card, cx);
        }
        let another = self.card.as_ref().is_some_and(|card| card.file.as_deref() != Some(slot.path.as_str()));
        if another {
            return;
        }
        if message.is_empty() {
            self.hide_card(cx);
        } else {
            self.show_action_message(message, slot.card, cx);
        }
    }

    pub(crate) fn run_timed_out(&mut self, run: u64, cx: &mut Cx<Act>) {
        let Some(slot) = self.actions.lock().runs.remove(&run) else { return };
        Self::remove_tmp(slot.tmp_file, cx);
        let message = cx.t("notice.actionFailed").to_owned();
        self.show_action_problem(message, slot.card, cx);
    }
}
