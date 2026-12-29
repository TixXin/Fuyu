use app_kit::Lang;
use gpui::SharedString;

pub(super) type Say = (&'static str, &'static str);

pub(super) const SEARCH: Say = ("搜索命令、插件或键位", "Search commands, plugins, or keys");
pub(super) const PROBE: Say = ("按一下反查", "Find by key");
pub(super) const PROBE_LISTENING: Say = ("按下组合键… (Esc 取消)", "Press keys… (Esc to cancel)");
pub(super) const PROBE_FREE: Say = ("这组键空闲，可以直接分配", "Available — not assigned to any command");
pub(super) const PROBE_USED: Say = ("已被占用：", "Assigned to: ");
pub(super) const PROBE_CONFLICT: Say = ("存在冲突，同时绑定了：", "Conflict — shared by: ");
pub(super) const PROBE_LOCATE: Say = ("定位 ›", "Locate ›");
pub(super) const TAB_ALL: Say = ("全部", "All");
pub(super) const TAB_GLOBAL: Say = ("全局", "Global");
pub(super) const TAB_ISLAND: Say = ("岛内", "On Island");
pub(super) const TAB_REFERENCE: Say = ("速查", "Reference");
pub(super) const FILTER_BOUND: Say = ("已设", "Set");
pub(super) const FILTER_ISSUE: Say = ("异常", "Issues");
pub(super) const STAT_BOUND: Say = ("已设 {}", "{} set");
pub(super) const STAT_ISSUES: Say = ("{} 项需处理", "{} need attention");
pub(super) const STAT_CLEAN: Say = ("无冲突", "No conflicts");
pub(super) const CONFLICT_HEADING: Say = ("有 {} 组快捷键需要处理", "{} shortcut issues need attention");
pub(super) const CONFLICT_HEADING_ONE: Say = ("有 1 组快捷键需要处理", "1 shortcut issue needs attention");
pub(super) const CONFLICT_SUB: Say = (
    "系统占用或命令重复会导致按键无法触发，点右侧可直接定位修改",
    "Shortcuts taken by another app or assigned twice will not fire. Jump straight to fix them",
);
pub(super) const CONFLICT_FIX: Say = ("去修改", "Fix");
pub(super) const CONFLICT_DUP: Say = ("多个命令绑定了同一组键", "Shared by multiple commands");
pub(super) const SECTION_ISLAND: Say = ("岛 · 全局快捷键", "Island · Global shortcuts");
pub(super) const SCOPE_GLOBAL: Say = ("任何程序里都能触发", "Works from any app");
pub(super) const SECTION_PLUGINS: Say = ("插件快捷键", "Plugin shortcuts");
pub(super) const SECTION_PAGING: Say = ("岛内翻页与键盘", "Island paging and keyboard");
pub(super) const SCOPE_ISLAND: Say = ("岛展开或悬停时生效", "Active while focused or hovered");
pub(super) const SECTION_WINDOW: Say = ("设置窗口的按键", "Settings window keys");
pub(super) const SCOPE_WINDOW: Say = ("只读 · 窗口内生效", "Read-only · In this window");
pub(super) const SECTION_FIXED: Say = ("岛上固定操作", "Fixed island controls");
pub(super) const SCOPE_FIXED: Say = ("只读 · 随时可用", "Read-only · Always on");
pub(super) const PREVIEW_DIGITS: Say = ("直达第 1–9 页", "Jump to page 1–9");
pub(super) const PREVIEW_CYCLE: Say = ("上一页 / 下一页", "Previous / Next page");
pub(super) const PREVIEW_ARROWS: Say = ("方向键翻页与开合", "Arrows to turn & toggle");
pub(super) const PREVIEW_HOVER_ON: Say = ("悬停即接管", "Takes focus on hover");
pub(super) const PREVIEW_HOVER_OFF: Say = ("点击后响应", "Click to focus");
pub(super) const PREVIEW_OFF: Say = ("已关闭", "Off");
pub(super) const DIGIT_TITLE: Say = ("数字键翻页时按住的键", "Key to hold for turning pages by number");
pub(super) const DIGIT_HELP: Say = ("按住修饰键再按数字 1–9，直接切到对应页面", "Hold this modifier and press 1–9 to jump straight to that page");
pub(super) const NEXT_TITLE: Say = ("下一页", "Next page");
pub(super) const PREV_TITLE: Say = ("上一页", "Previous page");
pub(super) const ARROWS_TITLE: Say = ("方向键翻页和展开收起", "Arrow keys turn pages and open or close");
pub(super) const ARROWS_HELP: Say = ("左右方向键切换页面，上下方向键展开或收起岛", "Left/Right turns pages, Up/Down opens or closes the panel");
pub(super) const HOVER_TITLE: Say = ("悬停时接管键盘", "Take the keyboard on hover");
pub(super) const HOVER_HELP: Say = (
    "鼠标停在岛上就能按翻页键。会从正在用的窗口拿走键盘，移开后还回去",
    "Page keys work as soon as the pointer rests on the island, and return focus when you leave",
);
pub(super) const RECORD_PROMPT: Say = ("点击录制", "Record");
pub(super) const LISTENING_HINT: Say = ("⌫ 清空 · Esc 取消", "⌫ Clear · Esc Cancel");
pub(super) const CLEAR_ACTION: Say = ("清除快捷键", "Clear shortcut");
pub(super) const RESET_ACTION: Say = ("恢复默认", "Restore default");
pub(super) const NO_PLUGINS_TITLE: Say = ("还没有提供快捷键的插件", "No plugins provide shortcuts yet");
pub(super) const NO_PLUGINS_HINT: Say = (
    "安装提供全局命令的插件后，它们的快捷键会自动汇总在这里",
    "Install plugins with commands and their global shortcuts will appear here",
);
pub(super) const NO_MATCH_HINT: Say = (
    "换个关键词、清空筛选，或者用「按一下反查」直接按键查找",
    "Try another keyword, clear filters, or use Find by key above",
);
pub(super) const FIXED_COLLAPSE: Say = ("收起展开的面板", "Collapse open panel");
pub(super) const FIXED_MOVE: Say = ("调整岛的位置", "Move the island");
pub(super) const FIXED_DRAG: Say = ("长按拖动", "Long-press drag");

pub(super) const fn text(say: Say, lang: Lang) -> &'static str {
    match lang {
        Lang::Zh => say.0,
        Lang::En => say.1,
    }
}

pub(super) fn shared(say: Say, lang: Lang) -> SharedString {
    text(say, lang).into()
}
