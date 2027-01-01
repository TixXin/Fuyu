use std::sync::Arc;
use std::task::{Context, Poll, Waker};

use fuyu_api::{BoxFuture, Caller, Contract, Failure, decode, encode};
use fuyu_contracts_planner::clocks::{
    Cities, City, FakeWorldClocks, TimeFormat, WorldClocks, WorldClocksV1,
};
use fuyu_contracts_planner::countdowns::{
    CalendarKind, Countdowns, CountdownsV1, Entry, FakeCountdowns, Kind as CountdownKind,
    Listing as CountdownListing, LunarDate, RepeatRule,
};
use fuyu_contracts_planner::pomodoro::{
    AwayReason, BreakKind, FakePomodoro, Phase, Pomodoro, PomodoroV1, RunState, Status, Today,
};
use fuyu_contracts_planner::timers::{
    Adopt, DEFAULT_EXTEND_MS, Due, ERR_BAD_DURATION, ERR_LIMIT, Extend, FakeTimers, Id,
    Kind as TimerKind, Listing as TimerListing, MAX_DURATION_MS, MAX_TIMERS, Start, Timer, Timers,
    TimersV1,
};

fn now<T>(mut call: BoxFuture<'_, Result<T, Failure>>) -> Result<T, Failure> {
    let Poll::Ready(answer) = call.as_mut().poll(&mut Context::from_waker(Waker::noop())) else {
        panic!("the fake should answer immediately");
    };
    answer
}

fn caller_of(plugin: &str) -> Caller {
    Caller::of(&Arc::from(plugin))
}

#[test]
fn timers_enforce_duration_limit_and_caller_ownership_over_wire() {
    let fake = Arc::new(FakeTimers::default());
    fake.set_now_ms(1_000);
    let client = TimersV1::proxy(TimersV1::serve(Arc::clone(&fake) as Arc<dyn Timers>));

    let too_short = now(client.start(caller_of("@a/pomo"), Start::countdown(500))).unwrap_err();
    assert!(too_short.is(ERR_BAD_DURATION));

    let pomo = now(client.start(
        caller_of("@a/pomo"),
        Start::countdown(10_000).with_hidden(true),
    ))
    .unwrap();
    assert_eq!(pomo.owner.as_deref(), Some("@a/pomo"));
    assert!(pomo.hidden);
    assert_eq!(pomo.remaining_at(4_000), 7_000);

    let foreign_pause = now(client.pause(caller_of("@b/other"), Id::new(pomo.id.clone()))).unwrap_err();
    assert!(foreign_pause.is(Failure::NOT_FOUND));
    assert!(!now(client.remove(caller_of("@b/other"), Id::new(pomo.id.clone()))).unwrap());

    let paused = now(client.pause(caller_of("@a/pomo"), Id::new(pomo.id.clone()))).unwrap();
    assert!(!paused.is_running());

    fake.set_now_ms(9_000);
    let resumed = now(client.resume(caller_of("@a/pomo"), Id::new(pomo.id.clone()))).unwrap();
    assert_eq!(resumed.running_since, Some(9_000));

    let due = fake.advance_ms(15_000);
    assert_eq!(due.len(), 1);
    assert!(due[0].alerted);
    let encoded_due = encode(&Due::new(due[0].clone(), 24_000)).unwrap();
    let decoded_due: Due = decode(&encoded_due).unwrap();
    assert_eq!(decoded_due.at_ms, 24_000);
    assert!(decoded_due.timer.alerted);

    assert_eq!(now(client.dismiss_ringing(Caller::default(), ())).unwrap(), 0);
    assert_eq!(now(client.dismiss_ringing(caller_of("@b/other"), ())).unwrap(), 0);
    assert_eq!(now(client.dismiss_ringing(caller_of("@a/pomo"), ())).unwrap(), 1);
    assert!(now(client.list(Caller::default(), ())).unwrap().timers.is_empty());

    fake.set(vec![
        Timer::new("ringing".into(), TimerKind::Countdown)
            .with_duration_ms(10_000)
            .with_alerted(true),
    ]);
    let still_alerted = now(client.resume(Caller::default(), Id::new("ringing".into()))).unwrap();
    assert!(!still_alerted.is_running());
    assert!(still_alerted.alerted);
}

#[test]
fn a_countdown_that_came_due_while_setting_the_clock_is_reported_once() {
    let fake = FakeTimers::default();
    let countdown = now(fake.start(Caller::default(), Start::countdown(2_000))).unwrap();
    fake.set_now_ms(5_000);
    let listed = now(fake.list(Caller::default(), ())).unwrap();
    assert!(listed.timers[0].alerted);
    let due: Vec<_> = fake.advance_ms(0).into_iter().map(|timer| timer.id).collect();
    assert_eq!(due, [countdown.id]);
    assert!(fake.advance_ms(0).is_empty());
}

#[test]
fn timers_extend_adopt_and_cap_at_twelve() {
    let fake = FakeTimers::default();
    fake.set_now_ms(5_000);

    let sw = now(fake.start(Caller::default(), Start::stopwatch())).unwrap();
    let bad_extend = now(fake.extend(Caller::default(), Extend::new(sw.id.clone()))).unwrap_err();
    assert!(bad_extend.is(Failure::BAD_PARAMS));

    let cd = now(fake.start(Caller::default(), Start::countdown(20_000))).unwrap();
    fake.set_now_ms(10_000);
    let extended = now(fake.extend(Caller::default(), Extend::new(cd.id.clone()))).unwrap();
    assert_eq!(extended.elapsed_ms, 5_000);
    assert_eq!(extended.duration_ms, 5_000 + DEFAULT_EXTEND_MS);

    let clamped = now(fake.extend(
        Caller::default(),
        Extend::new(cd.id.clone()).with_by_ms(Some(MAX_DURATION_MS)),
    ))
    .unwrap();
    assert_eq!(clamped.duration_ms, MAX_DURATION_MS);

    let incoming = vec![
        Timer::countdown(cd.id.clone(), 30_000, 1_000).with_hidden(true),
        Timer::countdown("legacy-1".into(), 4_000, 1_000)
            .with_owner(Some("@old/owner".into()))
            .with_hidden(true),
    ];
    let adopted = now(fake.adopt(caller_of("@me/migrator"), Adopt::new(incoming))).unwrap();
    assert_eq!(adopted.added, 1);
    let imported = adopted.timers.iter().find(|t| t.id == "legacy-1").unwrap();
    assert_eq!(imported.owner.as_deref(), Some("@me/migrator"));
    assert!(!imported.hidden);
    assert!(imported.alerted);

    while fake.timers().len() < MAX_TIMERS {
        now(fake.start(Caller::default(), Start::stopwatch())).unwrap();
    }
    let over = now(fake.start(Caller::default(), Start::stopwatch())).unwrap_err();
    assert!(over.is(ERR_LIMIT));

    let tolerant: TimerListing = decode(
        br#"{"timers":[{"id":"ok","kind":"future-kind","durationMs":1000},"bad"],"at":99}"#,
    )
    .unwrap();
    assert_eq!(tolerant.at_ms, 99);
    assert_eq!(tolerant.timers.len(), 1);
    assert_eq!(tolerant.timers[0].kind, TimerKind::Unknown);
}

#[test]
fn pomodoro_status_and_today_round_trip_and_tolerate_future_variants() {
    let fake = Arc::new(FakePomodoro::default());
    fake.set_status(
        Status::new()
            .with_active(true)
            .with_state(RunState::Running)
            .with_phase(Some(Phase::Focus))
            .with_remaining_ms(Some(600_000))
            .with_planned_ms(Some(1_500_000))
            .with_ends_at(Some(2_600_000))
            .with_active_todo_id(Some("todo-1".into()))
            .with_active_label("Write contracts".into())
            .with_break_due(Some(BreakKind::Short))
            .with_away_paused(Some(AwayReason::Lock))
            .with_rounds(3)
            .with_daily_goal(6)
            .with_at_ms(2_000_000),
    );
    fake.set_today(
        Today::new()
            .with_date("2026-12-28".into())
            .with_rounds(3)
            .with_daily_goal(6)
            .with_focus_minutes(25)
            .with_short_break_minutes(5)
            .with_long_break_minutes(15)
            .with_rounds_before_long(4)
            .with_at_ms(2_000_000),
    );
    let client = PomodoroV1::proxy(PomodoroV1::serve(fake as Arc<dyn Pomodoro>));
    let status = now(client.status(Caller::default(), ())).unwrap();
    assert_eq!(status.remaining_at(2_100_000), Some(500_000));
    let today = now(client.today(Caller::default(), ())).unwrap();
    assert_eq!(today.focus_minutes, 25);

    let legacy: Status = decode(
        br#"{"active":true,"state":"deep-focus","phase":"micro","breakDue":"nap","awayPaused":"idle","at":42}"#,
    )
    .unwrap();
    assert_eq!(legacy.state, RunState::Unknown);
    assert_eq!(legacy.phase, Some(Phase::Unknown));
    assert_eq!(legacy.break_due, Some(BreakKind::Unknown));
    assert_eq!(legacy.away_paused, Some(AwayReason::Unknown));
    assert_eq!(legacy.at_ms, 42);
}

#[test]
fn countdowns_pick_primary_and_round_trip_lunar_and_repeat_rules() {
    let fake = Arc::new(FakeCountdowns::default());
    let past = Entry::new("past".into(), "Launch".into(), "2026-12-01".into(), -27);
    let lunar = Entry::new("mid".into(), "Festival".into(), "2027-09-15".into(), 261)
        .with_calendar(CalendarKind::Lunar)
        .with_lunar(Some(LunarDate::new(8, 15).with_year(Some(2027)).with_leap(false)))
        .with_kind(CountdownKind::Anniversary)
        .with_repeat(true);
    let weekly = Entry::new("standup".into(), "Review".into(), "2026-12-30".into(), 2)
        .with_repeat_rule(Some(RepeatRule::week(vec![1, 3, 5])));
    fake.set_items(vec![past, lunar, weekly]);

    let client = CountdownsV1::proxy(CountdownsV1::serve(fake as Arc<dyn Countdowns>));
    let listing = now(client.list(Caller::default(), ())).unwrap();
    assert_eq!(listing.primary_id.as_deref(), Some("standup"));
    let primary = now(client.primary(Caller::default(), ())).unwrap();
    assert_eq!(primary.total, 3);
    assert_eq!(primary.item.unwrap().id, "standup");

    let decoded: CountdownListing = decode(
        br#"{"items":[
            {"id":"m","title":"Rent","date":"2027-01-01","effectiveDate":"2027-01-01","daysLeft":4,"repeatRule":{"every":"month"}},
            {"id":"q","title":"Future","date":"2027-04-01","effectiveDate":"2027-04-01","daysLeft":94,"repeatRule":{"every":"quarter"}},
            "corrupt"
        ],"at":777}"#,
    )
    .unwrap();
    assert_eq!(decoded.at_ms, 777);
    assert_eq!(decoded.items.len(), 2);
    assert_eq!(decoded.items[0].repeat_rule, Some(RepeatRule::Month));
    assert_eq!(decoded.items[1].repeat_rule, Some(RepeatRule::Unknown));

    let all_past = FakeCountdowns::default();
    all_past.set_items(vec![
        Entry::new("first".into(), "First".into(), "2026-12-20".into(), -8),
        Entry::new("second".into(), "Second".into(), "2026-12-20".into(), -8),
        Entry::new("older".into(), "Older".into(), "2026-12-01".into(), -27),
    ]);
    let tied = now(all_past.primary(Caller::default(), ())).unwrap();
    assert_eq!(tied.item.unwrap().id, "first");
}

#[test]
fn world_clocks_pick_focused_city_and_decode_time_formats() {
    let fake = Arc::new(FakeWorldClocks::default());
    let london = City::new("lon".into(), "Europe/London".into())
        .with_label_zh("伦敦".into())
        .with_label_en("London".into())
        .with_short_code("LON".into());
    let tokyo = City::new("tyo".into(), "Asia/Tokyo".into())
        .with_label_zh("东京".into())
        .with_label_en("Tokyo".into())
        .with_short_code("TYO".into())
        .with_pinned(true)
        .with_name(Some("本社".into()));
    fake.set(
        Cities::new()
            .with_cities(vec![london, tokyo])
            .with_time_format(TimeFormat::H24)
            .with_show_seconds(true)
            .with_at_ms(55_000),
    );

    let client = WorldClocksV1::proxy(WorldClocksV1::serve(fake as Arc<dyn WorldClocks>));
    let all = now(client.cities(Caller::default(), ())).unwrap();
    assert_eq!(all.focused_id.as_deref(), Some("tyo"));
    assert_eq!(all.cities[0].display_name("zh-CN"), "伦敦");
    assert_eq!(all.cities[0].display_name("ZH-TW"), "伦敦");
    assert_eq!(all.cities[0].display_name("en-US"), "London");
    assert_eq!(all.cities[1].display_name("en-US"), "本社");

    let focused = now(client.focused(Caller::default(), ())).unwrap();
    assert_eq!(focused.total, 2);
    assert_eq!(focused.time_format, TimeFormat::H24);
    assert!(focused.show_seconds);
    assert_eq!(focused.city.unwrap().id, "tyo");

    let encoded = encode(&all).unwrap();
    let json: fuyu_api::Json = decode(&encoded).unwrap();
    assert_eq!(json["timeFormat"], "24");

    let h12: Cities = decode(br#"{"cities":[{"id":"nyc"},123],"timeFormat":"12","at":88}"#).unwrap();
    assert_eq!(h12.cities.len(), 1);
    assert_eq!(h12.time_format, TimeFormat::H12);
    assert_eq!(h12.at_ms, 88);
}
