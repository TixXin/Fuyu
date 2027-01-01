use std::{sync::{Arc, Mutex}, task::{Context, Waker}};

use fuyu_api::{
    BoxFuture, Failure, Inbound, PluginRuntime::{self, Node, Rust}, Setting, SettingKind, SettingsOptions, SettingsQuery,
};
use serde_json::json;
use tokio::{sync::mpsc, time::advance};

use super::OptionCaller::{self, Direct, Loader};
use crate::{Kernel, Running, lock, unit::{Msg, Phase, Unit, pump::tests::setup_with_capacity}};

type Request = BoxFuture<'static, Result<SettingsOptions, Failure>>;

#[derive(Default)]
struct Author(Mutex<Vec<Inbound>>);

impl Running for Author {
    fn stop(&self) {}

    fn turn(&self, count: u32, batch: Vec<u8>) {
        let messages: Vec<Inbound> = serde_json::from_slice(&batch).unwrap();
        assert_eq!(count as usize, messages.len());
        assert!(batch.len() <= crate::BATCH_LIMIT);
        lock(&self.0).extend(messages);
    }
}

struct Rig {
    kernel: Kernel,
    unit: Unit,
    mail: mpsc::UnboundedReceiver<Msg>,
    author: Arc<Author>,
}

impl Rig {
    fn new(runtime: PluginRuntime, capacity: usize) -> Self {
        let (kernel, mut unit, mail) = setup_with_capacity(runtime, capacity);
        let mut package = unit.package.as_deref().unwrap().clone();
        let screen = Setting::new("screen".into(), SettingKind::Text, Default::default());
        let layout = Setting::new("layout".into(), SettingKind::Select, Default::default())
            .with_extra([
                ("options_from".into(), json!("layouts")),
                ("depends_on".into(), json!(["screen"])),
                ("searchable".into(), json!(true)),
            ].into());
        Arc::make_mut(&mut package.manifest).settings = vec![screen, layout];
        let package = Arc::new(package);
        lock(&kernel.0.book).packages.insert(unit.id.clone(), package.clone());
        unit.package = Some(package);
        unit.settings.insert("screen".into(), json!("left"));
        let author = Arc::new(Author::default());
        unit.copy = Some(author.clone());
        unit.phase = Phase::Running;
        Self { kernel, unit, mail, author }
    }

    fn post(&self, caller: OptionCaller, word: &str, screen: &str) -> Request {
        let manifest = self.unit.package.as_ref().unwrap().manifest.clone();
        let query = SettingsQuery {
            key: "layout".into(), options_from: "layouts".into(), query: word.into(),
            values: [("screen".into(), json!(screen))].into(),
        };
        let mut request = match caller {
            Loader => self.kernel.load_settings_options(manifest, query),
            Direct => self.kernel.settings_options_for(manifest, query),
        };
        assert!(request.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending());
        request
    }

    async fn ask(&mut self, caller: OptionCaller, word: &str) -> Request {
        let request = self.post(caller, word, "left");
        self.unit.hear(self.mail.try_recv().unwrap()).await;
        request
    }

    async fn deliver(&mut self, expected: &[(u64, &str)], cancelled: &[u64]) {
        self.unit.pump();
        let mut calls = Vec::new();
        let mut stops = Vec::new();
        for message in std::mem::take(&mut *lock(&self.author.0)) {
            match message {
                Inbound::Call { id, service, method, body, caller } => {
                    assert_eq!(service, Inbound::SETTINGS_SERVICE);
                    assert_eq!(method, Inbound::SETTINGS_OPTIONS);
                    assert!(caller.is_empty());
                    let query: SettingsQuery = serde_json::from_str(body.get()).unwrap();
                    assert_eq!(query.key, "layout");
                    assert_eq!(query.values["screen"], "left");
                    calls.push((id, query.query));
                }
                Inbound::Cancel { id } => stops.push(id),
                Inbound::Settings { .. } => {}
                _ => panic!(),
            }
        }
        stops.sort_unstable();
        assert_eq!(stops, cancelled);
        assert_eq!(calls.iter().map(|(id, q)| (*id, q.as_str())).collect::<Vec<_>>(), expected);
        self.unit.heard(b"[]", true).await;
    }

    async fn answer(&mut self, id: u64, value: &str) {
        let batch = json!([{"done":{"id":id,"body":{"key":"layout","items":[value]}}}]);
        self.unit.heard(batch.to_string().as_bytes(), false).await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_full_queue_and_batch_keep_ownership_until_each_request_is_sent() {
    const FULL: usize = 256;
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime, FULL + 3);
        for _ in 0..FULL {
            rig.unit.say(&Inbound::Drive { name: "x".into(), value: 0.0, final_value: true });
        }
        let red = rig.ask(Loader, "red").await;
        let first = rig.ask(Direct, "first").await;
        let blue = rig.ask(Loader, "blue").await;
        let next = rig.ask(Direct, "next").await;
        assert!(first.await.unwrap_err().is(Failure::CANCELLED));
        let overflow = rig.ask(Loader, "extra").await;
        assert!(overflow.await.unwrap_err().is("busy"));
        rig.unit.pump();
        let full = std::mem::take(&mut *lock(&rig.author.0));
        assert_eq!(full.len(), FULL);
        assert!(full.iter().all(|m| matches!(m, Inbound::Drive { .. })));
        drop(red);
        rig.unit.hear(rig.mail.try_recv().unwrap()).await;
        rig.unit.heard(b"[]", true).await;
        rig.deliver(&[(1, "blue"), (2, "next")], &[]).await;
        rig.answer(2, "direct").await;
        rig.answer(1, "choice").await;
        assert_eq!(blue.await.unwrap().items, [json!("choice")]);
        assert_eq!(next.await.unwrap().items, [json!("direct")]);
        assert!(rig.unit.calm() && rig.mail.is_empty());
    }
}

#[tokio::test(start_paused = true)]
async fn a_late_cancel_and_reply_after_timeout_cannot_touch_the_retry() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime, 3);
        let old = rig.ask(Loader, "red").await;
        rig.deliver(&[(1, "red")], &[]).await;
        advance(rig.unit.shared.limits.ask).await;
        assert!(old.await.unwrap_err().is(Failure::TIMEOUT));
        let late = rig.mail.try_recv().unwrap();
        assert!(matches!(late, Msg::CancelCall(_)));
        let retry = rig.ask(Loader, "red").await;
        rig.deliver(&[(2, "red")], &[]).await;
        rig.unit.hear(late).await;
        rig.deliver(&[], &[1]).await;
        rig.answer(1, "late").await;
        rig.answer(2, "fresh").await;
        assert_eq!(retry.await.unwrap().items, [json!("fresh")]);
        assert!(rig.unit.calm() && rig.mail.is_empty());
    }
}

#[tokio::test(start_paused = true)]
async fn only_a_real_dependency_change_cancels_all_readers_and_only_sent_queries_get_cancel() {
    for runtime in [Rust, Node] {
        let mut rig = Rig::new(runtime, 3);
        let red = rig.ask(Loader, "red").await;
        let blue = rig.ask(Loader, "blue").await;
        let direct = rig.ask(Direct, "").await;
        rig.deliver(&[(1, "red"), (2, "blue"), (3, "")], &[]).await;
        let stale = rig.post(Direct, "", "right");
        rig.unit.hear(rig.mail.try_recv().unwrap()).await;
        assert!(stale.await.unwrap_err().is(Failure::CANCELLED));
        let mut settings = rig.unit.settings.clone();
        settings.insert("note".into(), json!("unrelated"));
        rig.unit.hear(Msg::Settings(settings.clone())).await;
        rig.deliver(&[], &[]).await;
        let queued = rig.ask(Loader, "green").await;
        drop(blue);
        let late = rig.mail.try_recv().unwrap();
        settings.insert("screen".into(), json!("right"));
        rig.unit.hear(Msg::Settings(settings)).await;
        rig.unit.hear(late).await;
        rig.deliver(&[], &[1, 2, 3]).await;
        for old in [red, direct, queued] {
            assert!(old.await.unwrap_err().is(Failure::CANCELLED));
        }
        assert!(rig.unit.calm() && rig.mail.is_empty());
    }
}
