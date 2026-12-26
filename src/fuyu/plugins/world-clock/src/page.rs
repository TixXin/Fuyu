use fuyu_plugin::view::{
    Align, Button, EmptyKind, List, Menu, Row, SendWhen, Size, Tone, badge, button, column, empty,
    icon, input, menu, menu_item, row, row_item, text,
};
use fuyu_plugin::{Env, Node};

use crate::cities::{SearchResult, search_cities};
use crate::clock::{
    ZoneInfo, format_date_text, format_diff, format_time, format_utc_offset, is_zh, join_time,
    local_info, uses_12_hour, zone_info,
};
use crate::model::{
    DateMode, MAX_CITIES, Settings, WorldCity, city_label, is_duplicate, primary_city,
    widget_row_limit,
};
use crate::{
    Act, CITY_LIST, MANAGE_LIST, MANAGE_SEARCH, RENAME_INPUT, SEARCH_INPUT, SEARCH_RESULTS,
    WorldClock,
};

const INLINE_LIMIT: usize = 8;
const MANAGE_LIMIT: usize = 30;
const NARROW_WIDTH: u32 = 220;

struct DrawCtx<'a> {
    utc_ms: i64,
    local_offset: i32,
    settings: &'a Settings,
    twelve: bool,
    zh: bool,
    env: &'a Env,
}

struct SearchView<'a> {
    input_key: &'a str,
    list_id: &'a str,
    query: &'a str,
    limit: usize,
    inline: bool,
}

fn day_night_icon(is_daytime: bool) -> Node {
    if is_daytime {
        icon("sun").tone(Tone::Warn).into()
    } else {
        icon("moon").tone(Tone::Info).into()
    }
}

fn city_subtitle(info: &ZoneInfo, time_zone: &str, local: bool, ctx: &DrawCtx<'_>) -> String {
    let mut parts = Vec::new();
    let date = format_date_text(info, ctx.settings.date_mode, ctx.env);
    if !date.is_empty() {
        parts.push(date);
    }
    if !local {
        let diff = format_diff(info.offset_quarters, ctx.settings.diff_mode, ctx.env);
        if !diff.is_empty() {
            parts.push(diff);
        }
    }
    if ctx.settings.show_time_zone {
        if local {
            parts.push(format_utc_offset(info.utc_offset_minutes));
        } else {
            parts.push(format!(
                "{time_zone} · {}",
                format_utc_offset(info.utc_offset_minutes)
            ));
        }
    }
    parts.join(" · ")
}

fn local_card(ctx: &DrawCtx<'_>) -> Node {
    let info = local_info(ctx.utc_ms, ctx.local_offset);
    let time = join_time(
        &format_time(info.parts, ctx.twelve, ctx.settings.show_seconds),
        ctx.env,
    );
    let sub = city_subtitle(&info, "", true, ctx);
    let mut name_col = column([Node::from(text(ctx.env.t("page.local")).bold().lines(1))]);
    if !sub.is_empty() {
        name_col = name_col.push(text(sub).dim().size(Size::S).lines(1));
    }
    let mut line = row(Vec::<Node>::new()).gap(Size::S).align(Align::Center).card().padded();
    if ctx.settings.show_day_night {
        line = line.push(day_night_icon(info.is_daytime));
    }
    line = line.push(name_col.grow());
    line = line.push(text(time).bold().size(Size::M));
    line.into()
}

fn city_menu(city: &WorldCity, idx: usize, total: usize, focused: bool, env: &Env) -> Menu {
    let mut main_items = Vec::new();
    if !focused {
        main_items.push(
            menu_item("focus", env.t("city.focus"))
                .icon("star")
                .on(Act::Focus(city.id.clone())),
        );
    }
    main_items.push(menu_item("rename", env.t("city.rename")).icon("pencil").renames());
    if idx > 0 {
        main_items.push(
            menu_item("up", env.t("city.moveUp"))
                .icon("arrow-up")
                .on(Act::Shift(city.id.clone(), true)),
        );
    }
    if idx + 1 < total {
        main_items.push(
            menu_item("down", env.t("city.moveDown"))
                .icon("arrow-down")
                .on(Act::Shift(city.id.clone(), false)),
        );
    }
    let remove_item = menu_item("remove", env.t("city.remove"))
        .icon("trash-2")
        .danger()
        .on(Act::Remove(city.id.clone()));
    menu(env.t("city.menu"), main_items).group("", [remove_item])
}

fn island_city_row(
    city: &WorldCity,
    idx: usize,
    total: usize,
    focused: bool,
    ctx: &DrawCtx<'_>,
) -> Row {
    let label = city_label(city, ctx.zh);
    let info = zone_info(ctx.utc_ms, &city.time_zone, ctx.local_offset)
        .unwrap_or_else(|| local_info(ctx.utc_ms, ctx.local_offset));
    let time = join_time(
        &format_time(info.parts, ctx.twelve, ctx.settings.show_seconds),
        ctx.env,
    );
    let sub = city_subtitle(&info, &city.time_zone, false, ctx);
    let remove_name = format!("{} {}", ctx.env.t("city.remove"), label);
    let mut item = row_item(city.id.clone(), label)
        .trail(text(time).bold().size(Size::M))
        .button(Button::icon_only("x", remove_name).on(Act::Remove(city.id.clone())))
        .menu(city_menu(city, idx, total, focused, ctx.env));
    if ctx.settings.show_day_night {
        item = item.lead(day_night_icon(info.is_daytime));
    }
    if focused {
        item = item.meta(badge(ctx.env.t("city.focused")).tone(Tone::Accent));
    }
    if !sub.is_empty() {
        item = item.meta(text(sub).dim().size(Size::S).lines(1));
    }
    item
}

fn search_result_row(item: &SearchResult, added: bool, zh: bool, env: &Env) -> Row {
    let title = if zh { &item.zh } else { &item.en };
    let id = format!("{}:{}", item.time_zone, item.en);
    let mut entry = row_item(id, title).meta(text(&item.time_zone).dim().size(Size::S).lines(1));
    if added {
        entry = entry.trail(badge(env.t("search.added")).tone(Tone::Dim));
    } else {
        entry = entry.trail(text(&item.code).dim().size(Size::S)).on(Act::Add {
            time_zone: item.time_zone.clone(),
            label_zh: item.zh.clone(),
            label_en: item.en.clone(),
            short_code: item.code.clone(),
        });
    }
    entry
}

fn search_block(cities: &[WorldCity], cfg: &SearchView<'_>, zh: bool, env: &Env) -> Node {
    if cities.len() >= MAX_CITIES {
        let msg = env.tf("page.full", &[("max", &MAX_CITIES)]);
        return text(msg).dim().size(Size::S).lines(2).into();
    }
    let mut field = input(cfg.input_key, env.t("search.label"))
        .value(cfg.query)
        .placeholder(env.t("search.placeholder"))
        .send(SendWhen::Every)
        .before(icon("search"))
        .on(if cfg.inline { Act::Search } else { Act::ManageSearch })
        .submit(if cfg.inline {
            Act::AddFirst
        } else {
            Act::ManageAddFirst
        });
    if cfg.inline {
        field = field.autofocus();
    }
    if !cfg.query.is_empty() {
        field = field.after(Button::icon_only("x", env.t("search.clear")).on(if cfg.inline {
            Act::ClearSearch
        } else {
            Act::ClearManageSearch
        }));
    }
    let results = search_cities(cfg.query, cfg.limit);
    let rows: Vec<Row> = results
        .iter()
        .map(|item| search_result_row(item, is_duplicate(cities, &item.time_zone, &item.en), zh, env))
        .collect();
    let result_list = List::of(cfg.list_id, rows)
        .name(env.t("search.results"))
        .keys_from(cfg.input_key)
        .empty(empty(env.t("search.noMatch")).kind(EmptyKind::NoMatch));
    let mut bar = row([Node::from(field)]).gap(Size::S).align(Align::Center);
    if cfg.inline {
        bar = bar.push(button(env.t("page.cancel")).ghost().on(Act::CancelAdd));
    }
    column([Node::from(bar), result_list.into()]).gap(Size::S).into()
}

fn error_node(state: &WorldClock) -> Option<Node> {
    state
        .screen
        .error
        .as_deref()
        .map(|msg| text(msg).tone(Tone::Danger).size(Size::S).lines(3).into())
}

pub fn island_page(state: &WorldClock, env: &Env) -> Node {
    let settings = Settings::from_env(env);
    if !settings.show_page {
        let hidden = empty(env.t("page.hidden"))
            .icon("eye-off")
            .action(button(env.t("page.openSettings")).on(Act::OpenSettings));
        let mut box_col = column([Node::from(hidden)]).gap(Size::S).grow();
        if let Some(err) = error_node(state) {
            box_col = box_col.push(err);
        }
        return box_col.into();
    }
    let zh = is_zh(env.locale());
    let ctx = DrawCtx {
        utc_ms: state.now_utc_ms(env),
        local_offset: state.local_offset(env),
        settings: &settings,
        twelve: uses_12_hour(settings.time_format, zh),
        zh,
        env,
    };
    let focused_id = primary_city(&state.cities).map(|city| city.id.as_str());
    let narrow = env.frame().width > 0 && env.frame().width < NARROW_WIDTH;

    let mut header = row([Node::from(text(env.t("page.title")).bold().grow())])
        .gap(Size::S)
        .align(Align::Center);
    if !state.screen.adding && state.cities.len() < MAX_CITIES {
        let add_btn = if narrow {
            Button::icon_only("plus", env.t("page.add")).on(Act::StartAdd)
        } else {
            button(env.t("page.add"))
                .icon("plus")
                .ghost()
                .on(Act::StartAdd)
        };
        header = header.push(add_btn);
    }
    header = header.push(
        Button::icon_only("settings-2", env.t("page.openSettings")).on(Act::OpenSettings),
    );

    let mut page = column([Node::from(header)]).gap(Size::S).grow();

    if state.screen.adding {
        let cfg = SearchView {
            input_key: SEARCH_INPUT,
            list_id: SEARCH_RESULTS,
            query: &state.screen.query,
            limit: INLINE_LIMIT,
            inline: true,
        };
        page = page.push(search_block(&state.cities, &cfg, zh, env));
    }

    if settings.show_local {
        page = page.push(local_card(&ctx));
    }

    if state.cities.is_empty() && !settings.show_local {
        let empty_node = empty(env.t("page.empty"))
            .icon("globe")
            .action(button(env.t("page.add")).primary().on(Act::StartAdd));
        page = page.push(empty_node);
    } else if !state.cities.is_empty() {
        let total = state.cities.len();
        let rows = state.cities.iter().enumerate().map(|(idx, city)| {
            island_city_row(city, idx, total, focused_id == Some(city.id.as_str()), &ctx)
        });
        let city_list = List::of(CITY_LIST, rows)
            .name(env.t("page.cities"))
            .sorts(Act::Sort)
            .renames(Act::Rename);
        page = page.push(column([city_list]).grow());
    }

    if let Some(err) = error_node(state) {
        page = page.push(err);
    }

    page.into()
}

struct CompactRow {
    label: String,
    time: String,
    sub: String,
    is_daytime: bool,
}

fn compact_rows(state: &WorldClock, settings: &Settings, limit: usize, env: &Env) -> Vec<CompactRow> {
    let zh = is_zh(env.locale());
    let twelve = uses_12_hour(settings.time_format, zh);
    let utc_ms = state.now_utc_ms(env);
    let local_offset = state.local_offset(env);
    let mut rows = Vec::new();
    if settings.show_local {
        let info = local_info(utc_ms, local_offset);
        let time = join_time(&format_time(info.parts, twelve, settings.show_seconds), env);
        rows.push(CompactRow {
            label: env.t("page.local").to_owned(),
            time,
            sub: String::new(),
            is_daytime: info.is_daytime,
        });
    }
    for city in &state.cities {
        if rows.len() >= limit {
            break;
        }
        let info = zone_info(utc_ms, &city.time_zone, local_offset)
            .unwrap_or_else(|| local_info(utc_ms, local_offset));
        let time = join_time(&format_time(info.parts, twelve, settings.show_seconds), env);
        let mut sub_parts = Vec::new();
        let rel = format_date_text(&info, DateMode::Relative, env);
        if !rel.is_empty() {
            sub_parts.push(rel);
        }
        let diff = format_diff(info.offset_quarters, settings.diff_mode, env);
        if !diff.is_empty() {
            sub_parts.push(diff);
        }
        rows.push(CompactRow {
            label: city_label(city, zh).to_owned(),
            time,
            sub: sub_parts.join(" · "),
            is_daytime: info.is_daytime,
        });
    }
    rows.truncate(limit);
    rows
}

pub fn widget(state: &WorldClock, env: &Env) -> Node {
    let settings = Settings::from_env(env);
    let frame = env.frame();
    let height = if frame.height == 0 { 120 } else { frame.height };
    let limit = widget_row_limit(height);
    let compact_width = frame.width > 0 && frame.width < 150;
    let rows = compact_rows(state, &settings, limit, env);
    if rows.is_empty() {
        return empty(env.t("page.empty")).icon("globe").into();
    }
    let mut box_col = column(Vec::<Node>::new()).gap(Size::Xs).grow();
    for entry in rows {
        let mut left = column([Node::from(text(entry.label).bold().lines(1))]);
        if !compact_width && !entry.sub.is_empty() {
            left = left.push(text(entry.sub).dim().size(Size::Xs).lines(1));
        }
        let mut line = row(Vec::<Node>::new()).gap(Size::Xs).align(Align::Center);
        if settings.show_day_night && !compact_width {
            line = line.push(day_night_icon(entry.is_daytime));
        }
        line = line.push(left.grow());
        line = line.push(
            text(entry.time)
                .bold()
                .size(if compact_width { Size::S } else { Size::M }),
        );
        box_col = box_col.push(line);
    }
    box_col.into()
}

pub fn manage(state: &WorldClock, env: &Env) -> Node {
    let zh = is_zh(env.locale());
    let focused_id = primary_city(&state.cities).map(|city| city.id.as_str());
    let total = state.cities.len();
    let count_title = env.tf(
        "manage.listTitle",
        &[("count", &total), ("max", &MAX_CITIES)],
    );
    let search_cfg = SearchView {
        input_key: MANAGE_SEARCH,
        list_id: "manage-results",
        query: &state.screen.manage_query,
        limit: MANAGE_LIMIT,
        inline: false,
    };

    let mut page = column([
        Node::from(text(env.t("manage.title")).bold()),
        text(env.t("manage.hint")).dim().size(Size::S).lines(2).into(),
        text(env.t("manage.searchTitle")).size(Size::S).bold().into(),
        search_block(&state.cities, &search_cfg, zh, env),
        text(count_title).size(Size::S).bold().into(),
    ])
    .gap(Size::S)
    .grow();

    if let Some(editing_id) = &state.screen.renaming
        && let Some(city) = state.cities.iter().find(|city| &city.id == editing_id)
    {
        let fallback = if zh { &city.label_zh } else { &city.label_en };
        let rename_bar = row([
            Node::from(
                input(RENAME_INPUT, env.t("city.renameLabel"))
                    .value(&state.screen.rename_draft)
                    .placeholder(format!("{fallback} ({})", env.t("city.renamePlaceholder")))
                    .send(SendWhen::Every)
                    .autofocus()
                    .on(Act::RenameDraft)
                    .submit(Act::CommitRename),
            ),
            button(env.t("city.save"))
                .primary()
                .on(Act::CommitRename)
                .into(),
            button(env.t("page.cancel"))
                .ghost()
                .on(Act::CancelRename)
                .into(),
        ])
        .gap(Size::S)
        .align(Align::Center);
        page = page.push(rename_bar);
    }

    if state.cities.is_empty() {
        page = page.push(empty(env.t("manage.empty")).icon("globe"));
    } else {
        let rows = state.cities.iter().enumerate().map(|(idx, city)| {
            let label = city_label(city, zh);
            let focused = focused_id == Some(city.id.as_str());
            let mut item = row_item(city.id.clone(), label)
                .meta(text(&city.time_zone).dim().size(Size::S).lines(1))
                .button(
                    Button::icon_only("pencil", format!("{} {}", env.t("city.rename"), label))
                        .on(Act::StartRename(city.id.clone())),
                )
                .button(
                    Button::icon_only("star", format!("{} {}", env.t("city.focus"), label))
                        .on(Act::Focus(city.id.clone())),
                )
                .button(
                    Button::icon_only("x", format!("{} {}", env.t("city.remove"), label))
                        .on(Act::Remove(city.id.clone())),
                )
                .menu(city_menu(city, idx, total, focused, env));
            if focused {
                item = item.trail(badge(env.t("city.focused")).tone(Tone::Accent));
            }
            item
        });
        let city_list = List::of(MANAGE_LIST, rows)
            .name(env.t("manage.title"))
            .sorts(Act::Sort)
            .renames(Act::Rename);
        page = page.push(column([city_list]).grow());
    }

    if let Some(err) = error_node(state) {
        page = page.push(err);
    }

    page.into()
}
