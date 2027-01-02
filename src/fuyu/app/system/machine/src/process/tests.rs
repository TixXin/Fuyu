use std::{
    io::{Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

use app_system_base::{
    contract::Caller,
    flow::{Heard, begin},
    oneshot,
    path::to_slash,
    poll::Poller,
    test_dir::TestDir,
    trace::{Trace, Tracer, What},
};
use fuyu_system_machine::process::{Named, Pid, Process as Contract, Which};
use serde_json::json;

use super::*;

pub(super) const ACT: &str = "FUYU_PROCESS_HELPER";
pub(super) const PID_FILE: &str = "FUYU_PROCESS_PID_FILE";
pub(super) const RAW_STARTS: &[u8] = b"<raw>";
pub(super) const HELPER: [&str; 4] = [
    "process::tests::helper",
    "--exact",
    "--ignored",
    "--nocapture",
];

#[test]
#[ignore = "the other tests start this as their child process"]
fn helper() {
    let Ok(act) = std::env::var(ACT) else {
        return;
    };
    match act.as_str() {
        "speak" => {
            let mut heard = String::new();
            std::io::stdin().read_to_string(&mut heard).unwrap();
            println!("heard[{heard}] 浮屿");
            eprintln!("complaint");
            std::process::exit(3);
        }
        "look" => println!("path[{}]", std::env::var_os("PATH").is_some()),
        "flood" => println!("{}", "浮".repeat(100_000)),
        "stay" => {
            println!("line up 浮屿");
            eprintln!("line side");
            thread::sleep(Duration::from_secs(60));
        }
        "repeat" => {
            let mut heard = String::new();
            std::io::stdin().read_to_string(&mut heard).unwrap();
            println!("line {heard:?}");
        }
        "many" => {
            (1..=4000).for_each(|at| println!("line {at}"));
            std::process::exit(5);
        }
        "both" => {
            for at in 0..300 {
                println!("line out {at}");
                eprintln!("line err {at}");
            }
            std::process::exit(0);
        }
        "count" => {
            (1..=700).for_each(|at| println!("line {at}"));
            std::process::exit(5);
        }
        "sleep" => {
            if let Ok(file) = std::env::var(PID_FILE) {
                std::fs::write(file, std::process::id().to_string()).unwrap();
            }
            thread::sleep(Duration::from_secs(60));
        }
        "leave" | "nest" | "separate" => {
            let file = std::env::var(PID_FILE).unwrap();
            let mut command = Command::new(std::env::current_exe().unwrap());
            command.args(HELPER).env(ACT, "sleep");
            #[cfg(target_os = "macos")]
            if act == "separate" {
                std::os::unix::process::CommandExt::process_group(&mut command, 0);
            }
            #[allow(clippy::zombie_processes)]
            let _child = command.spawn().unwrap();
            assert!(written(Path::new(&file)).is_some());
            if act != "leave" {
                thread::sleep(Duration::from_secs(60));
            }
            std::process::exit(0);
        }
        "wait" => {
            let mut line = String::new();
            std::io::stdin().read_line(&mut line).unwrap();
            std::process::exit(7);
        }
        "dialogue" => {
            use std::io::BufRead;
            let stdin = std::io::stdin();
            let mut out = std::io::stdout();
            for line in stdin.lock().lines() {
                let line = line.unwrap();
                writeln!(out, "line echo:{line}").unwrap();
                out.flush().unwrap();
            }
            std::process::exit(9);
        }
        "raw" => {
            let mut out = std::io::stdout();
            let mut err = std::io::stderr();
            out.write_all(RAW_STARTS).unwrap();
            out.write_all(&[0x00, 0xFF, b'A']).unwrap();
            out.flush().unwrap();
            err.write_all(&[0xFE, 0x01]).unwrap();
            err.flush().unwrap();
            let mut incoming = [0u8; 4];
            let count = std::io::stdin().read(&mut incoming).unwrap();
            out.write_all(&incoming[..count]).unwrap();
            out.flush().unwrap();
            std::process::exit(0);
        }
        other => panic!("unknown act {other}"),
    }
}

pub(super) fn written(file: &Path) -> Option<u32> {
    until(|| std::fs::read_to_string(file).ok()?.parse().ok())
}

pub(super) fn until<T>(mut check: impl FnMut() -> Option<T>) -> Option<T> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(30) {
        if let Some(found) = check() {
            return Some(found);
        }
        thread::sleep(Duration::from_millis(10));
    }
    None
}

pub(super) fn ended(pid: u32) -> bool {
    let watch = Watch::new(pid).with_started(None);
    until(|| match system::Alive::open(watch).unwrap() {
        Some(process) if process.ended().is_none() => None,
        _ => Some(()),
    })
    .is_some()
}

#[derive(Clone, Default)]
pub(super) struct Traced(Arc<Mutex<Vec<Trace>>>);

impl Traced {
    fn tracer(&self) -> Tracer {
        let all = Arc::clone(&self.0);
        Arc::new(move |trace| {
            all.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(trace)
        })
    }

    pub(super) fn take(&self) -> Vec<Trace> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

pub(super) fn processes() -> (Arc<Processes>, Traced, Poller) {
    let traced = Traced::default();
    let poller = Poller::default();
    let processes = Arc::new(Processes::new(traced.tracer(), poller.clone()));
    (processes, traced, poller)
}

pub(super) fn own_program() -> String {
    to_slash(&std::env::current_exe().unwrap())
}

fn acting(act: &str) -> Run {
    Run::new(own_program())
        .with_args(HELPER.map(str::to_owned).to_vec())
        .with_env([(ACT.to_owned(), act.to_owned())].into())
        .with_timeout_ms(Some(60_000))
}

fn answer(processes: &Processes, run: Run) -> std::result::Result<Output, Failure> {
    oneshot::wait(processes.run("a", run))
}

fn code_of(result: std::result::Result<Output, Failure>) -> String {
    result.expect_err("a failure").code
}

#[test]
fn a_run_takes_input_and_gives_back_both_streams_and_the_code() {
    let (processes, traced, _) = processes();
    let run = acting("speak").with_stdin(Some("你好".into()));
    let output = answer(&processes, run).unwrap();
    assert_eq!(output.code, Some(3));
    assert!(output.stdout.contains("heard[你好] 浮屿"), "{output:?}");
    assert!(output.stderr.contains("complaint"), "{output:?}");
    assert!(!output.truncated);
    let trail = traced.take();
    assert_eq!(trail.len(), 1);
    assert_eq!(
        (trail[0].plugin.as_str(), trail[0].what),
        ("a", What::Program)
    );
    assert_eq!(trail[0].detail, own_program());
    assert_eq!(processes.going.count("a"), 0);
}

#[test]
fn a_run_can_leave_out_variables_it_would_inherit() {
    let (processes, _, _) = processes();
    let seen = |run: Run| answer(&processes, run).unwrap().stdout;
    assert!(seen(acting("look")).contains("path[true]"));
    let without = acting("look").with_env_remove(vec!["PATH".into()]);
    assert!(seen(without).contains("path[false]"));
}

#[test]
fn output_past_the_limit_is_cut_at_a_whole_letter() {
    let (processes, _, _) = processes();
    let run = acting("flood").with_max_output(Some(1000));
    let output = answer(&processes, run).unwrap();
    assert_eq!(output.code, Some(0));
    assert!(output.truncated);
    assert!(output.stdout.len() <= 1000 && output.stdout.ends_with('浮'));
    assert!(!output.stdout.contains(char::REPLACEMENT_CHARACTER));
}

#[test]
fn a_run_that_takes_too_long_ends_with_everything_it_started() {
    let (processes, _, _) = processes();
    let folder = TestDir::new("process-timeout");
    let grandchild = [5_000, 15_000, 45_000].into_iter().find_map(|limit| {
        let file = folder.join(&limit.to_string());
        let mut run = acting("nest").with_timeout_ms(Some(limit));
        run.env
            .insert(PID_FILE.into(), file.to_string_lossy().into_owned());
        assert_eq!(code_of(answer(&processes, run)), "timeout");
        std::fs::read_to_string(file).ok()?.parse().ok()
    });
    let grandchild = grandchild.expect("the grandchild started");
    assert!(ended(grandchild), "the grandchild went too");
}

#[test]
fn what_a_program_leaves_running_ends_with_the_run() {
    let (processes, _, _) = processes();
    let folder = TestDir::new("process-leave");
    let file = folder.join("pid");
    let mut run = acting("leave");
    run.env
        .insert(PID_FILE.into(), file.to_string_lossy().into_owned());
    let start = Instant::now();
    assert_eq!(answer(&processes, run).unwrap().code, Some(0));
    assert!(start.elapsed() < Duration::from_secs(45));
    assert!(ended(written(&file).unwrap()));
}

#[test]
fn a_run_nobody_waits_for_and_one_of_a_plugin_that_stops_are_ended() {
    let (processes, _, _) = processes();
    let folder = TestDir::new("process-cancel");
    for (name, release) in [("dropped", false), ("released", true)] {
        let file = folder.join(name);
        let mut run = acting("sleep");
        run.env
            .insert(PID_FILE.into(), file.to_string_lossy().into_owned());
        let waiting = processes.run("a", run);
        let child = written(&file).expect("started");
        if release {
            processes.release("a");
            assert_eq!(code_of(oneshot::wait(waiting)), "gone");
        } else {
            drop(waiting);
        }
        assert!(ended(child), "{name}");
        assert_eq!(processes.going.count("a"), 0);
    }
}

#[test]
fn a_run_that_cannot_start_says_why() {
    let (processes, traced, _) = processes();
    let named = |program: &str| Run::new(program.into());
    assert_eq!(
        code_of(answer(&processes, named("fuyu-no-such-program"))),
        "not-found"
    );
    let mut run = acting("speak");
    run.cwd = Some("relative".into());
    assert_eq!(code_of(answer(&processes, run)), "bad-params");
    let mut run = acting("speak");
    run.cwd = Some(format!("{}-missing", own_program()));
    assert_eq!(code_of(answer(&processes, run)), "not-found");
    assert!(traced.take().is_empty());
    for _ in 0..RUNS_AT_ONCE {
        let stop = Arc::new(AtomicBool::new(false));
        let key = processes.next.fetch_add(1, Ordering::SeqCst).to_string();
        processes.going.insert("a", &key, stop);
    }
    assert_eq!(code_of(answer(&processes, acting("speak"))), "busy");
}

#[test]
fn concurrent_starts_never_exceed_the_per_plugin_limit() {
    use std::sync::Barrier;

    let (processes, _, _) = processes();
    let total = RUNS_AT_ONCE * 2;
    let gate = Arc::new(Barrier::new(total));
    let handles: Vec<_> = (0..total)
        .map(|index| {
            let going = Arc::clone(&processes.going);
            let gate = Arc::clone(&gate);
            thread::spawn(move || {
                gate.wait();
                going
                    .try_start("a", index.to_string(), Arc::new(AtomicBool::new(false)))
                    .is_ok()
            })
        })
        .collect();
    let accepted = handles
        .into_iter()
        .map(|handle| handle.join().unwrap())
        .filter(|ok| *ok)
        .count();
    assert_eq!(accepted, RUNS_AT_ONCE);
    assert_eq!(processes.going.count("a"), RUNS_AT_ONCE);
}

#[cfg(windows)]
#[test]
fn a_batch_program_is_found_by_its_bare_name_and_its_arguments_stay_arguments() {
    let (processes, traced, _) = processes();
    let folder = TestDir::new("process batch");
    let script = "@echo off\r\necho [%1][%2][%3]\r\ncd\r\n";
    std::fs::write(folder.join("fuyu-npx.cmd"), script).unwrap();
    let path = folder.path().to_string_lossy().into_owned();
    let run = Run::new("fuyu-npx".into())
        .with_args(vec!["a b".into(), "x&echo injected".into(), "%PATH%".into()])
        .with_cwd(Some(to_slash(folder.path())))
        .with_env([("Path".to_owned(), path.clone())].into());
    let output = answer(&processes, run).unwrap();
    assert_eq!(output.code, Some(0), "{output:?}");
    let mut lines = output.stdout.lines();
    assert_eq!(
        lines.next(),
        Some(r#"["a b"]["x&echo injected"]["%PATH%"]"#)
    );
    assert!(
        lines
            .next()
            .unwrap()
            .ends_with(folder.path().file_name().unwrap().to_str().unwrap())
    );
    assert!(traced.take()[0].detail.ends_with("/fuyu-npx.cmd"));
    let run = Run::new("fuyu-npx".into())
        .with_args(vec!["two\nlines".into()])
        .with_env([("PATH".to_owned(), path)].into());
    assert_eq!(code_of(answer(&processes, run)), "bad-params");
}

#[test]
fn which_tells_the_full_path() {
    let (processes, _, _) = processes();
    let service = ProcessService(processes);
    let ask = |name: &str| {
        let which = Which::new(name.into());
        oneshot::wait(service.which(Caller::default(), which)).unwrap()
    };
    let shell = if cfg!(windows) { "cmd" } else { "sh" };
    let found = ask(shell).expect("the shell is there");
    assert!(found.contains('/') && !found.contains('\\'), "{found}");
    assert_eq!(ask("fuyu-no-such-program"), None);
}

fn start(act: &str) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args(HELPER)
        .env(ACT, act)
        .env("FUYU_PROCESS_WORD", "浮屿 = x")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .unwrap()
}

#[test]
fn a_running_process_is_listed_and_described() {
    let (processes, _, _) = processes();
    let service = ProcessService(processes);
    let mut child = start("wait");
    let pid = child.id();
    let all = oneshot::wait(service.list(Caller::default(), ())).unwrap();
    let entry = all.iter().find(|entry| entry.pid == pid).expect("listed");
    assert_eq!(entry.parent, std::process::id());
    let info = until(|| {
        let asked = Named::new(pid).with_env(vec![ACT.to_owned(), "FUYU_PROCESS_WORD".to_owned()]);
        let info = oneshot::wait(service.info_env(Caller::default(), asked)).unwrap();
        (!info.args.is_empty() && info.env.contains_key(ACT)).then_some(info)
    })
    .expect("described");
    assert_eq!(info.parent, std::process::id());
    assert_eq!(info.name, entry.name);
    assert_eq!(info.path, Some(own_program()));
    assert_eq!(&info.args[1..], HELPER);
    assert_eq!(info.env["FUYU_PROCESS_WORD"], "浮屿 = x");
    assert_eq!(info.env.len(), 2);
    let plain = oneshot::wait(service.info(Caller::default(), Pid::new(pid))).unwrap();
    assert!(plain.env.is_empty());
    assert!(info.started.is_some());
    child.kill().unwrap();
    child.wait().unwrap();
    let gone = oneshot::wait(service.info(Caller::default(), Pid::new(u32::MAX - 1)));
    assert_eq!(gone.unwrap_err().code, "not-found");
}

#[test]
fn the_end_of_a_process_is_told_once_with_its_code() {
    let (processes, _, poller) = processes();
    let mut child = start("wait");
    let pid = child.id();
    let started = system::details(pid).unwrap().started;
    let heard = Heard::default();
    let mut flow = processes.watch_exit(Watch::new(pid).with_started(started), heard.out());
    assert!(begin(&mut flow).is_pending());
    thread::sleep(Duration::from_millis(300));
    assert!(heard.take().is_empty());
    child.stdin.take().unwrap().write_all(b"\n").unwrap();
    let told = until(|| Some(heard.take()).filter(|told| !told.is_empty())).expect("told");
    let code = if cfg!(any(windows, target_os = "macos")) {
        json!(7)
    } else {
        json!(null)
    };
    assert_eq!(told, [json!({"pid": pid, "code": code})]);
    assert!(until(|| (!poller.is_running()).then_some(())).is_some());
    child.wait().unwrap();
    drop(flow);
    let other = Watch::new(std::process::id()).with_started(Some(1));
    let mut flow = processes.watch_exit(other, heard.out());
    assert!(begin(&mut flow).is_pending());
    assert_eq!(
        heard.take(),
        [json!({"pid": std::process::id(), "code": null})]
    );
}

#[test]
fn watch_exit_stops_polling_even_when_sending_fails() {
    let (processes, _, poller) = processes();
    let mut child = start("wait");
    let pid = child.id();
    let started = system::details(pid).unwrap().started;
    let dead_out = Out::new(app_system_base::contract::Parts::default());
    let mut flow = processes.watch_exit(Watch::new(pid).with_started(started), dead_out);
    assert!(begin(&mut flow).is_pending());
    child.stdin.take().unwrap().write_all(b"\n").unwrap();
    assert!(until(|| (!poller.is_running()).then_some(())).is_some());
    child.wait().unwrap();
    drop(flow);
}

#[test]
fn text_that_is_not_utf8_is_still_read() {
    assert_eq!(run::text("浮屿".as_bytes(), false), "浮屿");
    assert_eq!(run::text(b"\xEF\xBB\xBFok", false), "ok");
    assert_eq!(run::text(b"\xFF\xFEo\0k\0", false), "ok");
    assert_eq!(run::text(&"浮屿".as_bytes()[..4], true), "浮");
    assert!(run::text(b"ok \xFF", false).starts_with("ok "));
}

#[test]
fn a_shell_that_does_not_answer_is_left_alone_for_a_minute() {
    let login = Login::default();
    let begun = Instant::now();
    let after = |seconds| move || begun + Duration::from_secs(seconds);
    let refuses = || Err(Error::failed("no answer"));
    assert!(told_by(&login, after(0), refuses).is_err());
    let soon = told_by(&login, after(59), || panic!("asked again at once"));
    assert_eq!(soon.unwrap_err().message, "no answer");
    let env = Env::from([("PATH".to_owned(), "/opt/bin".to_owned())]);
    assert_eq!(told_by(&login, after(60), || Ok(env.clone())).unwrap(), env);
    let later = told_by(&login, after(9000), || panic!("it is known"));
    assert_eq!(later.unwrap(), env);
}

#[test]
fn an_expired_run_does_not_even_look_up_or_start_a_program() {
    let (processes, traced, _) = processes();
    let mut run = acting("look");
    run.timeout_ms = Some(0);
    assert_eq!(code_of(answer(&processes, run.clone())), "timeout");
    run.program = "fuyu-missing-on-purpose".into();
    assert_eq!(code_of(answer(&processes, run)), "timeout");
    assert!(traced.take().is_empty());
}

#[test]
fn an_explicit_empty_path_does_not_fall_back_to_host_path() {
    let (processes, _, _) = processes();
    let shell = if cfg!(windows) { "cmd" } else { "sh" };
    let run = Run::new(shell.into()).with_env([("PATH".to_owned(), String::new())].into());
    assert_eq!(code_of(answer(&processes, run)), "not-found");
}
