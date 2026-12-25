#[path = "../src/bundled.rs"]
#[allow(dead_code)]
mod bundled;
#[path = "../../kernel/tests/fake/mod.rs"]
mod fake;

use app_kernel::Patience;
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
    bundled::install(&world.kernel, &bundle, &record).await;
    assert_eq!(now(), ("1.0.0".into(), true, None));
    world.kernel.choose_deputy(Some("@fuyu/asks")).unwrap();
    let chosen = Some("@fuyu/asks".to_owned());

    let file = world.package("@fuyu/asks", "9.9.9", "quiet", "");
    assert!(world.kernel.install(file, false, Patience::User).await.is_err());
    ships("1.1.0");
    bundled::install(&world.kernel, &bundle, &record).await;
    assert_eq!(now(), ("1.1.0".into(), true, chosen));
    assert_eq!(world.kernel.lapsed_deputy(), None);
}
