use crate::words::Lang;

pub struct Words {
    pub name: &'static str,
    pub about: &'static str,
    pub settings: &'static str,
    pub services: &'static str,
    pub hide: &'static str,
    pub hide_others: &'static str,
    pub show_all: &'static str,
    pub quit: &'static str,
    pub edit: &'static str,
    pub undo: &'static str,
    pub redo: &'static str,
    pub cut: &'static str,
    pub copy: &'static str,
    pub paste: &'static str,
    pub select_all: &'static str,
    pub window: &'static str,
    pub minimize: &'static str,
    pub zoom: &'static str,
    pub close: &'static str,
    pub once_more: &'static str,
}

const ZH: Words = Words {
    name: "浮屿",
    about: "关于浮屿",
    settings: "设置…",
    services: "服务",
    hide: "隐藏浮屿",
    hide_others: "隐藏其他",
    show_all: "全部显示",
    quit: "退出浮屿",
    edit: "编辑",
    undo: "撤销",
    redo: "重做",
    cut: "剪切",
    copy: "拷贝",
    paste: "粘贴",
    select_all: "全选",
    window: "窗口",
    minimize: "最小化",
    zoom: "缩放",
    close: "关闭窗口",
    once_more: "再按一次 {} 退出浮屿",
};

const EN: Words = Words {
    name: "Fuyu",
    about: "About Fuyu",
    settings: "Settings…",
    services: "Services",
    hide: "Hide Fuyu",
    hide_others: "Hide Others",
    show_all: "Show All",
    quit: "Quit Fuyu",
    edit: "Edit",
    undo: "Undo",
    redo: "Redo",
    cut: "Cut",
    copy: "Copy",
    paste: "Paste",
    select_all: "Select All",
    window: "Window",
    minimize: "Minimize",
    zoom: "Zoom",
    close: "Close Window",
    once_more: "Press {} again to quit Fuyu",
};

impl Words {
    pub fn of(lang: Lang) -> &'static Self {
        match lang {
            Lang::Zh => &ZH,
            Lang::En => &EN,
        }
    }
}
