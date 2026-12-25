use fuyu_plugin::view::{
    Align, Amount, Button, Clock, EmptyKind, InputKind, List, Opt, Size, Tone, badge, button,
    choice, column, empty, icon, input, metric, progress, row, row_item, text, time_text, toggle,
};
use fuyu_plugin::{Env, Node};

use crate::model::{
    BREAK_SNOOZE_MINUTES, BreakIcon, BreakItem, CoreKind, MAX_BREAKS, PauseReason,
    Target, Tracker, is_water_goal_met, should_reset_on_away,
};
use crate::settings::Config;
use crate::{Act, HealthReminders};

pub const BREAK_NAME_INPUT: &str = "break-name";
pub const BREAK_MINUTES_INPUT: &str = "break-minutes";

pub fn main_page(plugin: &HealthReminders, env: &Env) -> Node {
    let cfg = Config::from_env(env);
    let now = env.now_ms();
    let mut blocks: Vec<Node> = vec![header(plugin, &cfg, env)];

    if !plugin.problem.is_empty() {
        blocks.push(problem_card(&plugin.problem, env));
    }

    let eye_resting = cfg.eye_enabled
        && plugin.eye_resting_until.is_some_and(|until| until > now);
    if eye_resting && let Some(until) = plugin.eye_resting_until {
        blocks.push(eye_rest_card(until, &cfg, env));
    } else {
        let due = plugin.active_due(&cfg);
        if let Some(first) = due.first() {
            blocks.push(due_card(plugin, first, due.len().saturating_sub(1), &cfg, env));
        }
    }

    let any_core = cfg.sedentary_enabled || cfg.water_enabled || cfg.eye_enabled;
    let any_break = plugin.custom_breaks.iter().any(|item| item.enabled);
    if !any_core && !any_break && !plugin.draft.open {
        let actions = row([
            Node::from(button(env.t("page.openSettings")).primary().on(Act::OpenSettings)),
            button(env.t("breaks.add")).icon("plus").on(Act::ToggleAddBreak).into(),
        ])
        .gap(Size::S)
        .wrap();
        blocks.push(
            column([
                Node::from(
                    empty(env.t("page.allDisabled"))
                        .icon("heart-pulse")
                        .kind(EmptyKind::Nothing),
                ),
                actions.into(),
            ])
            .gap(Size::S)
            .into(),
        );
    } else {
        if cfg.sedentary_enabled {
            blocks.push(sedentary_card(plugin, &cfg, now, env));
        }
        if cfg.water_enabled {
            blocks.push(water_card(plugin, &cfg, now, env));
        }
        if cfg.eye_enabled {
            blocks.push(eye_card(plugin, &cfg, now, eye_resting, env));
        }
        blocks.push(breaks_section(plugin, now, env, false));
    }

    column(blocks).gap(Size::S).into()
}

pub fn breaks_settings_page(plugin: &HealthReminders, env: &Env) -> Node {
    let now = env.now_ms();
    let mut blocks: Vec<Node> = Vec::new();
    if !plugin.problem.is_empty() {
        blocks.push(problem_card(&plugin.problem, env));
    }
    blocks.push(breaks_section(plugin, now, env, true));
    column(blocks).gap(Size::M).into()
}

pub fn widget_view(plugin: &HealthReminders, env: &Env) -> Node {
    let cfg = Config::from_env(env);
    let now = env.now_ms();
    let frame = env.frame();
    let compact = frame.width > 0 && frame.width <= 150;
    let any_core = cfg.sedentary_enabled || cfg.water_enabled || cfg.eye_enabled;
    let any_break = plugin.custom_breaks.iter().any(|item| item.enabled);

    if !any_core && !any_break {
        return empty(env.t("widget.allOff")).icon("heart-pulse").into();
    }

    if compact {
        let mut items: Vec<Node> = Vec::new();
        if cfg.water_enabled {
            items.push(
                metric(plugin.cups_today)
                    .unit(env.t("widget.cupsUnit"))
                    .caption(env.tf("widget.cupsCaption", &[("goal", &cfg.water_goal_cups)]))
                    .size(Size::M)
                    .into(),
            );
            items.push(button(env.t("action.addCup")).primary().on(Act::Water(1)).into());
        } else if let Some(first) = plugin.active_due(&cfg).into_iter().next() {
            items.push(badge(due_short_label(plugin, &first, env)).tone(Tone::Warn).into());
            items.push(primary_due_button(&first, env).into());
        } else if let Some((_, left)) = plugin.next_upcoming(&cfg, now) {
            let clock = if plugin.is_paused() {
                Clock::Held(left)
            } else {
                Clock::Countdown(now.saturating_add(left))
            };
            items.push(text(env.t("widget.nextCaption")).dim().size(Size::Xs).into());
            items.push(time_text(clock).size(Size::M).into());
        }
        return column(items).gap(Size::Xs).into();
    }

    let mut blocks: Vec<Node> = Vec::new();
    let due = plugin.active_due(&cfg);
    if let Some(first) = due.first() {
        blocks.push(due_card(plugin, first, due.len().saturating_sub(1), &cfg, env));
    }

    let mut summary_row: Vec<Node> = Vec::new();
    if cfg.water_enabled {
        summary_row.push(
            metric(format!("{}/{}", plugin.cups_today, cfg.water_goal_cups))
                .caption(env.t("kind.water"))
                .size(Size::S)
                .into(),
        );
    }
    if cfg.sedentary_enabled {
        let sed_left = plugin.sedentary.remaining(now, cfg.sedentary_interval_ms());
        let sed_clock = if plugin.is_paused() || plugin.sedentary.is_due() {
            Clock::Held(sed_left)
        } else {
            Clock::Countdown(now.saturating_add(sed_left))
        };
        summary_row.push(
            column([
                Node::from(text(env.t("kind.sedentary")).dim().size(Size::Xs)),
                time_text(sed_clock).size(Size::M).into(),
            ])
            .into(),
        );
    }
    if cfg.eye_enabled {
        let eye_left = if let Some(until) = plugin.eye_resting_until.filter(|u| *u > now) {
            until.saturating_sub(now)
        } else {
            plugin.eye.remaining(now, cfg.eye_interval_ms())
        };
        let eye_clock = if plugin.is_paused() || plugin.eye.is_due() {
            Clock::Held(eye_left)
        } else {
            Clock::Countdown(now.saturating_add(eye_left))
        };
        summary_row.push(
            column([
                Node::from(text(env.t("kind.eye")).dim().size(Size::Xs)),
                time_text(eye_clock).size(Size::M).into(),
            ])
            .into(),
        );
    }
    if !summary_row.is_empty() {
        blocks.push(row(summary_row).gap(Size::M).wrap().into());
    }

    let mut actions: Vec<Node> = Vec::new();
    if cfg.water_enabled {
        actions.push(button(env.t("action.addCup")).icon("glass-water").on(Act::Water(1)).into());
    }
    if cfg.sedentary_enabled {
        actions.push(button(env.t("action.stoodUp")).icon("person-standing").on(Act::Stand).into());
    }
    if cfg.eye_enabled {
        let resting = plugin.eye_resting_until.is_some_and(|u| u > now);
        if resting {
            actions.push(button(env.t("action.restDone")).primary().on(Act::CompleteEyeRest).into());
        } else {
            actions.push(button(env.t("action.startRest")).icon("eye").on(Act::StartEyeRest).into());
        }
    }
    if !actions.is_empty() {
        blocks.push(row(actions).gap(Size::Xs).wrap().into());
    }

    column(blocks).gap(Size::S).into()
}

fn header(plugin: &HealthReminders, cfg: &Config, env: &Env) -> Node {
    let mut left: Vec<Node> = vec![
        icon("heart-pulse").tone(Tone::Good).into(),
        text(env.t("page.title")).bold().grow().into(),
    ];
    if let Some(reason) = plugin.pause_reason() {
        let label = match reason {
            PauseReason::Manual => env.t("status.manual"),
            PauseReason::Locked if should_reset_on_away(cfg) => env.t("status.lockedReset"),
            PauseReason::Locked => env.t("status.locked"),
            PauseReason::Sleeping => env.t("status.sleeping"),
        };
        left.push(badge(label).tone(Tone::Warn).into());
    }
    let pause_btn = if plugin.manual_paused {
        Button::icon_only("play", env.t("page.resume")).on(Act::SetPaused(false))
    } else {
        Button::icon_only("pause", env.t("page.pause")).on(Act::SetPaused(true))
    };
    let settings_btn = Button::icon_only("settings", env.t("page.settings")).on(Act::OpenSettings);
    row([
        Node::from(row(left).gap(Size::Xs).align(Align::Center).grow()),
        row([pause_btn, settings_btn]).gap(Size::Xs).into(),
    ])
    .align(Align::Between)
    .into()
}

fn problem_card(message: &str, env: &Env) -> Node {
    row([
        Node::from(text(message).tone(Tone::Danger).size(Size::S).lines(2).grow()),
        button(env.t("page.dismissProblem")).ghost().on(Act::ClearProblem).into(),
    ])
    .gap(Size::S)
    .align(Align::Center)
    .card()
    .into()
}

fn eye_rest_card(until: u64, cfg: &Config, env: &Env) -> Node {
    let from = until.saturating_sub(cfg.eye_rest_ms());
    let top = row([
        Node::from(icon("eye").tone(Tone::Accent)),
        text(env.t("status.resting")).bold().grow().into(),
        time_text(Clock::Countdown(until)).size(Size::M).tone(Tone::Accent).into(),
    ])
    .gap(Size::Xs)
    .align(Align::Center);
    column([
        Node::from(top),
        progress(env.t("status.resting"), Amount::Span { from, until }).tone(Tone::Accent).into(),
        text(env.tf("due.eyeBody", &[("sec", &cfg.eye_rest_seconds)])).dim().size(Size::S).lines(2).into(),
        row([button(env.t("action.restDone")).primary().on(Act::CompleteEyeRest)]).wrap().into(),
    ])
    .gap(Size::Xs)
    .card()
    .into()
}

fn due_card(
    plugin: &HealthReminders,
    target: &Target,
    extra_count: usize,
    cfg: &Config,
    env: &Env,
) -> Node {
    let (title, body, snooze_min) = match target {
        Target::Core(CoreKind::Sedentary) => (
            env.t("due.sedentaryTitle").to_owned(),
            env.tf("due.sedentaryBody", &[("min", &cfg.sedentary_interval_minutes)]),
            cfg.sedentary_snooze_minutes,
        ),
        Target::Core(CoreKind::Water) => (
            env.t("due.waterTitle").to_owned(),
            env.tf("due.waterBody", &[("cups", &plugin.cups_today), ("goal", &cfg.water_goal_cups)]),
            cfg.water_snooze_minutes,
        ),
        Target::Core(CoreKind::Eye) => (
            env.t("due.eyeTitle").to_owned(),
            env.tf("due.eyeBody", &[("sec", &cfg.eye_rest_seconds)]),
            cfg.eye_snooze_minutes,
        ),
        Target::Break(id) => {
            let name = plugin.break_display_name(id, env);
            let body = plugin.break_prompt(id, env);
            (name, body, BREAK_SNOOZE_MINUTES)
        }
    };

    let mut head: Vec<Node> = vec![
        icon("bell-ring").tone(Tone::Warn).into(),
        text(title).bold().grow().into(),
    ];
    if extra_count > 0 {
        head.push(badge(env.tf("status.moreDue", &[("n", &extra_count)])).tone(Tone::Warn).into());
    }

    let mut actions: Vec<Node> = vec![primary_due_button(target, env).into()];
    if matches!(target, Target::Core(CoreKind::Eye)) {
        actions.push(button(env.t("action.restDone")).on(Act::CompleteEyeRest).into());
    }
    actions.push(
        button(env.tf("action.snooze", &[("min", &snooze_min)]))
            .on(Act::Snooze(target.timer_id()))
            .into(),
    );

    column([
        Node::from(row(head).gap(Size::Xs).align(Align::Center)),
        text(body).dim().size(Size::S).lines(2).into(),
        row(actions).gap(Size::Xs).wrap().into(),
    ])
    .gap(Size::Xs)
    .card()
    .into()
}

fn primary_due_button(target: &Target, env: &Env) -> Button {
    match target {
        Target::Core(CoreKind::Sedentary) => button(env.t("action.stoodUp")).primary().on(Act::Stand),
        Target::Core(CoreKind::Water) => button(env.t("action.addCup")).primary().on(Act::Water(1)),
        Target::Core(CoreKind::Eye) => button(env.t("action.startRest")).primary().on(Act::StartEyeRest),
        Target::Break(id) => button(env.t("action.dismiss")).primary().on(Act::DismissBreak(id.clone())),
    }
}

fn due_short_label(plugin: &HealthReminders, target: &Target, env: &Env) -> String {
    match target {
        Target::Core(CoreKind::Sedentary) => env.t("bar.sedentary").to_owned(),
        Target::Core(CoreKind::Water) => env.t("bar.water").to_owned(),
        Target::Core(CoreKind::Eye) => env.t("bar.eye").to_owned(),
        Target::Break(id) => plugin.break_display_name(id, env),
    }
}

fn slot_value_node(slot: &Tracker, interval_ms: u64, now: u64, paused: bool, env: &Env) -> Node {
    if slot.is_due() {
        return badge(env.t("status.due")).tone(Tone::Warn).into();
    }
    let left = slot.remaining(now, interval_ms);
    if paused {
        return time_text(Clock::Held(left)).tone(Tone::Dim).into();
    }
    if slot.is_snoozed()
        && let Some(until) = slot.snoozed_until
    {
        return row([
            Node::from(badge(env.t("status.snoozed")).tone(Tone::Info)),
            time_text(Clock::Countdown(until)).into(),
        ])
        .gap(Size::Xs)
        .align(Align::Center)
        .into();
    }
    if let Some(until) = slot.deadline(interval_ms) {
        time_text(Clock::Countdown(until)).into()
    } else {
        time_text(Clock::Held(left)).into()
    }
}

fn slot_amount(slot: &Tracker, interval_ms: u64, snooze_ms: u64, now: u64, paused: bool) -> Amount {
    if slot.is_due() {
        return Amount::Value(1.0);
    }
    if !paused && let Some((from, until)) = slot.span(interval_ms, snooze_ms) {
        return Amount::Span { from, until };
    }
    let elapsed = slot.live_elapsed(now, interval_ms) as f64;
    Amount::Value((elapsed / interval_ms.max(1) as f64).clamp(0.0, 1.0))
}

fn sedentary_card(plugin: &HealthReminders, cfg: &Config, now: u64, env: &Env) -> Node {
    let interval = cfg.sedentary_interval_ms();
    let paused = plugin.is_paused();
    let top = row([
        Node::from(icon("person-standing").tone(Tone::Accent)),
        text(env.t("kind.sedentary")).bold().grow().into(),
        slot_value_node(&plugin.sedentary, interval, now, paused, env),
    ])
    .gap(Size::Xs)
    .align(Align::Center);

    let amount = slot_amount(&plugin.sedentary, interval, cfg.sedentary_snooze_ms(), now, paused);
    let meta = if should_reset_on_away(cfg) {
        env.tf("meta.sedentaryReset", &[("stands", &plugin.stands_today), ("idle", &cfg.idle_reset_minutes)])
    } else {
        env.tf("meta.sedentaryPause", &[("stands", &plugin.stands_today)])
    };
    let bottom = row([
        Node::from(text(meta).dim().size(Size::S).lines(2).grow()),
        button(env.t("action.stoodUp")).on(Act::Stand).into(),
    ])
    .gap(Size::S)
    .align(Align::Center)
    .wrap();

    column([
        Node::from(top),
        progress(env.t("kind.sedentary"), amount).into(),
        bottom.into(),
    ])
    .gap(Size::Xs)
    .card()
    .into()
}

fn water_card(plugin: &HealthReminders, cfg: &Config, now: u64, env: &Env) -> Node {
    let goal_met = is_water_goal_met(plugin.cups_today, cfg);
    let muted = goal_met && cfg.water_quiet_after_goal;
    let right: Node = if plugin.water.is_due() && !muted {
        badge(env.t("status.due")).tone(Tone::Warn).into()
    } else {
        text(format!("{}/{}", plugin.cups_today, cfg.water_goal_cups))
            .bold()
            .tone(if goal_met { Tone::Good } else { Tone::Plain })
            .into()
    };
    let top = row([
        Node::from(icon("glass-water").tone(Tone::Info)),
        text(env.t("kind.water")).bold().grow().into(),
        right,
    ])
    .gap(Size::Xs)
    .align(Align::Center);

    let ratio = (f64::from(plugin.cups_today) / f64::from(cfg.water_goal_cups.max(1))).clamp(0.0, 1.0);
    let ml = plugin.cups_today.saturating_mul(cfg.water_cup_ml);
    let meta = if muted {
        env.t("meta.waterGoalDone").to_owned()
    } else {
        env.tf(
            "meta.waterProgress",
            &[("cups", &plugin.cups_today), ("goal", &cfg.water_goal_cups), ("ml", &ml)],
        )
    };
    let mut actions: Vec<Node> = Vec::new();
    if plugin.cups_today > 0 {
        actions.push(Button::icon_only("minus", env.t("action.minusCup")).on(Act::Water(-1)).into());
    }
    actions.push(button(env.t("action.addCup")).on(Act::Water(1)).into());
    let bottom = row([
        Node::from(text(meta).dim().size(Size::S).lines(2).grow()),
        row(actions).gap(Size::Xs).into(),
    ])
    .gap(Size::S)
    .align(Align::Center)
    .wrap();

    let mut card_nodes: Vec<Node> = vec![
        top.into(),
        progress(env.t("kind.water"), Amount::Value(ratio))
            .tone(if goal_met { Tone::Good } else { Tone::Info })
            .into(),
        bottom.into(),
    ];
    if !muted && !plugin.water.is_due() {
        let left = plugin.water.remaining(now, cfg.water_interval_ms());
        let clock = if plugin.is_paused() {
            Clock::Held(left)
        } else if let Some(until) = plugin.water.deadline(cfg.water_interval_ms()) {
            Clock::Countdown(until)
        } else {
            Clock::Held(left)
        };
        card_nodes.push(time_text(clock).size(Size::Xs).tone(Tone::Dim).into());
    }
    column(card_nodes).gap(Size::Xs).card().into()
}

fn eye_card(
    plugin: &HealthReminders,
    cfg: &Config,
    now: u64,
    eye_resting: bool,
    env: &Env,
) -> Node {
    let interval = cfg.eye_interval_ms();
    let paused = plugin.is_paused();
    let value: Node = if eye_resting && let Some(until) = plugin.eye_resting_until {
        time_text(Clock::Countdown(until)).tone(Tone::Accent).into()
    } else {
        slot_value_node(&plugin.eye, interval, now, paused, env)
    };
    let top = row([
        Node::from(icon("eye").tone(Tone::Good)),
        text(env.t("kind.eye")).bold().grow().into(),
        value,
    ])
    .gap(Size::Xs)
    .align(Align::Center);

    let amount = if eye_resting && let Some(until) = plugin.eye_resting_until {
        Amount::Span { from: until.saturating_sub(cfg.eye_rest_ms()), until }
    } else {
        slot_amount(&plugin.eye, interval, cfg.eye_snooze_ms(), now, paused)
    };
    let meta = env.tf("meta.eye", &[("rests", &plugin.eye_rests_today), ("sec", &cfg.eye_rest_seconds)]);
    let action_btn = if eye_resting {
        button(env.t("action.restDone")).primary().on(Act::CompleteEyeRest)
    } else {
        button(env.t("action.startRest")).on(Act::StartEyeRest)
    };
    let bottom = row([
        Node::from(text(meta).dim().size(Size::S).lines(2).grow()),
        action_btn.into(),
    ])
    .gap(Size::S)
    .align(Align::Center)
    .wrap();

    column([
        Node::from(top),
        progress(env.t("kind.eye"), amount).into(),
        bottom.into(),
    ])
    .gap(Size::Xs)
    .card()
    .into()
}

fn breaks_section(plugin: &HealthReminders, now: u64, env: &Env, always_expanded: bool) -> Node {
    let can_add = plugin.custom_breaks.len() < MAX_BREAKS;
    let add_btn = if plugin.draft.open {
        button(env.t("breaks.cancel")).ghost().on(Act::ToggleAddBreak)
    } else {
        button(env.t("breaks.add")).icon("plus").ghost().disabled(!can_add).on(Act::ToggleAddBreak)
    };
    let head = row([
        Node::from(text(env.t("breaks.section")).dim().size(Size::S).grow()),
        add_btn.into(),
    ])
    .align(Align::Center);

    let mut nodes: Vec<Node> = vec![head.into()];

    if plugin.draft.open {
        nodes.push(add_break_form(plugin, env));
    }

    if plugin.custom_breaks.is_empty() {
        if always_expanded || plugin.draft.open {
            nodes.push(text(env.t("breaks.empty")).dim().size(Size::S).into());
        }
    } else {
        let paused = plugin.is_paused();
        let rows = plugin.custom_breaks.iter().map(|item| break_row(item, now, paused, env));
        nodes.push(List::of("custom-breaks", rows).name(env.t("breaks.section")).into());
    }

    column(nodes).gap(Size::Xs).into()
}

fn break_row(item: &BreakItem, now: u64, paused: bool, env: &Env) -> fuyu_plugin::Row {
    let display_name = if item.name.trim().is_empty() {
        env.t(item.icon.default_name_key()).to_owned()
    } else {
        item.name.clone()
    };
    let interval = item.interval_ms();
    let meta: Node = if !item.enabled {
        text(env.t("status.paused")).dim().size(Size::S).into()
    } else if item.slot.is_due() {
        badge(env.t("status.due")).tone(Tone::Warn).into()
    } else {
        let left = item.slot.remaining(now, interval);
        let clock = if paused {
            Clock::Held(left)
        } else if let Some(until) = item.slot.deadline(interval) {
            Clock::Countdown(until)
        } else {
            Clock::Held(left)
        };
        row([
            Node::from(text(env.tf("meta.breakInterval", &[("min", &item.minutes)])).dim().size(Size::S)),
            time_text(clock).size(Size::S).into(),
        ])
        .gap(Size::S)
        .align(Align::Center)
        .into()
    };

    let mut r = row_item(item.id.clone(), display_name.clone())
        .lead(icon(item.icon.lucide()))
        .meta(meta)
        .trail(
            toggle(env.tf("breaks.toggle", &[("name", &display_name)]), item.enabled)
                .on(Act::ToggleBreak(item.id.clone())),
        );
    if item.enabled && item.slot.is_due() {
        r = r
            .trail(button(env.t("action.dismiss")).primary().on(Act::DismissBreak(item.id.clone())))
            .trail(
                button(env.tf("action.snooze", &[("min", &BREAK_SNOOZE_MINUTES)]))
                    .on(Act::Snooze(item.timer_id())),
            );
    } else if item.enabled {
        r = r.button(button(env.t("action.reset")).ghost().on(Act::DismissBreak(item.id.clone())));
    }
    r.trail(
        Button::icon_only("trash-2", env.t("breaks.delete"))
            .danger()
            .confirm(env.t("breaks.confirmDelete"))
            .on(Act::DeleteBreak(item.id.clone())),
    )
}

fn add_break_form(plugin: &HealthReminders, env: &Env) -> Node {
    let icon_opts = BreakIcon::ALL
        .into_iter()
        .map(|ic| Opt::new(ic.id(), env.t(ic.label_key())).icon(ic.lucide()));
    let mut nodes: Vec<Node> = vec![
        input(BREAK_NAME_INPUT, env.t("breaks.nameLabel"))
            .value(plugin.draft.name.as_str())
            .placeholder(env.t("breaks.namePlaceholder"))
            .on(Act::DraftName)
            .into(),
        input(BREAK_MINUTES_INPUT, env.t("breaks.minutesLabel"))
            .value(plugin.draft.minutes.as_str())
            .placeholder(env.t("breaks.minutesPlaceholder"))
            .kind(InputKind::Number)
            .on(Act::DraftMinutes)
            .submit(Act::SaveBreak)
            .into(),
        choice(env.t("breaks.iconLabel"), icon_opts)
            .pick(plugin.draft.icon.id())
            .on(Act::DraftIcon)
            .into(),
    ];
    if !plugin.draft.error.is_empty() {
        nodes.push(text(plugin.draft.error.as_str()).tone(Tone::Danger).size(Size::S).into());
    }
    nodes.push(
        row([
            Node::from(button(env.t("breaks.save")).primary().on(Act::SaveBreak)),
            button(env.t("breaks.cancel")).ghost().on(Act::ToggleAddBreak).into(),
        ])
        .gap(Size::S)
        .wrap()
        .into(),
    );
    column(nodes).gap(Size::Xs).card().into()
}
