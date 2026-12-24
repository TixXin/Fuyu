use crate::row::{Kind, Part, row};

pub const PARTS: &[Part] = &[
    Part {
        title: ("翻页", "Turning pages"),
        items: &[
            row(
                "arrows",
                ("面板两侧显示翻页箭头", "Page arrows beside the panel"),
                Kind::Toggle,
            )
            .help(
                "鼠标移进面板时左右两边淡淡出现，点一下翻页",
                "They appear on both sides while the pointer is in the panel",
            )
            .item(),
            row(
                "arrow_keys",
                (
                    "方向键 / Tab 翻页和展开收起",
                    "Arrow keys and Tab turn pages and open or close",
                ),
                Kind::Toggle,
            )
            .item(),
            row(
                "swipe",
                ("触控板左右滑动翻页", "Swipe sideways to turn pages"),
                Kind::Toggle,
            )
            .help(
                "一次滑动只翻一页，能左右滚动的地方照常滚动",
                "One swipe turns one page. Places that scroll sideways still do",
            )
            .item(),
        ],
    },
    Part {
        title: ("快捷键", "Shortcuts"),
        items: &[
            row(
                "digits",
                (
                    "按住它再按数字键，去第几页",
                    "Hold it and press a number to go to that page",
                ),
                Kind::Drop(&[
                    ("Alt", "Alt", "Alt"),
                    ("Ctrl", "Ctrl", "Ctrl"),
                    ("Ctrl+Alt", "Ctrl + Alt", "Ctrl + Alt"),
                    ("Alt+Shift", "Alt + Shift", "Alt + Shift"),
                    ("Ctrl+Shift", "Ctrl + Shift", "Ctrl + Shift"),
                ]),
            )
            .item(),
            row("next", ("下一页", "Next page"), Kind::Key).item(),
            row("previous", ("上一页", "Previous page"), Kind::Key).item(),
        ],
    },
];
