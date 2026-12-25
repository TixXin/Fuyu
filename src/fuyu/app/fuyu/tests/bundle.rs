#[path = "../src/bundled.rs"]
#[allow(dead_code)]
mod bundled;
#[path = "../../kernel/tests/fake/mod.rs"]
mod fake;

use app_kernel::{Patience, Status, Why};
use app_migrate::switches::Switches;
use fake::{World, quiet};

#[tokio::test]
async fn the_official_plugins_beside_the_program_are_renewed_as_before() {
    let world = World::new();
    world.fakes.script("quiet", quiet);
    let (bundle, record) = (world.home.path().join("bundle"), world.home.path().join(bundled::RECORD));
    let ships = |version: &str| {
        let package = world.package("@fuyu/asks", version, "quiet", "");
        drop(std::fs::remove_dir_all(&bundle));
        std::fs::create_dir_all(&bundle).unwrap();
        std::fs::rename(package, bundle.join("asks")).unwrap();
    };
    let now = || {
        let plugin = world.kernel.plugins().remove(0);
        (plugin.version, plugin.official, world.kernel.deputy().map(|id| id.to_string()))
    };
    ships("1.0.0");
    bundled::install(&world.kernel, &bundle, &record, None).await;
    assert_eq!(now(), ("1.0.0".into(), true, None));
    world.kernel.choose_deputy(Some("@fuyu/asks")).unwrap();
    let chosen = Some("@fuyu/asks".to_owned());

    let file = world.package("@fuyu/asks", "9.9.9", "quiet", "");
    assert!(world.kernel.install(file, false, Patience::User).await.is_err());
    ships("1.1.0");
    bundled::install(&world.kernel, &bundle, &record, None).await;
    assert_eq!(now(), ("1.1.0".into(), true, chosen));
    assert_eq!(world.kernel.lapsed_deputy(), None);
}

#[tokio::test]
async fn whether_a_new_plugin_runs_is_decided_once_and_the_old_version_has_the_say() {
    let world = World::new();
    world.fakes.script("quiet", quiet);
    let (bundle, record) = (world.home.path().join("bundle"), world.home.path().join(bundled::RECORD));
    let caps = "off_at_first = true\nsettings = [{ key = \"capsLock\", kind = \"toggle\", title = { zh = \"大写\", en = \"Caps\" }, default = false }]";
    let ships = |plugins: &[(&str, &str, &str)]| {
        drop(std::fs::remove_dir_all(&bundle));
        std::fs::create_dir_all(&bundle).unwrap();
        for (at, (id, version, more)) in plugins.iter().enumerate() {
            let package = world.package(id, version, "quiet", more);
            std::fs::rename(package, bundle.join(at.to_string())).unwrap();
        }
    };
    let off = |id: &str| world.kernel.status(id) == Some(Status::Off { why: Some(Why::User) });
    let caps_lock = |id: &str| world.kernel.settings(id).unwrap()["capsLock"].clone();

    ships(&[("@fuyu/quiet-at-first", "1.0.0", caps), ("@fuyu/plain", "1.0.0", "")]);
    bundled::install(&world.kernel, &bundle, &record, None).await;
    assert!(off("@fuyu/quiet-at-first") && !off("@fuyu/plain"));

    let old = Switches::default();
    ships(&[("@fuyu/system-indicators", "1.0.0", caps), ("@fuyu/stock", "1.0.0", "")]);
    bundled::install(&world.kernel, &bundle, &record, Some(&old)).await;
    assert!(!off("@fuyu/system-indicators") && off("@fuyu/stock"));
    assert_eq!(caps_lock("@fuyu/system-indicators"), true);

    world.kernel.turn_on("@fuyu/stock").await.unwrap();
    world.kernel.turn_off("@fuyu/system-indicators", Why::User).await.unwrap();
    world.kernel.set("@fuyu/system-indicators", "capsLock", Some(false.into())).unwrap();
    ships(&[("@fuyu/system-indicators", "1.1.0", caps), ("@fuyu/stock", "1.1.0", "")]);
    bundled::install(&world.kernel, &bundle, &record, Some(&old)).await;
    assert!(off("@fuyu/system-indicators") && !off("@fuyu/stock"));
    assert_eq!(caps_lock("@fuyu/system-indicators"), false);
}
