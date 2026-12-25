mod common;

use common::{PLUGIN_TEST_CALLER, World};
use image_host::model::{ACCESS_KEY_ID, CopyFormat, SECRET_ACCESS_KEY};
use serde_json::json;

const OLD: &str = "C:/Users/me/AppData/Roaming/com.tixxin.fuyu";
const FILE: &str = "plugins-v3/data/@fuyu/image-host/config.json";

#[test]
fn imports_old_config_last_upload_and_adopts_secrets_once() {
    let world = World::default();
    world.legacy.set_home(OLD);
    world.legacy.put_secret(PLUGIN_TEST_CALLER, ACCESS_KEY_ID);
    world.legacy.put_secret(PLUGIN_TEST_CALLER, SECRET_ACCESS_KEY);
    world.secrets.put(PLUGIN_TEST_CALLER, ACCESS_KEY_ID, "AKID");
    world.secrets.put(PLUGIN_TEST_CALLER, SECRET_ACCESS_KEY, "SECRET");

    let stored = json!({
        "config": {
            "endpoint": "https://abc.r2.cloudflarestorage.com/extra",
            "region": "auto",
            "bucket": "shots",
            "pathStyle": true,
            "prefix": "cap/",
            "publicBase": "https://img.example.test/",
            "copyAs": "markdown",
        },
        "last": {
            "url": "https://img.example.test/cap/a.png",
            "at": 1_795_000_000_000u64,
            "test": false,
        },
    });
    world.fs.put(&format!("{OLD}/{FILE}"), format!("\u{feff}{stored}"));

    let fake = world.fake().start();
    assert!(fake.plugin().imported);
    assert_eq!(fake.plugin().config.endpoint, "https://abc.r2.cloudflarestorage.com");
    assert_eq!(fake.plugin().config.bucket, "shots");
    assert!(fake.plugin().config.path_style);
    assert_eq!(fake.plugin().config.prefix, "cap/");
    assert_eq!(fake.plugin().config.public_base, "https://img.example.test");
    assert_eq!(fake.plugin().config.copy_as, CopyFormat::Markdown);
    let last = fake.plugin().last.as_ref().expect("imported last");
    assert_eq!(last.url, "https://img.example.test/cap/a.png");
    assert_eq!(last.at, 1_795_000_000_000);
    assert!(!last.test);
    assert!(fake.plugin().ui.keys.both());
}

#[test]
fn damaged_old_file_retries_next_start_and_uses_backup_when_present() {
    let world = World::default();
    world.legacy.set_home(OLD);
    world.fs.put(&format!("{OLD}/{FILE}"), "{ damaged");

    let first = world.fake().start();
    assert!(!first.plugin().imported);

    let backup = json!({
        "config": {
            "endpoint": "http://localhost:9000",
            "bucket": "backup-bucket",
        },
    });
    world.fs.put(&format!("{OLD}/{FILE}.bak"), backup.to_string());

    let second = world.fake().start();
    assert!(second.plugin().imported);
    assert_eq!(second.plugin().config.endpoint, "http://localhost:9000");
    assert_eq!(second.plugin().config.bucket, "backup-bucket");
}

#[test]
fn clean_install_without_old_fuyu_marks_imported() {
    let world = World::default();
    let fake = world.fake().start();
    assert!(fake.plugin().imported);
    assert_eq!(fake.plugin().config.region, "auto");
    assert_eq!(fake.plugin().config.prefix, "fuyu/");
}
