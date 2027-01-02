use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, Weak},
};

use fuyu_api::{Caller, Command, Failure, Manifest, Point, PointEntry};
use serde_json::Value;
use tokio::time::{Duration, Instant};

use crate::{
    Kernel, Package, Status,
    cause::{Cause, recent, user_at},
    lock,
    news::{News, OpenTarget, UserAction, WindowAt},
    shared::{Book, Shared},
    unit::{Msg, Question},
};

const LINK_SCHEME: &str = "fuyu://";
const RESERVED_FILES: [&str; 2] = [".fuyu", ".fuyuplug"];

fn link_target(link: &str) -> Option<String> {
    if link.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let rest = link
        .get(..LINK_SCHEME.len())
        .filter(|head| head.eq_ignore_ascii_case(LINK_SCHEME))
        .map(|_| &link[LINK_SCHEME.len()..])?;
    let without_hash = rest.split_once('#').map_or(rest, |(before, _)| before);
    let path = without_hash
        .split_once('?')
        .map_or(without_hash, |(before, _)| before);
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() || trimmed.starts_with('/') {
        return None;
    }
    Some(trimmed.to_lowercase())
}

fn reserved_file(lower_name: &str) -> bool {
    RESERVED_FILES
        .iter()
        .any(|ending| lower_name.ends_with(ending))
}

#[derive(Clone)]
enum Association {
    File(String),
    Link(String),
}

impl Association {
    fn file(name: &str) -> Option<Self> {
        let lower = Path::new(name).file_name()?.to_str()?.to_lowercase();
        (!reserved_file(&lower)).then_some(Self::File(lower))
    }

    fn handed(input: &Value) -> Option<Self> {
        match input.get("handed")?.as_str()? {
            "link" => {
                let link = input.get("link")?.as_str()?;
                if link.len() > Kernel::HANDED_LINK_LIMIT {
                    return None;
                }
                link_target(link).map(Self::Link)
            }
            "file" => {
                let name = input.get("name")?.as_str()?;
                if input.get("text")?.as_str()?.len() > Kernel::HANDED_FILE_LIMIT
                    || Path::new(name).file_name()?.to_str()? != name
                {
                    return None;
                }
                Self::file(name)
            }
            _ => None,
        }
    }

    fn matches(&self, command: &Command) -> bool {
        match self {
            Self::Link(wanted) => command.opens_links.iter().any(|pattern| {
                pattern.trim_end_matches('/').to_lowercase() == *wanted
            }),
            Self::File(lower) => command.opens_files.iter().any(|suffix| {
                let suffix = suffix.to_lowercase();
                !RESERVED_FILES.contains(&suffix.as_str())
                    && lower.len() > suffix.len()
                    && lower.ends_with(&suffix)
            }),
        }
    }
}

#[derive(Clone)]
pub struct KernelRef(Weak<Shared>);

impl KernelRef {
    pub fn upgrade(&self) -> Option<Kernel> {
        self.0.upgrade().map(Kernel)
    }
}

fn available(status: &Status) -> bool {
    matches!(status, Status::Idle | Status::Starting | Status::Running | Status::Off { why: None })
}

fn current_handler(book: &Book, plugin: &str, expected: &Weak<Package>) -> bool {
    book.roster.on(plugin)
        && book.packages.get(plugin).is_some_and(|now| expected.ptr_eq(&Arc::downgrade(now)))
        && book.units.get(plugin).is_some_and(|unit| !unit.tx.is_closed() && available(&lock(&unit.status)))
}

fn missing(what: String) -> Failure {
    Failure::new(Failure::NOT_FOUND, what)
}

fn command_cause(plugin: &str, caller: Caller, depth: usize) -> Result<Cause, Failure> {
    if caller.path.iter().any(|id| &**id == plugin) || caller.path.len() >= depth {
        return Err(Failure::new(Failure::BAD_PARAMS, "circular command"));
    }
    Ok(Cause {
        path: caller.path,
        by_user: user_at(caller.by_user),
        ..Cause::default()
    })
}

type Prepare = Arc<dyn Fn() -> Result<(), Failure> + Send + Sync>;

const ANSWER_LIMIT: Duration = Duration::from_secs(120);

fn transfer<'a>(
    (plugin, package): (&'a str, Weak<Package>),
    command: &str,
    (kind, input): (&'static str, Value),
    (caller, source): (Caller, Option<Weak<Package>>),
    prepare: Prepare,
    depth: usize,
) -> Result<(&'a str, Question), Failure> {
    let cause = command_cause(plugin, caller, depth)?;
    let delivery = Delivery::Transfer { source, kind, prepare };
    Ok((plugin, Question::Command {
        command: command.to_owned(),
        input: Some(input),
        cause,
        intent: Some(Intent { package, delivery }),
    }))
}

fn gone() -> Failure {
    Failure::new(Failure::PEER_GONE, "this target is no longer available")
}

fn view<'a>(manifest: &'a Manifest, command: &Command, chosen: Option<&str>) -> Option<&'a PointEntry> {
    let find = |id: &str| manifest.points.iter().find(|point| point.id == id);
    chosen.and_then(find).or_else(|| find(command.extra.get("view")?.as_str()?))
}

fn page_in(plugin: &str, manifest: &Manifest, page: &str) -> Result<String, Failure> {
    manifest.points.iter()
        .find(|point| point.kind == Point::IslandPage && (page.is_empty() || point.id == page))
        .map(|point| point.id.clone())
        .ok_or_else(|| missing(format!("{plugin} has no page {page}")))
}

enum CommandView<'a> {
    Window(&'a str),
    Page(&'a str),
}

fn command_view<'a>(known: &'a Command, view: Option<&'a PointEntry>) -> Option<CommandView<'a>> {
    match view {
        Some(view) if view.kind == Point::Window => Some(CommandView::Window(&view.id)),
        _ if known.opens_island => {
            let said = known.extra.get("view").and_then(Value::as_str);
            Some(CommandView::Page(view.map(|view| view.id.as_str()).or(said).unwrap_or_default()))
        }
        _ => None,
    }
}

#[derive(Clone)]
pub(crate) struct Intent {
    package: Weak<Package>,
    delivery: Delivery,
}

#[derive(Clone)]
enum Delivery {
    Transfer {
        source: Option<Weak<Package>>,
        kind: &'static str,
        prepare: Prepare,
    },
    Handed(Association),
}

impl Intent {
    fn declared(&self, command: &Command) -> bool {
        match &self.delivery {
            Delivery::Transfer { kind, .. } => command.accepts.iter().any(|item| item == *kind),
            Delivery::Handed(association) => association.matches(command),
        }
    }

    fn matches(&self, book: &Book, plugin: &str, cause: &Cause) -> bool {
        let Delivery::Transfer { source, .. } = &self.delivery else {
            return cause.path.is_empty() && current_handler(book, plugin, &self.package);
        };
        if !book.roster.on(plugin) || !self.same_package(book.packages.get(plugin)) {
            return false;
        }
        let sender = cause.path.last().and_then(|id| book.packages.get(id));
        match (source, sender) {
            (Some(expected), Some(now)) => {
                expected.ptr_eq(&Arc::downgrade(now)) && book.roster.on(&now.id)
            }
            (None, None) => true,
            _ => false,
        }
    }

    pub(crate) fn check(&self, shared: &Shared, plugin: &str, cause: &Cause) -> Result<(), Failure> {
        self.matches(&lock(&shared.book), plugin, cause).then_some(()).ok_or_else(gone)
    }

    fn same_package(&self, active: Option<&Arc<Package>>) -> bool {
        active.is_some_and(|now| self.package.ptr_eq(&Arc::downgrade(now)))
    }

    pub(crate) fn check_active(&self, active: Option<&Arc<Package>>) -> Result<(), Failure> {
        self.same_package(active).then_some(()).ok_or_else(gone)
    }

    pub(crate) fn prepare(&self) -> Result<(), Failure> {
        match &self.delivery {
            Delivery::Transfer { prepare, .. } => prepare(),
            Delivery::Handed(_) => Ok(()),
        }
    }
}

impl Kernel {
    pub fn downgrade(&self) -> KernelRef {
        KernelRef(Arc::downgrade(&self.0))
    }

    pub fn locale(&self) -> String {
        lock(&self.0.locale).clone()
    }

    pub fn set_locale(&self, locale: &str) {
        let before = std::mem::replace(&mut *lock(&self.0.locale), locale.to_owned());
        if before == locale {
            return;
        }
        let units: Vec<_> = lock(&self.0.book).units.values().cloned().collect();
        for unit in units {
            let _ = unit.tx.send(Msg::Language);
        }
        self.0.tell(News::Plugins);
    }

    fn manifest_of(&self, plugin: &str) -> Option<(Arc<str>, Arc<Manifest>)> {
        let book = lock(&self.0.book);
        let package = book
            .packages
            .get(plugin)
            .filter(|_| book.roster.on(plugin))?;
        Some((Arc::clone(&package.id), Arc::clone(&package.manifest)))
    }

    fn page_of(&self, plugin: &str, page: &str) -> Result<(Arc<str>, String), Failure> {
        let (plugin, manifest) = self
            .manifest_of(plugin)
            .ok_or_else(|| missing(format!("{plugin} is not there or is off")))?;
        let page = page_in(&plugin, &manifest, page)?;
        Ok((plugin, page))
    }

    pub fn open_page(&self, plugin: &str, page: &str, by_user: bool) -> Result<(), Failure> {
        self.request_page(plugin, page, user_at(by_user))
    }

    fn request_page(&self, plugin: &str, page: &str, by_user: Option<Instant>) -> Result<(), Failure> {
        let (plugin, page) = self.page_of(plugin, page)?;
        self.0.tell(News::open_page(plugin, page.into(), by_user));
        Ok(())
    }

    pub fn hold_page(&self, plugin: &str, page: &str, held: bool) -> Result<(), Failure> {
        let (plugin, page) = self.page_of(plugin, page)?;
        self.0.tell(News::Hold { plugin, page, held });
        Ok(())
    }

    pub fn stay(&self, plugin: &str, on: bool) -> Result<(), Failure> {
        let (plugin, _) = self
            .manifest_of(plugin)
            .ok_or_else(|| missing(format!("{plugin} is not there or is off")))?;
        self.0.tell(News::Stay { plugin, on });
        Ok(())
    }

    pub fn fold(&self) {
        self.0.tell(News::Fold);
    }

    pub fn fold_from(&self, caller: Caller) {
        let plugin = caller.path.last().cloned();
        self.0.tell(match UserAction::from_time(user_at(caller.by_user)) {
            Some(action) => News::FoldByUser { plugin, action },
            None => News::FoldRequested { plugin, by_user: false },
        });
    }

    pub fn accepts_ui_requests(&self, plugin: &str) -> bool {
        let book = lock(&self.0.book);
        book.roster.on(plugin)
            && book.packages.contains_key(plugin)
            && book.units.get(plugin).is_some_and(|unit| available(&lock(&unit.status)))
    }

    pub fn open_settings(&self, plugin: &str, by_user: bool) -> Result<(), Failure> {
        let plugin = lock(&self.0.book)
            .packages
            .get(plugin)
            .map(|package| Arc::clone(&package.id))
            .ok_or_else(|| missing(format!("{plugin} is not there")))?;
        if !recent(user_at(by_user)) {
            let refused = "settings open only when the user asked for it";
            return Err(Failure::new(Failure::UNSUPPORTED, refused));
        }
        self.0.tell(News::Settings { plugin });
        Ok(())
    }

    pub fn chosen(
        &self,
        plugin: &str,
        extra: &BTreeMap<String, Value>,
        what: &str,
    ) -> Option<String> {
        let said = |name: &str| extra.get(name).and_then(Value::as_str);
        let by_user = said(&format!("{what}_setting")).and_then(|key| {
            let settings = self.settings(plugin).ok()?;
            settings.get(key)?.as_str().map(str::to_owned)
        });
        by_user.or_else(|| said(what).map(str::to_owned))
    }

    fn view_of(&self, plugin: &str, manifest: &Manifest, command: &Command) -> Option<PointEntry> {
        let chosen = self.chosen(plugin, &command.extra, "view");
        view(manifest, command, chosen.as_deref()).cloned()
    }

    pub fn window_for(&self, plugin: &str, command: &str) -> Option<String> {
        let (_, manifest) = self.manifest_of(plugin)?;
        let command = manifest.commands.iter().find(|known| known.id == command)?;
        let view = self.view_of(plugin, &manifest, command)?;
        (view.kind == Point::Window).then_some(view.id)
    }

    fn window_of(&self, plugin: &str, window: &str) -> Result<Arc<str>, Failure> {
        let (plugin, manifest) = self
            .manifest_of(plugin)
            .ok_or_else(|| missing(format!("{plugin} is not there or is off")))?;
        let known = manifest
            .points
            .iter()
            .any(|point| point.kind == Point::Window && point.id == window);
        if known {
            Ok(plugin)
        } else {
            Err(missing(format!("{plugin} has no window {window}")))
        }
    }

    pub fn open_window(
        &self,
        plugin: &str,
        window: &str,
        at: Option<WindowAt>,
        by_user: bool,
    ) -> Result<(), Failure> {
        let by_user = user_at(by_user);
        let plugin = self.window_of(plugin, window)?;
        if !recent(by_user) {
            let refused = "a window opens only when the user asked for it";
            return Err(Failure::new(Failure::UNSUPPORTED, refused));
        }
        self.0.tell(News::OpenWindow {
            plugin,
            window: window.into(),
            at,
        });
        Ok(())
    }

    pub fn close_window(&self, plugin: &str, window: &str) -> Result<(), Failure> {
        let plugin = self.window_of(plugin, window)?;
        self.0.tell(News::CloseWindow {
            plugin,
            window: window.to_owned(),
        });
        Ok(())
    }

    pub async fn command(
        &self,
        plugin: &str,
        command: &str,
        input: Option<Value>,
    ) -> Result<Vec<u8>, Failure> {
        self.question(
            plugin,
            Question::Command {
                command: command.to_owned(),
                input,
                cause: Cause::by_the_user(),
                intent: None,
            },
        )
        .await
    }

    pub async fn command_from(
        &self,
        plugin: &str,
        command: &str,
        caller: Caller,
    ) -> Result<(), Failure> {
        let cause = command_cause(plugin, caller, self.0.limits.depth)?;
        self.question(plugin, Question::Command {
            command: command.to_owned(),
            input: None,
            cause,
            intent: None,
        }).await.map(drop)
    }

    pub fn receiver_packages(&self) -> impl Iterator<Item = Arc<Package>> + use<> {
        let book = lock(&self.0.book);
        let mut enabled: Vec<_> = book.roster.plugins.iter()
            .filter(|(id, _)| book.roster.on(id))
            .filter_map(|(id, entry)| {
                let unit = book.units.get(id.as_str())?;
                let package = book.packages.get(id.as_str())?;
                available(&lock(&unit.status)).then(|| (entry.since, Arc::clone(package)))
            }).collect();
        drop(book);
        enabled.sort_by_key(|(since, _)| *since);
        enabled.into_iter().map(|(_, package)| package)
    }

    pub fn receivers(&self, accepts: impl Fn(&Command) -> bool) -> Vec<(Arc<str>, Command)> {
        self.handlers(accepts).into_iter().map(|(package, command)| (package.id.clone(), command)).collect()
    }

    fn handlers(&self, accepts: impl Fn(&Command) -> bool) -> Vec<(Arc<Package>, Command)> {
        let mut matches = Vec::new();
        for package in self.receiver_packages() {
            for command in &package.manifest.commands {
                if accepts(command) {
                    matches.push((package.clone(), command.clone()));
                }
            }
        }
        matches
    }

    pub async fn dispatch(
        &self,
        target: (&str, Weak<Package>),
        command: &str,
        kind: &'static str,
        input: Value,
        from: (Caller, Option<Weak<Package>>),
        prepare: impl Fn() -> Result<(), Failure> + Send + Sync + 'static,
    ) -> Result<(), Failure> {
        let (plugin, question) =
            transfer(target, command, (kind, input), from, Arc::new(prepare), self.0.limits.depth)?;
        self.question(plugin, question).await.map(drop)
    }

    pub async fn dispatch_answered(
        &self,
        target: (&str, Weak<Package>),
        command: &str,
        kind: &'static str,
        input: Value,
        from: (Caller, Option<Weak<Package>>),
        prepare: impl Fn() -> Result<(), Failure> + Send + Sync + 'static,
    ) -> Result<Vec<u8>, Failure> {
        let (plugin, question) =
            transfer(target, command, (kind, input), from, Arc::new(prepare), self.0.limits.depth)?;
        self.question_within(plugin, question, ANSWER_LIMIT).await
    }

    pub const HANDED_FILE_LIMIT: usize = 64 * 1024;
    pub const HANDED_LINK_LIMIT: usize = 8 * 1024;

    pub fn is_current_handler(&self, plugin: &str, expected: &Weak<Package>) -> bool {
        current_handler(&lock(&self.0.book), plugin, expected)
    }

    pub async fn dispatch_handed(
        &self,
        (plugin, package): (&str, Weak<Package>),
        command: &str,
        input: Value,
    ) -> Result<(), Failure> {
        let association = Association::handed(&input).ok_or_else(gone)?;
        self.question(plugin, Question::Command {
            command: command.to_owned(),
            input: Some(input),
            cause: Cause::by_the_user(),
            intent: Some(Intent { package, delivery: Delivery::Handed(association) }),
        }).await.map(drop)
    }

    pub(crate) fn question_target(
        &self,
        plugin: &str,
        question: &Question,
    ) -> Result<Option<tokio::sync::mpsc::UnboundedSender<Msg>>, Failure> {
        let book = lock(&self.0.book);
        let unit = book.units.get(plugin);
        let sender = unit.map(|unit| unit.tx.clone());
        if let Question::Command { command, intent, cause, .. } = question {
            let direct = intent.is_none() && cause.path.is_empty() && cause.is_by_user();
            if !direct {
                let enabled = unit.is_some_and(|unit| available(&lock(&unit.status)));
                if !enabled || !book.roster.on(plugin) {
                    return Err(gone());
                }
                let known = book.packages.get(plugin)
                    .and_then(|package| package.manifest.commands.iter().find(|c| c.id == *command))
                    .ok_or_else(gone)?;
                if let Some(intent) = intent
                    && (!intent.matches(&book, plugin, cause) || !intent.declared(known))
                {
                    return Err(gone());
                }
            }
            drop(book);
            if intent.is_none() {
                self.open_for(plugin, command, cause.by_user);
            }
        }
        Ok(sender)
    }

    fn open_for(&self, plugin: &str, command: &str, by_user: Option<Instant>) {
        let Some((_, manifest)) = self.manifest_of(plugin) else { return };
        let Some(known) = manifest.commands.iter().find(|known| known.id == command) else { return };
        self.open_view(plugin, known, self.view_of(plugin, &manifest, known).as_ref(), by_user);
    }

    pub(crate) fn open_intent(
        &self,
        package: &Arc<Package>,
        command: &str,
        settings: &BTreeMap<String, Value>,
        by_user: Option<Instant>,
    ) {
        let manifest = &package.manifest;
        let Some(known) = manifest.commands.iter().find(|known| known.id == command) else { return };
        let chosen = known.extra.get("view_setting").and_then(Value::as_str)
            .and_then(|key| settings.get(key)).and_then(Value::as_str);
        let plugin = &package.id;
        let news = match command_view(known, view(manifest, known, chosen)) {
            Some(CommandView::Window(window)) => {
                let Some(action) = UserAction::from_time(by_user) else { return };
                let target = OpenTarget::received(package, Point::Window, window.to_owned());
                News::command_window(plugin.clone(), target, action)
            }
            Some(CommandView::Page(page)) => match page_in(plugin, manifest, page) {
                Ok(page) => {
                    let target = OpenTarget::received(package, Point::IslandPage, page);
                    News::open_page(plugin.clone(), target, by_user)
                }
                Err(failure) => return self.0.trouble(None, failure.message),
            },
            None => return,
        };
        self.0.tell(news);
    }

    fn open_view(&self, plugin: &str, known: &Command, view: Option<&PointEntry>, by_user: Option<Instant>) {
        let opened = match command_view(known, view) {
            Some(CommandView::Window(window)) => {
                let Some(action) = UserAction::from_time(by_user) else { return };
                self.window_of(plugin, window).map(|plugin| {
                    self.0.tell(News::command_window(plugin, window.into(), action));
                })
            }
            Some(CommandView::Page(page)) => self.request_page(plugin, page, by_user),
            None => return,
        };
        if let Err(failure) = opened {
            self.0.trouble(None, failure.message);
        }
    }

    pub fn command_for_link(&self, link: &str) -> Option<(Arc<str>, String)> {
        self.link_handler(link).map(|(package, command)| (package.id.clone(), command.id))
    }

    pub fn link_handler(&self, link: &str) -> Option<(Arc<Package>, Command)> {
        let association = Association::Link(link_target(link)?);
        self.handlers(|command| association.matches(command)).into_iter().next()
    }

    pub fn command_for_file(&self, name: &str) -> Option<(Arc<str>, String)> {
        self.commands_for_file(name).into_iter().next()
    }

    pub fn commands_for_file(&self, name: &str) -> Vec<(Arc<str>, String)> {
        self.file_handlers(name).into_iter().map(|(package, command)| (package.id.clone(), command.id)).collect()
    }

    pub fn file_handlers(&self, name: &str) -> Vec<(Arc<Package>, Command)> {
        let Some(association) = Association::file(name) else { return Vec::new() };
        self.handlers(|command| association.matches(command))
    }
}

#[cfg(test)]
mod intent_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Patience, Refusal, Why,
        fake::{World, plain},
    };
    use fuyu_api::{Inbound, PluginRuntime::{self, Node, Rust}};
    use serde_json::json;
    use std::sync::atomic::Ordering::SeqCst;

    const SOURCE: &str = "@a/sender";
    const TARGET: &str = "@b/receiver";
    const VIEWS: &str = r#"
points = [
    { kind = "plugin-window/v1", id = "doc", title = { zh = "窗", en = "Window" }, window = "normal" },
    { kind = "island.page/v2", id = "first", title = { zh = "页", en = "Page" } },
]
commands = [
    { id = "receive", title = { zh = "收", en = "Receive" }, view = "doc", accepts = ["files"] },
    { id = "visit", title = { zh = "看", en = "Visit" }, opens_island = true, opens_links = ["visit"] },
]
"#;

    fn package(world: &World, plugin: &str, script: &str, runtime: PluginRuntime) -> std::path::PathBuf {
        world.fakes.node.store(true, SeqCst);
        world.fakes.script(script, || plain(&[], |message, out| {
            if let Inbound::Command { id, .. } = message {
                out.done(*id, Value::Null);
            }
            Ok(())
        }));
        let extra = if plugin == TARGET { VIEWS } else { "" };
        let folder = world.package(plugin, "1.0.0", script, &format!("runtime = \"{}\"\n{extra}", runtime.as_str()));
        if runtime == Node {
            std::fs::rename(folder.join("plugin.wasm"), folder.join("plugin.mjs")).unwrap();
        }
        folder
    }

    async fn received(world: &World) -> [OpenTarget; 2] {
        let kernel = &world.kernel;
        let owner = |id: &str| Arc::downgrade(&kernel.receiver_packages().find(|p| &*p.id == id).unwrap());
        let caller = Caller::of(&SOURCE.into()).with_by_user(true);
        lock(&world.news).clear();
        kernel.dispatch(
            (TARGET, owner(TARGET)), "receive", "files", json!({"files":["example.txt"]}),
            (caller, Some(owner(SOURCE))), || Ok(()),
        ).await.unwrap();
        kernel.dispatch_handed(
            (TARGET, owner(TARGET)), "visit", json!({"handed":"link", "link":"fuyu://visit"}),
        ).await.unwrap();
        let mut requests = std::mem::take(&mut *lock(&world.news)).into_iter().filter_map(|news| match news {
            News::OpenWindow { window, at: None, .. } => Some(window),
            News::Open { page, by_user: true, .. } => Some(page),
            _ => None,
        });
        let targets = [requests.next().unwrap(), requests.next().unwrap()];
        assert!(requests.next().is_none());
        assert_eq!(targets[0], "doc");
        assert_eq!(targets[1], "first");
        check(kernel, &targets, true);
        targets
    }

    fn check(kernel: &Kernel, targets: &[OpenTarget; 2], current: bool) {
        for (target, kind) in targets.iter().zip([Point::Window, Point::IslandPage]) {
            assert!(target.is_bound());
            assert!(target.try_enter(kernel, SOURCE, kind).is_none());
            assert!(target.try_enter(kernel, TARGET, Point::Widget).is_none());
            assert_eq!(target.try_enter(kernel, TARGET, kind).is_some(), current);
        }
    }

    #[tokio::test]
    async fn delivered_commands_do_not_open_replacements_or_reinstalled_snapshots() {
        for (sender, receiver, next) in [(Rust, Node, Node), (Node, Rust, Rust), (Rust, Node, Rust), (Node, Rust, Node)] {
            let world = World::new();
            let k = &world.kernel;
            k.install(package(&world, SOURCE, "sender", sender), false, Patience::User).await.unwrap();
            k.install(package(&world, TARGET, "old", receiver), false, Patience::User).await.unwrap();
            let old = received(&world).await;
            let original = k.receiver_packages().find(|p| &*p.id == TARGET).unwrap();
            k.install(package(&world, TARGET, "new", next), false, Patience::User).await.unwrap();
            check(k, &old, false);
            let replaced = received(&world).await;
            let snapshot = k.snapshots(TARGET).remove(0);
            k.go_back_to(TARGET, &snapshot.name).await.unwrap();
            assert_eq!(k.receiver_packages().find(|p| &*p.id == TARGET).unwrap().folder, original.folder);
            check(k, &old, false);
            check(k, &replaced, false);
            let restored = received(&world).await;
            if next == receiver {
                k.turn_off(TARGET, Why::User).await.unwrap();
            } else {
                k.uninstall(TARGET, false).await.unwrap();
            }
            check(k, &restored, false);
            assert_eq!(world.heard(TARGET, r#""command":"receive""#), 3);
            k.close().await;
        }
    }

    #[tokio::test(start_paused = true)]
    async fn delayed_views_survive_a_restart_and_a_failed_trial_of_another_installation() {
        let world = World::new();
        let k = &world.kernel;
        k.install(package(&world, SOURCE, "sender", Rust), false, Patience::User).await.unwrap();
        k.install(package(&world, TARGET, "old", Node), false, Patience::User).await.unwrap();
        let targets = received(&world).await;
        assert!(targets.iter().all(|target| !target.action_expired()));
        tokio::time::advance(std::time::Duration::from_millis(10_300)).await;
        assert!(targets.iter().all(OpenTarget::action_expired));
        world.until(|w| w.kernel.status(TARGET) == Some(Status::Idle)).await;
        check(k, &targets, true);
        k.command(TARGET, "receive", None).await.unwrap();
        check(k, &targets, true);
        let launches = world.fakes.launches.load(SeqCst);
        k.set_locale("en-US");
        world.until(|w| w.fakes.launches.load(SeqCst) > launches && w.kernel.status(TARGET) == Some(Status::Running)).await;
        check(k, &targets, true);
        lock(&world.fakes.refuse).push(Refusal::Failed("trial refused".into()));
        let result = k.install(package(&world, TARGET, "bad", Rust), false, Patience::User).await;
        assert!(result.unwrap_err().contains("trial refused"));
        world.up(TARGET).await;
        check(k, &targets, true);
        k.close().await;
    }

    #[tokio::test(start_paused = true)]
    async fn forwarding_keeps_the_path_but_never_the_seal_or_an_expired_press() {
        let source = Arc::from("@a/source");
        let target = Arc::from("@b/target");
        let press = Cause::by_a_press("only-here".into()).by(&source);
        let direct = press.clone().caller();
        let forwarded = command_cause(&target, direct.clone(), 3).unwrap();
        assert!(forwarded.click.is_none());
        assert!(direct.click.unwrap().take("only-here"));
        let next = forwarded.by(&target).caller();
        assert!(next.by_user);
        assert_eq!(next.path, [source, target.clone()]);
        assert!(next.click.is_none());

        tokio::time::advance(std::time::Duration::from_secs(11)).await;
        assert!(!forwarded.by(&target).caller().by_user);
        let late = command_cause(&target, press.caller(), 3).unwrap();
        assert!(!late.by(&target).caller().by_user);
    }
}
