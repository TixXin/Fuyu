use std::{
    collections::{BTreeMap, VecDeque},
    mem,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use app_kernel::{Kernel, Status};
use app_kit::{Draw, form::{Form, FormAction, FormTyped, RecordEdit, Request, Value}};
use fuyu_api::{BlockKind, BoxFuture, Failure, Frame, Point, Setting, SettingKind, SettingsOptions, SettingsQuery, Surface, view::Node};
use gpui::{App, AppContext, Context, Entity, PathPromptOptions, SharedString, Window};
use serde_json::Value as Json;

use super::SettingsWindow;
use crate::{Act, Entry, Source, Store, commands, pages, spec};

pub(crate) type Write = Box<dyn FnOnce(&dyn Source) -> Result<Option<PathBuf>, String> + Send>;

#[derive(Default)]
pub(crate) struct Writes {
    waiting: Mutex<VecDeque<Write>>,
    writing: Mutex<()>,
    cells: Mutex<BTreeMap<String, (String, RecordEdit)>>,
    kernel: Mutex<Option<Arc<Kernel>>>,
}

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Writes {
    pub fn push(&self, write: Write) {
        lock(&self.waiting).push_back(write);
    }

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

impl SettingsWindow {
    pub(super) fn note_typed(
        &mut self,
        form: &Entity<Form>,
        event: &FormTyped,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some((key, edit)) = event.value.as_ref().and_then(|v| form.read(cx).cell_edit(&event.key, v)) {
            lock(&self.writes.cells).insert(event.key.to_string(), (key.to_string(), edit));
            return;
        }
        lock(&self.writes.cells).remove(event.key.as_ref());
        match &event.value {
            Some(value) => self.half_typed.insert(event.key.clone(), value.clone()),
            None => self.half_typed.remove(&event.key),
        };
        if let Some((plugin, name)) = spec::parts(&event.key)
            && let Some(entry) = self.plugin_entry(plugin) {
            for block in &entry.values.blocks {
                if block.kind == BlockKind::Preview && block.watch.iter().any(|key| key == name) {
                    self.plugin_view_changed(plugin, &block.view_id, cx);
                }
            }
        }
    }

    pub(super) fn send_typed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cells = mem::take(&mut *lock(&self.writes.cells));
        for (_, (key, edit)) in cells {
            self.change_row(&key, &edit, window, cx);
        }
        for (key, value) in mem::take(&mut self.half_typed) {
            self.change(&key, &value, window, cx);
        }
    }

    pub(super) fn rest(&mut self) -> impl FnOnce() + Send + 'static {
        let cells = mem::take(&mut *lock(&self.writes.cells));
        for (_, (key, edit)) in cells {
            if let Some(write) = self.row_write(&key, &edit) { self.writes.push(write); }
        }
        for (key, value) in mem::take(&mut self.half_typed) {
            if let Some(write) = self.written(&key, &value) {
                self.writes.push(write);
            }
        }
        let (source, writes) = (Arc::clone(&self.source), Arc::clone(&self.writes));
        let place = self.place.take();
        move || {
            writes.rest(source.as_ref());
            if let Some(place) = place {
                source.set_place(place);
            }
        }
    }
}

fn paths_fit(field: &Setting, value: &Json) -> bool {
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
type Mount = Rc<dyn Fn(&str, &Surface, Node, Option<Draft>, &mut Window, &mut App) -> Option<Draw>>;

impl SettingsWindow {
    fn plugin_entry(&self, plugin: &str) -> Option<&Entry> {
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

    fn keep_plugin_value(&mut self, key: &str, value: Json) -> Option<Write> {
        let (entry, setting) = self.plugin_field(key)?;
        if setting.kind == SettingKind::Password || !setting.accepts(&value) { return None; }
        let (plugin, setting) = (entry.plugin.clone(), setting.clone());
        let before = entry.now(&setting).clone();
        let kept = (!spec::same(&value, &setting.default)).then(|| value.clone());
        let kernel = lock(&self.writes.kernel).clone();
        self.plugin_entry_mut(&plugin)?.values.insert(setting.key.clone(), value.clone());
        Some(Box::new(move |source| {
            if !paths_fit(&setting, &value) {
                return Err("路径或扩展名不符合要求 / Invalid path or extension".into());
            }
            if let Some(kernel) = kernel {
                let current = kernel.settings(&plugin).map_err(|_| "读取失败，未覆盖 / Could not read settings. Nothing overwritten.")?;
                if !current.get(&setting.key).is_some_and(|now| spec::same(now, &before)) {
                    return Err("这项已在别处修改，请重新检查 / This setting changed elsewhere. Check it again.".into());
                }
                Store::write(kernel.as_ref(), &plugin, &setting.key, kept)?;
            } else {
                source.set(&plugin, &setting.key, kept)?;
            }
            Ok(None)
        }))
    }

    pub fn plugin_write(&mut self, key: &str, value: &Value) -> Option<Write> {
        let (_, field) = self.plugin_field(key)?;
        let Some(value) = spec::stored(field, value) else {
            self.problem = Some(spec::text(self.lang, "输入不符合设置要求，未保存", "Invalid setting. Changes were not saved."));
            return None;
        };
        self.keep_plugin_value(key, value)
    }

    fn row_write(&mut self, key: &str, edit: &RecordEdit) -> Option<Write> {
        let (entry, field) = self.plugin_field(key)?;
        let value = spec::edit_records(entry, field, edit)?;
        let (plugin, name) = (entry.plugin.clone(), field.key.clone());
        if !field.accepts(&value) {
            self.plugin_entry_mut(&plugin)?.values.drafts.insert(name, value);
            return None;
        }
        self.plugin_entry_mut(&plugin)?.values.drafts.remove(&name);
        self.keep_plugin_value(key, value)
    }

    fn change_row(&mut self, key: &str, edit: &RecordEdit, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(write) = self.row_write(key, edit) {
            self.send_all(window, cx, write);
        } else {
            self.problem = Some(spec::text(self.lang, "检查列表的数量、格式和重复值", "Check the list size, format and duplicate values."));
            self.rebuild(window, cx);
        }
    }

    pub fn plugin_form(&mut self, _: &Entity<Form>, event: &FormAction, window: &mut Window, cx: &mut Context<Self>) {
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

    fn apply_paths(&mut self, key: &str, paths: Vec<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, field)) = self.plugin_field(key) else { return };
        if !matches!(field.kind, SettingKind::File | SettingKind::Folder) { return; }
        let Ok(d) = field.details() else { return };
        let value = if d.multiple { Value::Many(paths) } else { Value::Text(paths.into_iter().next().unwrap_or_default()) };
        if let Some(write) = self.plugin_write(key, &value) {
            self.send_all(window, cx, write);
        } else {
            cx.notify();
        }
    }

    fn pick_paths(&mut self, key: &SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let Some((entry, field)) = self.plugin_field(key) else { return };
        if !matches!(field.kind, SettingKind::File | SettingKind::Folder) { return; }
        let Ok(d) = field.details() else { return };
        let key = key.clone();
        let old = entry.now(field).clone();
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
            let _ = this.update_in(cx, |this, window, cx| {
                if this.plugin_field(&key).is_some_and(|(entry, field)| entry.now(field) == &old) {
                    this.apply_paths(&key, paths, window, cx);
                }
            });
        });
    }

    fn run_block(&mut self, plugin: &str, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(kernel) = lock(&self.writes.kernel).clone() else { return };
        let Some(entry) = self.plugin_entry_mut(plugin) else { return };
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
            && !matches!(field.kind, SettingKind::Password | SettingKind::File | SettingKind::Folder))
            .map(|s| (s.key.clone(), entry.now(s).clone()));
        let busy_key = format!("block {plugin} {id}");
        if !entry.values.running || entry.values.busy.contains_key(id) || !running(&kernel, plugin) { return; }
        entry.values.busy.insert(id.into(), true);
        if !self.busy.insert(busy_key.clone()) { return; }
        let (plugin, id) = (plugin.to_owned(), id.to_owned());
        self.rebuild(window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let done = kernel.command(&plugin, &command, None).await.is_ok();
            let owner = plugin.clone();
            let received = cx.background_spawn(async move {
                let (name, before) = result?;
                let after = kernel.settings(&owner).ok()?.remove(&name)?;
                Some((name, before, after))
            }).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.busy.remove(&busy_key);
                if let Some(entry) = this.plugin_entry_mut(&plugin) {
                    entry.values.busy.remove(&id);
                    entry.values.results.insert(id, done);
                    if let Some((name, before, after)) = received
                        && entry.values.get(&name) == Some(&before)
                        && entry.settings.iter().any(|s| s.key == name && s.accepts(&after)) {
                        entry.values.insert(name, after);
                    }
                    this.rebuild(window, cx);
                }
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
        if !self.begin_plugin_pages(&kernel, cx) { return; }
        *lock(&self.writes.kernel) = Some(kernel);
        let mount: Mount = Rc::new(mount);
        self.plugin_views.heard = Some(cx.subscribe_in(&self.form, window, move |this, _, event: &FormAction, window, cx| {
            if let FormAction::Load { key, request } = event
                && spec::parts(key).is_some_and(|(_, name)| name.starts_with(spec::BLOCK)) {
                this.load_view(key.clone(), *request, mount.clone(), window, cx);
            }
        }));
    }

    fn load_view(&mut self, key: SharedString, request: Request, mount: Mount, window: &mut Window, cx: &mut Context<Self>) {
        if !self.form.read(cx).current(&key, request) { return; }
        let Some(kernel) = lock(&self.writes.kernel).clone() else { return };
        let Some((plugin, id)) = spec::parts(&key) else { return };
        let Some(entry) = self.plugin_entry(plugin) else { return };
        let Some(block) = entry.values.blocks.iter().find(|b| Some(b.id.as_str()) == id.strip_prefix(spec::BLOCK)) else { return };
        if !matches!(block.kind, BlockKind::View | BlockKind::Preview) { return; }
        let Some(mut draft) = entry.watching(&block.watch) else {
            self.form.update(cx, |form, cx| form.loaded(&key, request, None, cx));
            return;
        };
        for (name, value) in &entry.values.drafts {
            if let Some(watched) = draft.get_mut(name) { watched.clone_from(value); }
        }
        for field in &entry.settings {
            if draft.contains_key(&field.key)
                && let Some(value) = self.half_typed.get(&spec::key(plugin, &field.key))
                && let Some(value) = spec::stored(field, value) {
                draft.insert(field.key.clone(), value);
            }
        }
        let preview = entry.preview_values(block, draft);
        let surface = Surface::new(Point::Settings, block.view_id.clone());
        let plugin = plugin.to_owned();
        if !running(&kernel, &plugin) {
            self.form.update(cx, |form, cx| form.loaded(&key, request, None, cx));
            return;
        }
        let frame = Frame::new(request.width, request.height, request.dark);
        let (close, owner, at) = (kernel.clone(), plugin.clone(), surface.clone());
        let slot = self.plugin_views.slot(&key);
        let leave = self.plugin_views.leave(key.clone());
        let appeared = self.form.update(cx, |form, _| {
            form.on_leave(&key, request, move || {
                leave();
                close.visible(&owner, at, false);
            })
        });
        if appeared { kernel.visible(&plugin, surface.clone(), true); }
        let active = Rc::downgrade(&slot);
        slot.replace(Some(cx.spawn_in(window, async move |this, cx| {
            let node = cx.background_spawn(super::plugin_view::render(kernel.clone(), plugin.clone(), surface.clone(), frame)).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if !this.form.read(cx).current(&key, request) { return; }
                if !this.plugin_form_visible(window) {
                    this.form.update(cx, |form, cx| form.retry(&key, cx));
                    return;
                }
                let draw = node.filter(|_| running(&kernel, &plugin))
                    .and_then(|node| mount(&plugin, &surface, node, preview, window, cx))
                    .map(|draw| super::plugin_view::while_shown(draw, key.clone(), this.form.downgrade(), active));
                this.form.update(cx, |form, cx| form.loaded(&key, request, draw, cx));
            });
        })));
    }

    pub fn plugin_view_changed(&self, plugin: &str, view: &str, cx: &mut Context<Self>) {
        if let Some(entry) = self.plugin_entry(plugin) {
            for (key, block) in entry.plugin_views() {
                if block.view_id == view && self.plugin_views.active(&key) {
                    self.form.update(cx, |form, cx| form.redraw(&key, cx));
                }
            }
        }
    }

    pub fn focus_plugin_key(&self, plugin: &str, name: &str, cx: &mut Context<Self>) {
        if self.plugin_entry(plugin).is_some_and(|entry| {
            entry.settings.iter().any(|s| s.key == name && s.kind != SettingKind::Password && spec::shown(s))
        }) {
            let key = spec::key(plugin, name);
            self.form.update(cx, |form, cx| form.point(key, Some(self.scroll.clone()), cx));
        }
    }

    pub fn receive_plugin_options(
        &mut self, plugin: &str, query: SettingsQuery, options: SettingsOptions,
        window: &mut Window, cx: &mut Context<Self>,
    ) -> bool {
        let Some(entry) = self.plugin_entry_mut(plugin) else { return false };
        let key = query.key.clone();
        if !entry.receive_options(query, options) { return false; }
        entry.values.results.insert(key.clone(), true);
        let refresh = spec::key(plugin, &format!("{}{key}", spec::OPTIONS));
        self.form.update(cx, |form, cx| form.finish_request(&refresh, cx));
        self.rebuild(window, cx);
        true
    }

    pub fn connect_plugin_options(
        &mut self,
        ask: impl Fn(String, SettingsQuery) -> BoxFuture<'static, Result<SettingsOptions, Failure>> + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self._heard.push(cx.subscribe_in(&self.form, window, move |this, _, event: &FormAction, window, cx| {
            let FormAction::Load { key, request } = event else { return };
            let Some((plugin, name)) = spec::parts(key) else { return };
            let Some(name) = name.strip_prefix(spec::OPTIONS) else { return };
            let Some(query) = this.plugin_entry(plugin).and_then(|entry| entry.query(name)) else { return };
            let (plugin, key, request) = (plugin.to_owned(), key.clone(), *request);
            if !this.form.read(cx).current(&key, request) { return; }
            let answer = ask(plugin.clone(), query.clone());
            cx.spawn_in(window, async move |this, cx| {
                let deadline = cx.background_executor().timer(std::time::Duration::from_secs(8));
                let options = match futures::future::select(answer, Box::pin(deadline)).await {
                    futures::future::Either::Left((options, _)) => options,
                    futures::future::Either::Right(_) => Err(Failure::new(Failure::TIMEOUT, "settings.options")),
                };
                let _ = this.update_in(cx, |this, window, cx| {
                    if !this.form.read(cx).current(&key, request) { return; }
                    this.form.update(cx, |form, cx| form.loaded(&key, request, None, cx));
                    if let Some(entry) = this.plugin_entry_mut(&plugin) {
                        let field = query.key.clone();
                        let ok = options.is_ok_and(|options| entry.receive_options(query, options));
                        entry.values.results.insert(field, ok);
                        this.rebuild(window, cx);
                    }
                });
            }).detach();
        }));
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
