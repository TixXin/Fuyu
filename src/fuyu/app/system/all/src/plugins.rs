use std::sync::Arc;

use app_kernel::{Kernel, KernelRef, Listed, Plugin as Installed, Status};
use app_system_base::flow::PerPlugin;
use fuyu_contracts_island::{Island, IslandV1, Open};
use fuyu_contracts_plugins::commands::{Command, Commands, CommandsV1, Plugin, Run};
use fuyu_system_base::{BoxFuture, Caller, Failure};

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

struct Desk {
    kernel: KernelRef,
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
    Command {
        plugin: listed.plugin.to_string(),
        id: listed.command.id,
        title: listed.command.title.get(locale).to_owned(),
        plugin_title: manifest.map_or_else(String::new, |found| found.title.get(locale).to_owned()),
        words,
        key: listed.key.filter(|_| listed.holds_key),
        opens_island: listed.command.opens_island,
        takes_selection: listed.command.takes_selection,
    }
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
            let all = kernel.commands().into_iter();
            Ok(all.map(|listed| told(listed, &plugins, &locale)).collect())
        })
    }

    fn plugins(&self, _: Caller, (): ()) -> Answer<'_, Vec<Plugin>> {
        Box::pin(async move {
            let kernel = self.kernel()?;
            let locale = kernel.locale();
            let all = kernel.plugins().into_iter().map(|plugin| Plugin {
                title: plugin.manifest.as_ref().map_or_else(
                    || plugin.id.to_string(),
                    |manifest| manifest.title.get(&locale).to_owned(),
                ),
                on: is_on(&plugin.status),
                id: plugin.id.to_string(),
            });
            Ok(all.collect())
        })
    }

    fn run(&self, _: Caller, run: Run) -> Answer<'_, ()> {
        Box::pin(async move {
            let kernel = self.kernel()?;
            let known = kernel
                .commands()
                .iter()
                .any(|listed| *listed.plugin == run.plugin && listed.command.id == run.id);
            if !known {
                return Err(missing(format!("{} has no command {}", run.plugin, run.id)));
            }
            kernel.command(&run.plugin, &run.id, None).await.map(drop)
        })
    }
}

impl Island for Desk {
    fn open(&self, caller: Caller, open: Open) -> Answer<'_, ()> {
        Box::pin(async move {
            let (plugin, page) = match open.page.rsplit_once('/') {
                Some(there) => there,
                None => (caller.plugin().unwrap_or_default(), open.page.as_str()),
            };
            self.kernel()?.open_page(plugin, page, caller.by_user)
        })
    }

    fn close(&self, _: Caller, (): ()) -> Answer<'_, ()> {
        Box::pin(async move {
            self.kernel()?.fold();
            Ok(())
        })
    }
}

pub fn plugins(kernel: &Kernel) -> Result<(), String> {
    let desk = Arc::new(Desk {
        kernel: kernel.downgrade(),
    });
    let changes = PerPlugin::default();
    kernel.system(
        "plugins",
        |_| {},
        move |ctx| {
            let telling = changes.clone();
            ctx.holders_changed(move || {
                telling.send("", &());
            });
            ctx.provide::<IslandV1>(desk.clone());
            ctx.provide::<CommandsV1>(desk)
                .event(CommandsV1::changed(), move |_, (), out| {
                    changes.listen("", out)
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

    use super::*;

    const PLUGIN: &str = r#"
id = "@a/one"
version = "1.0.0"
license = "MIT"
icon = "i.svg"
title = { zh = "甲", en = "One" }
summary = { zh = "甲", en = "One" }
keywords = ["uno"]
points = [{ kind = "island.page/v2", id = "main", title = { zh = "页", en = "Page" } }]
commands = [{ id = "go", title = { zh = "走", en = "Go" }, key = "Alt+Q" }]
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
                    News::Fold => "fold".to_owned(),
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
        kernel.install(package, false, Patience::Background).await.unwrap();

        let commands = kernel.service::<CommandsV1>();
        let nobody = Caller::default;
        let all = commands.list(nobody(), ()).await.unwrap();
        assert_eq!(all.len(), 1);
        let one = &all[0];
        assert_eq!((one.plugin.as_str(), one.id.as_str()), ("@a/one", "go"));
        assert_eq!((one.title.as_str(), one.plugin_title.as_str()), ("走", "甲"));
        assert_eq!(one.words, ["Go", "One", "uno"]);
        assert_eq!(one.key.as_deref(), Some("Alt+Q"));
        let run = |id: &str| Run {
            plugin: "@a/one".into(),
            id: id.into(),
        };
        let wrong = commands.run(nobody(), run("stay")).await.unwrap_err();
        assert!(wrong.is(Failure::NOT_FOUND));

        let island = kernel.service::<IslandV1>();
        let open = |page: &str| Open { page: page.into() };
        island.open(nobody(), open("@a/one/main")).await.unwrap();
        assert!(island.open(nobody(), open("@a/one/side")).await.is_err());
        island.close(nobody(), ()).await.unwrap();
        assert_eq!(*news.lock().unwrap(), ["@a/one/main", "fold"]);

        kernel.turn_off("@a/one", Why::User).await.unwrap();
        assert!(commands.list(nobody(), ()).await.unwrap().is_empty());
        let known = commands.plugins(nobody(), ()).await.unwrap();
        assert_eq!((known.len(), known[0].on), (1, false));
        let gone = commands.run(nobody(), run("go")).await.unwrap_err();
        assert!(gone.is(Failure::NOT_FOUND));
    }
}
