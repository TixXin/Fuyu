use fuyu_api::{Command, Words};

pub const OWNER: &str = "fuyu";
pub const OPEN: &str = "open-island";
pub const LAYER: &str = "island-layer";
pub const LOCK: &str = "island-lock";

fn words(zh: &str, en: &str) -> Words {
    Words::new(zh.to_owned(), en.to_owned())
}

pub fn title() -> Words {
    words("岛", "Island")
}

fn command(id: &str, title: Words) -> Command {
    Command::new(id.to_owned(), title)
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
        command(LOCK, words("锁定 / 解锁岛", "Lock or unlock the island")).with_in_tray(true),
    ]
}

pub fn hint(owner: &str, id: &str) -> Words {
    match (owner, id) {
        (OWNER, OPEN) => words(
            "在任何程序里按下就展开岛，再按一次收起",
            "Opens the island from any app. Press again to close it",
        ),
        (OWNER, LAYER) if cfg!(target_os = "macos") => words(
            "按一次，岛退到窗口后面，不挡菜单栏。再按一次，或点菜单栏图标的卡片，就回到最前",
            "Puts the island behind your windows, off the menu bar. Press again, or use the menu bar card, to bring it back",
        ),
        (OWNER, LAYER) => words(
            "按一次，岛退到窗口后面，不挡标签页和工具栏。再按一次，或点托盘卡片，就回到最前",
            "Puts the island behind your windows, off tabs and toolbars. Press again, or use the tray card, to bring it back",
        ),
        (OWNER, LOCK) => words(
            "展开时按下，面板一直开着；收起时按下，鼠标路过也不展开。再按一次解锁",
            "Keeps the panel open, or keeps it from opening on hover, whichever it is now. Press again to unlock",
        ),
        _ => Words::default(),
    }
}
