use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::text;
use fuyu_plugin::{Cx, Env, Node, Plugin, Surface};
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Waits {
    heard: u32,
}

#[derive(Serialize, Deserialize)]
struct Heard;

impl Plugin for Waits {
    type Act = Heard;

    fn start(&mut self, cx: &mut Cx<Heard>) {
        let handle = cx.handle();
        let waits = async move {
            handle.post(Heard);
            std::future::pending::<()>().await;
        };
        cx.run(waits, |()| Heard);
    }

    fn view(&self, _surface: &Surface, _env: &Env) -> Node {
        text("").into()
    }

    fn act(&mut self, Heard: Heard, _cx: &mut Cx<Heard>) {
        self.heard += 1;
    }
}

#[test]
fn what_a_still_running_task_posts_is_handled_without_another_message() {
    let fake = Fake::<Waits>::new().start();
    assert_eq!(fake.plugin().heard, 1);
}
