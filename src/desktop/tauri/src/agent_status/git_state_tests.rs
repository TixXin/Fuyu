use super::*;
use std::fs;

fn check(status: Option<&str>, conclusion: Option<&str>, state: Option<&str>) -> GhCheck {
    GhCheck { status: status.map(str::to_string), conclusion: conclusion.map(str::to_string), state: state.map(str::to_string) }
}

fn facts(branch: &str, upstream: bool, unpushed: u32, on_default: bool, ahead_of_base: u32) -> GitFacts {
    GitFacts { branch: branch.into(), remote: "origin".into(), upstream, unpushed, on_default, ahead_of_base }
}

fn pr(checks: AgentChecks) -> AgentPullRequest {
    AgentPullRequest { number: 12, url: "https://github.com/o/r/pull/12".into(), draft: false, checks }
}

#[test]
fn checks_roll_up_to_one_state() {
    assert_eq!(summarize(&[]), AgentChecks::None);
    let passed = check(Some("COMPLETED"), Some("SUCCESS"), None);
    let skipped = check(Some("COMPLETED"), Some("SKIPPED"), None);
    let running = check(Some("IN_PROGRESS"), None, None);
    let failed = check(Some("COMPLETED"), Some("FAILURE"), None);
    let context_pending = check(None, None, Some("PENDING"));
    let context_ok = check(None, None, Some("SUCCESS"));
    assert_eq!(summarize(&[passed, skipped, context_ok]), AgentChecks::Passing);
    let passed = check(Some("COMPLETED"), Some("SUCCESS"), None);
    assert_eq!(summarize(&[passed, running]), AgentChecks::Pending);
    let running = check(Some("QUEUED"), None, None);
    assert_eq!(summarize(&[running, failed]), AgentChecks::Failing);
    assert_eq!(summarize(&[context_pending]), AgentChecks::Pending);
    assert_eq!(summarize(&[check(None, None, Some("ERROR"))]), AgentChecks::Failing);
    assert_eq!(summarize(&[check(Some("COMPLETED"), Some("TIMED_OUT"), None)]), AgentChecks::Failing);
}

#[test]
fn reads_gh_pr_view_output() {
    let open = r#"{"isDraft":true,"number":7,"state":"OPEN","statusCheckRollup":[{"__typename":"CheckRun","status":"COMPLETED","conclusion":"SUCCESS","name":"rust"}],"url":"https://github.com/o/r/pull/7"}"#;
    assert_eq!(
        parse_pr(open),
        Some(Some(AgentPullRequest { number: 7, url: "https://github.com/o/r/pull/7".into(), draft: true, checks: AgentChecks::Passing }))
    );
    let no_checks = r#"{"isDraft":false,"number":8,"state":"OPEN","statusCheckRollup":null,"url":"https://github.com/o/r/pull/8"}"#;
    assert_eq!(parse_pr(no_checks).flatten().map(|pr| pr.checks), Some(AgentChecks::None));
    let merged = r#"{"isDraft":false,"number":9,"state":"MERGED","statusCheckRollup":[],"url":"https://github.com/o/r/pull/9"}"#;
    assert_eq!(parse_pr(merged), Some(None));
    assert_eq!(parse_pr("not json"), None);
}

#[test]
fn feature_branch_without_pr_offers_open_pr_and_push_command() {
    let state = assemble(facts("feat/x", false, 3, false, 3), PrLookup::Missing).unwrap();
    assert!(state.can_open_pr);
    assert_eq!(state.push_command.as_deref(), Some("git push -u origin feat/x"));
    assert_eq!(state.unpushed, 3);
    let pushed = assemble(facts("feat/x", true, 0, false, 2), PrLookup::Missing).unwrap();
    assert!(pushed.can_open_pr);
    assert_eq!(pushed.push_command, None);
}

#[test]
fn existing_pr_shows_checks_instead_of_open_pr() {
    let state = assemble(facts("feat/x", true, 1, false, 4), PrLookup::Found(pr(AgentChecks::Failing))).unwrap();
    assert!(!state.can_open_pr);
    assert_eq!(state.pull_request.map(|pr| pr.checks), Some(AgentChecks::Failing));
    assert_eq!(state.unpushed, 1);
}

#[test]
fn default_branch_only_counts_unpushed_commits() {
    let state = assemble(facts("main", true, 2, true, 0), PrLookup::Missing).unwrap();
    assert!(!state.can_open_pr);
    assert!(state.on_default_branch);
    assert_eq!(state.push_command, None);
    assert_eq!(assemble(facts("main", true, 0, true, 0), PrLookup::Missing), None);
}

#[test]
fn nothing_to_show_or_unusable_gh_hides_everything() {
    assert_eq!(assemble(facts("feat/x", true, 0, false, 0), PrLookup::Missing), None);
    assert_eq!(assemble(facts("feat/x", true, 2, false, 2), PrLookup::Unusable), None);
}

#[test]
fn cache_is_fresh_until_the_session_moves_on() {
    assert!(fresh(Duration::from_secs(1), 100, Some(500)));
    assert!(fresh(Duration::from_secs(30), 500, Some(400)));
    assert!(!fresh(Duration::from_secs(30), 400, Some(500)));
    assert!(fresh(Duration::from_secs(30), 400, None));
    assert!(!fresh(Duration::from_secs(61), 400, None));
}

#[test]
fn picks_the_branch_remote_then_origin() {
    assert_eq!(pick_remote(Some("fork".into()), "origin\nfork\n"), Some("fork".into()));
    assert_eq!(pick_remote(Some("gone".into()), "up\norigin\n"), Some("origin".into()));
    assert_eq!(pick_remote(None, "up\n"), Some("up".into()));
    assert_eq!(pick_remote(None, ""), None);
}

const PATIENT: Duration = Duration::from_secs(120);

fn sandbox(name: &str) -> PathBuf {
    let dir = env::temp_dir().join(format!("fuyu-git-state-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn git_in(git: &Path, dir: &Path, global: &Path, args: &[&str]) {
    let mut command = Command::new(git);
    for (key, _) in env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            command.env_remove(key);
        }
    }
    let status = command
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", global)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.com")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.com")
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

#[test]
fn reads_branch_facts_from_a_real_repository() {
    let Some(git) = find_program(&search_dirs(), "git") else { return };
    let root = sandbox("repo");
    let global = root.join("gitconfig");
    fs::write(&global, "").unwrap();
    let path = env::var_os("PATH").unwrap_or_default();
    assert_eq!(read_git(&git, &root, &path, PATIENT), None);

    git_in(&git, &root, &global, &["init", "--bare", "-b", "main", "remote.git"]);
    git_in(&git, &root, &global, &["clone", "remote.git", "work"]);
    let work = root.join("work");
    git_in(&git, &work, &global, &["commit", "--allow-empty", "-m", "one"]);
    git_in(&git, &work, &global, &["push", "-u", "origin", "main"]);
    git_in(&git, &work, &global, &["commit", "--allow-empty", "-m", "local"]);
    assert_eq!(read_git(&git, &work, &path, PATIENT), Some(GitFacts { branch: "main".into(), remote: "origin".into(), upstream: true, unpushed: 1, on_default: true, ahead_of_base: 0 }));

    git_in(&git, &work, &global, &["checkout", "-b", "feat"]);
    git_in(&git, &work, &global, &["commit", "--allow-empty", "-m", "two"]);
    assert_eq!(read_git(&git, &work, &path, PATIENT), Some(GitFacts { branch: "feat".into(), remote: "origin".into(), upstream: false, unpushed: 2, on_default: false, ahead_of_base: 2 }));
    let _ = fs::remove_dir_all(&root);
}
