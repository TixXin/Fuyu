use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn a_service_of_another_plugin_does_not_hide_a_version() {
    let bench = Bench::new();
    let market = bench.market();
    let mut user = bench.release(B, "1.0.0");
    user["needs"] = json!(["notes/v1"]);
    bench.shop.list(1, &[official(B, &[user.clone()])]);
    market.refresh().await.unwrap();
    assert!(market.shelf().items.is_empty());

    let mut provider = bench.release("@fuyu/n", "1.0.0");
    provider["provides"] = json!(["notes/v1"]);
    bench.shop.list(2, &[official(B, &[user]), official("@fuyu/n", &[provider])]);
    market.refresh().await.unwrap();
    assert_eq!(market.shelf().items.len(), 2);
    assert_eq!(pressed(&market, B).await, Ok("1.0.0".into()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_delisted_installed_version_does_not_borrow_notes_from_an_unoffered_release() {
    let bench = Bench::new();
    let market = bench.market();
    let mut old = bench.release(B, "1.0.0");
    old["notes"] = json!({ "zh": "旧版说明" });
    bench.shop.list(1, &[official(B, &[old])]);
    market.refresh().await.unwrap();
    assert_eq!(pressed(&market, B).await, Ok("1.0.0".into()));
    bench.world.up(B).await;
    assert_eq!(market.shelf().items[0].notes.zh, "旧版说明");

    let mut beta = bench.release(B, "2.0.0-beta.1");
    beta["notes"] = json!({ "zh": "测试版说明", "en": "Beta notes" });
    bench.shop.list(2, &[official(B, &[beta])]);
    market.refresh().await.unwrap();
    let item = &market.shelf().items[0];
    assert_eq!(item.installed.as_deref(), Some("1.0.0"));
    assert!(!item.can_update);
    assert_eq!(item.notes, fuyu_api::Words::default());

    market.choose(|chosen| { chosen.beta.insert(B.to_owned()); }).unwrap();
    let item = &market.shelf().items[0];
    assert!(item.can_update);
    assert_eq!((item.notes.zh.as_str(), item.notes.en.as_str()), ("测试版说明", "Beta notes"));
}
