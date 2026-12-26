use std::sync::Arc;

use fuyu_contracts_island::{Handed, Settings as IslandSettings};
use fuyu_contracts_planner::todos::Add;
use fuyu_contracts_search::source::Asked;
use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{Banner, button};
use fuyu_plugin::{Cx, Failure, Movable};
use fuyu_system_data::fs::{Contents, Put, Read, Stat, State};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_machine::secrets::{List, Remove, Set};
use serde_json::Value;

use crate::check::{MOST_BYTES, input_of};
use crate::clock::read_date;
use crate::gate::{Origin, digest};
use crate::launch::{BANNER, Request, Via, secret_prefix, unfit};
use crate::library::{Refused, read_action};
use crate::schedule::{MOST, OffBy, Schedule, Trigger, problem, state_after_save};
use crate::state::{Arriving, Draft, Screen};
use crate::steps::{self, NOT_PASTED, copy, type_into};
use crate::share;
use crate::transform::js_trim;
use crate::{Act, Actions, Field, MOST_PINNED};
use crate::services::{ClipboardV1, Fs, FsV1, IslandV1, PasteV1, SecretsV1, TodosV1};

const DROPPED: [&str; 2] = [".fuyuaction", ".fuyu-action.json"];
const MOST_WAITING: usize = 8;

fn told<T>(cx: &mut Cx<Act>, work: impl Future<Output = Result<T, String>> + Movable + 'static, done: String)
where
    T: 'static,
{
    let failed = cx.t("result.did_not").to_owned();
    cx.run(work, move |result| Act::Told(Some(result.map_or_else(|error| failed.replace("{error}", &error), |_| done))));
}

async fn export(files: Arc<dyn Fs>, name: String, text: String) -> Result<String, Failure> {
    let missing = || Failure::new(Failure::NOT_FOUND, "there is no downloads folder");
    let folder = files.known_dirs(Caller::default(), ()).await?.downloads.ok_or_else(missing)?;
    let folder = folder.trim_end_matches(['/', '\\']);
    let stem = name.strip_suffix(share::SUFFIX).unwrap_or(&name);
    for number in 1..100 {
        let path = match number {
            1 => format!("{folder}/{name}"),
            _ => format!("{folder}/{stem} ({number}){}", share::SUFFIX),
        };
        let found = files.stat(Caller::default(), Stat::new(vec![path.clone()])).await?;
        if found.first().is_some_and(|status| status.state == State::Missing) {
            files.write(Caller::default(), Put::new(path.clone(), Content::Text(text))).await?;
            return Ok(path);
        }
    }
    Err(Failure::new(Failure::BAD_PARAMS, "no free file name"))
}

fn template(id: &str, title: &str) -> String {
    let title = serde_json::to_string(title).unwrap_or_default();
    format!(
        "{{\n  \"format\": 1,\n  \"id\": \"{id}\",\n  \"title\": {title},\n  \"accepts\": {{ \"input\": \"text\" }},\n  \"steps\": [\n    {{ \"type\": \"transform\", \"op\": \"upper\", \"text\": \"{{{{input}}}}\" }},\n    {{ \"type\": \"show\", \"text\": \"{{{{prev}}}}\", \"actions\": [\"copy\"] }}\n  ]\n}}\n"
    )
}

impl Actions {
    fn refused(&self, why: Refused, cx: &Cx<Act>) -> Vec<String> {
        match why {
            Refused::TooBig => vec![cx.t("refused.too_big").to_owned()],
            Refused::Full => vec![cx.t("refused.full").to_owned()],
            Refused::NotJson(error) => vec![cx.tf("refused.not_json", &[("error", &error)])],
            Refused::Invalid(problems) => problems.iter().map(|problem| format!("{}: {}", problem.path, problem.message)).collect(),
        }
    }

    fn confirm(&mut self, ticket: u64, always: bool, cx: &mut Cx<Act>) {
        let Screen::Ask(asking) = &self.screen else { return };
        if asking.ticket != ticket {
            return;
        }
        let asking = asking.clone();
        let prefix = secret_prefix(&asking.request.id);
        let mut fill = Vec::new();
        for name in &asking.missing {
            let Some(value) = self.live.secret_drafts.get(name).filter(|value| !value.is_empty()) else {
                self.live.note = Some(cx.tf("ask.fill_secret", &[("name", name)]));
                return;
            };
            fill.push(Set::new(format!("{prefix}.{name}"), value.clone()));
        }
        let doc = self.library.actions.get(&asking.request.id).map(|entry| entry.doc());
        let kind = doc.as_ref().map_or("none", |doc| input_of(doc));
        if let Some(key) = unfit(kind, &asking.text) {
            self.live.note = Some(cx.t(key).to_owned());
            return;
        }
        let takes = kind != "none";
        let mut request = asking.request.clone();
        request.text = takes.then(|| asking.text.clone());
        request.params = Some(asking.params.clone());
        request.approved = Some(asking.print.clone());
        request.always = always;
        request.checked = false;
        request.missing.clear();
        self.screen = Screen::Detail(request.id.clone());
        self.live.secret_drafts.clear();
        self.live.note = None;
        if fill.is_empty() {
            self.launch(request, cx);
            return;
        }
        let secrets = cx.service::<SecretsV1>();
        let work = async move {
            for set in fill {
                secrets.set(Caller::default(), set).await?;
            }
            Ok(secrets.list(Caller::default(), List::default()).await?.names)
        };
        cx.run(work, move |names| Act::Listed(Box::new(request), names));
    }

    fn save(&mut self, cx: &mut Cx<Act>) {
        let Screen::Edit(draft) = &self.screen else { return };
        let mut draft = draft.clone();
        let fail = |actions: &mut Actions, mut draft: Draft, problems: Vec<String>| {
            draft.problems = problems;
            actions.screen = Screen::Edit(draft);
        };
        let doc = match read_action(&draft.text) {
            Ok(doc) => doc,
            Err(why) => {
                let problems = self.refused(why, cx);
                return fail(self, draft, problems);
            }
        };
        let id = doc.get("id").and_then(Value::as_str).unwrap_or_default().to_owned();
        match &draft.id {
            Some(before) if *before != id => return fail(self, draft, vec![cx.t("edit.same_id").to_owned()]),
            None if self.library.actions.contains_key(&id) => return fail(self, draft, vec![cx.t("edit.taken").to_owned()]),
            _ => {}
        }
        let origin = if draft.arrived && !self.library.actions.contains_key(&id) { Origin::Arrived } else { Origin::Here };
        match self.library.put(&draft.text, origin) {
            Ok(id) => {
                draft.problems.clear();
                self.screen = Screen::Detail(id);
                self.changed(cx);
            }
            Err(why) => {
                let problems = self.refused(why, cx);
                fail(self, draft, problems);
            }
        }
    }

    fn preview(&mut self, text: String, cx: &mut Cx<Act>) {
        let trimmed = js_trim(&text);
        let is_link = trimmed.get(..7).is_some_and(|head| head.eq_ignore_ascii_case("fuyu://"));
        let mut arriving = Arriving { text: text.clone(), ..Arriving::default() };
        let parsed = if is_link {
            match share::from_link(trimmed) {
                Some(decoded) => read_action(&decoded).map(|doc| (decoded, doc)).map_err(|why| self.refused(why, cx)),
                None => Err(vec![cx.t("import.bad_link").to_owned()]),
            }
        } else {
            read_action(&text).map(|doc| (text, doc)).map_err(|why| self.refused(why, cx))
        };
        match parsed {
            Ok((text, doc)) => {
                arriving.action = doc.get("id").and_then(Value::as_str).map(str::to_owned);
                arriving.text = text;
            }
            Err(problems) => arriving.problems = problems,
        }
        self.screen = Screen::Import(arriving);
    }

    pub(crate) fn handed(&mut self, handed: Handed, cx: &mut Cx<Act>) {
        let text = match handed {
            Handed::Link { link, .. } => link,
            Handed::File { text, .. } => text,
            _ => return,
        };
        if !self.is_busy() {
            self.preview(text, cx);
        } else if self.waiting.len() < MOST_WAITING {
            self.waiting.push(text);
        } else {
            self.live.note = Some(cx.t("import.full").to_owned());
        }
    }

    pub(crate) fn is_busy(&self) -> bool {
        matches!(self.screen, Screen::Edit(_) | Screen::Ask(_)) || self.undecided().is_some()
    }

    fn undecided(&self) -> Option<String> {
        match &self.screen {
            Screen::Import(arriving) if arriving.problems.is_empty() && !js_trim(&arriving.text).is_empty() => Some(arriving.text.clone()),
            _ => None,
        }
    }

    fn open_waiting(&mut self, cx: &mut Cx<Act>) {
        if matches!(self.screen, Screen::Edit(_)) || self.waiting.is_empty() {
            return;
        }
        let text = self.waiting.remove(0);
        self.waiting.extend(self.undecided());
        self.preview(text, cx);
    }

    fn accept(&mut self, cx: &mut Cx<Act>) {
        let Screen::Import(arriving) = &self.screen else { return };
        if arriving.action.is_none() {
            return;
        }
        let text = arriving.text.clone();
        match self.library.put(&text, Origin::Arrived) {
            Ok(id) => {
                self.turn_off(&id);
                self.screen = Screen::Detail(id);
                self.changed(cx);
            }
            Err(why) => {
                let problems = self.refused(why, cx);
                self.screen = Screen::Import(Arriving { text, action: None, problems });
            }
        }
    }

    fn delete(&mut self, id: &str, cx: &mut Cx<Act>) {
        let Some(entry) = self.library.actions.get(id) else { return };
        let prefix = secret_prefix(id);
        let names: Vec<String> = steps::secrets_of(&entry.doc()).into_iter().map(|name| format!("{prefix}.{name}")).collect();
        self.turn_off(id);
        self.library.remove(id);
        self.screen = Screen::List;
        if !names.is_empty() {
            let secrets = cx.service::<SecretsV1>();
            cx.send(async move {
                for name in names {
                    secrets.remove(Caller::default(), Remove::new(name)).await?;
                }
                Ok(())
            });
        }
        self.changed(cx);
    }

    fn switch(&mut self, id: &str, cx: &mut Cx<Act>) {
        let now = Actions::now(cx);
        let Some(entry) = self.library.actions.get_mut(id) else { return };
        entry.off = !entry.off;
        if entry.off {
            self.turn_off(id);
        } else {
            self.library.schedules.iter_mut().filter(|schedule| schedule.action_id == id).for_each(|schedule| schedule.updated_at = now);
        }
        self.changed(cx);
    }

    fn pin(&mut self, id: String, cx: &mut Cx<Act>) {
        if let Some(at) = self.library.pinned.iter().position(|pinned| *pinned == id) {
            self.library.pinned.remove(at);
        } else if self.library.pinned.len() >= MOST_PINNED {
            self.live.note = Some(cx.t("detail.pin_full").to_owned());
        } else if self.library.actions.contains_key(&id) {
            self.library.pinned.push(id);
        }
    }

    fn trigger(&self, cx: &Cx<Act>) -> Option<Trigger> {
        let value = js_trim(&self.live.schedule_value);
        let clock = |text: &str| {
            let (hour, minute) = text.split_once([':', '：'])?;
            Some((hour.trim().parse::<u32>().ok()?, minute.trim().parse::<u32>().ok()?))
        };
        let trigger = match self.live.schedule_kind.as_str() {
            "interval" => Trigger::Interval { every_minutes: value.parse().ok()?, anchor_at: Some(Actions::now(cx)) },
            "daily" => {
                let (time, days) = value.split_once(' ').unwrap_or((value, ""));
                let (hour, minute) = clock(time)?;
                let days = js_trim(days).split([',', '，', ' ']).filter(|day| !day.is_empty());
                let weekdays = days.map(|day| day.parse::<u32>().ok().filter(|day| (1..=7).contains(day)).map(|day| day % 7)).collect::<Option<Vec<_>>>()?;
                Trigger::Daily { hour, minute, weekdays }
            }
            "cron" => Trigger::Cron { expr: value.to_owned() },
            _ => Trigger::Once { run_at: read_date(value, Actions::offset(cx))? },
        };
        problem(&trigger).is_none().then_some(trigger)
    }

    fn add_schedule(&mut self, action: &str, cx: &mut Cx<Act>) {
        let now = Actions::now(cx);
        let Some(trigger) = self.trigger(cx) else {
            self.live.note = Some(cx.t("schedule.bad").to_owned());
            return;
        };
        if !self.library.actions.contains_key(action) || self.library.schedules.len() >= MOST {
            self.live.note = Some(cx.t("schedule.full").to_owned());
            return;
        }
        if matches!(trigger, Trigger::Once { run_at } if run_at <= now) {
            self.live.note = Some(cx.t("schedule.passed").to_owned());
            return;
        }
        self.library.made += 1;
        let id = format!("sch_{}", &digest(&format!("{now}/{}", self.library.made))[..12]);
        self.library.schedules.push(Schedule { id, action_id: action.into(), trigger, created_at: now, updated_at: now, ..Schedule::default() });
        self.live.schedule_value.clear();
        self.live.schedule_page = usize::MAX;
        self.live.note = None;
        self.changed(cx);
    }

    fn switch_schedule(&mut self, id: &str, cx: &mut Cx<Act>) {
        let now = Actions::now(cx);
        let Some(schedule) = self.library.schedules.iter_mut().find(|schedule| schedule.id == id) else { return };
        let (enabled, off_by) = state_after_save(Some(schedule), !schedule.enabled, &schedule.trigger, now);
        schedule.enabled = enabled;
        schedule.off_by = off_by;
        schedule.updated_at = now;
        if off_by == Some(OffBy::Missed) {
            self.live.note = Some(cx.t("schedule.passed").to_owned());
        }
        self.arm(cx);
    }

    fn shown(&self, at: usize) -> Option<String> {
        self.live.card.as_ref()?.shown.get(at).map(|shown| shown.text.clone())
    }

    pub(crate) fn apply(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Home => {
                self.screen = Screen::List;
                self.live.note = None;
                self.live.secret_drafts.clear();
            }
            Act::Open(id) => {
                self.screen = Screen::Detail(id);
                self.live.note = None;
                self.live.secret_drafts.clear();
                self.live.schedule_value.clear();
                self.live.schedule_page = 0;
            }
            Act::New => {
                let id = self.library.fresh_id(Actions::now(cx));
                let text = template(&id, cx.t("edit.new_title"));
                self.screen = Screen::Edit(Draft { text, ..Draft::default() });
            }
            Act::Edit(id) => {
                if let Some(entry) = self.library.actions.get(&id) {
                    let arrived = entry.origin != Origin::Here;
                    self.screen = Screen::Edit(Draft { text: entry.text.clone(), id: Some(id), arrived, problems: Vec::new() });
                }
            }
            Act::Import => self.screen = Screen::Import(Arriving::default()),
            Act::Start { id, trial } => {
                self.launch(Request::new(id, if trial { Via::Trial } else { Via::Island }), cx);
            }
            Act::Typed(field) => {
                let Some(value) = cx.value::<String>() else { return };
                if matches!(field, Field::Draft | Field::Paste) && value.len() > 2 * MOST_BYTES {
                    self.live.note = Some(cx.t("refused.too_big").to_owned());
                    return;
                }
                match (field, &mut self.screen) {
                    (Field::Input, Screen::Ask(asking)) => asking.text = value,
                    (Field::Draft, Screen::Edit(draft)) => draft.text = value,
                    (Field::Paste, Screen::Import(arriving)) if arriving.text != value => *arriving = Arriving { text: value, ..Arriving::default() },
                    (Field::Every | Field::At | Field::Cron, _) => self.live.schedule_value = value,
                    _ => {}
                }
            }
            Act::Param(ticket) => {
                let (Some(row), Some(value)) = (cx.row().map(str::to_owned), cx.value::<Value>()) else { return };
                if let Screen::Ask(asking) = &mut self.screen
                    && asking.ticket == ticket
                {
                    asking.params.insert(row, value);
                }
            }
            Act::Secret(_) => {
                if let (Some(row), Some(value)) = (cx.row().map(str::to_owned), cx.value::<String>()) {
                    self.live.secret_drafts.insert(row, value);
                }
            }
            Act::Confirm { ticket, always } => self.confirm(ticket, always, cx),
            Act::Switch(id) => self.switch(&id, cx),
            Act::Pin(id) => self.pin(id, cx),
            Act::Tile(id) => {
                self.launch(Request::new(id, Via::Widget), cx);
            }
            Act::Delete(id) => self.delete(&id, cx),
            Act::Forget(id) => {
                if let Some(entry) = self.library.actions.get_mut(&id) {
                    entry.trust = None;
                    self.changed(cx);
                }
            }
            Act::Save => self.save(cx),
            Act::Preview => {
                if let Screen::Import(arriving) = &self.screen {
                    let text = arriving.text.clone();
                    self.preview(text, cx);
                }
            }
            Act::Accept => self.accept(cx),
            Act::OpenWaiting => self.open_waiting(cx),
            Act::Dropped => {
                let paths = cx.value::<Vec<String>>().unwrap_or_default();
                let Some(path) = paths.into_iter().find(|path| DROPPED.iter().any(|suffix| path.to_lowercase().ends_with(suffix))) else {
                    self.live.note = Some(cx.t("import.wrong_file").to_owned());
                    return;
                };
                let files = cx.service::<FsV1>();
                let most = MOST_BYTES as u64 + 1;
                let work = async move {
                    let request = Read::new(path).with_offset(0).with_length(Some(most)).with_blob(false);
                    let Contents { content, .. } = files.read(Caller::default(), request).await?;
                    let bytes = match content {
                        Content::Bytes(Bytes(bytes)) => bytes,
                        Content::Text(text) => text.into_bytes(),
                        Content::Blob(_) => return Err(Failure::new(Failure::TOO_LARGE, "")),
                    };
                    if bytes.len() > MOST_BYTES {
                        return Err(Failure::new(Failure::TOO_LARGE, ""));
                    }
                    String::from_utf8(bytes).map_err(|_| Failure::new(Failure::BAD_PARAMS, "UTF-8"))
                };
                cx.run(work, Act::FromFile);
            }
            Act::FromFile(Ok(text)) => self.preview(text, cx),
            Act::FromFile(Err(failure)) => {
                self.live.note = Some(match failure.code.as_str() {
                    Failure::TOO_LARGE => cx.t("refused.too_big").to_owned(),
                    _ => cx.tf("import.unreadable", &[("error", &failure.message)]),
                });
            }
            Act::Export(id) => {
                let Some(entry) = self.library.actions.get(&id) else { return };
                let name = share::file_name(&self.library.title(&id, Actions::zh(cx)), &id);
                let files = cx.service::<FsV1>();
                let text = share::file_text(&entry.text);
                let (saved, failed) = (cx.t("export.saved").to_owned(), cx.t("export.failed").to_owned());
                cx.run(export(files, name, text), move |result| {
                    Act::Told(Some(match result {
                        Ok(path) => saved.replace("{path}", &path),
                        Err(failure) => failed.replace("{error}", &failure.message),
                    }))
                });
            }
            Act::CopyLink(id) => {
                let Some(entry) = self.library.actions.get(&id) else { return };
                let Some(link) = share::link(&entry.text) else {
                    self.live.note = Some(cx.t("export.too_long").to_owned());
                    return;
                };
                let clipboard = cx.service::<ClipboardV1>();
                let done = cx.t("result.copied").to_owned();
                told(cx, async move { copy(&*clipboard, link).await.map_err(|error| error.detail) }, done);
            }
            Act::Stop(run) => {
                if let Some(running) = self.live.runs.get(&run) {
                    running.control.cancel();
                }
            }
            Act::Dismiss => {
                self.live.card = None;
                self.live.note = None;
            }
            Act::CopyShown(at) => {
                let Some(text) = self.shown(at) else { return };
                let clipboard = cx.service::<ClipboardV1>();
                let done = cx.t("result.copied").to_owned();
                told(cx, async move { copy(&*clipboard, text).await.map_err(|error| error.detail) }, done);
            }
            Act::PasteShown(at) => {
                let Some(text) = self.shown(at) else { return };
                let (clipboard, pasting) = (cx.service::<ClipboardV1>(), cx.service::<PasteV1>());
                let (done, failed) = (cx.t("result.pasted").to_owned(), cx.t("result.paste_failed").to_owned());
                let work = async move { type_into(&*clipboard, &*pasting, text, false).await };
                let reasons = NOT_PASTED.map(|code| (code, cx.t(&format!("error.{code}")).to_owned()));
                cx.run(work, move |result| {
                    let said = result.map_or_else(
                        |error| reasons.into_iter().find(|(code, _)| *code == error.code).map_or(failed, |(_, why)| why),
                        |()| done,
                    );
                    Act::Told(Some(said))
                });
            }
            Act::TodoShown(at) => {
                let Some(text) = self.shown(at) else { return };
                let title: String = js_trim(&text).lines().next().unwrap_or_default().chars().take(200).collect();
                let todos = cx.service::<TodosV1>();
                let done = cx.t("result.added").to_owned();
                let add = Add::new(title).with_note(Some(text));
                told(cx, async move { todos.add(Caller::default(), add).await.map_err(|failure| failure.message) }, done);
            }
            Act::Settings(plugin) => {
                let island = cx.service::<IslandV1>();
                cx.send(async move { island.settings(Caller::default(), IslandSettings::new().with_plugin(plugin)).await });
            }
            Act::SaveSecret { id, name } => {
                let Some(value) = self.live.secret_drafts.remove(&name).filter(|value| !value.is_empty()) else {
                    self.live.note = Some(cx.tf("ask.fill_secret", &[("name", &name)]));
                    return;
                };
                let secrets = cx.service::<SecretsV1>();
                let set = Set::new(format!("{}.{name}", secret_prefix(&id)), value);
                let done = cx.t("detail.secret_saved").to_owned();
                told(cx, async move { secrets.set(Caller::default(), set).await.map_err(|failure| failure.message) }, done);
            }
            Act::ScheduleKind(kind) => {
                self.live.schedule_kind = cx.value::<String>().unwrap_or(kind);
                self.live.schedule_value.clear();
            }
            Act::ScheduleOption(chosen) => {
                if let Some((id, option)) = chosen.split_once(':')
                    && let Some(schedule) = self.library.schedules.iter_mut().find(|schedule| schedule.id == id)
                {
                    match option {
                        "catch" => schedule.catch_up_missed = !schedule.catch_up_missed,
                        _ => schedule.notify_on_failure = !schedule.notify_on_failure,
                    }
                }
            }
            Act::SchedulePage(page) => self.live.schedule_page = page,
            Act::AddSchedule(action) => {
                if let Some(value) = cx.value::<String>() {
                    self.live.schedule_value = value;
                }
                self.add_schedule(&action, cx);
            }
            Act::ScheduleSwitch(id) => self.switch_schedule(&id, cx),
            Act::ScheduleDelete(id) => {
                self.library.schedules.retain(|schedule| schedule.id != id);
                self.arm(cx);
            }
            Act::ScheduleNow(id) => self.fire(&id, None, false, cx),
            Act::Done(run, outcome) => self.done(run, *outcome, cx),
            Act::Step(run, step) => {
                if let Some(running) = self.live.runs.get_mut(&run) {
                    running.step = step;
                }
            }
            Act::Slow(run) => {
                if let Some(running) = self.live.runs.get(&run) {
                    let title = cx.tf("result.running", &[("title", &running.title)]);
                    let stop = button(cx.t("result.stop")).on(Act::Stop(run));
                    cx.banner(BANNER, &Banner::new().with_title(title).with_buttons(vec![stop]).with_ttl_ms(60_000));
                }
            }
            Act::Listed(request, names) => self.listed(*request, names, cx),
            Act::Selected(id, text) => {
                let mut request = Request::new(id, Via::Hotkey);
                request.text = text;
                self.launch(request, cx);
            }
            Act::Told(message) => self.live.note = message,
            Act::Old(found) => self.carried(found, cx),
            Act::KeysOwed(owed) => self.keys_asked(owed),
            Act::Timer(due) => self.rang(&due.id, cx),
            Act::Clock => {
                self.live.armed = None;
                self.plan(cx);
            }
            Act::Hotkey(hit) => self.hit(&hit.id, cx),
            Act::Bound(id, result) => {
                if result.is_err() {
                    self.live.hotkeys.remove(&id);
                    self.live.refused_keys.insert(id);
                }
            }
            Act::Wanted => self.index(cx, true),
            Act::Indexed(result) => {
                if result.is_err() {
                    self.live.indexed = None;
                }
            }
            Act::Search(Asked::Look(look)) => self.look(&look, cx),
            Act::Search(Asked::Stop(_)) => {}
            Act::Picked(run) => self.picked(&run, cx),
            Act::Search(_) => {},
        }
    }
}
