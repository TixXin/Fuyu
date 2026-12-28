//! `process/v1`: run programs and see which ones are running.
//!
//! Paths cross this contract with forward slashes.

mod fake;

use std::{
    collections::BTreeMap,
    fmt,
};

use fuyu_api::{Failure, service};
use fuyu_system_base::Bytes;
use serde::{Deserialize, Serialize};

pub use fake::FakeProcess;

/// The service name.
pub const SERVICE: &str = "process/v1";

/// The time limit of a run that names none, in milliseconds.
pub const DEFAULT_TIMEOUT_MS: u64 = 30_000;
/// The longest time limit a run can ask for, in milliseconds.
pub const MAX_TIMEOUT_MS: u64 = 600_000;
/// The bytes kept of each output stream when a run names no limit.
pub const DEFAULT_OUTPUT: u64 = 1024 * 1024;
/// The most bytes a run can ask to keep of each output stream.
pub const MAX_OUTPUT: u64 = 4 * 1024 * 1024;

/// A program to run to its end.
///
/// No shell is involved: the arguments reach the program as written. A name without a folder is
/// looked up as [`Process::which`] does, so `npx` finds `npx.cmd` on Windows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Run {
    /// A name or a full path.
    pub program: String,
    /// The arguments.
    #[serde(default)]
    pub args: Vec<String>,
    /// The folder to run in; Fuyu's own when empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// Variables added to, or replacing, those of Fuyu.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Variables of Fuyu the program does not get. `env` is applied afterwards.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_remove: Vec<String>,
    /// Text written to the program's input, as UTF-8. The input is closed after it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdin: Option<String>,
    /// The time limit; [`DEFAULT_TIMEOUT_MS`] when empty, at most [`MAX_TIMEOUT_MS`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
    /// The bytes kept of each output stream; [`DEFAULT_OUTPUT`] when empty, at most
    /// [`MAX_OUTPUT`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output: Option<u64>,
}

impl Run {
    pub fn new(program: String) -> Self {
        Self { program, ..Self::default() }
    }
}

fuyu_api::setters!(Run {
    with_args => args: Vec<String>,
    with_cwd => cwd: Option<String>,
    with_env => env: BTreeMap<String, String>,
    with_env_remove => env_remove: Vec<String>,
    with_stdin => stdin: Option<String>,
    with_timeout_ms => timeout_ms: Option<u64>,
    with_max_output => max_output: Option<u64>,
});

/// What a program that ran to its end left behind.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Output {
    /// The exit code; none when a signal ended it.
    pub code: Option<i32>,
    /// What it printed. Text that is not UTF-8 is read in the system's code page.
    pub stdout: String,
    /// What it printed to the error stream.
    pub stderr: String,
    /// Whether either stream is not whole: it was longer than the limit, or something else held
    /// it open and went on printing after the program ended.
    pub truncated: bool,
}

impl Output {
    pub fn new(stdout: String, stderr: String, truncated: bool) -> Self {
        Self { stdout, stderr, truncated, ..Self::default() }
    }
}

fuyu_api::setters!(Output {
    with_code => code: Option<i32>,
    with_stdout => stdout: String,
    with_stderr => stderr: String,
    with_truncated => truncated: bool,
});

/// A program to look up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Which {
    /// A file name, with or without `.exe`, `.cmd` and the like, or a path.
    pub name: String,
}

impl Which {
    pub const fn new(name: String) -> Self {
        Self { name }
    }
}

/// A running process.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Entry {
    /// Its number.
    pub pid: u32,
    /// The number of the process that started it, which may have ended since.
    pub parent: u32,
    /// The file name of its program.
    pub name: String,
}

impl Entry {
    pub const fn new(pid: u32, parent: u32, name: String) -> Self {
        Self { pid, parent, name }
    }
}

/// One process to ask about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Pid {
    /// Its number.
    pub pid: u32,
}

impl Pid {
    pub const fn new(pid: u32) -> Self {
        Self { pid }
    }
}

/// One process to ask about, together with some of its environment variables.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Named {
    /// Its number.
    pub pid: u32,
    /// The names of the variables wanted.
    #[serde(default)]
    pub env: Vec<String>,
}

impl Named {
    pub fn new(pid: u32) -> Self {
        Self { pid, ..Self::default() }
    }
}

fuyu_api::setters!(Named { with_env => env: Vec<String> });

/// What is known of one process. A part the system does not tell, for instance about a process of
/// another user, is empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Info {
    /// Its number.
    pub pid: u32,
    /// The number of the process that started it.
    pub parent: u32,
    /// The file name of its program.
    pub name: String,
    /// The full path of its program.
    pub path: Option<String>,
    /// Its arguments, the program itself first. Values that look like secrets, such as the one
    /// after `--token` or in `key=…`, are replaced with `***`.
    pub args: Vec<String>,
    /// The environment variables asked for with [`Process::info_env`]; empty from
    /// [`Process::info`].
    pub env: BTreeMap<String, String>,
    /// The terminal it is attached to, such as `/dev/ttys003`; always empty on Windows.
    pub tty: Option<String>,
    /// When it started, in the system's own count. Only good for telling two processes that had
    /// the same number apart.
    pub started: Option<u64>,
}

impl Info {
    pub fn new(pid: u32, parent: u32, name: String, args: Vec<String>, env: BTreeMap<String, String>) -> Self {
        Self { pid, parent, name, args, env, path: None, tty: None, started: None }
    }
}

fuyu_api::setters!(Info {
    with_pid => pid: u32,
    with_name => name: String,
    with_path => path: Option<String>,
    with_tty => tty: Option<String>,
    with_started => started: Option<u64>,
});

/// The process whose end is waited for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Watch {
    /// Its number.
    pub pid: u32,
    /// [`Info::started`] of the process meant. When given and the number now belongs to another
    /// process, the one meant has ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started: Option<u64>,
}

impl Watch {
    pub fn new(pid: u32) -> Self {
        Self { pid, started: None }
    }
}

fuyu_api::setters!(Watch { with_started => started: Option<u64> });

/// A watched process ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Exit {
    /// Its number.
    pub pid: u32,
    /// Its exit code; none when the system does not tell, or it had ended before the watch.
    pub code: Option<i32>,
}

impl Exit {
    pub fn new(pid: u32) -> Self {
        Self { pid, code: None }
    }
}

fuyu_api::setters!(Exit { with_code => code: Option<i32> });

/// The programs one plugin can keep running at a time.
pub const MAX_KEPT: usize = 40;
/// The most lines remembered of each kept program; long ones leave room for fewer, as all
/// together are at most 256 KiB.
pub const KEPT_LINES: usize = 500;
/// The longest line passed on, in bytes; the rest of a longer one is left out.
pub const MAX_LINE: usize = 8 * 1024;
/// The longest byte chunk passed on in [`OutputMode::Chunks`], in bytes.
pub const MAX_CHUNK: usize = 8 * 1024;

/// The most lines or chunks passed on in a second; a program that prints faster has to wait.
pub const MAX_LINES_A_SECOND: usize = 500;

/// The longest input written in one [`Keep::input`] or [`Process::write_stdin`], in bytes.
pub const MAX_INPUT: usize = 1024 * 1024;

/// How a kept program's output is handed over.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum OutputMode {
    /// Split on line breaks into [`Said::line`], at most [`MAX_LINE`] bytes each.
    #[default]
    Lines,
    /// Raw byte chunks in [`Said::bytes`], at most [`MAX_CHUNK`] bytes each, without waiting for
    /// a line break or decoding text.
    Chunks,
}

impl OutputMode {
    const fn is_lines(&self) -> bool {
        matches!(self, Self::Lines)
    }
}

/// A program to keep running.
///
/// Found and started as [`Run`] is. Its input is empty unless [`Keep::input`] or
/// [`Keep::keep_stdin`] is given.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Keep {
    /// The plugin's own name for it, at most 128 bytes.
    pub id: String,
    /// A name or a full path.
    pub program: String,
    /// The arguments.
    #[serde(default)]
    pub args: Vec<String>,
    /// The folder to run in; Fuyu's own when empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// Variables added to, or replacing, those of Fuyu.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Variables of Fuyu the program does not get. `env` is applied afterwards.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_remove: Vec<String>,
    /// Text written to the program's input once it runs, as UTF-8, at most [`MAX_INPUT`] bytes.
    /// The input is closed after it unless [`Keep::keep_stdin`] is set. The text is not kept,
    /// printed or logged. While a program of this name runs, [`Process::keep`] with a text fails
    /// with `busy` and leaves that one alone, so that no text is lost and no answer is cut off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    /// Keep standard input open (after writing [`Keep::input`], when given) so
    /// [`Process::write_stdin`] can send further bytes until [`Process::close_stdin`] is called or
    /// the program ends.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_stdin: bool,
    /// Whether output arrives line by line in [`Said::line`] or as raw byte chunks in
    /// [`Said::bytes`].
    #[serde(default, skip_serializing_if = "OutputMode::is_lines")]
    pub output_mode: OutputMode,
}

impl Keep {
    pub fn new(id: String, program: String) -> Self {
        Self { id, program, ..Self::default() }
    }
}

fuyu_api::setters!(Keep {
    with_program => program: String,
    with_args => args: Vec<String>,
    with_cwd => cwd: Option<String>,
    with_env => env: BTreeMap<String, String>,
    with_env_remove => env_remove: Vec<String>,
    with_input => input: Option<String>,
    with_keep_stdin => keep_stdin: bool,
    with_output_mode => output_mode: OutputMode,
});

impl fmt::Debug for Keep {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_struct("Keep")
            .field("id", &self.id)
            .field("program", &self.program)
            .field("args", &self.args)
            .field("cwd", &self.cwd)
            .field("env", &self.env)
            .field("env_remove", &self.env_remove)
            .field("input_bytes", &self.input.as_ref().map(String::len))
            .field("keep_stdin", &self.keep_stdin)
            .field("output_mode", &self.output_mode)
            .finish()
    }
}

/// Bytes to write to the open input of a kept program started with [`Keep::keep_stdin`].
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct WriteStdin {
    /// [`Keep::id`].
    pub id: String,
    /// [`Kept::run`], when the write must not go to a later start under the same name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<u64>,
    /// Bytes to write, at most [`MAX_INPUT`] bytes. Not kept, printed or logged.
    pub data: Bytes,
}

impl WriteStdin {
    pub const fn new(id: String, data: Bytes) -> Self {
        Self { id, run: None, data }
    }

    pub fn text(id: String, text: impl Into<String>) -> Self {
        Self::new(id, Bytes::new(text.into().into_bytes()))
    }
}

fuyu_api::setters!(WriteStdin {
    with_run => run: Option<u64>,
    with_data => data: Bytes,
});

impl fmt::Debug for WriteStdin {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_struct("WriteStdin")
            .field("id", &self.id)
            .field("run", &self.run)
            .field("data_bytes", &self.data.0.len())
            .finish()
    }
}

/// The name of a kept program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct KeptId {
    /// [`Keep::id`].
    pub id: String,
}

impl KeptId {
    pub const fn new(id: String) -> Self {
        Self { id }
    }
}

/// A program that was started with [`Process::keep`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Kept {
    /// [`Keep::id`].
    pub id: String,
    /// The number of its process.
    pub pid: u32,
    /// Tells this start from others under the same name.
    pub run: u64,
    /// When it was started, in milliseconds since 1970.
    pub started_ms: u64,
    /// How it ended; none while it runs.
    pub ended: Option<Ended>,
}

impl Kept {
    pub fn new(id: String, pid: u32, run: u64, started_ms: u64) -> Self {
        Self { id, pid, run, started_ms, ended: None }
    }
}

fuyu_api::setters!(Kept { with_ended => ended: Option<Ended> });

/// How a kept program ended.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Ended {
    /// The exit code; none when a signal ended it.
    pub code: Option<i32>,
    /// Whether the last lines are missing: a minute after the program ended there was still more
    /// to read, or it was let go of before all was read.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub truncated: bool,
}

impl Ended {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Ended { with_code => code: Option<i32>, with_truncated => truncated: bool });

/// The kept program to listen to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Follow {
    /// [`Keep::id`].
    pub id: String,
    /// [`Kept::run`].
    pub run: u64,
    /// The [`Said::seq`] heard last; what came after it is sent first, as far as it is
    /// remembered. Zero for everything.
    #[serde(default)]
    pub after: u64,
}

impl Follow {
    pub fn new(id: String, run: u64) -> Self {
        Self { id, run, ..Self::default() }
    }
}

fuyu_api::setters!(Follow { with_run => run: u64, with_after => after: u64 });

/// Something a kept program printed, or its end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Said {
    /// Counts up from one within a run and leaves out no number. When it jumps, as many items are
    /// gone as numbers are missing: only so many wait for a plugin that does not listen, and only
    /// so many are remembered.
    pub seq: u64,
    /// The line, without its line break, in [`OutputMode::Lines`]; empty in [`OutputMode::Chunks`]
    /// and in the closing [`Said::ended`] item. Text that is not UTF-8 is read in the system's
    /// code page.
    pub line: String,
    /// Raw bytes in [`OutputMode::Chunks`]; none in [`OutputMode::Lines`] or in the closing
    /// [`Said::ended`] item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<Bytes>,
    /// Whether it went to the error stream.
    pub error: bool,
    /// Set in the last one, which carries no output: the program ended.
    pub ended: Option<Ended>,
}

impl Said {
    pub fn new(seq: u64, line: String, error: bool) -> Self {
        Self { seq, line, bytes: None, error, ended: None }
    }

    pub const fn chunk(seq: u64, bytes: Bytes, error: bool) -> Self {
        Self { seq, line: String::new(), bytes: Some(bytes), error, ended: None }
    }
}

fuyu_api::setters!(Said {
    with_bytes => bytes: Option<Bytes>,
    with_ended => ended: Option<Ended>,
});

mod output_parts {
    use super::{Failure, MAX_OUTPUT, Output};
    use fuyu_api::{Parts, encode};

    pub(super) async fn send(parts: Parts, answer: Output) -> Result<Vec<u8>, Failure> {
        if let Some(body) = parts.fitting(&answer)? {
            return Ok(body);
        }
        let mut count = 0usize;
        for (error, mut text) in [(false, answer.stdout.as_str()), (true, answer.stderr.as_str())] {
            while !text.is_empty() {
                let end = text.floor_char_boundary(512 * 1024);
                let mut part = Output {
                    code: answer.code,
                    truncated: answer.truncated,
                    ..Output::default()
                };
                let to = if error { &mut part.stderr } else { &mut part.stdout };
                to.push_str(&text[..end]);
                parts.deliver(encode(&part)?).await?;
                count += 1;
                text = &text[end..];
            }
        }
        encode(&count)
    }

    pub(super) fn join(whole: &mut Output, part: Output) -> Result<(), Failure> {
        for (to, text) in [(&mut whole.stdout, part.stdout), (&mut whole.stderr, part.stderr)] {
            if to.len() + text.len() > 3 * MAX_OUTPUT as usize || to.try_reserve(text.len()).is_err() {
                return Err(Failure::new(Failure::TOO_LARGE, "too much output"));
            }
            to.push_str(&text);
        }
        whole.code = part.code;
        whole.truncated |= part.truncated;
        Ok(())
    }
}

service! {
    /// Run programs and see which ones are running.
    pub trait Process as ProcessV1 = "process/v1" {
        /// 运行到结束。时限包括查找程序、取登录环境、启动和收尾。结束时清理进程树。
        /// Windows 用作业对象。macOS 清理进程组和已发现的子孙，脱组后很快失去父进程的
        /// 程序可能来不及发现。要让程序留下，请用外壳接口。
        /// 程序或目录不存在返回 `not-found`，超时返回 `timeout`，同时运行过多返回 `busy`。
        /// 两路输出合计超过单条消息上限时分段传回，调用方仍收到一份完整结果。
        async fn run(Run) -> Output, within 3600, split output_parts;
        /// The full path a name stands for; none when there is no such program.
        async fn which(Which) -> Option<String>;
        /// The variables a terminal of the user has, on macOS; the ones this program was
        /// started with on Windows. Asking starts no program on Windows.
        async fn login_env(()) -> BTreeMap<String, String>;
        /// Every running process.
        async fn list(()) -> Vec<Entry>;
        /// One process. Fails with `not-found` when it is not running.
        async fn info(Pid) -> Info;
        /// [`Process::info`] with the named environment variables filled in. A name containing
        /// KEY, TOKEN, SECRET, PASSWORD or PASSWD is never given.
        async fn info_env(Named) -> Info;
        /// 无窗口启动常驻程序。插件重启、休眠、更新时继续运行。释放、停用或退出时
        /// 按 [`Process::run`] 的规则清理。macOS 上浮屿异常退出时只能清理原进程组。
        /// 同名同命令复用现有程序，换命令会先结束原程序。程序或目录不存在返回 `not-found`。
        /// 已达到 [`MAX_KEPT`] 或指定了输入且同名程序仍在运行时返回 `busy`。
        async fn keep(Keep) -> Kept;
        /// The programs the plugin keeps, and those that ended on their own and were not let go
        /// of since.
        async fn kept(()) -> Vec<Kept>;
        /// 按 [`Process::run`] 的规则结束并忘掉这个程序。没有这个名字时返回 `false`。
        async fn let_go(KeptId) -> bool;
        /// 向以 [`Keep::keep_stdin`] 启动的常驻程序标准输入写入字节并刷新。程序或指定 `run`
        /// 不存在返回 `not-found`，未开启 `keep_stdin` 或超过 [`MAX_INPUT`] 返回 `bad-params`，
        /// 程序已结束或标准输入已关闭返回 `gone`，排队过多返回 `busy`，超时未读走返回 `timeout`。
        async fn write_stdin(WriteStdin) -> ();
        /// 关闭常驻程序的标准输入，使其读到 EOF，程序本身继续运行。已关闭时仍成功返回；
        /// 没有这个名字时返回 `not-found`。
        async fn close_stdin(KeptId) -> ();
        /// The remembered lines or chunks after a number, at most [`KEPT_LINES`]. A new instance
        /// of the plugin reads these first and then listens to `said` from the last one, because a
        /// subscription goes on where the instance before it stopped. `not-found` when that run
        /// was let go of or replaced.
        async fn lines(Follow) -> Vec<Said>;
        /// What a kept program of this plugin prints, line by line or chunk by chunk according to
        /// [`Keep::output_mode`], and at last its end. Ends with `not-found` when that run was let
        /// go of or replaced.
        event said(Follow) -> Said;
        /// A process ended; sent once. A process that is not running counts as ended.
        event exit(Watch) -> Exit;
    }
}

#[cfg(test)]
mod tests {
    use std::{
        future::Future,
        pin::pin,
        task::{Context, Poll, Waker},
    };

    use fuyu_api::Caller;

    use super::*;

    fn now<T>(future: impl Future<Output = T>) -> T {
        match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("the fake answers at once"),
        }
    }

    #[test]
    fn both_full_streams_cross_the_wire_in_fitting_parts() {
        use fuyu_api::{Contract, MESSAGE_LIMIT, Parts, encode};
        use std::sync::Arc;

        let fake = Arc::new(FakeProcess::default());
        let expected = Output {
            stdout: "浮".repeat(MAX_OUTPUT as usize / 3),
            stderr: "\0".repeat(MAX_OUTPUT as usize),
            code: Some(5),
            truncated: true,
        };
        fake.set_output("both", expected.clone());
        let wire = ProcessV1::serve(fake);
        let run = Run { program: "both".into(), ..Run::default() };
        let check = Parts::new(Arc::new(|part| assert!(part.len() < MESSAGE_LIMIT)));
        let end = now(wire.call(Caller::default(), "run", encode(&run).unwrap(), check)).unwrap();
        assert!(end.len() < MESSAGE_LIMIT);
        let got = now(ProcessV1::proxy(wire).run(Caller::default(), run)).unwrap();
        assert_eq!(got, expected);
    }

    #[test]
    fn the_fake_refuses_a_text_while_that_program_runs_and_no_text_is_printed() {
        let fake = FakeProcess::default();
        let keep = |input: Option<&str>| Keep {
            id: "one".into(),
            program: "claude".into(),
            input: input.map(str::to_owned),
            ..Keep::default()
        };
        let ask = |request: Keep| now(fake.keep(Caller::default(), request));
        let first = ask(keep(Some("hello"))).unwrap();
        assert_eq!(ask(keep(Some("again"))).unwrap_err().code, "busy");
        assert_eq!(ask(keep(None)).unwrap(), first);
        fake.end_kept("one", Some(0));
        assert_ne!(ask(keep(Some("again"))).unwrap().run, first.run);
        let texts: Vec<_> = fake.keeps().into_iter().map(|keep| keep.input.unwrap()).collect();
        assert_eq!(texts, ["hello", "again"]);
        assert!(!format!("{:?}", keep(Some("hello"))).contains("hello"));
    }

    #[test]
    fn the_fake_tracks_open_stdin_writes_closing_and_raw_chunks() {
        let fake = FakeProcess::default();
        let closed_keep = Keep::new("closed".into(), "ssh".into());
        let closed_kept = now(fake.keep(Caller::default(), closed_keep)).unwrap();
        let err = now(fake.write_stdin(Caller::default(), WriteStdin::text("closed".into(), "hi")))
            .unwrap_err();
        assert_eq!(err.code, Failure::BAD_PARAMS);
        assert!(fake.stdin_closed(&closed_kept.id));

        let open_keep = Keep::new("ssh".into(), "ssh".into())
            .with_keep_stdin(true)
            .with_output_mode(OutputMode::Chunks);
        let kept = now(fake.keep(Caller::default(), open_keep)).unwrap();
        assert!(!fake.stdin_closed("ssh"));
        let first = WriteStdin::text("ssh".into(), "secret-cmd\n").with_run(Some(kept.run));
        assert!(!format!("{first:?}").contains("secret-cmd"));
        now(fake.write_stdin(Caller::default(), first)).unwrap();
        let wrong_run = WriteStdin::text("ssh".into(), "stale").with_run(Some(kept.run + 1));
        assert_eq!(
            now(fake.write_stdin(Caller::default(), wrong_run)).unwrap_err().code,
            Failure::NOT_FOUND
        );
        assert_eq!(fake.stdin_writes("ssh"), [Bytes::new(b"secret-cmd\n".to_vec())]);

        fake.say(kept.run, Said::chunk(1, Bytes::new(vec![0, 255, b'a']), false));
        let chunks = now(fake.lines(Caller::default(), Follow::new("ssh".into(), kept.run))).unwrap();
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].bytes, Some(Bytes::new(vec![0, 255, b'a'])));

        now(fake.close_stdin(Caller::default(), KeptId::new("ssh".into()))).unwrap();
        assert!(fake.stdin_closed("ssh"));
        let after_close = now(fake.write_stdin(Caller::default(), WriteStdin::text("ssh".into(), "more")))
            .unwrap_err();
        assert_eq!(after_close.code, "gone");
    }
}
