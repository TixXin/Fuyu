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
    NothingHint: "开着的插件有设置或权限时，会出现在这里", "Settings and access of the plugins you turn on show up here";
    Later: "这个版本还不能在这里改", "This version cannot change it here yet";
    NotSaved: "没有存上", "Not saved";
    AsksMore: "下面标着“还没允许”的，点了允许插件才能用", "The plugin cannot use what is not allowed yet until you allow it";
    NotYet: "还没允许", "Not allowed yet";
    NewAccess: "上面这些新权限", "The new access above";
    Allow: "允许", "Allow";
    Allowed: "已经允许；收回后插件会重启一次", "Allowed. Taking it back restarts the plugin";
    TakeBack: "收回", "Take back";
    ReallyTakeBack: "确定收回", "Really take back";
    AnySite: "访问任何公网网站", "Reach any public website";
    LocalNetwork: "访问这台电脑和局域网里的设备", "Reach this computer and devices on the local network";
}
