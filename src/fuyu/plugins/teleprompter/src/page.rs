use fuyu_plugin::view::{
    Align, Button, Clock, EmptyKind, Node, Opt, Size, TimedFill, Tone, badge, button, column, empty, row, select,
    slider, text, time_text, timed_text,
};
use fuyu_plugin::{Env, Surface};

use crate::model::{
    FONT_MAX, FONT_MIN, PrompterScript, PrompterSettings, SPEED_MAX, SPEED_MIN, ScriptTimeline, TextAlignMode,
    build_timeline, fits_without_scrolling, format_duration, format_percent, scroll_duration_sec,
};
use crate::scripts_ui::{manager_body, notice_node};
use crate::{Act, Teleprompter};

fn stage_nodes(
    state: &Teleprompter,
    active: &PrompterScript,
    settings: &PrompterSettings,
    timeline: &ScriptTimeline,
    env: &Env,
) -> Node {
    let now = env.now_ms();
    let mut col = column(Vec::<Node>::new()).gap(Size::S);

    if let Some(until) = state.playback.countdown_until_ms.filter(|_| state.playback.playing) {
        let box_node = column([
            Node::from(text(env.t("stage.starting")).dim().size(Size::S)),
            time_text(Clock::Countdown(until)).size(Size::Xl).tone(Tone::Accent).into(),
        ])
        .gap(Size::Xs)
        .align(Align::Center)
        .card();
        col = col.push(box_node);
    } else if timeline.lines.is_empty() {
        col = col.push(empty(env.t("meta.noScroll")).icon("scroll-text"));
    } else {
        let playhead = state.playback.playhead(now, timeline.total_ms, settings.loop_playback);
        let mut shown = timed_text(active.title.as_str(), timeline.timed_lines(), playhead)
            .rows(settings.visible_lines)
            .size(settings.view_font_size())
            .fill(TimedFill::Whole)
            .on_pick(Act::SeekLine)
            .on_now(Act::TimedNow);
        if settings.align == TextAlignMode::Center {
            shown = shown.center();
        }
        col = col.push(shown);
    }

    let mut badges = Vec::<Node>::new();
    if state.playback.playing && settings.pause_on_hover && state.playback.hover_paused && !state.playback.is_counting_down() {
        badges.push(badge(env.t("stage.hoverPaused")).tone(Tone::Info).into());
    }
    if state.playback.ended && !state.playback.playing {
        badges.push(badge(env.t("stage.ended")).tone(Tone::Warn).into());
    }
    if !badges.is_empty() {
        col = col.push(row(badges).gap(Size::Xs).wrap());
    }

    if settings.show_progress && timeline.total_ms > 0 {
        let pos = state.playback.current_position_ms(now, timeline.total_ms, settings.loop_playback);
        let mut bar = slider(env.t("stage.progress"), 0.0, timeline.total_ms as f64, pos as f64)
            .step(1_000.0)
            .clock()
            .wheel(2_000.0)
            .on(Act::SeekSlider);
        if state.playback.is_walking(timeline.total_ms) {
            bar = bar.runs(now, 1.0);
        }
        col = col.push(bar);
    }

    col.into()
}

fn controls_row(state: &Teleprompter, settings: &PrompterSettings, timeline: &ScriptTimeline, env: &Env) -> Node {
    let play_label = if state.playback.playing { env.t("action.pause") } else { env.t("action.play") };
    let play_icon = if state.playback.playing { "pause" } else { "play" };
    let primary = row([
        Node::from(button(play_label).icon(play_icon).primary().on(Act::TogglePlay)),
        Button::icon_only("rotate-ccw", env.t("action.reset")).on(Act::Reset).into(),
        Button::icon_only("chevron-up", env.t("action.prevLine"))
            .disabled(timeline.lines.len() <= 1)
            .on(Act::NudgeLine(-1))
            .into(),
        Button::icon_only("chevron-down", env.t("action.nextLine"))
            .disabled(timeline.lines.len() <= 1)
            .on(Act::NudgeLine(1))
            .into(),
    ])
    .gap(Size::Xs)
    .align(Align::Center)
    .wrap();

    let speed_ctrl = row([
        Node::from(
            Button::icon_only("minus", env.t("action.slower"))
                .disabled(settings.speed <= SPEED_MIN)
                .on(Act::StepSpeed(-1)),
        ),
        text(env.tf("meta.speed", &[("n", &settings.speed)])).size(Size::S).into(),
        Button::icon_only("plus", env.t("action.faster"))
            .disabled(settings.speed >= SPEED_MAX)
            .on(Act::StepSpeed(1))
            .into(),
    ])
    .gap(Size::Xs)
    .align(Align::Center)
    .wrap();

    let font_ctrl = row([
        Node::from(
            Button::icon_only("a-arrow-down", env.t("action.smallerFont"))
                .disabled(settings.font_size <= FONT_MIN)
                .on(Act::StepFont(-1)),
        ),
        text(env.tf("meta.font", &[("n", &settings.font_size)])).size(Size::S).into(),
        Button::icon_only("a-arrow-up", env.t("action.largerFont"))
            .disabled(settings.font_size >= FONT_MAX)
            .on(Act::StepFont(1))
            .into(),
    ])
    .gap(Size::Xs)
    .align(Align::Center)
    .wrap();

    row([primary, speed_ctrl, font_ctrl])
        .gap(Size::S)
        .align(Align::Between)
        .wrap()
        .into()
}

pub fn island_page(state: &Teleprompter, env: &Env) -> Node {
    if state.managing {
        let top = row([
            Node::from(button(env.t("action.back")).icon("arrow-left").ghost().on(Act::CloseScripts)),
            text(env.t("page.manageTitle")).bold().grow().into(),
        ])
        .gap(Size::S)
        .align(Align::Center)
        .wrap();
        return column([Node::from(top), manager_body(state, env, false)]).gap(Size::Xs).into();
    }

    let mut parts = Vec::<Node>::new();

    if !state.loaded {
        parts.push(empty(env.t("empty.loading")).kind(EmptyKind::Loading).into());
        return column(parts).padded().into();
    }

    let settings = state.effective_settings(env);
    let Some(active) = state.active_script() else {
        if state.file_locked {
            parts.push(
                empty(env.t("error.unreadableTitle"))
                    .kind(EmptyKind::Failed)
                    .hint(env.t("error.unreadableHint"))
                    .action(button(env.t("action.retry")).icon("refresh-cw").on(Act::RetryLoad))
                    .into(),
            );
            return column(parts).gap(Size::S).padded().into();
        }
        if let Some(note) = notice_node(state, env) {
            parts.push(note);
        }
        parts.push(
            empty(env.t("empty.title"))
                .icon("scroll-text")
                .hint(env.t("empty.note"))
                .action(button(env.t("action.addScript")).icon("plus").primary().on(Act::StartAddFromEmpty))
                .into(),
        );
        let more = row([
            button(env.t("empty.goSettings")).on(Act::OpenSettings),
            button(env.t("empty.loadSample")).on(Act::RestoreSample),
        ])
        .gap(Size::S)
        .wrap();
        parts.push(more.into());
        return column(parts).gap(Size::S).padded().into();
    };

    if state.sample {
        let banner = row([
            Node::from(text(env.t("sample.notice")).dim().size(Size::S).grow()),
            button(env.t("sample.edit")).ghost().on(Act::OpenScripts).into(),
        ])
        .gap(Size::S)
        .align(Align::Center)
        .wrap();
        parts.push(banner.into());
    }

    let timeline = build_timeline(&active.body, &settings);
    let est_sec = scroll_duration_sec(timeline.distance_px, settings.speed);
    let prog = state.playback.progress(env.now_ms(), timeline.total_ms, settings.loop_playback);
    let meta_text = if fits_without_scrolling(&active.body, est_sec) {
        env.t("meta.noScroll").to_owned()
    } else {
        format!("{} · {}", format_percent(prog), format_duration(est_sec))
    };

    let picker: Node = if state.scripts.len() > 1 {
        let options = state.scripts.iter().map(|item| Opt::new(item.id.as_str(), item.title.as_str()));
        select(env.t("page.switchScript"), options)
            .value(active.id.as_str())
            .on(Act::SelectPicked)
            .into()
    } else {
        text(active.title.as_str()).bold().lines(1).grow().into()
    };

    let pop_out = Button::icon_only("external-link", env.t("window.popOut"));
    let head = row([
        picker,
        text(meta_text).dim().size(Size::S).into(),
        pop_out.on(Act::PopOut).disabled(state.window_open).into(),
        Button::icon_only("list", env.t("action.manageScripts")).on(Act::OpenScripts).into(),
        Button::icon_only("settings", env.t("action.settings")).on(Act::OpenSettings).into(),
    ])
    .gap(Size::S)
    .align(Align::Center)
    .wrap();
    parts.push(head.into());

    if state.window_open {
        let away = column([
            Node::from(text(env.t("window.away")).dim()),
            button(env.t("window.popIn")).on(Act::PopIn).into(),
        ])
        .gap(Size::S)
        .align(Align::Center)
        .card();
        parts.push(away.into());
    } else {
        parts.push(stage_nodes(state, active, &settings, &timeline, env));
    }

    parts.push(controls_row(state, &settings, &timeline, env));

    if let Some(note) = notice_node(state, env) {
        parts.push(note);
    }

    column(parts).gap(Size::S).padded().into()
}

pub fn prompter_window(state: &Teleprompter, env: &Env) -> Node {
    let settings = state.effective_settings(env);
    let Some(active) = state.active_script() else {
        return column([Node::from(empty(env.t("empty.title")).icon("scroll-text"))]).padded().into();
    };
    let timeline = build_timeline(&active.body, &settings);
    let prog = state.playback.progress(env.now_ms(), timeline.total_ms, settings.loop_playback);
    let play_label = if state.playback.playing { env.t("action.pause") } else { env.t("action.play") };
    let play_icon = if state.playback.playing { "pause" } else { "play" };

    let head = row([
        Node::from(text(active.title.as_str()).bold().lines(1).grow()),
        text(format_percent(prog)).dim().size(Size::S).into(),
        Button::icon_only("rotate-ccw", env.t("action.reset")).on(Act::Reset).into(),
        Button::icon_only(play_icon, play_label).on(Act::TogglePlay).into(),
        Button::icon_only("minimize-2", env.t("window.popIn")).on(Act::PopIn).into(),
    ])
    .gap(Size::Xs)
    .align(Align::Center)
    .wrap();

    let mut parts = vec![
        Node::from(head),
        stage_nodes(state, active, &settings, &timeline, env),
        controls_row(state, &settings, &timeline, env),
    ];
    if let Some(note) = notice_node(state, env) {
        parts.push(note);
    }
    column(parts).gap(Size::S).padded().into()
}

pub fn settings_page(state: &Teleprompter, env: &Env) -> Node {
    manager_body(state, env, true)
}

pub fn view_for(state: &Teleprompter, surface: &Surface, env: &Env) -> Node {
    match surface.point {
        fuyu_plugin::Point::Window => prompter_window(state, env),
        fuyu_plugin::Point::Settings => settings_page(state, env),
        _ => island_page(state, env),
    }
}
