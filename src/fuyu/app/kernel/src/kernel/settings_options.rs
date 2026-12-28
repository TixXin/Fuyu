use std::sync::Arc;

use fuyu_api::{BoxFuture, Failure, Inbound, Setting, SettingKind, SettingsOptions, SettingsQuery};

use crate::{Kernel, Package, Status, lock, unit::Question};

impl Kernel {
    pub fn settings_options(
        &self,
        plugin: impl Into<String>,
        query: SettingsQuery,
    ) -> BoxFuture<'static, Result<SettingsOptions, Failure>> {
        let kernel = Kernel(Arc::clone(&self.0));
        let plugin = plugin.into();
        Box::pin(async move {
            let package = kernel.options_target(&plugin)?;
            check_query(&package.manifest.settings, &query)?;
            let key = query.key.clone();
            let question = Question::SettingsOptions {
                package: Arc::clone(&package),
                query: Arc::new(query),
            };
            let answer = kernel.question(&plugin, question).await.map_err(|failure| {
                if failure.is(Failure::NOT_READY) && failure.message == Inbound::SETTINGS_SERVICE {
                    Failure::new(Failure::UNSUPPORTED, "settings.options")
                } else {
                    failure
                }
            })?;
            if !Arc::ptr_eq(&package, &kernel.options_target(&plugin)?) {
                return Err(Failure::new(Failure::PEER_GONE, "the plugin was replaced"));
            }
            read_options(&key, &answer)
        })
    }

    fn options_target(&self, plugin: &str) -> Result<Arc<Package>, Failure> {
        let book = lock(&self.0.book);
        let package = book.packages.get(plugin)
            .ok_or_else(|| Failure::new(Failure::NOT_FOUND, "plugin not found"))?;
        if !book.roster.on(plugin)
            || !book.units.get(plugin).is_some_and(|unit| {
                matches!(*lock(&unit.status), Status::Running | Status::Idle | Status::Starting)
            })
        {
            return Err(Failure::new(Failure::NOT_READY, "plugin not available"));
        }
        if package.code.is_none() {
            return Err(Failure::new(Failure::UNSUPPORTED, "settings.options"));
        }
        Ok(Arc::clone(package))
    }
}

fn check_query(settings: &[Setting], query: &SettingsQuery) -> Result<(), Failure> {
    let invalid = || Failure::new(Failure::BAD_PARAMS, "invalid settings query");
    let field = settings.iter().find(|s| s.key == query.key)
        .ok_or_else(|| Failure::new(Failure::NOT_FOUND, "setting not found"))?;
    let details = field.details().map_err(|_| invalid())?;
    let invalid_name = |s: &str| s.is_empty() || s.contains(|c: char| c.is_whitespace() || c.is_control());
    if invalid_name(&query.key)
        || !matches!(field.kind, SettingKind::Choice | SettingKind::Select | SettingKind::Multi)
        || invalid_name(&details.options_from)
        || details.options_from != query.options_from
        || !field.condition_problems(settings).is_empty()
        || details.depends_on.len() != query.values.len()
        || !query.query.is_empty() && !details.searchable
        || query.query.chars().count() > 200
        || query.query.contains(char::is_control)
    {
        return Err(invalid());
    }
    for (key, value) in &query.values {
        if invalid_name(key) || !details.depends_on.contains(key) {
            return Err(invalid());
        }
        let source = settings.iter().find(|s| s.key == *key).ok_or_else(invalid)?;
        if matches!(source.kind, SettingKind::Password | SettingKind::Unknown)
            || source.extra.contains_key("secret_id")
            || !(source.accepts(value) || value.is_null() && source.default.is_null())
        {
            return Err(invalid());
        }
    }
    Ok(())
}

fn read_options(key: &str, bytes: &[u8]) -> Result<SettingsOptions, Failure> {
    let answer: SettingsOptions = serde_json::from_slice(bytes)
        .map_err(|_| Failure::new(Failure::BAD_RESULT, "invalid settings options"))?;
    if answer.key != key {
        return Err(Failure::new(Failure::BAD_RESULT, "wrong settings key"));
    }
    Setting::check_options(&answer.items).map_err(|why| Failure::new(Failure::BAD_RESULT, why))?;
    Ok(answer)
}

#[cfg(test)]
mod tests {
    use std::{fs, time::Duration};

    use fuyu_api::{Outbound, Ready, raw, read_batch};
    use serde_json::json;
    use tokio::sync::{Notify, mpsc};

    use super::*;
    use crate::{Hears, Launch, Launching, News, Options, Patience, Runner, Running, Why};

    const FIRST: &str = "@one/screens";
    const SECOND: &str = "@two/screens";

    struct Host(mpsc::UnboundedSender<u64>);
    struct Instance(Arc<str>, Arc<dyn Hears>, mpsc::UnboundedSender<u64>);

    impl Runner for Host {
        fn launch(&self, launch: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
            let copy = Instance(launch.plugin, hears, self.0.clone());
            Box::pin(async move { Ok(Arc::new(copy) as Arc<dyn Running>) })
        }
    }

    impl Running for Instance {
        fn stop(&self) {}

        fn turn(&self, _: u32, batch: Vec<u8>) {
            let mut replies = Vec::new();
            for message in read_batch(&batch) {
                let (id, body) = match message.unwrap() {
                    Inbound::Start(start) => (start.id, raw(&Ready::default())),
                    Inbound::Stop { id } => (id, raw(&())),
                    Inbound::Call { id, service, method, caller, body } => {
                        assert!(caller.is_empty());
                        assert_eq!((&*service, &*method), ("$fuyu.settings", "options"));
                        let q: SettingsQuery = serde_json::from_str(body.get()).unwrap();
                        assert_eq!(q.values.len(), 1);
                        let screen = &q.values["screen"];
                        if screen == "hold" {
                            self.2.send(id).unwrap();
                            continue;
                        }
                        if screen == "old" {
                            replies.push(Outbound::Failed { id, failure: Failure::new(Failure::NOT_READY, service) });
                            continue;
                        }
                        (id, raw(&json!({ "key": q.key, "items": [&*self.0, screen] })))
                    }
                    Inbound::Cancel { id } => {
                        self.2.send(id).unwrap();
                        (id, raw(&json!({ "key": "layout", "items": ["late"] })))
                    }
                    Inbound::Command { .. } => panic!(),
                    _ => continue,
                };
                replies.push(Outbound::Done { id, body: body.unwrap() });
            }
            self.1.answer(serde_json::to_vec(&replies).unwrap(), true);
        }
    }

    fn query(screen: &str) -> SettingsQuery {
        SettingsQuery {
            key: "layout".into(), options_from: "layouts".into(),
            values: [("screen".into(), json!(screen))].into(), query: String::new(),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn same_keys_are_local_and_switching_screens_cancels_late_answers() {
        let home = tempfile::tempdir().unwrap();
        let (sent, mut heard) = mpsc::unbounded_channel();
        let running = Arc::new(Notify::new());
        let ready = running.clone();
        let kernel = Kernel::new(Options {
            home: home.path().join("home"), runner: Arc::new(Host(sent)),
            tells: Arc::new(move |news| match news {
                News::Status { status: Status::Running, .. } => ready.notify_one(),
                News::Open { .. } | News::OpenWindow { .. } => panic!(),
                _ => {}
            }),
            locale: "zh-CN".into(), utc_offset_min: Box::new(|| 0), fallback: Default::default(),
            limits: Default::default(), runtime: tokio::runtime::Handle::current(),
        });
        for id in [FIRST, SECOND] {
            let folder = home.path().join(id);
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("plugin.wasm"), "").unwrap();
            fs::write(folder.join("plugin.toml"), format!(r#"
id = "{id}"
version = "1.0.0"
license = "MIT"
icon = "example"
title = {{ zh = "屏幕", en = "Screen" }}
summary = {{ zh = "布局", en = "Layout" }}
settings = [
  {{ key = "screen", kind = "text", default = "left", title = {{ zh = "屏幕", en = "Screen" }} }},
  {{ key = "layout", kind = "select", default = "auto", options_from = "layouts", depends_on = ["screen"], title = {{ zh = "布局", en = "Layout" }} }}
]
"#)).unwrap();
            kernel.install(folder, false, Patience::User).await.unwrap();
            tokio::time::timeout(Duration::from_secs(5), running.notified()).await.unwrap();
            let options = kernel.settings_options(id, query("left")).await.unwrap();
            assert_eq!(options.items, [json!(id), json!("left")]);
        }
        let select = |screen| kernel.set(FIRST, "screen", Some(json!(screen))).unwrap();
        select("hold");
        let old = tokio::spawn(kernel.settings_options(FIRST, query("hold")));
        let limit = Duration::from_secs(5);
        let pending = tokio::time::timeout(limit, heard.recv()).await.unwrap().unwrap();
        select("right");
        assert!(old.await.unwrap().unwrap_err().is(Failure::CANCELLED));
        assert_eq!(tokio::time::timeout(limit, heard.recv()).await.unwrap(), Some(pending));
        assert_eq!(kernel.settings_options(FIRST, query("right")).await.unwrap().items[1], "right");
        assert!(kernel.settings_options(SECOND, query("right")).await.unwrap_err().is(Failure::CANCELLED));
        assert_eq!(kernel.settings(FIRST).unwrap()["layout"], "auto");
        select("old");
        assert!(kernel.settings_options(FIRST, query("old")).await.unwrap_err().is(Failure::UNSUPPORTED));
        select("hold");
        assert!(kernel.settings_options(FIRST, query("hold")).await.unwrap_err().is(Failure::TIMEOUT));
        kernel.turn_off(FIRST, Why::User).await.unwrap();
        assert!(kernel.settings_options(FIRST, query("hold")).await.unwrap_err().is(Failure::NOT_READY));
        kernel.close().await;
    }

    #[test]
    fn empty_is_a_result_but_a_wrong_key_or_duplicate_value_is_not() {
        assert!(read_options("layout", br#"{"key":"layout","items":[]}"#).unwrap().items.is_empty());
        for bad in [r#"{"key":"other","items":[]}"#, r#"{"key":"layout","items":[1,"1"]}"#, "null"] {
            assert!(read_options("layout", bad.as_bytes()).unwrap_err().is(Failure::BAD_RESULT));
        }
    }

    #[test]
    fn only_declared_ordinary_dependencies_are_accepted() {
        let title = || fuyu_api::Words::new("屏幕".into(), "Screen".into());
        let mut fields = [Setting::new("layout".into(), SettingKind::Choice, title()),
            Setting::new("screen".into(), SettingKind::Text, title())];
        fields[0].extra = [("options_from".into(), json!("layouts")), ("depends_on".into(), json!(["screen"]))].into();
        let q = query("left");
        assert!(check_query(&fields, &q).is_ok());
        assert!(check_query(&fields, &SettingsQuery { options_from: "other".into(), ..q.clone() }).is_err());
        assert!(check_query(&fields, &SettingsQuery { values: Default::default(), ..q.clone() }).is_err());
        let other = [("extra".into(), json!("left"))].into();
        assert!(check_query(&fields, &SettingsQuery { values: other, ..q.clone() }).is_err());
        let typed = |text: &str| SettingsQuery { query: text.into(), ..q.clone() };
        assert!(check_query(&fields, &typed("sh")).is_err());
        fields[0].extra.insert("searchable".into(), json!(true));
        assert!(check_query(&fields, &typed("sh")).is_ok());
        for bad in ["a\n", &"长".repeat(201)] {
            assert!(check_query(&fields, &typed(bad)).is_err());
        }
        fields[1].kind = SettingKind::Password;
        assert!(check_query(&fields, &q).is_err());
    }
}
