use app_kit::{
    Lang, Opt,
    form::{Control, Field, Value},
};
use app_shell_core::{
    open::collapse::{CollapseMode, Trigger},
    pages::start::StartPage,
    settings::{IslandSettings, MAX_CLOSE_DELAY_MS, MAX_OPEN_DELAY_MS},
};
use gpui::SharedString;

use crate::{
    Facts,
    row::{Choice, Item, Kind, MILLISECONDS, Own, Part, key, row, say},
};

const FIXED: &str = "fixed_page";
const BY_PAGE: &str = "collapse_by_page.";

const CLOSES: &[Choice] = &[
    ("leave", "鼠标离开", "Move away"),
    ("outside", "点别处", "Click elsewhere"),
    ("manual", "我来收", "I close it"),
];

pub const PARTS: &[Part] = &[
    Part {
        title: ("怎么打开", "Opening"),
        items: &[
            row(
                "trigger",
                ("怎么打开", "Open the island by"),
                Kind::Pick(&[
                    ("hover", "悬停", "Hover"),
                    ("preview", "先看一眼", "Take a peek"),
                    ("click", "点击", "Click"),
                ]),
            )
            .item(),
            row(
                "open_delay_ms",
                ("停多久才打开", "Hover time before opening"),
                Kind::Slide {
                    min: 0.0,
                    max: MAX_OPEN_DELAY_MS,
                    step: 50.0,
                    unit: MILLISECONDS,
                },
            )
            .help("调大一点，路过时不会误开", "Raise it so passing by does not open the island")
            .when(|now| now.trigger != Trigger::Click)
            .item(),
        ],
    },
    super::peek::PART,
    super::peek::PAGES,
    Part {
        title: ("打开以后", "Once open"),
        items: &[
            row(
                "opens_for_files",
                (
                    "拖文件过来时自动打开",
                    "Open when files are dragged in",
                ),
                Kind::Toggle,
            )
            .help(
                "关掉后，只能把文件拖到已经打开的页里",
                "When off, files can only be dropped on a page that is already open",
            )
            .item(),
            row(
                "start",
                ("先看到哪一页", "Open the panel on"),
                Kind::Drop(&[
                    ("last", "上次停留的页面", "The page you left"),
                    ("home", "首页", "Home"),
                    ("active", "当前活动", "Current activity"),
                    ("fixed", "指定页面", "A chosen page"),
                ]),
            )
            .help(
                "「当前活动」按收起的岛正在显示的内容选页面",
                "Current activity picks the page of whatever the closed island is showing",
            )
            .item(),
            Item::Own(Own {
                fields: fixed,
                store: store_fixed,
            }),
        ],
    },
    Part {
        title: ("怎么收起", "Closing"),
        items: &[
            row(
                "collapse",
                ("怎么收起", "Close the island by"),
                Kind::Drop(CLOSES),
            )
            .help(
                "选「点别处」时，悬停展开后没点过岛的，鼠标离开仍会收起",
                "With 'Click elsewhere', an island you only hovered still closes when the pointer leaves",
            )
            .item(),
            row(
                "close_delay_ms",
                ("移开后等一会儿再收", "Wait before closing after leaving"),
                Kind::Slide {
                    min: 0.0,
                    max: MAX_CLOSE_DELAY_MS,
                    step: 50.0,
                    unit: MILLISECONDS,
                },
            )
            .when(|now| now.collapse != CollapseMode::Manual)
            .item(),
        ],
    },
    Part {
        title: ("例外的页面", "Pages that differ"),
        items: &[Item::Own(Own {
            fields: by_page,
            store: store_by_page,
        })],
    },
];

fn fixed(now: &IslandSettings, facts: &Facts, lang: Lang) -> Vec<Field> {
    if now.start != StartPage::Fixed {
        return Vec::new();
    }
    let value = SharedString::from(now.fixed_page.clone().unwrap_or_default());
    let mut options = vec![Opt::new("", say(("还没选", "None yet"), lang))];
    options.extend(facts.pages.iter().map(|page| Opt::new(page.key.clone(), facts.page_name(page, lang))));
    if !options.iter().any(|option| option.id == value) {
        options.push(Opt::new(value.clone(), value.clone()));
    }
    let control = Control::Select {
        options,
        value,
        search: false,
    };
    let title = say(("指定的页面", "The chosen page"), lang);
    vec![Field::new(key(FIXED), title, control).default(Value::Text(SharedString::default()))]
}

fn store_fixed(now: &mut IslandSettings, _: &Facts, path: &str, value: &Value) -> bool {
    match value {
        Value::Text(page) if path == FIXED => {
            now.fixed_page = (!page.is_empty()).then(|| page.to_string());
            true
        }
        _ => false,
    }
}

fn named(mode: CollapseMode) -> &'static str {
    match mode {
        CollapseMode::Leave => "leave",
        CollapseMode::Outside => "outside",
        CollapseMode::Manual => "manual",
    }
}

fn by_page(now: &IslandSettings, facts: &Facts, lang: Lang) -> Vec<Field> {
    let follow = Opt::new("", say(("和上面一样", "Same as above"), lang));
    let modes = CLOSES
        .iter()
        .map(|(id, zh, en)| Opt::new(*id, say((zh, en), lang)));
    let options: Vec<Opt> = std::iter::once(follow).chain(modes).collect();
    facts
        .pages
        .iter()
        .map(|page| {
            let value = now.collapse_by_page.get(&page.key).map_or("", |mode| named(*mode));
            let control = Control::Select {
                options: options.clone(),
                value: value.into(),
                search: false,
            };
            Field::new(
                key(&format!("{BY_PAGE}{}", page.key)),
                facts.page_name(page, lang),
                control,
            )
            .default(Value::Text(SharedString::default()))
        })
        .collect()
}

fn store_by_page(now: &mut IslandSettings, _: &Facts, path: &str, value: &Value) -> bool {
    let (Some(page), Value::Text(mode)) = (path.strip_prefix(BY_PAGE), value) else {
        return false;
    };
    let mode = match mode.as_ref() {
        "leave" => Some(CollapseMode::Leave),
        "outside" => Some(CollapseMode::Outside),
        "manual" => Some(CollapseMode::Manual),
        _ => None,
    };
    match mode {
        Some(mode) => drop(now.collapse_by_page.insert(page.to_owned(), mode)),
        None => drop(now.collapse_by_page.remove(page)),
    }
    true
}
