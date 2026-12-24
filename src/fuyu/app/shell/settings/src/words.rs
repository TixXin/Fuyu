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
    Approvals: "代答审批", "Answering approvals";
    DeputyAsk: "谁能替我点「允许」", "Who may press Allow for me";
    DeputyHelp: "AI 要审批时只认这一个插件代答，每次都留记录", "Only this plugin may answer AI approvals for you, and every answer is noted";
    Nobody: "没有人", "Nobody";
    DeputyStop: "一键关掉", "Stop in one press";
    DeputyOff: "关掉代答", "Turn off";
    HookAsk: "的审批由谁接", "approvals are taken by";
}
