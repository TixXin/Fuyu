use app_kit::Lang;
use gpui::SharedString;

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
    Island: "浮屿", "Fuyu";
    Pages: "页面", "Pages";
    Fold: "收起", "Close";
    PreviousPage: "上一页", "Previous page";
    NextPage: "下一页", "Next page";
    Dismiss: "知道了", "Dismiss";
    Starting: "加载中", "Loading";
    Stuck: "没反应", "Not responding";
    StuckHint: "这个插件停下了，重试会重新启动它", "This plugin has stopped. Retry starts it again.";
    Retry: "重试", "Retry";
    NoPages: "还没有插件", "No plugins yet";
    NoPagesHint: "装上插件以后，它们的页会出现在这里", "Pages from your plugins will show up here";
}

pub fn more_banners(count: usize, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("还有 {count} 条").into(),
        Lang::En => format!("{count} more").into(),
    }
}

pub fn hidden_items(count: usize, lang: Lang) -> SharedString {
    match lang {
        Lang::Zh => format!("还有 {count} 项没放下").into(),
        Lang::En if count == 1 => "1 more item".into(),
        Lang::En => format!("{count} more items").into(),
    }
}
