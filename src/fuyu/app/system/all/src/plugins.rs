#[cfg(test)]
mod commands_tests;
mod extensions;
mod intents;
mod own_settings;
mod services;
mod window_host;
#[cfg(test)]
mod window_tests;

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use app_kernel::{Kernel, KernelRef, Listed, Plugin as Installed, Status};
use app_system_base::{
    blob::Blobs,
    contract::Out,
    flow::{Flow, hold},
    subscription::Subscription,
};
use fuyu_contracts_island::{CloseWindow, Hold, Island, IslandV1, Open, OpenWindow, Settings, Stay, WindowAt, WindowHost};
use fuyu_contracts_plugins::commands::{Command, Commands, CommandsV1, Plugin, Run};
use fuyu_contracts_plugins::own_settings::OwnSettingsV1;
use fuyu_system_base::{BoxFuture, Caller, Failure};

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

struct Desk {
    kernel: KernelRef,
    windows: Option<Arc<dyn WindowHost>>,
}

fn missing(what: String) -> Failure {
    Failure::new(Failure::NOT_FOUND, what)
}

fn is_on(status: &Status) -> bool {
    !matches!(status, Status::Off { .. } | Status::Broken { .. })
}

fn told(listed: Listed, of: &[Installed], locale: &str) -> Command {
    let other = if locale.starts_with("zh") { "en" } else { "zh" };
    let manifest = of
        .iter()
        .find(|plugin| plugin.id == listed.plugin)
        .and_then(|plugin| plugin.manifest.clone());
    let mut words = vec![listed.command.title.get(other).to_owned()];
    if let Some(manifest) = &manifest {
        words.push(manifest.title.get(other).to_owned());
        words.extend(manifest.keywords.iter().cloned());
    }
    words.retain(|word| !word.is_empty());
    Command::new()
        .with_plugin(listed.plugin.to_string())
        .with_id(listed.command.id)
        .with_title(listed.command.title.get(locale).to_owned())
        .with_plugin_title(manifest.map_or_else(String::new, |found| found.title.get(locale).to_owned()))
        .with_words(words)
        .with_key(listed.key.filter(|_| listed.holds_key))
        .with_opens_island(listed.command.opens_island)
        .with_takes_selection(listed.command.takes_selection)
        .with_takes_handed(!listed.command.opens_links.is_empty() || !listed.command.opens_files.is_empty())
}

impl Desk {
    fn kernel(&self) -> Result<Kernel, Failure> {
        let gone = || Failure::new(Failure::NOT_READY, "Fuyu is closing");
        self.kernel.upgrade().ok_or_else(gone)
    }
}

impl Commands for Desk {
    fn list(&self, _: Caller, (): ()) -> Answer<'_, Vec<Command>> {
        Box::pin(async move {
            let kernel = self.kernel()?;
            let (plugins, locale) = (kernel.plugins(), kernel.locale());
            let of_plugin = |listed: &Listed| plugins.iter().any(|plugin| plugin.id == listed.plugin);
            let all = kernel.commands().into_iter().filter(of_plugin);
            Ok(extensions::matched(&kernel, &plugins, all.map(|listed| told(listed, &plugins, &locale))))
        })
    }

    fn fallback(&self, _: Caller, (): ()) -> Answer<'_, Vec<Command>> {
        Box::pin(async move {
            let kernel = self.kernel()?;
            let (plugins, locale) = (kernel.plugins(), kernel.locale());
            let all = kernel.commands().into_iter().filter(|listed| listed.command.fallback);
            Ok(extensions::matched(&kernel, &plugins, all.map(|listed| told(listed, &plugins, &locale))))
        })
    }

    fn plugins(&self, _: Caller, (): ()) -> Answer<'_, Vec<Plugin>> {
        Box::pin(async move {
            let kernel = self.kernel()?;
            let locale = kernel.locale();
            let all = kernel.plugins().into_iter().map(|plugin| Plugin::new()
                .with_title(plugin.manifest.as_ref().map_or_else(
                    || plugin.id.to_string(),
                    |manifest| manifest.title.get(&locale).to_owned(),
                ))
                .with_on(is_on(&plugin.status))
                .with_absent(matches!(plugin.status, Status::NotNeeded))
                .with_part_of(plugin.manifest.as_ref().and_then(|manifest| manifest.part_of()).unwrap_or_default().to_owned())
                .with_id(plugin.id.to_string()));
            Ok(all.collect())
        })
    }

    fn run(&self, caller: Caller, run: Run) -> Answer<'_, ()> {
        Box::pin(async move {
            let kernel = self.kernel()?;
            let known = kernel
                .commands()
                .iter()
                .any(|listed| *listed.plugin == run.plugin && listed.command.id == run.id);
            if !known {
                return Err(missing(format!("{} has no command {}", run.plugin, run.id)));
            }
            kernel.command_from(&run.plugin, &run.id, caller).await
        })
    }
}

impl Island for Desk {
    fn window_host(&self) -> Option<&dyn WindowHost> {
        self.windows.as_deref()
    }

    fn open(&self, caller: Caller, open: Open) -> Answer<'_, ()> {
        Box::pin(async move {
            let (plugin, page) = match open.page.rsplit_once('/') {
                Some(there) => there,
                None => (caller.plugin().unwrap_or_default(), open.page.as_str()),
            };
            self.kernel()?.open_page(plugin, page, caller.by_user)
        })
    }

    fn close(&self, caller: Caller, (): ()) -> Answer<'_, ()> {
        Box::pin(async move {
            self.kernel()?.fold_from(caller);
            Ok(())
        })
    }

    fn settings(&self, caller: Caller, wanted: Settings) -> Answer<'_, ()> {
        Box::pin(async move {
            let plugin = match wanted.plugin.as_str() {
                "" => caller.plugin().unwrap_or_default(),
                other => other,
            };
            self.kernel()?.open_settings(plugin, caller.by_user)
        })
    }

    fn open_window(&self, caller: Caller, wanted: OpenWindow) -> Answer<'_, ()> {
        Box::pin(async move {
            let plugin = caller.plugin().unwrap_or_default();
            let at = wanted.at.map(|at| match at {
                WindowAt::Pointer => app_kernel::WindowAt::Pointer,
                WindowAt::Center => app_kernel::WindowAt::Center,
                _ => app_kernel::WindowAt::Pointer,
            });
            self.kernel()?.open_window(plugin, &wanted.window, at, caller.by_user)
        })
    }

    fn close_window(&self, caller: Caller, shut: CloseWindow) -> Answer<'_, ()> {
        Box::pin(async move {
            let plugin = caller.plugin().unwrap_or_default();
            self.kernel()?.close_window(plugin, &shut.window)
        })
    }

    fn hold(&self, caller: Caller, said: Hold) -> Answer<'_, ()> {
        Box::pin(async move {
            let plugin = caller.plugin().unwrap_or_default();
            self.kernel()?.hold_page(plugin, &said.page, said.held)
        })
    }

    fn stay(&self, caller: Caller, said: Stay) -> Answer<'_, ()> {
        Box::pin(async move {
            let plugin = caller.plugin().unwrap_or_default();
            self.kernel()?.stay(plugin, said.on)
        })
    }
}

pub fn plugins(kernel: &Kernel) -> Result<(), String> {
    plugins_with_blobs(kernel, None)
}

pub fn plugins_with_blobs(kernel: &Kernel, blobs: Option<Blobs>) -> Result<(), String> {
    plugins_with_windows(kernel, blobs, None)
}

#[derive(Default)]
struct CommandWatchers {
    next: u64,
    outs: HashMap<u64, Out<()>>,
}

#[derive(Default)]
struct CommandChanges {
    watchers: Mutex<CommandWatchers>,
}

impl CommandChanges {
    fn notify(&self) {
        let watchers = self.watchers.lock().unwrap_or_else(|e| e.into_inner());
        for out in watchers.outs.values() {
            let _ = out.send(&());
        }
    }

    fn watch(self: &Arc<Self>, out: Out<()>) -> Flow {
        let changes = Arc::clone(self);
        hold(move || {
            let id = {
                let mut watchers = changes.watchers.lock().unwrap_or_else(|e| e.into_inner());
                let _ = out.send(&());
                watchers.next += 1;
                let id = watchers.next;
                watchers.outs.insert(id, out);
                id
            };
            Ok(Subscription::new(move || {
                changes
                    .watchers
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .outs
                    .remove(&id);
            }))
        })
    }
}

pub fn plugins_with_windows(
    kernel: &Kernel,
    blobs: Option<Blobs>,
    windows: Option<Arc<dyn WindowHost>>,
) -> Result<(), String> {
    let desk = Arc::new(Desk {
        kernel: kernel.downgrade(),
        windows,
    });
    let changes = Arc::new(CommandChanges::default());
    let intents = Arc::new(intents::Delivery::new(desk.clone(), blobs));
    let release = Arc::clone(&intents);
    kernel.system(
        "plugins",
        move |plugin| release.forget(plugin),
        move |ctx| {
            services::register(ctx, desk.clone());
            ctx.provide::<intents::IntentsV1>(intents);
            let telling = Arc::clone(&changes);
            ctx.holders_changed(move || {
                telling.notify();
            });
            window_host::register(ctx, desk.clone());
            ctx.provide::<OwnSettingsV1>(desk.clone());
            ctx.provide::<CommandsV1>(desk)
                .own(CommandsV1::changed(), move |_, (), out| {
                    changes.watch(out)
                });
            Ok(())
        },
    )
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, sync::Mutex};

    use app_kernel::{Hears, Launch, Launching, Limits, News, Options, Patience, Runner, Why};
    use app_system_base::test_dir::TestDir;
    use fuyu_contracts_plugins::services::{Phase, ServicesV1};

    use super::*;

    const PLUGIN: &str = r#"
id = "@a/one"
version = "1.0.0"
license = "MIT"
icon = "i.svg"
title = { zh = "甲", en = "One" }
summary = { zh = "甲", en = "One" }
keywords = ["uno"]
provides = ["demo/v1"]
points = [{ kind = "island.page/v2", id = "main", title = { zh = "页", en = "Page" } }, { kind = "plugin-window/v1", id = "pop", title = { zh = "窗", en = "Window" }, window = "popup" }]
commands = [
  { id = "go", title = { zh = "走", en = "Go" }, key = "Alt+Q", fallback = true },
  { id = "imp", title = { zh = "导", en = "Import" }, opens_links = ["action/import"] },
]
"#;

    struct NeverUp;

    impl Runner for NeverUp {
        fn launch(&self, _: Launch, _: Arc<dyn Hears>) -> Launching<'_> {
            Box::pin(std::future::pending())
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn commands_are_listed_in_the_users_language_and_leave_with_their_plugin() {
        let dir = TestDir::new("system-all-plugins");
        let package = dir.path().join("made");
        std::fs::create_dir_all(&package).unwrap();
        std::fs::write(package.join("plugin.toml"), PLUGIN).unwrap();
        std::fs::write(package.join("plugin.wasm"), "x").unwrap();
        let news: Arc<Mutex<Vec<String>>> = Arc::default();
        let hears = Arc::clone(&news);
        let kernel = Kernel::new(Options {
            home: dir.path().join("home"),
            runner: Arc::new(NeverUp),
            tells: Arc::new(move |told| {
                let line = match told {
                    News::Open { plugin, page, .. } => format!("{plugin}/{page}"),
                    News::FoldRequested { plugin: None, by_user: false } => "fold".to_owned(),
                    News::Settings { plugin } => format!("settings {plugin}"),
                    News::OpenWindow { plugin, window, at } => format!("window {plugin}/{window} {at:?}"),
                    News::CloseWindow { plugin, window } => format!("close {plugin}/{window}"),
                    News::Hold { plugin, page, held } => format!("hold {plugin}/{page} {held}"),
                    News::Stay { plugin, on } => format!("stay {plugin} {on}"),
                    _ => return,
                };
                hears.lock().unwrap().push(line);
            }),
            locale: "zh-CN".into(),
            utc_offset_min: Box::new(|| 480),
            fallback: BTreeSet::new(),
            limits: Limits::default(),
            runtime: tokio::runtime::Handle::current(),
        });
        plugins(&kernel).unwrap();
        let directory = kernel.service::<ServicesV1>();
        let (send, mut receive) = tokio::sync::mpsc::unbounded_channel();
        let _watch = kernel.listen(ServicesV1::changed(), &(), move |change| { let _ = send.send(change); }).unwrap();
        let limit = std::time::Duration::from_secs(3);
        let initial = tokio::time::timeout(limit, receive.recv()).await.unwrap().unwrap();
        assert!(initial.names.is_empty());
        kernel.install(package, false, Patience::Background).await.unwrap();
        let changed = tokio::time::timeout(limit, receive.recv()).await.unwrap().unwrap();
        assert!(changed.revision > initial.revision);
        assert!(changed.names.iter().any(|name| name == "demo/v1"));
        let starting = directory.resolve(Caller::default(), vec!["demo/v1".into()]).await.unwrap().remove(0);
        assert_eq!(starting.phase, Phase::Starting);
        assert_eq!(starting.methods, "unknown");

        let commands = kernel.service::<CommandsV1>();
        let nobody = Caller::default;
        let all = commands.list(nobody(), ()).await.unwrap();
        assert_eq!(all.len(), 2);
        let one = &all[0];
        assert_eq!((one.plugin.as_str(), one.id.as_str()), ("@a/one", "go"));
        assert_eq!((one.title.as_str(), one.plugin_title.as_str()), ("走", "甲"));
        assert_eq!(one.words, ["Go", "One", "uno"]);
        assert_eq!(one.key.as_deref(), Some("Alt+Q"));
        assert!(!one.takes_handed);
        assert_eq!(all[1].id, "imp");
        assert!(all[1].takes_handed);
        assert_eq!(commands.fallback(nobody(), ()).await.unwrap().as_slice(), std::slice::from_ref(one));
        let run = |id: &str| Run::new("@a/one".into(), id.into());
        let wrong = commands.run(nobody(), run("stay")).await.unwrap_err();
        assert!(wrong.is(Failure::NOT_FOUND));

        let island = kernel.service::<IslandV1>();
        let open = |page: &str| Open::new().with_page(page.into());
        island.open(nobody(), open("@a/one/main")).await.unwrap();
        assert!(island.open(nobody(), open("@a/one/side")).await.is_err());
        island.close(nobody(), ()).await.unwrap();
        let itself = Caller::of(&"@a/one".into());
        let asked = itself.clone().with_by_user(true);
        let of = |plugin: &str| Settings::new().with_plugin(plugin.into());
        for (who, whose, why) in [
            (itself.clone(), "", Failure::UNSUPPORTED),
            (itself.clone(), "@a/one", Failure::UNSUPPORTED),
            (asked.clone(), "@a/gone", Failure::NOT_FOUND),
        ] {
            assert!(island.settings(who, of(whose)).await.unwrap_err().is(why), "{whose}");
        }
        island.settings(asked.clone(), of("")).await.unwrap();
        let another = Caller::of(&"@b/two".into()).with_by_user(true);
        island.settings(another, of("@a/one")).await.unwrap();
        let shut = |window: &str| CloseWindow::new(window.into());
        island.close_window(itself.clone(), shut("pop")).await.unwrap();
        let up = |window: &str, at| OpenWindow::new(window.into()).with_at(at);
        assert!(island.open_window(itself.clone(), up("pop", None)).await.unwrap_err().is(Failure::UNSUPPORTED));
        assert!(island.open_window(asked.clone(), up("main", None)).await.unwrap_err().is(Failure::NOT_FOUND));
        island.open_window(asked, up("pop", Some(WindowAt::Center))).await.unwrap();
        assert!(island.close_window(itself.clone(), shut("main")).await.unwrap_err().is(Failure::NOT_FOUND));
        let busy = |page: &str, held: bool| Hold::new(page.into(), held);
        island.hold(itself.clone(), busy("", true)).await.unwrap();
        island.hold(itself.clone(), busy("main", false)).await.unwrap();
        assert!(island.hold(itself.clone(), busy("side", true)).await.unwrap_err().is(Failure::NOT_FOUND));
        island.stay(itself.clone(), Stay::new(true)).await.unwrap();
        island.stay(itself, Stay::new(false)).await.unwrap();
        assert_eq!(*news.lock().unwrap(), ["@a/one/main", "fold", "settings @a/one", "settings @a/one", "close @a/one/pop", "window @a/one/pop Some(Center)", "hold @a/one/main true", "hold @a/one/main false", "stay @a/one true", "stay @a/one false"]);

        kernel.turn_off("@a/one", Why::User).await.unwrap();
        let off = directory.resolve(Caller::default(), vec!["demo/v1".into()]).await.unwrap().remove(0);
        assert_eq!(off.phase, Phase::Off);
        assert!(off.revision > starting.revision);
        assert!(commands.list(nobody(), ()).await.unwrap().is_empty());
        let known = commands.plugins(nobody(), ()).await.unwrap();
        assert_eq!((known.len(), known[0].on), (1, false));
        let gone = commands.run(nobody(), run("go")).await.unwrap_err();
        assert!(gone.is(Failure::NOT_FOUND));
    }
}
