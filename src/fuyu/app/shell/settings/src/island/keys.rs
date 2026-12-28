use app_shell_core::pages::shortcut::{NEXT, PREVIOUS};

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
                "平时不显示，鼠标靠近左右两边的中间时出现，点一下翻页",
                "Hidden until the pointer comes near the middle of the left or right side",
            )
            .item(),
            row(
                "arrow_keys",
                (
                    "方向键翻页和展开收起",
                    "Arrow keys turn pages and open or close",
                ),
                Kind::Toggle,
            )
            .item(),
            row(
                "hover_takes_keyboard",
                (
                    "悬停时接管键盘",
                    "Take the keyboard on hover",
                ),
                Kind::Toggle,
            )
            .help(
                "鼠标停在岛上就能按翻页键。会从正在用的窗口拿走键盘，移开后还回去",
                "Page keys work as soon as the pointer rests on the island. The window you are using gets the keyboard back when you leave",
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
        title: ("翻页键", "Keys that turn pages"),
        items: &[
            row(
                "digits",
                (
                    "数字键翻页时按住的键",
                    "Key to hold for turning pages by number",
                ),
                Kind::Held(&["Alt", "Ctrl", "Ctrl+Alt", "Alt+Shift", "Ctrl+Shift"]),
            )
            .item(),
            row("next", ("下一页", "Next page"), Kind::Key(NEXT)).item(),
            row("previous", ("上一页", "Previous page"), Kind::Key(PREVIOUS)).item(),
        ],
    },
];
