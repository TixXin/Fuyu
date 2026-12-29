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
