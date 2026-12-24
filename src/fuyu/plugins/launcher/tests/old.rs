mod world;

use fuyu_plugin::Surface;
use fuyu_plugin::api::Point;
use launcher::{LIST, QUICK};
use serde_json::{Value, json};
use world::{World, app, page, path, titles};

const OLD: &str = "C:/Users/me/AppData/Roaming/com.tixxin.fuyu";
const FILE: &str = "plugins-v3/data/@fuyu/launcher/launcher.json";

fn backslashed(path: &str) -> String {
    path.replace('/', "\\")
}

fn stored() -> Value {
    json!({
        "usage": {
            backslashed(&path("Paint")): { "count": 5, "lastLaunchedAt": 1000 },
            r"C:\Users\me\Desktop\Notepad.lnk": { "count": 2, "lastLaunchedAt": 2000 },
        },
        "settings": {
            "emptyView": "all",
            "recentShown": 12,
            "showCount": true,
            "excluded": [backslashed(&path("Calc"))],
            "extraDirs": ["\"C:\\Users\\me\\Tools\""],
        },
    })
}

fn apps() -> World {
    let world = World::with(vec![app("Calc", ""), app("Notepad", ""), app("Paint", ""), app("Zed", "")]);
    world.legacy.set_home(OLD);
    world
}

#[test]
fn old_usage_exclusions_folders_quick_launch_and_settings_are_carried_once() {
    let world = apps();
    world.fs.put(&format!("{OLD}/{FILE}"), format!("\u{feff}{}", stored()));
    let allowed = json!({ "version": 1, "paths": ["\\\\server\\share\\tool.exe"] });
    world.fs.put(&format!("{OLD}/quick-launch-network.json"), allowed.to_string());
    let quick = json!({ "version": 1, "items": [{ "builtin": "files" }, { "path": path("Zed"), "name": "Zed" }] });
    world.legacy.put("fuyu-quick-launch", &quick.to_string());
    let mut fake = world.fake().setting("emptyView", "all").start();
    fake.show(&page());
    assert_eq!(titles(&mut fake, LIST), ["Notepad", "Paint", "Zed"]);
    let tiles: Vec<String> = fake.rows(&page(), QUICK, 0, 16).iter().map(|row| row.id.clone()).collect();
    assert_eq!(tiles, ["builtin:files".to_owned(), format!("path:{}", path("Zed").to_lowercase())]);
    let saved = fake.saved().expect("state").clone();
    assert_eq!(saved["imported"], true);
    assert_eq!(saved["usage"][path("Paint").to_lowercase()]["count"], 5);
    assert_eq!(saved["usage"][path("Notepad").to_lowercase()]["count"], 2);
    assert_eq!(saved["folders"], json!([r"C:\Users\me\Tools"]));
    assert_eq!(saved["network"], json!(["//server/share/tool.exe"]));
    assert_eq!(saved["excluded"].as_array().map(Vec::len), Some(1));
    let carried = world.legacy.carried();
    assert_eq!(carried.get("emptyView"), Some(&json!("all")));
    assert_eq!(carried.get("recentShown"), Some(&json!(12)));
    assert_eq!(carried.get("showCount"), Some(&json!(true)));

    let mut again = world.fake().state(saved).setting("emptyView", "all").start();
    again.show(&page());
    assert_eq!(titles(&mut again, LIST), ["Notepad", "Paint", "Zed"]);
}

#[test]
fn a_flat_usage_file_of_the_first_version_is_read() {
    let world = apps();
    let flat = json!({ path("Zed"): { "count": 1, "lastLaunchedAt": 5 } });
    world.fs.put(&format!("{OLD}/{FILE}"), flat.to_string());
    let mut fake = world.open();
    assert_eq!(titles(&mut fake, LIST), ["Zed"]);
}

#[test]
fn a_damaged_old_file_is_tried_again_and_its_backup_is_used() {
    let world = apps();
    world.fs.put(&format!("{OLD}/{FILE}"), "{ half");
    let fake = world.open();
    assert!(fake.saved().is_none_or(|saved| saved["imported"] != true));
    world.fs.put(&format!("{OLD}/{FILE}.bak"), stored().to_string());
    let mut again = world.open();
    again.show(&Surface::new(Point::Settings, "manage"));
    assert_eq!(again.saved().expect("state")["imported"], true);
    assert_eq!(again.saved().expect("state")["excluded"].as_array().map(Vec::len), Some(1));
}

#[test]
fn with_no_old_fuyu_there_is_nothing_to_carry() {
    let world = World::with(vec![app("Paint", "")]);
    let fake = world.open();
    assert_eq!(fake.saved().expect("state")["imported"], true);
}
