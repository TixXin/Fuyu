use app_kit::Lang;
use gpui::SharedString;

#[macro_use]
mod layout;
#[macro_use]
mod status;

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
            pub fn shared(self, lang: Lang) -> SharedString { self.text(lang).into() }
        }
    };
}

macro_rules! with_place_words {
    ($($before:tt)*) => {
        with_status_words! {
            $($before)*
            PlaceBarRepeated: "收起组件的排列有重复，暂时不能改", "Duplicate items in the closed island layout";
            PlaceBarUnknown: "读不到收起组件的排列", "Can’t read the closed island layout";
            PlaceBarOffer: "插件重复声明了这个收起组件", "The plugin lists this item more than once";
            PlaceBarSource: "无法确认收起组件的来源", "Can’t verify the source of this item";
            PlaceBarChanged: "排列或组件已变，请重新核对", "The layout or item changed. Check it again";
            PlaceBarCheck: "无法确认结果，请核对现在的排列", "Couldn’t confirm the change. Check the current layout";
            PlaceBarFailed: "请核对收起组件的排列后再试", "Check the closed island layout and try again";
            PlaceBarPrevious: "上次更改", "Previous change";
        }
    };
}

with_layout_words!(with_place_words);

impl Word {
    pub fn runtime(runtime: fuyu_api::PluginRuntime) -> Self {
        match runtime {
            fuyu_api::PluginRuntime::Rust => Self::RustPlugin,
            fuyu_api::PluginRuntime::Node => Self::NodePlugin,
        }
    }

    pub const fn runtime_brief(runtime: fuyu_api::PluginRuntime) -> &'static str {
        match runtime {
            fuyu_api::PluginRuntime::Rust => "Rust",
            fuyu_api::PluginRuntime::Node => "Node",
        }
    }
}
