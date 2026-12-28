use std::{
    collections::{BTreeMap, VecDeque},
    mem,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use app_kernel::{Kernel, Status};
use app_kit::{Draw, form::{Form, FormAction, FormTyped, Value}};
use fuyu_api::{BlockKind, BoxFuture, Failure, Setting, SettingKind, SettingsOptions, SettingsQuery, Surface, view::Node};
use gpui::{App, AppContext, Context, Entity, PathPromptOptions, SharedString, Window};
use serde_json::Value as Json;

use super::{SettingsWindow, plugin_patch::{Patch, Reply, Stamp}};
use crate::view_mount::{ViewForm, ViewHost};
use crate::{Act, Entry, LoginReceipt, LoginRequest, Source, commands, pages, spec};

pub(crate) type Write = Box<dyn FnOnce(&dyn Source) -> Result<Option<PathBuf>, String> + Send>;

pub(super) enum Work {
    Local(Write),
    Login(LoginRequest),
    Island(Box<super::island_write::Pending>),
    Language(super::language_write::Pending),
    Plugin(Patch),
}

pub(super) enum ResultOfWrite {
    Local(Result<Option<PathBuf>, String>),
    Login(Option<LoginReceipt>),
    Island(Box<super::island_write::Reply>),
    Language(super::language_write::Reply),
    Plugin(Reply),
}

pub(super) type WindowWrites = Writes<Work, tokio::sync::Mutex<()>>;

pub(crate) struct Writes<W = Write, Gate = Mutex<()>> {
    waiting: Mutex<VecDeque<W>>,
    writing: Gate,
    kernel: Mutex<Option<Arc<Kernel>>>,
}

impl<W, Gate: Default> Default for Writes<W, Gate> {
    fn default() -> Self {
        Self {
            waiting: Mutex::default(),
            writing: Gate::default(),
            kernel: Mutex::default(),
        }
    }
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<W, Gate> Writes<W, Gate> {
    pub fn push(&self, write: W) {
        lock(&self.waiting).push_back(write);
    }
}

impl Writes {
    pub fn next(&self, source: &dyn Source) -> Result<Option<PathBuf>, String> {
        let _alone = lock(&self.writing);
        let write = lock(&self.waiting).pop_front();
        write.map_or(Ok(None), |write| write(source))
    }

    pub fn rest(&self, source: &dyn Source) {
        while !lock(&self.waiting).is_empty() {
            match self.next(source) {
                Ok(None) => {}
                Ok(Some(aside)) => log::info!(
                    "settings: the file before the change is kept as {}",
                    aside.display()
                ),
                Err(why) => {
                    log::warn!("settings: a change was not saved while the window closed: {why}");
                }
            }
        }
        drop(lock(&self.writing));
    }
}

impl WindowWrites {
    pub(super) fn connect(&self, kernel: Arc<Kernel>) {
        *lock(&self.kernel) = Some(kernel);
    }

    pub(super) fn kernel(&self) -> Option<Arc<Kernel>> {
        lock(&self.kernel).clone()
    }

    pub(super) async fn run_next(&self, source: &dyn Source) -> Option<ResultOfWrite> {
        let _alone = self.writing.lock().await;
        let work = lock(&self.waiting).pop_front()?;
        Some(match work {
            Work::Local(write) => ResultOfWrite::Local(write(source)),
            Work::Login(request) => ResultOfWrite::Login(source.login_saves().map(|saves| saves.save(&request))),
            Work::Island(pending) => {
                ResultOfWrite::Island(Box::new(pending.save(|edit| source.edit_island(edit))))
            }
            Work::Language(pending) => ResultOfWrite::Language(pending.save(source)),
            Work::Plugin(patch) => ResultOfWrite::Plugin(patch.save(self.kernel()).await),
        })
    }

    pub(super) async fn finish(&self, source: &dyn Source) {
        while let Some(result) = self.run_next(source).await {
            match result {
                ResultOfWrite::Local(Ok(Some(aside))) => {
                    log::info!("settings: previous file kept as {}", aside.display());
                }
                ResultOfWrite::Local(Err(why)) => {
                    log::warn!("settings: a change was not saved while the window closed: {why}");
                }
                ResultOfWrite::Login(reply) => super::login_write::closed(reply),
                ResultOfWrite::Plugin(reply) if !reply.saved() => {
                    log::warn!("settings: plugin changes were not saved while the window closed");
                }
                _ => {}
            }
        }
    }
}

impl SettingsWindow {
    pub(super) fn owns_form(&self, form: &Entity<Form>, window: &Window) -> bool {
        self.form.entity_id() == form.entity_id()
            && self.plugin_views.options.window_id() == window.window_handle().window_id()
    }

    pub(super) fn note_typed(
        &mut self,
        form: &Entity<Form>,
        event: &FormTyped,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.owns_form(form, window) { return; }
        if event.value.is_some() && self.plugin_key(&event.key) && self.plugin_control(&event.key, cx).is_none() {
            return;
        }
        if self.note_plugin_input(form, event, cx) { return; }
        if let Some(value) = &event.value {
            self.half_typed.insert(event.key.clone(), value.clone());
        }
    }

    pub(super) fn send_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for patch in self.finish_plugins() {
            self.send_patch(window, cx, patch);
        }
        for (key, value) in mem::take(&mut self.half_typed) {
            self.change(&key, &value, window, cx);
        }
    }

    pub(super) fn rest(&mut self) -> impl Future<Output = ()> + Send + 'static + use<> {
        self.login_edit = None;
        self.island_edits.closing();
        self.language_edits.closing();
        for patch in self.finish_plugins() {
            self.writes.push(Work::Plugin(patch));
        }
        for (key, value) in mem::take(&mut self.half_typed) {
            if key.starts_with(crate::row::PREFIX) {
                let work = self.island_work(&key, &value);
                self.writes.push(work);
            } else if key == crate::language::KEY {
                if let Some(work) = self.language_work(&value) {
                    self.writes.push(work);
                }
            } else if let Some(write) = self.written(&key, &value) {
                self.writes.push(Work::Local(write));
            }
        }
        let (source, writes) = (Arc::clone(&self.source), Arc::clone(&self.writes));
        let place = self.place.take();
        async move {
            writes.finish(source.as_ref()).await;
            if let Some(place) = place {
                source.set_place(place);
            }
        }
    }
}

pub(super) fn paths_fit(field: &Setting, value: &Json) -> bool {
    if !matches!(field.kind, SettingKind::File | SettingKind::Folder) { return true; }
    let Ok(d) = field.details() else { return false };
    let fits = |value: &Json| {
        let Some(text) = value.as_str() else { return false };
        if text.is_empty() { return true; }
        let path = Path::new(text);
        if !d.accepts_path(text) { return false; }
        match path.metadata() {
            Ok(meta) => {
                let bundle = cfg!(target_os = "macos") && path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("app"));
                if field.kind == SettingKind::Folder { meta.is_dir() && !bundle } else { meta.is_file() || bundle }
            }
            Err(why) => !d.must_exist && why.kind() == std::io::ErrorKind::NotFound,
        }
    };
    if d.multiple { value.as_array().is_some_and(|paths| paths.iter().all(fits)) } else { fits(value) }
}

fn running(kernel: &Kernel, plugin: &str) -> bool {
    matches!(kernel.status(plugin), Some(Status::Running | Status::Idle | Status::Starting))
}

type Draft = BTreeMap<String, Json>;

impl SettingsWindow {
    pub(super) fn plugin_entry(&self, plugin: &str) -> Option<&Entry> {
        self.facts.entries.iter().find(|entry| entry.plugin == plugin && !entry.values.failed)
    }

    fn plugin_entry_mut(&mut self, plugin: &str) -> Option<&mut Entry> {
        self.facts.entries.iter_mut().find(|entry| entry.plugin == plugin && !entry.values.failed)
    }

    fn plugin_field(&self, key: &str) -> Option<(&Entry, &Setting)> {
        let (plugin, name) = spec::parts(key)?;
        let entry = self.plugin_entry(plugin)?;
        let s = entry.settings.iter().find(|s| s.key == name)?;
        entry.editable(s).then_some((entry, s))
    }

    pub fn plugin_form(&mut self, form: &Entity<Form>, event: &FormAction, window: &mut Window, cx: &mut Context<Self>) {
        if !self.owns_form(form, window) { return; }
        match event {
            FormAction::Record { key, edit } => self.change_row(key, edit, window, cx),
            FormAction::Browse { key } => self.pick_paths(key, window, cx),
            FormAction::Paths { key, paths } => self.apply_paths(key, paths.clone(), window, cx),
            FormAction::Run { key } => {
                let Some((plugin, name)) = spec::parts(key) else { return };
                if name == spec::RETRY {
                    self.reload(window, cx);
                    return;
                }
                if let Some(id) = name.strip_prefix(spec::BLOCK) {
                    self.run_block(plugin, id, window, cx);
                    return;
                }
                if let Some((_, field)) = self.plugin_field(key) && field.kind == SettingKind::Hotkey
                    && let Ok(d) = field.details() && !d.command.is_empty() {
                    let target = commands::key(plugin, &d.command);
                    self.turn(pages::SHORTCUTS, None, window, cx);
                    self.form.update(cx, |form, cx| form.point(target, Some(self.scroll.clone()), cx));
                }
            }
            FormAction::Load { .. } | FormAction::Secret { .. } => {}
        }
    }

    fn apply_paths(&mut self, key: &SharedString, paths: Vec<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        if self.plugin_control(key, cx).is_none() { return; }
        let Some((field, _)) = self.editable_plugin_field(key) else {
            self.unavailable();
            cx.notify();
            return;
        };
        if !matches!(field.kind, SettingKind::File | SettingKind::Folder) { return; }
        let Ok(d) = field.details() else { return };
        if paths.is_empty() {
            self.clear_paths(key, window, cx);
            return;
        }
        let value = if d.multiple { Value::Many(paths) } else { Value::Text(paths[0].clone()) };
        self.change_plugin(key, &value, window, cx);
    }

    pub(super) fn pick_paths(&mut self, key: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if self.plugin_control(key, cx).is_none() { return; }
        let Some((plugin, _)) = spec::parts(key) else { return };
        let (Some(stamp), Some((field, old))) = (self.forms.stamp(plugin), self.editable_plugin_field(key)) else {
            self.unavailable();
            cx.notify();
            return;
        };
        if !matches!(field.kind, SettingKind::File | SettingKind::Folder) { return; }
        let Ok(d) = field.details() else { return };
        let key = key.clone();
        let folder = field.kind == SettingKind::Folder;
        let chosen: BoxFuture<'static, Option<Vec<PathBuf>>> = if d.mode == "save" {
            let path = Path::new(old.as_str().unwrap_or_default());
            let picked = cx.prompt_for_new_path(path.parent().unwrap_or(Path::new("")), path.file_name().and_then(|n| n.to_str()));
            Box::pin(async move { Some(vec![picked.await.ok()?.ok()??]) })
        } else {
            let picked = cx.prompt_for_paths(PathPromptOptions { files: !folder, directories: folder, multiple: d.multiple, prompt: None });
            Box::pin(async move { picked.await.ok()?.ok()? })
        };
        self.asking = cx.spawn_in(window, async move |this, cx| {
            let Some(paths) = chosen.await.filter(|paths| !paths.is_empty()) else { return };
            let paths = paths.into_iter().map(|p| p.to_string_lossy().into_owned().into()).collect();
            let _ = this.update_in(cx, |this, window, cx| this.picked_paths(&stamp, &key, paths, window, cx));
        });
    }

    pub(super) fn picked_paths(
        &mut self, stamp: &Stamp, key: &SharedString, paths: Vec<SharedString>,
        window: &mut Window, cx: &mut Context<Self>,
    ) {
        if stamp.owns(key) && self.forms.current(stamp)
            && self.writes.kernel().is_some_and(|kernel| stamp.installed(&kernel)) {
            self.apply_paths(key, paths, window, cx);
        } else {
            self.problem = Some(spec::text(self.lang, "这一页刚变了，重新选一次路径", "Form changed. Choose the path again."));
            cx.notify();
        }
    }

    fn run_block(&mut self, plugin: &str, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(kernel) = self.writes.kernel() else { return };
        let Some(stamp) = self.forms.stamp(plugin).filter(|s| s.installed(&kernel)) else {
            self.unavailable();
            cx.notify();
            return;
        };
        let Some(entry) = self.plugin_entry(plugin) else { return };
        let Some(block) = entry.values.blocks.iter().find(|b| b.id == id) else { return };
        if matches!(block.kind, BlockKind::View | BlockKind::Preview) {
            if running(&kernel, plugin) {
                self.reload(window, cx);
            } else {
                self.act(plugin.to_owned(), Act::TurnOn, window, cx);
            }
            return;
        }
        if block.kind != BlockKind::Action { return; }
        let command = block.command.clone();
        let result = entry.settings.iter().find(|field| field.key == block.result_from
            && !matches!(field.kind, SettingKind::Password | SettingKind::File | SettingKind::Folder)
            && !field.extra.contains_key("secret_id"))
            .map(|s| (s.key.clone(), entry.now(s).clone()));
        if !entry.values.running || entry.values.busy.contains_key(id) || !running(&kernel, plugin) { return; }
        let busy_key = format!("block {plugin} {id}");
        if !self.busy.insert(busy_key.clone()) { return; }
        if let Some(entry) = self.plugin_entry_mut(plugin) {
            entry.values.busy.insert(id.into(), true);
        }
        let (plugin, id) = (plugin.to_owned(), id.to_owned());
        self.rebuild(window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let done = kernel.command(&plugin, &command, None).await.is_ok();
            let received = if let Some((name, before)) = result {
                kernel.settings_snapshot(&plugin).await.ok().filter(|s| stamp.matches(s))
                    .map(|s| s.values().get(&name).is_some_and(|after| *after != before))
            } else {
                Some(false)
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy.remove(&busy_key);
                if !this.forms.same_form(&stamp) { return; }
                let current = this.forms.current(&stamp) && stamp.installed(&kernel);
                let Some(entry) = this.plugin_entry_mut(&plugin) else { return };
                entry.values.busy.remove(&id);
                if current {
                    entry.values.results.insert(id, done && received.is_some());
                    if received == Some(true) {
                        this.reload(window, cx);
                    }
                }
                this.rebuild(window, cx);
            });
        }).detach();
    }

    pub fn connect_plugin_pages(
        &mut self,
        kernel: Arc<Kernel>,
        mount: impl Fn(&str, &Surface, Node, Option<Draft>, &mut Window, &mut App) -> Option<Draw> + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let host = ViewHost::new(kernel, move |slot, node, draft, window, cx| {
            mount(&slot.plugin, &slot.surface, node, draft, window, cx)
        });
        self.connect_view_host(host, window, cx);
    }

    pub fn connect_view_host(&mut self, host: ViewHost, window: &mut Window, cx: &mut Context<Self>) {
        if self.plugin_views.options.window_id() != window.window_handle().window_id()
            || !self.begin_plugin_pages(host.kernel()) { return; }
        self.writes.connect(host.kernel().clone());
        self.plugin_views.mount.listen(&self.form, window, cx, |this, window| {
            this.plugin_form_visible(window).then(|| ViewForm::new(&this.form, this.view_entries(), &this.half_typed))
        }, Some(host));
        self.reload(window, cx);
    }

    pub fn plugin_view_changed(&self, plugin: &str, view: &str, cx: &mut Context<Self>) {
        self.plugin_views.mount.redraw(plugin, view, cx);
    }

    pub fn focus_plugin_key(&self, plugin: &str, name: &str, cx: &mut Context<Self>) {
        if self.plugin_entry(plugin).is_some_and(|entry| {
            entry.settings.iter().any(|s| s.key == name && s.kind != SettingKind::Password && spec::shown(s))
        }) {
            let key = spec::key(plugin, name);
            self.form.update(cx, |form, cx| form.point(key, Some(self.scroll.clone()), cx));
        }
    }

    pub fn connect_plugin_options(
        &mut self,
        ask: impl Fn(String, SettingsQuery) -> BoxFuture<'static, Result<SettingsOptions, Failure>> + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.plugin_views.options.window_id() != window.window_handle().window_id() { return; }
        let kernel = self.writes.kernel();
        self.plugin_views.options.connect(kernel, ask, cx);
    }

    pub fn connect_plugin_secrets(
        &mut self,
        kept: impl Fn(&str, &str) -> Result<bool, String> + Send + Sync + 'static,
        replace: impl Fn(&str, &str, Option<&str>) -> Result<(), String> + Send + Sync + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (kept, replace) = (Arc::new(kept), Arc::new(replace));
        self._heard.push(cx.subscribe_in(&self.form, window, move |this, _, event: &FormAction, window, cx| {
            let key = match event {
                FormAction::Load { key, .. } | FormAction::Secret { key, .. } => key,
                _ => return,
            };
            let Some((entry, field)) = this.plugin_field(key) else { return };
            let Some(secret) = field.secret_id() else { return };
            let (plugin, name, secret) = (entry.plugin.clone(), field.key.clone(), secret.to_owned());
            match event {
                FormAction::Load { request, .. } => {
                    let (kept, key, request) = (kept.clone(), key.clone(), *request);
                    cx.spawn_in(window, async move |this, cx| {
                        let owner = plugin.clone();
                        let result = cx.background_spawn(async move { kept(&owner, &secret).ok() }).await;
                        let _ = this.update_in(cx, |this, window, cx| {
                            if !this.form.read(cx).current(&key, request) { return; }
                            this.form.update(cx, |form, cx| form.loaded(&key, request, None, cx));
                            if let Some(entry) = this.plugin_entry_mut(&plugin) && let Some(status) = result {
                                entry.values.kept.insert(name, status);
                                this.rebuild(window, cx);
                            }
                        });
                    }).detach();
                }
                FormAction::Secret { replacement, .. } if entry.values.kept.contains_key(&name) => {
                    let replace = replace.clone();
                    let value = replacement.as_ref().map(ToString::to_string);
                    this.send(window, cx, move |_| {
                        replace(&plugin, &secret, value.as_deref()).map_err(|_| "密钥未保存 / Secret not saved".into())
                    });
                    this.reload(window, cx);
                }
                _ => {}
            }
        }));
    }
}
