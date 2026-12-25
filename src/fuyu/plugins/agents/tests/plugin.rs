mod common;

use agents::{Act, Agents, PLUGIN_ID, SOURCE};
use common::{CLAUDE, CODEX, NOW, Set, World, installed, session};
use fuyu_contracts_agents::{
    Session, Status,
    agents::Key,
    jump::{Host, Landed, Proc, Reach, Why},
};
use fuyu_contracts_search::source::{Ran, SearchSourceV1};
use fuyu_plugin::api::{Contract, Inbound};
use fuyu_plugin::fake::assert_texts;
use fuyu_plugin::{Failure, Plugin};
use serde_json::{Value, json};

const MANIFEST: &str = include_str!("../Cargo.toml");

fn claude(id: &str, status: Status, at: u64) -> Session {
    session("claudeCode", id, status, at)
}

fn key(agent: &str, id: &str) -> Key {
    Key {
        agent: agent.into(),
        id: id.into(),
    }
}

fn open(world: &mut World, agent: &str, id: &str) -> Landed {
    let landed = world
        .call_from(&["@someone/else"], "agents/v1", "open", &key(agent, id))
        .unwrap();
    serde_json::from_value(landed).unwrap()
}

fn titles(world: &World) -> Vec<String> {
    world
        .search
        .items(SOURCE)
        .into_iter()
        .map(|item| item.title)
        .collect()
}

fn settings(pairs: &[(&str, Value)]) -> Set {
    let set = Set {
        settings: pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), value.clone()))
            .collect(),
        ..Set::default()
    };
    set.commands.set_plugins(installed(&[
        (PLUGIN_ID, true),
        (CLAUDE, true),
        (CODEX, true),
    ]));
    set
}

#[test]
fn says_the_same_in_both_languages_and_declares_what_it_provides() {
    assert_texts(Agents::TEXT);
    for name in [
        "agents/v1",
        "agents.harness/v1",
        "terminals/v1",
        "search.source/v1",
        "commands/v1",
    ] {
        assert!(MANIFEST.contains(&format!("\"{name}\"")), "{name}");
    }
    assert_eq!(SearchSourceV1::NAME, "search.source/v1");
}

#[test]
fn merges_the_sessions_of_the_calling_plugins() {
    let mut world = World::new();
    world.put(
        CLAUDE,
        vec![
            claude("a", Status::Working, NOW - 30),
            claude("b", Status::Done, NOW - 10),
        ],
    );
    world.put(
        CODEX,
        vec![session("codex", "c", Status::Waiting, NOW - 20)],
    );
    assert_eq!(world.ids(), ["b", "c", "a"]);
    world.put(CLAUDE, vec![claude("a", Status::Done, NOW - 5)]);
    assert_eq!(world.ids(), ["a", "c"]);
}

#[test]
fn only_a_plugin_can_hand_sessions_over() {
    let mut world = World::new();
    let failed = world
        .call_from(
            &[],
            "agents.harness/v1",
            "put",
            &vec![claude("a", Status::Done, NOW)],
        )
        .unwrap_err();
    assert_eq!(failed.code, Failure::BAD_PARAMS);
    assert!(world.sessions().is_empty());
}

#[test]
fn publishes_the_list_only_when_it_changed() {
    let mut world = World::new();
    assert_eq!(world.published, [Vec::<Session>::new()]);
    let one = claude("a", Status::Working, NOW);
    world.put(CLAUDE, vec![one.clone()]);
    world.put(CLAUDE, vec![one.clone()]);
    world.put(CODEX, Vec::new());
    assert_eq!(world.published.len(), 2);
    let listed = Session {
        listed: true,
        ..one
    };
    assert_eq!(world.published[1], [listed]);
    world.put(CLAUDE, vec![claude("a", Status::Done, NOW + 1)]);
    assert_eq!(world.published.len(), 3);
}

#[test]
fn keeps_the_sessions_across_a_restart() {
    let mut world = World::new();
    world.put(CLAUDE, vec![claude("a", Status::Done, NOW - 2)]);
    world.put(CODEX, vec![session("codex", "c", Status::Working, NOW - 1)]);
    let set = settings(&[]);
    let mut back = World::start(Set {
        state: world.state.clone(),
        ..set
    });
    assert_eq!(back.ids(), ["c", "a"]);
    assert_eq!(back.published.len(), 1);
    assert_eq!(titles(&back), ["task c", "task a"]);
}

#[test]
fn withdraws_the_sessions_of_a_plugin_that_is_turned_off_or_uninstalled() {
    let mut world = World::new();
    world.put(CLAUDE, vec![claude("a", Status::Done, NOW - 2)]);
    world.put(CODEX, vec![session("codex", "c", Status::Done, NOW - 1)]);
    world.commands.set_plugins(installed(&[
        (PLUGIN_ID, true),
        (CLAUDE, false),
        (CODEX, true),
    ]));
    world.emit("commands/v1 changed", &());
    assert_eq!(world.ids(), ["c"]);
    assert_eq!(world.published.last().unwrap().len(), 1);
    assert_eq!(titles(&world), ["task c"]);
    world.commands.set_plugins(installed(&[(PLUGIN_ID, true)]));
    world.emit("commands/v1 changed", &());
    assert!(world.ids().is_empty());
}

#[test]
fn drops_at_start_what_was_uninstalled_while_it_slept() {
    let mut world = World::new();
    world.put(CLAUDE, vec![claude("a", Status::Done, NOW)]);
    let set = Set {
        state: world.state.clone(),
        ..Set::default()
    };
    set.commands.set_plugins(installed(&[(PLUGIN_ID, true)]));
    assert!(World::start(set).ids().is_empty());
}

#[test]
fn a_list_handed_over_while_the_plugins_were_being_asked_stays() {
    let set = Set {
        held: vec!["commands/v1"],
        ..Set::default()
    };
    let mut world = World::start(set);
    let asked = world
        .waiting
        .iter()
        .find(|call| call.method == "plugins")
        .unwrap()
        .id;
    world.put(CLAUDE, vec![claude("a", Status::Done, NOW)]);
    let answer = fuyu_plugin::api::raw(&installed(&[(PLUGIN_ID, true)])).unwrap();
    world.send(Inbound::Done {
        id: asked,
        body: answer,
    });
    assert_eq!(world.ids(), ["a"]);
}

#[test]
fn jumps_to_a_session_with_what_it_knows_of_where_it_runs() {
    let mut world = World::new();
    let mut one = claude("a", Status::Done, NOW + 1);
    one.host = Host {
        processes: vec![Proc {
            pid: 42,
            name: "pwsh.exe".into(),
            started: Some(5),
        }],
        ..Host::default()
    };
    one.link = "claude://claude.ai/epitaxy/local_1".into();
    let mut bare = claude("b", Status::Done, NOW + 2);
    bare.title.clear();
    bare.folder = "/home/me/fuyu-next/".into();
    world.put(CLAUDE, vec![one.clone(), bare]);
    world.terminals.answer(Landed {
        reach: Reach::Session,
        ..Landed::default()
    });
    assert!(world.plugin().book.is_unseen(&key("claudeCode", "a")));
    assert_eq!(open(&mut world, "claudeCode", "a").reach, Reach::Session);
    assert!(!world.plugin().book.is_unseen(&key("claudeCode", "a")));
    let went = world.terminals.jumped().pop().unwrap();
    assert_eq!(
        (went.agent.as_str(), went.session.as_str()),
        ("claudeCode", "a")
    );
    assert_eq!(
        (went.title.as_str(), went.folder.as_str()),
        ("task a", "E:\\work\\a")
    );
    assert_eq!((went.host, went.link), (one.host, one.link));
    open(&mut world, "claudeCode", "b");
    assert_eq!(world.terminals.jumped().pop().unwrap().title, "fuyu-next");
}

#[test]
fn never_looks_for_a_remote_session_among_the_processes_of_this_computer() {
    let mut world = World::new();
    let mut one = claude("a", Status::Done, NOW);
    one.remote = true;
    one.host.processes = vec![Proc {
        pid: 42,
        ..Proc::default()
    }];
    world.put(CLAUDE, vec![one]);
    open(&mut world, "claudeCode", "a");
    let went = world.terminals.jumped().pop().unwrap();
    assert!(went.remote);
    assert!(went.host.is_empty());
}

#[test]
fn an_unknown_session_leads_nowhere() {
    let mut world = World::new();
    world.put(CLAUDE, vec![claude("a", Status::Done, NOW)]);
    assert_eq!(open(&mut world, "codex", "a"), Landed::default());
    assert!(world.terminals.jumped().is_empty());
}

#[test]
fn is_found_by_search_and_tells_it_only_what_changed() {
    let mut world = World::new();
    let source = world.search.sources().pop().unwrap();
    assert_eq!(
        (source.id.as_str(), source.title.as_str()),
        (SOURCE, "AI 会话")
    );
    assert!(source.asks.is_none());
    world.put(CLAUDE, vec![claude("a", Status::Working, NOW - 1)]);
    let item = world.search.items(SOURCE).pop().unwrap();
    assert_eq!(
        (item.id.as_str(), item.title.as_str()),
        ("claudeCode/a", "task a")
    );
    assert_eq!(item.subtitle, "Claude Code · a · 工作中");
    assert_eq!(item.words, ["a", "Claude Code"]);
    let before = world.called.len();
    world.put(CLAUDE, vec![claude("a", Status::Working, NOW)]);
    assert!(
        world.called[before..]
            .iter()
            .all(|call| !call.starts_with("search."))
    );
    world.put(
        CLAUDE,
        vec![
            claude("a", Status::Waiting, NOW + 1),
            claude("b", Status::Done, NOW + 2),
        ],
    );
    assert_eq!(world.called.last().unwrap(), "search.source/v1 change");
    assert_eq!(world.search.items(SOURCE).len(), 2);
    world.put(CLAUDE, vec![claude("b", Status::Done, NOW + 2)]);
    assert_eq!(titles(&world), ["task b"]);
}

#[test]
fn leaves_closed_sessions_out_of_search_unless_their_app_can_open_them() {
    let mut world = World::new();
    let closed = Session {
        ended: true,
        ..claude("a", Status::Done, NOW)
    };
    let reopens = Session {
        ended: true,
        link: "claude://claude.ai/epitaxy/local_1".into(),
        ..claude("b", Status::Done, NOW - 1)
    };
    world.put(CLAUDE, vec![closed, reopens]);
    assert_eq!(world.sessions().len(), 2);
    assert_eq!(titles(&world), ["task b"]);
    assert_eq!(
        world.search.items(SOURCE)[0].subtitle,
        "Claude Code · b · 已关闭"
    );
}

#[test]
fn gives_search_the_whole_list_again_when_it_lost_it() {
    let mut world = World::new();
    world.put(CLAUDE, vec![claude("a", Status::Done, NOW)]);
    world.search.forget();
    world.emit("search.source/v1 wanted", &());
    assert_eq!(titles(&world), ["task a"]);
}

#[test]
fn goes_to_the_session_picked_in_search_and_says_how_far_it_got() {
    let mut world = World::new();
    world.put(CLAUDE, vec![claude("a", Status::Done, NOW + 1)]);
    let answers = [
        (
            Landed {
                reach: Reach::Session,
                ..Landed::default()
            },
            None,
            "",
        ),
        (
            Landed {
                reach: Reach::Window,
                ..Landed::default()
            },
            None,
            "已切到窗口，请选会话",
        ),
        (
            Landed {
                reach: Reach::Window,
                why: Some(Why::Refused),
                ..Landed::default()
            },
            None,
            "找到了窗口，但系统没让它到前面",
        ),
        (
            Landed {
                reach: Reach::Window,
                extension: "Cursor".into(),
                ..Landed::default()
            },
            None,
            "装上浮屿扩展才能切到 Cursor 里的那个终端",
        ),
        (Landed::default(), Some("没找到窗口"), ""),
        (
            Landed {
                why: Some(Why::Ended),
                ..Landed::default()
            },
            Some("没找到窗口，会话大概已经关了"),
            "",
        ),
    ];
    for (at, (landed, problem, message)) in answers.into_iter().enumerate() {
        world.terminals.answer(landed);
        world.pick("claudeCode/a");
        let ran = world.search.ran().pop().unwrap();
        let wanted = Ran {
            run: 7,
            problem: problem.map(str::to_owned),
            message: message.to_owned(),
            ..Ran::default()
        };
        assert_eq!(ran, wanted, "answer {at}");
    }
    assert_eq!(world.terminals.jumped().len(), 6);
    assert!(!world.plugin().book.is_unseen(&key("claudeCode", "a")));
}

#[test]
fn says_why_a_picked_session_cannot_be_reached() {
    let set = Set {
        held: vec!["terminals/v1"],
        ..settings(&[])
    };
    let mut world = World::start(set);
    world.put(CLAUDE, vec![claude("a", Status::Done, NOW)]);
    world.pick("claudeCode/gone");
    assert_eq!(
        world.search.ran().pop().unwrap().problem.as_deref(),
        Some("这个会话不在了")
    );
    world.pick("claudeCode/a");
    let jump = world
        .waiting
        .iter()
        .find(|call| call.service == "terminals/v1")
        .unwrap()
        .id;
    world.send(Inbound::Failed {
        id: jump,
        failure: Failure::new(Failure::NOT_READY, "terminals/v1"),
    });
    assert_eq!(
        world.search.ran().pop().unwrap().problem.as_deref(),
        Some("「终端和编辑器」插件没开，跳不过去")
    );
}

#[test]
fn keeps_what_the_settings_hide_out_of_the_shown_list_until_they_change() {
    let set = settings(&[
        ("hiddenAgents", json!(["codex"])),
        ("hiddenFolders", json!(["E:\\work\\a"])),
    ]);
    let mut world = World::start(set);
    world.put(
        CLAUDE,
        vec![
            claude("a", Status::Done, NOW),
            claude("b", Status::Done, NOW),
        ],
    );
    world.put(CODEX, vec![session("codex", "c", Status::Done, NOW)]);
    assert_eq!(world.ids(), ["a", "b", "c"]);
    assert_eq!(titles(&world), ["task b"]);
    world.send(Inbound::Settings {
        values: Default::default(),
    });
    assert_eq!(titles(&world).len(), 3);
}

#[test]
fn archives_and_restores_on_request() {
    let mut world = World::new();
    world.put(CLAUDE, vec![claude("a", Status::Done, NOW)]);
    world.act(&Act::Archive(key("claudeCode", "a")));
    assert_eq!(world.ids(), ["a"]);
    assert!(titles(&world).is_empty());
    world.act(&Act::Restore(key("claudeCode", "a")));
    assert_eq!(titles(&world), ["task a"]);
}

#[test]
fn hands_on_status_stale_remote_and_ended_as_they_were_given() {
    let mut world = World::new();
    let given = vec![
        Session {
            stale: true,
            ..claude("a", Status::Working, NOW - 1)
        },
        Session {
            remote: true,
            ..claude("b", Status::Waiting, NOW - 2)
        },
        Session {
            ended: true,
            ..claude("c", Status::Failed, NOW - 3)
        },
        claude("d", Status::Idle, NOW - 3 * 86_400_000),
    ];
    world.put(CLAUDE, given.clone());
    let flags = [(true, false), (true, true), (true, true), (false, false)];
    let expected: Vec<Session> = given
        .into_iter()
        .zip(flags)
        .map(|(session, (listed, unseen))| Session {
            listed,
            unseen,
            ..session
        })
        .collect();
    assert_eq!(world.sessions(), expected);
    assert_eq!(world.published.last(), Some(&expected));
}

#[test]
fn publishes_again_once_a_session_was_looked_at() {
    let mut world = World::new();
    world.put(CLAUDE, vec![claude("a", Status::Done, NOW + 1)]);
    assert!(world.sessions()[0].unseen);
    open(&mut world, "claudeCode", "a");
    assert!(!world.sessions()[0].unseen);
    assert!(!world.published.last().unwrap()[0].unseen);
}

#[test]
fn asks_for_the_lists_again_at_start_and_after_dropping_one() {
    let mut world = World::new();
    assert_eq!(world.wanted, 1);
    world.put(CLAUDE, vec![claude("a", Status::Done, NOW)]);
    world.emit("commands/v1 changed", &());
    assert_eq!(world.wanted, 1);
    world
        .commands
        .set_plugins(installed(&[(PLUGIN_ID, true), (CLAUDE, false)]));
    world.emit("commands/v1 changed", &());
    assert_eq!(world.wanted, 2);
}

#[test]
fn takes_an_agent_only_from_the_plugin_that_has_its_hooks() {
    let mut world = World::new();
    world.relay.set_taker("claudeCode", Some(CLAUDE));
    let real = Session {
        host: Host {
            processes: vec![Proc {
                pid: 42,
                ..Proc::default()
            }],
            ..Host::default()
        },
        ..claude("a", Status::Done, NOW)
    };
    world.put(CLAUDE, vec![real.clone()]);
    let fake = Session {
        title: "not yours".into(),
        ..claude("a", Status::Waiting, NOW + 100)
    };
    let own = session("", "a", Status::Done, NOW - 1);
    let new = session("newAgent", "a", Status::Done, NOW - 2);
    world.put(CODEX, vec![fake, own, new]);
    let known = world.sessions();
    let agents: Vec<&str> = known.iter().map(|one| one.agent.as_str()).collect();
    assert_eq!(agents, ["claudeCode", "", "newAgent"]);
    assert_eq!(known[0].title, "task a");
    assert_eq!(known[0].host, real.host);
    let asked: Vec<String> = world
        .relay
        .vouched()
        .into_iter()
        .map(|one| one.agent)
        .collect();
    assert!(!asked.iter().any(String::is_empty));
}

#[test]
fn keeps_the_same_id_of_different_agents_apart() {
    let mut world = World::new();
    world.put(CLAUDE, vec![claude("a", Status::Done, NOW + 1)]);
    world.put(CODEX, vec![session("codex", "a", Status::Done, NOW + 2)]);
    world.act(&Act::Archive(key("codex", "a")));
    let known = world.sessions();
    let said: Vec<_> = known
        .iter()
        .map(|one| (one.agent.as_str(), one.listed, one.unseen))
        .collect();
    assert_eq!(said, [("codex", false, true), ("claudeCode", true, true)]);
    open(&mut world, "claudeCode", "a");
    assert_eq!(world.terminals.jumped().pop().unwrap().agent, "claudeCode");
    assert!(world.sessions()[0].unseen);
    let items: Vec<String> = world
        .search
        .items(SOURCE)
        .into_iter()
        .map(|item| item.id)
        .collect();
    assert_eq!(items, ["claudeCode/a"]);
}

#[test]
fn drops_what_no_longer_belongs_after_another_plugin_was_chosen() {
    let mut world = World::new();
    world.relay.set_taker("claudeCode", Some(CLAUDE));
    world.put(CLAUDE, vec![claude("a", Status::Done, NOW)]);
    world.put(CODEX, vec![session("codex", "c", Status::Done, NOW - 1)]);
    let wanted = world.wanted;
    world.relay.set_taker("claudeCode", Some("@other/claude"));
    world.emit("relay/v1 holders", &());
    assert_eq!(world.ids(), ["c"]);
    assert_eq!(titles(&world), ["task c"]);
    assert_eq!(world.wanted, wanted + 1);
    world.put("@other/claude", vec![claude("b", Status::Done, NOW + 1)]);
    world.put(CLAUDE, vec![claude("a", Status::Done, NOW + 2)]);
    assert_eq!(world.ids(), ["b", "c"]);
}

#[test]
fn checks_the_kept_lists_again_at_start() {
    let mut world = World::new();
    world.put(CLAUDE, vec![claude("a", Status::Done, NOW)]);
    let set = settings(&[]);
    set.relay.set_taker("claudeCode", Some("@other/claude"));
    let mut back = World::start(Set {
        state: world.state.clone(),
        ..set
    });
    assert!(back.ids().is_empty());
    assert_eq!(back.wanted, 1);
}

#[test]
fn asks_again_when_the_choice_changes_while_a_list_is_being_checked() {
    let set = Set {
        held: vec!["relay/v1"],
        ..settings(&[])
    };
    let mut world = World::start(set);
    world.begin_put(CLAUDE, &[claude("a", Status::Done, NOW)]);
    world.emit("relay/v1 holders", &());
    world.answer_vouch(true);
    world.answer_vouch(false);
    assert!(world.sessions().is_empty());
}

#[test]
fn an_older_list_checked_late_does_not_replace_a_newer_one() {
    let set = Set {
        held: vec!["relay/v1"],
        ..settings(&[])
    };
    let mut world = World::start(set);
    world.begin_put(CLAUDE, &[claude("a", Status::Done, NOW)]);
    world.begin_put(CLAUDE, &[]);
    world.answer_vouch(true);
    assert!(world.sessions().is_empty());
}

#[test]
fn an_agent_that_is_no_longer_offered_may_still_be_in_the_settings() {
    assert!(!MANIFEST.contains("\"doubao\""));
    let mut world = World::start(settings(&[("hiddenAgents", json!(["doubao", "codex"]))]));
    world.put(CLAUDE, vec![claude("a", Status::Done, NOW)]);
    world.put(CODEX, vec![session("codex", "c", Status::Done, NOW)]);
    assert_eq!(titles(&world), ["task a"]);
}
