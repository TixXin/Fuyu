use serde_json::{Map, Value, json};

const MOST_APPS: usize = 50;
const MOST_TEXT: usize = 128;
const SCENES: [(&str, &str, bool); 4] = [
    ("fullscreen", "gameAutoTuck", true),
    ("maximized", "maximizedAutoTuck", false),
    ("browser", "browserAutoTuck", false),
    ("apps", "appAutoTuck", true),
];

fn text(value: &Value) -> Option<&str> {
    value.as_str().map(str::trim).filter(|text| !text.is_empty() && text.chars().count() <= MOST_TEXT)
}

fn apps(old: &Value, entry: impl Fn(&Value, &str, &str) -> Option<Value>) -> Option<Value> {
    let found: Vec<_> = old
        .as_array()?
        .iter()
        .filter_map(|app| {
            let process = text(&app["process"])?;
            entry(app, process, text(&app["name"]).unwrap_or(process))
        })
        .take(MOST_APPS)
        .collect();
    (!found.is_empty()).then(|| Value::from(found))
}

fn tucks_in(old: &Value) -> Option<Value> {
    let on = |key: &str, usual: bool| old[key].as_bool().unwrap_or(usual);
    let moved = SCENES.iter().any(|(_, key, usual)| on(key, *usual) != *usual);
    moved.then(|| SCENES.iter().filter(|(_, key, usual)| on(key, *usual)).map(|(scene, ..)| *scene).collect())
}

fn kept_scenes(old: &Value) -> Option<Value> {
    let listed = old["tuckScenesKept"].as_array()?;
    let found: Vec<_> = SCENES.iter().filter(|(scene, ..)| listed.iter().any(|one| one == scene)).map(|(scene, ..)| *scene).collect();
    (!found.is_empty()).then(|| json!(found))
}

pub(super) fn changed(old: &Value) -> Map<String, Value> {
    let ruled = apps(&old["gameModeApps"], |app, process, name| {
        let action = app["action"].as_str().filter(|action| matches!(*action, "tuck" | "quiet" | "both"))?;
        let filled = app["onlyWhenFilled"].as_bool().unwrap_or(false);
        Some(json!({ "process": process, "name": name, "action": action, "only_when_filled": filled }))
    });
    let never = apps(&old["notFullscreenApps"], |_, process, name| Some(json!({ "process": process, "name": name })));
    let idle = old["autoTuck"].as_bool().filter(|idle| *idle).map(Value::from);
    let usual = !cfg!(target_os = "macos");
    let quiet = old["gameDoNotDisturb"].as_bool().filter(|quiet| *quiet != usual).map(Value::from);
    [
        ("when_idle", idle),
        ("quiet_in_fullscreen", quiet),
        ("tucks_in", tucks_in(old)),
        ("kept", kept_scenes(old)),
        ("apps", ruled),
        ("never_fullscreen", never),
    ]
    .into_iter()
    .filter_map(|(key, value)| Some((key.to_owned(), value?)))
    .collect()
}
