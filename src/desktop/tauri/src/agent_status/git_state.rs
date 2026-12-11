use std::collections::HashMap;
use std::env;
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::system::{CommandExt, CREATE_NO_WINDOW};

const CACHE_TTL: Duration = Duration::from_secs(60);
const MIN_GAP: Duration = Duration::from_secs(5);
const GIT_TIMEOUT: Duration = Duration::from_secs(3);
const GH_VIEW_TIMEOUT: Duration = Duration::from_secs(10);
const GH_CREATE_TIMEOUT: Duration = Duration::from_secs(20);
const POLL: Duration = Duration::from_millis(15);
const MAX_COUNT: &str = "--max-count=999";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentGitState {
    branch: String,
    on_default_branch: bool,
    unpushed: u32,
    push_command: Option<String>,
    can_open_pr: bool,
    pull_request: Option<AgentPullRequest>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentPullRequest {
    number: u64,
    url: String,
    draft: bool,
    checks: AgentChecks,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AgentChecks {
    None,
    Pending,
    Passing,
    Failing,
}

#[derive(Debug, PartialEq, Eq)]
struct GitFacts {
    branch: String,
    remote: String,
    upstream: bool,
    unpushed: u32,
    on_default: bool,
    ahead_of_base: u32,
}

#[derive(Debug, PartialEq, Eq)]
enum PrLookup {
    Found(AgentPullRequest),
    Missing,
    Unusable,
}

struct Tools {
    git: PathBuf,
    gh: PathBuf,
    path: OsString,
}

struct Entry {
    at: Instant,
    fetched_ms: u64,
    state: Option<AgentGitState>,
}

static CACHE: Mutex<Option<HashMap<String, Entry>>> = Mutex::new(None);
static QUERY: Mutex<()> = Mutex::new(());

#[tauri::command]
pub async fn get_agent_session_git_state(cwd: String, since: Option<u64>) -> Result<Option<AgentGitState>, String> {
    tauri::async_runtime::spawn_blocking(move || cached_state(&cwd, since))
        .await
        .map_err(|error| format!("Failed to join the session git task: {error}"))
}

#[tauri::command]
pub async fn open_agent_session_pr(cwd: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || open_pr(&cwd))
        .await
        .map_err(|error| format!("Failed to join the open PR task: {error}"))?
}

fn cached_state(cwd: &str, since: Option<u64>) -> Option<AgentGitState> {
    if let Some(state) = cache_hit(cwd, since) {
        return state;
    }
    let _turn = QUERY.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(state) = cache_hit(cwd, since) {
        return state;
    }
    let state = read_state(Path::new(cwd));
    let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    let map = cache.get_or_insert_with(HashMap::new);
    map.retain(|_, entry| entry.at.elapsed() < CACHE_TTL);
    map.insert(cwd.to_string(), Entry { at: Instant::now(), fetched_ms: now_ms(), state: state.clone() });
    state
}

fn cache_hit(cwd: &str, since: Option<u64>) -> Option<Option<AgentGitState>> {
    let cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    let entry = cache.as_ref()?.get(cwd)?;
    fresh(entry.at.elapsed(), entry.fetched_ms, since).then(|| entry.state.clone())
}

fn fresh(age: Duration, fetched_ms: u64, since: Option<u64>) -> bool {
    age < MIN_GAP || (age < CACHE_TTL && since.is_none_or(|since| fetched_ms >= since))
}

fn forget(cwd: &str) {
    let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(map) = cache.as_mut() {
        map.remove(cwd);
    }
}

fn now_ms() -> u64 {
    u64::try_from(chrono::Utc::now().timestamp_millis()).unwrap_or(0)
}

fn read_state(cwd: &Path) -> Option<AgentGitState> {
    if !cwd.is_dir() {
        return None;
    }
    let tools = tools()?;
    let facts = read_git(&tools.git, cwd, &tools.path, GIT_TIMEOUT)?;
    let lookup = if facts.upstream && !facts.on_default { view_pr(&tools, cwd) } else { PrLookup::Missing };
    assemble(facts, lookup)
}

fn assemble(facts: GitFacts, lookup: PrLookup) -> Option<AgentGitState> {
    let pull_request = match lookup {
        PrLookup::Found(pr) => Some(pr),
        PrLookup::Missing => None,
        PrLookup::Unusable => return None,
    };
    let can_open_pr = pull_request.is_none() && !facts.on_default && facts.ahead_of_base > 0;
    if pull_request.is_none() && !can_open_pr && facts.unpushed == 0 {
        return None;
    }
    let needs_push = facts.unpushed > 0 || !facts.upstream;
    let push_command = (can_open_pr && needs_push).then(|| format!("git push -u {} {}", facts.remote, facts.branch));
    Some(AgentGitState {
        branch: facts.branch,
        on_default_branch: facts.on_default,
        unpushed: facts.unpushed,
        push_command,
        can_open_pr,
        pull_request,
    })
}

fn read_git(git: &Path, cwd: &Path, path: &OsString, timeout: Duration) -> Option<GitFacts> {
    let run = |args: &[&str]| run_git(git, cwd, path, args, timeout);
    let branch = run(&["rev-parse", "--abbrev-ref", "HEAD"])?;
    if branch.is_empty() || branch == "HEAD" {
        return None;
    }
    let remote = pick_remote(run(&["config", "--get", &format!("branch.{branch}.remote")]), &run(&["remote"])?)?;
    let upstream = run(&["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{upstream}"]).is_some();
    let unpushed = if upstream {
        count(run(&["rev-list", "--count", MAX_COUNT, "@{upstream}..HEAD"]))
    } else {
        count(run(&["rev-list", "--count", MAX_COUNT, "HEAD", "--not", &format!("--remotes={remote}")]))
    };
    let default = default_branch(&remote, |args| run(args));
    let on_default = match &default {
        Some(default) => *default == branch,
        None => branch == "main" || branch == "master",
    };
    let ahead_of_base = match (&default, on_default) {
        (_, true) => 0,
        (Some(default), false) => count(run(&["rev-list", "--count", MAX_COUNT, &format!("{remote}/{default}..HEAD")])),
        (None, false) => unpushed,
    };
    Some(GitFacts { branch, remote, upstream, unpushed, on_default, ahead_of_base })
}

fn pick_remote(configured: Option<String>, listed: &str) -> Option<String> {
    let remotes: Vec<&str> = listed.lines().map(str::trim).filter(|name| !name.is_empty()).collect();
    if let Some(name) = configured.filter(|name| remotes.contains(&name.as_str())) {
        return Some(name);
    }
    remotes.iter().find(|name| **name == "origin").or_else(|| remotes.first()).map(|name| (*name).to_string())
}

fn default_branch(remote: &str, run: impl Fn(&[&str]) -> Option<String>) -> Option<String> {
    let prefix = format!("{remote}/");
    if let Some(head) = run(&["symbolic-ref", "--short", &format!("refs/remotes/{remote}/HEAD")]) {
        if let Some(name) = head.strip_prefix(&prefix).filter(|name| !name.is_empty()) {
            return Some(name.to_string());
        }
    }
    ["main", "master"]
        .into_iter()
        .find(|name| run(&["rev-parse", "--verify", "--quiet", &format!("refs/remotes/{remote}/{name}")]).is_some())
        .map(str::to_string)
}

fn count(output: Option<String>) -> u32 {
    output.and_then(|text| text.trim().parse().ok()).unwrap_or(0)
}

fn view_pr(tools: &Tools, cwd: &Path) -> PrLookup {
    let mut command = base_command(&tools.gh, cwd, &tools.path);
    command.args(["pr", "view", "--json", "number,url,state,isDraft,statusCheckRollup"]);
    match run(command, GH_VIEW_TIMEOUT) {
        Some(output) if output.success => parse_pr(&output.stdout).map_or(PrLookup::Unusable, |pr| pr.map_or(PrLookup::Missing, PrLookup::Found)),
        Some(output) if output.stderr.to_ascii_lowercase().contains("no pull requests found") => PrLookup::Missing,
        _ => PrLookup::Unusable,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct GhPr {
    number: u64,
    url: String,
    state: String,
    #[serde(default)]
    is_draft: bool,
    #[serde(default)]
    status_check_rollup: Option<Vec<GhCheck>>,
}

#[derive(Deserialize)]
struct GhCheck {
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    conclusion: Option<String>,
    #[serde(default)]
    state: Option<String>,
}

fn parse_pr(stdout: &str) -> Option<Option<AgentPullRequest>> {
    let pr: GhPr = serde_json::from_str(stdout.trim()).ok()?;
    if !pr.state.eq_ignore_ascii_case("open") {
        return Some(None);
    }
    let checks = summarize(pr.status_check_rollup.as_deref().unwrap_or_default());
    Some(Some(AgentPullRequest { number: pr.number, url: pr.url, draft: pr.is_draft, checks }))
}

fn summarize(checks: &[GhCheck]) -> AgentChecks {
    let mut pending = false;
    for check in checks {
        match check_outcome(check) {
            AgentChecks::Failing => return AgentChecks::Failing,
            AgentChecks::Pending => pending = true,
            _ => {}
        }
    }
    if pending {
        AgentChecks::Pending
    } else if checks.is_empty() {
        AgentChecks::None
    } else {
        AgentChecks::Passing
    }
}

fn check_outcome(check: &GhCheck) -> AgentChecks {
    let upper = |value: &Option<String>| value.as_deref().unwrap_or_default().to_ascii_uppercase();
    if check.state.is_some() {
        return match upper(&check.state).as_str() {
            "SUCCESS" => AgentChecks::Passing,
            "FAILURE" | "ERROR" => AgentChecks::Failing,
            _ => AgentChecks::Pending,
        };
    }
    if upper(&check.status) != "COMPLETED" {
        return AgentChecks::Pending;
    }
    match upper(&check.conclusion).as_str() {
        "SUCCESS" | "NEUTRAL" | "SKIPPED" => AgentChecks::Passing,
        _ => AgentChecks::Failing,
    }
}

fn open_pr(cwd: &str) -> Result<(), String> {
    let dir = Path::new(cwd);
    let tools = tools().ok_or_else(|| "GitHub CLI (gh) was not found".to_string())?;
    let mut command = base_command(&tools.gh, dir, &tools.path);
    command.args(["pr", "create", "--web"]);
    let output = run(command, GH_CREATE_TIMEOUT).ok_or_else(|| "gh pr create --web did not finish".to_string())?;
    forget(cwd);
    if output.success {
        Ok(())
    } else {
        Err(format!("gh pr create --web failed: {}", output.stderr.trim()))
    }
}

fn run_git(git: &Path, cwd: &Path, path: &OsString, args: &[&str], timeout: Duration) -> Option<String> {
    let mut command = base_command(git, cwd, path);
    command.args(args);
    let output = run(command, timeout)?;
    output.success.then(|| output.stdout.trim().to_string())
}

fn base_command(program: &Path, cwd: &Path, path: &OsString) -> Command {
    let mut command = Command::new(program);
    for (key, _) in env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            command.env_remove(key);
        }
    }
    command
        .current_dir(cwd)
        .env("PATH", path)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW);
    command
}

struct Output {
    success: bool,
    stdout: String,
    stderr: String,
}

fn run(mut command: Command, timeout: Duration) -> Option<Output> {
    let mut child = command.spawn().ok()?;
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < timeout => thread::sleep(POLL),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    Some(Output {
        success: status.success(),
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}

fn drain(pipe: Option<impl Read + Send + 'static>) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

fn tools() -> Option<Tools> {
    let dirs = search_dirs();
    let git = find_program(&dirs, "git")?;
    let gh = find_program(&dirs, "gh")?;
    let mut path_dirs: Vec<PathBuf> = env::var_os("PATH").map(|value| env::split_paths(&value).collect()).unwrap_or_default();
    for dir in [git.parent(), gh.parent()].into_iter().flatten() {
        if !path_dirs.iter().any(|known| known == dir) {
            path_dirs.push(dir.to_path_buf());
        }
    }
    let path = env::join_paths(&path_dirs).unwrap_or_else(|_| env::var_os("PATH").unwrap_or_default());
    Some(Tools { git, gh, path })
}

fn search_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = env::var_os("PATH").map(|value| env::split_paths(&value).collect()).unwrap_or_default();
    dirs.extend(fallback_dirs());
    dirs
}

#[cfg(windows)]
fn fallback_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for var in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
        if let Some(root) = env::var_os(var).map(PathBuf::from) {
            dirs.push(root.join("Git").join("cmd"));
            dirs.push(root.join("GitHub CLI"));
        }
    }
    if let Some(local) = env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        dirs.push(local.join("Programs").join("Git").join("cmd"));
        dirs.push(local.join("Programs").join("GitHub CLI"));
    }
    if let Some(profile) = env::var_os("USERPROFILE").map(PathBuf::from) {
        dirs.push(profile.join("scoop").join("shims"));
    }
    dirs
}

#[cfg(not(windows))]
fn fallback_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![PathBuf::from("/opt/homebrew/bin"), PathBuf::from("/usr/local/bin"), PathBuf::from("/usr/bin")];
    if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
        dirs.push(home.join(".local").join("bin"));
    }
    dirs
}

fn find_program(dirs: &[PathBuf], name: &str) -> Option<PathBuf> {
    let file = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    dirs.iter().map(|dir| dir.join(&file)).find(|path| path.is_file() && usable(path))
}

#[cfg(target_os = "macos")]
fn usable(path: &Path) -> bool {
    path != Path::new("/usr/bin/git") || Path::new("/Library/Developer/CommandLineTools/usr/bin/git").is_file() || Path::new("/Applications/Xcode.app").is_dir()
}

#[cfg(not(target_os = "macos"))]
fn usable(_path: &Path) -> bool {
    true
}

#[cfg(test)]
#[path = "git_state_tests.rs"]
mod tests;
