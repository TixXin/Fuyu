use std::future::Future;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use fuyu_contracts_agents::transcript::{Missing, Page, Who};
use fuyu_plugin::api::{BoxFuture, Caller, Failure};
use fuyu_system_data::fs::{Contents, FakeFs, Fs, Read, Stat, Status};
use serde_json::json;

use super::{CHUNK, page};
use crate::record::Format;

impl super::Records for FakeFs {
    fn read(&self, caller: Caller, read: Read) -> BoxFuture<'_, Result<Contents, Failure>> {
        Fs::read(self, caller, read)
    }

    fn stat(&self, caller: Caller, stat: Stat) -> BoxFuture<'_, Result<Vec<Status>, Failure>> {
        Fs::stat(self, caller, stat)
    }
}

const PATH: &str = "C:/u/.claude/projects/p/s.jsonl";

fn now<T>(future: impl Future<Output = T>) -> T {
    let mut context = Context::from_waker(Waker::noop());
    match pin!(future).poll(&mut context) {
        Poll::Ready(value) => value,
        Poll::Pending => panic!("the fake did not answer at once"),
    }
}

fn user(text: &str) -> String {
    json!({"type": "user", "message": {"role": "user", "content": text}}).to_string() + "\n"
}

fn agent(text: &str) -> String {
    json!({"type": "assistant", "message": {"content": [{"type": "text", "text": text}]}}).to_string() + "\n"
}

fn tool_result(bytes: usize) -> String {
    let block = json!({"type": "tool_result", "tool_use_id": "t", "content": "x".repeat(bytes)});
    json!({"type": "user", "message": {"role": "user", "content": [block]}}).to_string() + "\n"
}

fn picture(text: &str, bytes: usize) -> String {
    let image = json!({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "x".repeat(bytes)}});
    json!({"type": "user", "message": {"role": "user", "content": [{"type": "text", "text": text}, image]}}).to_string() + "\n"
}

fn read(record: &str, before: u64) -> Page {
    let fs = FakeFs::default();
    fs.put(PATH, record);
    now(page(&fs, PATH, Format::Claude, before))
}

fn whole(record: &str) -> (Vec<String>, usize) {
    let (mut all, mut before, mut pages) = (Vec::new(), 0, 0);
    loop {
        let found = read(record, before);
        assert_eq!(found.missing, None);
        all.splice(0..0, found.entries.into_iter().map(|one| one.text));
        pages += 1;
        before = found.before;
        if before == 0 {
            return (all, pages);
        }
        assert!(pages < 100, "it goes on for ever");
    }
}

#[test]
fn the_newest_page_comes_first_and_the_older_ones_lose_and_repeat_nothing() {
    let mut record = String::new();
    let mut wanted = Vec::new();
    for turn in 0..150 {
        let (asked, told) = (format!("问 {turn}"), format!("答 {turn} {}", "长".repeat(900)));
        record += &user(&asked);
        record += &agent(&told);
        record += &tool_result(3_000);
        wanted.extend([asked, told]);
    }
    assert!(record.len() as u64 > 3 * CHUNK);
    let newest = read(&record, 0);
    assert_eq!(newest.entries.len(), 40);
    assert_eq!(newest.entries[39].who, Who::Agent);
    assert!(newest.entries[38].text.starts_with("问 149"));
    let (all, pages) = whole(&record);
    assert_eq!(all, wanted);
    assert!(pages >= 8);
}

#[test]
fn a_line_longer_than_a_piece_and_one_too_long_to_read_do_not_hide_what_is_older() {
    let record = user("开头") + &agent("好") + &tool_result(5 * CHUNK as usize) + &agent("读完了");
    assert_eq!(whole(&record).0, ["开头", "好", "读完了"]);
    let record = user("开头") + &tool_result(20 * CHUNK as usize) + &agent("读完了");
    assert_eq!(whole(&record).0, ["开头", "读完了"]);
    let record = user("开头") + &tool_result(6 * CHUNK as usize).repeat(3);
    assert_eq!(whole(&record), (vec!["开头".to_owned()], 1));
}

#[test]
fn what_is_said_beside_a_picture_longer_than_a_piece_is_kept() {
    let piece = CHUNK as usize;
    for bytes in [piece - picture("看图", 0).len(), 3 * piece, 7 * piece] {
        let record = agent("好") + &tool_result(2 * piece) + &picture("看图", bytes);
        assert_eq!(whole(&record).0, ["好", "看图"]);
    }
}

#[test]
fn what_the_program_adds_is_left_out_keys_are_hidden_and_a_half_written_line_waits() {
    let meta = json!({"type": "user", "isMeta": true, "message": {"content": "内部"}}).to_string() + "\n";
    let record = meta
        + &user("<system-reminder>别显示</system-reminder>\n查一下 API_KEY=abcdef")
        + &agent("好了\n\n✓")
        + r#"{"type":"assistant","message":{"content":[{"type":"text","text":"半"#;
    let found = read(&record, 0);
    let texts: Vec<&str> = found.entries.iter().map(|one| one.text.as_str()).collect();
    assert_eq!(texts, ["查一下 API_KEY=[REDACTED]", "好了"]);
    assert_eq!(found.before, 0);
}

#[test]
fn an_entry_keeps_its_place_while_the_record_grows_and_asks_for_what_is_older() {
    let mut record = user("一") + &agent("二") + &user("三");
    let first = read(&record, 0).entries;
    record += &agent("四");
    let later = read(&record, 0).entries;
    assert_eq!(later[..3], first[..]);
    assert!(later[0].pos > 0 && later.windows(2).all(|pair| pair[0].pos < pair[1].pos));
    let older: Vec<String> = read(&record, later[2].pos).entries.into_iter().map(|one| one.text).collect();
    assert_eq!(older, ["一", "二"]);
}

#[test]
fn a_codex_record_reads_the_same_way() {
    let line = |kind: &str, text: &str| {
        json!({"type": "event_msg", "payload": {"type": kind, "message": text}}).to_string() + "\n"
    };
    let fs = FakeFs::default();
    fs.put(PATH, line("user_message", "修一下") + &line("agent_message", "改好了"));
    let found = now(page(&fs, PATH, Format::Codex, 0));
    let said: Vec<(Who, &str)> = found.entries.iter().map(|one| (one.who, one.text.as_str())).collect();
    assert_eq!(said, [(Who::User, "修一下"), (Who::Agent, "改好了")]);
}

#[test]
fn a_file_that_is_not_there_says_so() {
    let found = now(page(&FakeFs::default(), PATH, Format::Claude, 0));
    assert_eq!(found.missing, Some(Missing::Gone));
}

#[test]
fn a_line_past_two_megabytes_stays_within_the_host_read_limit_and_never_says_gone() {
    use fuyu_plugin::{Failure, api::{BoxFuture, Caller}};
    use fuyu_system_base::blob::MAX_READ;
    use fuyu_system_data::fs::{At, Contents, Edit, Fs, KnownDirs, Listing, Put, Read, Remove, Rename, Stat, Status};

    struct CappedFs(FakeFs);

    impl super::Records for CappedFs {
        fn read(&self, caller: Caller, read: Read) -> BoxFuture<'_, Result<Contents, Failure>> {
            Fs::read(self, caller, read)
        }

        fn stat(&self, caller: Caller, stat: Stat) -> BoxFuture<'_, Result<Vec<Status>, Failure>> {
            Fs::stat(self, caller, stat)
        }
    }

    impl Fs for CappedFs {
        fn read(&self, caller: Caller, request: Read) -> BoxFuture<'_, Result<Contents, Failure>> {
            Box::pin(async move {
                let contents = self.0.read(caller, request.clone()).await?;
                let len = match &contents.content {
                    fuyu_system_base::Content::Bytes(bytes) => bytes.0.len() as u64,
                    fuyu_system_base::Content::Text(text) => text.len() as u64,
                    fuyu_system_base::Content::Blob(_) => 0,
                };
                if !request.blob && len > MAX_READ {
                    return Err(Failure::new("invalid", "exceeds MAX_READ"));
                }
                Ok(contents)
            })
        }
        fn write(&self, caller: Caller, request: Put) -> BoxFuture<'_, Result<(), Failure>> { self.0.write(caller, request) }
        fn edit(&self, caller: Caller, request: Edit) -> BoxFuture<'_, Result<(), Failure>> { self.0.edit(caller, request) }
        fn undo(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<bool, Failure>> { self.0.undo(caller, request) }
        fn append(&self, caller: Caller, request: Put) -> BoxFuture<'_, Result<(), Failure>> { self.0.append(caller, request) }
        fn list(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<Listing, Failure>> { self.0.list(caller, request) }
        fn stat(&self, caller: Caller, request: Stat) -> BoxFuture<'_, Result<Vec<Status>, Failure>> { self.0.stat(caller, request) }
        fn create_dir(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<(), Failure>> { self.0.create_dir(caller, request) }
        fn rename(&self, caller: Caller, request: Rename) -> BoxFuture<'_, Result<(), Failure>> { self.0.rename(caller, request) }
        fn remove(&self, caller: Caller, request: Remove) -> BoxFuture<'_, Result<(), Failure>> { self.0.remove(caller, request) }
        fn trash(&self, caller: Caller, request: At) -> BoxFuture<'_, Result<(), Failure>> { self.0.trash(caller, request) }
        fn known_dirs(&self, caller: Caller, request: ()) -> BoxFuture<'_, Result<KnownDirs, Failure>> { self.0.known_dirs(caller, request) }
    }

    let record = user("开头") + &agent("好") + &tool_result(3_200_000) + &agent("读完了");
    let fs = CappedFs(FakeFs::default());
    fs.0.put(PATH, record);
    let (mut all, mut before) = (Vec::new(), 0);
    loop {
        let found = now(page(&fs, PATH, Format::Claude, before));
        assert_eq!(found.missing, None);
        all.splice(0..0, found.entries.into_iter().map(|one| one.text));
        before = found.before;
        if before == 0 {
            break;
        }
    }
    assert_eq!(all, ["开头", "好", "读完了"]);
}
