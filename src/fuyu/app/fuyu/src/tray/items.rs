use std::{collections::BTreeMap, io, sync::Arc};

use app_kernel::{Listed, Plugin, Status};
use fuyu_api::{Command, Manifest, Words};
use fuyu_contracts_island::WindowKind;
use serde::Deserialize;

use super::Lang;

const FIELD: &str = "mac_menu_item";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Declaration {
    title: Words,
    tooltip: Option<Words>,
    icon: Option<String>,
}

struct Item {
    owner: Arc<Manifest>,
    command: String,
    anchor: Option<String>,
    title: String,
    tooltip: String,
    icon: Option<String>,
}

impl Item {
    fn anchor(owner: &Manifest, command: &Command) -> Option<String> {
        let id = command.extra.get("mac_menu_anchor")?.as_str()?;
        if id.is_empty() || id.contains('#') || owner.commands.iter().filter(|c| c.id == command.id).count() != 1 {
            return None;
        }
        let mut targets = owner.points.iter().filter(|point| point.id == id);
        let point = targets.next()?;
        if targets.next().is_some() || WindowKind::of(point) != Some(WindowKind::Popup)
            || ["at", "at_setting", "x", "y", "edge"].iter().any(|key| point.extra.contains_key(*key))
        {
            return None;
        }
        Some(id.to_owned())
    }

    fn read(owner: &Arc<Manifest>, command: &Command, lang: Lang) -> Option<Self> {
        let value = command.extra.get(FIELD)?;
        if !value.get("title")?.is_object() || value.get("tooltip").is_some_and(|text| !text.is_object()) {
            return None;
        }
        let declaration = Declaration::deserialize(value).ok()?;
        let short = |text: &str| !text.trim().is_empty() && !text.chars().any(char::is_control) && text.chars().count() <= 12;
        if !short(&declaration.title.zh) || !short(&declaration.title.en)
            || command.id.trim().is_empty() || command.id.chars().any(char::is_control)
        {
            return None;
        }
        let title = declaration.title.get(lang.locale()).trim().to_owned();
        let tooltip = declaration.tooltip.as_ref().unwrap_or(&command.title).get(lang.locale()).trim();
        let tooltip = if tooltip.is_empty() || tooltip.chars().any(char::is_control) { &title } else { tooltip };
        Some(Self {
            owner: Arc::clone(owner),
            command: command.id.clone(),
            anchor: Self::anchor(owner, command),
            tooltip: tooltip.chars().take(120).collect(),
            title,
            icon: declaration.icon,
        })
    }

    fn same_command(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.owner, &other.owner) && self.command == other.command && self.anchor == other.anchor
    }

    fn menu_window(&self, resolve: impl FnOnce(&str, &str) -> Option<String>) -> Option<String> {
        let target = self.anchor.as_ref()?;
        resolve(&self.owner.id, &self.command).filter(|id| id == target)
    }
}

type Wanted = BTreeMap<Arc<str>, Item>;

fn wanted(commands: &[Listed], plugins: impl FnOnce() -> Vec<Plugin>, lang: Lang) -> Wanted {
    let declared: BTreeMap<_, _> = commands.iter()
        .filter(|one| one.command.extra.contains_key(FIELD))
        .map(|one| ((one.plugin.as_ref(), one.command.id.as_str()), &one.command.extra))
        .collect();
    if declared.is_empty() {
        return Wanted::new();
    }
    let mut wanted = Wanted::new();
    for plugin in plugins() {
        let Some(owner) = plugin.manifest else { continue };
        if !matches!(plugin.status, Status::Idle | Status::Running)
            || owner.id != plugin.id.as_ref()
            || !(owner.systems.is_empty() || owner.systems.iter().any(|os| os == "macos"))
        {
            continue;
        }
        let mut own = owner.commands.iter().filter(|command| {
            declared.get(&(plugin.id.as_ref(), command.id.as_str())).copied() == Some(&command.extra)
        });
        if let Some(item) = own.find_map(|command| Item::read(&owner, command, lang)) {
            wanted.insert(plugin.id, item);
        }
    }
    wanted
}

pub(super) struct Live<T> {
    item: Item,
    handle: T,
}

pub(super) type Items<T> = BTreeMap<Arc<str>, Live<T>>;

fn sync<T>(
    shown: &mut Items<T>,
    wanted: Wanted,
    mut create: impl FnMut(&Item) -> io::Result<T>,
    mut rename: impl FnMut(&T, &Item) -> io::Result<()>,
) {
    shown.retain(|plugin, live| wanted.get(plugin).is_some_and(|next| live.item.same_command(next)));
    for (plugin, item) in wanted {
        if let Some(live) = shown.get_mut(&plugin) {
            if live.item.title != item.title || live.item.tooltip != item.tooltip {
                match rename(&live.handle, &item) {
                    Ok(()) => live.item = item,
                    Err(error) => log::warn!("cannot rename menu bar item for {plugin}: {error}"),
                }
            }
            continue;
        }
        match create(&item) {
            Ok(handle) => {
                shown.insert(plugin, Live { item, handle });
            }
            Err(error) => log::warn!("cannot create menu bar item for {plugin}: {error}"),
        }
    }
}

fn released<T>(
    shown: &Items<T>,
    hit: impl Fn(&T) -> bool,
    current: impl FnOnce() -> Wanted,
) -> Option<&Item> {
    let (plugin, live) = shown.iter().find(|(_, live)| hit(&live.handle))?;
    live.item.same_command(current().get(plugin)?).then_some(&live.item)
}

#[cfg(target_os = "macos")]
#[path = "mac/status.rs"]
mod status;

#[cfg(test)]
mod tests {
    use app_kernel::Source;
    use fuyu_api::{PluginRuntime, Point, PointEntry};
    use serde_json::json;

    use super::*;

    fn plugin(id: &str, runtime: PluginRuntime) -> Plugin {
        let window = runtime.as_str();
        let command = serde_json::from_value(json!({
            "id": "open", "title": { "zh": "打开", "en": "Open" },
            "view": window, "mac_menu_anchor": window,
            "mac_menu_item": {
                "title": { "zh": "同名", "en": "Same" },
                "tooltip": { "zh": "打开窗口", "en": "Open window" },
                "icon": "hash"
            }
        })).unwrap();
        let mut point = PointEntry::new(Point::Window, window.into(), Words::default());
        point.extra.insert("window".into(), json!("popup"));
        let manifest = Manifest::new(id.into(), "1.0.0".into(), "MIT".into(), Words::default(), Words::default(), String::new())
            .with_commands(vec![command]).with_points(vec![point]).with_runtime(runtime);
        Plugin {
            id: id.into(), runtime, version: manifest.version.clone(), official: false, source: Source::File,
            since: 1, manifest: Some(Arc::new(manifest)), folder: Default::default(), status: Status::Running, slowed: false,
        }
    }

    fn commands(plugins: &[Plugin]) -> Vec<Listed> {
        plugins.iter().flat_map(|plugin| {
            plugin.manifest.as_ref().unwrap().commands.iter().map(move |command| Listed {
                plugin: Arc::clone(&plugin.id), command: command.clone(), key: None, holds_key: false, on_win_v: false,
            })
        }).collect()
    }

    fn list(plugins: &[Plugin], lang: Lang) -> Wanted {
        wanted(&commands(plugins), || plugins.to_vec(), lang)
    }

    #[test]
    fn equal_titles_and_command_names_stay_independent_across_languages_and_runtimes() {
        let plugins = [plugin("@a/one", PluginRuntime::Rust), plugin("@b/two", PluginRuntime::Node)];
        let mut shown = Items::new();
        let mut next = 0;
        let mut create = |_: &Item| { next += 1; Ok(next) };
        sync(&mut shown, list(&plugins, Lang::Zh), &mut create, |_, _| unreachable!());
        assert_eq!(shown.len(), 2);
        let first = shown["@a/one"].handle;
        let second = shown["@b/two"].handle;
        assert_ne!(first, second);
        let mut renamed = Vec::new();
        for lang in [Lang::Zh, Lang::En, Lang::En] {
            sync(&mut shown, list(&plugins, lang), &mut create, |_, item| {
                renamed.push((item.title.clone(), item.tooltip.clone()));
                Ok(())
            });
        }
        assert_eq!(renamed, vec![("Same".to_owned(), "Open window".to_owned()); 2]);
        assert_eq!(next, 2);
        for (id, owner, window) in [(first, "@a/one", "rust"), (second, "@b/two", "node")] {
            let hit = released(&shown, |handle| *handle == id, || list(&plugins, Lang::En)).unwrap();
            assert_eq!((hit.owner.id.as_str(), hit.command.as_str()), (owner, "open"));
            assert_eq!(hit.icon.as_deref(), Some("hash"));
            assert_eq!(hit.menu_window(|_, _| Some(window.into())).as_deref(), Some(window));
            assert!(hit.menu_window(|_, _| Some("other".into())).is_none());
            assert!(hit.menu_window(|_, _| None).is_none());
        }
    }

    #[test]
    fn old_clicks_are_discarded_even_before_a_refresh_or_after_a_same_version_reload() {
        let old = plugin("@a/one", PluginRuntime::Rust);
        let mut shown = Items::new();
        sync(&mut shown, list(std::slice::from_ref(&old), Lang::Zh), |_| Ok(1), |_, _| unreachable!());
        let first = |handle: &i32| *handle == 1;
        for status in [
            Status::Off { why: None }, Status::NotNeeded, Status::Updating, Status::Starting,
            Status::Broken { why: "fault".into() }, Status::Waiting { why: "retry".into() },
        ] {
            let unavailable = Plugin { status, ..old.clone() };
            assert!(released(&shown, first, || list(&[unavailable], Lang::Zh)).is_none());
        }
        assert!(released(&shown, first, Wanted::new).is_none());
        let new = plugin("@a/one", PluginRuntime::Rust);
        let after = || list(std::slice::from_ref(&new), Lang::Zh);
        assert!(released(&shown, first, after).is_none());
        sync(&mut shown, after(), |_| Ok(2), |_, _| unreachable!());
        assert!(released(&shown, first, after).is_none());
        assert!(released(&shown, |handle| *handle == 2, after).is_some());
        sync(&mut shown, Wanted::new(), |_| unreachable!(), |_, _| unreachable!());
        assert!(shown.is_empty());
    }

    #[test]
    fn a_failed_item_does_not_prevent_an_idle_plugin_from_working_or_a_later_retry() {
        let mut plugins = [plugin("@a/one", PluginRuntime::Node), plugin("@b/two", PluginRuntime::Rust)];
        plugins[1].status = Status::Idle;
        let mut shown = Items::new();
        let create = |item: &Item| if item.owner.id == "@a/one" { Err(io::Error::other("failed")) } else { Ok(1) };
        sync(&mut shown, list(&plugins, Lang::Zh), create, |_, _| unreachable!());
        assert_eq!(shown.len(), 1);
        assert_eq!(shown["@b/two"].handle, 1);
        sync(&mut shown, list(&plugins, Lang::Zh), |_| Ok(2), |_, _| unreachable!());
        assert_eq!(shown["@a/one"].handle, 2);
        sync(&mut shown, list(&plugins[1..], Lang::Zh), |_| unreachable!(), |_, _| unreachable!());
        assert_eq!(shown.len(), 1);
        assert_eq!(shown["@b/two"].handle, 1);
    }

    #[test]
    fn only_a_listed_command_of_the_owner_can_request_an_item() {
        let mut a = plugin("@a/one", PluginRuntime::Rust);
        let b = plugin("@b/two", PluginRuntime::Node);
        let wrong = commands(&[b]);
        assert!(wanted(&wrong, || vec![a.clone()], Lang::En).is_empty());
        let manifest = Arc::make_mut(a.manifest.as_mut().unwrap());
        let command = &mut manifest.commands[0];
        let mut valid = command.clone();
        valid.id = "other".into();
        valid.extra.remove("mac_menu_anchor");
        valid.extra.insert(FIELD.into(), json!({"title":{"zh":"开","en":"Go"}}));
        command.in_tray = true;
        command.extra.insert(FIELD.into(), json!({"title":{"zh":"开","en":"Go"}, "plugin":"@b/two", "command":"open"}));
        manifest.commands.push(valid);
        let found = list(std::slice::from_ref(&a), Lang::En);
        assert_eq!(found["@a/one"].command, "other");
        assert!(found["@a/one"].menu_window(|_, _| unreachable!()).is_none());
        assert_eq!(found["@a/one"].tooltip, "Open");
        let manifest = Arc::make_mut(a.manifest.as_mut().unwrap());
        manifest.systems = vec!["windows".into()];
        assert!(list(&[a], Lang::Zh).is_empty());
    }

    #[test]
    fn invalid_titles_are_skipped_and_only_the_first_valid_declaration_wins() {
        let mut a = plugin("@a/one", PluginRuntime::Rust);
        let manifest = Arc::make_mut(a.manifest.as_mut().unwrap());
        let mut first = manifest.commands[0].clone();
        first.id = "first".into();
        manifest.commands.insert(0, first);
        assert_eq!(list(std::slice::from_ref(&a), Lang::Zh)["@a/one"].command, "first");
        for bad in [json!(false), json!({"zh":"开"}), json!({"zh":"开","en":" "}), json!({"zh":"开","en":"1234567890123"})] {
            let manifest = Arc::make_mut(a.manifest.as_mut().unwrap());
            manifest.commands[0].extra.insert(FIELD.into(), json!({"title": bad}));
            assert_eq!(list(std::slice::from_ref(&a), Lang::Zh)["@a/one"].command, "open");
        }
    }
}
