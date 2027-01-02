use app_system_base::{
    contract::{Caller, Failure},
    flow::{Heard, begin},
    oneshot,
    test_dir::TestDir,
};
use fuyu_system_machine::process::{KeptId, Process as Contract};
use serde_json::Value;

use super::{
    super::{
        ProcessService, Processes,
        tests::{ACT, HELPER, PID_FILE, RAW_STARTS, ended, own_program, processes, until, written},
    },
    *,
};

fn staying(id: &str, act: &str) -> Keep {
    Keep::new(id.into(), own_program())
        .with_args(HELPER.map(str::to_owned).to_vec())
        .with_env([(ACT.to_owned(), act.to_owned())].into())
}

fn keep(processes: &Processes, keep: Keep) -> std::result::Result<Kept, Failure> {
    oneshot::wait(processes.keep("a", keep))
}

fn follow(processes: &Processes, kept: &Kept, after: u64) -> (Flow, Heard) {
    let heard = Heard::default();
    let follow = Follow::new(kept.id.clone(), kept.run).with_after(after);
    let mut flow = processes.follow("a", follow, heard.out());
    let _ = begin(&mut flow);
    (flow, heard)
}

fn hear(heard: &Heard, enough: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    let mut all = Vec::new();
    let done = until(|| {
        all.extend(heard.take());
        enough(&all).then_some(())
    });
    assert!(done.is_some(), "{all:?}");
    all
}

fn lines(all: &[Value]) -> Vec<(&str, bool)> {
    let own = all.iter().map(|said| (said["line"].as_str().unwrap(), said["error"] == true));
    own.filter(|(line, _)| line.starts_with("line")).collect()
}

fn is_over(all: &[Value]) -> bool {
    all.last().is_some_and(|said| !said["ended"].is_null())
}

#[test]
fn a_kept_program_is_heard_line_by_line_and_again_by_whoever_comes_later() {
    let (processes, traced, _) = processes();
    let kept = keep(&processes, staying("one", "stay")).unwrap();
    assert_eq!(traced.take().len(), 1);
    let (flow, heard) = follow(&processes, &kept, 0);
    let all = hear(&heard, |all| lines(all).len() == 2);
    let mut said = lines(&all);
    said.sort_unstable();
    assert_eq!(said, [("line side", true), ("line up 浮屿", false)]);
    drop(flow);
    let (again, later) = follow(&processes, &kept, 0);
    assert_eq!(hear(&later, |all| lines(all).len() == 2).len(), all.len());
    let last = all.last().unwrap()["seq"].as_u64().unwrap();
    let (_after, silent) = follow(&processes, &kept, last);
    assert!(silent.take().is_empty());
    drop(again);
    assert_eq!(keep(&processes, staying("one", "stay")).unwrap(), kept, "it was started twice");
    assert_eq!(processes.residents.kept("a"), std::slice::from_ref(&kept));
    assert!(processes.residents.kept("b").is_empty());
    processes.release("a");
    assert!(ended(kept.pid));
}

#[test]
fn the_end_comes_last_and_the_record_stays_until_it_is_let_go() {
    let (processes, _, _) = processes();
    let kept = keep(&processes, staying("one", "count")).unwrap();
    let (_flow, heard) = follow(&processes, &kept, 0);
    let all = hear(&heard, is_over);
    assert_eq!(lines(&all).len(), 700);
    let seqs: Vec<u64> = all.iter().map(|said| said["seq"].as_u64().unwrap()).collect();
    assert!(seqs.is_sorted() && seqs.windows(2).all(|two| two[0] + 1 == two[1]));
    assert_eq!(all.last().unwrap()["ended"]["code"], 5);
    let record = processes.residents.kept("a").pop().unwrap();
    let ended = Some(Ended::new().with_code(Some(5)).with_truncated(false));
    assert_eq!(record.ended, ended);
    let (_late, late) = follow(&processes, &kept, 0);
    let late = late.take();
    assert_eq!(late.len(), KEPT_LINES);
    assert!(is_over(&late));
    let after = |after: u64| Follow::new("one".into(), kept.run).with_after(after);
    let last = seqs[seqs.len() - 1];
    let lines = |after: Follow| processes.residents.lines("a", &after);
    assert_eq!(lines(after(0)).unwrap().len(), KEPT_LINES);
    assert_eq!(lines(after(last - 1)).unwrap().pop().unwrap().ended, ended);
    assert!(lines(after(last)).unwrap().is_empty());
    assert!(lines(after(0).with_run(kept.run + 1)).is_err());
    let again = keep(&processes, staying("one", "count")).unwrap();
    assert!(again.run > kept.run);
    assert!(oneshot::wait(processes.let_go("a", "one".into())).unwrap());
    assert!(!oneshot::wait(processes.let_go("a", "one".into())).unwrap());
    assert!(processes.residents.kept("a").is_empty());
}

#[test]
fn what_was_printed_right_before_the_end_arrives_whole() {
    let (processes, _, _) = processes();
    let kept = keep(&processes, staying("one", "many")).unwrap();
    let (_flow, heard) = follow(&processes, &kept, 0);
    let mut all = Vec::new();
    while !is_over(&all) {
        let before = all.len();
        all.extend(hear(&heard, |more| !more.is_empty()));
        assert!(all.len() > before);
    }
    let said: Vec<String> = lines(&all).iter().map(|(line, _)| (*line).to_owned()).collect();
    assert!(said.iter().map(String::as_str).eq((1..=4000).map(|at| format!("line {at}")).collect::<Vec<_>>()));
    assert_eq!(all.last().unwrap()["ended"], serde_json::json!({ "code": 5 }));
    let ended_at = all.last().unwrap()["seq"].as_u64().unwrap();
    let whole = Follow::new("one".into(), kept.run).with_after(0);
    let remembered = processes.residents.lines("a", &whole).unwrap();
    let (_late, late) = follow(&processes, &kept, 0);
    let first_told = late.take()[0]["seq"].as_u64().unwrap();
    let gone = ended_at - KEPT_LINES as u64;
    assert!(gone > 0 && remembered.len() == KEPT_LINES);
    assert_eq!((remembered[0].seq, first_told), (gone + 1, gone + 1), "it does not start at one");
}

#[test]
fn an_end_told_before_there_was_a_word_for_missing_lines_is_still_read() {
    let old: Said = serde_json::from_str(r#"{"seq":3,"line":"","error":false,"ended":{"code":7}}"#).unwrap();
    assert_eq!(old.ended, Some(Ended::new().with_code(Some(7)).with_truncated(false)));
    let cut = Ended::new().with_code(None).with_truncated(true);
    let told = serde_json::to_value(cut).unwrap();
    assert_eq!(told, serde_json::json!({ "code": null, "truncated": true }));
    assert_eq!(serde_json::from_value::<Ended>(told).unwrap(), cut);
}

#[test]
fn the_rest_of_a_program_that_is_let_go_of_is_not_waited_for() {
    let (processes, _, _) = processes();
    let kept = keep(&processes, staying("one", "many")).unwrap();
    assert!(ended(kept.pid));
    let since = Instant::now();
    assert!(oneshot::wait(processes.let_go("a", "one".into())).unwrap());
    assert!(since.elapsed() < TO_DIE);
}

#[test]
fn what_a_kept_program_leaves_running_does_not_hold_up_its_end() {
    let (processes, _, _) = processes();
    let folder = TestDir::new("process-kept-leave");
    let file = folder.join("pid");
    let mut leaving = staying("one", "leave");
    leaving.env.insert(PID_FILE.into(), file.to_string_lossy().into_owned());
    let kept = keep(&processes, leaving).unwrap();
    let (_flow, heard) = follow(&processes, &kept, 0);
    let all = hear(&heard, is_over);
    assert_eq!(all.last().unwrap()["ended"], serde_json::json!({ "code": 0 }));
    assert!(ended(written(&file).unwrap()));
}

#[test]
fn another_command_under_the_same_name_takes_the_place_of_the_first() {
    let (processes, _, _) = processes();
    let first = keep(&processes, staying("one", "stay")).unwrap();
    let (mut flow, _heard) = follow(&processes, &first, 0);
    let second = keep(&processes, staying("one", "sleep")).unwrap();
    assert!(ended(first.pid));
    assert_eq!(oneshot::wait(&mut flow).unwrap_err().code, "not-found");
    let gone = Follow::new("one".into(), first.run).with_after(0);
    let stale = processes.follow("a", gone, Heard::default().out());
    assert_eq!(oneshot::wait(stale).unwrap_err().code, "not-found");
    assert_eq!(processes.residents.kept("a"), [second]);
    processes.release("a");
}

#[test]
fn letting_go_ends_what_the_program_started_too() {
    let (processes, _, _) = processes();
    let folder = TestDir::new("process-let-go");
    let file = folder.join("pid");
    let mut nest = staying("one", "nest");
    nest.env.insert(PID_FILE.into(), file.to_string_lossy().into_owned());
    let kept = keep(&processes, nest).unwrap();
    let grandchild = written(&file).expect("the grandchild started");
    let service = ProcessService(processes);
    let caller = || Caller::of(&"b".into());
    let id = || KeptId::new("one".into());
    assert_eq!(oneshot::wait(service.let_go(caller(), id())), Ok(false), "it is another's");
    let caller = Caller::of(&"a".into());
    assert_eq!(oneshot::wait(service.let_go(caller, id())), Ok(true));
    assert!(ended(kept.pid) && ended(grandchild));
}

#[test]
fn a_program_started_while_its_plugin_is_turned_off_does_not_stay() {
    let (processes, _, _) = processes();
    let late = processes.keep("a", staying("one", "stay"));
    processes.release("a");
    assert_eq!(oneshot::wait(late).unwrap_err().code, "gone");
    assert!(processes.residents.kept("a").is_empty());
}

#[test]
fn what_cannot_be_kept_is_refused() {
    let (processes, _, _) = processes();
    let code = |wrong: Keep| keep(&processes, wrong).unwrap_err().code;
    assert_eq!(code(staying("", "stay")), Failure::BAD_PARAMS);
    assert_eq!(code(staying(&"x".repeat(129), "stay")), Failure::BAD_PARAMS);
    let missing = staying("one", "stay").with_program("fuyu-no-such-program".into());
    assert_eq!(code(missing), "not-found");
    let nowhere = staying("one", "stay").with_cwd(Some("Z:/fuyu/none".into()));
    let code = code(nowhere);
    assert!(code == "not-found" || code == Failure::BAD_PARAMS, "{code}");
}

#[test]
fn lines_are_put_together_from_pieces_and_long_ones_are_cut() {
    let mut told = Vec::new();
    let mut lines = Lines::default();
    let long = "浮".repeat(MAX_LINE);
    for piece in ["one\r", "\ntwo\n\nth", "ree\n", &long, "\nend"] {
        lines.take(piece.as_bytes(), |line| told.push(line));
    }
    lines.finish(|line| told.push(line));
    assert_eq!(told[..4], ["one", "two", "", "three"]);
    assert!(told[4].len() <= MAX_LINE && told[4].ends_with('浮'));
    assert_eq!(told[5..], ["end"]);
}

#[test]
fn utf16le_output_splits_lines_without_leading_nul_bytes() {
    let mut raw = vec![0xFF, 0xFE];
    for unit in "first\r\nsecond 浮屿\nthird".encode_utf16() {
        raw.extend_from_slice(&unit.to_le_bytes());
    }
    let mut told = Vec::new();
    let mut lines = Lines::default();
    for piece in raw.chunks(5) {
        lines.take(piece, |line| told.push(line));
    }
    lines.finish(|line| told.push(line));
    assert_eq!(told, ["first", "second 浮屿", "third"]);

    let mut immediate = Vec::new();
    let mut single = Lines::default();
    single.take(b"\n", |line| immediate.push(line));
    assert_eq!(immediate, [""]);
}

fn with(input: &str, keep: Keep) -> Keep {
    keep.with_input(Some(input.into()))
}

#[test]
fn the_text_for_the_input_arrives_as_it_is_and_is_not_kept() {
    let (processes, _, _) = processes();
    let text = "第一行 \"带引号\" 'x' %PATH% $HOME\r\n第二行\n";
    let asked = with(text, staying("one", "repeat"));
    assert!(!format!("{asked:?}").contains("第一行"));
    let kept = keep(&processes, asked).unwrap();
    let (_flow, heard) = follow(&processes, &kept, 0);
    let all = hear(&heard, is_over);
    assert_eq!(lines(&all), [(format!("line {text:?}").as_str(), false)]);
    let all = lock(&processes.residents.all);
    assert!(all.values().all(|resident| resident.keep.input.is_none()));
    drop(all);
    assert!(keep(&processes, with("再来", staying("one", "repeat"))).unwrap().run > kept.run);
    processes.release("a");
}

#[test]
fn a_program_that_does_not_read_its_input_holds_nothing_up() {
    let (processes, _, _) = processes();
    let long = "x".repeat(MAX_INPUT);
    let since = Instant::now();
    let kept = keep(&processes, with(&long, staying("one", "stay"))).unwrap();
    let (_flow, heard) = follow(&processes, &kept, 0);
    hear(&heard, |all| lines(all).len() == 2);
    assert!(oneshot::wait(processes.let_go("a", "one".into())).unwrap());
    assert!(ended(kept.pid) && since.elapsed() < Duration::from_secs(20));
    let too_long = with(&(long + "x"), staying("one", "stay"));
    assert_eq!(keep(&processes, too_long).unwrap_err().code, Failure::BAD_PARAMS);
}

#[test]
fn a_text_for_a_program_that_still_runs_is_refused_and_that_one_goes_on() {
    let (processes, _, _) = processes();
    let kept = keep(&processes, with("第一句", staying("one", "stay"))).unwrap();
    for act in ["stay", "sleep"] {
        let second = with("第二句", staying("one", act));
        let refused = keep(&processes, second).unwrap_err();
        assert_eq!(refused.code, "busy");
        assert!(!refused.message.contains("第二句"));
    }
    assert_eq!(processes.residents.kept("a"), std::slice::from_ref(&kept));
    assert!(processes.residents.kept("a")[0].ended.is_none());
    assert_eq!(keep(&processes, staying("one", "stay")).unwrap(), kept, "no text, no second one");
    processes.release("a");
}

#[test]
fn delayed_keep_and_let_go_cannot_touch_a_new_run_of_the_same_name() {
    let (processes, _, _) = processes();
    let residents = &processes.residents;
    let old = residents.turn("a");
    processes.release("a");
    let current = keep(&processes, staying("one", "stay")).unwrap();
    let replace = staying("one", "sleep");
    let late = residents.keep("a", old, &replace, None, || panic!("old launch"), |_| {});
    assert!(late.is_err());
    assert!(residents.let_go("a", old, "one").is_err());
    assert_eq!(residents.kept("a"), [current]);
    processes.release("a");
}

#[test]
fn one_plugin_waiting_in_keep_does_not_block_another_plugin() {
    let (processes, _, _) = processes();
    let residents = Arc::clone(&processes.residents);
    let (entered, waiting) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    let slow = {
        let residents = Arc::clone(&residents);
        thread::spawn(move || {
            let turn = residents.turn("a");
            let ask = staying("slow", "stay");
            residents.keep(
                "a",
                turn,
                &ask,
                None,
                move || {
                    let _ = entered.send(());
                    let _ = resume.recv();
                    Search::new(std::ffi::OsStr::new(""), Vec::new())
                },
                |_| {},
            )
        })
    };
    waiting.recv_timeout(Duration::from_secs(5)).unwrap();
    let kept = oneshot::wait(processes.keep("b", staying("fast", "stay"))).unwrap();
    assert!(oneshot::wait(processes.let_go("b", kept.id)).unwrap());
    let _ = release.send(());
    let _ = slow.join().unwrap();
    processes.release("a");
    processes.release("b");

    let gate = Arc::new(std::sync::Barrier::new(8));
    let runs: Vec<_> = (0..8)
        .map(|_| {
            let residents = Arc::clone(&residents);
            let gate = Arc::clone(&gate);
            thread::spawn(move || {
                gate.wait();
                (0..64).map(|_| residents.next_run()).collect::<Vec<_>>()
            })
        })
        .collect();
    let mut all: Vec<u64> = runs
        .into_iter()
        .flat_map(|handle| handle.join().unwrap())
        .collect();
    all.sort_unstable();
    let total = all.len();
    all.dedup();
    assert_eq!(all.len(), total);
}

#[test]
fn stdout_and_stderr_spend_the_same_second_of_output() {
    let (processes, _, _) = processes();
    let started = Instant::now();
    let kept = keep(&processes, staying("both", "both")).unwrap();
    let (_flow, heard) = follow(&processes, &kept, 0);
    hear(&heard, is_over);
    assert!(started.elapsed() >= Duration::from_secs(1));
    let mut pace = Pace::default();
    for _ in 0..MAX_LINES_A_SECOND {
        assert_eq!(pace.take(started), Duration::ZERO);
    }
    assert_eq!(pace.take(started), Duration::from_secs(1));
    assert_eq!(pace.take(started + Duration::from_secs(1)), Duration::ZERO);
    processes.release("a");
}

#[test]
fn a_descendant_in_another_process_group_also_ends_on_release() {
    let (processes, _, _) = processes();
    let folder = TestDir::new("process-separate");
    let file = folder.join("pid");
    let mut nest = staying("one", "separate");
    nest.env.insert(PID_FILE.into(), file.to_string_lossy().into_owned());
    let kept = keep(&processes, nest).unwrap();
    let grandchild = written(&file).expect("grandchild started");
    processes.release("a");
    assert!(ended(kept.pid));
    assert!(ended(grandchild));
}

#[test]
fn open_stdin_receives_multiple_writes_until_closed_and_guards_against_wrong_callers() {
    let (processes, _, _) = processes();
    let service = ProcessService(Arc::clone(&processes));
    let caller_a = || Caller::of(&"a".into());
    let caller_b = || Caller::of(&"b".into());

    let plain = keep(&processes, staying("plain", "stay")).unwrap();
    let bad = oneshot::wait(service.write_stdin(
        caller_a(),
        WriteStdin::text("plain".into(), "no"),
    ));
    assert_eq!(bad.unwrap_err().code, Failure::BAD_PARAMS);
    assert!(oneshot::wait(processes.let_go("a", plain.id)).unwrap());

    let asked = staying("chat", "dialogue")
        .with_keep_stdin(true)
        .with_input(Some("first\n".into()));
    let kept = keep(&processes, asked).unwrap();
    let (_flow, heard) = follow(&processes, &kept, 0);
    let reused = keep(&processes, staying("chat", "dialogue").with_keep_stdin(true)).unwrap();
    assert_eq!(reused, kept);

    assert_eq!(
        oneshot::wait(service.write_stdin(caller_b(), WriteStdin::text("chat".into(), "other\n")))
            .unwrap_err()
            .code,
        "not-found"
    );
    assert_eq!(
        oneshot::wait(service.write_stdin(
            caller_a(),
            WriteStdin::text("chat".into(), "wrong\n").with_run(Some(kept.run + 1)),
        ))
        .unwrap_err()
        .code,
        "not-found"
    );

    for word in ["second\n", "third 浮屿\n"] {
        let req = WriteStdin::text("chat".into(), word).with_run(Some(kept.run));
        oneshot::wait(service.write_stdin(caller_a(), req)).unwrap();
    }
    let got = hear(&heard, |all| lines(all).len() == 3);
    assert_eq!(
        lines(&got),
        [
            ("line echo:first", false),
            ("line echo:second", false),
            ("line echo:third 浮屿", false),
        ]
    );

    oneshot::wait(service.close_stdin(caller_a(), KeptId::new("chat".into()))).unwrap();
    let rest = hear(&heard, is_over);
    assert_eq!(rest.last().unwrap()["ended"]["code"], 9);
    let closed = oneshot::wait(service.write_stdin(
        caller_a(),
        WriteStdin::text("chat".into(), "after\n"),
    ));
    assert_eq!(closed.unwrap_err().code, "gone");
    processes.release("a");
}

#[test]
fn chunk_mode_delivers_raw_bytes_without_line_breaks_or_decoding() {
    let (processes, _, _) = processes();
    let asked = staying("raw", "raw")
        .with_keep_stdin(true)
        .with_output_mode(OutputMode::Chunks);
    let kept = keep(&processes, asked).unwrap();
    let (_flow, heard) = follow(&processes, &kept, 0);

    let first = hear(&heard, |all| {
        all.iter().any(|said| said["error"] == false && said["bytes"].is_string())
    });
    assert!(first.iter().all(|said| said["line"] == ""));

    let write = WriteStdin::new("raw".into(), Bytes::new(vec![0x10, 0x00, 0x80, 0x7F]));
    oneshot::wait(processes.write_stdin("a", write)).unwrap();
    oneshot::wait(processes.close_stdin("a", "raw".into())).unwrap();

    let mut all = first;
    while !is_over(&all) {
        all.extend(hear(&heard, |more| !more.is_empty()));
    }
    let remembered = processes
        .residents
        .lines("a", &Follow::new("raw".into(), kept.run))
        .unwrap();
    let mut out_bytes = Vec::new();
    let mut err_bytes = Vec::new();
    for said in &remembered {
        if let Some(chunk) = &said.bytes {
            if said.error {
                err_bytes.extend_from_slice(&chunk.0);
            } else {
                out_bytes.extend_from_slice(&chunk.0);
            }
        }
    }
    let header = out_bytes.windows(RAW_STARTS.len()).position(|at| at == RAW_STARTS);
    let printed = &out_bytes[header.expect("the mark before the bytes") + RAW_STARTS.len()..];
    assert_eq!(printed, [0x00, 0xFF, b'A', 0x10, 0x00, 0x80, 0x7F]);
    assert_eq!(err_bytes, [0xFE, 0x01]);
    assert_eq!(remembered.last().unwrap().ended.unwrap().code, Some(0));
    assert!(remembered.last().unwrap().bytes.is_none());
    processes.release("a");
}
