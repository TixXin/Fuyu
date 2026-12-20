use super::*;
use windows::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, IsIconic};

#[test]
fn visible_main_is_preferred_and_login_windows_are_not_restored() {
    let windows = [
        WeChatWindow {
            handle: HWND::default(),
            process_id: 0,
            started_at: 1,
            main_sized: true,
            visible: false,
        },
        WeChatWindow {
            handle: HWND::default(),
            process_id: 0,
            started_at: 2,
            main_sized: false,
            visible: true,
        },
        WeChatWindow {
            handle: HWND::default(),
            process_id: 0,
            started_at: 3,
            main_sized: true,
            visible: true,
        },
    ];
    assert_eq!(preferred_window(&windows).unwrap().started_at, 3);
    assert_eq!(preferred_window(&windows[..2]).unwrap().started_at, 1);
    assert!(preferred_window(&windows[1..2]).is_none());
}

#[test]
#[ignore = "Activates the registered weixin protocol and verifies the original main process"]
fn window_activation_reuses_the_existing_wechat_process() {
    let executable = installed_executable().unwrap();
    let before = existing_wechat_windows(&executable).unwrap();
    let original = preferred_window(&before.found).expect("WeChat main window is required");
    let mut expected_process = 0;
    unsafe {
        GetWindowThreadProcessId(original.handle, Some(&mut expected_process));
    }
    assert_ne!(expected_process, 0);
    for _ in 0..2 {
        assert!(activate_existing_wechat(&executable).unwrap());
        let after = existing_wechat_windows(&executable).unwrap();
        let window =
            preferred_window(&after.found).expect("The existing main window must be visible");
        let mut process_id = 0;
        unsafe {
            GetWindowThreadProcessId(window.handle, Some(&mut process_id));
        }
        assert_eq!(process_id, expected_process);
        assert!(!unsafe { IsIconic(window.handle) }.as_bool());
    }
}

#[test]
fn repeated_flashes_create_one_reminder_and_activation_acknowledges_it() {
    let mut state = ReminderState::default();
    state.set_enabled(true);
    let generation = state.generation;
    assert!(state.apply(generation, ReminderSignal::Attention, None, 1000));
    assert!(!state.apply(generation, ReminderSignal::Attention, None, 2000));
    assert_eq!(state.snapshot.last_attention_at, Some(1000));
    assert!(state.apply(generation, ReminderSignal::Activated, None, 3000));
    assert!(!state.snapshot.pending);
    assert!(state.apply(generation, ReminderSignal::Attention, None, 4000));
}

#[test]
fn repeated_flashes_after_quiet_period_remind_again_while_pending() {
    let mut state = ReminderState::default();
    state.set_enabled(true);
    let generation = state.generation;
    assert!(state.apply(generation, ReminderSignal::Attention, None, 1_000));
    let first_revision = state.snapshot.revision;
    assert!(!state.apply(generation, ReminderSignal::Attention, None, 5_999));
    assert!(!state.apply(generation, ReminderSignal::Attention, None, 10_999));
    assert_eq!(state.snapshot.revision, first_revision);
    assert!(!state.apply(generation, ReminderSignal::Attention, None, 20_998));
    assert_eq!(state.snapshot.revision, first_revision);
    assert!(state.apply(generation, ReminderSignal::Attention, None, 30_998));
    assert_eq!(state.snapshot.last_attention_at, Some(30_998));
    assert_eq!(state.snapshot.revision, first_revision + 1);
    assert_eq!(state.snapshot.items.len(), 2);
    assert!(!state.apply(generation, ReminderSignal::Attention, None, 35_000));
    let message = ChatMessage {
        chat: "a".into(),
        contact: "a".into(),
        preview: "hi".into(),
        unread: Some(1),
        at: 40_000,
        account: None,
    };
    assert!(state.receive(generation, message));
    assert_eq!(state.snapshot.last_attention_at, Some(40_000));
    assert!(!state.remind(generation, 49_999, Some(PlainReason::Tray), None));
    assert!(!state.remind(generation, 55_000, Some(PlainReason::Tray), None));
    assert!(state.remind(generation, 65_000, Some(PlainReason::Tray), None));
    assert_eq!(state.snapshot.last_attention_at, Some(65_000));
}

#[test]
fn continuous_taskbar_flashes_for_a_minute_remind_only_once_until_quiet() {
    let mut state = ReminderState::default();
    state.set_enabled(true);
    let generation = state.generation;
    assert!(state.remind(generation, 1_000, Some(PlainReason::Unchanged), None));
    let first_revision = state.snapshot.revision;
    for step in 1..=30 {
        let now = 1_000 + step * 2_000;
        assert!(
            !state.remind(generation, now, Some(PlainReason::Unchanged), None),
            "flash at {now}ms should stay merged into the ongoing reminder"
        );
    }
    assert_eq!(state.snapshot.revision, first_revision);
    assert_eq!(state.snapshot.items.len(), 1);
    assert_eq!(state.snapshot.last_attention_at, Some(1_000));

    let message = ChatMessage {
        chat: "a".into(),
        contact: "Alice".into(),
        preview: "real message".into(),
        unread: Some(1),
        at: 62_000,
        account: None,
    };
    assert!(state.receive(generation, message));
    assert_eq!(state.snapshot.items.len(), 2);
    assert_eq!(state.snapshot.last_attention_at, Some(62_000));
    assert!(!state.remind(generation, 65_000, Some(PlainReason::Unchanged), None));
    assert!(!state.remind(generation, 74_999, Some(PlainReason::Unchanged), None));
    assert!(state.remind(generation, 85_000, Some(PlainReason::Unchanged), None));
    assert_eq!(state.snapshot.items.len(), 3);
    assert_eq!(state.snapshot.last_attention_at, Some(85_000));
}

#[test]
fn clearing_the_list_also_ends_the_pending_reminder() {
    let mut state = ReminderState::default();
    state.set_enabled(true);
    let generation = state.generation;
    assert!(state.apply(generation, ReminderSignal::Attention, None, 1000));
    assert!(state.clear());
    assert!(!state.snapshot.pending && state.snapshot.items.is_empty());
    assert!(!state.clear(), "clearing twice changes nothing");
    assert!(state.apply(generation, ReminderSignal::Attention, None, 2000), "the next flash is news again");
}

#[test]
fn disabling_clears_pending_state_and_rejects_old_listener_events() {
    let mut state = ReminderState::default();
    state.set_enabled(true);
    let old = state.generation;
    state.apply(old, ReminderSignal::Attention, None, 1000);
    state.set_enabled(false);
    assert!(!state.snapshot.pending);
    assert!(!state.apply(old, ReminderSignal::Attention, None, 2000));
    state.set_enabled(true);
    assert!(!state.apply(old, ReminderSignal::Attention, None, 3000));
    assert!(state.apply(state.generation, ReminderSignal::Attention, None, 4000));
}

#[test]
fn activating_wechat_forgets_only_what_arrived_before_it_when_auto_clear_is_on() {
    let mut state = ReminderState::default();
    state.set_enabled(true);
    let generation = state.generation;
    let message = |chat: &str, at| ChatMessage {
        chat: chat.into(),
        contact: chat.into(),
        preview: "hi".into(),
        unread: None,
        at,
        account: None,
    };
    assert!(state.receive(generation, message("a", 1000)));
    assert!(state.apply(generation, ReminderSignal::Activated, None, 2000));
    assert_eq!(state.snapshot.items.len(), 1, "nothing is forgotten while auto clear is off");
    state.auto_clear = true;
    assert!(state.receive(generation, message("b", 3000)));
    assert!(state.apply(generation, ReminderSignal::Activated, None, 2500));
    let left: Vec<_> = state.snapshot.items.iter().map(|item| item.at).collect();
    assert_eq!(left, [3000], "a message that arrived after the activation stays");
    assert!(!state.apply(generation, ReminderSignal::ActivatedElsewhere, None, 4000));
    assert_eq!(state.snapshot.items.len(), 1, "another app coming forward is not a sign of reading");
    assert!(!state.forget_seen(2999, None));
    assert!(state.forget_seen(3000, None));
    assert!(state.snapshot.items.is_empty());
    assert!(!state.forget_seen(5000, None));
}

#[test]
fn redraws_and_window_creation_are_not_messages() {
    let mut state = ReminderState::default();
    state.set_enabled(true);
    let generation = state.generation;
    assert!(!state.apply(generation, ReminderSignal::Redraw, None, 1000));
    assert!(!state.apply(generation, ReminderSignal::WindowCreated, None, 2000));
    assert!(!state.snapshot.pending);
}

#[test]
fn opening_wechat_prefers_main_window_over_an_older_login_window() {
    let windows = [
        WeChatWindow {
            handle: HWND::default(),
            process_id: 0,
            started_at: 10,
            main_sized: false,
            visible: true,
        },
        WeChatWindow {
            handle: HWND::default(),
            process_id: 0,
            started_at: 20,
            main_sized: true,
            visible: true,
        },
    ];
    assert_eq!(preferred_window(&windows).unwrap().started_at, 20);
}

#[test]
fn opening_wechat_reuses_the_older_main_window_instead_of_a_new_instance() {
    let windows = [
        WeChatWindow {
            handle: HWND::default(),
            process_id: 0,
            started_at: 20,
            main_sized: true,
            visible: true,
        },
        WeChatWindow {
            handle: HWND::default(),
            process_id: 0,
            started_at: 10,
            main_sized: true,
            visible: true,
        },
    ];
    assert_eq!(preferred_window(&windows).unwrap().started_at, 10);
}

#[test]
#[ignore = "Requires a running WeChat desktop session; reads window metadata only"]
fn finds_existing_wechat_main_window_without_launching() {
    let search = existing_wechat_windows(&installed_executable().unwrap()).unwrap();
    let selected = preferred_window(&search.found).expect("An existing WeChat window is required");
    assert!(
        selected.main_sized,
        "The existing main window must be preferred over a login window"
    );
}

#[test]
fn every_message_read_from_the_list_is_published_while_the_reminder_is_pending() {
    let mut state = ReminderState::default();
    state.set_enabled(true);
    let generation = state.generation;
    let message = |chat: &str, at| ChatMessage {
        chat: chat.into(),
        contact: chat.into(),
        preview: "hi".into(),
        unread: Some(1),
        at,
        account: None,
    };
    assert!(state.receive(generation, message("a", 1000)));
    assert!(state.receive(generation, message("b", 1001)));
    assert!(state.snapshot.pending);
    assert_eq!(state.snapshot.last_attention_at, Some(1001));
    assert_eq!(state.snapshot.message.as_ref().map(|m| m.chat.as_str()), Some("b"));
    assert!(!state.receive(generation + 1, message("c", 1002)));
    state.set_enabled(false);
    assert_eq!(state.snapshot.message, None);
}

#[test]
fn the_list_keeps_each_message_and_one_row_per_plain_reminder() {
    let mut state = ReminderState::default();
    state.set_enabled(true);
    let generation = state.generation;
    let message = |chat: &str, at| ChatMessage {
        chat: chat.into(),
        contact: chat.into(),
        preview: "hi".into(),
        unread: None,
        at,
        account: None,
    };
    assert!(state.remind(generation, 1000, Some(PlainReason::Tray), None));
    assert!(!state.remind(generation, 2000, Some(PlainReason::Tray), None));
    assert!(state.receive(generation, message("a", 3000)));
    assert!(state.apply(generation, ReminderSignal::Activated, None, 4000));
    assert!(state.apply(generation, ReminderSignal::Attention, None, 5000));
    let rows: Vec<_> = state
        .snapshot
        .items
        .iter()
        .map(|item| {
            (
                item.at,
                item.message.as_ref().map(|m| m.chat.as_str()),
                item.reason,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            (5000, None, None),
            (3000, Some("a"), None),
            (1000, None, Some(PlainReason::Tray))
        ]
    );
    for at in 0..MAX_ITEMS as u64 + 5 {
        state.receive(generation, message("b", 6000 + at));
    }
    assert_eq!(state.snapshot.items.len(), MAX_ITEMS);
    assert_eq!(state.snapshot.items[0].at, 6000 + MAX_ITEMS as u64 + 4);
    state.set_enabled(false);
    assert!(state.snapshot.items.is_empty());
}

fn chat(key: &str, preview: &str, unread: u32) -> chats::Session {
    chats::Session {
        key: key.into(),
        contact: key.into(),
        preview: preview.into(),
        unread: Some(unread),
        muted: false,
        mentioned: false,
        official: false,
    }
}

#[test]
fn the_users_own_message_is_not_news() {
    let before = [chat("x", "早", 0), chat("a", "对方: 在吗", 0)];
    let now = [chat("a", "我: 在", 0), chat("x", "早", 0)];
    assert!(chats::new_messages(&before, &now).is_empty());
    assert!(!chats::muted_changed(&before, &now));
    let now = [chat("a", "对方: 好", 1), chat("x", "早", 0)];
    assert_eq!(chats::new_messages(&before, &now).len(), 1);
}

#[test]
fn a_reply_written_while_a_flash_was_being_read_is_not_news() {
    use std::{cell::RefCell, collections::VecDeque, rc::Rc, time::Duration};
    let looks = Rc::new(RefCell::new(VecDeque::from([Listing::Rows(vec![chat(
        "a", "对方: 在吗", 0,
    )])])));
    let queue = looks.clone();
    let mut reader = ChatReader::new(
        move || queue.borrow_mut().pop_front().unwrap_or(Listing::Unreadable),
        true,
    );
    let outcome = |reader: &mut ChatReader<_>, start: Instant| {
        reader.flashed(start);
        (1..20)
            .find_map(|step| reader.tick(start + Duration::from_millis(250 * step)))
            .expect("an outcome")
    };
    let start = Instant::now();
    reader.flashed(start);
    reader.activated(true, start);
    reader.activated(false, start);
    let replied = || Listing::Rows(vec![chat("a", "我: 在", 0)]);
    looks.borrow_mut().extend([replied(), replied(), replied()]);
    assert_eq!(
        outcome(&mut reader, start),
        Flash::Plain(Some(PlainReason::Unchanged))
    );
    looks
        .borrow_mut()
        .push_back(Listing::Rows(vec![chat("a", "对方: 好", 1)]));
    assert!(matches!(
        outcome(&mut reader, start + Duration::from_secs(10)),
        Flash::Messages(_)
    ));
}

#[test]
fn official_accounts_are_known_by_id_then_by_name() {
    for (id, name) in [
        ("session_item_gh_3a9f0c1d2e4b", "某品牌"),
        ("session_item_GH_ABC", "某品牌"),
        ("session_item_brandsessionholder", "订阅号消息"),
        ("session_item_brandservicesessionholder", "服务号"),
        ("session_item_notifymessage", "服务通知"),
        ("session_item_officialaccounts", "公众号"),
        ("", "公众号"),
        ("session_item_", "服务号"),
        ("", "微信支付"),
        ("", "Official Accounts"),
        ("", "Service Notifications"),
    ] {
        let row = chats::parse(id, &format!("{name}\n[1条]\n今日推送\n12:41")).unwrap();
        assert!(row.official, "{id} {name}");
    }
    for (id, name) in [
        ("session_item_wxid_abc", "小林"),
        ("session_item_123@chatroom", "项目群"),
        ("session_item_filehelper", "文件传输助手"),
        ("session_item_wxid_gh_x", "gh_like"),
        ("", "公众号运营群"),
    ] {
        let row = chats::parse(id, &format!("{name}\n[1条]\n在吗\n12:41")).unwrap();
        assert!(!row.official, "{id} {name}");
    }
}

fn official(key: &str, preview: &str, unread: u32) -> chats::Session {
    chats::Session {
        official: true,
        ..chat(key, preview, unread)
    }
}

#[test]
fn an_official_account_never_gets_a_preview() {
    let before = [official("gh_a", "旧推送", 0), chat("b", "早", 0)];
    let now = [official("gh_a", "新推送", 1), chat("b", "早", 0)];
    assert!(chats::new_messages(&before, &now).is_empty());
    assert!(!chats::muted_changed(&before, &now));
    assert!(chats::official_changed(&before, &now));
    assert!(!chats::official_changed(&before, &before));
    let now = [official("gh_a", "新推送", 1), chat("b", "对方: 好", 1)];
    let fresh: Vec<&str> = chats::new_messages(&before, &now)
        .iter()
        .map(|row| row.key.as_str())
        .collect();
    assert_eq!(fresh, ["b"]);
}

fn read_out(rows: Vec<Vec<chats::Session>>, first: Vec<chats::Session>) -> Option<Flash> {
    use std::{cell::RefCell, collections::VecDeque, rc::Rc, time::Duration};
    let looks = Rc::new(RefCell::new(VecDeque::from([Listing::Rows(first)])));
    let queue = looks.clone();
    let mut reader = ChatReader::new(
        move || queue.borrow_mut().pop_front().unwrap_or(Listing::Unreadable),
        true,
    );
    looks.borrow_mut().extend(rows.into_iter().map(Listing::Rows));
    let start = Instant::now();
    reader.flashed(start);
    (1..20).find_map(|step| reader.tick(start + Duration::from_millis(250 * step)))
}

#[test]
fn a_flash_from_an_official_account_alone_gives_no_reminder() {
    let before = vec![official("gh_a", "旧推送", 0), chat("b", "早", 0)];
    let pushed = vec![official("gh_a", "新推送", 1), chat("b", "早", 0)];
    assert_eq!(read_out(vec![pushed.clone(); 3], before.clone()), None);
    assert_eq!(read_out(vec![pushed.clone()], before.clone()), None);

    let mut muted = chat("g", "张三: 收到", 2);
    muted.muted = true;
    let mut also_muted = pushed.clone();
    also_muted.push(muted);
    assert_eq!(
        read_out(vec![also_muted; 3], before.clone()),
        Some(Flash::Plain(Some(PlainReason::Muted)))
    );

    let friend = vec![official("gh_a", "新推送", 1), chat("b", "对方: 好", 1)];
    assert!(matches!(
        read_out(vec![pushed, friend], before.clone()),
        Some(Flash::Messages(rows)) if rows.len() == 1 && rows[0].key == "b"
    ));

    assert_eq!(
        read_out(vec![before.clone(); 3], before),
        Some(Flash::Plain(Some(PlainReason::Unchanged)))
    );
}

#[test]
fn shell_matcher_supports_exact_paths_and_case_insensitive_executable_lists() {
    let exact = source::ShellMatcher::exact_path(r"\\?\C:/Program Files/Tencent/Weixin/Weixin.exe");
    assert!(exact.matches_path(r"c:\program files\tencent\weixin\WEIXIN.EXE"));
    assert!(!exact.matches_path(r"D:\Portable\Weixin.exe"));

    let names = source::ShellMatcher::file_names(&["Feishu.exe", "Lark.exe"]);
    assert!(names.matches_path(r"C:\Users\demo\AppData\Local\Feishu\feishu.exe"));
    assert!(names.matches_path(r"D:/Apps/Lark/LARK.EXE"));
    assert!(!names.matches_path(r"C:\Apps\MyFeishu.exe"));
}

#[test]
fn multi_source_shell_routing_isolates_flash_suppression_and_activation() {
    use source::{route_multi_signals, ShellMatcher, TargetWindow};

    let wechat = ShellMatcher::exact_path(r"C:\Tencent\Weixin\Weixin.exe");
    let telegram = ShellMatcher::file_names(&["Telegram.exe"]);
    let feishu = ShellMatcher::file_names(&["Feishu.exe", "Lark.exe"]);
    let matchers = [(0, &wechat), (1, &telegram), (2, &feishu)];

    let tg_win = TargetWindow::Path(r"D:\Tools\Telegram\telegram.exe".into());
    assert_eq!(
        route_multi_signals(
            ReminderSignal::Attention,
            &tg_win,
            Some(r"C:\Tencent\Weixin\Weixin.exe"),
            matchers,
        ),
        vec![(1, ReminderSignal::Attention)]
    );
    assert!(
        route_multi_signals(
            ReminderSignal::Attention,
            &tg_win,
            Some(r"D:\Other\Telegram.exe"),
            matchers,
        )
        .is_empty()
    );
    assert_eq!(
        route_multi_signals(ReminderSignal::Activated, &tg_win, None, matchers),
        vec![
            (0, ReminderSignal::ActivatedElsewhere),
            (1, ReminderSignal::Activated),
            (2, ReminderSignal::ActivatedElsewhere),
        ]
    );
    assert_eq!(
        route_multi_signals(
            ReminderSignal::Activated,
            &TargetWindow::Invalid,
            None,
            matchers
        ),
        vec![
            (0, ReminderSignal::ActivatedElsewhere),
            (1, ReminderSignal::ActivatedElsewhere),
            (2, ReminderSignal::ActivatedElsewhere),
        ]
    );
    assert!(
        route_multi_signals(
            ReminderSignal::Activated,
            &TargetWindow::Unreadable,
            None,
            matchers
        )
        .is_empty()
    );
}

#[test]
fn shared_shell_hub_starts_on_first_subscriber_and_stops_when_last_drops() {
    assert!(!shell_hub::is_running());
    let first = shell_hub::subscribe_executables(&["Telegram.exe"], |_| {}).unwrap();
    assert!(shell_hub::is_running());
    let second = shell_hub::subscribe_executables(&["Feishu.exe", "Lark.exe"], |_| {}).unwrap();
    assert!(shell_hub::is_running());
    drop(first);
    assert!(shell_hub::is_running());
    drop(second);
    assert!(!shell_hub::is_running());
}

#[test]
fn source_errors_carry_stable_error_codes() {
    use source::SourceError;
    assert_eq!(shell_hub::source_user_error(SourceError::NotInstalled).code(), "wechat.notInstalled");
    assert_eq!(shell_hub::source_user_error(SourceError::Canonicalize("x".into())).code(), "wechat.verifyPath");
    assert_eq!(shell_hub::source_user_error(SourceError::AlreadyRunning).code(), "shellAttention.alreadyRunning");
    assert_eq!(shell_hub::source_user_error(SourceError::RegisterEvent("x".into())).code(), "shellAttention.registerEvent");
    assert_eq!(shell_hub::source_user_error(SourceError::CreateReceiver("x".into())).code(), "shellAttention.createReceiver");
    assert_eq!(shell_hub::source_user_error(SourceError::Listen("x".into())).code(), "shellAttention.listen");
}

#[test]
fn a_chat_row_is_clicked_only_after_two_matching_sightings() {
    use chats::{settled, Sighting};
    assert_eq!(settled(None, Sighting::At(10, 20)), None);
    assert_eq!(settled(Some(Sighting::At(10, 20)), Sighting::At(10, 20)), Some((10, 20)));
    assert_eq!(settled(Some(Sighting::At(10, 20)), Sighting::At(10, 64)), None);
    for previous in [Sighting::Unreadable, Sighting::Missing, Sighting::OutOfView] {
        assert_eq!(settled(Some(previous), Sighting::At(10, 20)), None);
        assert_eq!(settled(Some(Sighting::At(10, 20)), previous), None);
    }
    assert_eq!(Sighting::Unreadable.reason(), "the chat list is not readable");
    assert_eq!(Sighting::Missing.reason(), "the chat is not in the list");
    assert_eq!(Sighting::OutOfView.reason(), "the chat is scrolled out of view");
}

fn running(process_id: u32, account: &str) -> instances::Running {
    instances::Running {
        process_id,
        account: account.into(),
    }
}

type ReadLog = std::rc::Rc<std::cell::RefCell<Vec<u32>>>;

fn two_wechats() -> (instances::Instances<impl FnMut(u32) -> instances::Look>, ReadLog) {
    use std::{cell::RefCell, rc::Rc};
    let reads = Rc::new(RefCell::new(Vec::new()));
    let log = reads.clone();
    let mut instances = instances::Instances::new(
        move |process_id| {
            let log = log.clone();
            Box::new(move || {
                log.borrow_mut().push(process_id);
                Listing::Rows(vec![chat(&format!("c{process_id}"), "hi", 0)])
            }) as instances::Look
        },
        true,
    );
    assert!(instances.sync(&[running(7, "甲"), running(9, "乙")]));
    reads.borrow_mut().clear();
    (instances, reads)
}

#[test]
fn a_flash_reads_only_the_wechat_whose_window_flashed() {
    let (mut instances, reads) = two_wechats();
    let start = Instant::now();
    assert_eq!(instances.signal(ReminderSignal::Attention, 9, start), None);
    let later = start + Duration::from_secs(5);
    let outcome: Vec<_> = (0..3).flat_map(|step| instances.tick(later + Duration::from_secs(step))).collect();
    assert!(outcome.iter().all(|(account, _)| account.as_deref() == Some("乙")));
    assert!(!outcome.is_empty());
    assert!(reads.borrow().iter().all(|process_id| *process_id == 9));
}

#[test]
fn a_flash_from_an_unknown_window_reads_every_wechat() {
    let (mut instances, reads) = two_wechats();
    let start = Instant::now();
    instances.signal(ReminderSignal::Attention, 0, start);
    let later = start + Duration::from_secs(5);
    let accounts: Vec<_> = (0..3)
        .flat_map(|step| instances.tick(later + Duration::from_secs(step)))
        .filter_map(|(account, _)| account)
        .collect();
    assert!(accounts.contains(&"甲".to_string()) && accounts.contains(&"乙".to_string()));
    assert!(reads.borrow().contains(&7) && reads.borrow().contains(&9));
}

#[test]
fn activating_one_wechat_names_its_account_and_a_closed_wechat_is_dropped() {
    let (mut instances, _) = two_wechats();
    let now = Instant::now();
    assert_eq!(instances.signal(ReminderSignal::Activated, 7, now), Some("甲".into()));
    assert_eq!(instances.signal(ReminderSignal::Activated, 42, now), None);
    assert!(instances.sync(&[running(9, "乙")]));
    assert!(!instances.knows(7) && instances.knows(9));
    assert!(!instances.sync(&[running(9, "乙")]), "nothing changed");
    assert!(instances.sync(&[]));
    instances.signal(ReminderSignal::Attention, 9, now);
    assert_eq!(
        instances.tick(now),
        vec![(None, Flash::Plain(Some(PlainReason::Unreadable)))],
        "with no WeChat window found a flash still reminds, as before"
    );
}

#[test]
fn accounts_are_named_by_nickname_or_start_order_and_same_names_are_told_apart() {
    let labels = |names: &[Option<&str>]| -> Vec<String> {
        let names: Vec<Option<String>> = names.iter().map(|name| name.map(str::to_string)).collect();
        let processes: Vec<u32> = (1..=names.len() as u32).collect();
        account::labels(&processes, &names)
            .into_iter()
            .map(|running| running.account)
            .collect()
    };
    assert_eq!(labels(&[Some("小林")]), ["小林"]);
    assert_eq!(labels(&[Some("小林"), None]), ["小林", "#2"]);
    assert_eq!(labels(&[Some("阿明"), Some("阿明")]), ["阿明 #1", "阿明 #2"]);
    let mut names = account::Names::default();
    let start = Instant::now();
    let reads = std::cell::Cell::new(0);
    let read = |process_id: u32| {
        reads.set(reads.get() + 1);
        (process_id == 5).then(|| "大号".to_string())
    };
    let first = names.label(&[5, 6], start, read);
    assert_eq!(first, vec![running(5, "大号"), running(6, "#2")]);
    names.label(&[5, 6], start + Duration::from_secs(1), read);
    assert_eq!(reads.get(), 2, "an unreadable name is not asked again right away");
    names.label(&[6], start + Duration::from_secs(11), read);
    assert_eq!(reads.get(), 3);
}

#[test]
fn every_wechat_process_contributes_its_main_window_in_start_order() {
    let window = |process_id, started_at, main_sized, visible| WeChatWindow {
        handle: HWND(process_id as usize as *mut _),
        process_id,
        started_at,
        main_sized,
        visible,
    };
    let found = main_window::per_process(&[
        window(30, 300, true, true),
        window(10, 100, false, true),
        window(20, 200, true, false),
        window(10, 100, true, true),
    ]);
    let processes: Vec<u32> = found.iter().map(|(process_id, _)| *process_id).collect();
    assert_eq!(processes, [10, 20, 30]);
    assert!(main_window::per_process(&[window(40, 1, false, true)]).is_empty());
}

#[test]
fn the_gate_marker_keeps_a_list_and_still_reads_the_old_single_pid() {
    use serde_json::json;
    assert_eq!(gate::read_marker(&json!({ "pid": 12, "address": 4096 })), [(12, 4096)]);
    let entries = [(12, 4096), (34, 8192)];
    assert_eq!(gate::read_marker(&gate::marker_value(&entries)), entries);
    assert!(gate::read_marker(&json!({})).is_empty());
    assert!(gate::read_marker(&json!({ "gates": [{ "pid": 1 }] })).is_empty());
}

#[test]
fn one_wechat_that_cannot_be_exposed_shows_its_error_over_the_others() {
    let on = || UserError::new("wechat.exposeOn", "on");
    let broken = UserError::new("wechat.exposeNoDll", "no dll");
    assert_eq!(gate::worst_status(vec![on(), on()]).map(|status| status.code().to_string()), Some("wechat.exposeOn".into()));
    assert_eq!(gate::worst_status(vec![on(), broken.clone()]), Some(broken));
    assert_eq!(gate::worst_status(Vec::new()), None);
}

#[test]
fn another_wechat_in_front_does_not_hide_a_flash() {
    use source::Owners;
    let path = Some(r"C:\Tencent\Weixin\Weixin.exe");
    let same = Owners { target: 7, foreground: 7 };
    let other = Owners { target: 7, foreground: 9 };
    assert_eq!(shell_hub::scoped_foreground(true, path, same), path);
    assert_eq!(shell_hub::scoped_foreground(true, path, other), None);
    assert_eq!(shell_hub::scoped_foreground(false, path, other), path, "other sources keep matching by path");
}

#[test]
fn reading_one_wechat_clears_only_its_own_reminders() {
    let mut state = ReminderState::default();
    state.set_enabled(true);
    state.auto_clear = true;
    let generation = state.generation;
    let message = |chat: &str, at, account: Option<&str>| ChatMessage {
        chat: chat.into(),
        contact: "同名群".into(),
        preview: "hi".into(),
        unread: Some(1),
        at,
        account: account.map(str::to_string),
    };
    assert!(state.receive(generation, message("g", 1000, Some("甲"))));
    assert!(state.receive(generation, message("g", 1001, Some("乙"))));
    assert!(state.receive(generation, message("old", 900, None)));
    assert!(state.apply(generation, ReminderSignal::Activated, Some("甲"), 2000));
    let left: Vec<_> = state.snapshot.items.iter().map(|item| item.account.as_deref()).collect();
    assert_eq!(left, [Some("乙")], "a reminder from before accounts were known goes with any WeChat");
    assert!(state.set_accounts(2));
    assert!(!state.set_accounts(2));
    let shown = serde_json::to_value(&state.snapshot).unwrap();
    assert_eq!(shown["accounts"], 2);
    assert_eq!(shown["items"][0]["message"]["account"], "乙");
    assert!(state.forget_seen(3000, None));
    assert!(state.snapshot.items.is_empty());
}
