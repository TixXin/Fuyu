#[path = "../src/bundled.rs"]
#[allow(dead_code)]
mod bundled;
#[path = "../../kernel/tests/fake/mod.rs"]
mod fake;

use app_kernel::{Patience, Status, Why};
use fake::{World, quiet};

struct Had;

impl bundled::Before for Had {
    fn wanted(&self, plugin: &str) -> Option<bool> {
        Some(plugin == "@fuyu/had")
    }

    fn settings(&self, plugin: &str) -> Vec<(&'static str, bool)> {
        if plugin == "@fuyu/had" { vec![("showOnBar", false)] } else { Vec::new() }
    }
}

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
    bundled::install(&world.kernel, &bundle, &record, None::<&Had>).await;
    assert_eq!(now(), ("1.0.0".into(), true, None));
    world.kernel.choose_deputy(Some("@fuyu/asks")).unwrap();
    let chosen = Some("@fuyu/asks".to_owned());

    let file = world.package("@fuyu/asks", "9.9.9", "quiet", "");
    assert!(world.kernel.install(file, false, Patience::User).await.is_err());
    ships("1.1.0");
    bundled::install(&world.kernel, &bundle, &record, None::<&Had>).await;
    assert_eq!(now(), ("1.1.0".into(), true, chosen));
    assert_eq!(world.kernel.lapsed_deputy(), None);
}

#[tokio::test]
async fn whether_a_new_plugin_runs_is_decided_once_and_the_old_version_has_the_say() {
    let world = World::new();
    world.fakes.script("quiet", quiet);
    let (bundle, record) = (world.home.path().join("bundle"), world.home.path().join(bundled::RECORD));
    let bar = "off_at_first = true\nsettings = [{ key = \"showOnBar\", kind = \"toggle\", title = { zh = \"收起条\", en = \"Bar\" }, default = true }]";
    let ships = |plugins: &[(&str, &str, &str)]| {
        drop(std::fs::remove_dir_all(&bundle));
        std::fs::create_dir_all(&bundle).unwrap();
        for (at, (id, version, more)) in plugins.iter().enumerate() {
            let package = world.package(id, version, "quiet", more);
            std::fs::rename(package, bundle.join(at.to_string())).unwrap();
        }
    };
    let off = |id: &str| world.kernel.status(id) == Some(Status::Off { why: Some(Why::User) });
    let on_bar = |id: &str| world.kernel.settings(id).unwrap()["showOnBar"].clone();

    ships(&[("@fuyu/quiet-at-first", "1.0.0", bar), ("@fuyu/plain", "1.0.0", "")]);
    bundled::install(&world.kernel, &bundle, &record, None::<&Had>).await;
    assert!(off("@fuyu/quiet-at-first") && !off("@fuyu/plain"));

    ships(&[("@fuyu/had", "1.0.0", bar), ("@fuyu/had-not", "1.0.0", "")]);
    bundled::install(&world.kernel, &bundle, &record, Some(&Had)).await;
    assert!(!off("@fuyu/had") && off("@fuyu/had-not"));
    assert_eq!(on_bar("@fuyu/had"), false);

    world.kernel.turn_on("@fuyu/had-not").await.unwrap();
    world.kernel.turn_off("@fuyu/had", Why::User).await.unwrap();
    world.kernel.set("@fuyu/had", "showOnBar", Some(true.into())).unwrap();
    ships(&[("@fuyu/had", "1.1.0", bar), ("@fuyu/had-not", "1.1.0", "")]);
    bundled::install(&world.kernel, &bundle, &record, Some(&Had)).await;
    assert!(off("@fuyu/had") && !off("@fuyu/had-not"));
    assert_eq!(on_bar("@fuyu/had"), true);
}
