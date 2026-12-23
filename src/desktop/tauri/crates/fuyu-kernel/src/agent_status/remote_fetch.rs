use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use super::remote_hosts::SshTarget;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
use crate::agent_status::command_flags::CREATE_NO_WINDOW;

pub const TAIL_BYTES: u64 = 256 * 1024;
const HEAD_LINES: u32 = 40;
const HEAD_MAX_BYTES: u64 = 1024 * 1024;
const WHOLE_MAX_BYTES: u64 = 512 * 1024;

const SCRIPT: &str = r#"exec 2>/dev/null
umask 077
T=__TAIL__
TAB=$(printf '\t')
cd "$HOME" || exit 3
PF=__PORT_FILE__
OPF=__LEGACY_PORT_FILE__
NODE=$(uname -n)
MINE=
trap 'for f in "$PF" "$OPF"; do [ -n "$MINE" ] && [ "$(cat "$f" 2>/dev/null)" = "$MINE" ] && rm -f "$f"; done' EXIT
trap 'exit' HUP INT TERM PIPE
send() {
  n=${2:-$1}
  set -- "$1" $(stat -c '%s %Y' "$1" 2>/dev/null)
  [ -n "$3" ] || return 0
  if printf '%s\n' "$KNOWN" | grep -qxF "$2 $3 $n"; then printf 'S %s\n' "$n"; return 0; fi
  case "$n" in *.json|*.db|*.pbtxt)
    [ "$2" -le __WHOLE_MAX__ ] || return 0
    printf 'F %s %s 0 %s %s\n' "$2" "$3" "$2" "$n"
    { head -c "$2" "$1"; dd if=/dev/zero bs="$2" count=1; } | head -c "$2"
    return 0 ;;
  esac
  if [ "$2" -le "$T" ]; then printf 'F %s %s 0 %s %s\n' "$2" "$3" "$2" "$n"; head -c "$2" "$1"; return 0; fi
  h=0
  if ! printf '%s\n' "$KNOWN" | cut -d' ' -f3- | grep -qxF "$n"; then
    h=$(( $(head -c __HEAD_MAX__ "$1" | head -n __HEAD_LINES__ | wc -c) ))
  fi
  printf 'F %s %s %s %s %s\n' "$2" "$3" "$h" "$T" "$n"
  [ "$h" -gt 0 ] && head -c __HEAD_MAX__ "$1" | head -n __HEAD_LINES__
  tail -c "$T" "$1"
}
fetch() {
{
__FIND_SESSIONS__
  find .fuyu/agent-notifications .focusd-island/agent-notifications -maxdepth 1 -type f -name '*.json' -mmin +1440 -delete 2>/dev/null
  find .fuyu/agent-notifications .focusd-island/agent-notifications -maxdepth 1 -type f -name '*.json' -mmin -"$W" 2>/dev/null
} | while IFS= read -r f; do
  case "$f" in *"$TAB"*) send "${f%%"$TAB"*}" "${f#*"$TAB"}" ;; *) send "$f" ;; esac
done
if [ -d .claude/sessions ]; then
  echo R
  mid=$(cat /etc/machine-id 2>/dev/null)
  for f in .claude/sessions/*.json; do
    [ -f "$f" ] || continue
    id=$(sed -n 's/.*"sessionId":"\([^"]*\)".*/\1/p' "$f")
    [ -n "$id" ] || continue
    # A home shared by several machines (login nodes) lists their sessions too; those cannot be
    # checked from here, so they count as running.
    if grep -q '"pidDomain":"linux:' "$f" && ! grep -qF "linux:$mid:" "$f"; then echo "L $id"; continue; fi
    p=$(sed -n 's/.*"pid":\([0-9]*\).*/\1/p' "$f")
    [ -n "$p" ] && kill -0 "$p" 2>/dev/null && echo "L $id"
  done
fi
echo E
}
command -v openssl >/dev/null || echo FUYU_NO_OPENSSL
echo FUYU_READY
while read -r W N P K; do
  if [ -n "$K" ]; then
    MINE="$N $P $NODE $K"
    if [ "$(cat "$PF" 2>/dev/null)" != "$MINE" ]; then
      mkdir -p "$(dirname "$PF")" && printf '%s\n' "$MINE" > "$PF.$$" && mv -f "$PF.$$" "$PF"
    fi
    # Hooks installed before the rename read the old place until they are repaired.
    if [ -d "$(dirname "$OPF")" ] && [ "$(cat "$OPF" 2>/dev/null)" != "$MINE" ]; then
      printf '%s\n' "$MINE" > "$OPF.$$" && mv -f "$OPF.$$" "$OPF"
    fi
  fi
  KNOWN=
  while IFS= read -r line && [ "$line" != FUYU_KNOWN ]; do
    KNOWN="$KNOWN$line
"
  done
  fetch
done
"#;
const END_OF_KNOWN: &str = "FUYU_KNOWN";
const READY: &[u8] = b"FUYU_READY";
const NO_OPENSSL: &[u8] = b"FUYU_NO_OPENSSL";
pub const OPENSSL_MISSING: &str = "openssl was not found on the remote host";
pub fn is_whole_file(path: &str) -> bool {
    path.ends_with(".json") || path.ends_with(".db") || path.ends_with(".pbtxt")
}

pub const APPROVAL_PORT_FILE: &str = ".fuyu/approval-port";
const LEGACY_APPROVAL_PORT_FILE: &str = ".focusd-island/approval-port";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteFile {
    pub size: u64,
    pub mtime: i64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Reply {
    Same(String),
    Changed { path: String, file: RemoteFile, head: Vec<u8>, tail: Vec<u8> },
    Registry,
    Running(String),
}

fn session_script() -> String {
    SCRIPT
        .replace("__FIND_SESSIONS__", &super::harness::remote_find_lines())
        .replace("__TAIL__", &TAIL_BYTES.to_string())
        .replace("__HEAD_MAX__", &HEAD_MAX_BYTES.to_string())
        .replace("__HEAD_LINES__", &HEAD_LINES.to_string())
        .replace("__WHOLE_MAX__", &WHOLE_MAX_BYTES.to_string())
        .replace("__LEGACY_PORT_FILE__", LEGACY_APPROVAL_PORT_FILE)
        .replace("__PORT_FILE__", APPROVAL_PORT_FILE)
}

pub fn request(window_minutes: i64, known: &HashMap<String, RemoteFile>, forward: Option<(u16, &Forward)>) -> String {
    let mut request = match forward {
        Some((there, forward)) => format!("{} {there} {} {}\n", window_minutes.max(1), forward.port, forward.token),
        None => format!("{}\n", window_minutes.max(1)),
    };
    for (path, file) in known.iter().filter(|(path, _)| !path.contains('\n')) {
        request.push_str(&format!("{} {} {path}\n", file.size, file.mtime));
    }
    request + END_OF_KNOWN + "\n"
}

const STDERR_KEPT_BYTES: usize = 4096;
const FORWARD_FAILED: &str = "remote port forwarding failed";

fn allocated_port(said: &str) -> Option<u16> {
    said.lines()
        .rev()
        .filter(|line| line.contains("for remote forward"))
        .find_map(|line| line.split_once("Allocated port ")?.1.split(' ').next()?.parse().ok())
}

pub struct Forward {
    pub port: u16,
    pub token: String,
}

pub struct Connection {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    stderr: Arc<Mutex<String>>,
    forward_to: Option<Forward>,
    forward: Option<u16>,
    has_openssl: bool,
}

impl Connection {
    pub fn open(target: &SshTarget, config: Option<&Path>, forward_to: Option<Forward>) -> Result<Self, String> {
        let mut child = ssh_command(target, config).spawn().map_err(|error| format!("Failed to start ssh: {error}"))?;
        let (Some(stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
            let _ = child.kill();
            return Err("Failed to start ssh".into());
        };
        let said = Arc::new(Mutex::new(String::new()));
        let keep = Arc::clone(&said);
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let mut said = keep.lock().unwrap_or_else(PoisonError::into_inner);
                said.push_str(&line);
                said.push('\n');
                if said.len() > STDERR_KEPT_BYTES {
                    let cut = said.len() - STDERR_KEPT_BYTES;
                    let cut = (cut..said.len()).find(|&index| said.is_char_boundary(index)).unwrap_or(0);
                    said.drain(..cut);
                }
            }
        });
        let forward_to = forward_to.filter(|_| config.is_some());
        let mut connection = Self { child, stdin, stdout: BufReader::new(stdout), stderr: said, forward_to, forward: None, has_openssl: true };
        if connection.stdin.write_all(session_script().as_bytes()).and_then(|()| connection.stdin.flush()).is_err() {
            return Err(connection.failure("Failed to send the script to ssh".into()));
        }
        match read_greeting(&mut connection.stdout) {
            Some(has_openssl) => {
                connection.has_openssl = has_openssl;
                Ok(connection)
            }
            None => Err(connection.failure("The connection closed".into())),
        }
    }

    pub fn fetch(&mut self, window_minutes: i64, known: &HashMap<String, RemoteFile>) -> Result<Vec<Reply>, String> {
        if self.forward.is_none() && self.forward_to.is_some() {
            self.forward = allocated_port(&self.stderr.lock().unwrap_or_else(PoisonError::into_inner));
        }
        let request = request(window_minutes, known, self.forward.zip(self.forward_to.as_ref()));
        if self.stdin.write_all(request.as_bytes()).and_then(|()| self.stdin.flush()).is_err() {
            return Err(self.failure("The connection closed".into()));
        }
        read_reply(&mut self.stdout).map_err(|error| self.failure(error))
    }

    pub fn forward_error(&self) -> Option<String> {
        let said = self.stderr.lock().unwrap_or_else(PoisonError::into_inner);
        said.lines()
            .find(|line| line.contains(FORWARD_FAILED))
            .map(|line| line.trim().to_string())
            .or_else(|| (self.forward_to.is_some() && !self.has_openssl).then(|| OPENSSL_MISSING.to_string()))
    }

    fn failure(&mut self, error: String) -> String {
        for _ in 0..20 {
            if let Ok(Some(status)) = self.child.try_wait() {
                std::thread::sleep(Duration::from_millis(100));
                let said = self.stderr.lock().unwrap_or_else(PoisonError::into_inner).clone();
                return exit_reason(status.code(), &said);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = self.child.kill();
        error
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn exit_reason(code: Option<i32>, stderr: &str) -> String {
    let reason = stderr.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or("").trim();
    match code {
        Some(code) => format!("ssh exited with {code}: {reason}"),
        None => format!("ssh was stopped: {reason}"),
    }
}

fn ssh_command(target: &SshTarget, config: Option<&Path>) -> Command {
    let mut command = Command::new("ssh");
    if let Some(config) = config {
        command.arg("-F").arg(config);
    }
    command.args([
        "-o", "BatchMode=yes",
        "-o", "ConnectTimeout=10",
        "-o", "ServerAliveInterval=5",
        "-o", "ServerAliveCountMax=3",
        "-T",
    ]);
    if config.is_none() {
        command.args(["-o", "ClearAllForwardings=yes"]);
    }
    if let (Some(port), None) = (target.port, config) {
        command.arg("-p").arg(port.to_string());
    }
    command
        .args(["--", target.destination.as_str(), "sh -s"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

const LEFT_OUT: [&str; 21] = [
    "localforward", "remoteforward", "dynamicforward", "clearallforwardings", "exitonforwardfailure",
    "remotecommand", "requesttty", "sessiontype", "stdinnull", "forkafterauthentication",
    "controlmaster", "controlpath", "controlpersist", "localcommand", "permitlocalcommand",
    "forwardagent", "forwardx11", "forwardx11trusted", "tunnel", "proxyjump", "loglevel",
];

const ONE_VALUE: [&str; 8] = [
    "identityfile", "certificatefile", "identityagent", "user",
    "pkcs11provider", "xauthlocation", "revokedhostkeys", "setenv",
];
const SEVERAL_PATHS: [&str; 2] = ["userknownhostsfile", "globalknownhostsfile"];

fn written_value(key: &str, value: &str) -> String {
    if ONE_VALUE.contains(&key) {
        return quoted_if_spaced(value);
    }
    if !SEVERAL_PATHS.contains(&key) {
        return value.to_string();
    }
    let mut paths: Vec<String> = Vec::new();
    for part in value.split(' ') {
        match paths.last_mut() {
            Some(path) if !starts_a_path(part) => {
                path.push(' ');
                path.push_str(part);
            }
            _ => paths.push(part.to_string()),
        }
    }
    if !paths.first().is_some_and(|path| starts_a_path(path)) {
        return value.to_string();
    }
    paths.iter().map(|path| quoted_if_spaced(path)).collect::<Vec<_>>().join(" ")
}

fn starts_a_path(text: &str) -> bool {
    let drive = matches!(text.as_bytes(), [letter, b':', ..] if letter.is_ascii_alphabetic());
    drive || text == "none" || ["/", "\\\\", "~", "%", "__PROGRAMDATA__"].iter().any(|start| text.starts_with(start))
}

fn quoted_if_spaced(value: &str) -> String {
    if value.contains(char::is_whitespace) && !value.contains('"') {
        format!("\"{}\"", value.replace("\\\\", "\\\\\\\\"))
    } else {
        value.to_string()
    }
}

pub fn island_config(resolved: &str, forward_port: Option<u16>) -> String {
    let mut config = String::from("# Written by Fuyu from `ssh -G` each time it connects; changes here are lost.\nHost *\n");
    for line in resolved.lines().map(str::trim).filter(|line| !line.is_empty()) {
        let (key, value) = line.split_once(' ').unwrap_or((line, ""));
        let key = key.to_ascii_lowercase();
        if key == "proxyjump" && value != "none" {
            let mut hops: Vec<&str> = value.split(',').collect();
            let last = hops.pop().unwrap_or_default();
            let last = if last.contains(':') { format!("ssh://{last}") } else { last.to_string() };
            let jumps = if hops.is_empty() { String::new() } else { format!(" -J {}", hops.join(",")) };
            config.push_str(&format!("  proxycommand ssh -o ClearAllForwardings=yes{jumps} -W %h:%p {last}\n"));
        }
        if !LEFT_OUT.contains(&key.as_str()) {
            config.push_str(&format!("  {key} {}\n", written_value(&key, value)));
        }
    }
    if let Some(port) = forward_port {
        config.push_str(&format!("  remoteforward 127.0.0.1:0 127.0.0.1:{port}\n  exitonforwardfailure no\n  loglevel info\n"));
    }
    config
}

pub fn write_island_config(app_dir: &Path, host: &str, target: &SshTarget, forward_port: Option<u16>) -> Result<PathBuf, String> {
    let mut command = Command::new("ssh");
    command.arg("-G");
    if let Some(port) = target.port {
        command.arg("-p").arg(port.to_string());
    }
    command.args(["--", target.destination.as_str()]).stdin(Stdio::null());
    #[cfg(windows)]
    command.creation_flags(CREATE_NO_WINDOW);
    let output = command.output().map_err(|error| format!("Failed to start ssh: {error}"))?;
    if !output.status.success() {
        return Err(exit_reason(output.status.code(), &String::from_utf8_lossy(&output.stderr)));
    }
    let path = app_dir.join("ssh").join(format!("{host}.conf"));
    std::fs::create_dir_all(path.parent().unwrap_or(app_dir)).map_err(|error| error.to_string())?;
    std::fs::write(&path, island_config(&String::from_utf8_lossy(&output.stdout), forward_port))
        .map_err(|error| format!("Failed to write {}: {error}", path.display()))?;
    Ok(path)
}

pub fn run_ssh(target: &SshTarget, script: &str) -> Result<Vec<u8>, String> {
    let mut child = ssh_command(target, None).spawn().map_err(|error| format!("Failed to start ssh: {error}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(script.as_bytes())
            .map_err(|error| format!("Failed to send the script to ssh: {error}"))?;
    }
    let output = child.wait_with_output().map_err(|error| format!("ssh failed: {error}"))?;
    if !output.status.success() {
        return Err(exit_reason(output.status.code(), &String::from_utf8_lossy(&output.stderr)));
    }
    Ok(output.stdout)
}

fn read_greeting(reader: &mut impl BufRead) -> Option<bool> {
    let mut has_openssl = true;
    loop {
        let mut line = Vec::new();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return None,
            Ok(_) if line.trim_ascii_end() == READY => return Some(has_openssl),
            Ok(_) => has_openssl &= line.trim_ascii_end() != NO_OPENSSL,
        }
    }
}

pub fn read_reply(reader: &mut impl BufRead) -> Result<Vec<Reply>, String> {
    let mut replies = Vec::new();
    loop {
        let mut line = Vec::new();
        reader.read_until(b'\n', &mut line).map_err(|error| error.to_string())?;
        if line.pop() != Some(b'\n') {
            return Err("The reply ended early".into());
        }
        let line = String::from_utf8_lossy(&line).into_owned();
        if line == "E" {
            return Ok(replies);
        }
        if let Some(path) = line.strip_prefix("S ") {
            replies.push(Reply::Same(path.to_string()));
            continue;
        }
        if line == "R" {
            replies.push(Reply::Registry);
            continue;
        }
        if let Some(id) = line.strip_prefix("L ") {
            replies.push(Reply::Running(id.to_string()));
            continue;
        }
        let fields = line.strip_prefix("F ").ok_or_else(|| format!("Unexpected line in the reply: {line}"))?;
        let mut parts = fields.splitn(5, ' ');
        let mut number = || parts.next().and_then(|part| part.parse::<u64>().ok()).ok_or("Malformed file line");
        let (size, mtime, head_len, tail_len) = (number()?, number()?, number()?, number()?);
        let path = parts.next().filter(|path| !path.is_empty()).ok_or("File line without a path")?;
        let whole = head_len == 0 && tail_len == size && is_whole_file(path);
        if head_len > HEAD_MAX_BYTES || tail_len > if whole { WHOLE_MAX_BYTES } else { TAIL_BYTES } {
            return Err("File excerpt too large".into());
        }
        let mut head = vec![0; usize::try_from(head_len).map_err(|_| "File too large")?];
        let mut tail = vec![0; usize::try_from(tail_len).map_err(|_| "File too large")?];
        reader
            .read_exact(&mut head)
            .and_then(|()| reader.read_exact(&mut tail))
            .map_err(|_| "The reply ended inside a file")?;
        let mtime = i64::try_from(mtime).map_err(|_| "Bad modification time")?;
        replies.push(Reply::Changed { path: path.to_string(), file: RemoteFile { size, mtime }, head, tail });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_same_and_changed_files_up_to_the_end_marker() {
        let mut bytes = b"S .claude/projects/p/a.jsonl\nF 5 1700000000 0 5 .claude/projects/p/b c.jsonl\nhello".to_vec();
        bytes.extend_from_slice(b"F 900000 1700000001 3 4 .codex/sessions/2026/11/06/r.jsonl\nh\n\ntail");
        bytes.extend_from_slice(b"R\nL 35065fcf-59fe\nE\n");
        let replies = read_reply(&mut bytes.as_slice()).unwrap();
        assert_eq!(replies[3..], [Reply::Registry, Reply::Running("35065fcf-59fe".into())]);
        assert_eq!(replies[0], Reply::Same(".claude/projects/p/a.jsonl".into()));
        assert_eq!(
            replies[1],
            Reply::Changed {
                path: ".claude/projects/p/b c.jsonl".into(),
                file: RemoteFile { size: 5, mtime: 1_700_000_000 },
                head: Vec::new(),
                tail: b"hello".to_vec(),
            }
        );
        let Reply::Changed { head, tail, .. } = &replies[2] else { panic!("changed") };
        assert_eq!((head.as_slice(), tail.as_slice()), (&b"h\n\n"[..], &b"tail"[..]));
    }

    #[test]
    fn a_checkpoint_comes_whole_up_to_its_own_limit() {
        let size = TAIL_BYTES + 10;
        let mut bytes = format!("F {size} 1 0 {size} .dsh/storages/session_projcache/sessions/a.json\n").into_bytes();
        bytes.extend(std::iter::repeat_n(b' ', usize::try_from(size).unwrap()));
        bytes.extend_from_slice(b"E\n");
        let replies = read_reply(&mut bytes.as_slice()).unwrap();
        assert!(matches!(&replies[0], Reply::Changed { tail, .. } if tail.len() as u64 == size));
        let line = format!("F {size} 1 0 {size} .codex/sessions/r.jsonl\n");
        assert!(read_reply(&mut line.as_bytes()).is_err());
        let line = format!("F {} 1 0 {} .dsh/a.json\nE\n", WHOLE_MAX_BYTES + 1, WHOLE_MAX_BYTES + 1);
        assert!(read_reply(&mut line.as_bytes()).is_err());
    }

    #[test]
    fn the_greeting_says_whether_the_remote_host_has_openssl() {
        assert_eq!(read_greeting(&mut &b"Welcome\nFUYU_READY\n"[..]), Some(true));
        assert_eq!(read_greeting(&mut &b"Welcome\nFUYU_NO_OPENSSL\r\nFUYU_READY\nE\n"[..]), Some(false));
        assert_eq!(read_greeting(&mut &b"Welcome\n"[..]), None);
    }

    #[test]
    fn a_cut_off_reply_is_an_error() {
        assert!(read_reply(&mut &b"S a\n"[..]).is_err());
        assert!(read_reply(&mut &b"F 10 1 0 10 a\nshort"[..]).is_err());
        assert!(read_reply(&mut &b"X\nE\n"[..]).is_err());
        assert!(read_reply(&mut &b"F 1 1 0 99999999999 a\nE\n"[..]).is_err());
        let mut stream = &b"S a\nE\nS b\nE\n"[..];
        assert_eq!(read_reply(&mut stream).unwrap(), [Reply::Same("a".into())]);
        assert_eq!(read_reply(&mut stream).unwrap(), [Reply::Same("b".into())]);
    }

    #[test]
    #[ignore]
    fn a_standing_connection_answers_request_after_request() {
        let Ok(host) = std::env::var("FUYU_SSH_TEST_HOST") else { return };
        let target = SshTarget { destination: host, port: None };
        let started = std::time::Instant::now();
        let app_dir = std::env::temp_dir().join(format!("fuyu-ssh-config-{}", std::process::id()));
        let config = write_island_config(&app_dir, "test", &target, Some(47_839)).unwrap();
        let forward = Forward { port: 47_839, token: "ab12".into() };
        let mut connection = Connection::open(&target, Some(&config), Some(forward)).unwrap();
        let first = connection.fetch(24 * 60, &HashMap::new()).unwrap();
        let opened = started.elapsed();
        let known: HashMap<String, RemoteFile> = first
            .iter()
            .filter_map(|reply| match reply {
                Reply::Changed { path, file, .. } => Some((path.clone(), file.clone())),
                _ => None,
            })
            .collect();
        let started = std::time::Instant::now();
        let second = connection.fetch(24 * 60, &known).unwrap();
        let changed = second.iter().filter(|reply| matches!(reply, Reply::Changed { .. })).count();
        println!("files {}, open+first {opened:?}, second {:?}, changed again {changed}, forward {:?}", known.len(), started.elapsed(), connection.forward_error());
        assert!(changed <= 2, "only files written meanwhile come again");
    }

    #[test]
    fn the_island_config_keeps_the_host_but_not_its_tunnels_and_adds_the_approval_forward() {
        let resolved = "user scg6928\nhostname ln2\nport 22\nproxycommand ssh -o ClearAllForwardings=yes -W %h:%p zcm6-gateway\nremoteforward 127.0.0.1:37897 127.0.0.1:7897\nlocalforward 8000 127.0.0.1:8000\nexitonforwardfailure yes\nrequesttty auto\nproxyjump none\nidentityfile ~/.ssh/id_ed25519\n";
        let config = island_config(resolved, Some(47830));
        assert!(config.contains("Host *\n  user scg6928\n  hostname ln2\n  port 22\n  proxycommand ssh -o ClearAllForwardings=yes -W %h:%p zcm6-gateway\n"));
        assert!(config.contains("  identityfile ~/.ssh/id_ed25519\n"));
        assert!(!config.contains("37897") && !config.contains("8000") && !config.contains("requesttty") && !config.contains("proxyjump"));
        assert!(config.ends_with("  remoteforward 127.0.0.1:0 127.0.0.1:47830\n  exitonforwardfailure no\n  loglevel info\n"));
        assert!(!island_config(resolved, None).contains("remoteforward"));
        let jumped = island_config("hostname b\nproxyjump gw1,me@gw2:2222\n", None);
        assert!(jumped.contains("  proxycommand ssh -o ClearAllForwardings=yes -J gw1 -W %h:%p ssh://me@gw2:2222\n"));
    }

    #[test]
    fn a_request_lists_the_window_and_known_files() {
        let known = HashMap::from([(".claude/projects/p/a.jsonl".to_string(), RemoteFile { size: 7, mtime: 9 })]);
        assert_eq!(request(120, &known, None), "120\n7 9 .claude/projects/p/a.jsonl\nFUYU_KNOWN\n");
        let forward = Forward { port: 47_830, token: "ab12".into() };
        assert_eq!(request(0, &HashMap::new(), Some((43_495, &forward))), "1 43495 47830 ab12\nFUYU_KNOWN\n");
        let said = "Warning: Permanently added 'ln2'\nAllocated port 43495 for remote forward to 127.0.0.1:47830\n";
        assert_eq!(allocated_port(said), Some(43_495));
        assert_eq!(allocated_port("Allocated port x for remote forward\n"), None);
        assert!(!session_script().contains("__"));
    }
}
