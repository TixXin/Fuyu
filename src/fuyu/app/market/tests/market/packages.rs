use std::{sync::Arc, time::Duration};

use fuyu_api::PluginRuntime;

use super::{B, Bench, Ordering, Pen, Status, Stuck, Why, by, json, lock, official, packed, pressed};

#[tokio::test(flavor = "multi_thread")]
async fn the_author_and_the_package_must_agree_with_the_listed_runtime() {
    let bench = Bench::new();
    let market = bench.market();
    let id = "@ann/b";
    let pen = Pen::new(5);
    let mut wrong = bench.release(id, "1.0.0");
    wrong["runtime"] = "node".into();
    let mut listing = by(&pen, id, vec![wrong]);
    listing["versions"][0]["runtime"] = "rust".into();
    bench.shop.list(1, std::slice::from_ref(&listing));
    market.refresh().await.unwrap();
    assert!(market.shelf().items.is_empty());

    listing["versions"][0]["runtime"] = "node".into();
    bench.shop.list(2, &[listing]);
    market.refresh().await.unwrap();
    assert_eq!(market.shelf().items[0].runtime, PluginRuntime::Node);
    assert!(matches!(pressed(&market, id).await, Err(Stuck::Damaged(why)) if why.contains("runtime")));
    assert_eq!(bench.version(id), None);

    let folder = bench.world.package(id, "2.0.0", "quiet", r#"runtime = "node""#);
    std::fs::remove_file(folder.join("plugin.wasm")).unwrap();
    let bytes = packed(&folder, &[("plugin.mjs", b"export default {}".to_vec())]);
    let mut release = bench.shop.release(id, "2.0.0", &bytes);
    release["runtime"] = "node".into();
    bench.shop.list(3, &[by(&pen, id, vec![release])]);
    market.refresh().await.unwrap();
    let failure = pressed(&market, id).await.unwrap_err();
    assert!(matches!(&failure, Stuck::Refused(why) if why.contains("Node")));
    assert_eq!(market.shelf().items[0].stuck.as_ref(), Some(&failure));
    assert_eq!(bench.version(id), None);
    assert_eq!(bench.world.fakes.launches.load(Ordering::SeqCst), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_package_that_is_not_the_listed_one_is_never_installed() {
    let bench = Bench::new();
    let release = bench.release(B, "1.0.0");
    let good = bench.shop.take("b-1.0.0.fuyu").unwrap();
    let mut changed = good.clone();
    changed[1000] ^= 1;
    let longer = [&good[..], b"more"].concat();
    let shorter = good[..good.len() - 1].to_vec();
    bench.shop.list(1, &[official(B, &[release])]);
    let market = bench.market();
    market.refresh().await.unwrap();
    for (what, bytes) in [("changed", changed), ("longer", longer), ("shorter", shorter)] {
        bench.shop.put("b-1.0.0.fuyu", bytes);
        let why = pressed(&market, B).await.unwrap_err();
        assert!(matches!(why, Stuck::NotTrusted(_) | Stuck::Offline(_)), "{what}: {why:?}");
        assert_eq!(bench.version(B), None, "{what}");
        assert_eq!(market.shelf().items[0].stuck, Some(why));
    }
    let another = bench.shop.release(B, "1.0.0", &bench.package("@fuyu/c", "1.0.0", "quiet"));
    bench.shop.list(2, &[official(B, &[another])]);
    market.refresh().await.unwrap();
    assert!(matches!(pressed(&market, B).await, Err(Stuck::Damaged(_))));
    let mut other_version = bench.release(B, "1.0.1");
    other_version["version"] = "9.0.0".into();
    bench.shop.list(3, &[official(B, &[other_version])]);
    market.refresh().await.unwrap();
    assert!(matches!(pressed(&market, B).await, Err(Stuck::Damaged(_))));
    let program = packed(&bench.world.package(B, "9.1.0", "quiet", ""), &[("run.exe", b"MZ".to_vec())]);
    bench.shop.list(4, &[official(B, &[bench.shop.release(B, "9.1.0", &program)])]);
    market.refresh().await.unwrap();
    assert!(matches!(pressed(&market, B).await, Err(Stuck::Damaged(_))));
    assert_eq!(bench.world.kernel.plugins().len(), 0);
    bench.shop.put("b-1.0.0.fuyu", good);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_disabled_plugin_is_marked_revoked_and_local_files_respect_revocations() {
    let bench = Bench::new();
    let id = "@ann/b";
    let local = "@ann/c";
    bench.world.install(id, "quiet", "").await;
    bench.world.kernel.turn_off(id, Why::User).await.unwrap();
    bench.shop.list(1, &[]);
    let entry = json!([{
        "id": "one", "name": local, "version": "1.0.0", "level": "disable",
        "reason": { "zh": "恶意包", "en": "malicious" },
    }]);
    bench.shop.revoke_and(2, &entry, "1.0.1");
    let market = bench.market();
    market.refresh().await.unwrap();
    assert!(matches!(bench.world.kernel.status(id), Some(Status::Off { why: Some(Why::Revoked { .. }) })));
    assert!(bench.world.kernel.turn_on(id).await.is_err());
    let revoked_file = bench.world.package(local, "1.0.0", "quiet", "");
    assert_eq!(market.install_file(revoked_file, false).await, Err(Stuck::Withdrawn("恶意包".into())));
    assert_eq!(bench.version(local), None);
    let blocked_by_host = bench.world.package("@ann/d", "1.0.0", "quiet", "");
    assert!(matches!(market.install_file(blocked_by_host, false).await, Err(Stuck::Withdrawn(_))));
    assert_eq!(bench.version("@ann/d"), None);
    bench.shop.revoke_and(3, &entry, "1.0.0");
    market.refresh().await.unwrap();
    assert_eq!(bench.world.kernel.status(id), Some(Status::Off { why: Some(Why::User) }));
    bench.shop.revoke_and(4, &entry, "1.0.1");
    market.refresh().await.unwrap();
    bench.world.kernel.uninstall(id, false).await.unwrap();
    bench.shop.revoke_and(5, &entry, "1.0.0");
    market.refresh().await.unwrap();
    let fresh = bench.world.package(id, "1.0.1", "quiet", "");
    assert_eq!(market.install_file(fresh, false).await, Ok(false));
    bench.world.up(id).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_install_during_an_in_flight_refresh_waits_and_succeeds() {
    let bench = Bench::new();
    bench.shop.list(1, &[official(B, &[bench.release(B, "1.0.0")])]);
    let (arrived, waiting) = tokio::sync::oneshot::channel();
    let (resume, paused) = std::sync::mpsc::channel();
    lock(&bench.shop.shelves).pause_list = Some((arrived, paused));
    let market = bench.market();
    let checking = {
        let market = Arc::clone(&market);
        tokio::spawn(async move { market.refresh().await })
    };
    tokio::time::timeout(Duration::from_secs(30), waiting).await.unwrap().unwrap();
    let before = bench.told.load(Ordering::SeqCst);
    let installing = {
        let market = Arc::clone(&market);
        tokio::spawn(async move { pressed(&market, B).await })
    };
    tokio::time::timeout(Duration::from_secs(5), async {
        while bench.told.load(Ordering::SeqCst) == before {
            tokio::task::yield_now().await;
        }
    }).await.unwrap();
    tokio::task::yield_now().await;
    resume.send(()).unwrap();
    checking.await.unwrap().unwrap();
    assert_eq!(installing.await.unwrap(), Ok("1.0.0".into()));
    assert!(market.shelf().items[0].stuck.is_none());
}
