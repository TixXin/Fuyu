use std::sync::Arc;

use fuyu_contracts_agents::harness::HarnessV1;
use fuyu_libs_agents::{Desk, Found, Harness};
use fuyu_plugin::{Movable, Texts, fake::Fake};
use fuyu_system_data::fs::Fs;
use fuyu_system_relay::Relay;

#[derive(Default)]
struct Demo;

impl Harness for Demo {
    const AGENT: &'static str = "demo";
    const CHANNELS: &'static [&'static str] = &[];
    const CONFIG_ENV: &'static str = "CONFIG";
    const TEXT: Texts = Texts::NONE;
    const APPROVES: bool = false;

    fn path(_: &str, _: &str, _: &str) -> String {
        String::new()
    }

    fn check(_: Arc<dyn Fs>, _: Arc<dyn Relay>, _: String, _: String) -> impl Future<Output = Found> + Movable + 'static {
        std::future::ready(Found::Missing)
    }

    fn install(
        _: Arc<dyn Fs>, _: Arc<dyn Relay>, _: String, _: String,
    ) -> impl Future<Output = Result<Vec<String>, String>> + Movable + 'static {
        std::future::ready(Ok(Vec::new()))
    }

    fn uninstall(
        _: Arc<dyn Fs>, _: String, _: String, _: Vec<String>,
    ) -> impl Future<Output = Result<(), String>> + Movable + 'static {
        std::future::ready(Ok(()))
    }
}

fn call(host: &Fake<Desk<Demo>>, method: &str) -> u64 {
    host.calls().iter().find(|c| c.method == method).unwrap().id
}

#[test]
fn failed_reports_are_resent_after_waiting_without_a_second_wanted_event() {
    let mut host = Fake::<Desk<Demo>>::new().strict().start();
    assert_eq!(host.emit(HarnessV1::wanted(), &()), 1);
    for method in ["put", "approvals"] {
        let id = call(&host, method);
        host.fail(id, "not-ready", "offline");
        assert!(!host.calls().iter().any(|c| c.method == method));
        let wait = call(&host, "wait");
        assert_eq!(host.calls().iter().find(|c| c.id == wait).unwrap().body["millis"], 5_000);
        host.pass(5_000);
        host.reply(wait, &());
        let retry = call(&host, method);
        assert_ne!(id, retry);
        host.reply(retry, &());
    }
    host.change_settings(Default::default());
    assert!(!host.calls().iter().any(|c| matches!(c.method.as_str(), "put" | "approvals" | "wait")));
}
