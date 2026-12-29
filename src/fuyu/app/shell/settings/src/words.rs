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

with_layout_words!(with_status_words);

impl Word {
    pub(crate) const fn notice_cancelled(lang: Lang) -> &'static str {
        match lang {
            Lang::Zh => "已取消确认",
            Lang::En => "Confirmation cancelled",
        }
    }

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
