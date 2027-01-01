use app_kit::{Lang, badge};
use gpui::SharedString;

words! {
    Board: "首页组件", "Home widgets";
    Glance: "浮笺组件", "Glance widgets";
    GlanceHint: "加上几个，指着岛就能翻到", "Add a few to flip to them when you point at the island";
    Edit: "调整布局", "Edit layout";
    Done: "完成", "Done";
    FinishEditing: "完成调整", "Finish editing layout";
    Add: "添加组件", "Add widget";
    Undo: "撤回", "Undo";
    Remove: "拿掉", "Remove";
    Size: "大小", "Size";
    Order: "位置", "Position";
    Earlier: "往前挪", "Move earlier";
    Later: "往后挪", "Move later";
    PageOn: "挪到下一页", "Move to the next page";
    PageBack: "挪到上一页", "Move to the previous page";
    Settings: "组件设置", "Widget settings";
    Empty: "还没有组件", "No widgets yet";
    Cleared: "首页已清空", "Home is empty";
    EmptyHint: "加上几个，打开浮屿就能看到", "Add a few to see them when Fuyu opens";
    NoneHint: "装上带小组件的插件以后，可以加到这里", "Install a plugin that has widgets to add them here";
    Gone: "插件没装或关着", "Plugin missing or off";
    GoneShort: "没装或已停用", "Missing or off";
    StuckShort: "没反应", "No response";
    Full: "放满了", "The board is full";
    EditHint: "拖动换位置，点一下换大小", "Drag to move, click to resize";
    Undone: "撤回了", "Undone";
    Keys: "方向键选组件，Alt 加方向键挪动，空格换大小，回车看更多，Delete 拿掉，Ctrl 加 Z 撤回", "Arrow keys choose a widget, Alt with arrows moves it, Space resizes, Enter shows more, Delete removes, Ctrl with Z undoes";
    NewPage: "放到新的一页", "Goes on a new page";
    Restore: "以前用过的插件", "Previously used plugins";
    Review: "查看名单", "View list";
    Less: "收起名单", "Hide list";
    Manual: "查看详情", "View details";
    HideDetails: "收起详情", "Hide details";
    RustPlugin: "Rust 插件", "Rust plugin";
    NodePlugin: "Node 插件", "Node plugin";
    SkipRestore: "跳过，不再提醒", "Skip and stop reminders";
    SkipPrompt: "要关闭这批插件的补装提醒吗？浮屿也可能不再提醒你补装未列出的旧插件。以后可手动安装。", "Stop reminders for these plugins? They may also stop for old plugins not listed here. You can install them manually later.";
    ConfirmSkip: "确认跳过", "Confirm skip";
    ConfirmRestore: "确认补装", "Confirm install";
    Cancel: "取消", "Cancel";
    AwaitReply: "正在等待处理结果", "Waiting for a response";
    AwaitMarket: "正在等待插件市场提供名单", "Waiting for the plugin catalog";
    RestoreStorage: "无法读写补装记录", "Couldn't read or save the installation record";
    RestoreDamaged: "无法读取以前的插件设置", "Couldn't read your previous plugin settings";
}

pub fn keys(lang: Lang) -> String {
    let named = |words: String, key: &str| words.replace(key, &badge::Keys::in_window(key).shown());
    ["Alt", "Ctrl"].into_iter().fold(Word::Keys.text(lang).to_owned(), named)
}

pub fn place(
    name: &str,
    at: usize,
    count: usize,
    cells: (usize, usize),
    lang: Lang,
) -> SharedString {
    let (wide, tall) = cells;
    match lang {
        Lang::Zh => format!("{name}，第 {at} 个，共 {count} 个，{wide} 乘 {tall}").into(),
        Lang::En => format!("{name}, {at} of {count}, {wide} by {tall}").into(),
    }
}

pub fn page(at: usize, count: usize, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("第 {at} 页，共 {count} 页").into(),
        Lang::En => format!("Page {at} of {count}").into(),
    }
}

pub fn about(word: Word, name: &str, lang: Lang) -> SharedString {
    let act = word.text(lang);
    match lang {
        Lang::Zh => format!("{act}「{name}」").into(),
        Lang::En => format!("{act}: {name}").into(),
    }
}

pub fn removal_position(page: Option<usize>, row: usize, col: usize, lang: Lang) -> String {
    match (lang, page) {
        (Lang::Zh, Some(page)) => format!("第{page}页 {row}行{col}列"),
        (Lang::En, Some(page)) => format!("Page {page} · Row {row}, Col {col}"),
        (Lang::Zh, None) => format!("{row} 行 {col} 列"),
        (Lang::En, None) => format!("Row {row}, Col {col}"),
    }
}

pub fn removed(name: &str, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("拿掉了「{name}」").into(),
        Lang::En => format!("Removed {name}").into(),
    }
}

pub fn unseen(name: &str, at: usize, count: usize, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("「{name}」第 {at} 个（共 {count} 个）内容没出来，按回车从菜单拿掉").into(),
        Lang::En => format!("{name}, {at} of {count}, not loaded. Press Enter to remove it").into(),
    }
}

pub fn added(name: &str, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("加上了「{name}」").into(),
        Lang::En => format!("Added {name}").into(),
    }
}

pub fn pushed(names: &[SharedString], page: usize, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("「{}」会挪到第 {page} 页", names.join("」「")).into(),
        Lang::En => format!("{} will move to page {page}", names.join(", ")).into(),
    }
}

pub fn size(cells: (usize, usize)) -> SharedString {
    format!("{}×{}", cells.0, cells.1).into()
}
