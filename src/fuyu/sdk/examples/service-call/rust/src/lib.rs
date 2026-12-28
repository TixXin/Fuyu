use std::sync::Arc;

use fuyu_plugin::{
    Cx, Env, Failure, Handle, Node, Plugin, Reply, Surface, Texts,
    api::{BoxFuture, Caller},
    service,
    view::{button, column, text},
};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub struct Add {
    pub by: u32,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Tally {
    pub total: u32,
}

service! {
    pub trait RustTally as RustTallyV1 = "@demo/rust-tally/v1" {
        async fn add(Add) -> Tally;
        state total -> Tally;
    }
}

service! {
    pub trait NodeTally as NodeTallyV1 = "@demo/node-tally/v1" {
        async fn add(Add) -> Tally;
        state total -> Tally;
    }
}

struct Server(Handle<Act>);

impl RustTally for Server {
    fn add(&self, _: Caller, request: Add) -> BoxFuture<'_, Result<Tally, Failure>> {
        Box::pin(self.0.request(move |reply| Act::Add(request.by, reply)))
    }
}

#[derive(Serialize, Deserialize)]
pub enum Act {
    Press,
    #[serde(skip)]
    Add(u32, Reply<Tally>),
    #[serde(skip)]
    Answered(Result<Tally, Failure>),
    #[serde(skip)]
    Heard(Tally),
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Counter {
    total: u32,
    #[serde(skip)]
    theirs: Option<u32>,
    #[serde(skip)]
    problem: Option<String>,
}

impl Plugin for Counter {
    type Act = Act;

    const TEXT: Texts = Texts { zh: include_str!("../text/zh.toml"), en: include_str!("../text/en.toml") };

    fn start(&mut self, cx: &mut Cx<Act>) {
        cx.provide::<RustTallyV1>(Arc::new(Server(cx.handle())));
        cx.publish(RustTallyV1::total(), &Tally { total: self.total });
        cx.watch(NodeTallyV1::total(), (), Act::Heard);
    }

    fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
        match act {
            Act::Press => {
                let other = cx.service::<NodeTallyV1>();
                cx.run(async move { other.add(Caller::default(), Add { by: 1 }).await }, Act::Answered);
            }
            Act::Add(by, reply) => {
                self.total = self.total.saturating_add(by);
                let now = Tally { total: self.total };
                cx.publish(RustTallyV1::total(), &now);
                reply.send(Ok(now));
            }
            Act::Answered(Ok(tally)) | Act::Heard(tally) => {
                self.theirs = Some(tally.total);
                self.problem = None;
            }
            Act::Answered(Err(failure)) => self.problem = Some(failure.code),
        }
    }

    fn view(&self, _: &Surface, env: &Env) -> Node {
        let theirs = match (&self.problem, self.theirs) {
            (Some(problem), _) => problem.clone(),
            (None, Some(total)) => total.to_string(),
            (None, None) => "-".to_owned(),
        };
        column([
            Node::from(text(env.tf("mine", &[("count", &self.total)]))),
            text(env.tf("theirs", &[("count", &theirs)])).into(),
            button(env.t("press")).primary().on(Act::Press).into(),
        ])
        .into()
    }
}

fuyu_plugin::export!(Counter);
