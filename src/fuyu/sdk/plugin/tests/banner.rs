use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::{Banner, text};
use fuyu_plugin::{Closed, Cx, Env, Node, Plugin, Surface};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Asks {
    closed: Vec<String>,
}

impl Plugin for Asks {
    type Act = ();

    fn start(&mut self, cx: &mut Cx<()>) {
        cx.banner("ask", &Banner { title: "?".into(), ..Banner::default() });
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
