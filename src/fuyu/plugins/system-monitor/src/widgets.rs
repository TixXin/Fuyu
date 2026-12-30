use fuyu_plugin::Env;
use fuyu_plugin::view::{
    Align, Amount, Button, ChartKind, Figure, List, Node, Row, Size, Tone, button, chart, column, empty, progress,
    row, row_item, series, text,
};

use crate::format::{format_rate, format_widget_memory};
use crate::model::{
    CPU_THRESHOLD, MEMORY_THRESHOLD, MonitorSample, ProgramReading, WIDGET_TOP_LIMIT, clamp_percent, level_of,
};
use crate::{Act, SystemMonitor, WIDGET_APPS_LIST_ID};

const WIDGET_MEDIUM_AT: u32 = 260;
const WIDGET_SHORT_BELOW: u32 = 120;

fn widget_rings(sample: Option<&MonitorSample>, env: &Env) -> Node {
    let placeholder = env.t("widget.placeholder");
    let (cpu_amt, cpu_txt, cpu_tone) = match sample {
        Some(s) => {
            let pct = clamp_percent(s.cpu_percent);
            (
                pct / 100.0,
                format!("{:.0}%", pct.round()),
                level_of(Some(pct), CPU_THRESHOLD).to_tone(),
            )
        }
        None => (0.0, placeholder.to_owned(), Tone::Plain),
    };
    let (mem_amt, mem_txt, mem_tone) = match sample {
        Some(s) => {
            let pct = clamp_percent(s.memory_percent);
            (
                pct / 100.0,
                format!("{:.0}%", pct.round()),
                level_of(Some(pct), MEMORY_THRESHOLD).to_tone(),
            )
        }
        None => (0.0, placeholder.to_owned(), Tone::Plain),
    };

    let cpu_ring = progress(env.t("cpu.title"), Amount::Value(cpu_amt))
        .ring()
        .size(Size::M)
        .tone(cpu_tone)
        .center(Figure::Text(cpu_txt));
    let mem_ring = progress(env.t("memory.title"), Amount::Value(mem_amt))
        .ring()
        .size(Size::M)
        .tone(mem_tone)
        .center(Figure::Text(mem_txt));

    row([
        Node::from(
            column([
                Node::from(cpu_ring),
                text(env.t("bar.cpu")).size(Size::Xs).dim().into(),
            ])
            .align(Align::Center)
            .gap(Size::Xs),
        ),
        column([
            Node::from(mem_ring),
            text(env.t("memory.title")).size(Size::Xs).dim().into(),
        ])
        .align(Align::Center)
        .gap(Size::Xs)
        .into(),
    ])
    .align(Align::Center)
    .gap(if env.frame().width > 0 && env.frame().width < WIDGET_MEDIUM_AT { Size::Xs } else { Size::M })
    .wrap()
    .into()
}

fn widget_top_memory_panel(state: &SystemMonitor, show_back: bool, env: &Env) -> Node {
    let mut header_items: Vec<Node> = Vec::new();
    if show_back {
        header_items.push(
            Button::icon_only("arrow-left", env.t("widget.back"))
                .on(Act::ShowWidgetMemoryTop(false))
                .into(),
        );
    }
    header_items.push(text(env.t("widget.memoryTopTitle")).size(Size::S).bold().grow().into());
    header_items.push(
        Button::icon_only("refresh-cw", env.t("page.refresh"))
            .on(Act::Refresh)
            .into(),
    );
    let bar = row(header_items).align(Align::Center).gap(Size::Xs).wrap();

    let apps: &[ProgramReading] = state
        .sample
        .as_ref()
        .and_then(|s| s.programs.value())
        .map_or(&[], |p| p.by_memory.as_slice());

    let rows: Vec<Row> = apps
        .iter()
        .take(WIDGET_TOP_LIMIT)
        .enumerate()
        .map(|(idx, app)| {
            let name = if app.is_self {
                env.t("programs.selfName").to_owned()
            } else {
                app.name.clone()
            };
            let mut item = row_item(format!("wmem:{idx}:{}", app.name), name);
            if app.count > 1 {
                let count = app.count;
                item = item.meta(
                    text(env.tf("programs.processCount", &[("count", &count)]))
                        .size(Size::Xs)
                        .dim(),
                );
            }
            item.trail(text(format_widget_memory(app.memory_bytes)).size(Size::Xs).bold())
        })
        .collect();

    let list_node: Node = if state.sample.is_none() && !state.screen.unavailable && state.screen.error.is_none() {
        text(env.t("page.reading")).size(Size::Xs).dim().into()
    } else {
        List::of(WIDGET_APPS_LIST_ID, rows)
            .name(env.t("widget.memoryTopTitle"))
            .empty(empty(env.t("widget.emptyApps")))
            .into()
    };

    column([bar.into(), list_node]).gap(Size::Xs).grow().into()
}

pub fn render_status_widget(state: &SystemMonitor, env: &Env) -> Node {
    let width = env.frame().width;
    let detailed = width == 0 || width >= WIDGET_MEDIUM_AT;

    if state.screen.widget_memory_top {
        return column([widget_top_memory_panel(state, true, env)])
            .gap(Size::S)
            .padded()
            .into();
    }

    if detailed {
        return row([
            widget_rings(state.sample.as_ref(), env),
            widget_top_memory_panel(state, false, env),
        ])
        .align(Align::Start)
        .gap(Size::M)
        .wrap()
        .padded()
        .into();
    }

    let rings = widget_rings(state.sample.as_ref(), env);
    let open: Node = button(env.t("widget.openMemoryTop"))
        .ghost()
        .on(Act::ShowWidgetMemoryTop(true))
        .into();
    let height = env.frame().height;
    if height > 0 && height < WIDGET_SHORT_BELOW {
        return column([rings, open]).gap(Size::Xs).into();
    }

    column([
        Node::from(text(env.t("widget.systemStatus")).size(Size::S).bold()),
        rings,
        open,
    ])
    .gap(Size::S)
    .padded()
    .into()
}

pub fn render_network_widget(state: &SystemMonitor, env: &Env) -> Node {
    let placeholder = env.t("widget.placeholder");
    let net = state.sample.as_ref().and_then(|s| s.network.value());
    let down_str = match net {
        Some(n) => format_rate(n.down_bytes_per_sec),
        None => placeholder.to_owned(),
    };
    let up_str = match net {
        Some(n) => format_rate(n.up_bytes_per_sec),
        None => placeholder.to_owned(),
    };

    let mut parts: Vec<Node> = vec![
        text(env.t("widget.network")).size(Size::S).bold().into(),
        row([
            Node::from(text(format!("↓ {down_str}")).size(Size::S).bold()),
            text(format!("↑ {up_str}")).size(Size::S).dim().into(),
        ])
        .align(Align::Center)
        .gap(Size::M)
        .wrap()
        .into(),
    ];

    if state.widget_downs.len() > 1 {
        let vals: Vec<f64> = state.widget_downs.iter().map(|&b| b as f64 / 1024.0).collect();
        let spark = chart(env.t("chart.widgetNetwork"), ChartKind::Spark)
            .series(series(env.t("network.download"), vals))
            .range(Some(0.0), None)
            .height(32)
            .no_axes()
            .legend(false);
        parts.push(spark.into());
    }

    column(parts).gap(Size::S).padded().into()
}
