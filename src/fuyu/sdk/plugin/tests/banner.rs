use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Banner, text};
use fuyu_plugin::{Closed, Cx, DeliveryState, Env, Node, Plugin, Surface};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Asks {
    closed: Vec<String>,
    deliveries: Vec<(String, u64, DeliveryState)>,
}

impl Plugin for Asks {
    type Act = ();

    fn start(&mut self, cx: &mut Cx<()>) {
        cx.banner("ask", &Banner { title: "?".into(), ..Banner::default() });
    }

    fn banner_delivery(&mut self, id: &str, state: DeliveryState, cx: &mut Cx<()>) {
        self.deliveries.push((id.into(), cx.delivery_revision().unwrap(), state));
    }

    fn banner_closed(&mut self, id: &str, why: Closed, _cx: &mut Cx<()>) {
        self.closed.push(format!("{id} {why:?}"));
    }

    fn view(&self, _surface: &Surface, _env: &Env) -> Node {
        text("").into()
    }

    fn act(&mut self, (): (), _cx: &mut Cx<()>) {}
}

#[test]
fn closing_a_banner_tells_the_plugin_which_one_and_why() {
    let mut fake = Fake::<Asks>::new().start();
    fake.close_banner("ask", Closed::Dismissed);
    assert_eq!(fake.plugin().closed, ["ask Dismissed"]);
    assert!(fake.banner("ask").is_none());
}

#[test]
fn a_queued_banner_can_be_shown_then_closed() {
    use DeliveryState::{Queued, Shown, Unavailable};
    let mut fake = Fake::<Asks>::new().start();
    fake.deliver_banner("ask", 7, Queued);
    fake.deliver_banner("ask", 7, Shown);
    fake.deliver_banner("ask", 8, Unavailable);
    assert_eq!(fake.plugin().deliveries, [
        ("ask".into(), 7, Queued), ("ask".into(), 7, Shown), ("ask".into(), 8, Unavailable)
    ]);
    assert!(fake.plugin().closed.is_empty());
    fake.close_banner("ask", Closed::HandedBack);
    assert_eq!(fake.plugin().closed, ["ask HandedBack"]);
}
