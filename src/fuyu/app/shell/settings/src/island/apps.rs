use app_kit::{
    Lang, Opt,
    form::{Control, Field, Value},
};
use app_shell_core::{
    open::apps::{APPS_MAX, AppAction, AppName, AppRule, Listed, add, find},
    settings::IslandSettings,
};
use gpui::SharedString;

use crate::{
    Facts,
    row::{Item, Kind, Own, Part, key, row, say},
};

const APPS: &str = "scenes.apps";
const ACTION: &str = "scenes.apps.action.";
const FILLED: &str = "scenes.apps.filled.";
const NEVER: &str = "scenes.never_fullscreen";
const MAC: bool = cfg!(target_os = "macos");

pub const PARTS: &[Part] = &[
    Part {
        title: ("全屏", "Full screen"),
        items: &[
            row(
                "scenes.quiet_in_fullscreen",
                ("游戏勿扰", "Do not disturb in games"),
                Kind::Toggle,
            )
            .help(
                "有程序全屏时不悬停展开、不抢键盘、不弹消息预览，消息照常接收",
                "While an app is full screen the island does not open on hover, take the keyboard or show previews. Messages still arrive",
            )
            .item(),
        ],
    },
    Part {
        title: ("按软件单独定", "App by app"),
        items: &[Item::Own(Own {
            fields: rules,
            store: store_rules,
        })],
    },
    Part {
        title: ("不算全屏的软件", "Never full screen"),
        items: &[Item::Own(Own {
            fields: never,
            store: store_never,
        })],
    },
];

fn names<T: Listed>(apps: &[T]) -> Vec<SharedString> {
    apps.iter()
        .map(|app| app.process().to_owned().into())
        .collect()
}

fn list<T: Listed>(apps: &[T], lang: Lang) -> Control {
    let placeholder = if MAC {
        ("进程名，比如 steam_osx", "Process name, such as steam_osx")
    } else {
        ("进程名，比如 cs2.exe", "Process name, such as cs2.exe")
    };
    Control::Items {
        items: names(apps),
        most: APPS_MAX,
        placeholder: say(placeholder, lang),
    }
}

fn kept<T: Listed>(before: &[T], processes: &[SharedString]) -> Vec<T> {
    let mut all = Vec::new();
    for process in processes {
        match find(before, process) {
            Some(known) if find(&all, process).is_none() => all.push(known.clone()),
            _ => all = add(&all, process, ""),
        }
    }
    all
}

fn never(now: &IslandSettings, _: &Facts, lang: Lang) -> Vec<Field> {
    let title = say(
        ("这些程序不算全屏", "Never count these as full screen"),
        lang,
    );
    let control = list::<AppName>(&now.scenes.never_fullscreen, lang);
    vec![Field::new(key(NEVER), title, control).default(Value::Many(Vec::new()))]
}

fn store_never(now: &mut IslandSettings, _: &Facts, path: &str, value: &Value) -> bool {
    match value {
        Value::Many(processes) if path == NEVER => {
            now.scenes.never_fullscreen = kept(&now.scenes.never_fullscreen, processes);
            true
        }
        _ => false,
    }
}

fn rules(now: &IslandSettings, _: &Facts, lang: Lang) -> Vec<Field> {
    let help = if MAC {
        (
            "也可以自己写活动监视器里的进程名。加进来后选它在前台时岛怎么让开",
            "You can also type the process name from Activity Monitor. Then choose how the island makes way",
        )
    } else {
        (
            "也可以自己写任务管理器里的进程名，或粘贴程序的完整路径。加进来后选它在前台时岛怎么让开",
            "You can also type the process name from Task Manager or paste a full path. Then choose how the island makes way",
        )
    };
    let title = say(("软件名单", "Apps"), lang);
    let names = Field::new(key(APPS), title, list::<AppRule>(&now.scenes.apps, lang))
        .help(say(help, lang))
        .default(Value::Many(Vec::new()));
    let each = now.scenes.apps.iter().flat_map(|app| rule(app, lang));
    std::iter::once(names).chain(each).collect()
}

fn rule(app: &AppRule, lang: Lang) -> Vec<Field> {
    let options = [
        ("both", ("贴边，也别打扰", "Tuck and stay quiet")),
        ("tuck", ("只贴边", "Only tuck")),
        ("quiet", ("只是别打扰", "Only stay quiet")),
    ];
    let action = Control::Select {
        options: options
            .map(|(id, words)| Opt::new(id, say(words, lang)))
            .into(),
        value: match app.action {
            AppAction::Both => "both",
            AppAction::Tuck => "tuck",
            AppAction::Quiet => "quiet",
        }
        .into(),
        search: false,
    };
    let name = &app.name;
    let when = match lang {
        Lang::Zh => format!("{name} 在前台时"),
        Lang::En => format!("While {name} is in front"),
    };
    let mut fields = vec![
        Field::new(key(&format!("{ACTION}{}", app.process)), when, action)
            .default(Value::Text("both".into()))
            .help(if *name == app.process { SharedString::default() } else { app.process.clone().into() }),
    ];
    if app.action.tucks() {
        let title = match lang {
            Lang::Zh => format!("{name} 铺满屏幕时才贴边"),
            Lang::En => format!("Tuck only while {name} fills the screen"),
        };
        fields.push(
            Field::new(
                key(&format!("{FILLED}{}", app.process)),
                title,
                Control::Toggle(app.only_when_filled),
            )
            .default(Value::Flag(false)),
        );
    }
    fields
}

fn store_rules(now: &mut IslandSettings, _: &Facts, path: &str, value: &Value) -> bool {
    let apps = &mut now.scenes.apps;
    match value {
        Value::Many(processes) if path == APPS => {
            *apps = kept(apps, processes);
            true
        }
        Value::Text(chosen) => change(apps, path.strip_prefix(ACTION), |app| {
            app.action = match chosen.as_ref() {
                "tuck" => AppAction::Tuck,
                "quiet" => AppAction::Quiet,
                _ => AppAction::Both,
            };
        }),
        Value::Flag(on) => change(apps, path.strip_prefix(FILLED), |app| {
            app.only_when_filled = *on;
        }),
        _ => false,
    }
}

fn change(apps: &mut [AppRule], process: Option<&str>, to: impl FnOnce(&mut AppRule)) -> bool {
    let found = process.and_then(|process| apps.iter_mut().find(|app| app.process == process));
    found.map(to).is_some()
}
