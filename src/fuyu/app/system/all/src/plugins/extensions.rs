use std::collections::{BTreeMap, BTreeSet};

use app_kernel::{Kernel, Plugin, Status, Why};
use fuyu_contracts_plugins::commands::{ActionSlot, Command};

fn enabled(plugin: &Plugin, disabled: &BTreeSet<String>) -> bool {
    let switched_on = !disabled.contains(plugin.id.as_ref());
    switched_on && !matches!(plugin.status,
        Status::Off { why: Some(Why::Paused) } | Status::NotNeeded | Status::Broken { .. }
        | Status::Waiting { .. } | Status::Updating
    )
}

pub(super) fn matched(
    kernel: &Kernel,
    plugins: &[Plugin],
    commands: impl Iterator<Item = Command>,
) -> Vec<Command> {
    let disabled = kernel.disabled_plugins();
    let here = if cfg!(windows) { "windows" } else { "macos" };
    let active: BTreeMap<_, _> = plugins.iter().filter_map(|plugin| {
        let manifest = plugin.manifest.as_ref()?;
        let supported = manifest.systems.is_empty() || manifest.systems.iter().any(|os| os == here);
        if !supported || !enabled(plugin, &disabled) {
            return None;
        }
        let actions = manifest.action_extensions();
        (!actions.slots.is_empty() || !actions.targets.is_empty()).then_some((&*plugin.id, actions))
    }).collect();

    commands.map(|command| {
        let targets = active.get(command.plugin.as_str())
            .and_then(|source| source.targets.get(command.id.as_str()));
        let Some(targets) = targets else { return command };
        let slots = targets.iter().filter_map(|target| {
            let (owner, host) = active.get_key_value(target.owner)?;
            let version = host.slots.get(target.name)?;
            (*version == target.version).then(|| {
                ActionSlot::new((*owner).to_owned(), target.name.to_owned(), *version)
            })
        }).collect();
        command.with_action_slots(slots)
    }).collect()
}

#[cfg(test)]
mod tests {
    use std::{fs, sync::{Arc, Mutex}, time::Duration};

    use app_kernel::{Hears, Launch, Launching, Limits, Options, Patience, Runner, Running};
    use app_system_base::test_dir::TestDir;
    use fuyu_contracts_plugins::commands::{CommandsV1, Run};
    use fuyu_system_base::{Caller, Failure};
    use serde_json::{Value, json};

    use super::*;

    #[derive(Clone, Default)]
    struct Calls(Arc<Mutex<Vec<Run>>>);

    struct Instance {
        id: Arc<str>,
        calls: Calls,
        hears: Arc<dyn Hears>,
    }

    impl Runner for Calls {
        fn launch(&self, launch: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
            let instance = Instance { id: launch.plugin, calls: self.clone(), hears };
            Box::pin(async move { Ok(Arc::new(instance) as Arc<dyn Running>) })
        }
    }

    impl Running for Instance {
        fn turn(&self, _: u32, batch: Vec<u8>) {
            let mut replies = Vec::new();
            for msg in serde_json::from_slice::<Vec<Value>>(&batch).unwrap() {
                if let Some(start) = msg.get("start") {
                    replies.push(json!({"done": {"id": start["id"], "body": {"serves": []}}}));
                } else if let Some(command) = msg.get("command") {
                    let id = command["command"].as_str().unwrap();
                    self.calls.0.lock().unwrap().push(Run::new(self.id.to_string(), id.into()));
                    replies.push(json!({"done": {"id": command["id"], "body": null}}));
                } else if let Some(stop) = msg.get("stop") {
                    replies.push(json!({"done": {"id": stop["id"], "body": null}}));
                }
            }
            self.hears.answer(serde_json::to_vec(&replies).unwrap(), true);
        }

        fn stop(&self) {}
    }

    async fn install(kernel: &Kernel, dir: &TestDir, id: &str, version: u32, extra: &str) {
        let package = dir.join("package");
        fs::create_dir_all(&package).unwrap();
        let manifest = format!(r#"
id = "{id}"
version = "{version}.0.0"
license = "MIT"
icon = "i.svg"
title = {{ zh = "示例", en = "Sample" }}
summary = {{ zh = "示例", en = "Sample" }}
{extra}
"#);
        fs::write(package.join("plugin.toml"), manifest).unwrap();
        fs::write(package.join("plugin.wasm"), "x").unwrap();
        kernel.install(package, false, Patience::User).await.unwrap();
    }

    #[tokio::test]
    async fn the_same_command_id_runs_on_each_contributor_and_tracks_the_host() {
        let dir = TestDir::new("action-slots");
        let calls = Calls::default();
        let kernel = Kernel::new(Options {
            home: dir.join("home"),
            runner: Arc::new(calls.clone()),
            tells: Arc::new(|_| {}),
            locale: "zh-CN".into(),
            utc_offset_min: Box::new(|| 0),
            fallback: Default::default(),
            limits: Limits::default(),
            runtime: tokio::runtime::Handle::current(),
        });
        super::super::plugins(&kernel).unwrap();
        let api = kernel.service::<CommandsV1>();
        let list = || api.list(Caller::default(), ());
        let source = r#"commands = [
          { id = "go", title = { zh = "走", en = "Go" }, fallback = true, action_targets = [{ owner = "@a/bar", name = "tools", version = 1 }, { owner = "@a/bar", name = "top", version = 1 }, { owner = "bad" }] },
          { id = "plain", title = { zh = "开", en = "Open" }, action_targets = 7 }
        ]"#;
        install(&kernel, &dir, "@b/one", 1, source).await;
        install(&kernel, &dir, "@c/two", 1, source).await;
        let before = list().await.unwrap();
        assert_eq!(before.len(), 4);
        assert!(before.iter().all(|c| c.action_slots.is_empty()));

        let (send, mut changed) = tokio::sync::mpsc::unbounded_channel();
        let _watch = kernel.listen(CommandsV1::changed(), &(), move |()| { let _ = send.send(()); }).unwrap();
        tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                kernel.set_usual_keys(str::to_owned);
                if changed.try_recv().is_ok() { break }
                tokio::task::yield_now().await;
            }
        }).await.unwrap();
        let host = r#"action_slots = [{ name = "top", version = 1 }, { name = "tools", version = 1 }]"#;
        install(&kernel, &dir, "@a/bar", 1, host).await;
        changed.try_recv().unwrap();
        let all = list().await.unwrap();
        let active: Vec<_> = all.into_iter().filter(|c| !c.action_slots.is_empty()).collect();
        assert_eq!(active.len(), 2);
        assert_eq!(api.fallback(Caller::default(), ()).await.unwrap(), active);
        for (id, left) in [("@a/bar", 0), ("@b/one", 1)] {
            let mut plugins = kernel.plugins();
            let plugin = plugins.iter_mut().find(|p| &*p.id == id).unwrap();
            let manifest = Arc::make_mut(plugin.manifest.as_mut().unwrap());
            let other = if cfg!(windows) { "macos" } else { "windows" };
            manifest.systems = vec![other.to_owned()];
            let here = matched(&kernel, &plugins, before.iter().cloned());
            assert_eq!(here.iter().filter(|c| !c.action_slots.is_empty()).count(), left);
        }
        for c in &active {
            assert_eq!(c.id, "go");
            assert_eq!(c.action_slots, [
                ActionSlot::new("@a/bar".into(), "tools".into(), 1),
                ActionSlot::new("@a/bar".into(), "top".into(), 1),
            ]);
        }
        let mut expected = Vec::new();
        for plugin in ["@c/two", "@b/one"] {
            let c = active.iter().find(|c| c.plugin == plugin).unwrap();
            let key = Run::new(c.plugin.clone(), c.id.clone());
            api.run(Caller::default(), key.clone()).await.unwrap();
            expected.push(key);
        }
        assert_eq!(*calls.0.lock().unwrap(), expected);
        kernel.turn_off("@a/bar", Why::User).await.unwrap();
        changed.try_recv().unwrap();
        assert_eq!(list().await.unwrap(), before);
        kernel.turn_on("@a/bar").await.unwrap();
        changed.try_recv().unwrap();
        assert_eq!(api.fallback(Caller::default(), ()).await.unwrap(), active);
        kernel.uninstall("@c/two", false).await.unwrap();
        changed.try_recv().unwrap();
        let gone = api.run(Caller::default(), expected[0].clone()).await.unwrap_err();
        assert!(gone.is(Failure::NOT_FOUND));
        assert_eq!(api.fallback(Caller::default(), ()).await.unwrap().len(), 1);
        install(&kernel, &dir, "@a/bar", 2, r#"action_slots = [{ name = "tools", version = 2 }]"#).await;
        changed.try_recv().unwrap();
        assert!(list().await.unwrap().iter().all(|c| c.action_slots.is_empty()));
        kernel.close().await;
    }
}
