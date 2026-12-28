use std::sync::Arc;

use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::text;
use fuyu_plugin::{Cx, Env, Failure, Handle, Node, Plugin, Reply, Surface, service};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Serialize, Deserialize)]
struct Add {
    by: u32,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Tally {
    total: u32,
}

service! {
    trait Mine as MineV1 = "@demo/mine/v1" {
        async fn add(Add) -> Tally;
        state total -> Tally;
    }
}

service! {
    trait Theirs as TheirsV1 = "@demo/theirs/v1" {
        async fn add(Add) -> Tally;
    }
}

struct Server(Handle<Act>);

impl Mine for Server {
    fn add(&self, _: Caller, request: Add) -> BoxFuture<'_, Result<Tally, Failure>> {
        Box::pin(self.0.request(move |reply| Act::Add(request.by, reply)))
    }
}

#[derive(Serialize, Deserialize)]
enum Act {
    #[serde(skip)]
    Add(u32, Reply<Tally>),
    #[serde(skip)]
    Answered(Result<Tally, Failure>),
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Counter {
    total: u32,
    theirs: u32,
}

impl Plugin for Counter {
    type Act = Act;

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.provide::<MineV1>(Arc::new(Server(cx.handle())));
        cx.publish(MineV1::total(), &Tally { total: self.total });
        let other = cx.service::<TheirsV1>();
        cx.run(async move { other.add(Caller::default(), Add { by: 1 }).await }, Act::Answered);
    }

    fn view(&self, _: &Surface, _: &Env) -> Node {
        text("").into()
    }

    fn act(&mut self, act: Act, _: &mut Cx<Act>) {
        match act {
            Act::Add(by, reply) => {
                self.total += by;
                reply.send(Ok(Tally { total: self.total }));
            }
            Act::Answered(answer) => self.theirs = answer.map_or(0, |tally| tally.total),
        }
    }
}

#[test]
fn a_custom_service_speaks_the_same_json_in_both_directions() {
    let mut fake = Fake::<Counter>::new().start();
    assert_eq!(fake.serves(), ["@demo/mine/v1".to_owned()]);

    let call = &fake.calls()[0];
    assert_eq!((call.service.as_str(), call.method.as_str()), ("@demo/theirs/v1", "add"));
    assert_eq!(call.body, json!({ "by": 1 }));
    let id = call.id;
    fake.reply(id, &json!({ "total": 7 }));
    assert_eq!(fake.plugin().theirs, 7);

    let answer = fake.call_service("@demo/mine/v1", "add", &json!({ "by": 2 }));
    assert_eq!(answer.and_then(Result::ok), Some(json!({ "total": 2 })));
    let wrong = fake.call_service("@demo/mine/v1", "add", &json!({ "by": "two" }));
    assert_eq!(wrong.and_then(Result::err).map(|failure| failure.code), Some(Failure::BAD_PARAMS.to_owned()));
}
