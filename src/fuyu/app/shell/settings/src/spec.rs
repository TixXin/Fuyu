use std::{borrow::Cow, collections::BTreeMap};

use app_kit::{
    Lang, Opt, Tone,
    form::{Control, Field, Record, Section, Value},
    icon::IconSource,
    input::Limits,
};
use fuyu_api::{
    BlockKind, Setting, SettingDetails, SettingKind as Kind, SettingsBlock, Words,
    conditions_hold, is_wanted,
};
use gpui::SharedString;
use serde_json::{Number, Value as Json};

use crate::{Entry, Word};

mod action_value;
mod dynamic;
pub(crate) mod table;

const SYSTEM: &str = if cfg!(windows) { "windows" } else { "macos" };
const WHOLE_BELOW: f64 = 9_007_199_254_740_992.0;
pub(crate) const RETRY: &str = "retry read";
pub(crate) const OPTIONS: &str = "options ";
pub(crate) const BLOCK: &str = "block ";
pub(crate) const RESULT: &str = "result ";

pub fn key(plugin: &str, setting: &str) -> SharedString {
    format!("{plugin} {setting}").into()
}

pub fn parts(key: &str) -> Option<(&str, &str)> {
    key.split_once(' ')
}

pub fn shown(setting: &Setting) -> bool {
    (setting.systems.is_empty() || setting.systems.iter().any(|system| system == SYSTEM))
        && setting.extra.get("hidden") != Some(&Json::Bool(true))
}

pub fn same(one: &Json, other: &Json) -> bool {
    one == other || one.as_f64().zip(other.as_f64()).is_some_and(|(a, b)| a == b)
}

pub fn said(words: &Words, lang: Lang) -> SharedString {
    match lang { Lang::Zh => words.zh.clone(), Lang::En => words.en.clone() }.into()
}

pub fn said_or_fallback(words: &Words, lang: Lang) -> SharedString {
    let (first, other) = match lang {
        Lang::Zh => (words.zh.as_str(), words.en.as_str()),
        Lang::En => (words.en.as_str(), words.zh.as_str()),
    };
    if !first.trim().is_empty() {
        first.to_owned().into()
    } else if !other.trim().is_empty() {
        other.to_owned().into()
    } else {
        SharedString::default()
    }
}

pub(crate) fn text(lang: Lang, zh: &'static str, en: &'static str) -> SharedString {
    match lang { Lang::Zh => zh, Lang::En => en }.into()
}

fn translated(words: &Option<Words>, lang: Lang) -> SharedString {
    words.as_ref().map(|words| said(words, lang)).unwrap_or_default()
}

fn paused(lang: Lang) -> SharedString {
    text(lang, "请先启动插件", "Start the plugin first")
}

fn invalid(lang: Lang) -> SharedString {
    text(lang, "请检查插件的设置声明", "Check the plugin's settings declaration")
}

fn target(block: &SettingsBlock) -> Option<&str> {
    block.extra.get("target").and_then(Json::as_str).filter(|id| *id != "self")
}

pub(crate) fn declared_block_host<'a>(entries: &'a [Entry], owner: &str, block_id: &str) -> Option<&'a str> {
    let source = entries.iter().find(|entry| entry.plugin == owner && !entry.values.failed)?;
    let block = source.values.blocks.iter().find(|block| block.id == block_id)?;
    let requested = target(block)?;
    entries.iter().find(|entry| entry.plugin == requested && !entry.values.failed).map(|entry| entry.plugin.as_str())
}

pub(crate) fn block_host<'a>(entries: &'a [Entry], owner: &str, block_id: &str) -> Option<&'a str> {
    let source = entries.iter().find(|entry| entry.plugin == owner && !entry.values.failed)?;
    let block = source.values.blocks.iter().find(|block| block.id == block_id)?;
    let tests = block.show_if();
    let missing = tests.as_ref().is_err() || tests.as_ref().is_ok_and(|tests| tests.iter().any(|t| {
        !source.settings.iter().any(|s| s.key == t.key && s.kind != Kind::Password)
    }));
    if !missing && tests.is_ok_and(|tests| !conditions_hold(&source.settings, &tests, &|s| source.now(s).clone())) {
        return None;
    }
    let requested = target(block)?;
    entries.iter().find(|entry| entry.plugin == requested && !entry.values.failed).map(|entry| entry.plugin.as_str())
}

pub fn sections(entries: &[Entry], lang: Lang) -> Vec<(String, Section)> {
    let mut pages = Vec::new();
    for entry in entries {
        let mut section = Section { title: said(&entry.title, lang), ..Section::default() };
        if entry.values.failed {
            section.fields.push(Field::new(key(&entry.plugin, RETRY), text(lang, "读不到插件设置，未写入任何值", "Could not read these settings. Nothing was written."),
                Control::Run { label: text(lang, "重试", "Retry"), tone: Tone::Warn, confirm: None }));
        } else {
            section.fields = grouped(entry, entries, lang);
        }
        if !section.fields.is_empty() { pages.push((entry.plugin.clone(), section)); }
    }
    pages
}

type Ordered = (bool, i32, Vec<Field>);

fn visible_settings(entry: &Entry) -> Cow<'_, [Setting]> {
    let mut visible = Cow::Borrowed(entry.settings.as_slice());
    for (index, field) in entry.settings.iter().enumerate() {
        if !field.systems.is_empty() && !shown(field) {
            visible.to_mut()[index].extra.insert("hidden".into(), Json::Bool(true));
        }
    }
    visible
}

fn grouped(entry: &Entry, entries: &[Entry], lang: Lang) -> Vec<Field> {
    let mut groups: BTreeMap<String, Vec<Ordered>> = BTreeMap::new();
    let now = |s: &Setting| entry.now(s).clone();
    let visible = visible_settings(entry);
    for s in &entry.settings {
        if !shown(s) { continue; }
        let bad = !s.condition_problems(&entry.settings).is_empty();
        if !bad && !is_wanted(&visible, &s.key, &now) { continue; }
        let d = s.details().unwrap_or_default();
        let mut made = field(entry, s, &d, lang);
        if bad { made.blocked = invalid(lang); }
        let mut rows = vec![made];
        if !d.options_from.is_empty() && let Some(status) = dynamic::describe(entry, s, &mut rows[0], lang) {
            rows.push(status);
        }
        if !d.options_from.is_empty() && entry.values.running && !bad {
            let mut refresh = Field::new(key(&entry.plugin, &format!("{OPTIONS}{}", s.key)),
                text(lang, "刷新选项", "Refresh choices"),
                Control::Refresh { revision: entry.revision(&d.depends_on) });
            if entry.values.results.get(&s.key) == Some(&false) {
                refresh.help = text(lang, "没取到新选项，保留上次的选择", "Could not refresh. Your selection was kept.");
            }
            rows.push(refresh);
        }
        let legacy = entry.values.groups.is_empty() && !d.page.is_empty();
        let group = if legacy || d.section.is_empty() { d.page } else { d.section };
        groups.entry(group).or_default().push((!d.primary, d.order, rows));
    }
    let mut attached = Vec::new();
    for owner in entries.iter().filter(|owner| !owner.values.failed) {
        for block in &owner.values.blocks {
            let requested = target(block);
            let other = requested.and_then(|id| entries.iter().find(|e| e.plugin == id && !e.values.failed));
            if other.unwrap_or(owner).plugin != entry.plugin { continue; }
            let tests = block.show_if();
            let missing = tests.as_ref().is_err() || tests.as_ref().is_ok_and(|tests| tests.iter().any(|t| {
                !owner.settings.iter().any(|s| s.key == t.key && s.kind != Kind::Password)
            }));
            if !missing && tests.is_ok_and(|tests| !conditions_hold(&owner.settings, &tests, &|s| owner.now(s).clone())) { continue; }
            let mut row = block_field(owner, block, lang);
            if missing { row.blocked = invalid(lang); }
            if requested.is_some() && other.is_none() {
                row.help = text(lang, "目标页不可用，暂时显示在这里", "The target page is unavailable. Shown here for now.");
            }
            let attached_to_page = owner.plugin != entry.plugin;
            let source = attached_to_page.then(|| {
                if block.kind == BlockKind::Action {
                    action_value::source(owner, entries, lang)
                } else { said(&owner.title, lang) }
            });
            let value = if block.kind == BlockKind::Action && !missing && !block.result_from.is_empty() {
                action_value::row(owner, entries, block, source.as_deref(), lang)
            } else { None };
            if let Some(source) = source {
                row.title = format!("{source} · {}", row.title).into();
            }
            let rows = std::iter::once(row).chain(value).collect::<Vec<_>>();
            if attached_to_page {
                attached.push((said(&owner.title, lang), &owner.plugin, block.order, &block.id, rows));
            } else {
                groups.entry(block.section.clone()).or_default().push((true, block.order, rows));
            }
        }
    }
    let mut fields = Vec::new();
    let mut put = |id: &str, title: SharedString, collapsed: bool, mut items: Vec<Ordered>| {
        if items.is_empty() { return; }
        if !title.is_empty() {
            fields.push(Field::new(key(&entry.plugin, &format!("group {id}")), title, Control::Group { collapsed }));
        }
        items.sort_by_key(|row| (row.0, row.1));
        fields.extend(items.into_iter().flat_map(|(_, _, fields)| fields));
    };
    let rest = groups.remove("").unwrap_or_default();
    let mut declared: Vec<_> = entry.values.groups.iter().collect();
    declared.sort_by_key(|group| group.order);
    for group in declared {
        if let Some(items) = groups.remove(&group.id) { put(&group.id, said(&group.title, lang), group.collapsed, items); }
    }
    let mut ungrouped = rest;
    let mut other = !entry.values.groups.is_empty();
    for (id, items) in groups {
        if entry.settings.iter().any(|s| s.extra.get("page").and_then(Json::as_str) == Some(id.as_str())) {
            put(&id, id.clone().into(), false, items);
        } else {
            other = true;
            ungrouped.extend(items);
        }
    }
    let title = if other || entry.settings.iter().any(|s| s.extra.contains_key("page")) { text(lang, "其他", "Other") } else { SharedString::default() };
    put("", title, false, ungrouped);
    attached.sort_by(|a, b| (&a.0, a.1, a.2, a.3).cmp(&(&b.0, b.1, b.2, b.3)));
    if !attached.is_empty() {
        fields.push(Field::new(key(&entry.plugin, "other plugins"), text(lang, "其他插件", "Other plugins"),
            Control::Group { collapsed: false }));
        fields.extend(attached.into_iter().flat_map(|(_, _, _, _, rows)| rows));
    }
    fields
}

fn block_field(entry: &Entry, block: &SettingsBlock, lang: Lang) -> Field {
    let title = translated(&block.title, lang);
    let tone = match block.tone.as_str() {
        "accent" => Tone::Accent, "good" => Tone::Good, "warn" => Tone::Warn,
        "danger" => Tone::Danger, "info" => Tone::Info, "dim" => Tone::Dim, _ => Tone::Plain,
    };
    let busy = entry.values.busy.contains_key(&block.id);
    let control = match block.kind {
        BlockKind::Note => Control::Note(tone),
        BlockKind::Status => {
            let result = entry.settings.iter().find(|s| s.key == block.result_from
                && !matches!(s.kind, Kind::Password | Kind::File | Kind::Folder))
                .map(|s| id(entry.now(s))).unwrap_or_default();
            Control::Status { text: result.into(), tone }
        }
        BlockKind::Action => Control::Run {
            label: if busy { block.busy_text.as_ref().map(|w| said(w, lang)).unwrap_or_else(|| text(lang, "执行中", "Running")) } else { text(lang, "执行", "Run") },
            tone, confirm: block.confirm.as_ref().map(|w| said(w, lang)),
        },
        BlockKind::View | BlockKind::Preview => Control::Embed {
            revision: entry.revision(&block.watch),
            height: block.height.or((block.kind == BlockKind::Preview).then_some(160)).map(|height| height.clamp(80, 360)),
            fallback: block.fallback.as_ref().map(|w| said(w, lang))
                .unwrap_or_else(|| text(lang, "暂时无法显示插件内容", "Plugin content is unavailable")),
        },
    };
    let mut row = Field::new(key(&entry.plugin, &format!("{BLOCK}{}", block.id)), title, control)
        .help(translated(&block.help, lang));
    if !entry.values.running && matches!(block.kind, BlockKind::View | BlockKind::Preview) {
        row.help = block.fallback.as_ref().map(|w| said(w, lang)).unwrap_or_else(|| paused(lang));
        row.control = Control::Run {
            label: text(lang, "启动并重试", "Start and retry"), tone: Tone::Plain, confirm: None,
        };
    } else if !entry.values.running && block.kind == BlockKind::Action {
        row.blocked = paused(lang);
    }
    if block.kind == BlockKind::Action {
        if busy { row.blocked = text(lang, "执行中", "Running"); }
        if let Some(ok) = entry.values.results.get(&block.id) {
            row.help = if !ok { text(lang, "执行失败，可以重试", "Failed. Try again.") }
                else { text(lang, "已完成", "Done") };
        }
    }
    row
}

fn field(entry: &Entry, s: &Setting, d: &SettingDetails, lang: Lang) -> Field {
    let value = entry.now(s);
    let label = said(&s.title, lang);
    let name = key(&entry.plugin, &s.key);
    let mut help = vec![translated(&s.help, lang)];
    if d.sync == "local" { help.push(text(lang, "仅本机", "This device only")); }
    if d.sync == "ask" { help.push(text(lang, "可选同步", "Optional sync")); }
    if d.restart == "plugin" { help.push(text(lang, "重开插件生效", "Restart the plugin to apply")); }
    if d.restart == "app" { help.push(text(lang, "重开浮屿生效", "Restart Fuyu to apply")); }
    if !d.timezone.is_empty() { help.push(d.timezone.clone().into()); }
    if !d.scope.is_empty() { help.push(d.scope.clone().into()); }
    if s.kind == Kind::Number { help.push(translated(&d.unit, lang)); }
    let disabled = s.disabled_if().is_ok_and(|tests| {
        !tests.is_empty() && conditions_hold(&entry.settings, &tests, &|s| entry.now(s).clone())
    });
    let blocked = if s.details().is_err() { invalid(lang) }
        else if disabled { d.disabled_reason.as_ref().map(|w| said(w, lang))
            .unwrap_or_else(|| text(lang, "当前条件下不可改", "Disabled by another setting")) }
        else if !d.options_from.is_empty() && !entry.values.running { paused(lang) }
        else if !d.options_from.is_empty() && !entry.ready(s) {
            if entry.values.results.get(&s.key) == Some(&false) {
                text(lang, "没取到选项，请刷新重试", "Could not load choices. Refresh to retry.")
            } else { text(lang, "等候新选项", "Waiting for choices") }
        }
        else { SharedString::default() };
    let is_table = s.kind == Kind::List && !d.item_fields.is_empty();
    if is_table { help.push(table::room(s, d, entry.draft(s), lang)); }
    let mut made = if is_table {
        let made = Field::new(name.clone(), label, records(entry, s, d, &name, &blocked, lang));
        if matches!(made.control, Control::Records { .. }) { made.wrong(table::troubles(s, d, entry.draft(s), lang).all) } else { made }
    } else if s.kind == Kind::Hotkey && !d.command.is_empty() {
        Field::new(name, label, Control::Run { label: text(lang, "去快捷键", "Go to shortcuts"), tone: Tone::Plain, confirm: None })
    } else if s.kind == Kind::Password {
        let control = if s.secret_id().is_some() && s.default.is_null() {
            Control::Credential {
                kept: entry.values.kept.get(&s.key).copied(),
                placeholder: translated(&d.placeholder, lang),
                revision: entry.revision(&[]),
            }
        } else { Control::Status { text: invalid(lang), tone: Tone::Warn } };
        Field::new(name, label, control)
    } else {
        let mut made = Field::new(name, label, control(entry, s, d, value, lang));
        if s.kind == Kind::List && let Some(max) = d.max_length {
            made.max_length = max;
        }
        if !s.default.is_null() {
            made.default = if d.options_from.is_empty() {
                control(entry, s, d, &s.default, lang).value()
            } else if same(value, &s.default) {
                made.control.value()
            } else {
                Some(dynamic::reset(s))
            };
        }
        made
    };
    made.help = help.iter().filter(|s| !s.is_empty()).map(|s| s.as_ref()).collect::<Vec<&str>>().join(" · ").into();
    made.blocked = blocked;
    made
}

fn control(entry: &Entry, s: &Setting, d: &SettingDetails, value: &Json, lang: Lang) -> Control {
    let number = value.as_f64().unwrap_or_default();
    let string = SharedString::from(id(value));
    let placeholder = translated(&d.placeholder, lang);
    let limits = Limits { min: s.min.unwrap_or(f64::NEG_INFINITY), max: s.max.unwrap_or(f64::INFINITY), step: d.step.unwrap_or(1.0) };
    match s.kind {
        Kind::Toggle => Control::Toggle(value.as_bool().unwrap_or_default()),
        Kind::Slider if limits.min.is_finite() && limits.max.is_finite() && limits.min < limits.max =>
            Control::Slider { value: number, limits, unit: translated(&d.unit, lang), bound: None },
        Kind::Number | Kind::Slider => Control::Number { value: number, limits },
        Kind::Choice | Kind::Select | Kind::Multi => {
            let options = options(entry, s, lang);
            if s.kind == Kind::Multi {
                let values = if d.options_from.is_empty() { many(value) }
                    else { value.as_array().into_iter().flatten().map(|v| dynamic::key(v).into()).collect() };
                if d.searchable { Control::SearchMulti { options, values } }
                else { Control::Multi { options, values } }
            } else {
                let value = if d.options_from.is_empty() { string } else { dynamic::key(value).into() };
                let cards = options.iter().any(|opt| opt.icon.is_some());
                if s.kind == Kind::Choice && !d.searchable && (cards || options.len() <= 4) {
                    Control::Choice { options, value, cards }
                } else { Control::Select { options, value, search: d.searchable } }
            }
        }
        Kind::Text | Kind::Multiline if d.max_length.is_some() => Control::Limited {
            value: string, placeholder, max: d.max_length.unwrap_or_default(),
            lines: if s.kind == Kind::Text { 1 } else { d.lines.unwrap_or(4) },
        },
        Kind::Text => Control::Text { value: string, placeholder },
        Kind::List if d.sortable == Some(false) || d.min_items > 0 => Control::Strings {
            items: many(value), most: s.max.unwrap_or(100.0) as usize, min: d.min_items, sortable: d.sortable.unwrap_or(true), placeholder,
        },
        Kind::List => Control::Items { items: many(value), most: s.max.unwrap_or(100.0) as usize, placeholder },
        Kind::Multiline => Control::Long { value: string, placeholder, lines: d.lines.unwrap_or(4) },
        Kind::Color if d.allow_auto => Control::AutoColor { value: string },
        Kind::Color => Control::Color { value: string },
        Kind::File | Kind::Folder if !d.multiple && !d.must_exist && d.extensions.is_empty() && d.mode != "save" =>
            Control::Path { value: string, folder: s.kind == Kind::Folder },
        Kind::File | Kind::Folder => Control::Files {
            paths: if d.multiple { many(value) } else if string.is_empty() { vec![] } else { vec![string] },
            folder: s.kind == Kind::Folder, multiple: d.multiple,
        },
        Kind::Hotkey => Control::Shortcut { value: string, trouble: SharedString::default() },
        Kind::Time => Control::Time { value: string },
        Kind::Weekday => Control::weekdays(many(value), lang),
        Kind::Date => Control::Date { value: string },
        Kind::Password => Control::Status { text: invalid(lang), tone: Tone::Warn },
        _ => Control::Status { text: Word::Later.shared(lang), tone: Tone::Dim },
    }
}

fn records(entry: &Entry, s: &Setting, d: &SettingDetails, name: &str, blocked: &SharedString, lang: Lang) -> Control {
    let value = entry.draft(s);
    if !entry.values.drafts.contains_key(&s.key) && !value.is_null() && !s.accepts(value) {
        return Control::Status { text: text(lang, "列表格式不对，已保留原值", "Invalid list. Original values kept."), tone: Tone::Warn };
    }
    let troubles = table::troubles(s, d, value, lang);
    let mut rows = Vec::new();
    for (at, row) in value.as_array().into_iter().flatten().enumerate() {
        let Some(id) = row.get(&d.id_key).and_then(Json::as_str) else { continue };
        let now = |col: &Setting| row.get(&col.key).unwrap_or(&col.default).clone();
        let mut cells = Vec::new();
        for col in &d.item_fields {
            if col.key == d.id_key || !shown(col) || !is_wanted(&d.item_fields, &col.key, &now) { continue; }
            let Ok(details) = col.details() else { continue };
            let cell_key = format!("record {name} {}:{id} {}", id.len(), col.key);
            let mut cell = Field::new(cell_key, said(&col.title, lang), control(entry, col, &details, &now(col), lang))
                .help(translated(&col.help, lang)).blocked(blocked.clone()).wrong(troubles.cell(at, &col.key));
            if let Ok(tests) = col.disabled_if() && !tests.is_empty() && conditions_hold(&d.item_fields, &tests, &now) {
                cell.blocked = details.disabled_reason.as_ref().map(|w| said(w, lang))
                    .unwrap_or_else(|| text(lang, "当前条件下不可改", "Disabled by another field"));
            }
            cells.push(cell);
        }
        rows.push(Record { id: id.to_owned().into(), name: table::name(d, row, at, lang), cells });
    }
    Control::Records {
        rows, min: d.min_items, max: table::most(s), sortable: d.sortable.unwrap_or(false),
        changed: !s.default.is_null() && !same(value, &s.default),
    }
}

pub fn change(
    entries: &mut [Entry],
    key: &str,
    value: &Value,
) -> Option<(String, String, Option<Json>)> {
    let (plugin, name) = parts(key)?;
    let entry = entries.iter_mut().find(|entry| entry.plugin == plugin)?;
    let setting = entry.settings.iter().find(|setting| setting.key == name)?;
    if !entry.editable(setting) { return None; }
    let value = checked_value(entry, setting, value)?;
    let kept = (!same(&value, &setting.default)).then(|| value.clone());
    entry.set_current(name, value);
    Some((plugin.to_owned(), name.to_owned(), kept))
}

pub(crate) fn checked_value(entry: &Entry, setting: &Setting, input: &Value) -> Option<Json> {
    let is_dynamic = setting.extra.contains_key("options_from");
    if is_dynamic && !dynamic::allowed(entry, setting, input) { return None; }
    let value = stored(setting, input)?;
    (!is_dynamic || !same(entry.now(setting), &value)).then_some(value)
}

pub fn stored(s: &Setting, value: &Value) -> Option<Json> {
    let result = if s.extra.contains_key("options_from") {
        dynamic::stored(s, value)?
    } else { converted(s, value)? };
    s.accepts(&result).then_some(result)
}

fn converted(s: &Setting, value: &Value) -> Option<Json> {
    if matches!(s.kind, Kind::Password | Kind::Unknown) || s.extra.contains_key("item_fields") { return None; }
    let result = match value {
        Value::Flag(flag) => Json::Bool(*flag),
        Value::Number(number) => number_json(*number)?,
        Value::Text(text) if matches!(s.kind, Kind::Choice | Kind::Select) => picked(s, text)?,
        Value::Text(text) => Json::String(text.to_string()),
        Value::Many(many) => Json::Array(match s.kind {
            Kind::Multi => many.iter().map(|item| picked(s, item)).collect::<Option<_>>()?,
            Kind::Weekday => many.iter().map(|day| day.parse::<u8>().ok().map(Json::from)).collect::<Option<_>>()?,
            _ => many.iter().map(|item| Json::String(item.to_string())).collect(),
        }),
    };
    Some(result)
}

fn number_json(number: f64) -> Option<Json> {
    if number.fract() == 0.0 && number.abs() < WHOLE_BELOW {
        Some(Json::Number(Number::from(number as i64)))
    } else { Number::from_f64(number).map(Json::Number) }
}

fn picked(setting: &Setting, chosen: &str) -> Option<Json> {
    setting.options.iter().map(|option| option.get("value").unwrap_or(option))
        .find(|value| id(value) == chosen).cloned()
}

pub(crate) fn choice_ids(items: &[Json]) -> Vec<SharedString> {
    items.iter().map(|item| dynamic::key(item.get("value").unwrap_or(item)).into()).collect()
}

fn options(entry: &Entry, s: &Setting, lang: Lang) -> Vec<Opt> {
    let dynamic = s.extra.contains_key("options_from");
    if dynamic && !entry.ready(s) { return Vec::new(); }
    let label = match lang { Lang::Zh => "zh", Lang::En => "en" };
    let mut options: Vec<_> = s.options.iter().map(|option| {
        let value = option.get("value").unwrap_or(option);
        let shown = option.get(label).and_then(Json::as_str).map_or_else(|| id(value), str::to_owned);
        let key = if dynamic { dynamic::key(value) } else { id(value) };
        let mut item = Opt::new(key, shown);
        if let Some(path) = option.get("preview").and_then(Json::as_str)
            && let Some(svg) = entry.values.previews.get(path) {
            item.icon = Some(IconSource::Svg(svg.clone()));
        }
        item
    }).collect();
    if dynamic { dynamic::distinguish(&mut options); }
    options
}

fn id(value: &Json) -> String {
    match value {
        Json::Null => String::new(),
        Json::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn many(value: &Json) -> Vec<SharedString> {
    value.as_array().map(|items| items.iter().map(|item| id(item).into()).collect()).unwrap_or_default()
}
