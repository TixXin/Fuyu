use fuyu_plugin::view::{
    Button, List, SendWhen, Size, Tone, button, column, empty, input, row, row_item, text,
};
use fuyu_plugin::{Env, Node};

use crate::model::{MAX_STOCKS, display_code};
use crate::page::{EDIT_LIST_ID, SEARCH_INPUT, SEARCH_RESULTS_ID, old_notice_node};
use crate::{Act, Stock};

pub fn settings_page(stock: &Stock, env: &Env) -> Node {
    let full = stock.stocks.len() >= MAX_STOCKS;
    let search_field = input(SEARCH_INPUT, env.t("settings.watchlist"))
        .value(stock.search_query.as_str())
        .placeholder(env.t("settings.searchPlaceholder"))
        .send(SendWhen::Every)
        .on(Act::SearchInput)
        .submit(Act::SearchSubmit);
    let search_btn_label = env.t(if stock.searching {
        "settings.searching"
    } else {
        "settings.search"
    });
    let search_btn = button(search_btn_label)
        .primary()
        .busy(stock.searching)
        .disabled(stock.search_query.trim().is_empty())
        .on(Act::SearchSubmit);

    let mut blocks: Vec<Node> = vec![
        text(env.t("settings.watchlistHint")).tone(Tone::Dim).size(Size::S).into(),
        row([Node::from(search_field), search_btn.into()]).gap(Size::S).into(),
    ];

    if !stock.search_problem.is_empty() {
        blocks.push(text(stock.search_problem.as_str()).tone(Tone::Warn).size(Size::S).into());
    } else if full {
        blocks.push(text(env.t("settings.full")).tone(Tone::Warn).size(Size::S).into());
    }
    blocks.extend(old_notice_node(stock, env));

    if !stock.search_results.is_empty() {
        let result_rows = stock.search_results.iter().map(|item| {
            let owned = stock.stocks.iter().any(|known| known.id == item.id);
            let meta = if item.kind.is_empty() {
                display_code(item)
            } else {
                format!("{} · {}", display_code(item), item.kind)
            };
            let btn_label = env.t(if owned { "settings.added" } else { "settings.add" });
            let add_btn = button(btn_label).disabled(owned || full).on(Act::AddStock(item.clone()));
            row_item(format!("res:{}", item.id), item.name.as_str())
                .meta(text(meta).tone(Tone::Dim).size(Size::Xs))
                .trail(add_btn)
        });
        blocks.push(List::of(SEARCH_RESULTS_ID, result_rows).name(env.t("settings.results")).into());
    }

    let len = stock.stocks.len();
    let edit_rows = stock.stocks.iter().enumerate().map(|(index, item)| {
        let meta = if item.kind.is_empty() {
            display_code(item)
        } else {
            format!("{} · {}", display_code(item), item.kind)
        };
        let up_btn = Button::icon_only("arrow-up", env.tf("settings.moveUpItem", &[("name", &item.name)]))
            .disabled(index == 0)
            .on(Act::MoveStock(index, index.saturating_sub(1)));
        let down_btn = Button::icon_only("arrow-down", env.tf("settings.moveDownItem", &[("name", &item.name)]))
            .disabled(index + 1 >= len)
            .on(Act::MoveStock(index, (index + 1).min(len.saturating_sub(1))));
        let rm_btn = Button::icon_only("x", env.tf("settings.removeItem", &[("name", &item.name)]))
            .on(Act::RemoveStock(item.id.clone()));
        row_item(item.id.as_str(), item.name.as_str())
            .meta(text(meta).tone(Tone::Dim).size(Size::Xs))
            .trail(up_btn)
            .trail(down_btn)
            .trail(rm_btn)
    });
    let empty_watchlist = empty(env.t("page.empty")).action(button(env.t("page.loadSample")).on(Act::RestoreSample));
    blocks.push(
        List::of(EDIT_LIST_ID, edit_rows)
            .name(env.t("settings.watchlist"))
            .sorts(Act::ReorderStock)
            .empty(empty_watchlist)
            .into(),
    );

    column(blocks).gap(Size::S).into()
}
