use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::{
    BlockKind, Manifest, Point, Setting, SettingKind as Kind, ShowIf, Words,
    goes_round, setting_value::{offered, scalar},
};

fn name(id: &str) -> bool {
    !id.is_empty() && !id.contains(|c: char| c.is_whitespace() || c.is_control())
}

fn version(v: &str) -> bool {
    let core = v.split(['-', '+']).next().unwrap_or_default();
    core.split('.').count() == 3 && core.split('.').all(|n| n.parse::<u32>().is_ok())
        && v.bytes().all(|c| c.is_ascii_alphanumeric() || b"-+.".contains(&c))
        && v.ends_with(|c: char| c.is_ascii_alphanumeric())
}

fn words(at: &str, title: &Words, errors: &mut Vec<String>) {
    for (locale, text) in [("zh", &title.zh), ("en", &title.en)] {
        if text.trim().is_empty() {
            errors.push(format!("{at}.{locale} 缺翻译 / missing translation"));
        }
    }
}

fn source<'a>(settings: &'a [Setting], key: &str) -> Result<&'a Setting, String> {
    let Some(on) = settings.iter().find(|s| s.key == key) else {
        return Err(format!("找不到设置 / unknown key: {key}"));
    };
    if on.kind == Kind::Password {
        return Err(format!("不能引用密钥 / cannot reference a secret: {key}"));
    }
    Ok(on)
}

fn check_tests(settings: &[Setting], tests: Vec<ShowIf>, owner: Option<&str>) -> Result<(), String> {
    for test in tests {
        let key = &test.key;
        if owner == Some(key.as_str()) {
            return Err("指着自己 / asks for itself".into());
        }
        let on = source(settings, key)?;
        for is in test.is {
            let fits = match on.kind {
                Kind::Choice | Kind::Select | Kind::Multi => {
                    if !on.extra.contains_key("options_from") && !offered(&on.options, &is) {
                        return Err(format!("没有这个选项 / {key} has no such option: {is}"));
                    }
                    scalar(&is)
                }
                Kind::Weekday => is.as_f64().is_some_and(|day| (1.0..=7.0).contains(&day) && day.fract() == 0.0),
                Kind::List => !on.extra.contains_key("item_fields") && is.is_string(),
                Kind::File | Kind::Folder => is.is_string(),
                _ => on.accepts(&is),
            };
            if !fits { return Err(format!("类型或范围不对 / {key} can never be {is}")); }
        }
    }
    Ok(())
}

impl Setting {
    pub fn condition_problems(&self, settings: &[Setting]) -> Vec<String> {
        let mut problems = Vec::new();
        let groups = self.show_any().map(|groups| groups.into_iter().flatten().collect());
        for (name, tests) in [("show_if", self.show_if()), ("show_any", groups), ("disabled_if", self.disabled_if())] {
            if let Err(why) = tests.and_then(|tests| check_tests(settings, tests, Some(&self.key))) {
                problems.push(format!("设置 {} 的 {name}: {why}", self.key));
            }
        }
        if problems.is_empty() && goes_round(settings, &self.key) {
            let keys = ["show_if", "show_any", "disabled_if", "depends_on"];
            let fields: Vec<_> = keys.into_iter().filter(|k| self.extra.contains_key(*k)).collect();
            problems.push(format!("设置 {} 的 {} 绕成了圈 / goes round in a circle", self.key, fields.join("/")));
        }
        problems
    }
}

fn check_fields(manifest: &Manifest, settings: &[Setting], prefix: &str, nested: bool, errors: &mut Vec<String>) {
    let mut keys = BTreeSet::new();
    let mut secrets = BTreeSet::new();
    let mut pages: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (index, s) in settings.iter().enumerate() {
        let at = format!("{prefix}[{index}]");
        if !name(&s.key) || !keys.insert(&s.key) {
            errors.push(format!("{at}.key 无效或重复 / invalid or duplicate key: {}", s.key));
        }
        words(&format!("{at}.title"), &s.title, errors);
        if let Some(help) = &s.help { words(&format!("{at}.help"), help, errors); }
        errors.extend(s.condition_problems(settings).into_iter().map(|why| format!("{at}: {why}")));
        let d = match s.details() {
            Ok(d) => d,
            Err(why) => {
                errors.push(format!("{at}.{why}"));
                continue;
            }
        };
        for (key, text) in [("unit", &d.unit), ("placeholder", &d.placeholder), ("disabled_reason", &d.disabled_reason)] {
            if let Some(text) = text { words(&format!("{at}.{key}"), text, errors); }
        }
        let mut bad = |key: &str| errors.push(format!("{at}.{key} 值或适用类型不对 / invalid value or setting kind: {}", s.key));
        if !d.page.is_empty() && !d.section.is_empty() {
            let sections = pages.entry(d.page.clone()).or_default();
            sections.insert(d.section.clone());
            if sections.len() > 4 { bad("page/section"); }
        }
        if !d.section.is_empty() && !manifest.settings_groups.iter().any(|g| g.id == d.section)
            && !(manifest.settings_groups.is_empty() && !d.page.is_empty()) {
            bad("section");
        }
        if !matches!(d.sync.as_str(), "local" | "ask" | "yes") { bad("sync"); }
        if !matches!(d.restart.as_str(), "" | "none" | "plugin" | "app") { bad("restart"); }
        if !d.since.is_empty() && !version(&d.since) { bad("since"); }
        if !matches!(d.validate.as_str(), "" | "non-empty" | "email" | "url") { bad("validate"); }
        if d.lines.is_some_and(|lines| lines < 2 || s.kind != Kind::Multiline) { bad("lines"); }
        if d.max_length == Some(0) { bad("max_length"); }
        if s.min.is_some() && !matches!(s.kind, Kind::Number | Kind::Slider) { bad("min"); }
        if s.max.is_some() && !matches!(s.kind, Kind::Number | Kind::Slider | Kind::List) { bad("max"); }
        if s.systems.iter().any(|os| !matches!(os.as_str(), "windows" | "macos")) { bad("systems"); }
        if s.extra.contains_key("disabled_reason") && !s.extra.contains_key("disabled_if") { bad("disabled_reason"); }
        if s.extra.contains_key("disabled_if") && s.disabled_if().is_ok_and(|tests| tests.is_empty()) { bad("disabled_if"); }
        if s.extra.contains_key("show_if") && s.show_if().is_ok_and(|tests| tests.is_empty()) { bad("show_if"); }
        if d.allow_auto && s.kind != Kind::Color { bad("allow_auto"); }
        if !d.command.is_empty() && (s.kind != Kind::Hotkey || !manifest.commands.iter().any(|c| c.id == d.command)) {
            bad("command");
        }
        if s.min.is_some_and(|v| !v.is_finite()) || s.max.is_some_and(|v| !v.is_finite())
            || s.min.zip(s.max).is_some_and(|(a, b)| a > b || (a == b && s.kind == Kind::Slider)) {
            bad("min/max");
        }
        if d.step.is_some_and(|step| !step.is_finite() || step <= 0.0) { bad("step"); }
        if s.kind == Kind::List && s.max.is_some_and(|v| v.fract() != 0.0 || v < 1.0) { bad("max"); }
        if d.min_items > s.max.unwrap_or(100.0).max(0.0) as usize && s.kind == Kind::List { bad("min_items"); }
        if nested && (matches!(s.kind, Kind::Password | Kind::List | Kind::File | Kind::Folder)
            || !d.options_from.is_empty() || !d.command.is_empty()) { bad("kind"); }
        if s.kind == Kind::Password {
            if !s.default.is_null() { bad("default"); }
            if d.sync != "local" { bad("sync"); }
            if s.secret_id().is_none_or(|id| !secrets.insert(id)) { bad("secret_id"); }
        } else {
            if s.extra.contains_key("secret_id") { bad("secret_id"); }
            if !s.default.is_null() && !s.accepts(&s.default) { bad("default"); }
        }
        if !matches!(d.mode.as_str(), "" | "open" | "save")
            || (d.mode == "save" && (s.kind != Kind::File || d.multiple || d.must_exist)) {
            bad("mode");
        }
        if d.extensions.iter().any(|ext| {
            let ext = ext.strip_prefix('.').unwrap_or(ext);
            ext.is_empty() || ext.split('.').any(|s| s.is_empty() || !s.chars().all(|c| c.is_ascii_alphanumeric() || "_-".contains(c)))
        }) { bad("extensions"); }
        for (key, kinds) in [
            ("extensions", &[Kind::File][..]),
            ("mode", &[Kind::File, Kind::Folder]),
            ("multiple", &[Kind::File, Kind::Folder]),
            ("must_exist", &[Kind::File, Kind::Folder]),
            ("timezone", &[Kind::Date, Kind::Time]),
            ("scope", &[Kind::Hotkey]),
            ("item_fields", &[Kind::List]),
            ("sortable", &[Kind::List]),
            ("min_items", &[Kind::List]),
            ("step", &[Kind::Slider, Kind::Number]),
            ("unit", &[Kind::Slider, Kind::Number]),
            ("validate", &[Kind::Text, Kind::Multiline, Kind::List]),
            ("max_length", &[Kind::Text, Kind::Multiline, Kind::List]),
        ] {
            if s.extra.contains_key(key) && !kinds.contains(&s.kind) { bad(key); }
        }
        if matches!(s.kind, Kind::Choice | Kind::Select | Kind::Multi) {
            if s.options.is_empty() && d.options_from.is_empty() { bad("options"); }
            if s.extra.contains_key("options_from") && !name(&d.options_from) { bad("options_from"); }
        } else if !s.options.is_empty() || s.extra.contains_key("options_from") || d.searchable {
            bad("options/options_from/searchable");
        }
        if d.options_from.is_empty() && !d.depends_on.is_empty() { bad("depends_on"); }
        if d.item_fields.is_empty() && (!d.id_key.is_empty() || !d.unique_by.is_empty() || s.extra.contains_key("item_fields")) {
            bad("item_fields");
        }
        for (i, key) in d.depends_on.iter().enumerate() {
            if let Err(why) = source(settings, key) { errors.push(format!("{at}.depends_on[{i}]: {why}")); }
        }
        if let Err(why) = Setting::check_options(&s.options) { errors.push(format!("{at}.{why}")); }
        if !nested && !d.item_fields.is_empty() {
            if !d.item_fields.iter().any(|field| field.key == d.id_key && field.kind == Kind::Text) {
                errors.push(format!("{at}.id_key 需要文本列 / expected a text column"));
            }
            if !d.unique_by.is_empty() && !d.item_fields.iter().any(|f| f.key == d.unique_by && !matches!(f.kind, Kind::Multi | Kind::Weekday)) {
                errors.push(format!("{at}.unique_by 需要单值列 / expected a scalar column"));
            }
            check_fields(manifest, &d.item_fields, &format!("{at}.item_fields"), true, errors);
        }
    }
}

impl Manifest {
    /// 两种运行时共用。下标从 0 开始。
    pub fn settings_problems(&self) -> Vec<String> {
        let mut errors = Vec::new();
        if !version(&self.version) { errors.push("version 版本号不对 / invalid version".into()); }
        if self.extra.get("min_fuyu").is_some_and(|v| !v.as_str().is_some_and(version)) {
            errors.push("min_fuyu 版本号不对 / invalid version".into());
        }
        let mut groups = BTreeSet::new();
        for (i, group) in self.settings_groups.iter().enumerate() {
            if !name(&group.id) || !groups.insert(&group.id) {
                errors.push(format!("settings_groups[{i}].id 无效或重复 / invalid or duplicate group: {}", group.id));
            }
            words(&format!("settings_groups[{i}].title"), &group.title, &mut errors);
        }
        check_fields(self, &self.settings, "settings", false, &mut errors);
        let mut views = BTreeSet::new();
        for (i, point) in self.points.iter().enumerate().filter(|(_, p)| p.kind == Point::Settings) {
            if !name(&point.id) || !views.insert(&point.id) || views.len() > 4 {
                errors.push(format!("points[{i}].id 无效、重复或超过四页 / invalid, duplicate or over four settings pages"));
            }
            words(&format!("points[{i}].title"), &point.title, &mut errors);
            for field in ["section", "target"] {
                if point.extra.get(field).is_some_and(|v| !v.as_str().is_some_and(name)) {
                    errors.push(format!("points[{i}].{field} 需要名称 / expected an id"));
                }
            }
            if point.extra.get("order").is_some_and(|v| v.as_i64().and_then(|n| i32::try_from(n).ok()).is_none()) {
                errors.push(format!("points[{i}].order 需要整数 / expected an integer"));
            }
        }
        let mut ids = BTreeSet::new();
        let mut used = BTreeSet::new();
        for (i, block) in self.settings_blocks.iter().enumerate() {
            let at = format!("settings_blocks[{i}]");
            if !name(&block.id) || !ids.insert(&block.id) || self.settings.iter().any(|s| s.key == block.id) {
                errors.push(format!("{at}.id 无效或重复 / invalid or duplicate block: {}", block.id));
            }
            if !block.section.is_empty() && !groups.contains(&block.section) {
                errors.push(format!("{at}.section 找不到组 / unknown group: {}", block.section));
            }
            if !matches!(block.tone.as_str(), "" | "plain" | "dim" | "accent" | "good" | "warn" | "danger" | "info") {
                errors.push(format!("{at}.tone 不认识的颜色 / unknown tone"));
            }
            for (field, text) in [("title", &block.title), ("help", &block.help), ("fallback", &block.fallback),
                ("confirm", &block.confirm), ("busy_text", &block.busy_text)] {
                if let Some(text) = text { words(&format!("{at}.{field}"), text, &mut errors); }
            }
            if let Err(why) = block.show_if().and_then(|tests| check_tests(&self.settings, tests, None)) {
                errors.push(format!("{at}.show_if: {why}"));
            }
            for (j, key) in block.watch.iter().enumerate() {
                if let Err(why) = source(&self.settings, key) { errors.push(format!("{at}.watch[{j}]: {why}")); }
            }
            if !block.result_from.is_empty() && let Err(why) = source(&self.settings, &block.result_from) {
                errors.push(format!("{at}.result_from: {why}"));
            }
            if matches!(block.kind, BlockKind::View | BlockKind::Preview) {
                if !views.contains(&block.view_id) || !used.insert(&block.view_id) {
                    errors.push(format!("{at}.view_id 缺少或重复的接入点 / missing or repeated settings.page/v2: {}", block.view_id));
                }
                if block.height.is_some_and(|h| !(80..=360).contains(&h)) {
                    errors.push(format!("{at}.height 高度超出范围 / expected 80..360"));
                }
            } else if block.title.is_none() {
                errors.push(format!("{at}.title 缺标题 / missing title"));
            }
            if block.kind == BlockKind::Action && !self.commands.iter().any(|command| command.id == block.command && name(&command.id)) {
                errors.push(format!("{at}.command 找不到命令 / unknown command: {}", block.command));
            }
            if !matches!(block.kind, BlockKind::View | BlockKind::Preview)
                && (!block.view_id.is_empty() || !block.watch.is_empty() || block.height.is_some() || block.fallback.is_some()) {
                errors.push(format!("{at}.view_id/watch/height/fallback 只用于自绘和预览 / only valid on view or preview"));
            }
            if block.kind != BlockKind::Action && (!block.command.is_empty() || block.confirm.is_some() || block.busy_text.is_some()) {
                errors.push(format!("{at}.command/confirm/busy_text 只用于动作 / only valid on action"));
            }
        }
        for id in views.difference(&used) {
            if ids.contains(id) {
                errors.push(format!("settings_blocks.id 与自绘区重名 / duplicate settings.page/v2 block: {id}"));
            }
        }
        errors
    }
}
