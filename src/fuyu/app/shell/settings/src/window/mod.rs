mod conditions;
mod desktop_write;
mod developer;
mod find;
mod frame;
pub(crate) mod hits;
mod island_write;
mod language_write;
mod layout;
mod login_write;
mod names;
mod navigation;
mod open;
mod overview;
mod plugin_patch;
mod plugin_view;
pub(crate) mod plugins;
mod preview;
mod providers;
mod proxy;
mod route;
mod shop;
mod trouble;
mod turn;
pub(crate) mod writes;

use std::{
    collections::{HashMap, HashSet},
    mem,
    sync::Arc,
};

use app_kit::{
    Lang, Theme,
    form::{Form, FormBrowse, FormEvent, FormSpec, Value},
    input::{Input, InputSent, InputSpec, SendWhen},
    list::{List, ListEvent, ListSpec},
};
use app_shell_core::{
    desktop::settings::Saved,
    settings::{IslandSettings, Language, LookSettings},
    tray::TraySettings,
    wing::WingSettings,
};
use gpui::{
    AppContext, Context, Entity, FocusHandle, PathPromptOptions, ScrollHandle, SharedString,
    Subscription, Task, Window, actions, point, px,
};

use crate::{
    Facts, MacSettings, Offer, Source, Watching, Word, commands, deputy, desktop, language,
    look, mac,
    pages::{self, MARKET, Now, OVERVIEW, PLUGINS, Page, TROUBLE},
    permissions, phones,
    place::Place,
    proxy::{self as proxies, Draft, Proxy},
    row, startup, tray, updates, wings,
};
use hits::Hit;
use names::Named;
pub use open::{OpenSettings, open};
use writes::{ResultOfWrite, WindowWrites, Work, Write};

actions!(settings, [CloseWindow, MinimizeWindow, ZoomWindow]);

pub use route::Target;

pub struct SettingsWindow {
    source: Arc<dyn Source>,
    island: IslandSettings,
    island_edits: island_write::Edits,
    look: LookSettings,
    language: Language,
    language_edits: language_write::Edits,
    login_edit: Option<login_write::Edit>,
    desktop: Saved,
    desktop_edits: desktop_write::Edits,
    tray: TraySettings,
    tray_cards: Vec<Offer>,
    wings: WingSettings,
    mac: MacSettings,
    proxy: Proxy,
    draft: Draft,
    pub(crate) facts: Facts,
    loaded: bool,
    lang: Lang,
    page: &'static str,
    watching: Option<(Watching, Task<()>)>,
    first: Option<String>,
    chosen: Option<String>,
    landing: Option<(&'static str, Option<String>, String)>,
    detail: bool,
    results: Option<(SharedString, usize)>,
    named: Vec<Named>,
    names: Entity<List>,
    pub(crate) query: SharedString,
    pub(crate) hits: Vec<Hit>,
    initials: HashMap<String, String>,
    problem: Option<SharedString>,
    opened: Option<String>,
    busy: HashSet<String>,
    changes: u64,
    writes: Arc<WindowWrites>,
    forms: plugin_patch::Forms,
    review: plugin_patch::Edits,
    reading: u64,
    plugin_views: plugin_view::Views,
    half_typed: HashMap<SharedString, Value>,
    queue: Task<()>,
    asking: Task<()>,
    place: Option<Place>,
    helping: trouble::Helping,
    handle: FocusHandle,
    scroll: ScrollHandle,
    pub(crate) form: Entity<Form>,
    search: Entity<Input>,
    pub(crate) found: Entity<List>,
    _heard: Vec<Subscription>,
}

impl SettingsWindow {
    pub fn new(
        source: Arc<dyn Source>,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let lang = Theme::of(cx).lang;
        let form = cx.new(|cx| Form::new(FormSpec::default(), cx));
        let search = cx.new(|cx| Input::new(looks(lang), window, cx));
        let found = cx.new(|cx| List::new(ListSpec::default(), cx));
        let names = cx.new(|cx| List::new(ListSpec::default(), cx));
        let executor = cx.background_executor().clone();
        let heard = vec![
            cx.subscribe_in(&form, window, Self::hear),
            cx.subscribe_in(&form, window, Self::reset_plugin),
            cx.subscribe_in(&form, window, Self::plugin_form),
            cx.subscribe_in(&form, window, Self::browse),
            cx.subscribe_in(&form, window, Self::note_typed),
            cx.on_release(|this, cx| cx.background_spawn(this.rest()).detach()),
            cx.on_app_quit(move |this, _| executor.spawn(this.rest())),
            cx.subscribe_in(&search, window, Self::typed),
            cx.subscribe_in(&found, window, Self::chosen),
            cx.subscribe_in(&names, window, Self::name_picked),
            cx.observe_window_activation(window, |this, window, cx| {
                if this.loaded && window.is_window_active() {
                    this.reload(window, cx);
                }
            }),
        ];
        let language_edits = language_write::Edits::new(source.as_ref());
        let mut made = Self {
            source,
            island: IslandSettings::default(),
            island_edits: island_write::Edits::default(),
            look: LookSettings::default(),
            language: Language::default(),
            language_edits,
            login_edit: None,
            desktop: Saved::default(),
            desktop_edits: desktop_write::Edits::default(),
            tray: TraySettings::default(),
            tray_cards: Vec::new(),
            wings: WingSettings::default(),
            mac: MacSettings::default(),
            proxy: Proxy::default(),
            draft: Draft::default(),
            facts: Facts::default(),
            loaded: false,
            lang,
            page: OVERVIEW,
            watching: None,
            first: None,
            chosen: None,
            landing: None,
            detail: false,
            results: None,
            named: Vec::new(),
            names,
            query: SharedString::default(),
            hits: Vec::new(),
            initials: HashMap::new(),
            problem: None,
            opened: None,
            busy: HashSet::new(),
            changes: 0,
            writes: Arc::default(),
            forms: plugin_patch::Forms::default(),
            review: Default::default(),
            reading: 0,
            plugin_views: plugin_view::Views::new(&form, window, cx),
            half_typed: HashMap::new(),
            queue: Task::ready(()),
            asking: Task::ready(()),
            place: None,
            helping: trouble::Helping::default(),
            handle: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            form,
            search,
            found,
            _heard: heard,
        };
        made.read_kept(desktop_write::Batch::initial(made.source.as_ref()));
        made.go(target, window, cx);
        made.watch_island_writes(window, cx);
        made
    }

    pub fn page(&self) -> &'static str {
        self.page
    }

    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let before = mem::replace(&mut self.queue, Task::ready(()));
        let source = Arc::clone(&self.source);
        self.reading += 1;
        let reading = self.reading;
        let kernel = self.writes.kernel();
        let asked = self.changes;
        let (known, text) = (self.facts.fonts.clone(), Arc::clone(cx.text_system()));
        self.queue = cx.spawn_in(window, async move |this, cx| {
            before.await;
            if !this.update_in(cx, |this, _, _| this.reading == reading).unwrap_or(false) {
                return;
            }
            let (facts, tray_cards, forms, desktop) = cx
                .background_spawn(async move {
                    let fonts = match known.is_empty() {
                        true => look::listed(text.all_font_names()),
                        false => known,
                    };
                    let providers = source.plugin_states();
                    let mut facts = Facts { fonts, ..source.facts() };
                    let forms = plugin_patch::read(&mut facts, kernel).await;
                    let desktop = desktop_write::load(source.as_ref(), providers, &facts);
                    (facts, source.tray_cards(), forms, desktop)
                })
                .await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.reading != reading { return; }
                if this.changes != asked {
                    this.reload(window, cx);
                    return;
                }
                this.replace_forms(forms, window, cx);
                let ran = mem::replace(&mut this.facts, facts).trouble.is_running;
                this.tray_cards = tray_cards;
                this.loaded = true;
                if this.page == TROUBLE && ran != this.facts.trouble.is_running {
                    this.read_report(window, cx);
                }
                this.read_kept(desktop);
                this.rebuild(window, cx);
                this.land_when_ready(window, cx);
                this.show_island_failures();
                this.plugin_views.options.reloaded(cx);
                this.watch_permissions(window, cx);
            });
        });
    }

    fn read_kept(&mut self, batch: desktop_write::Batch) {
        let (island, of_island) = self.island_edits.loaded(self.source.island_snapshot());
        let (look, of_look) = self.source.look();
        let of_language = self.read_language();
        let (desktop, of_desktop) = self.desktop_edits.loaded(batch);
        let (tray, of_tray) = self.source.tray();
        let (wings, of_wings) = self.source.wings();
        let (mac, of_mac) = self.source.mac();
        let (proxy, of_proxy) = self.source.proxy();
        self.island = island;
        self.look = look;
        self.desktop = desktop;
        self.tray = tray;
        self.wings = wings;
        self.mac = mac;
        self.keep_proxy(proxy);
        let odd: Vec<String> = [of_island, of_look, of_language, of_desktop, of_tray, of_wings, of_mac, of_proxy]
            .into_iter()
            .flatten()
            .collect();
        if !odd.is_empty() {
            self.say_problem(Word::NotRead, &odd.join("; "));
        }
    }

    fn say_problem(&mut self, what: Word, why: &str) {
        self.problem = Some(format!("{}: {why}", what.text(self.lang)).into());
    }

    fn now(&self) -> Now<'_> {
        Now {
            island: &self.island,
            look: &self.look,
            language: self.language,
            desktop: &self.desktop,
            tray: &self.tray,
            tray_cards: &self.tray_cards,
            wings: &self.wings,
            mac: &self.mac,
            is_mac: cfg!(target_os = "macos"),
            proxy: &self.proxy,
            draft: &self.draft,
            facts: &self.facts,
            lang: self.lang,
        }
    }

    fn shown(&self) -> &'static Page {
        pages::find(self.page).unwrap_or(&pages::GROUPS[0].pages[0])
    }

    fn turn(
        &mut self,
        page: &'static str,
        first: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.send_typed(window, cx);
        if page == TROUBLE && self.page != page {
            self.helping = trouble::Helping::default();
            self.read_report(window, cx);
        }
        self.page = page;
        self.landing = None;
        self.results = None;
        self.detail = page == PLUGINS && first.is_some();
        self.opened = if matches!(page, MARKET | PLUGINS) { first.clone() } else { None };
        if self.detail {
            self.chosen.clone_from(&first);
        }
        self.first = first;
        self.problem = None;
        self.show_island_failures();
        if page == PLUGINS && !self.review.is_empty() {
            self.show_review(SharedString::default());
        }
        self.draft = Draft::of(&self.proxy);
        self.scroll.set_offset(point(px(0.0), px(0.0)));
        if !self.query.is_empty() {
            self.found.update(cx, |list, cx| list.fed_by(None, cx));
            self.query = SharedString::default();
            self.search
                .update(cx, |search, cx| search.set_text("", window, cx));
        }
        self.rebuild(window, cx);
        self.show_name(cx);
        self.watch_permissions(window, cx);
    }

    fn rebuild(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.refresh_login_notice();
        self.refresh_language_notice();
        self.name_plugins(cx);
        self.display_form(window, cx);
        cx.notify();
    }

    fn follow_language(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let lang = self.lang;
        self.search
            .update(cx, |search, cx| search.respec(looks(lang), window, cx));
        window.set_window_title(Word::Settings.text(lang));
        self.show_island_failures();
        self.rebuild(window, cx);
    }

    fn hear(
        &mut self,
        form: &Entity<Form>,
        event: &FormEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.owns_form(form, window) { return; }
        match event {
            FormEvent::Press(key) if key.as_ref() == deputy::OFF => self.choose(None, window, cx),
            FormEvent::Press(key) if key.as_ref() == proxies::SAVE => self.save_proxy(window, cx),
            FormEvent::Press(key) => {
                if key.as_ref() == updates::CHECK {
                    self.pick_update(window, cx);
                }
                if let Some(name) = key.strip_prefix(permissions::PREFIX) {
                    self.open_permission(name.to_owned(), window, cx);
                }
            }
            FormEvent::Change { key, value } => {
                if self.plugin_key(key) && !self.current_plugin_change(key, value, cx) { return; }
                self.change(key, value, window, cx);
            }
        }
    }

    pub(crate) fn change(
        &mut self,
        key: &str,
        value: &Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if key.starts_with(proxies::PREFIX) {
            self.change_proxy(key, value, window, cx);
            return;
        }
        if key == startup::KEY {
            if let Value::Flag(on) = *value {
                self.open_at_login(on, window, cx);
            }
            return;
        }
        if key == updates::CHANNEL {
            if let Value::Text(chosen) = value {
                self.take_update_channel(chosen.as_ref() == "beta", window, cx);
            }
            return;
        }
        if key == deputy::KEY {
            if let Value::Text(chosen) = value {
                let chosen = Some(chosen.to_string()).filter(|id| !id.is_empty());
                self.choose(chosen, window, cx);
            }
            return;
        }
        if let Some(agent) = key.strip_prefix(deputy::HOOKS) {
            if let Value::Text(chosen) = value {
                self.take(agent.to_owned(), chosen.to_string(), window, cx);
            }
            return;
        }
        if let Some(public) = key.strip_prefix(phones::PREFIX) {
            if let Value::Flag(may) = *value {
                self.let_phone_allow(public.to_owned(), may, window, cx);
            }
            return;
        }
        if let Some((plugin, command)) = commands::parts(key) {
            if let Value::Text(keys) = value {
                let (plugin, command) = (plugin.to_owned(), command.to_owned());
                self.set_keys(plugin, command, keys.to_string(), window, cx);
            }
            return;
        }
        if self.plugin_key(key) {
            self.change_plugin(key, value, window, cx);
            return;
        }
        if key.starts_with(row::PREFIX) {
            let work = self.island_work(key, value);
            self.enqueue(window, cx, work);
        } else if key == language::KEY {
            if let Some(work) = self.language_work(value) {
                self.enqueue(window, cx, work);
            }
        } else if let Some(write) = self.written(key, value) {
            self.send_all(window, cx, write);
            if key.starts_with(desktop::PREFIX) {
                self.refresh_desktop(window, cx);
            }
        }
    }

    fn written(&mut self, key: &str, value: &Value) -> Option<Write> {
        if key.starts_with(look::PREFIX) {
            return look::store(&mut self.look, key, value).then(|| {
                let settings = self.look.clone();
                Box::new(move |source: &dyn Source| source.set_look(&settings)) as Write
            });
        }
        if key.starts_with(desktop::PREFIX) {
            return self.desktop_write(key, value);
        }
        if key.starts_with(tray::PREFIX) {
            return tray::store(&mut self.tray, &self.tray_cards, key, value).then(|| {
                let settings = self.tray.clone();
                Box::new(move |source: &dyn Source| source.set_tray(&settings)) as Write
            });
        }
        if key.starts_with(wings::PREFIX) {
            return wings::store(&mut self.wings, key, value).then(|| {
                let settings = self.wings.clone();
                Box::new(move |source: &dyn Source| source.set_wings(&settings)) as Write
            });
        }
        if key.starts_with(mac::PREFIX) {
            return mac::store(&mut self.mac, key, value).then(|| {
                let settings = self.mac;
                Box::new(move |source: &dyn Source| source.set_mac(&settings)) as Write
            });
        }
        None
    }

    fn choose(&mut self, chosen: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.facts.deputy.chosen = chosen.clone();
        self.facts.deputy.lapsed = None;
        self.send(window, cx, move |source| {
            source.choose_deputy(chosen.as_deref())
        });
    }

    fn let_phone_allow(
        &mut self,
        public: String,
        may: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let phones = &mut self.facts.phones;
        if let Some(phone) = phones.iter_mut().find(|phone| phone.public == public) {
            phone.may_allow = may;
        }
        self.send(window, cx, move |source| {
            source.let_phone_allow(&public, may)
        });
    }

    fn take(&mut self, agent: String, chosen: String, window: &mut Window, cx: &mut Context<Self>) {
        let hooks = &mut self.facts.hooks;
        if let Some(hook) = hooks.iter_mut().find(|hook| hook.agent == agent) {
            hook.taker = Some(chosen.clone());
        }
        self.send(window, cx, move |source| {
            source.choose_hooks(&agent, &chosen)
        });
    }

    fn set_keys(
        &mut self,
        plugin: String,
        command: String,
        keys: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let commands = &mut self.facts.commands;
        let known = commands
            .iter_mut()
            .find(|one| one.plugin == plugin && one.id == command);
        let Some(known) = known else {
            return;
        };
        known.key.clone_from(&keys);
        known.not_free = None;
        let kept = (keys != known.usual).then_some(keys);
        self.send(window, cx, move |source| {
            source.set_key(&plugin, &command, kept.as_deref())
        });
        self.reload(window, cx);
    }

    fn browse(
        &mut self,
        form: &Entity<Form>,
        event: &FormBrowse,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.owns_form(form, window) { return; }
        if self.plugin_key(&event.key) {
            self.pick_paths(&event.key, window, cx);
            return;
        }
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: !event.folder,
            directories: event.folder,
            multiple: false,
            prompt: None,
        });
        let key = event.key.clone();
        self.asking = cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            let Some(path) = paths
                .first()
                .map(|path| path.to_string_lossy().into_owned())
            else {
                return;
            };
            let _ = this.update_in(cx, |this, window, cx| {
                this.change(&key, &Value::Text(path.into()), window, cx);
            });
        });
    }

    fn send(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        write: impl FnOnce(&dyn Source) -> Result<(), String> + Send + 'static,
    ) {
        self.send_all(
            window,
            cx,
            Box::new(move |source| write(source).map(|()| None)),
        );
    }

    fn send_all(&mut self, window: &mut Window, cx: &mut Context<Self>, write: Write) {
        self.enqueue(window, cx, Work::Local(write));
    }

    fn send_patch(&mut self, window: &mut Window, cx: &mut Context<Self>, patch: plugin_patch::Patch) {
        self.enqueue(window, cx, Work::Plugin(patch));
    }

    fn enqueue(&mut self, window: &mut Window, cx: &mut Context<Self>, write: Work) {
        self.changes += 1;
        self.problem = None;
        self.show_island_failures();
        self.plugin_views.options.writing();
        self.rebuild(window, cx);
        self.writes.push(write);

        let before = mem::replace(&mut self.queue, Task::ready(()));
        let (source, writes) = (Arc::clone(&self.source), Arc::clone(&self.writes));
        self.queue = cx.spawn_in(window, async move |this, cx| {
            before.await;
            let (send, receive) = futures::channel::oneshot::channel();
            cx.background_spawn(async move {
                let result = writes.run_next(source.as_ref()).await;
                let _ = send.send(result);
            }).detach();
            let Ok(Some(result)) = receive.await else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                let written = match result {
                    ResultOfWrite::Login(reply) => {
                        let saved = this.receive_login(reply, window, cx);
                        this.plugin_views.options.written(saved, cx);
                        return;
                    }
                    ResultOfWrite::Island(reply) => {
                        this.receive_island(*reply, window, cx);
                        return;
                    }
                    ResultOfWrite::Language(reply) => {
                        this.receive_language(reply, window, cx);
                        return;
                    }
                    ResultOfWrite::Plugin(reply) => {
                        let saved = this.receive_patch(reply, window, cx);
                        this.plugin_views.options.written(saved, cx);
                        return;
                    }
                    ResultOfWrite::Local(written) => written,
                };
                this.plugin_views.options.written(written.is_ok(), cx);
                match written {
                    Ok(None) => return,
                    Ok(Some(aside)) => {
                        this.say_problem(Word::SetAside, &aside.display().to_string());
                    }
                    Err(why) => {
                        this.say_problem(Word::NotSaved, &why);
                        this.reload(window, cx);
                    }
                }
                cx.notify();
            });
        });
    }

    fn typed(
        &mut self,
        _: &Entity<Input>,
        event: &InputSent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (InputSent::Text(text) | InputSent::Entered(text)) = event;
        let text = text.clone();
        let enter = matches!(event, InputSent::Entered(_));
        cx.defer_in(window, move |this, window, cx| {
            if this.search.read(cx).text(cx) != text {
                return;
            }
            let start = this.query.is_empty();
            this.results = None;
            this.query = text;
            this.look_up(cx);
            if start {
                this.found.update(cx, |list, cx| list.show(0, cx));
            }
            if enter {
                this.follow(0, window, cx);
            }
            cx.notify();
        });
    }

    fn chosen(
        &mut self,
        _: &Entity<List>,
        event: &ListEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let ListEvent::Press { id, .. } = event
            && let Ok(at) = id.parse()
        {
            self.follow(at, window, cx);
        }
    }
}

fn looks(lang: Lang) -> InputSpec {
    InputSpec {
        name: Word::Search.shared(lang),
        placeholder: Word::Search.shared(lang),
        send: SendWhen::Every,
        max_chars: 100,
        before: Some(frame::glass()),
        ..InputSpec::default()
    }
}
