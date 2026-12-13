use super::super::detect::tests::session;
use super::*;

#[test]
fn a_toast_names_the_agent_and_the_session_in_both_languages() {
    let mut asking = session("a", "waiting");
    let toast_of = |session: &AgentSessionSummary, waited, locale| {
        let toast = toast(AlertKind::Waiting, session, waited, locale);
        (toast.title, toast.detail)
    };
    assert_eq!(toast_of(&asking, None, Locale::Chinese), ("Claude Code 在等你确认或回答".into(), Some("a".into())));
    assert_eq!(toast_of(&asking, Some(125_000), Locale::Chinese).0, "Claude Code 还在等你，已经 2 分钟");
    assert_eq!(toast_of(&asking, Some(30_000), Locale::English).0, "Claude Code is still waiting for you");
    asking.title = None;
    asking.cwd = Some("/repo/fuyu".into());
    assert_eq!(toast_of(&asking, None, Locale::English), ("Claude Code is waiting for your approval or answer".into(), Some("fuyu".into())));

    let reminder = toast(AlertKind::Failed, &asking, None, Locale::English);
    assert!(reminder.drawn_by_island(), "the island draws its own card");
    assert_eq!(key_of_reminder(&reminder.id), Some("claudeCode:a"));
    assert_eq!(key_of_reminder("agent-quota:claude"), None);
}

#[test]
fn the_project_name_comes_from_the_folder_even_for_lanes_and_worktrees() {
    let project = |cwd: &str| project_of(Some(cwd));
    assert_eq!(project("/Users/me/fuyu/").as_deref(), Some("fuyu"));
    assert_eq!(project("E:\\Projects\\fuyu").as_deref(), Some("fuyu"));
    assert_eq!(project("/w/fuyu-lanes/3").as_deref(), Some("fuyu"));
    assert_eq!(project("/w/fuyu-lane-12").as_deref(), Some("fuyu"));
    assert_eq!(project("/w/fuyu/.claude/worktrees/brave-fox").as_deref(), Some("fuyu"));
    assert_eq!(project("/"), None);
    assert_eq!(project_of(None), None);
}
