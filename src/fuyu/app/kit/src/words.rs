use gpui::SharedString;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    Zh,
    En,
}

impl Lang {
    pub(crate) fn more_lines(self, count: usize) -> SharedString {
        match self {
            Self::Zh => format!("展开，还有 {count} 行").into(),
            Self::En if count == 1 => "Show 1 more line".into(),
            Self::En => format!("Show {count} more lines").into(),
        }
    }

    pub(crate) fn unseen_lines(self, count: usize) -> SharedString {
        match self {
            Self::Zh => format!("太长了，还有 {count} 行没显示").into(),
            Self::En if count == 1 => "Too long, 1 more line is not shown".into(),
            Self::En => format!("Too long, {count} more lines are not shown").into(),
        }
    }
}

impl Lang {
    pub fn weekday(self, from_monday: usize) -> SharedString {
        let at = from_monday.min(6);
        match self {
            Self::Zh => ["周一", "周二", "周三", "周四", "周五", "周六", "周日"][at],
            Self::En => ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][at],
        }
        .into()
    }

    pub(crate) fn same_lines(self, count: usize) -> SharedString {
        match self {
            Self::Zh => format!("{count} 行没有变").into(),
            Self::En if count == 1 => "1 unchanged line".into(),
            Self::En => format!("{count} unchanged lines").into(),
        }
    }

    pub(crate) fn changed_lines(self, added: usize, removed: usize) -> SharedString {
        match self {
            Self::Zh => format!("加 {added} 行，删 {removed} 行").into(),
            Self::En => format!("{added} added, {removed} removed").into(),
        }
    }
}

impl Lang {
    pub(crate) fn week_number(self, week: i8) -> SharedString {
        match self {
            Self::Zh => format!("第 {week} 周").into(),
            Self::En => format!("Week {week}").into(),
        }
    }
}

impl Lang {
    pub(crate) fn last_low_high(self, last: &str, low: &str, high: &str) -> String {
        match self {
            Self::Zh => format!("最新 {last}，最低 {low}，最高 {high}"),
            Self::En => format!("latest {last}, lowest {low}, highest {high}"),
        }
    }

    pub(crate) fn in_all(self, total: &str) -> String {
        match self {
            Self::Zh => format!("一共 {total}"),
            Self::En => format!("{total} in all"),
        }
    }

    pub(crate) fn most_on(self, day: &str, value: &str) -> String {
        match self {
            Self::Zh => format!("最多的是{day}，{value}"),
            Self::En => format!("most on {day}, {value}"),
        }
    }

    pub(crate) fn placed_of(self, on: usize, all: usize) -> String {
        match self {
            Self::Zh if on == 0 => "没放".to_owned(),
            Self::En if on == 0 => "None".to_owned(),
            Self::Zh if on == all => format!("{all} 个都放了"),
            Self::En if on == all => format!("All {all}"),
            Self::Zh => format!("放了 {on} 个"),
            Self::En => format!("{on} of {all}"),
        }
    }

    pub(crate) fn some_of(self, on: usize, all: usize) -> String {
        match self {
            Self::Zh => format!("{all} 个里开了 {on} 个"),
            Self::En => format!("{on} of {all} on"),
        }
    }

    pub(crate) const fn comma(self) -> &'static str {
        match self {
            Self::Zh => "，",
            Self::En => ", ",
        }
    }
}

macro_rules! words {
    ($($name:ident: $zh:literal, $en:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Word { $($name),* }

        impl Word {
            pub const ALL: &'static [Self] = &[$(Self::$name),*];

            pub const fn text(self, lang: Lang) -> &'static str {
                match (self, lang) {
                    $((Self::$name, Lang::Zh) => $zh, (Self::$name, Lang::En) => $en,)*
                }
            }

            pub fn shared(self, lang: Lang) -> SharedString {
                self.text(lang).into()
            }
        }
    };
}

words! {
    Confirm: "确定？", "Sure?";
    Busy: "正在处理", "Working";
    More: "展开", "Show more";
    Less: "收起", "Show less";
    Others: "更多", "More";
    SideHide: "收起侧栏", "Hide sidebar";
    SideShow: "展开侧栏", "Show sidebar";
    SideToRight: "长按拖到右边，或右键换边", "Hold and drag right, or right-click to switch sides";
    SideToLeft: "长按拖到左边，或右键换边", "Hold and drag left, or right-click to switch sides";
    Undo: "撤销", "Undo";
    Close: "关闭", "Close";
    WindowMinimize: "最小化", "Minimize";
    WindowMaximize: "最大化", "Maximize";
    WindowRestore: "还原", "Restore";
    WindowClose: "关闭窗口", "Close window";
    Rename: "改名", "Rename";
    RowGone: "列表已更新，请重新选择", "The list changed. Please choose again.";
    Back: "返回", "Back";
    Nothing: "这里还没有内容", "Nothing here yet";
    NotKept: "没存上", "Not saved";
    Picture: "图片", "Picture";
    PicturesFull: "图片够多了", "No more pictures fit";
    Copy: "复制", "Copy";
    Copied: "复制好了", "Copied";
    LineAdded: "加上", "Added";
    LineRemoved: "删掉", "Removed";
    LineEnds: "行尾的换行变了", "Line endings changed";
    NoChange: "没有改动", "No changes";
    PressKeys: "按下新的快捷键", "Press the new keys";
    Kept: "已填，再填会换掉", "Set. Type to replace";
    NotFilled: "没填", "Not set";
    ClearSure: "真的清空？", "Really clear?";
    Browse: "选择…", "Choose...";
    Hue: "色相", "Hue";
    Strength: "鲜艳", "Strength";
    Light: "明暗", "Lightness";
    NotSet: "未设置", "Not set";
    NeedsMore: "要和 Ctrl、Alt 这类键一起按", "Press it together with Ctrl or Alt";
    NeedsMoreOnMac: "要和 Ctrl、Alt、Cmd 这类键一起按", "Press it together with Ctrl, Alt or Cmd";
    NotThisKey: "这个键不能用", "This key cannot be used";
    SortedDown: "从大到小", "Largest first";
    SortedUp: "从小到大", "Smallest first";
    Search: "搜索", "Search";
    SearchPage: "在本页搜索", "Search this page";
    Tabs: "标签页", "Tabs";
    NoMatch: "没有匹配的", "No matches";
    Choose: "请选择", "Choose";
    Clear: "清空", "Clear";
    ShowPassword: "显示密码", "Show password";
    HidePassword: "隐藏密码", "Hide password";
    CapsLock: "大写锁定开着", "Caps Lock is on";
    NotNumber: "要填数字", "Enter a number";
    NotTime: "时间写成 08:30 这样", "Use a time like 08:30";
    TooSmall: "太小了", "Too small";
    TooBig: "太大了", "Too large";
    Increase: "加", "Increase";
    Decrease: "减", "Decrease";
    Add: "添加", "Add";
    Remove: "删除", "Remove";
    MoveUp: "上移", "Move up";
    MoveDown: "下移", "Move down";
    MoveLeft: "往左挪一位", "Move left";
    MoveRight: "往右挪一位", "Move right";
    Reset: "恢复默认", "Reset";
    ValueOn: "开", "on";
    ValueOff: "关", "off";
    TurnsBack: "现在是「{from}」，恢复成「{to}」", "Now {from}, goes back to {to}";
    Changed: "改过", "Changed";
    New: "新", "New";
    PictureGone: "图片不在了", "The picture is gone";
    PictureBroken: "图片打不开", "This picture cannot be opened";
    PictureTooBig: "图片太大", "This picture is too large";
    PictureBlocked: "没有加载远程图片", "Remote picture not loaded";
    PictureNoRoom: "放不下更多图片了", "No room for more pictures";
    ZoomIn: "放大", "Zoom in";
    ZoomOut: "缩小", "Zoom out";
    Turn: "向右转", "Rotate right";
    Loading: "加载中", "Loading";
    JustNow: "刚刚", "Just now";
    Today: "今天", "Today";
    MonthBefore: "上个月", "Previous month";
    MonthAfter: "下个月", "Next month";
    WeekShort: "周", "Wk";
    DayRest: "放假", "Day off";
    DayWork: "调班", "Working day";
    RestShort: "休", "H";
    WorkShort: "班", "W";
    Fewer: "少", "Less";
    Greater: "多", "More";
    NoValue: "没有数", "No value";
    SoundOn: "有声音", "Sound";
    SoundOff: "没有声音", "Silent";
    Interlude: "间奏", "Interlude";
    NoWordsNow: "现在没有词", "No words now";
    Yesterday: "昨天", "Yesterday";
    Tomorrow: "明天", "Tomorrow";
    AllDay: "全天", "All day";
    Now: "现在", "Now";
    Over: "已结束", "Over";
    GoingOn: "正在进行", "Happening now";
    Unread: "有新内容", "New items";
    MarkRect: "矩形", "Rectangle";
    MarkEllipse: "椭圆", "Ellipse";
    MarkLine: "直线", "Line";
    MarkArrow: "箭头", "Arrow";
    MarkPen: "画笔", "Pen";
    MarkHighlighter: "荧光笔", "Highlighter";
    MarkText: "文字", "Text";
    MarkMosaic: "马赛克", "Mosaic";
    MarkBlur: "模糊", "Blur";
    MarkSpotlight: "聚光灯", "Spotlight";
    MarkMagnify: "放大镜", "Magnifier";
    MarkNumber: "序号", "Number";
    MarkThin: "细", "Thin";
    MarkMedium: "中", "Medium";
    MarkThick: "粗", "Thick";
    MarkNoFill: "不填充", "No fill";
    MarkSoftFill: "半透明填充", "Soft fill";
    MarkSolidFill: "实心填充", "Solid fill";
    MarkColor: "颜色", "Color";
    MarkTextBox: "文字加底色", "Text background";
    MarkDelete: "删除标注", "Delete mark";
    MarkRedo: "重做", "Redo";
    MarkDone: "完成", "Done";
    MarkCancel: "取消", "Cancel";
    MarkTools: "标注工具", "Annotation tools";
    MarkUnsaved: "标注还没保存，再按一次 Esc 放弃", "Marks are not saved. Press Esc again to discard";
    MarkWriting: "标注文字", "Mark text";
    MarkPicture: "正在标注的图片", "Picture being marked up";
    PickOverlay: "屏幕选区", "Screen selection";
    PickSurface: "定住的屏幕画面", "Frozen screen";
    PickAny: "点一下窗口，或者拖一个框 · Esc 取消", "Click a window or drag a region. Esc cancels";
    PickOnlyWindow: "点一下要的窗口 · Esc 取消", "Click the window you want. Esc cancels";
    PickQuick: "拖一个框，松开就完成 · Esc 取消", "Drag a region and let go. Esc cancels";
    PickSize: "改选区大小", "Change the selection size";
    PickCopyKey: "C 复制颜色", "C copies the color";
    PickMeasureKey: "按住 M 量距离", "Hold M to measure";
    PickArrows: "方向键", "Arrow keys";
    PickArrowsDoes: "移动选区，按住 Shift 改大小", "Move the area, Shift resizes";
    PickColorCopied: "已复制颜色", "Color copied";
    LongTitle: "长截图", "Long screenshot";
    LongStart: "开始自动滚动", "Start auto-scroll";
    LongPause: "暂停自动滚动", "Pause auto-scroll";
    LongResume: "继续自动滚动", "Resume auto-scroll";
    LongSideways: "改成横向拼接", "Stitch sideways instead";
    LongDown: "改回竖向拼接", "Back to stitching downwards";
    LongSave: "保存", "Save";
    LongReady: "按空格开始自动滚动，也可以自己在框里滚", "Press Space to start scrolling, or scroll inside the frame yourself";
    LongScrolling: "正在往下滚动拼接……", "Scrolling down and stitching...";
    LongScrollingRight: "正在往右滚动拼接……", "Scrolling right and stitching...";
    LongPaused: "已暂停。可以自己在框里滚动，照样拼上", "Paused. Scroll inside the frame yourself and it keeps stitching";
    LongEnd: "到底了，点完成就复制", "Reached the end. Press Done to copy";
    LongFast: "这一下滚太多，接不上了。往回滚一点就好", "That scroll went too far to join up. Scroll back a little";
    LongFull: "已到 2 万像素上限", "Reached the 20,000 px limit";
    LongBarred: "自动滚动要先在系统设置里给浮屿开「辅助功能」。也可以自己在框里滚", "To scroll by itself, Fuyu needs Accessibility in System Settings. You can also scroll inside the frame yourself";
    LongKeys: "空格 开始 / 暂停 · H 横向 / 竖向 · Enter 完成 · Esc 取消", "Space start / pause, H sideways / down, Enter done, Esc cancel";
    PickShortcuts: "快捷键", "Shortcuts";
    PickDrag: "拖动", "Drag";
    PickDragDoes: "框选（Shift 正方形）", "Select (Shift for a square)";
    PickClick: "单击", "Click";
    PickClickDoes: "选窗口或控件", "Pick a window or control";
    PickWheel: "滚轮", "Wheel";
    PickWheelDoes: "换层级", "Change level";
    PickColorDoes: "复制颜色", "Copy the color";
    PickMeasureDoes: "按住量距离", "Hold to measure";
    PickUndoDoes: "撤销和重做", "Undo and redo";
    PickDeleteDoes: "删除选中的标注", "Delete the picked mark";
    PickHideDoes: "收起这张卡片", "Hide this card";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_word_is_there_in_both_languages() {
        for word in Word::ALL {
            let (zh, en) = (word.text(Lang::Zh), word.text(Lang::En));
            assert!(!zh.is_empty() && !en.is_empty(), "{word:?}");
            assert!(en.is_ascii(), "{word:?}");
            assert!(!zh.is_ascii(), "{word:?}");
        }
        assert_eq!(Word::NotSet.text(Lang::Zh), "未设置");
        assert_eq!(Word::NotSet.text(Lang::En), "Not set");
    }
}
