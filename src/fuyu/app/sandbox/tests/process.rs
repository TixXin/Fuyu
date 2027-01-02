mod last_words;
#[path = "node/process.rs"]
mod node;
mod plugins;
mod shutdown;

use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

use app_kernel::{Crowded, Ending, Fault, Hears, Launch, Refusal, Runner, Running};
use app_sandbox::{Options, Sandbox};
use tokio::sync::mpsc;

const PROCESS: &str = env!("CARGO_BIN_EXE_app-sandbox-process");
const STUCK: Duration = Duration::from_secs(60);

#[derive(Debug, PartialEq)]
enum Heard {
    Answer(Vec<u8>, bool),
    Ended(Ending),
}

type Delay = std::sync::Mutex<std::sync::mpsc::Receiver<()>>;

struct Ear(mpsc::UnboundedSender<Heard>, mpsc::UnboundedSender<String>, Option<Delay>);

impl Hears for Ear {
    fn answer(&self, bytes: Vec<u8>, last: bool) {
        drop(self.0.send(Heard::Answer(bytes, last)));
    }

    fn log(&self, line: String) {
        drop(self.1.send(line));
    }

    fn opened(&self, path: String) {
        drop(self.1.send(format!("opened: {path}")));
        if let Some(delay) = &self.2 {
            let _ = delay.lock().unwrap().recv_timeout(STUCK);
        }
    }

    fn ended(&self, ending: Ending) {
        drop(self.0.send(Heard::Ended(ending)));
    }
}

struct One {
    copy: Arc<dyn Running>,
    heard: mpsc::UnboundedReceiver<Heard>,
    lines: mpsc::UnboundedReceiver<String>,
}

impl One {
    async fn next(&mut self) -> Heard {
        tokio::time::timeout(STUCK, self.heard.recv())
            .await
            .expect("waited 60 s for an answer")
            .expect("the ear was dropped")
    }

    async fn ask(&mut self, text: &str) -> Heard {
        self.copy.turn(1, text.as_bytes().to_vec());
        self.next().await
    }
}

struct Bench {
    sandbox: Sandbox,
    folder: tempfile::TempDir,
    files: AtomicU32,
    memory_mb: u32,
    delay: std::sync::Mutex<Option<Delay>>,
}

impl Bench {
    fn new() -> Self {
        let options = Options {
            program: PROCESS.into(),
            args: Vec::new(),
            reopen: None,
            note: Arc::new(|line| eprintln!("{line}")),
        };
        let folder = tempfile::tempdir().unwrap();
        Self {
            sandbox: Sandbox::new(options),
            folder,
            files: AtomicU32::new(0),
            memory_mb: 8,
            delay: Default::default(),
        }
    }

    fn roomy() -> Self {
        Self {
            memory_mb: 64,
            ..Self::new()
        }
    }

    async fn start(&self, plugin: &str, code: &str, official: bool) -> Result<One, Refusal> {
        self.taped(plugin, code, official, None).await
    }

    async fn taped(
        &self,
        plugin: &str,
        code: &str,
        official: bool,
        tape: Option<PathBuf>,
    ) -> Result<One, Refusal> {
        let file = self.files.fetch_add(1, Ordering::Relaxed);
        let path = self.folder.path().join(format!("{file}.wat"));
        std::fs::write(&path, code).unwrap();
        let (tell, heard) = mpsc::unbounded_channel();
        let (say, lines) = mpsc::unbounded_channel();
        let data = self.folder.path().join(plugin.replace('/', "-"));
        let launch = Launch {
            runtime: fuyu_api::PluginRuntime::Rust,
            plugin: plugin.into(),
            code: path,
            data,
            memory_mb: self.memory_mb,
            official,
            tape,
        };
        let delay = self.delay.lock().unwrap().take();
        let copy = self
            .sandbox
            .launch(launch, Arc::new(Ear(tell, say, delay)))
            .await?;
        Ok(One { copy, heard, lines })
    }

    async fn run(&self, plugin: &str, code: &str) -> One {
        match self.start(plugin, code, true).await {
            Ok(one) => one,
            Err(Refusal::Failed(why) | Refusal::Suspended(why)) => panic!("{plugin}: {why}"),
            Err(Refusal::MissingRuntime) => panic!("{plugin}: missing runtime"),
            Err(Refusal::Later { why, .. }) => panic!("{plugin}: {why:?}"),
        }
    }
}

fn answer(text: &str) -> Heard {
    Heard::Answer(text.as_bytes().to_vec(), true)
}

fn fault(heard: &Heard) -> Option<Fault> {
    match heard {
        Heard::Ended(Ending::Fault { fault, .. }) => Some(*fault),
        _ => None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_answers_and_keeps_its_memory_between_turns() {
    let bench = Bench::new();
    let mut echo = bench.run("@t/echo", plugins::ECHO).await;
    assert_eq!(echo.ask("[1,2]").await, answer("[1,2]"));
    assert_eq!(echo.ask("[]").await, answer("[]"));
    let mut count = bench.run("@t/count", plugins::COUNT).await;
    assert_eq!(count.ask("[]").await, answer("[1]"));
    assert_eq!(count.ask("[]").await, answer("[2]"));
}

#[tokio::test(flavor = "multi_thread")]
async fn every_way_to_go_wrong_ends_only_the_one_plugin() {
    let bench = Bench::new();
    let mut neighbour = bench.run("@t/echo", plugins::ECHO).await;
    for (name, code, expected) in [
        ("trap", plugins::TRAP, Fault::Code),
        ("spin", plugins::SPIN, Fault::Endless),
        ("grow", plugins::GROW, Fault::Memory),
        ("deep", plugins::DEEP, Fault::Code),
        ("outside", plugins::OUTSIDE, Fault::Code),
        ("bad-buffer", plugins::BAD_BUFFER, Fault::Code),
        ("not-json", plugins::NOT_JSON_AND_LARGE, Fault::Code),
        ("one-large", plugins::ONE_LARGE, Fault::Oversize),
        ("no-exports", "(module)", Fault::Load),
        ("not-wasm", "hello", Fault::Load),
        ("odd-import", plugins::ODD_IMPORT, Fault::Code),
    ] {
        let mut bad = bench.run(&format!("@t/{name}"), code).await;
        bad.copy.turn(1, b"[]".to_vec());
        assert_eq!(neighbour.ask("[7]").await, answer("[7]"), "next to {name}");
        let heard = bad.next().await;
        assert_eq!(fault(&heard), Some(expected), "{name}: {heard:?}");
    }
    assert_eq!(neighbour.ask("[8]").await, answer("[8]"));
}

#[tokio::test(flavor = "multi_thread")]
async fn memory_grows_page_by_page_up_to_the_limit_and_keeps_what_it_held() {
    let bench = Bench::new();
    let most = 8 * 16;
    let mut full = bench.run("@t/full", &plugins::pages(most)).await;
    assert_eq!(full.ask("[]").await, answer("[1]"));
    let mut over = bench.run("@t/over", &plugins::pages(most + 1)).await;
    over.copy.turn(1, b"[]".to_vec());
    assert_eq!(fault(&over.next().await), Some(Fault::Memory));
}

#[test]
fn the_patched_memory_growth_is_the_one_in_use() {
    let lock = include_str!("../../Cargo.lock").replace("\r\n", "\n");
    let held: Vec<&str> = lock.split("[[package]]").filter(|one| one.contains("name = \"wasmi_core\"\n")).collect();
    assert_eq!(held.len(), 1);
    assert!(!held[0].contains("source ="), "see vendor/README.md: {}", held[0]);
}

#[tokio::test(flavor = "multi_thread")]
async fn many_small_answers_come_in_pieces() {
    let bench = Bench::new();
    let mut many = bench.run("@t/many", plugins::MANY_LARGE).await;
    many.copy.turn(1, b"[]".to_vec());
    let mut messages = 0;
    loop {
        let Heard::Answer(bytes, last) = many.next().await else {
            panic!("it fell")
        };
        assert!(bytes.len() <= app_kernel::BATCH_LIMIT);
        messages += serde_json::from_slice::<Vec<serde_json::Value>>(&bytes)
            .unwrap()
            .len();
        if last {
            break;
        }
    }
    assert_eq!(messages, 6);
}

#[tokio::test(flavor = "multi_thread")]
async fn one_turn_gives_back_16_megabytes_and_65536_messages_at_most() {
    const EACH: u32 = 3_500_000;
    let bench = Bench::roomy();
    let mut four = bench.run("@t/four", &plugins::gives_large(4, EACH)).await;
    four.copy.turn(1, b"[]".to_vec());
    for left in (0..4).rev() {
        let Heard::Answer(bytes, last) = four.next().await else {
            panic!("it fell")
        };
        assert_eq!((bytes.len(), last), (EACH as usize + 2, left == 0));
    }
    let mut five = bench.run("@t/five", &plugins::gives_large(5, EACH)).await;
    let Heard::Ended(Ending::Fault { fault, detail }) = five.ask("[]").await else {
        panic!("17.5 MB were taken")
    };
    assert_eq!(fault, Fault::Oversize);
    assert!(detail.contains("17500006") && detail.contains("16777216"), "{detail}");

    let mut most = bench.run("@t/most", &plugins::gives_many(65_536)).await;
    let Heard::Answer(bytes, true) = most.ask("[]").await else {
        panic!("it fell")
    };
    assert_eq!(bytes.iter().filter(|byte| **byte == b'0').count(), 65_536);
    let mut blank = bench.run("@t/blank", plugins::GIVES_BLANKS).await;
    assert_eq!(blank.ask("[]").await, answer("[]"));
    let mut more = bench.run("@t/more", &plugins::gives_many(65_537)).await;
    let Heard::Ended(Ending::Fault { fault, detail }) = more.ask("[]").await else {
        panic!("65537 messages were taken")
    };
    assert_eq!(fault, Fault::Oversize);
    assert!(detail.contains("65536"), "{detail}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_limit_is_per_message_and_not_per_batch() {
    let bench = Bench::new();
    let mut busy = bench.run("@t/busy", plugins::BUSY).await;
    busy.copy.turn(1, b"[]".to_vec());
    assert_eq!(fault(&busy.next().await), Some(Fault::Endless));
    drop(busy);
    let mut busy = bench.run("@t/busy", plugins::BUSY).await;
    busy.copy.turn(4, b"[1,2,3,4]".to_vec());
    let Heard::Ended(Ending::Fault { fault, detail }) = busy.next().await else {
        panic!("one message borrowed fuel from the others")
    };
    assert_eq!(fault, Fault::Endless);
    assert!(detail.contains("message 1"), "{detail}");
    let mut count = bench.run("@t/count", plugins::COUNT).await;
    count.copy.turn(3, b"[1,2,3]".to_vec());
    assert_eq!(count.next().await, answer("[1,2,3]"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_stopped_in_its_sleep_ends_and_can_be_started_again() {
    let bench = Bench::new();
    let sleepy = bench.runs_on("@t/sleepy", plugins::FOUR_SECONDS).await;
    sleepy.copy.stop();
    bench
        .until("the stopped copy to end", || bench.left() == 0)
        .await;
    let mut again = bench.run("@t/sleepy", plugins::ECHO).await;
    assert_eq!(again.ask("[1]").await, answer("[1]"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plugin_sleeps_5_seconds_in_one_turn_at_most() {
    let bench = Bench::new();
    let mut fine = bench.run("@t/fine", &plugins::sleeps(3000, 1500, 2)).await;
    assert_eq!(fine.ask("[]").await, answer("[]"));

    let tape = bench.folder.path().join("tapes").join("sleeps.run");
    for (code, slept) in [
        (plugins::sleeps(0, 3000, 2), "6000 ms"),
        (plugins::sleeps(3_600_000, 0, 1), "3600000 ms"),
    ] {
        let started = bench.taped("@t/sleeps", &code, true, Some(tape.clone()));
        let Ok(mut sleeps) = started.await else {
            panic!("it did not start")
        };
        let Heard::Ended(Ending::Fault { fault, detail }) = sleeps.ask("[]").await else {
            panic!("it slept on")
        };
        assert_eq!(fault, Fault::Endless);
        assert_eq!(detail, format!("it asked to sleep for {slept} in one turn"));
        let replayed = app_sandbox::replay(&tape).unwrap();
        assert_eq!(replayed.now, Some(format!("Endless: {detail}")));
        assert_eq!(replayed.was, replayed.now);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_it_prints_reaches_the_log_and_a_flood_is_cut() {
    let bench = Bench::new();
    let mut loud = bench.run("@t/loud", plugins::PRINT_A_LOT).await;
    assert_eq!(loud.ask("[]").await, answer("[]"));
    let first = loud.lines.recv().await.unwrap();
    assert_eq!(first, "stdout: hello");
    let mut lines = 1;
    let last = loop {
        let line = loud.lines.recv().await.unwrap();
        lines += 1;
        if line.contains("dropped") {
            break line;
        }
    };
    assert!(lines <= 1002, "{lines} lines");
    assert!(last.starts_with("stdout: dropped"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_killed_process_is_told_at_once_and_only_the_busy_one_is_set_apart() {
    let bench = Bench::new();
    let mut idle = bench.run("@t/idle", plugins::ECHO).await;
    let mut busy = bench.run("@t/busy", &plugins::sleeps(0, 4000, 1)).await;
    let lost = |running, alone| Heard::Ended(Ending::ProcessLost { running, alone });
    assert_eq!(idle.ask("[1]").await, answer("[1]"));
    busy.spin();
    assert_eq!(idle.ask("[2]").await, answer("[2]"));
    let began = Instant::now();
    bench.sandbox.kill_all();
    assert_eq!(idle.next().await, lost(false, false));
    assert_eq!(busy.next().await, lost(true, false));
    assert!(began.elapsed() < Duration::from_millis(500), "{:?}", began.elapsed());

    let mut idle = bench.run("@t/idle", plugins::ECHO).await;
    let mut busy = bench.run("@t/busy", &plugins::sleeps(0, 4000, 1)).await;
    let Ok(mut other) = bench.start("@x/other", plugins::ECHO, false).await else {
        panic!("the other process did not start")
    };
    busy.spin();
    assert_eq!(idle.ask("[3]").await, answer("[3]"));
    let began = Instant::now();
    bench.sandbox.kill_all();
    assert_eq!(idle.next().await, lost(false, false));
    assert_eq!(busy.next().await, lost(true, true));
    assert_eq!(other.next().await, lost(false, false));
    assert!(began.elapsed() < Duration::from_millis(500), "{:?}", began.elapsed());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_program_that_is_not_there_is_an_error_and_not_a_hang() {
    let options = Options {
        program: Path::new("no-such-program").into(),
        args: Vec::new(),
        reopen: None,
        note: Arc::new(|_| {}),
    };
    let sandbox = Sandbox::new(options);
    let (tell, _heard) = mpsc::unbounded_channel();
    let (say, _lines) = mpsc::unbounded_channel();
    let launch = Launch {
        runtime: fuyu_api::PluginRuntime::Rust,
        plugin: "@t/any".into(),
        code: "a.wasm".into(),
        data: "a".into(),
        memory_mb: 1,
        official: true,
        tape: None,
    };
    let outcome = sandbox.launch(launch, Arc::new(Ear(tell, say, None))).await;
    assert!(matches!(outcome, Err(Refusal::Failed(_))));
}

#[tokio::test(flavor = "multi_thread")]
async fn restarting_a_hundred_times_leaves_nothing_behind() {
    let bench = Bench::new();
    for round in 0..100 {
        let mut echo = bench.run("@t/echo", plugins::ECHO).await;
        assert_eq!(echo.ask("[1]").await, answer("[1]"), "round {round}");
        echo.copy.stop();
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(bench.sandbox.left_behind(), 0);
    let refused = bench.start("@t/echo", plugins::ECHO, true).await;
    assert!(!matches!(
        refused,
        Err(Refusal::Later {
            why: Crowded::SamePlugin,
            ..
        })
    ));
}

fn frame(op: u8, body: &[u8]) -> Vec<u8> {
    let mut frame = vec![op, 0, 0, 0, 0];
    frame.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
    frame.extend_from_slice(body);
    frame
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Leaving {
    Crash,
    Goodbye,
    StoodDown,
}

fn watch_over(folder: &Path, leaving: Leaving) -> bool {
    let mark = folder.join(format!("after-{leaving:?}"));
    let (program, args) = if cfg!(windows) {
        (
            "cmd",
            vec![
                "/c".to_owned(),
                "mkdir".to_owned(),
                mark.display().to_string(),
            ],
        )
    } else {
        ("mkdir", vec![mark.display().to_string()])
    };
    let hello = serde_json::json!({ "reopen": { "program": program, "args": args } });
    let mut process = Command::new(PROCESS)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = process.stdin.take().unwrap();
    input
        .write_all(&frame(0, hello.to_string().as_bytes()))
        .unwrap();
    match leaving {
        Leaving::Crash => {}
        Leaving::Goodbye => input.write_all(&frame(4, b"")).unwrap(),
        Leaving::StoodDown => input.write_all(&frame(0, br#"{"reopen":null}"#)).unwrap(),
    }
    drop(input);
    assert!(process.wait().unwrap().success());
    let began = Instant::now();
    while !mark.exists()
        && began.elapsed() < Duration::from_secs(if leaving == Leaving::Crash { 10 } else { 1 })
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    mark.exists()
}

#[test]
fn the_main_program_is_reopened_after_a_crash_but_not_after_a_goodbye() {
    let folder = tempfile::tempdir().unwrap();
    assert!(watch_over(folder.path(), Leaving::Crash));
    assert!(!watch_over(folder.path(), Leaving::Goodbye));
    assert!(!watch_over(folder.path(), Leaving::StoodDown));
}

#[tokio::test]
async fn plugins_go_on_after_it_stood_down() {
    let bench = Bench::new();
    let mut one = bench.run("@a/one", plugins::ECHO).await;
    bench.sandbox.stand_down();
    assert_eq!(one.ask("[1]").await, answer("[1]"));
    let mut two = bench.run("@a/two", plugins::ECHO).await;
    assert_eq!(two.ask("[2]").await, answer("[2]"));
}

#[tokio::test]
async fn a_file_outside_the_data_folder_is_read_and_reported_once() {
    let bench = Bench::new();
    let place = bench.folder.path().join("x.txt");
    std::fs::write(&place, "x").unwrap();
    let path = place.to_string_lossy().replace('\\', "/");
    let given = if cfg!(windows) {
        path.clone()
    } else {
        format!("disk:{path}")
    };
    let mut one = bench.run("@a/reader", &plugins::reads(&given)).await;
    assert_eq!(one.ask("[]").await, answer("[0]"));
    assert_eq!(one.ask("[]").await, answer("[0]"));
    let mut own = bench.run("@a/own", &plugins::reads("missing.txt")).await;
    own.ask("[]").await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    let shown = full_name(&place);
    assert_eq!(
        one.lines.try_recv().unwrap(),
        format!("opened: read {shown}")
    );
    assert!(one.lines.try_recv().is_err() && own.lines.try_recv().is_err());
}

fn outside(bench: &Bench, name: &str) -> (String, String) {
    let place = bench.folder.path().join(name);
    std::fs::write(&place, "x").unwrap();
    let path = place.to_string_lossy().replace('\\', "/");
    let path = if cfg!(windows) { path } else { format!("disk:{path}") };
    (path, full_name(&place))
}

fn full_name(place: &Path) -> String {
    let name = place.canonicalize().unwrap().to_string_lossy().into_owned();
    if cfg!(windows) { name.trim_start_matches(r"\\?\").replace('\\', "/") } else { name }
}

async fn line(one: &mut One) -> String {
    tokio::time::timeout(STUCK, one.lines.recv())
        .await
        .expect("waited 60 s for a line")
        .expect("the ear was dropped")
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_plugin_does_while_it_fails_to_start_is_told() {
    let bench = Bench::new();
    let (path, shown) = outside(&bench, "x.txt");
    let tape = bench.folder.path().join("tapes").join("falls.run");
    let code = plugins::falls_as_it_starts(&path);
    let started = bench.taped("@t/falls", &code, true, Some(tape.clone())).await;
    let Ok(mut one) = started else {
        panic!("it did not start")
    };
    one.copy.turn(1, b"[]".to_vec());
    assert_eq!(fault(&one.next().await), Some(Fault::Code));
    assert_eq!(line(&mut one).await, format!("opened: read {shown}"));
    assert_eq!(line(&mut one).await, "stderr: it went wrong");
    let replayed = app_sandbox::replay(&tape).unwrap();
    assert_eq!(replayed.lines, ["stderr: it went wrong"]);
    assert!(replayed.was.is_some());
    assert_eq!(replayed.was, replayed.now);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_copy_closes_its_files_before_handover() {
    let bench = Bench::new();
    let (first, one_shown) = outside(&bench, "one.txt");
    let (second, _) = outside(&bench, "two.txt");
    let mut one = bench.run("@t/sleeps", &plugins::sleeps_between(&first, &second)).await;
    one.copy.turn(1, b"[]".to_vec());
    assert_eq!(line(&mut one).await, format!("opened: read {one_shown}"));
    one.copy.stop();
    tokio::time::timeout(STUCK, one.copy.stopped()).await.unwrap();
    assert_eq!(bench.left(), 0);
    while let Some(told) = one.lines.recv().await {
        assert!(!told.starts_with("opened: "), "{told}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_recorded_run_is_played_back_with_the_same_times() {
    let bench = Bench::new();
    let tape = bench.folder.path().join("tapes").join("1.run");
    let start = |tape: &Path| bench.taped("@t/moody", plugins::MOODY, true, Some(tape.into()));
    let Ok(mut moody) = start(&tape).await else {
        panic!("it did not start")
    };
    let mut answers = Vec::new();
    for _ in 0..2 {
        let Heard::Answer(answer, true) = moody.ask("[1]").await else {
            panic!("no answer")
        };
        answers.push((b"[1]".to_vec(), answer));
    }
    assert_ne!(answers[0].1, answers[1].1);
    assert!(matches!(moody.ask("[2]").await, Heard::Ended(_)));
    answers.push((b"[2]".to_vec(), Vec::new()));
    let replayed = app_sandbox::replay(&tape).unwrap();
    let kept = |turns: &[(Vec<u8>, Vec<u8>)]| -> Vec<Vec<u8>> {
        let times =
            |(_, answer): &(Vec<u8>, Vec<u8>)| answer.get(16..).unwrap_or_default().to_vec();
        turns.iter().map(times).collect()
    };
    assert_eq!(kept(&replayed.turns), kept(&answers));
    assert_eq!(replayed.lines, ["stdout: hello"; 3]);
    assert!(replayed.was.is_some());
    assert_eq!(replayed.was, replayed.now);

    let bytes = std::fs::read(&tape).unwrap();
    std::fs::write(&tape, &bytes[..bytes.len() - 5]).unwrap();
    let cut = app_sandbox::replay(&tape).unwrap();
    assert_eq!((cut.was, kept(&cut.turns)), (None, kept(&answers)));

    let clean = tape.with_file_name("2.run");
    let Ok(mut moody) = start(&clean).await else {
        panic!("it did not start")
    };
    moody.ask("[1]").await;
    assert!(clean.exists());
    moody.copy.stop();
    let began = Instant::now();
    while clean.exists() && began.elapsed() < Duration::from_secs(5) {
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert!(!clean.exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn no_secret_is_left_in_the_recording_of_a_plugin_that_fell() {
    const SECRET: &str = "hunter2-hunter2";
    let bench = Bench::new();
    let tape = bench.folder.path().join("1.run");
    let own = bench.folder.path().join("@t-leaky");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(own.join("secret.txt"), SECRET).unwrap();
    let started = bench.taped("@t/leaky", plugins::LEAKY, true, Some(tape.clone()));
    let Ok(mut leaky) = started.await else {
        panic!("it did not start")
    };
    let batch = format!(r#"[{{"done":{{"id":4207,"body":{{"password":"{SECRET}"}}}}}}]"#);
    assert!(matches!(leaky.ask(&batch).await, Heard::Ended(_)));
    let kept = String::from_utf8_lossy(&std::fs::read(&tape).unwrap()).into_owned();
    assert!(!kept.contains("hunter") && kept.contains("4207"));
    assert_eq!(kept.matches(&"x".repeat(SECRET.len())).count(), 2);
    let replayed = app_sandbox::replay(&tape).unwrap();
    assert!(replayed.was.is_some());
    assert_eq!(replayed.was, replayed.now);
}

impl One {
    fn spin(&self) {
        self.copy.turn(1, b"[]".to_vec());
    }
}

impl Bench {
    fn left(&self) -> usize {
        self.sandbox.left_behind()
    }

    async fn until(&self, what: &str, ready: impl Fn() -> bool) {
        let waits = async {
            while !ready() {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        };
        let done = tokio::time::timeout(STUCK, waits).await;
        done.unwrap_or_else(|_| panic!("waited {STUCK:?} for {what}"));
    }

    async fn hold_exit(&self, plugin: &str) -> std::sync::mpsc::Sender<()> {
        let (release, delay) = std::sync::mpsc::channel();
        *self.delay.lock().unwrap() = Some(std::sync::Mutex::new(delay));
        self.runs_on(plugin, plugins::FOR_EVER).await.copy.stop();
        release
    }

    async fn runs_on(&self, plugin: &str, then: &str) -> One {
        let name = format!("{}.txt", plugin.replace('/', "-"));
        let (path, shown) = outside(self, &name);
        let mut one = self.run(plugin, &plugins::opens_then(&path, then)).await;
        one.spin();
        let begun = format!("opened: read {shown}");
        while line(&mut one).await != begun {}
        one
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn waiting_for_a_stuck_exit_recycles_the_process_before_returning() {
    let bench = Bench::new();
    let mut idle = bench.run("@t/idle", plugins::ECHO).await;
    assert_eq!(idle.ask("[1]").await, answer("[1]"));
    let (release, delay) = std::sync::mpsc::channel();
    *bench.delay.lock().unwrap() = Some(std::sync::Mutex::new(delay));
    let one = bench.runs_on("@t/stuck", plugins::FOR_EVER).await;
    one.copy.stop();
    tokio::time::timeout(STUCK, one.copy.stopped()).await.unwrap();
    assert_eq!(bench.left(), 0);
    drop(release);
    assert!(matches!(idle.next().await, Heard::Ended(Ending::ProcessLost { running: false, .. })));
    let mut again = bench.run("@t/stuck", plugins::ECHO).await;
    assert_eq!(again.ask("[2]").await, answer("[2]"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_stuck_copy_ends_the_process_and_the_others_come_back() {
    let bench = Bench::new();
    let mut idle = bench.run("@t/idle", plugins::ECHO).await;
    assert_eq!(idle.ask("[1]").await, answer("[1]"));
    let mut sleeping = bench.runs_on("@t/spin", plugins::FOUR_SECONDS).await;
    while !line(&mut sleeping).await.contains("poll_oneoff") {}
    sleeping.copy.stop();
    assert_eq!(bench.left(), 1);
    let reply = tokio::time::timeout(Duration::from_secs(1), idle.ask("[2]")).await;
    assert_eq!(reply.unwrap(), answer("[2]"));
    assert_eq!(bench.left(), 1, "the reply must arrive before the sleeping copy exits");
    tokio::time::timeout(STUCK, sleeping.copy.stopped()).await.unwrap();

    let held = bench.hold_exit("@t/spin").await;
    let second = bench.run("@t/spin", plugins::ECHO).await;
    assert_eq!(bench.left(), 1);
    second.copy.stop();
    assert_eq!(bench.left(), 2);
    let mut third = bench.run("@t/spin", plugins::ECHO).await;
    assert_eq!(third.ask("[3]").await, answer("[3]"));
    bench.until("both stuck copies to go", || bench.left() == 0).await;
    drop(held);
    let innocent = Ending::ProcessLost {
        running: false,
        alone: false,
    };
    assert_eq!(idle.next().await, Heard::Ended(innocent));
    let mut idle = bench.run("@t/idle", plugins::ECHO).await;
    assert_eq!(idle.ask("[4]").await, answer("[4]"));
}

#[tokio::test(flavor = "multi_thread")]
async fn many_plugins_stopped_at_once_do_not_pile_up() {
    let bench = Bench::new();
    let held = bench.hold_exit("@t/first-0").await;
    for number in 1..7 {
        let plugin = format!("@t/first-{number}");
        bench.run(&plugin, plugins::ECHO).await.copy.stop();
    }
    let mut all = Vec::new();
    for number in 0..12 {
        all.push(bench.run(&format!("@t/{number}"), plugins::ECHO).await);
    }
    assert_eq!(bench.left(), 7);
    let mut most = 0;
    for one in &all {
        one.copy.stop();
        most = most.max(bench.left());
    }
    assert!(most > 8, "{most} were stuck at once");
    bench.until("all stuck copies to go", || bench.left() == 0).await;
    drop(held);
    let mut again = bench.run("@t/1", plugins::ECHO).await;
    assert_eq!(again.ask("[1]").await, answer("[1]"));
}

#[tokio::test(flavor = "multi_thread")]
async fn one_call_gets_a_megabyte_of_random_bytes_at_most() {
    let bench = Bench::new();
    let mut fits = bench.run("@t/fits", &plugins::takes_random(1 << 20)).await;
    assert_eq!(fits.ask("[]").await, answer("[0]"));
    let mut over = bench.run("@t/over", &plugins::takes_random((1 << 20) + 1)).await;
    assert_eq!(over.ask("[]").await, answer("[L]"));
}

#[tokio::test(flavor = "multi_thread")]
async fn open_files_and_tables_have_a_limit() {
    let bench = Bench::new();
    let mut opens = bench.run("@t/opens", plugins::OPENS_300).await;
    assert_eq!(opens.ask("[]").await, answer("[Q]"));
    let mut large = bench.run("@t/large", plugins::LARGE_TABLE).await;
    let heard = large.ask("[]").await;
    assert_eq!(fault(&heard), Some(Fault::Load), "{heard:?}");
}
