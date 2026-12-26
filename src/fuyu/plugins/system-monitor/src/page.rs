use fuyu_plugin::view::{
    Align, Amount, Button, ChartKind, EmptyKind, Figure, List, Node, Opt, Radius, Row, Size, Tone, badge, button,
    chart, choice, column, empty, icon, image, progress, row, row_item, series, text,
};
use fuyu_plugin::{Env, Point, Surface};

use crate::format::{format_bytes, format_gb, format_rate, format_uptime, recent_summary};
use crate::model::{
    CPU_TEMP_THRESHOLD, CPU_THRESHOLD, GPU_TEMP_THRESHOLD, GPU_THRESHOLD, GpuReading, Layout, MEMORY_THRESHOLD,
    MonitorConfig, MonitorSample, ProgramReading, ProgramsReading, Reading, SINGLE_COLUMN_BELOW, SortBy,
    battery_level, clamp_percent, is_two_columns, level_of, rows_for, short_gpu_name,
};
use crate::widgets::{render_network_widget, render_status_widget};
use crate::{Act, NETWORK_WIDGET_ID, PAGE_ID, PROGRAMS_LIST_ID, PageNotice, STATUS_WIDGET_ID, SystemMonitor};

fn notice_text(notice: &PageNotice, env: &Env) -> String {
    match notice {
        PageNotice::OpenFailed { macos: true, why } => env.tf("programs.openFailedMac", &[("why", why)]),
        PageNotice::OpenFailed { macos: false, why } => env.tf("programs.openFailedWindows", &[("why", why)]),
        PageNotice::OldTooLarge => env.t("notice.oldTooLarge").to_owned(),
        PageNotice::OldDamaged => env.t("notice.oldDamaged").to_owned(),
    }
}

fn notice_bar(notice: &PageNotice, env: &Env) -> Node {
    row([
        Node::from(icon("alert-circle").tone(Tone::Warn)),
        text(notice_text(notice, env)).tone(Tone::Warn).grow().into(),
        Button::icon_only("x", env.t("notice.dismiss"))
            .on(Act::DismissNotice)
            .into(),
    ])
    .align(Align::Center)
    .gap(Size::S)
    .wrap()
    .card()
    .into()
}

fn error_bar(why: &str, env: &Env) -> Node {
    row([
        Node::from(icon("alert-triangle").tone(Tone::Warn)),
        text(format!("{}: {why}", env.t("page.failed")))
            .tone(Tone::Warn)
            .grow()
            .into(),
        Button::icon_only("refresh-cw", env.t("page.refresh"))
            .on(Act::Refresh)
            .into(),
    ])
    .align(Align::Center)
    .gap(Size::S)
    .wrap()
    .card()
    .into()
}

fn initial_label(name: &str) -> String {
    match name.trim().chars().next() {
        Some(ch) if ch.is_ascii_alphabetic() => ch.to_ascii_uppercase().to_string(),
        Some(ch) => ch.to_string(),
        None => "•".to_owned(),
    }
}

fn cpu_card(state: &SystemMonitor, sample: &MonitorSample, env: &Env) -> Node {
    let pct = clamp_percent(sample.cpu_percent);
    let tone = level_of(Some(pct), CPU_THRESHOLD).to_tone();
    let ring = progress(env.t("cpu.title"), Amount::Value(pct / 100.0))
        .ring()
        .size(Size::L)
        .tone(tone)
        .center(Figure::Text(format!("{:.0}%", pct.round())));

    let model = if sample.cpu_model.trim().is_empty() {
        env.t("cpu.fallback").to_owned()
    } else {
        sample.cpu_model.trim().to_owned()
    };

    let mut badges: Vec<Node> = Vec::new();
    let core_count = sample.cores.len();
    if core_count == 1 {
        badges.push(badge(env.t("cpu.oneCore")).into());
    } else if core_count > 1 {
        badges.push(badge(env.tf("cpu.cores", &[("count", &core_count)])).into());
    }
    match &sample.cpu_temperature_c {
        Reading::Ok(temp) => {
            let t_tone = level_of(Some(*temp), CPU_TEMP_THRESHOLD).to_tone();
            badges.push(badge(format!("{:.0}°C", temp.round())).tone(t_tone).into());
        }
        Reading::Error(_) => {
            badges.push(badge(env.t("page.unreadable")).tone(Tone::Warn).into());
        }
        Reading::Pending | Reading::Unsupported | Reading::Absent => {}
    }

    let mut info_col: Vec<Node> = vec![
        text(env.t("cpu.title")).bold().into(),
        text(model).size(Size::S).dim().lines(1).into(),
    ];
    if !badges.is_empty() {
        info_col.push(row(badges).gap(Size::Xs).wrap().into());
    }

    let head = row([Node::from(ring), column(info_col).gap(Size::Xs).grow().into()])
        .align(Align::Center)
        .gap(Size::M)
        .wrap();

    let mut cpu_pts: Vec<f64> = state.history.points().iter().map(|p| clamp_percent(p.cpu)).collect();
    if cpu_pts.is_empty() {
        cpu_pts.push(pct);
    }
    let summary_line = recent_summary(&cpu_pts, |v| format!("{:.0}%", v.round()))
        .map(|(avg, peak)| env.tf("cpu.recent", &[("average", &avg), ("peak", &peak)]))
        .unwrap_or_default();

    let mut area = chart(env.t("chart.cpu"), ChartKind::Area)
        .series(series(env.t("cpu.title"), cpu_pts).tone(tone))
        .range(Some(0.0), Some(100.0))
        .unit("%")
        .digits(0)
        .height(64)
        .no_axes()
        .legend(false);
    if !summary_line.is_empty() {
        area = area.summary(summary_line.clone());
    }

    let mut parts: Vec<Node> = vec![head.into(), area.into()];
    if !summary_line.is_empty() {
        parts.push(text(summary_line).size(Size::Xs).dim().into());
    }
    if !sample.cores.is_empty() {
        let core_vals: Vec<f64> = sample.cores.iter().map(|&c| clamp_percent(c)).collect();
        let bars = chart(env.t("chart.cores"), ChartKind::Bars)
            .series(series(env.t("cpu.title"), core_vals))
            .range(Some(0.0), Some(100.0))
            .unit("%")
            .digits(0)
            .height(36)
            .no_axes()
            .legend(false);
        parts.push(bars.into());
    }

    column(parts).gap(Size::S).card().grow().into()
}

fn gpu_ok_card(state: &SystemMonitor, gpu: &GpuReading, env: &Env) -> Node {
    let pct = gpu.percent.map(clamp_percent);
    let tone = level_of(pct, GPU_THRESHOLD).to_tone();
    let center = match pct {
        Some(v) => format!("{:.0}%", v.round()),
        None => env.t("widget.placeholder").to_owned(),
    };
    let ring = progress(env.t("gpu.title"), Amount::Value(pct.unwrap_or(0.0) / 100.0))
        .ring()
        .size(Size::L)
        .tone(tone)
        .center(Figure::Text(center));

    let short = short_gpu_name(gpu.name.as_deref());
    let model = if short == "GPU" {
        env.t("gpu.fallback").to_owned()
    } else {
        short
    };

    let mut badges: Vec<Node> = Vec::new();
    if let Some(temp) = gpu.temperature_c {
        let t_tone = level_of(Some(temp), GPU_TEMP_THRESHOLD).to_tone();
        badges.push(badge(format!("{:.0}°C", temp.round())).tone(t_tone).into());
    }
    if let Some(power) = gpu.power_w {
        badges.push(badge(format!("{:.0} W", power.round())).into());
    }

    let mut info_col: Vec<Node> = vec![
        text(env.t("gpu.title")).bold().into(),
        text(model).size(Size::S).dim().lines(1).into(),
    ];
    if let Some(used) = gpu.memory_used_bytes {
        let head = if gpu.memory_shared {
            env.t("gpu.shared")
        } else {
            env.t("gpu.vram")
        };
        let mem_text = match gpu.memory_total_bytes.filter(|&t| t > 0) {
            Some(total) => format!("{head} {} / {}", format_bytes(used), format_bytes(total)),
            None => format!("{head} {} {}", format_bytes(used), env.t("gpu.vramUsed")),
        };
        info_col.push(text(mem_text).size(Size::Xs).dim().into());
    }
    if !badges.is_empty() {
        info_col.push(row(badges).gap(Size::Xs).wrap().into());
    }

    let head = row([Node::from(ring), column(info_col).gap(Size::Xs).grow().into()])
        .align(Align::Center)
        .gap(Size::M)
        .wrap();

    let mut parts: Vec<Node> = vec![head.into()];

    let mut gpu_pts: Vec<Option<f64>> = state
        .history
        .points()
        .iter()
        .map(|p| p.gpu.map(clamp_percent))
        .collect();
    if gpu_pts.iter().all(Option::is_none)
        && let Some(v) = pct
    {
        gpu_pts.push(Some(v));
    }
    if gpu_pts.iter().any(Option::is_some) {
        let area = chart(env.t("chart.gpu"), ChartKind::Area)
            .series(series(env.t("gpu.title"), gpu_pts).tone(tone))
            .range(Some(0.0), Some(100.0))
            .unit("%")
            .digits(0)
            .height(56)
            .no_axes()
            .legend(false);
        parts.push(area.into());
    }

    if !gpu.engines.is_empty() {
        let chips: Vec<Node> = gpu
            .engines
            .iter()
            .map(|engine| {
                let label = format!("{} {:.0}%", env.t(engine.id.text_key()), engine.percent.round());
                badge(label)
                    .tone(level_of(Some(engine.percent), GPU_THRESHOLD).to_tone())
                    .into()
            })
            .collect();
        parts.push(row(chips).gap(Size::Xs).wrap().into());
    }

    column(parts).gap(Size::S).card().grow().into()
}

fn gpu_card(state: &SystemMonitor, sample: &MonitorSample, env: &Env) -> Option<Node> {
    match &sample.gpu {
        Reading::Unsupported | Reading::Absent => None,
        Reading::Pending => Some(
            column([
                Node::from(text(env.t("gpu.title")).bold()),
                text(env.t("widget.placeholder")).dim().into(),
            ])
            .gap(Size::Xs)
            .card()
            .grow()
            .into(),
        ),
        Reading::Error(_) => Some(
            column([
                Node::from(text(env.t("gpu.title")).bold()),
                text(env.t("page.unreadable")).tone(Tone::Warn).into(),
            ])
            .gap(Size::Xs)
            .card()
            .grow()
            .into(),
        ),
        Reading::Ok(gpu) => Some(gpu_ok_card(state, gpu, env)),
    }
}

fn memory_card(sample: &MonitorSample, env: &Env) -> Node {
    let pct = clamp_percent(sample.memory_percent);
    let tone = level_of(Some(pct), MEMORY_THRESHOLD).to_tone();
    let used_gb = format_gb(sample.memory_used_bytes);
    let total_gb = format_gb(sample.memory_total_bytes);
    let line = env.tf("memory.line", &[("used", &used_gb), ("total", &total_gb)]);

    let ring = progress(env.t("memory.title"), Amount::Value(pct / 100.0))
        .ring()
        .size(Size::M)
        .tone(tone)
        .center(Figure::Text(format!("{:.0}%", pct.round())));

    let bar = progress(line.clone(), Amount::Value(pct / 100.0)).tone(tone);

    let top_line = row([
        Node::from(text(env.t("memory.title")).bold().grow()),
        text(line).size(Size::S).dim().into(),
    ])
    .align(Align::Center)
    .gap(Size::S)
    .wrap();

    let right = column([Node::from(top_line), bar.into()])
        .gap(Size::Xs)
        .grow();

    row([Node::from(ring), right.into()])
        .align(Align::Center)
        .gap(Size::M)
        .wrap()
        .card()
        .into()
}

fn network_card(state: &SystemMonitor, sample: &MonitorSample, env: &Env) -> Option<Node> {
    if !sample.network.is_shown() {
        return None;
    }
    let rates: Vec<Node> = match &sample.network {
        Reading::Ok(net) => vec![
            text(format!("↓ {}", format_rate(net.down_bytes_per_sec)))
                .size(Size::S)
                .into(),
            text(format!("↑ {}", format_rate(net.up_bytes_per_sec)))
                .size(Size::S)
                .dim()
                .into(),
        ],
        Reading::Pending => vec![
            text(format!("↓ {}", env.t("widget.placeholder")))
                .size(Size::S)
                .dim()
                .into(),
            text(format!("↑ {}", env.t("widget.placeholder")))
                .size(Size::S)
                .dim()
                .into(),
        ],
        Reading::Error(_) => vec![text(env.t("page.unreadable")).size(Size::S).tone(Tone::Warn).into()],
        Reading::Unsupported | Reading::Absent => return None,
    };

    let mut head_items: Vec<Node> = vec![text(env.t("network.title")).bold().grow().into()];
    head_items.extend(rates);
    let head = row(head_items).align(Align::Center).gap(Size::M).wrap();

    let mut parts: Vec<Node> = vec![head.into()];

    let mut down_pts: Vec<Option<f64>> = state
        .history
        .points()
        .iter()
        .map(|p| p.down.map(|b| b as f64 / 1024.0))
        .collect();
    let mut up_pts: Vec<Option<f64>> = state
        .history
        .points()
        .iter()
        .map(|p| p.up.map(|b| b as f64 / 1024.0))
        .collect();
    if down_pts.iter().all(Option::is_none)
        && let Reading::Ok(net) = &sample.network
    {
        down_pts.push(Some(net.down_bytes_per_sec as f64 / 1024.0));
        up_pts.push(Some(net.up_bytes_per_sec as f64 / 1024.0));
    }

    if down_pts.iter().any(Option::is_some) || up_pts.iter().any(Option::is_some) {
        let net_chart = chart(env.t("chart.network"), ChartKind::Area)
            .series(series(env.t("network.download"), down_pts))
            .series(series(env.t("network.upload"), up_pts).tone(Tone::Dim))
            .range(Some(0.0), None)
            .unit(" KB/s")
            .digits(1)
            .height(56)
            .no_axes();
        parts.push(net_chart.into());
    }

    Some(column(parts).gap(Size::S).card().into())
}

fn footer_strip(sample: &MonitorSample, env: &Env) -> Node {
    let mut items: Vec<Node> = Vec::new();

    if let Reading::Ok(bat) = &sample.battery {
        let state_label = if bat.charging {
            env.t("battery.charging")
        } else if bat.plugged_in {
            env.t("battery.pluggedIn")
        } else {
            env.t("battery.onBattery")
        };
        let prefix = if bat.charging { "⚡" } else { "" };
        let tone = battery_level(bat.percent, bat.charging).to_tone();
        let label = format!(
            "{} {prefix}{:.0}% · {state_label}",
            env.t("battery.title"),
            bat.percent.round()
        );
        items.push(badge(label).tone(tone).into());
    }

    let up = format!("{} {}", env.t("uptime.title"), format_uptime(sample.uptime_sec, env));
    items.push(text(up).size(Size::Xs).dim().grow().into());
    items.push(
        Button::icon_only("refresh-cw", env.t("page.refresh"))
            .on(Act::Refresh)
            .into(),
    );
    items.push(
        Button::icon_only("settings", env.t("page.settings"))
            .on(Act::OpenSettings)
            .into(),
    );

    row(items).align(Align::Center).gap(Size::S).wrap().into()
}

fn program_lead(state: &SystemMonitor, prog: &ProgramReading, display_name: &str, windows: bool) -> Node {
    if windows
        && let Some(path) = prog.path.as_deref()
        && let Some(blob) = state.icons.of(path)
    {
        return image(format!("blob:{blob}"), display_name)
            .width(20)
            .ratio(1.0)
            .contain()
            .radius(Radius::Small)
            .into();
    }
    badge(initial_label(display_name)).into()
}

fn program_row(
    state: &SystemMonitor,
    idx: usize,
    prog: &ProgramReading,
    sort_by: SortBy,
    windows: bool,
    env: &Env,
) -> Row {
    let display_name = if prog.is_self {
        env.t("programs.selfName").to_owned()
    } else {
        prog.name.clone()
    };
    let id = format!("prog:{idx}:{}", prog.name);
    let mut item = row_item(id, display_name.clone()).lead(program_lead(state, prog, &display_name, windows));

    if prog.count > 1 {
        let count = prog.count;
        item = item.meta(
            text(env.tf("programs.processCount", &[("count", &count)]))
                .size(Size::Xs)
                .dim(),
        );
    }

    let cpu_str = format!("{:.1}%", prog.cpu_percent);
    let mem_str = format_bytes(prog.memory_bytes);
    let cpu_tone = level_of(Some(prog.cpu_percent), CPU_THRESHOLD).to_tone();

    match sort_by {
        SortBy::Cpu => item
            .trail(text(mem_str).size(Size::Xs).dim())
            .trail(text(cpu_str).size(Size::S).bold().tone(cpu_tone)),
        SortBy::Memory => item
            .trail(text(cpu_str).size(Size::Xs).dim())
            .trail(text(mem_str).size(Size::S).bold()),
    }
}

fn programs_card(state: &SystemMonitor, sample: &MonitorSample, two_cols: bool, env: &Env) -> Option<Node> {
    if !sample.programs.is_shown() {
        return None;
    }
    let title = match state.sort_by {
        SortBy::Cpu => env.t("programs.byCpu"),
        SortBy::Memory => env.t("programs.byMemory"),
    };
    let sort_pick = match state.sort_by {
        SortBy::Cpu => "cpu",
        SortBy::Memory => "memory",
    };
    let sorter = choice(
        env.t("programs.sortLabel"),
        [
            Opt::new("cpu", env.t("programs.sortCpu")),
            Opt::new("memory", env.t("programs.sortMemory")),
        ],
    )
    .pick(sort_pick)
    .on(Act::SetSort);

    let mut controls: Vec<Node> = vec![text(title).bold().grow().into(), sorter.into()];
    if state.features(env).open_task_manager {
        let open_label = if sample.system == "macos" {
            env.t("programs.openMac")
        } else {
            env.t("programs.openWindows")
        };
        controls.push(
            button(open_label)
                .icon("external-link")
                .ghost()
                .on(Act::OpenTaskManager)
                .into(),
        );
    }

    let header = row(controls).align(Align::Center).gap(Size::S).wrap();

    let body: Node = match &sample.programs {
        Reading::Pending => text(env.t("page.reading")).size(Size::S).dim().into(),
        Reading::Error(_) => text(env.t("page.unreadable")).size(Size::S).tone(Tone::Warn).into(),
        Reading::Ok(ProgramsReading { by_cpu, by_memory }) => {
            let source = match state.sort_by {
                SortBy::Cpu => by_cpu,
                SortBy::Memory => by_memory,
            };
            let max_rows = rows_for(env.frame().height, if two_cols { 1 } else { 2 });
            let windows = sample.system == "windows";
            let rows: Vec<Row> = source
                .iter()
                .take(max_rows)
                .enumerate()
                .map(|(idx, prog)| program_row(state, idx, prog, state.sort_by, windows, env))
                .collect();
            List::of(PROGRAMS_LIST_ID, rows)
                .name(title)
                .empty(empty(env.t("programs.empty")))
                .into()
        }
        Reading::Unsupported | Reading::Absent => return None,
    };

    Some(column([header.into(), body]).gap(Size::S).card().grow().into())
}

fn render_main_page(state: &SystemMonitor, env: &Env) -> Node {
    let Some(sample) = &state.sample else {
        let state_empty: Node = if state.screen.unavailable {
            empty(env.t("page.unavailable"))
                .kind(EmptyKind::Failed)
                .hint(env.t("page.unavailableHint"))
                .action(
                    button(env.t("page.refresh"))
                        .icon("refresh-cw")
                        .on(Act::Refresh),
                )
                .into()
        } else if let Some(err) = &state.screen.error {
            empty(env.t("page.failed"))
                .kind(EmptyKind::Failed)
                .hint(err.as_str())
                .action(
                    button(env.t("page.refresh"))
                        .icon("refresh-cw")
                        .on(Act::Refresh),
                )
                .into()
        } else {
            empty(env.t("page.reading"))
                .kind(EmptyKind::Loading)
                .hint(env.t("page.readingHint"))
                .into()
        };

        if let Some(notice) = &state.screen.notice {
            return column([notice_bar(notice, env), state_empty])
                .gap(Size::M)
                .padded()
                .into();
        }
        return state_empty;
    };

    let config = MonitorConfig::read(env);
    let two_cols = is_two_columns(config.layout, env.frame().width);

    let mut top_banners: Vec<Node> = Vec::new();
    if let Some(err) = &state.screen.error {
        top_banners.push(error_bar(err, env));
    }
    if let Some(notice) = &state.screen.notice {
        top_banners.push(notice_bar(notice, env));
    }

    let mut left_cards: Vec<Node> = Vec::new();
    if let Some(gpu_node) = gpu_card(state, sample, env) {
        let mut pair = row([cpu_card(state, sample, env), gpu_node]).gap(Size::M);
        pair.narrow = SINGLE_COLUMN_BELOW;
        left_cards.push(pair.into());
    } else {
        left_cards.push(cpu_card(state, sample, env));
    }
    left_cards.push(memory_card(sample, env));
    if let Some(net_node) = network_card(state, sample, env) {
        left_cards.push(net_node);
    }
    left_cards.push(footer_strip(sample, env));

    let maybe_programs = programs_card(state, sample, two_cols, env);

    let content: Node = match (two_cols, maybe_programs) {
        (true, Some(prog_node)) => {
            let mut split = row([
                Node::from(column(left_cards).gap(Size::M).grow()),
                column([prog_node]).gap(Size::M).grow().into(),
            ])
            .key("monitor-columns")
            .gap(Size::M);
            if config.layout == Layout::Auto {
                split.narrow = SINGLE_COLUMN_BELOW;
            } else {
                split = split.wrap();
            }
            split.into()
        }
        (false, Some(prog_node)) => {
            left_cards.push(prog_node);
            column(left_cards).gap(Size::M).into()
        }
        (_, None) => column(left_cards).gap(Size::M).into(),
    };

    if top_banners.is_empty() {
        column([content]).padded().into()
    } else {
        top_banners.push(content);
        column(top_banners).gap(Size::M).padded().into()
    }
}

pub fn view(state: &SystemMonitor, surface: &Surface, env: &Env) -> Node {
    match (surface.point, surface.id.as_str()) {
        (Point::IslandPage, PAGE_ID) => render_main_page(state, env),
        (Point::Widget, STATUS_WIDGET_ID) => render_status_widget(state, env),
        (Point::Widget, NETWORK_WIDGET_ID) => render_network_widget(state, env),
        _ => empty(env.t("page.unavailable")).kind(EmptyKind::Failed).into(),
    }
}
