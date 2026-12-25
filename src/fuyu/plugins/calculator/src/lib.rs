pub mod bmi;
pub mod chinese;
pub mod currency;
pub mod dates;
pub mod expr;
pub mod format;
pub mod kinship;
pub mod loan;
pub mod lunar;
pub mod model;
pub mod old;
pub mod page;
pub mod panels;
pub mod query;
pub mod radix;
pub mod services;
pub mod source;
pub mod tax;
pub mod units;

use std::collections::BTreeMap;

use fuyu_contracts_island::Open;
use fuyu_contracts_search::source::{Asked, Look, Ran, Run};
use fuyu_plugin::api::{Caller, Edit};
use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Point, Surface, Texts};
use fuyu_system_base::timer::TimerV1;
use fuyu_system_input::clipboard::{Content as ClipContent, Write as ClipWrite};
use serde::{Deserialize, Serialize, Serializer};

use crate::currency::{
    CURRENCIES, DEFAULT_FROM, ParsedRates, RatesState, fetch_latest_rates, is_fresh,
};
use crate::expr::try_evaluate;
use crate::format::{format_amount, format_plain};
use crate::kinship::{Atom, Gender, can_append, join_chain, parse_chain};
use crate::model::{
    MAX_HISTORY, PAGE, PLUGIN_ID, Tab, history_expr, opening_tab, push_history, put_field,
    shown_tab, visible_tabs,
};
use crate::old::OldData;
use crate::page::{convert_query, digits_of};
use crate::query::{Target, parse_query};
use crate::services::{ClipboardV1, FsV1, IslandV1, LegacyV1, NetV1, SearchSourceV1};
use crate::source::{
    SearchOutcome, evaluate_search, extract_pinned_expr, hit_to_found, send_answer, send_ran,
};
use crate::units::{UnitCategory, find_unit, unit_label};

pub const NARROW_WIDTH: u32 = 420;
const UNSAVED_FIELDS: [&str; 1] = ["calc.expr"];

fn saved_fields<S: Serializer>(fields: &BTreeMap<String, String>, to: S) -> Result<S::Ok, S::Error> {
    to.collect_map(fields.iter().filter(|(key, _)| !UNSAVED_FIELDS.contains(&key.as_str())))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KeypadOp {
    Clear,
    Backspace,
    Negate,
    Equals,
}

#[derive(Default)]
pub struct Screen {
    pub fetching_rates: bool,
    pub rates_error: Option<String>,
    pub history_cursor: Option<usize>,
    pub draft_expr: Option<String>,
    pub copied: Option<String>,
    pub pending_looks: Vec<(u64, String)>,
    pub pending_runs: Vec<(u64, String)>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Calculator {
    pub tab: Tab,
    pub units: BTreeMap<String, String>,
    pub history: Vec<String>,
    #[serde(serialize_with = "saved_fields")]
    pub fields: BTreeMap<String, String>,
    pub rates: RatesState,
    pub taken: bool,
    pub imported: bool,
    #[serde(skip)]
    pub screen: Screen,
    #[serde(skip)]
    active_tab: Option<Tab>,
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    PickTab(Tab),
    SelectTab,
    StepTab(i32),
    FieldChanged(String),
    SetField(String, String),
    SelectField(String),
    SetToday(String),
    SetUnit(UnitCategory),
    UseUnit {
        category: UnitCategory,
        unit: String,
        value: String,
    },
    SelectCurrencyFrom,
    UseCurrency {
        code: String,
        value: String,
    },
    RefreshRates,
    CalcSubmit,
    KeypadInsert(String),
    KeypadAction(KeypadOp),
    BrowseHistory(i32),
    PickHistory(String),
    ClearHistory,
    KinshipGender(Gender),
    KinshipAppend(Atom),
    KinshipBack,
    KinshipClear,
    Copy(String),
    #[serde(skip)]
    Copied(String, Result<(), Failure>),
    #[serde(skip)]
    RatesFetched(Result<ParsedRates, Failure>),
    #[serde(skip)]
    Imported(Result<Option<OldData>, Failure>),
    #[serde(skip)]
    Carried(Result<(), Failure>),
    #[serde(skip)]
    SearchWanted,
    #[serde(skip)]
    SearchAsked(Asked),
    #[serde(skip)]
    SearchRun(Run),
    #[serde(skip)]
    SearchCopied(u64, String, Result<(), Failure>),
}

fn page_surface() -> Surface {
    Surface::page(PAGE)
}

fn picked_string(cx: &Cx<Act>) -> Option<String> {
    cx.value::<String>().or_else(|| {
        cx.value::<Vec<String>>()
            .and_then(|list| list.into_iter().next())
    })
}

impl Calculator {
    pub fn current_tab(&self, env: &Env) -> Tab {
        let hidden: Vec<String> = env.setting("hidden");
        let chosen = self.active_tab.unwrap_or_else(|| {
            let open_on: String = env.setting("openOn");
            opening_tab(self.tab, &open_on, &hidden)
        });
        shown_tab(chosen, &hidden)
    }

    pub fn field<'a>(&'a self, key: &str, fallback: &'a str) -> &'a str {
        self.fields.get(key).map_or(fallback, String::as_str)
    }

    pub fn unit_of(&self, category: UnitCategory) -> &str {
        self.units
            .get(category.id())
            .map(String::as_str)
            .filter(|id| find_unit(category, id).is_some())
            .unwrap_or_else(|| category.default_unit())
    }

    pub fn currency_from(&self) -> &str {
        let chosen = self.field("currency.from", DEFAULT_FROM);
        if CURRENCIES.contains(&chosen) { chosen } else { DEFAULT_FROM }
    }

    pub fn ans_vars(&self) -> BTreeMap<String, f64> {
        let mut vars = BTreeMap::new();
        if let Some(ans) = self
            .fields
            .get("calc.ans")
            .and_then(|raw| raw.parse::<f64>().ok())
            .filter(|v| v.is_finite())
        {
            vars.insert("ans".to_owned(), ans);
        }
        vars
    }

    fn set_tab(&mut self, tab: Tab, cx: &mut Cx<Act>) {
        self.tab = tab;
        self.active_tab = Some(tab);
        self.screen.copied = None;
        if tab == Tab::Currency {
            self.ensure_rates(false, cx);
        }
    }

    fn prepare_open(&mut self, cx: &mut Cx<Act>) {
        let hidden: Vec<String> = cx.setting("hidden");
        let open_on: String = cx.setting("openOn");
        let chosen = opening_tab(self.tab, &open_on, &hidden);
        self.active_tab = Some(chosen);
        if chosen == Tab::Currency {
            self.ensure_rates(false, cx);
        }
    }

    fn rates_hours(env: &Env) -> u64 {
        match env.setting::<u64>("ratesHours") {
            1 => 1,
            3 => 3,
            12 => 12,
            24 => 24,
            _ => 6,
        }
    }

    fn ensure_rates(&mut self, force: bool, cx: &mut Cx<Act>) {
        if self.screen.fetching_rates {
            return;
        }
        let now = cx.now_ms();
        if !force && is_fresh(&self.rates, now, Self::rates_hours(cx)) {
            return;
        }
        self.screen.fetching_rates = true;
        self.screen.rates_error = None;
        let net = cx.service::<NetV1>();
        let timer = cx.service::<TimerV1>();
        cx.run(fetch_latest_rates(net, timer, now), Act::RatesFetched);
    }

    fn edit_box(&self, key: &str, text: &str, cx: &mut Cx<Act>) {
        let surface = cx.surface().cloned().unwrap_or_else(page_surface);
        let cmd = if text.is_empty() {
            Edit::Clear
        } else {
            Edit::Set(text.to_owned())
        };
        cx.edit(&surface, key, cmd);
    }

    fn set_calc_expr(&mut self, next: String, cx: &mut Cx<Act>) {
        put_field(&mut self.fields, "calc.expr", &next);
        self.screen.history_cursor = None;
        self.screen.draft_expr = None;
        self.edit_box("calc.expr", &next, cx);
        self.maybe_fetch_for_calc_expr(&next, cx);
    }

    fn maybe_fetch_for_calc_expr(&mut self, expr: &str, cx: &mut Cx<Act>) {
        let vars = self.ans_vars();
        if let Some(q) = parse_query(expr, &vars)
            && matches!(q.from, Target::Currency { .. })
        {
            self.ensure_rates(false, cx);
        }
    }

    fn commit_calc(&mut self, submitted: Option<String>, cx: &mut Cx<Act>) {
        if let Some(latest) = submitted {
            put_field(&mut self.fields, "calc.expr", &latest);
        }
        let expr = self.field("calc.expr", "").trim().to_owned();
        if expr.is_empty() {
            return;
        }
        let digits = digits_of(cx);
        let vars = self.ans_vars();
        if let Some(query) = parse_query(&expr, &vars) {
            if matches!(query.from, Target::Currency { .. }) {
                self.ensure_rates(false, cx);
            }
            if let Some(converted) = convert_query(&query, &self.rates.rates)
                && converted.is_finite()
            {
                let shown = match query.to {
                    Target::Currency { code } => format!("{} {code}", format_amount(converted)),
                    Target::Unit { category, id } => {
                        format!("{} {}", format_plain(converted, digits), unit_label(category, id, cx))
                    }
                };
                push_history(&mut self.history, &format!("{expr} = {shown}"));
                self.screen.history_cursor = None;
                self.screen.draft_expr = None;
            }
            return;
        }
        let Some(value) = try_evaluate(&expr, &vars) else { return };
        if !value.is_finite() {
            return;
        }
        let plain = format_plain(value, digits);
        if plain == expr {
            return;
        }
        push_history(&mut self.history, &format!("{expr} = {plain}"));
        put_field(&mut self.fields, "calc.expr", &plain);
        put_field(&mut self.fields, "calc.ans", &value.to_string());
        self.screen.history_cursor = None;
        self.screen.draft_expr = None;
        self.edit_box("calc.expr", &plain, cx);
    }

    fn browse_history(&mut self, step: i32, cx: &mut Cx<Act>) {
        if self.history.is_empty() {
            return;
        }
        match (self.screen.history_cursor, step) {
            (None, s) if s > 0 => {
                let current = self.field("calc.expr", "").to_owned();
                self.screen.draft_expr = Some(current);
                self.screen.history_cursor = Some(0);
                let restored = history_expr(&self.history[0]).to_owned();
                put_field(&mut self.fields, "calc.expr", &restored);
                self.edit_box("calc.expr", &restored, cx);
            }
            (None, _) => {}
            (Some(idx), s) if s > 0 => {
                let next = (idx + 1).min(self.history.len() - 1);
                self.screen.history_cursor = Some(next);
                let restored = history_expr(&self.history[next]).to_owned();
                put_field(&mut self.fields, "calc.expr", &restored);
                self.edit_box("calc.expr", &restored, cx);
            }
            (Some(0), s) if s < 0 => {
                self.screen.history_cursor = None;
                let draft = self.screen.draft_expr.take().unwrap_or_default();
                put_field(&mut self.fields, "calc.expr", &draft);
                self.edit_box("calc.expr", &draft, cx);
            }
            (Some(idx), s) if s < 0 => {
                let next = idx - 1;
                self.screen.history_cursor = Some(next);
                let restored = history_expr(&self.history[next]).to_owned();
                put_field(&mut self.fields, "calc.expr", &restored);
                self.edit_box("calc.expr", &restored, cx);
            }
            _ => {}
        }
    }

    fn handle_look(&mut self, look: Look, cx: &mut Cx<Act>) {
        if !look.is_for(PLUGIN_ID, source::SOURCE) {
            return;
        }
        match self.search(&look.text, cx) {
            SearchOutcome::Hit(hit) => {
                if hit.kind == source::SearchKind::Currency {
                    self.ensure_rates(false, cx);
                }
                let subtitle = cx.t(hit.kind.subtitle_key()).to_owned();
                send_answer(look.query, vec![hit_to_found(hit, &subtitle)], cx);
            }
            SearchOutcome::None => {
                send_answer(look.query, Vec::new(), cx);
            }
            SearchOutcome::NeedsRates => {
                self.screen.pending_looks.retain(|(q, _)| *q != look.query);
                self.ensure_rates(false, cx);
                if self.screen.fetching_rates {
                    self.screen.pending_looks.push((look.query, look.text));
                } else {
                    send_answer(look.query, Vec::new(), cx);
                }
            }
        }
    }

    fn search(&self, text: &str, env: &Env) -> SearchOutcome {
        let unit_name = |category: UnitCategory, id: &str| unit_label(category, id, env);
        evaluate_search(text, digits_of(env), &self.rates.rates, &unit_name)
    }

    fn unavailable(run: u64, cx: &mut Cx<Act>) {
        let problem = Some(cx.t("search.unavailable").to_owned());
        send_ran(Ran { run, problem, ..Ran::default() }, cx);
    }

    fn handle_search_run(&mut self, run: Run, cx: &mut Cx<Act>) {
        if !run.is_for(PLUGIN_ID, source::SOURCE) {
            return;
        }
        let expr = extract_pinned_expr(&run.item)
            .unwrap_or(&run.text)
            .trim()
            .to_owned();
        if run.action == "open" {
            self.set_calc_expr(expr, cx);
            self.tab = Tab::Calc;
            self.active_tab = Some(Tab::Calc);
            send_ran(
                Ran {
                    run: run.run,
                    page: PAGE.to_owned(),
                    ..Ran::default()
                },
                cx,
            );
            return;
        }
        match self.search(&expr, cx) {
            SearchOutcome::Hit(hit) => self.copy_for_search(run.run, hit.copy, cx),
            SearchOutcome::NeedsRates => {
                self.ensure_rates(false, cx);
                if self.screen.fetching_rates {
                    self.screen.pending_runs.push((run.run, expr));
                } else {
                    Self::unavailable(run.run, cx);
                }
            }
            SearchOutcome::None => Self::unavailable(run.run, cx),
        }
    }

    fn copy_for_search(&self, run_id: u64, copy_val: String, cx: &mut Cx<Act>) {
        let clip = cx.service::<ClipboardV1>();
        let write = ClipWrite {
            content: ClipContent::text(copy_val.clone()),
            unrecorded: false,
        };
        cx.run(
            async move { clip.write(Caller::default(), write).await },
            move |res| Act::SearchCopied(run_id, copy_val, res),
        );
    }

    fn finish_rates(&mut self, result: Result<ParsedRates, Failure>, cx: &mut Cx<Act>) {
        self.screen.fetching_rates = false;
        match result {
            Ok(parsed) => {
                self.rates = RatesState {
                    rates: parsed.rates,
                    updated_at: Some(parsed.updated_at),
                    fetched_at: Some(cx.now_ms()),
                    origin: parsed.origin,
                };
                self.screen.rates_error = None;
            }
            Err(err) => {
                self.screen.rates_error = Some(err.message);
            }
        }
        for (query_id, text) in std::mem::take(&mut self.screen.pending_looks) {
            let items = match self.search(&text, cx) {
                SearchOutcome::Hit(hit) => {
                    let subtitle = cx.t(hit.kind.subtitle_key()).to_owned();
                    vec![hit_to_found(hit, &subtitle)]
                }
                _ => Vec::new(),
            };
            send_answer(query_id, items, cx);
        }
        for (run_id, expr) in std::mem::take(&mut self.screen.pending_runs) {
            match self.search(&expr, cx) {
                SearchOutcome::Hit(hit) => self.copy_for_search(run_id, hit.copy, cx),
                _ => Self::unavailable(run_id, cx),
            }
        }
    }

    fn adopt_old(&mut self, old: OldData, cx: &mut Cx<Act>) {
        if !self.taken {
            self.merge_old(&old);
            self.taken = true;
        }
        if old.settings.is_empty() {
            self.imported = true;
            return;
        }
        let legacy = cx.service::<LegacyV1>();
        cx.run(
            async move { legacy.adopt_settings(Caller::default(), old.settings).await.map(drop) },
            Act::Carried,
        );
    }

    fn merge_old(&mut self, old: &OldData) {
        let untouched = self.history.is_empty() && self.fields.is_empty() && self.units.is_empty();
        if untouched && let Some(tab) = old.tab {
            self.tab = tab;
        }
        for (cat, unit) in &old.units {
            self.units.entry(cat.clone()).or_insert_with(|| unit.clone());
        }
        for item in &old.history {
            if !self.history.contains(item) && self.history.len() < MAX_HISTORY {
                self.history.push(item.clone());
            }
        }
        for (key, value) in &old.fields {
            if !self.fields.contains_key(key) {
                put_field(&mut self.fields, key, value);
            }
        }
        if self.rates.rates.is_empty()
            && let Some(rates) = &old.rates
        {
            self.rates = rates.clone();
        }
    }
}

impl Plugin for Calculator {
    type Act = Act;

    const TEXT: Texts = Texts {
        zh: include_str!("../text/zh.toml"),
        en: include_str!("../text/en.toml"),
    };

    fn view(&self, _surface: &Surface, env: &Env) -> Node {
        page::render(self, env)
    }

    fn start(&mut self, cx: &mut Cx<Act>) {
        source::register(cx);
        cx.watch(SearchSourceV1::wanted(), (), |()| Act::SearchWanted);
        cx.watch(SearchSourceV1::asked(), (), Act::SearchAsked);
        cx.watch(SearchSourceV1::run(), (), Act::SearchRun);
        if !self.imported {
            let work = old::fetch(
                cx.service::<LegacyV1>(),
                cx.service::<FsV1>(),
                cx.service::<TimerV1>(),
            );
            cx.run(work, Act::Imported);
        }
    }

    fn visible(&mut self, surface: &Surface, visible: bool, cx: &mut Cx<Act>) {
        if surface.point == Point::IslandPage && surface.id == PAGE {
            if visible {
                self.prepare_open(cx);
            } else {
                self.active_tab = None;
                self.screen.copied = None;
            }
        }
    }

    fn command(&mut self, command: &str, cx: &mut Cx<Act>) {
        if command == "open" {
            self.prepare_open(cx);
            let island = cx.service::<IslandV1>();
            cx.send(async move {
                island.open(Caller::default(), Open { page: PAGE.to_owned() }).await
            });
        }
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::PickTab(tab) => self.set_tab(tab, cx),
            Act::SelectTab => {
                if let Some(tab) = picked_string(cx).and_then(|id| Tab::from_id(&id)) {
                    self.set_tab(tab, cx);
                }
            }
            Act::StepTab(delta) => {
                let hidden: Vec<String> = cx.setting("hidden");
                let tabs = visible_tabs(&hidden);
                if tabs.is_empty() {
                    return;
                }
                let current = self.current_tab(cx);
                let index = tabs.iter().position(|&item| item == current).unwrap_or(0);
                let len = tabs.len() as isize;
                let next = (index as isize + delta as isize).rem_euclid(len) as usize;
                self.set_tab(tabs[next], cx);
            }
            Act::FieldChanged(key) => {
                let val = cx.value::<String>().unwrap_or_default();
                put_field(&mut self.fields, &key, &val);
                if key == "calc.expr" {
                    self.screen.history_cursor = None;
                    self.screen.draft_expr = None;
                    let kept = self.field(&key, "").to_owned();
                    self.maybe_fetch_for_calc_expr(&kept, cx);
                }
            }
            Act::SetField(key, val) => put_field(&mut self.fields, &key, &val),
            Act::SelectField(key) => {
                if let Some(val) = picked_string(cx) {
                    put_field(&mut self.fields, &key, &val);
                }
            }
            Act::SetToday(key) => {
                let today = dates::today_text(cx.local_ms());
                put_field(&mut self.fields, &key, &today);
                self.edit_box(&key, &today, cx);
            }
            Act::SetUnit(category) => {
                if let Some(unit_id) = picked_string(cx)
                    && find_unit(category, &unit_id).is_some()
                {
                    self.units.insert(category.id().to_owned(), unit_id);
                }
            }
            Act::UseUnit { category, unit, value } => {
                if find_unit(category, &unit).is_some() {
                    self.units.insert(category.id().to_owned(), unit);
                    let field_key = format!("{}.value", category.id());
                    put_field(&mut self.fields, &field_key, &value);
                    self.edit_box(&field_key, &value, cx);
                }
            }
            Act::SelectCurrencyFrom => {
                if let Some(code) = picked_string(cx)
                    && CURRENCIES.contains(&code.as_str())
                {
                    put_field(&mut self.fields, "currency.from", &code);
                }
            }
            Act::UseCurrency { code, value } => {
                if CURRENCIES.contains(&code.as_str()) {
                    put_field(&mut self.fields, "currency.from", &code);
                    put_field(&mut self.fields, "currency.value", &value);
                    self.edit_box("currency.value", &value, cx);
                }
            }
            Act::RefreshRates => self.ensure_rates(true, cx),
            Act::CalcSubmit => self.commit_calc(cx.value::<String>(), cx),
            Act::KeypadInsert(piece) => {
                let mut cur = self.field("calc.expr", "").to_owned();
                cur.push_str(&piece);
                self.set_calc_expr(cur, cx);
            }
            Act::KeypadAction(op) => match op {
                KeypadOp::Clear => self.set_calc_expr(String::new(), cx),
                KeypadOp::Equals => self.commit_calc(None, cx),
                KeypadOp::Negate => {
                    let cur = self.field("calc.expr", "").trim();
                    let next = if cur.is_empty() {
                        "-".to_owned()
                    } else {
                        format!("-({cur})")
                    };
                    self.set_calc_expr(next, cx);
                }
                KeypadOp::Backspace => {
                    let mut cur = self.field("calc.expr", "").to_owned();
                    cur.pop();
                    self.set_calc_expr(cur, cx);
                }
            },
            Act::BrowseHistory(step) => self.browse_history(step, cx),
            Act::PickHistory(entry) => {
                let expr = history_expr(&entry).to_owned();
                self.set_calc_expr(expr, cx);
            }
            Act::ClearHistory => {
                self.history.clear();
                self.screen.history_cursor = None;
                self.screen.draft_expr = None;
            }
            Act::KinshipGender(gender) => {
                put_field(&mut self.fields, "kinship.self", gender.id());
                put_field(&mut self.fields, "kinship.chain", "");
            }
            Act::KinshipAppend(atom) => {
                let me = Gender::from_id(self.field("kinship.self", "male"));
                let mut chain = parse_chain(self.field("kinship.chain", "f-m"));
                if can_append(&chain, atom, me) {
                    chain.push(atom);
                    put_field(&mut self.fields, "kinship.chain", &join_chain(&chain));
                }
            }
            Act::KinshipBack => {
                let mut chain = parse_chain(self.field("kinship.chain", "f-m"));
                chain.pop();
                put_field(&mut self.fields, "kinship.chain", &join_chain(&chain));
            }
            Act::KinshipClear => put_field(&mut self.fields, "kinship.chain", ""),
            Act::Copy(val) => {
                let clip = cx.service::<ClipboardV1>();
                let write = ClipWrite {
                    content: ClipContent::text(val.clone()),
                    unrecorded: false,
                };
                cx.run(
                    async move { clip.write(Caller::default(), write).await },
                    move |res| Act::Copied(val, res),
                );
            }
            Act::Copied(val, Ok(())) => self.screen.copied = Some(val),
            Act::Copied(_, Err(_)) => {}
            Act::RatesFetched(result) => self.finish_rates(result, cx),
            Act::Imported(Ok(Some(old))) if !self.imported => self.adopt_old(old, cx),
            Act::Imported(Ok(_)) => self.imported = true,
            Act::Imported(Err(failure)) => {
                eprintln!("the old calculator file could not be read: {}", failure.code);
            }
            Act::Carried(Ok(())) => self.imported = true,
            Act::Carried(Err(failure)) => {
                eprintln!("the old calculator settings could not be carried over: {}", failure.code);
            }
            Act::SearchWanted => source::register(cx),
            Act::SearchAsked(Asked::Look(look)) => self.handle_look(look, cx),
            Act::SearchAsked(Asked::Stop(stop)) => {
                self.screen.pending_looks.retain(|(q, _)| *q != stop.query);
            }
            Act::SearchRun(run) => self.handle_search_run(run, cx),
            Act::SearchCopied(run_id, val, res) => {
                let ran = match res {
                    Ok(()) => Ran {
                        run: run_id,
                        message: cx.tf("search.copied", &[("value", &val)]),
                        ..Ran::default()
                    },
                    Err(_) => Ran {
                        run: run_id,
                        problem: Some(cx.t("search.copyFailed").to_owned()),
                        ..Ran::default()
                    },
                };
                send_ran(ran, cx);
            }
        }
    }
}

fuyu_plugin::export!(Calculator);
