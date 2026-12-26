mod common;

use agents::book::{Book, MOST, MOST_LOCAL, MOST_PER_PLUGIN};
use agents::rules::Rules;
use common::{CLAUDE, CODEX, NOW, session};
use fuyu_contracts_agents::{Session, Status, agents::Key, jump::Proc};

const DAY: u64 = 86_400_000;

fn rules() -> Rules {
    Rules {
        window_ms: DAY,
        ..Rules::default()
    }
}

fn key(id: &str) -> Key {
    Key {
        agent: "claudeCode".into(),
        id: id.into(),
    }
}

fn claude(id: &str, status: Status, at: u64) -> Session {
    session("claudeCode", id, status, at)
}

fn book() -> Book {
    let mut book = Book::default();
    book.start(NOW);
    book
}

fn listed(book: &Book, rules: &Rules, now: u64) -> Vec<Session> {
    let known = book.known(rules, now).into_iter();
    known.filter(|session| session.listed).collect()
}

fn ids(book: &Book, rules: &Rules) -> Vec<String> {
    listed(book, rules, NOW + 100)
        .into_iter()
        .map(|session| session.id)
        .collect()
}

fn filed(id: &str, folder: &str) -> Session {
    Session {
        folder: folder.into(),
        ..claude(id, Status::Done, NOW)
    }
}

#[test]
fn lists_every_plugin_together_the_most_recent_first() {
    let mut book = book();
    book.put(
        CLAUDE,
        vec![
            claude("a", Status::Working, NOW + 1),
            claude("b", Status::Done, NOW + 3),
        ],
    );
    book.put(CODEX, vec![session("codex", "c", Status::Waiting, NOW + 2)]);
    assert_eq!(ids(&book, &rules()), ["b", "c", "a"]);
}

#[test]
fn a_put_replaces_only_what_that_plugin_gave() {
    let mut book = book();
    book.put(CLAUDE, vec![claude("a", Status::Done, NOW + 1)]);
    book.put(CODEX, vec![session("codex", "c", Status::Done, NOW + 2)]);
    book.put(CLAUDE, vec![claude("b", Status::Done, NOW + 3)]);
    assert_eq!(ids(&book, &rules()), ["b", "c"]);
    book.put(CLAUDE, Vec::new());
    assert_eq!(ids(&book, &rules()), ["c"]);
}

#[test]
fn one_session_told_by_two_plugins_is_listed_once_as_it_was_last_heard_of() {
    let mut book = book();
    book.put(CLAUDE, vec![claude("a", Status::Working, NOW + 5)]);
    book.put("@other/mirror", vec![claude("a", Status::Done, NOW + 1)]);
    let listed = listed(&book, &rules(), NOW + 10);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].status, Status::Working);
}

#[test]
fn an_archived_session_comes_back_only_when_a_new_turn_starts() {
    let mut book = book();
    book.put(CLAUDE, vec![claude("a", Status::Working, NOW + 1)]);
    book.archive(&key("a"));
    for (status, at) in [
        (Status::Working, 2),
        (Status::Waiting, 3),
        (Status::Working, 4),
        (Status::Done, 5),
        (Status::Waiting, 6),
    ] {
        book.put(CLAUDE, vec![claude("a", status, NOW + at)]);
        assert!(ids(&book, &rules()).is_empty(), "came back at {at}");
    }
    book.put(CLAUDE, vec![claude("a", Status::Working, NOW + 7)]);
    assert_eq!(ids(&book, &rules()), ["a"]);
    book.put(CLAUDE, vec![claude("a", Status::Done, NOW + 8)]);
    assert_eq!(ids(&book, &rules()), ["a"]);
}

#[test]
fn an_archive_can_be_undone() {
    let mut book = book();
    book.put(CLAUDE, vec![claude("a", Status::Done, NOW + 1)]);
    book.archive(&key("a"));
    assert!(ids(&book, &rules()).is_empty());
    book.restore(&key("a"));
    assert_eq!(ids(&book, &rules()), ["a"]);
}

#[test]
fn an_archived_session_stays_away_when_its_plugin_leaves_and_returns() {
    let mut book = book();
    book.put(CLAUDE, vec![claude("a", Status::Done, NOW + 1)]);
    book.archive(&key("a"));
    book.put(CLAUDE, Vec::new());
    book.put(CLAUDE, vec![claude("a", Status::Done, NOW + 1)]);
    assert!(ids(&book, &rules()).is_empty());
}

#[test]
fn a_turn_that_ended_stays_unseen_until_looked_at_and_again_after_the_next_one() {
    let mut book = book();
    book.put(CLAUDE, vec![claude("a", Status::Working, NOW + 1)]);
    assert!(!book.is_unseen(&key("a")));
    book.put(CLAUDE, vec![claude("a", Status::Done, NOW + 2)]);
    assert!(book.is_unseen(&key("a")));
    book.see(&key("a"));
    book.put(CLAUDE, vec![claude("a", Status::Done, NOW + 3)]);
    assert!(!book.is_unseen(&key("a")));
    book.put(CLAUDE, vec![claude("a", Status::Working, NOW + 4)]);
    book.put(CLAUDE, vec![claude("a", Status::Done, NOW + 5)]);
    assert!(book.is_unseen(&key("a")));
}

#[test]
fn a_plugin_can_only_mark_the_sessions_it_put_as_seen() {
    let mut book = book();
    book.put(CLAUDE, vec![claude("a", Status::Waiting, NOW + 1)]);
    book.see_from("@someone/else", &key("a"));
    assert!(book.is_unseen(&key("a")));
    book.see_from(CLAUDE, &key("a"));
    assert!(!book.is_unseen(&key("a")));
}

#[test]
fn each_new_question_is_unseen() {
    let mut book = book();
    book.put(CLAUDE, vec![claude("a", Status::Waiting, NOW + 1)]);
    book.see(&key("a"));
    assert!(!book.is_unseen(&key("a")));
    book.put(CLAUDE, vec![claude("a", Status::Waiting, NOW + 2)]);
    assert!(book.is_unseen(&key("a")));
}

#[test]
fn what_finished_before_fuyu_first_started_counts_as_seen_but_a_question_does_not() {
    let mut book = book();
    book.put(
        CLAUDE,
        vec![
            claude("a", Status::Done, NOW - 1),
            claude("b", Status::Waiting, NOW - 1),
            claude("c", Status::Failed, NOW - 1),
        ],
    );
    assert!(!book.is_unseen(&key("a")));
    assert!(book.is_unseen(&key("b")));
    assert!(book.is_unseen(&key("c")));
}

#[test]
fn archives_and_what_was_seen_survive_a_restart() {
    let mut book = book();
    book.put(
        CLAUDE,
        vec![
            claude("a", Status::Done, NOW + 1),
            claude("b", Status::Done, NOW + 2),
        ],
    );
    book.archive(&key("a"));
    book.see(&key("b"));
    let mut back: Book = serde_json::from_str(&serde_json::to_string(&book).unwrap()).unwrap();
    back.start(NOW + 1_000);
    assert_eq!(ids(&back, &rules()), ["b"]);
    assert!(!back.is_unseen(&key("b")));
    back.put(
        CLAUDE,
        vec![
            claude("a", Status::Done, NOW + 1),
            claude("b", Status::Done, NOW + 2),
        ],
    );
    assert_eq!(ids(&back, &rules()), ["b"]);
}

#[test]
fn folders_prompts_agents_and_age_keep_sessions_out() {
    let mut book = book();
    book.put(
        CLAUDE,
        vec![
            filed("same", "E:\\Work\\Scratch"),
            filed("under", "e:/work/scratch/inner/"),
            filed("alike", "E:\\work\\scratch-two"),
            filed("temp", "C:\\Temp\\agent-x9Kd2\\sub"),
            Session {
                title: "Say HELLO to me".into(),
                ..filed("hello", "E:\\a")
            },
            Session {
                updated_ms: NOW - DAY,
                ..filed("old", "E:\\a")
            },
            Session {
                updated_ms: NOW - DAY,
                status: Status::Waiting,
                ..filed("asks", "E:\\a")
            },
        ],
    );
    book.put(CODEX, vec![session("codex", "codex", Status::Done, NOW)]);
    let rules = Rules {
        agents: vec!["codex".into()],
        folders: vec!["e:/work/scratch".into(), "*/agent-*".into()],
        prompts: vec!["say hello".into()],
        window_ms: DAY,
    };
    assert_eq!(ids(&book, &rules), ["alike", "asks"]);
}

#[test]
fn drops_what_cannot_be_kept_and_trims_what_is_too_long() {
    let mut book = book();
    let mut long = claude("a", Status::Done, NOW);
    long.title = "字".repeat(500);
    long.link = format!("claude://{}", "x".repeat(600));
    long.host.processes = (0..40)
        .map(|pid| Proc {
            pid,
            ..Proc::default()
        })
        .collect();
    long.host.env.insert("WT_SESSION".into(), "ok".into());
    long.host.env.insert("SOMETHING_ELSE".into(), "no".into());
    book.put(
        CLAUDE,
        vec![
            long,
            claude("", Status::Done, NOW),
            claude(&"i".repeat(129), Status::Done, NOW),
            session("a/b", "c", Status::Done, NOW),
        ],
    );
    let listed = listed(&book, &rules(), NOW);
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].title.chars().count(), 120);
    assert!(listed[0].link.is_empty());
    assert_eq!(listed[0].host.processes.len(), 16);
    assert_eq!(
        listed[0].host.env.keys().collect::<Vec<_>>(),
        ["WT_SESSION"]
    );
}

#[test]
fn keeps_the_busy_and_the_recent_when_there_are_too_many() {
    let mut book = book();
    let many = |agent: &str| {
        let mut all: Vec<Session> = (0..150)
            .map(|at| session(agent, &format!("done{at}"), Status::Done, NOW + at))
            .collect();
        all.push(session(agent, "asks", Status::Waiting, NOW - 1));
        all
    };
    let kept = |book: &Book| {
        book.merged()
            .into_iter()
            .map(|one| one.session.clone())
            .collect::<Vec<_>>()
    };
    book.put("@a/one", many("one"));
    let all = kept(&book);
    assert_eq!(all.len(), MOST_PER_PLUGIN);
    assert!(all.iter().any(|one| one.id == "asks"));
    assert!(all.iter().all(|one| one.id != "done0"));
    book.put("@a/two", many("two"));
    book.put("@a/three", many("three"));
    let all = kept(&book);
    assert_eq!(all.len(), MOST);
    assert_eq!(all.iter().filter(|one| one.id == "asks").count(), 3);
    assert!(serde_json::to_vec(&book).unwrap().len() < 1024 * 1024);
}

#[test]
fn lists_twelve_local_sessions_with_the_busy_ones_first_and_every_remote_one() {
    let mut book = book();
    let mut all: Vec<Session> = (0..20)
        .map(|at| claude(&format!("done{at}"), Status::Done, NOW + 10 + at))
        .collect();
    all.push(claude("asks", Status::Waiting, NOW + 1));
    all.push(Session {
        stale: true,
        ..claude("stale", Status::Working, NOW + 2)
    });
    all.push(Session {
        ended: true,
        ..claude("gone", Status::Working, NOW + 3)
    });
    all.push(Session {
        remote: true,
        ..claude("far", Status::Done, NOW + 4)
    });
    book.put(CLAUDE, all);
    let listed = ids(&book, &rules());
    assert_eq!(listed.len(), MOST_LOCAL + 1);
    assert_eq!(listed.first().map(String::as_str), Some("done19"));
    assert_eq!(&listed[11..], ["far", "asks"]);
    assert!(
        !listed
            .iter()
            .any(|id| id == "stale" || id == "gone" || id == "done8")
    );
}

#[test]
fn a_told_turn_start_decides_when_an_archived_session_comes_back() {
    let mut book = book();
    let told = |status, turn_ms, at| Session {
        turn_ms,
        ..claude("a", status, at)
    };
    book.put(CLAUDE, vec![told(Status::Working, NOW, NOW + 1)]);
    book.archive(&key("a"));
    book.put(CLAUDE, vec![told(Status::Done, NOW, NOW + 2)]);
    book.put(CLAUDE, vec![told(Status::Working, NOW, NOW + 3)]);
    assert!(ids(&book, &rules()).is_empty());
    book.put(CLAUDE, vec![told(Status::Working, NOW + 4, NOW + 4)]);
    assert_eq!(ids(&book, &rules()), ["a"]);
}

#[test]
fn hidden_words_match_the_last_prompt_too() {
    let mut book = book();
    let asked = |id, prompt: &str| Session {
        last_prompt: prompt.into(),
        ..claude(id, Status::Done, NOW)
    };
    book.put(
        CLAUDE,
        vec![asked("a", "please Say Hello"), asked("b", "fix it")],
    );
    let rules = Rules {
        prompts: vec!["say hello".into()],
        ..rules()
    };
    assert_eq!(ids(&book, &rules), ["b"]);
}

#[test]
fn says_itself_what_is_listed_and_unseen() {
    let mut book = book();
    let claims = |id, at| Session {
        listed: true,
        unseen: true,
        last_prompt: "长".repeat(500),
        ..claude(id, Status::Idle, at)
    };
    book.put(CLAUDE, vec![claims("old", NOW - DAY), claims("new", NOW)]);
    let known = book.known(&rules(), NOW + 1);
    let said: Vec<_> = known
        .iter()
        .map(|one| (one.id.as_str(), one.listed, one.unseen))
        .collect();
    assert_eq!(said, [("new", true, false), ("old", false, false)]);
    assert_eq!(known[0].last_prompt.chars().count(), 200);
}

#[test]
fn every_ai_tool_has_an_icon_of_its_own_in_the_navigation() {
    let icons = [
        include_str!("../../agent-claude/assets/icon.svg"),
        include_str!("../../agent-codex/assets/icon.svg"),
        include_str!("../../agent-copilot/assets/icon.svg"),
        include_str!("../../agent-cursor/assets/icon.svg"),
        include_str!("../../agent-droid/assets/icon.svg"),
        include_str!("../../agent-grok/assets/icon.svg"),
        include_str!("../../agent-kimi/assets/icon.svg"),
        include_str!("../../agent-opencode/assets/icon.svg"),
        include_str!("../../agent-qoder/assets/icon.svg"),
    ];
    let drawn: std::collections::HashSet<String> = icons.iter().map(|icon| icon.split_whitespace().collect()).collect();
    assert_eq!(drawn.len(), icons.len());
}
