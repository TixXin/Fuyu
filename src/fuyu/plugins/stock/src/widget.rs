use fuyu_plugin::view::{
    Align, ChartKind, Size, Tone, badge, button, chart, column, empty, icon, row, series, text,
};
use fuyu_plugin::{Env, Node};

use crate::Act;
use crate::Stock;
use crate::model::{
    FeedStatus, TrendDir, WidgetMode, chart_tone_of, display_code, format_change, format_percent,
    format_price, market_badge, tally_quotes, tone_of, trend_of, widget_plan,
};
use crate::page::status_words;

pub fn widget_view(stock: &Stock, env: &Env) -> Node {
    if stock.stocks.is_empty() {
        return empty(env.t("widget.empty"))
            .icon("trending-up")
            .action(button(env.t("page.goSettings")).on(Act::OpenSettings))
            .into();
    }
    let frame = env.frame();
    let plan = widget_plan(
        i32::try_from(frame.width).unwrap_or(112),
        i32::try_from(frame.height).unwrap_or(112),
        stock.stocks.len(),
    );
    let scheme = stock.effective_color(env);
    let lead = &stock.stocks[0];
    let lead_quote = stock.quotes.get(&lead.id);
    let lead_trend = trend_of(lead_quote);
    let lead_tone = tone_of(lead_trend, scheme);
    let lead_pct = if lead_quote.is_some_and(|q| q.price.is_some()) {
        format_percent(lead_quote.and_then(|q| q.percent))
    } else {
        "--".to_owned()
    };

    let content: Vec<Node> = match plan.mode {
        WidgetMode::Compact => {
            let mut foot = vec![Node::from(badge(lead_pct).tone(lead_tone))];
            if stock.stocks.len() > 1 {
                foot.push(
                    text(format!("+{}", stock.stocks.len() - 1))
                        .tone(Tone::Dim)
                        .size(Size::Xs)
                        .into(),
                );
            }
            vec![
                row([
                    Node::from(text(lead.name.as_str()).bold().grow()),
                    text(display_code(lead)).tone(Tone::Dim).size(Size::Xs).into(),
                ])
                .gap(Size::Xs)
                .into(),
                text(format_price(lead_quote.and_then(|q| q.price)))
                    .size(Size::L)
                    .tone(lead_tone)
                    .into(),
                row(foot).gap(Size::Xs).align(Align::Between).into(),
            ]
        }
        WidgetMode::Wide => {
            let mut lead_foot = vec![Node::from(badge(lead_pct).tone(lead_tone))];
            let others = &stock.stocks[1..(1 + plan.side_rows).min(stock.stocks.len())];
            if others.is_empty()
                && let Some(q) = lead_quote.filter(|q| q.change.is_some())
            {
                lead_foot.push(
                    text(format_change(q.change, q.price))
                        .tone(lead_tone)
                        .size(Size::Xs)
                        .into(),
                );
            }
            let left = column([
                Node::from(
                    row([
                        Node::from(text(lead.name.as_str()).bold().grow()),
                        badge(market_badge(lead)).into(),
                    ])
                    .gap(Size::Xs),
                ),
                text(format_price(lead_quote.and_then(|q| q.price)))
                    .size(Size::L)
                    .into(),
                row(lead_foot).gap(Size::Xs).into(),
            ])
            .gap(Size::Xs)
            .grow();
            let right: Node = if !others.is_empty() {
                let side = others.iter().map(|item| {
                    let q = stock.quotes.get(&item.id);
                    let t = tone_of(trend_of(q), scheme);
                    let pct = if q.is_some_and(|q| q.price.is_some()) {
                        format_percent(q.and_then(|q| q.percent))
                    } else {
                        "--".to_owned()
                    };
                    Node::from(
                        row([
                            Node::from(text(item.name.as_str()).size(Size::Xs).grow()),
                            text(pct).tone(t).size(Size::Xs).into(),
                        ])
                        .gap(Size::Xs),
                    )
                });
                column(side).gap(Size::Xs).grow().into()
            } else if let Some(found) = stock.trends.get(&lead.id).filter(|s| s.points.len() >= 2) {
                chart(env.tf("chart.spark", &[("name", &lead.name)]), ChartKind::Area)
                    .series(series(&lead.name, found.points.iter().copied()).tone(chart_tone_of(lead_trend, scheme)))
                    .no_axes()
                    .legend(false)
                    .height(54)
                    .into()
            } else {
                text(display_code(lead)).tone(Tone::Dim).size(Size::Xs).into()
            };
            vec![row([Node::from(left), right]).gap(Size::S).into()]
        }
        WidgetMode::Strip => {
            let mut lead_col = vec![
                Node::from(
                    row([
                        Node::from(text(lead.name.as_str()).bold().grow()),
                        badge(market_badge(lead)).into(),
                    ])
                    .gap(Size::Xs),
                ),
                row([
                    Node::from(text(format_price(lead_quote.and_then(|q| q.price))).size(Size::L)),
                    badge(lead_pct).tone(lead_tone).into(),
                ])
                .gap(Size::Xs)
                .into(),
            ];
            if let Some(found) = stock.trends.get(&lead.id).filter(|s| s.points.len() >= 2) {
                lead_col.push(
                    chart(env.tf("chart.spark", &[("name", &lead.name)]), ChartKind::Area)
                        .series(series(&lead.name, found.points.iter().copied()).tone(chart_tone_of(lead_trend, scheme)))
                        .no_axes()
                        .legend(false)
                        .height(24)
                        .into(),
                );
            }
            let cards = &stock.stocks[1..(1 + plan.strip_cards).min(stock.stocks.len())];
            let right: Node = if !cards.is_empty() {
                let items = cards.iter().map(|item| {
                    let q = stock.quotes.get(&item.id);
                    let t = tone_of(trend_of(q), scheme);
                    let pct = if q.is_some_and(|q| q.price.is_some()) {
                        format_percent(q.and_then(|q| q.percent))
                    } else {
                        "--".to_owned()
                    };
                    Node::from(
                        column([
                            Node::from(text(item.name.as_str()).size(Size::Xs)),
                            text(format_price(q.and_then(|q| q.price))).size(Size::S).into(),
                            badge(pct).tone(t).into(),
                        ])
                        .card()
                        .gap(Size::Xs),
                    )
                });
                row(items).gap(Size::Xs).wrap().into()
            } else {
                column([
                    Node::from(text(format!("{} {}", env.t("quote.open"), format_price(lead_quote.and_then(|q| q.open)))).size(Size::Xs).tone(Tone::Dim)),
                    text(format!("{} {}", env.t("quote.high"), format_price(lead_quote.and_then(|q| q.high)))).size(Size::Xs).tone(Tone::Dim).into(),
                    text(format!("{} {}", env.t("quote.low"), format_price(lead_quote.and_then(|q| q.low)))).size(Size::Xs).tone(Tone::Dim).into(),
                    text(format!("{} {}", env.t("quote.preClose"), format_price(lead_quote.and_then(|q| q.pre_close)))).size(Size::Xs).tone(Tone::Dim).into(),
                ])
                .gap(Size::Xs)
                .into()
            };
            vec![row([Node::from(column(lead_col).gap(Size::Xs).grow()), right]).gap(Size::S).wrap().into()]
        }
        WidgetMode::List => {
            let tally = tally_quotes(&stock.stocks, &stock.quotes);
            let status = stock.current_status(env);
            let mut head = vec![
                Node::from(icon("trending-up").tone(Tone::Accent)),
                text(env.t("plugin.title")).bold().grow().into(),
            ];
            if tally.up > 0 || tally.down > 0 {
                head.push(badge(format!("↑{}", tally.up)).tone(tone_of(TrendDir::Up, scheme)).into());
                head.push(badge(format!("↓{}", tally.down)).tone(tone_of(TrendDir::Down, scheme)).into());
            }
            if status != FeedStatus::Idle {
                let (words, tone) = status_words(stock, status, env);
                if !words.is_empty() {
                    head.push(text(words).tone(tone).size(Size::Xs).into());
                }
            }
            let mut list_blocks = vec![Node::from(row(head).gap(Size::Xs).align(Align::Center).wrap())];
            for item in stock.stocks.iter().take(plan.list_rows) {
                let q = stock.quotes.get(&item.id);
                let tr = trend_of(q);
                let t = tone_of(tr, scheme);
                let pct = if q.is_some_and(|q| q.price.is_some()) {
                    format_percent(q.and_then(|q| q.percent))
                } else {
                    "--".to_owned()
                };
                let mut line = vec![Node::from(text(item.name.as_str()).size(Size::S).grow())];
                if plan.show_code {
                    line.push(text(display_code(item)).tone(Tone::Dim).size(Size::Xs).into());
                }
                if plan.show_spark
                    && let Some(found) = stock.trends.get(&item.id).filter(|s| s.points.len() >= 2)
                {
                    line.push(
                        chart(env.tf("chart.spark", &[("name", &item.name)]), ChartKind::Spark)
                            .series(series(&item.name, found.points.iter().copied()).tone(chart_tone_of(tr, scheme)))
                            .height(16)
                            .into(),
                    );
                }
                line.push(text(format_price(q.and_then(|q| q.price))).size(Size::S).into());
                line.push(badge(pct).tone(t).into());
                list_blocks.push(row(line).gap(Size::Xs).align(Align::Center).into());
            }
            list_blocks
        }
    };

    column(content)
        .gap(Size::Xs)
        .on(Act::OpenPage, env.t("plugin.title"))
        .into()
}
