use fuyu_plugin::view::{
    Align, Amount, Button, ChartKind, Clock, EmptyKind, ProgressStyle, Size, Tone, badge, button,
    chart, column, empty, icon, input, menu, menu_item, metric, progress, row, series, text,
    textarea, time_text,
};
use fuyu_plugin::{Env, Node};

use crate::days::{
    Greeting, civil_from_days, day_key_from_days, iso_weekday, last_days, local_clock, month_key,
    streak_length, week_days, weekday_key, year_stats,
};
use crate::model::{HABIT_NAME_MAX, MAX_CUPS, MAX_HABITS, NOTE_MAX};
use crate::sun::{CITIES, minutes_text, sun_day, sun_place, zoned_clock};
use crate::{
    Act, DailyWidgets, Problem, WIDGET_HABITS, WIDGET_NOTE, WIDGET_STREAK, WIDGET_SUN,
    WIDGET_TODAY, WIDGET_WATER, WIDGET_YEAR,
};

pub const COMPACT_WIDTH: u32 = 160;
pub const HABITS_WIDE_WIDTH: u32 = 260;
const TALL_HEIGHT: u32 = 150;
const STREAK_HEAT_DAYS: usize = 35;

fn is_compact(env: &Env) -> bool {
    let width = env.frame().width;
    width > 0 && width < COMPACT_WIDTH
}

fn named_button(label: impl Into<String>, name: impl Into<String>) -> Button {
    let mut made = button(label);
    made.name = name.into();
    made
}

fn is_short(env: &Env) -> bool {
    let height = env.frame().height;
    height > 0 && height < TALL_HEIGHT
}

fn head(icon_name: &str, title: &str, aside: Option<Node>) -> Node {
    let mut items = vec![
        Node::from(icon(icon_name).tone(Tone::Accent)),
        text(title).bold().lines(1).grow().into(),
    ];
    if let Some(aside) = aside {
        items.push(aside);
    }
    row(items).align(Align::Center).gap(Size::Xs).into()
}

fn crowded(title: &str, compact: bool) -> &str {
    if compact && title.is_ascii() { "" } else { title }
}

fn problem_bar(problem: &Problem, compact: bool, env: &Env) -> Node {
    let (words, can_retry) = match problem {
        Problem::LegacyIncomplete => (env.t("error.legacyIncomplete").to_owned(), true),
        Problem::LegacyFailed(why) => (env.tf("error.legacyFailed", &[("why", why)]), true),
        Problem::LegacyDamaged => (env.t("error.legacyDamaged").to_owned(), true),
        Problem::HabitsLimit => (env.t("habits.limitReached").to_owned(), false),
        Problem::HabitsKeepOne => (env.t("habits.keepOne").to_owned(), false),
        Problem::HabitTooLong => (env.t("habits.tooLong").to_owned(), false),
        Problem::NoteTooLong => (env.t("note.tooLong").to_owned(), false),
    };
    let mut actions = Vec::new();
    if can_retry {
        let retry = if compact {
            Button::icon_only("refresh-cw", env.t("error.retry")).on(Act::RetryImport)
        } else {
            button(env.t("error.retry")).ghost().on(Act::RetryImport)
        };
        actions.push(Node::from(retry));
    }
    let dismiss = if compact {
        Button::icon_only("x", env.t("error.dismiss")).on(Act::DismissProblem)
    } else {
        button(env.t("error.dismiss")).ghost().on(Act::DismissProblem)
    };
    actions.push(dismiss.into());
    column([
        Node::from(text(words).tone(Tone::Danger).size(Size::S).lines(2)),
        row(actions).gap(Size::Xs).into(),
    ])
    .gap(Size::Xs)
    .into()
}

fn wrap_card(mut parts: Vec<Node>, state: &DailyWidgets, compact: bool, env: &Env) -> Node {
    if let Some(problem) = &state.screen.problem {
        parts.push(problem_bar(problem, compact, env));
    }
    column(parts).gap(Size::S).grow().into()
}

pub fn render(state: &DailyWidgets, widget_id: &str, env: &Env) -> Node {
    match widget_id {
        WIDGET_TODAY => today_card(state, env),
        WIDGET_WATER => water_card(state, env),
        WIDGET_HABITS => habits_card(state, env),
        WIDGET_STREAK => streak_card(state, env),
        WIDGET_NOTE => note_card(state, env),
        WIDGET_SUN => sun_card(state, env),
        WIDGET_YEAR => year_card(state, env),
        _ => empty(env.t("widget.unknown")).kind(EmptyKind::Failed).into(),
    }
}

fn today_card(state: &DailyWidgets, env: &Env) -> Node {
    let compact = is_compact(env);
    let local_ms = state.local_ms(env);
    let (days, hour, _) = local_clock(local_ms);
    let (_, month, day) = civil_from_days(days);
    let weekday = iso_weekday(days);
    let date_text = if compact {
        env.tf(
            "today.dateShort",
            &[
                ("month", &month),
                ("day", &day),
                ("weekdayShort", &env.t(weekday_key(weekday, true))),
            ],
        )
    } else {
        env.tf(
            "today.date",
            &[
                ("month", &env.t(month_key(month))),
                ("day", &day),
                ("weekday", &env.t(weekday_key(weekday, false))),
            ],
        )
    };
    let greeting = Greeting::of_hour(hour);
    let today_key = day_key_from_days(days);
    let cups = state.cups_on(&today_key);
    let goal = state.goal();
    let names = state.raw_habit_names(env);
    let total_habits = names.len();
    let done_habits = state
        .habits
        .get(&today_key)
        .map_or(0, |done| done.iter().filter(|at| (**at as usize) < total_habits).count());
    let streak = streak_length(&state.checkins, days);
    let summary = if compact {
        env.tf(
            "today.summaryShort",
            &[
                ("cups", &cups),
                ("goal", &goal),
                ("done", &done_habits),
                ("total", &total_habits),
            ],
        )
    } else if streak > 0 {
        env.tf(
            "today.summaryStreak",
            &[
                ("cups", &cups),
                ("goal", &goal),
                ("done", &done_habits),
                ("total", &total_habits),
                ("streak", &streak),
            ],
        )
    } else {
        env.tf(
            "today.summary",
            &[
                ("cups", &cups),
                ("goal", &goal),
                ("done", &done_habits),
                ("total", &total_habits),
            ],
        )
    };

    let clock = time_text(Clock::now(String::new()))
    .size(if compact { Size::L } else { Size::Xl });

    let foot = row([
        Node::from(icon(greeting.icon()).tone(Tone::Accent)),
        column([
            Node::from(text(env.t(greeting.text_key())).lines(1)),
            text(summary).dim().size(Size::S).lines(2).into(),
        ])
        .gap(Size::Xs)
        .grow()
        .into(),
    ])
    .align(Align::Center)
    .gap(Size::S);

    wrap_card(
        vec![
            text(date_text).dim().size(Size::S).lines(1).into(),
            clock.into(),
            foot.into(),
        ],
        state,
        compact,
        env,
    )
}

fn water_card(state: &DailyWidgets, env: &Env) -> Node {
    let compact = is_compact(env);
    let (days, _, _) = local_clock(state.local_ms(env));
    let today_key = day_key_from_days(days);
    let cups = state.cups_on(&today_key);
    let goal = state.goal();
    let reached = cups >= goal;

    let mut goal_btn = named_button(
        env.tf("water.cups", &[("cups", &cups), ("goal", &goal)]),
        env.tf("water.goalHint", &[("goal", &goal)]),
    )
    .ghost()
    .on(Act::CycleWaterGoal);
    goal_btn.size = Size::S;
    if reached {
        goal_btn.tone = Tone::Good;
    }

    let ratio = (f64::from(cups) / f64::from(goal.max(1))).clamp(0.0, 1.0);
    let bar = progress(env.t("water.title"), Amount::Value(ratio)).tone(if reached {
        Tone::Good
    } else {
        Tone::Accent
    });

    let add = Button::icon_only("plus", env.t("water.add"))
        .primary()
        .disabled(cups >= MAX_CUPS)
        .on(Act::AddCup);
    let mut buttons = vec![Node::from(add)];
    if cups > 0 {
        buttons.push(
            Button::icon_only("minus", env.t("water.remove"))
                .ghost()
                .on(Act::RemoveCup)
                .into(),
        );
    }

    let mut parts = vec![
        head("droplets", crowded(env.t("water.title"), compact), Some(goal_btn.into())),
        row([
            Node::from(
                metric(cups)
                    .unit(env.t("water.unit"))
                    .size(if compact { Size::M } else { Size::L }),
            ),
            row(buttons).gap(Size::Xs).into(),
        ])
        .align(Align::Between)
        .gap(Size::Xs)
        .into(),
        bar.into(),
    ];

    if !compact {
        let foot_key = if cups == 0 {
            Some(("water.empty", Tone::Dim))
        } else if reached {
            Some(("water.done", Tone::Good))
        } else {
            None
        };
        if let Some((key, tone)) = foot_key {
            parts.push(text(env.t(key)).tone(tone).size(Size::S).lines(1).into());
        }
    }

    wrap_card(parts, state, compact, env)
}

fn habits_card(state: &DailyWidgets, env: &Env) -> Node {
    let width = env.frame().width;
    let compact = is_compact(env);
    let narrow_week = width > 0 && width < HABITS_WIDE_WIDTH;
    let (today_days, _, _) = local_clock(state.local_ms(env));
    let today_key = day_key_from_days(today_days);
    let raw_names = state.raw_habit_names(env);
    let shown_names = state.shown_habit_names(env);
    let week = week_days(today_days);

    let aside: Node = if state.screen.editing_habits {
        let mut tools = Vec::new();
        if raw_names.len() < MAX_HABITS {
            tools.push(Node::from(
                Button::icon_only("plus", env.t("habits.add"))
                    .ghost()
                    .on(Act::AddHabit),
            ));
        }
        tools.push(
            Button::icon_only("check", env.t("habits.done"))
                .primary()
                .on(Act::EditHabits(false))
                .into(),
        );
        row(tools).align(Align::Center).gap(Size::Xs).into()
    } else {
        let mut tools = Vec::new();
        if !compact && !(narrow_week && is_short(env)) {
            tools.push(Node::from(text(env.t("habits.thisWeek")).dim().size(Size::S)));
        }
        tools.push(
            Button::icon_only("pencil", env.t("habits.edit"))
                .ghost()
                .on(Act::EditHabits(true))
                .into(),
        );
        row(tools).align(Align::Center).gap(Size::Xs).into()
    };

    let mut rows: Vec<Node> = Vec::with_capacity(raw_names.len());
    let mut any_checked_this_week = false;

    let chips = narrow_week && is_short(env) && !state.screen.editing_habits;

    for (at, raw) in raw_names.iter().enumerate() {
        let shown = &shown_names[at];
        let idx = at as u8;
        if state.screen.editing_habits {
            let mut field = input(
                format!("habit-{at}"),
                env.tf("habits.inputName", &[("index", &(at + 1))]),
            )
            .value(raw.as_str())
            .placeholder(env.t("habits.placeholder"))
            .on(Act::RenameHabit(idx))
            .submit(Act::SubmitHabit(idx));
            field.max_chars = HABIT_NAME_MAX as u32;
            let mut line = vec![Node::from(field)];
            if raw_names.len() > 1 {
                line.push(
                    Button::icon_only(
                        "x",
                        env.tf("habits.removeOne", &[("name", shown)]),
                    )
                    .ghost()
                    .on(Act::RemoveHabit(idx))
                    .into(),
                );
            }
            rows.push(row(line).align(Align::Center).gap(Size::Xs).into());
        } else if chips {
            continue;
        } else if narrow_week {
            let done_today = state.is_habit_done(&today_key, idx);
            let week_done = week
                .iter()
                .filter(|day| {
                    let key = day_key_from_days(**day);
                    state.is_habit_done(&key, idx)
                })
                .count();
            if week_done > 0 {
                any_checked_this_week = true;
            }
            let mut check_btn = Button::icon_only(
                if done_today { "circle-check" } else { "circle" },
                env.tf("habits.toggleToday", &[("habit", shown)]),
            )
            .on(Act::ToggleHabit {
                day: today_key.clone(),
                habit: idx,
            });
            if done_today {
                check_btn.tone = Tone::Good;
            }
            rows.push(
                row([
                    Node::from(text(shown.as_str()).lines(1).grow()),
                    badge(env.tf("habits.weekCount", &[("done", &week_done)]))
                        .tone(if week_done > 0 { Tone::Accent } else { Tone::Dim })
                        .into(),
                    check_btn.into(),
                ])
                .align(Align::Center)
                .gap(Size::Xs)
                .into(),
            );
        } else {
            let mut line = vec![Node::from(text(shown.as_str()).size(Size::S).lines(1).grow())];
            for day_num in week {
                let day_str = day_key_from_days(day_num);
                let done = state.is_habit_done(&day_str, idx);
                if done {
                    any_checked_this_week = true;
                }
                let weekday = iso_weekday(day_num);
                let day_short = env.t(weekday_key(weekday, true));
                let day_full = env.t(weekday_key(weekday, false));
                let mut cell = named_button(
                    day_short,
                    env.tf("habits.toggle", &[("habit", shown), ("day", &day_full)]),
                )
                .disabled(day_num > today_days)
                .on(Act::ToggleHabit {
                    day: day_str,
                    habit: idx,
                });
                cell.size = Size::Xs;
                if done {
                    cell = cell.primary();
                } else {
                    cell = cell.ghost();
                }
                line.push(cell.into());
            }
            rows.push(row(line).align(Align::Center).gap(Size::Xs).into());
        }
    }

    if chips {
        let today = shown_names.iter().take(raw_names.len()).enumerate().map(|(at, shown)| {
            let idx = at as u8;
            let done = state.is_habit_done(&today_key, idx);
            any_checked_this_week |= done;
            let mut chip = named_button(shown.as_str(), env.tf("habits.toggleToday", &[("habit", shown)]))
                .on(Act::ToggleHabit { day: today_key.clone(), habit: idx });
            chip.size = Size::Xs;
            Node::from(if done { chip.primary() } else { chip })
        });
        let today: Vec<Node> = today.collect();
        rows.extend(today.chunks(2).map(|pair| row(pair.to_vec()).align(Align::Center).gap(Size::Xs).into()));
    }

    let mut parts = vec![
        head("repeat", env.t("habits.title"), Some(aside)),
        column(rows).gap(Size::Xs).into(),
    ];
    if !state.screen.editing_habits && !any_checked_this_week && !compact && !is_short(env) {
        parts.push(text(env.t("habits.empty")).dim().size(Size::S).lines(1).into());
    }

    wrap_card(parts, state, compact, env)
}

fn streak_card(state: &DailyWidgets, env: &Env) -> Node {
    let compact = is_compact(env);
    let (today_days, _, _) = local_clock(state.local_ms(env));
    let today_key = day_key_from_days(today_days);
    let checked_today = state.checkins.contains(&today_key);
    let streak = streak_length(&state.checkins, today_days);
    let streak_key = if streak == 1 {
        "streak.one"
    } else {
        "streak.many"
    };
    let count_badge = badge(env.tf(streak_key, &[("days", &streak)])).tone(if streak > 0 {
        Tone::Good
    } else {
        Tone::Dim
    });

    let days = last_days(today_days, STREAK_HEAT_DAYS);
    let first_day = days.first().cloned().unwrap_or_else(|| today_key.clone());
    let values = days
        .iter()
        .map(|day| if state.checkins.contains(day) { 1.0 } else { 0.0 });
    let heat = chart(env.t("streak.chart"), ChartKind::Heat)
        .first_day(first_day)
        .series(series(env.t("streak.title"), values))
        .no_axes()
        .legend(false);

    let action_label = if checked_today {
        env.t("streak.checked")
    } else {
        env.t("streak.checkIn")
    };
    let mut action_btn = if compact {
        Button::icon_only(
            if checked_today { "check" } else { "flame" },
            action_label,
        )
    } else {
        named_button(action_label, env.t("streak.checkIn")).icon(if checked_today {
            "check"
        } else {
            "flame"
        })
    }
    .on(Act::ToggleCheckin);
    action_btn.size = Size::S;
    if checked_today {
        action_btn = action_btn.ghost();
        action_btn.tone = Tone::Good;
    } else {
        action_btn = action_btn.primary();
    }

    let mut parts = vec![head("flame", crowded(env.t("streak.title"), compact), Some(count_badge.into()))];
    if !is_short(env) {
        if !compact && state.checkins.is_empty() {
            parts.push(text(env.t("streak.empty")).dim().size(Size::S).lines(1).into());
        }
        parts.push(heat.into());
    }
    parts.push(action_btn.into());

    wrap_card(parts, state, compact, env)
}

fn note_card(state: &DailyWidgets, env: &Env) -> Node {
    let compact = is_compact(env);
    let tall = env.frame().height == 0 || env.frame().height >= TALL_HEIGHT;
    let char_count = state.note.chars().count();

    let aside = if state.note.is_empty() {
        if compact {
            None
        } else {
            Some(text(env.t("note.empty")).dim().size(Size::S).into())
        }
    } else {
        let mut tools = Vec::new();
        if !compact && char_count >= NOTE_MAX - 200 {
            tools.push(Node::from(
                text(env.tf("note.count", &[("count", &char_count), ("max", &NOTE_MAX)]))
                    .dim()
                    .size(Size::S),
            ));
        }
        tools.push(
            Button::icon_only("trash-2", env.t("note.clear"))
                .confirm(env.t("note.clearConfirm"))
                .on(Act::ClearNote)
                .into(),
        );
        Some(row(tools).align(Align::Center).gap(Size::Xs).into())
    };

    let (fewest, most) = if tall { (4, 8) } else { (2, 4) };
    let area = textarea("note", env.t("note.title"))
        .value(state.note.as_str())
        .placeholder(env.t("note.placeholder"))
        .lines(fewest, most)
        .max_chars(NOTE_MAX as u32)
        .on(Act::SetNote);

    let mut parts = vec![
        head("sticky-note", env.t("note.title"), aside),
        area.into(),
    ];
    if state.screen.unsaved {
        let words = text(env.t("note.unsaved"));
        parts.push(words.tone(Tone::Danger).size(Size::S).lines(2).into());
    }
    wrap_card(parts, state, compact, env)
}

fn sun_card(state: &DailyWidgets, env: &Env) -> Node {
    let compact = is_compact(env);
    let utc_ms = env.now_ms() as i64;
    let offset_min = state.utc_offset_minutes(env);
    let place = sun_place(state.sun_city.as_deref(), None);
    let clock = zoned_clock(utc_ms, place.city, offset_min);
    let day = sun_day(clock, place.latitude, place.longitude);
    let span = (day.set - day.rise).max(1.0);
    let along = ((f64::from(clock.minute) - day.rise) / span).clamp(0.0, 1.0);
    let is_up = f64::from(clock.minute) >= day.rise && f64::from(clock.minute) <= day.set;

    let place_label = match place.city {
        Some(city) => env.t(city.text_key),
        None => env.t("sun.guess"),
    };

    let system_item = menu_item("system", env.t("sun.followSystem"))
        .checked(state.sun_city.is_none())
        .on(Act::PickSunCity(None));
    let city_items = CITIES.iter().map(|city| {
        menu_item(city.id, env.t(city.text_key))
            .checked(state.sun_city.as_deref() == Some(city.id))
            .on(Act::PickSunCity(Some(city.id.to_owned())))
    });
    let picker = menu(env.t("sun.chooseCity"), [system_item])
        .group("", city_items)
        .label(place_label)
        .size(Size::S)
        .search();

    let state_badge = badge(env.t(if is_up { "sun.up" } else { "sun.down" })).tone(if is_up {
        Tone::Warn
    } else {
        Tone::Dim
    });

    let daylight = progress(env.t("sun.daylight"), Amount::Value(along)).tone(if is_up {
        Tone::Warn
    } else {
        Tone::Dim
    });

    let rise_text = minutes_text(day.rise);
    let set_text = minutes_text(day.set);

    let (aside, times_row) = if compact {
        let times = row([
            Node::from(text(rise_text).size(Size::S)),
            text(set_text).dim().size(Size::S).into(),
        ]);
        (Node::from(picker), times)
    } else {
        let times = row([
            Node::from(text(format!("{} {rise_text}", env.t("sun.sunrise"))).size(Size::S)),
            picker.into(),
            text(format!("{} {set_text}", env.t("sun.sunset")))
                .dim()
                .size(Size::S)
                .into(),
        ]);
        (state_badge.into(), times)
    };
    let times_row = times_row.align(Align::Between).gap(Size::Xs);

    wrap_card(
        vec![
            head("sunrise", if compact { "" } else { env.t("sun.title") }, Some(aside)),
            daylight.into(),
            times_row.into(),
        ],
        state,
        compact,
        env,
    )
}

fn year_card(state: &DailyWidgets, env: &Env) -> Node {
    let compact = is_compact(env);
    let stats = year_stats(state.local_ms(env));
    let year_label = stats.year.to_string();

    let mut months = progress(
        env.tf("year.progress", &[("year", &stats.year)]),
        Amount::Value(stats.ratio),
    )
    .tone(Tone::Accent);
    months.style = ProgressStyle::Cells(12);

    let value = metric(stats.percent)
        .unit("%")
        .size(if compact { Size::M } else { Size::L });

    wrap_card(
        vec![
            head("hourglass", &year_label, None),
            value.into(),
            months.into(),
            text(env.tf("year.daysLeft", &[("days", &stats.days_left)]))
                .dim()
                .size(Size::S)
                .lines(1)
                .into(),
        ],
        state,
        compact,
        env,
    )
}
