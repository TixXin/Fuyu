use fuyu_api::PluginRuntime;

use super::{B, Bench, Ordering, Pen, Stuck, by, official, packed, pressed};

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
