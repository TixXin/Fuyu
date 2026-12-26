use fuyu_plugin::api::Caller;
use fuyu_plugin::view::{Control, Field, IconSource, Node, Opt, Section, Tone, button, column, form, row, text, toggle};
use fuyu_plugin::{Cx, Env};
use fuyu_system_machine::secrets::{Remove, Set};

use crate::fetch::{self, Fetched, Services, Task};
use crate::link::host_of;
use crate::model::{CALDAV, GRAPH, HOLIDAY_HOST, ICS, MAX_NAME, MAX_SOURCES, Problem, Source, clipped, read_window, trim_event};
use crate::{Act, Calendar, Held, sync};

const PRESETS: [(&str, &str, &str); 8] = [
    ("feishu", CALDAV, "https://caldav.feishu.cn"),
    ("dingtalk", CALDAV, "https://calendar.dingtalk.com"),
    ("wecom", CALDAV, ""),
    ("icloud", CALDAV, "https://caldav.icloud.com"),
    ("google", ICS, ""),
    ("outlook", ICS, ""),
    ("microsoft", GRAPH, ""),
    ("other", CALDAV, ""),
];

pub const REGIONS: [(&str, &str); 13] = [
    ("cn", "cn_zh"),
    ("hk", "hk_zh"),
    ("tw", "tw_zh"),
    ("mo", "mo_zh"),
    ("us", "us_en"),
    ("gb", "gb_en"),
    ("jp", "jp_ja"),
    ("kr", "kr_ko"),
    ("sg", "sg_en"),
    ("ca", "ca_en"),
    ("au", "au_en"),
    ("de", "de_de"),
    ("fr", "fr_fr"),
];

#[derive(Clone, Default)]
pub struct Draft {
    pub preset: String,
    pub name: String,
    pub url: Option<String>,
    pub username: String,
    pub password: String,
    pub busy: bool,
}

pub struct Added {
    pub source: Source,
    secret: String,
    fetched: Fetched,
}

impl Draft {
    fn preset(&self) -> (&'static str, &'static str, &'static str) {
        PRESETS.into_iter().find(|(id, ..)| *id == self.preset).unwrap_or(PRESETS[0])
    }

    fn url(&self) -> &str {
        self.url.as_deref().unwrap_or_else(|| self.preset().2)
    }
}

pub fn kind_of(preset_kind: &str, preset: &str, url: &str) -> &'static str {
    let lowered = url.trim().to_ascii_lowercase();
    if preset == "other" && (lowered.starts_with("webcal://") || lowered.contains(".ics") || lowered.contains("/ical/")) {
        return ICS;
    }
    match preset_kind {
        ICS => ICS,
        GRAPH => GRAPH,
        _ => CALDAV,
    }
}

pub fn home_region(locale: &str) -> &'static str {
    let lowered = locale.to_ascii_lowercase();
    if !lowered.starts_with("zh") {
        "us"
    } else if lowered.contains("hant") || lowered.ends_with("tw") || lowered.ends_with("hk") {
        "tw"
    } else {
        "cn"
    }
}

fn draft_source(draft: &Draft) -> Result<(Source, String), Problem> {
    let (preset, preset_kind, _) = draft.preset();
    let kind = kind_of(preset_kind, preset, draft.url());
    let url = draft.url().trim();
    let mut source = Source { kind: kind.to_owned(), username: String::new(), ..Source::default() };
    let secret = match kind {
        GRAPH => return Err(Problem::new("calendar.graphSignInOnly")),
        ICS => {
            if url.is_empty() {
                return Err(Problem::new("calendar.needLink"));
            }
            source.host = host_of(&fetch::ics_url(url)?).to_owned();
            url.to_owned()
        }
        _ => {
            if url.is_empty() {
                return Err(Problem::new("calendar.needLink"));
            }
            if draft.username.trim().is_empty() {
                return Err(Problem::new("calendar.needAccount"));
            }
            if draft.password.is_empty() {
                return Err(Problem::new("calendar.needPassword"));
            }
            let url = if url.contains("://") { url.to_owned() } else { format!("https://{url}") };
            if !url.to_ascii_lowercase().starts_with("https://") || url.contains(char::is_whitespace) {
                return Err(Problem::new("calendar.https"));
            }
            source.host = host_of(&url).to_owned();
            source.url = url;
            source.username = draft.username.trim().to_owned();
            draft.password.clone()
        }
    };
    let name = clipped(draft.name.trim(), MAX_NAME);
    source.name = if name.is_empty() { source.host.clone() } else { name };
    Ok((source, secret))
}

async fn add(services: Services, mut task: Task, secret: String, now: i64) -> Result<Added, Problem> {
    let mut fetched = fetch::source(&services, &task, &secret, now).await?;
    let secret = fetched.secret.take().unwrap_or(secret);
    let set = Set { name: task.source.id.clone(), value: secret.clone() };
    services
        .secrets
        .set(Caller::default(), set)
        .await
        .map_err(|failure| Problem::with("calendar.secretUnreadable", fetch::scrub(&failure.message, &[&secret])))?;
    task.source.calendars.clone_from(&fetched.calendars);
    Ok(Added { source: task.source, secret, fetched })
}

impl Calendar {
    pub fn edit_draft(&mut self, cx: &mut Cx<Act>) {
        let Some(row) = cx.row().map(str::to_owned) else { return };
        let value = cx.value::<String>().unwrap_or_default();
        let draft = &mut self.ui.draft;
        match row.as_str() {
            "service" => {
                draft.preset = value;
                draft.url = None;
            }
            "name" => draft.name = clipped(&value, 200),
            "url" => draft.url = Some(clipped(&value, 2_000)),
            "username" => draft.username = clipped(&value, 200),
            "password" => draft.password = clipped(&value, 1_000),
            "region" => self.subscribe_region(&value, cx),
            _ => return,
        }
        self.ui.notice = None;
    }

    pub fn submit(&mut self, cx: &mut Cx<Act>) {
        match draft_source(&self.ui.draft) {
            Ok((source, secret)) => self.try_add(source, secret, cx),
            Err(problem) => self.ui.notice = Some(problem),
        }
    }

    pub fn subscribe(&mut self, cx: &mut Cx<Act>) {
        let region = home_region(cx.locale());
        self.subscribe_region(region, cx);
    }

    fn subscribe_region(&mut self, region: &str, cx: &mut Cx<Act>) {
        let Some((id, code)) = REGIONS.into_iter().find(|(id, _)| *id == region) else { return };
        let name = cx.t(&format!("region.{id}")).to_owned();
        if self.sources.iter().any(|source| source.host == HOLIDAY_HOST && source.name == name) {
            return;
        }
        let link = format!("https://{HOLIDAY_HOST}/holidays/{code}.ics");
        let source = Source { kind: ICS.to_owned(), name, host: HOLIDAY_HOST.to_owned(), ..Source::default() };
        self.try_add(source, link, cx);
    }

    fn try_add(&mut self, mut source: Source, secret: String, cx: &mut Cx<Act>) {
        if self.ui.draft.busy {
            return;
        }
        if self.sources.len() >= MAX_SOURCES {
            self.ui.notice = Some(Problem::new("calendar.tooMany"));
            return;
        }
        let now = cx.now_ms() as i64;
        self.next_id = self.next_id.max(now as u64).saturating_add(1);
        source.id = format!("cal-{}", self.next_id);
        self.ui.draft.busy = true;
        self.ui.notice = None;
        let task = Task { window: read_window(now, self.offset, &source.host), offset: self.offset, secret: None, source };
        let services = Self::services(cx);
        cx.run(add(services, task, secret, now), Act::Added);
    }

    pub fn added(&mut self, outcome: Result<Added, Problem>, cx: &mut Cx<Act>) {
        self.ui.draft.busy = false;
        let added = match outcome {
            Ok(added) => added,
            Err(problem) => {
                self.ui.notice = Some(problem);
                return;
            }
        };
        let id = added.source.id.clone();
        if self.sources.len() >= MAX_SOURCES {
            self.ui.notice = Some(Problem::new("calendar.tooMany"));
            let secrets = Self::services(cx).secrets;
            cx.send(async move { secrets.remove(Caller::default(), Remove { name: id }).await });
            return;
        }
        let now = cx.now_ms() as i64;
        let first = self.sources.is_empty();
        let mut events = added.fetched.events;
        events.iter_mut().for_each(trim_event);
        self.held.insert(id.clone(), Held { events, synced_ms: Some(now), ..Held::default() });
        self.secrets.insert(id, added.secret);
        self.sources.push(added.source);
        self.ui.draft = Draft::default();
        self.ui.managing = false;
        if first {
            self.fetched_ms = now;
        }
        self.round(false, cx);
    }

    pub fn remove_source(&mut self, id: &str, cx: &mut Cx<Act>) {
        let before = self.sources.len();
        self.sources.retain(|source| source.id != id);
        if before == self.sources.len() {
            return;
        }
        self.held.remove(id);
        self.health.remove(id);
        self.dismissed.remove(id);
        self.secrets.remove(id);
        self.blocked.remove(id);
        self.reading.remove(id);
        let secrets = Self::services(cx).secrets;
        let remove = Remove { name: id.to_owned() };
        cx.send(async move { secrets.remove(Caller::default(), remove).await });
        if self.sources.is_empty() {
            self.round(false, cx);
        }
    }
}

fn field(key: &str, env: &Env, control: Control) -> Field {
    Field::new(key, env.t(&format!("form.{key}")), control)
}

fn text_of(value: &str) -> Control {
    Control::Text { value: value.to_owned(), placeholder: String::new() }
}

fn listed(calendar: &Calendar, env: &Env) -> Vec<Node> {
    let now = env.now_ms() as i64;
    let t = |key: &str| env.t(key).to_owned();
    let empty = Held::default();
    let mut nodes: Vec<Node> = Vec::new();
    for source in &calendar.sources {
        let held = calendar.held.get(&source.id).unwrap_or(&empty);
        let synced = calendar.shown_time(held, now);
        let status = match (&held.problem, synced) {
            (Some(problem), Some(at)) => env.tf("status.failed_since", &[("why", &sync::message(problem, &t)), ("at", &at)]),
            (Some(problem), None) => sync::message(problem, &t),
            (None, Some(at)) => env.tf("status.synced", &[("at", &at)]),
            (None, None) if calendar.reading() => t("status.syncing"),
            (None, None) => t("status.waiting"),
        };
        let tone = if held.problem.is_some() { Tone::Warn } else { Tone::Dim };
        let mut remove = button(env.t("source.remove")).danger().on(Act::Remove(source.id.clone()));
        remove = remove.confirm(env.t("source.sure"));
        remove.name = env.tf("source.remove_named", &[("name", &source.name)]);
        nodes.push(
            column([
                Node::from(row([Node::from(text(source.name.clone()).bold().grow()), remove.into()])),
                text(status).tone(tone).lines(3).into(),
            ])
            .card()
            .key(source.id.clone())
            .into(),
        );
    }
    for (key, held) in calendar.held.iter().filter(|(_, held)| !held.owner.is_empty()) {
        let by = env.tf("source.from_plugin", &[("plugin", &held.owner)]);
        let why = held.problem.as_ref().map(|problem| sync::message(problem, &t)).unwrap_or(by);
        nodes.push(column([Node::from(text(held.name.clone()).bold()), text(why).dim().into()]).card().key(key.clone()).into());
    }
    nodes
}

fn visibility(calendar: &Calendar, env: &Env) -> Option<Node> {
    let mut names: Vec<String> = calendar.held.values().flat_map(|held| held.events.iter().map(|event| event.calendar.clone())).collect();
    names.extend(calendar.sources.iter().flat_map(|source| source.calendars.iter().map(|sub| sub.name.clone())));
    names.extend(calendar.hidden.iter().chain(calendar.quiet.iter()).cloned());
    names.sort();
    names.dedup();
    names.retain(|name| !name.is_empty());
    if names.is_empty() {
        return None;
    }
    let rows = names.into_iter().take(40).map(|name| {
        let shown = !calendar.hidden.contains(&name);
        let counted = !calendar.quiet.contains(&name);
        let show = toggle(env.tf("source.show_named", &[("name", &name)]), shown).on(Act::Visible(name.clone()));
        let count = toggle(env.tf("source.count_named", &[("name", &name)]), counted).on(Act::Counted(name.clone()));
        Node::from(column([Node::from(text(name.clone()).bold()), show.into(), count.into()]).key(name))
    });
    Some(column(rows).title(env.t("source.calendars")).into())
}

pub fn view(calendar: &Calendar, env: &Env) -> Node {
    let draft = &calendar.ui.draft;
    let (preset, preset_kind, _) = draft.preset();
    let kind = kind_of(preset_kind, preset, draft.url());
    let options = |ids: Vec<&str>, group: &str| ids.into_iter().map(|id| Opt::new(id, env.t(&format!("{group}.{id}")))).collect::<Vec<_>>();
    let services = Control::Select { options: options(PRESETS.iter().map(|p| p.0).collect(), "preset"), value: preset.to_owned() };
    let mut rows = vec![field("service", env, services)];
    if kind == GRAPH {
        let status = Control::Status { text: env.t("problem.graphSignInOnly").to_owned(), tone: Tone::Warn };
        rows.push(field("account", env, status));
    } else {
        rows.push(field("name", env, text_of(&draft.name)));
        if kind == ICS {
            let secret = Control::Secret { kept: draft.url.is_some(), placeholder: env.t("form.enter").to_owned() };
            rows.push(Field::new("url", env.t("form.link"), secret));
        } else {
            rows.push(field("url", env, text_of(draft.url())));
            rows.push(field("username", env, text_of(&draft.username)));
            let secret = Control::Secret { kept: !draft.password.is_empty(), placeholder: env.t("form.enter").to_owned() };
            rows.push(field("password", env, secret));
        }
    }
    let regions = REGIONS
        .iter()
        .filter(|(id, _)| {
            let key = format!("region.{id}");
            let name = env.t(&key);
            !calendar.sources.iter().any(|source| source.host == HOLIDAY_HOST && source.name == name)
        })
        .map(|(id, _)| *id)
        .collect();
    let holiday = Control::Select { options: options(regions, "region"), value: String::new() };
    let section = |title: &str, rows: Vec<Field>| Section { title: env.t(title).to_owned(), rows, ..Section::default() };
    let mut back = button(env.t("source.back")).on(Act::Manage(false));
    back.icon = Some(IconSource::Name("arrow-left".to_owned()));
    let mut nodes: Vec<Node> = vec![row([back]).into()];
    nodes.extend(listed(calendar, env));
    nodes.extend(visibility(calendar, env));
    if let Some(notice) = &calendar.ui.notice {
        let t = |key: &str| env.t(key).to_owned();
        nodes.push(text(sync::message(notice, &t)).tone(Tone::Warn).lines(4).into());
    }
    nodes.push(text(env.t(&format!("hint.{preset}"))).dim().lines(6).into());
    nodes.push(form([section("form.add", rows), section("form.holidays", vec![field("region", env, holiday)])]).on(Act::Form).into());
    if kind != GRAPH {
        let add = button(env.t("form.submit")).primary().busy(draft.busy).on(Act::Submit);
        nodes.push(row([add]).into());
    }
    column(nodes).into()
}
