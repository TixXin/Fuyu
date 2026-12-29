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
    pub(crate) fn choices_changed(lang: Lang) -> SharedString {
        match lang {
            Lang::Zh => "选项已变，未移除。请重新选择",
            Lang::En => "Choices changed. Nothing removed. Choose again.",
        }.into()
    }

    pub(crate) fn saving_previous_choices(lang: Lang) -> SharedString {
        match lang {
            Lang::Zh => "正按原名单保存，新选项尚未提交",
            Lang::En => "Saving with the earlier choices. The new list applies next time.",
        }.into()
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
