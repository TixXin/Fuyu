use fuyu_api::{Command, Words};

pub const OWNER: &str = "fuyu";
pub const OPEN: &str = "open-island";
pub const LAYER: &str = "island-layer";

fn words(zh: &str, en: &str) -> Words {
    Words {
        zh: zh.to_owned(),
        en: en.to_owned(),
    }
}

pub fn title() -> Words {
    words("岛", "Island")
}

fn command(id: &str, title: Words) -> Command {
    Command {
        id: id.to_owned(),
        title,
        icon: None,
        key: None,
        mac_key: None,
        opens_island: false,
        takes_selection: false,
        only_in: Vec::new(),
        in_tray: false,
        opens_links: Vec::new(),
        opens_files: Vec::new(),
        accepts: Vec::new(),
        fallback: false,
        extra: Default::default(),
    }
}

pub fn commands() -> Vec<Command> {
    vec![
        command(
            OPEN,
            words("展开 / 收起面板", "Expand or collapse the panel"),
        ),
        command(
            LAYER,
            words("切换岛的上下层", "Send the island back / bring it to front"),
        ),
    ]
}

pub fn hint(owner: &str, id: &str) -> Words {
    match (owner, id) {
        (OWNER, OPEN) => words(
            "在任何程序里按下可展开岛的面板，已展开时再按一次收起；默认不设。",
            "Pressed anywhere, expands the island panel; press again while open to collapse it. Off by default.",
        ),
        (OWNER, LAYER) if cfg!(target_os = "macos") => words(
            "按一次，岛退到所有窗口下面，不再挡住菜单栏和窗口顶部；再按一次回到最前。默认不设；退下去前岛上会提示一下，菜单栏图标的卡片里也能叫回最前。只改前后层，位置和贴边不变；重启浮屿后回到最前。",
            "Press once to put the island behind every window so it no longer covers the menu bar or window tops; press again to bring it back to the front. Off by default; the island says so before it goes, and the menu bar card can bring it back. Only the stacking order changes, not the position or tuck; Fuyu starts in front again after a restart.",
        ),
        (OWNER, LAYER) => words(
            "按一次，岛退到所有窗口下面，不再挡住浏览器标签页、工具栏；再按一次回到最前。默认不设；退下去前岛上会提示一下，托盘卡片里也能叫回最前。只改前后层，位置和贴边不变；重启浮屿后回到最前。",
            "Press once to put the island behind every window so it no longer covers browser tabs or toolbars; press again to bring it back to the front. Off by default; the island says so before it goes, and the tray card can bring it back. Only the stacking order changes, not the position or tuck; Fuyu starts in front again after a restart.",
        ),
        _ => Words::default(),
    }
}
