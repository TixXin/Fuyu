mod support;

use std::sync::Arc;

use fuyu_contracts_agents::jump::TerminalsV1;
use fuyu_plugin::Plugin;
use fuyu_plugin::api::{Caller, Contract, Inbound, raw};
use fuyu_plugin::fake::{Fake, assert_texts};
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_desktop::windows::{FakeWindows, Windows, WindowsV1};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_machine::process::{FakeProcess, ProcessV1};
use serde_json::json;
use support::{wait, window};
use terminals::Jumps;

const CARGO: &str = include_str!("../Cargo.toml");

#[test]
fn it_serves_terminals_and_brings_a_window_forward_without_the_missing_capability() {
    let windows = Arc::new(FakeWindows::default());
    windows.set_windows(vec![window(1, 9, "chrome", "news"), window(2, 50, "cmd", "cmd fix the login")]);
    let mut fake: Fake<Jumps> = Fake::new()
        .manifest(CARGO)
        .serve::<WindowsV1>(windows.clone())
        .serve::<ProcessV1>(Arc::new(FakeProcess::default()))
        .serve::<FsV1>(Arc::new(FakeFs::default()))
        .serve::<ShellIntegrationV1>(Arc::new(FakeShellIntegration::default()))
        .start();
    assert_eq!(fake.serves(), ["terminals/v1"]);
    fake.send(Inbound::Call {
        id: 9_000,
        service: TerminalsV1::NAME.to_owned(),
        method: "jump".to_owned(),
        body: raw(&json!({ "agent": "claudeCode", "session": "s", "title": "fix the login" })).unwrap(),
        caller: vec!["@someone/else".to_owned()],
    });
    for call in fake.calls().to_vec() {
        fake.fail(call.id, "not-ready", "no such service");
    }
    let front = wait(windows.front(Caller::default(), ())).unwrap();
    assert_eq!(front.map(|one| one.id), Some(2));
    assert_texts(Jumps::TEXT);
}
