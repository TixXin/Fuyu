use std::collections::{BTreeMap, BTreeSet};

use fuyu_contracts_search::source::{Answer, Asks, Found, Item, Items, Look, Ran, Run, SearchSourceV1, Source};
use fuyu_plugin::api::Caller;
use fuyu_plugin::Cx;
use fuyu_system_base::timer::{At, Cancel, TimerV1};
use fuyu_system_input::hotkey::{HotkeyV1, Register, Unregister};
use fuyu_system_input::selection::{Selection, SelectionV1};
use serde_json::Value;

use crate::check::{input_of, surfaces_of};
use crate::clock::HOUR;
use crate::gate::{Origin, content_print, digest};
use crate::launch::{Launched, Request, Ticket, Via};
use crate::library::local_text;
use crate::schedule::{self, Look as Plan, OffBy, Trigger};
use crate::transform::{input_matches, js_trim};
use crate::{Act, Actions, ME, PAGE};

pub const SOURCE: &str = "actions";
const NEXT: &str = "next";
const HOTKEY: &str = "run:";
const MATCH_SCORE: f32 = 0.65;

fn characters(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

impl Actions {
    pub(crate) fn changed(&mut self, cx: &mut Cx<Act>) {
        self.bind(cx);
        self.index(cx, false);
        self.arm(cx);
    }

    fn bind(&mut self, cx: &mut Cx<Act>) {
        let mut wanted = BTreeMap::new();
        for id in self.runnable(cx) {
            let Some(entry) = self.library.actions.get(&id) else { continue };
            let doc = entry.doc();
            let Some(keys) = doc.get("keybinding").and_then(Value::as_str) else { continue };
            let trusted = entry.origin == Origin::Here || entry.trust.as_ref().is_some_and(|trust| trust.content == content_print(&doc));
            if trusted && surfaces_of(&doc).iter().any(|surface| surface == "hotkey") {
                wanted.insert(format!("{HOTKEY}{id}"), keys.to_owned());
            }
        }
        let hotkeys = cx.service::<HotkeyV1>();
        for id in self.live.hotkeys.keys().filter(|id| !wanted.contains_key(*id)) {
            let (hotkeys, gone) = (hotkeys.clone(), Unregister { id: id.clone() });
            cx.send(async move { hotkeys.unregister(Caller::default(), gone).await });
        }
        for (id, keys) in wanted.iter().filter(|(id, keys)| self.live.hotkeys.get(*id) != Some(*keys)) {
            let (hotkeys, request) = (hotkeys.clone(), Register { id: id.clone(), accelerator: keys.clone(), force: false });
            let name = id.clone();
            cx.run(async move { hotkeys.register(Caller::default(), request).await }, move |result| Act::Bound(name, result));
        }
        self.live.refused_keys.retain(|id| wanted.contains_key(id));
        self.live.hotkeys = wanted;
    }

    pub(crate) fn hit(&mut self, hit: &str, cx: &mut Cx<Act>) {
        let Some(id) = hit.strip_prefix(HOTKEY) else { return };
        let takes_text = self.library.actions.get(id).is_some_and(|entry| matches!(input_of(&entry.doc()), "text" | "url"));
        if !takes_text {
            self.launch(Request::new(id, Via::Hotkey), cx);
            return;
        }
        let selection = cx.service::<SelectionV1>();
        let id = id.to_owned();
        cx.run(async move { selection.get(Caller::default(), ()).await }, move |found| {
            let text = match found {
                Ok(Selection::Text { text, cut: false }) => Some(text),
                _ => None,
            };
            Act::Selected(id, text)
        });
    }

    fn items(&self, cx: &Cx<Act>) -> Vec<Item> {
        let zh = Actions::zh(cx);
        let listed = self.runnable(cx).into_iter().filter_map(|id| {
            let doc = self.library.actions.get(&id)?.doc();
            surfaces_of(&doc).iter().any(|surface| surface == "search").then_some(())?;
            let mut item = Item::new(&id, characters(&self.library.title(&id, zh), 200));
            item.subtitle = characters(&local_text(doc.get("description"), zh), 300);
            item.icon = doc.get("icon").and_then(Value::as_str).filter(|icon| !icon.starts_with("text:")).unwrap_or_default().to_owned();
            item.keyword = doc.get("keyword").and_then(Value::as_str).unwrap_or_default().to_owned();
            let other = local_text(doc.get("title"), !zh);
            let words = doc.get("keywords").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
            item.words = std::iter::once(other.as_str()).chain(words).filter(|word| !word.is_empty()).take(16).map(|word| characters(word, 64)).collect();
            Some(item)
        });
        listed.collect()
    }

    pub(crate) fn index(&mut self, cx: &mut Cx<Act>, wanted: bool) {
        let items = self.items(cx);
        let mark = digest(&serde_json::to_string(&items).unwrap_or_default())[..16].to_owned();
        if !wanted && self.live.indexed.as_ref() == Some(&mark) {
            return;
        }
        self.live.indexed = Some(mark.clone());
        let source = Source {
            id: SOURCE.into(),
            title: cx.t("search.title").to_owned(),
            icon: "zap".into(),
            asks: Some(Asks { min_chars: 4, wait_ms: 0 }),
            ..Source::default()
        };
        let list = Items { source: SOURCE.into(), mark, items };
        let search = cx.service::<SearchSourceV1>();
        let work = async move {
            if search.register(Caller::default(), source).await?.mark != list.mark {
                search.put(Caller::default(), list).await?;
            }
            Ok(())
        };
        cx.run(work, Act::Indexed);
    }

    pub(crate) fn look(&mut self, look: &Look, cx: &mut Cx<Act>) {
        if !look.is_for(ME, SOURCE) {
            return;
        }
        let found = self.items(cx).into_iter().filter(|item| {
            self.library.actions.get(&item.id).is_some_and(|entry| {
                let doc = entry.doc();
                let accepts = doc.get("accepts").cloned().unwrap_or_default();
                accepts.get("match").is_some() && input_matches(&accepts, &look.text)
            })
        });
        let items = found.take(20).map(|item| Found::new(item, MATCH_SCORE)).collect();
        let answer = Answer { query: look.query, source: SOURCE.into(), items, problem: None };
        let search = cx.service::<SearchSourceV1>();
        cx.send(async move { search.answer(Caller::default(), answer).await.map(drop) });
    }

    pub(crate) fn picked(&mut self, run: &Run, cx: &mut Cx<Act>) {
        if !run.is_for(ME, SOURCE) {
            return;
        }
        let mut ran = Ran { run: run.run, ..Ran::default() };
        let mut request = Request::new(&run.item, Via::Search);
        if let Some(entry) = self.library.actions.get(&run.item) {
            let doc = entry.doc();
            let typed = js_trim(&run.text).to_lowercase();
            let found_by = ["title", "description", "keywords", "keyword"].iter().any(|key| doc.get(*key).is_some_and(|value| value.to_string().to_lowercase().contains(&typed)));
            let fits = input_matches(doc.get("accepts").unwrap_or(&Value::Null), &run.text);
            if input_of(&doc) != "none" && !typed.is_empty() && !found_by {
                if matches!(input_of(&doc), "text" | "url") && !fits {
                    ran.problem = Some(cx.tf("refused.no_match", &[("title", &self.library.title(&run.item, Actions::zh(cx)))]));
                } else {
                    request.text = Some(run.text.clone());
                }
            }
        }
        if ran.problem.is_none() {
            match self.launch(request, cx) {
                Launched::Refused(key) => ran.problem = Some(cx.t(key).to_owned()),
                Launched::Asking => ran.page = PAGE.into(),
                Launched::Started => {}
            }
        }
        let search = cx.service::<SearchSourceV1>();
        cx.send(async move { search.ran(Caller::default(), ran).await.map(drop) });
    }

    pub(crate) fn plan(&mut self, cx: &mut Cx<Act>) {
        let now = Actions::now(cx);
        let runnable = self.runnable(cx);
        let known: BTreeSet<String> = self.library.actions.keys().cloned().collect();
        let running: BTreeSet<String> = self.live.runs.values().filter_map(|run| run.request.ticket.as_ref().map(|ticket| ticket.schedule.clone())).collect();
        let look = Plan { since: self.library.last_tick, now, offset_min: Actions::offset(cx), runnable: &runnable, known: &known, running: &running };
        let due = schedule::plan(&mut self.library.schedules, &look);
        self.library.last_tick = Some(now);
        for run in due.into_iter().filter(|run| !running.contains(&run.id)) {
            self.fire(&run.id, Some(run.scheduled_at), run.catch_up, cx);
        }
        self.arm(cx);
    }

    pub(crate) fn fire(&mut self, schedule: &str, at: Option<i64>, catch_up: bool, cx: &mut Cx<Act>) {
        let Some(found) = self.library.schedules.iter_mut().find(|found| found.id == schedule) else { return };
        if matches!(found.trigger, Trigger::Once { .. }) && at.is_some() {
            found.enabled = false;
            found.off_by = Some(OffBy::Run);
        }
        let mut request = Request::new(&found.action_id, Via::Schedule);
        request.text = Some(found.input.clone()).filter(|input| !input.is_empty());
        request.ticket = Some(Ticket { schedule: found.id.clone(), at, catch_up });
        self.launch(request, cx);
    }

    pub(crate) fn arm(&mut self, cx: &mut Cx<Act>) {
        let now = Actions::now(cx);
        let next = schedule::earliest(&self.library.schedules, &self.runnable(cx), now, Actions::offset(cx)).map(|at| at.min(now + HOUR));
        let timer = cx.service::<TimerV1>();
        match next {
            Some(at_ms) if self.live.armed != Some(at_ms) => {
                cx.send(async move { timer.at(Caller::default(), At { id: NEXT.into(), at_ms, notice: None }).await });
            }
            None if self.live.armed.is_some() => {
                cx.send(async move { timer.cancel(Caller::default(), Cancel { id: NEXT.into() }).await.map(drop) });
            }
            _ => {}
        }
        self.live.armed = next;
    }

    pub(crate) fn rang(&mut self, id: &str, cx: &mut Cx<Act>) {
        if id == NEXT {
            self.live.armed = None;
            self.plan(cx);
        }
    }
}
