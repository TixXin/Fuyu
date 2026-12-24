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
    Undo: "撤销", "Undo";
    Close: "关闭", "Close";
    Rename: "改名", "Rename";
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
    NotSet: "没有设", "Not set";
    NeedsMore: "要和 Ctrl、Alt 这类键一起按", "Press it together with Ctrl or Alt";
    NotThisKey: "这个键不能用", "This key cannot be used";
    Search: "搜索", "Search";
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
    Reset: "恢复默认", "Reset";
    Changed: "改过", "Changed";
    New: "新", "New";
    PictureGone: "图片不在了", "The picture is gone";
    PictureBroken: "图片打不开", "This picture cannot be opened";
    PictureTooBig: "图片太大", "This picture is too large";
    PictureBlocked: "没有加载远程图片", "Remote picture not loaded";
    ZoomIn: "放大", "Zoom in";
    ZoomOut: "缩小", "Zoom out";
    Turn: "向右转", "Rotate right";
    Loading: "加载中", "Loading";
    JustNow: "刚刚", "Just now";
    Yesterday: "昨天", "Yesterday";
    Unread: "有新内容", "New items";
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
    }
}
