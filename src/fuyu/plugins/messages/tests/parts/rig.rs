use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_contracts_island::{FakeIsland, IslandV1};
use fuyu_contracts_messages::{Post, Source};
use fuyu_contracts_plugins::commands::{CommandsV1, FakeCommands, Plugin as Installed};
use fuyu_plugin::Surface;
use fuyu_plugin::api::{Inbound, UserAct};
use fuyu_plugin::fake::Fake;
use fuyu_plugin::view::Action;
use fuyu_system_data::fs::{FakeFs, FsV1};
use fuyu_system_base::timer::{Every, FakeTimer, Timer, TimerV1};
use fuyu_system_desktop::apps::{App, AppsV1, FakeApps};
use fuyu_system_desktop::windows::{Bounds, FakeWindows, Window, WindowsV1};
use fuyu_system_input::clipboard::{ClipboardV1, FakeClipboard};
use fuyu_system_integration::notify::{Access, FakeNotify, Notice, Notices, NotifyV1, Sender};
use fuyu_system_integration::shell::{FakeShellIntegration, ShellIntegrationV1};
use fuyu_system_legacy::{FakeLegacy, LegacyV1};
use fuyu_system_machine::power::{FakePower, PowerV1};
use fuyu_system_machine::process::{FakeProcess, ProcessV1};
use messages::{Act, FEED, MessagesPlugin, PAGE};
use serde_json::{Value, json};

pub const CARGO: &str = include_str!("../../Cargo.toml");
pub const START: u64 = 1_793_000_000_000;
pub const QQ: &str = "QQ";
pub const DISCORD: &str = "com.squirrel.Discord.Discord";

#[derive(Default)]
pub struct System {
    pub apps: Arc<FakeApps>,
    pub clipboard: Arc<FakeClipboard>,
    pub commands: Arc<FakeCommands>,
    pub fs: Arc<FakeFs>,
    pub island: Arc<FakeIsland>,
    pub legacy: Arc<FakeLegacy>,
    pub notify: Arc<FakeNotify>,
    pub power: Arc<FakePower>,
    pub process: Arc<FakeProcess>,
    pub shell: Arc<FakeShellIntegration>,
    pub timer: Arc<FakeTimer>,
    pub windows: Arc<FakeWindows>,
}

pub struct Rig {
    pub fake: Fake<MessagesPlugin>,
    pub system: System,
}

pub fn page() -> Surface {
    Surface::page(PAGE)
}

pub fn build(
    system: System,
    make: impl FnOnce(Fake<MessagesPlugin>) -> Fake<MessagesPlugin>,
) -> Rig {
    let fake = Fake::new()
        .manifest(CARGO)
        .system("windows")
        .at(START)
        .serve::<AppsV1>(system.apps.clone())
        .serve::<ClipboardV1>(system.clipboard.clone())
        .serve::<CommandsV1>(system.commands.clone())
        .serve::<FsV1>(system.fs.clone())
        .serve::<LegacyV1>(system.legacy.clone())
        .serve::<IslandV1>(system.island.clone())
        .serve::<NotifyV1>(system.notify.clone())
        .serve::<PowerV1>(system.power.clone())
        .serve::<ProcessV1>(system.process.clone())
        .serve::<ShellIntegrationV1>(system.shell.clone())
        .serve::<TimerV1>(system.timer.clone())
        .serve::<WindowsV1>(system.windows.clone());
    Rig {
        fake: make(fake).start(),
        system,
    }
}

pub fn rig() -> Rig {
    build(System::default(), |fake| fake)
}

pub fn quiet_rig() -> Rig {
    let mut rig = rig();
    rig.there(&[]);
    rig
}

pub fn notice(id: u32, sender: &str, at_ms: u64, texts: &[&str]) -> Notice {
    Notice {
        id,
        sender: Sender {
            id: sender.into(),
            name: String::new(),
        },
        at_ms: i64::try_from(at_ms).unwrap(),
        texts: texts.iter().map(|text| (*text).to_owned()).collect(),
    }
}

pub fn app(file: &str) -> App {
    let name = file.rsplit_once('.').map_or(file, |(name, _)| name);
    App {
        name: name.into(),
        file: file.into(),
        path: format!("C:/Apps/{file}"),
        own: false,
    }
}

pub fn window(id: u64, file: &str) -> Window {
    let bounds = Bounds {
        x: 0,
        y: 0,
        width: 800,
        height: 600,
    };
    Window {
        id,
        title: String::new(),
        app: Some(app(file)),
        pid: 1,
        bounds,
        minimized: false,
        maximized: false,
    }
}

impl Rig {
    pub fn there(&mut self, notices: &[Notice]) {
        let told = Notices {
            access: Access::Allowed,
            notices: notices.to_vec(),
        };
        assert_eq!(self.fake.emit(NotifyV1::others(), &told), 1);
    }

    pub fn flash(&mut self, file: &str) {
        self.fake.emit(WindowsV1::flashed(), &window(9, file));
    }

    pub fn front(&mut self, file: &str) -> usize {
        self.fake.emit(AppsV1::front(), &Some(app(file)))
    }

    pub fn source(&self, id: &str) -> Source {
        self.fake
            .plugin()
            .sources()
            .into_iter()
            .find(|source| source.id == id)
            .unwrap_or_default()
    }

    pub fn bodies(&self) -> Vec<String> {
        self.fake
            .plugin()
            .told()
            .messages
            .into_iter()
            .map(|message| message.body)
            .collect()
    }

    pub fn ids(&self) -> Vec<String> {
        self.fake
            .plugin()
            .told()
            .messages
            .into_iter()
            .map(|message| message.id)
            .collect()
    }

    pub fn act(&mut self, act: &Act) {
        self.fake.act(
            &page(),
            UserAct {
                action: Action::of(act),
                ..UserAct::default()
            },
        );
    }

    pub fn act_with(&mut self, act: &Act, value: Value) {
        self.fake.act(
            &page(),
            UserAct {
                action: Action::of(act),
                value: Some(value),
                ..UserAct::default()
            },
        );
    }

    pub fn set(&mut self, key: &str, value: impl Into<Value>) {
        self.fake
            .change_settings(BTreeMap::from([(key.to_owned(), value.into())]));
    }

    pub fn shown(&mut self) -> Vec<String> {
        self.fake.texts(&page())
    }

    pub fn rows(&mut self) -> Vec<String> {
        self.fake.row_texts(&page(), FEED, 0, 60)
    }

    pub fn call(&mut self, plugin: &str, method: &str, body: &Value) {
        let body = serde_json::value::to_raw_value(body).unwrap();
        let (service, method) = ("messages/v1".to_owned(), method.to_owned());
        self.fake.send(Inbound::Call {
            id: 900_000,
            service,
            method,
            body,
            caller: vec![plugin.to_owned()],
        });
    }

    pub fn post(&mut self, plugin: &str, post: &Post) {
        self.call(plugin, "post", &serde_json::to_value(post).unwrap());
    }

    pub fn plugins(&mut self, on: &[&str]) {
        let plugin = |id: &&str| Installed {
            id: (*id).into(),
            title: String::new(),
            on: true,
        };
        self.system
            .commands
            .set_plugins(on.iter().map(plugin).collect());
    }

    pub fn again(self) -> Rig {
        let Self { mut fake, system } = self;
        let state = fake.stop();
        let now = fake.now();
        build(system, |fake| fake.at(now).state(state))
    }

    pub fn after_a_restart(self) -> Rig {
        let Self { fake, system } = self;
        let state = fake.saved().cloned().unwrap_or_else(|| json!({}));
        let now = fake.now();
        build(
            System {
                timer: Arc::default(),
                ..system
            },
            |fake| fake.at(now).state(state),
        )
    }
}

pub fn holds_a_timer(timer: &FakeTimer) -> bool {
    timer.set_ids() == ["here"]
}

pub fn has_run_before(timer: &FakeTimer) {
    let every = Every {
        id: "here".into(),
        millis: 1_000,
    };
    let mut set = timer.every(fuyu_plugin::api::Caller::default(), every);
    let done = set
        .as_mut()
        .poll(&mut std::task::Context::from_waker(std::task::Waker::noop()));
    assert!(done.is_ready());
}
