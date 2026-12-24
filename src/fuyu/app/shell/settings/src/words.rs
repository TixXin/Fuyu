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
    PluginSettings: "插件设置", "Plugin settings";
    Nothing: "没有可改的设置", "Nothing to set up";
    NothingHint: "开着的插件有设置时，会出现在这里", "Settings of the plugins you turn on show up here";
    Later: "这个版本还不能在这里改", "This version cannot change it here yet";
    NotSaved: "没有存上", "Not saved";
}
