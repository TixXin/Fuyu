use std::{
    future::Future,
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Waker},
};

use agent_cursor::records::{chats, read};
use fuyu_contracts_agents::Status;
use fuyu_system_data::fs::FakeFs;
use serde_json::{Value, json};

const FOLDER: &str = "C:/home/.cursor";

fn ready<T>(future: impl Future<Output = T>) -> T {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("the fake answers at once"),
    }
}

fn kept(project: &str, id: &str, records: &[Value]) -> Arc<FakeFs> {
    let fs = Arc::new(FakeFs::default());
    let text: String = records.iter().map(|record| format!("{record}\n")).collect();
    fs.put(&format!("{FOLDER}/projects/{project}/agent-transcripts/{id}/{id}.jsonl"), text);
    fs
}

fn said(role: &str, parts: Value) -> Value {
    json!({ "role": role, "message": { "content": parts } })
}

fn words(text: &str) -> Value {
    json!([{ "type": "text", "text": text }])
}

#[test]
fn a_conversation_says_what_it_was_asked_and_what_it_is_doing() {
    let call = json!([{ "type": "text", "text": "我来看" }, { "type": "tool_use", "name": "Read", "input": { "path": "a.log" } }]);
    let records = [said("user", words("<user_query>看看日志</user_query>")), said("assistant", call)];
    let fs = kept("C-work-my-app", "a", &records);
    fs.put("C:/work/my-app/readme.md", "x");
    let listed = ready(chats(fs.clone(), FOLDER.to_owned()));
    assert_eq!(listed.len(), 1);
    let one = ready(read(fs, listed[0].clone())).expect("a conversation");
    assert_eq!((one.id.as_str(), one.title.as_str(), one.prompt.as_str()), ("a", "看看日志", "看看日志"));
    assert_eq!((one.detail.as_str(), one.reply.as_str()), ("Read a.log", "我来看"));
    assert_eq!((one.status, one.folder.as_str()), (Some(Status::Working), "C:/work/my-app"));
}

#[test]
fn the_end_of_a_turn_is_read_and_a_folder_that_is_gone_is_not_guessed() {
    let records = [
        said("user", words("修一下")),
        said("assistant", words("修好了")),
        json!({ "type": "turn_ended", "status": "error" }),
    ];
    let fs = kept("C-gone-app", "b", &records);
    let listed = ready(chats(fs.clone(), FOLDER.to_owned()));
    let one = ready(read(fs, listed[0].clone())).expect("a conversation");
    assert_eq!((one.status, one.folder.as_str(), one.reply.as_str()), (Some(Status::Failed), "", "修好了"));
}

#[test]
fn a_conversation_nobody_typed_into_is_left_out() {
    let fs = kept("C-work", "c", &[said("assistant", words("你好"))]);
    let listed = ready(chats(fs.clone(), FOLDER.to_owned()));
    assert!(ready(read(fs, listed[0].clone())).is_none());
}
