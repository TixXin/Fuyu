use app_kernel::Status;

use app_kit::{
    Amount, Lang, Opt, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    choice::Choice,
    drawer::Drawer,
    entry::Entry,
    icon::Icon,
    popover::Popover,
    progress::Progress,
    stack::{Fill, Stack},
    tab_pill::TabPill,
    text::Text,
    time_text::{Clock, TimeText},
    toggle::Toggle,
    unit,
};
use fuyu_api::PluginRuntime;
use gpui::{AnyElement, App, AppContext, Context, Div, IntoElement, ParentElement, PathPromptOptions, SharedString, Styled, Task, WeakEntity, Window, div, px};
use serde::{Deserialize, Serialize};

use super::{FreshSettings, before::Before, market, plugins::views::say};
use crate::{NodeCache, NodeFailure, NodePhase, Word, shop::Shop};

pub(super) const MEGABYTE: f64 = 1_048_576.0;

#[derive(Default)]
pub(super) struct NodePanel {
    cache: Option<Result<NodeCache, NodeFailure>>,
    loading_cache: bool,
    pub(super) busy: bool,
    note: Option<(SharedString, Tone)>,
    asking: Option<Task<()>>,
}

fn node_failure_text(why: NodeFailure, lang: Lang) -> SharedString {
    say(lang, match why {
        NodeFailure::Unsupported => ("此系统不支持 Node 插件", "Node plugins are unavailable on this system"),
        NodeFailure::WrongTarget => ("这个离线包不是当前系统或架构的版本", "This archive is for a different system or architecture"),
        NodeFailure::Unpinned => ("当前版本缺少 Node 包校验信息", "Node package checksum is missing in this build"),
        NodeFailure::Revoked => ("当前 Node 版本已被撤下", "This Node version has been withdrawn"),
        NodeFailure::Busy => ("Node 运行环境正忙，请稍后重试", "Node runtime is busy. Try again later"),
        NodeFailure::Cancelled => ("已取消 Node 操作", "Node operation cancelled"),
        NodeFailure::Missing => ("尚未准备 Node 运行环境", "Node runtime is not installed yet"),
        NodeFailure::Network => ("Node 下载失败，请检查网络或使用离线导入", "Node download failed. Check your network or import offline"),
        NodeFailure::Archive => ("Node 安装包已损坏或校验失败", "The Node archive is damaged or failed verification"),
        NodeFailure::Program => ("Node 程序校验失败，请重新准备", "Node program verification failed. Prepare it again"),
        NodeFailure::DiskFull => ("磁盘空间不足，无法准备 Node", "Not enough disk space to prepare Node"),
        NodeFailure::Disk => ("无法读写 Node 文件，请检查权限或目录", "Could not read or write Node files"),
        NodeFailure::Worker => ("Node 后台任务异常，请稍后重试", "Node background task failed. Try again later"),
    })
}

fn mb(bytes: u64) -> f64 {
    bytes as f64 / MEGABYTE
}

const FILTER_WIDE: f32 = 340.0;
const MAKERS: [(Maker, &str, Word); 3] = [
    (Maker::All, "all", Word::ShownAll),
    (Maker::Official, "official", Word::ShopOfficial),
    (Maker::Community, "community", Word::ShownCommunity),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Maker {
    #[default]
    All,
    Official,
    Community,
}

impl Maker {
    pub(super) const fn takes(self, official: bool) -> bool {
        match self {
            Self::All => true,
            Self::Official => official,
            Self::Community => !official,
        }
    }
}

pub(super) fn maker_switch(
    now: Maker,
    lang: Lang,
    to: &WeakEntity<FreshSettings>,
    set: impl Fn(&mut FreshSettings, Maker, &mut Context<FreshSettings>) + 'static,
) -> TabPill {
    let to = to.clone();
    let picked = MAKERS.iter().find(|one| one.0 == now).map_or("all", |one| one.1);
    MAKERS
        .into_iter()
        .fold(TabPill::new("maker", Word::ShownWhich.shared(lang)).icons(false).small(), |pill, (_, id, word)| {
            pill.tab(id, word.shared(lang), "circle")
        })
        .picked(picked)
        .on_pick(move |id, _, cx| {
            let Some(picked) = MAKERS.iter().find(|one| id == one.1) else { return };
            let _ = to.update(cx, |this, cx| {
                set(this, picked.0, cx);
                cx.notify();
            });
        })
}

pub(super) fn chips<T: Copy + PartialEq + 'static>(
    id: &'static str,
    name: SharedString,
    every: &'static [(T, &'static str, Word)],
    now: T,
    lang: Lang,
    to: &WeakEntity<FreshSettings>,
    set: impl Fn(&mut FreshSettings, T, &mut Context<FreshSettings>) + 'static,
) -> Choice {
    let to = to.clone();
    let value = every.iter().find(|one| one.0 == now).map_or("", |one| one.1);
    Choice::new(id, name, every.iter().map(|(_, id, word)| Opt::new(*id, word.shared(lang)))).picked([value]).on_pick(move |picks, _, cx| {
        let Some(picked) = picks.into_iter().next().and_then(|id| every.iter().find(|one| id == one.1)) else { return };
        let _ = to.update(cx, |this, cx| {
            set(this, picked.0, cx);
            cx.notify();
        });
    })
}

pub(super) fn group(id: &'static str, heading: SharedString, child: impl IntoElement) -> Stack {
    Stack::new(id).gap(Size::S).child(Text::plain("heading", heading).size(Size::S).paint(Tone::Dim)).child(child)
}

pub(super) fn switch(
    id: &'static str,
    label: SharedString,
    on: bool,
    to: &WeakEntity<FreshSettings>,
    set: impl Fn(&mut FreshSettings, bool) + 'static,
) -> impl IntoElement {
    let to = to.clone();
    super::body::flush(Toggle::new(id, label, on).on_change(move |on, _, cx| {
        let _ = to.update(cx, |this, cx| {
            set(this, on);
            cx.notify();
        });
    }))
}

pub(super) fn filter_button(
    count: usize,
    lang: Lang,
    to: &WeakEntity<FreshSettings>,
    clear: fn(&mut FreshSettings),
    groups: impl Fn(&FreshSettings, Lang, &WeakEntity<FreshSettings>) -> Vec<AnyElement> + 'static,
) -> Popover {
    let name = Word::Filter.shared(lang);
    let said = if count > 0 { format!("{name} · {count}").into() } else { name.clone() };
    let button = if count > 0 {
        Button::new("filter-button", count.to_string())
            .name(said)
            .icon("list-filter")
            .tone(Tone::Accent)
            .style(ButtonStyle::Plain)
    } else {
        Button::icon_only("filter-button", "list-filter", said)
    };
    let to = to.clone();
    Popover::button("filter", button, move |_, cx| {
        let Some(view) = to.upgrade() else { return div().into_any_element() };
        let groups = groups(view.read(cx), lang, &to);
        let cleared = to.clone();
        let reset = Button::new("clear", Word::FilterClear.shared(lang)).size(Size::S).disabled(count == 0).on_press(move |_, cx| {
            let _ = cleared.update(cx, |this, cx| {
                clear(this);
                cx.notify();
            });
        });
        Stack::new("filters").gap(Size::L).children(groups).child(div().flex().justify_end().child(reset)).into_any_element()
    })
    .name(name)
    .width(FILTER_WIDE)
}

pub(super) fn toolbar(search: AnyElement, maker: TabPill, actions: Vec<AnyElement>, width: f32, theme: &Theme) -> AnyElement {
    let stack_below = if theme.lang == Lang::Zh { 520.0 } else { 560.0 };
    let tools = div().flex_none().flex().items_center().gap(unit(4.0)).children(actions);
    if width > 0.0 && width < stack_below {
        return div()
            .w_full()
            .flex()
            .flex_col()
            .gap(unit(8.0))
            .child(div().w_full().child(search))
            .child(div().w_full().flex().flex_wrap().items_center().justify_between().gap(unit(8.0)).child(maker).child(tools))
            .into_any_element();
    }
    let divider = div().flex_none().w(px(1.0)).h(unit(16.0)).bg(theme.colors.line);
    div()
        .w_full()
        .flex()
        .items_center()
        .gap(unit(10.0))
        .child(div().flex_1().min_w(unit(180.0)).child(search))
        .child(div().flex_none().flex().items_center().gap(unit(8.0)).child(maker).child(divider).child(tools))
        .into_any_element()
}

pub(super) fn header_bar(measure: AnyElement, top: AnyElement, bottom: AnyElement, theme: &Theme) -> Div {
    div()
        .relative()
        .flex_none()
        .w_full()
        .pb(unit(10.0))
        .border_b_1()
        .border_color(theme.colors.line)
        .flex()
        .flex_col()
        .gap(unit(8.0))
        .child(measure)
        .child(top)
        .child(bottom)
}

impl FreshSettings {
    pub(super) fn node_unsupported(&self) -> bool {
        self.source.node_manager().is_some_and(|manager| {
            matches!(manager.snapshot().phase, NodePhase::Failed(NodeFailure::Unsupported))
        })
    }

    pub(super) fn is_node_missing_for(&self, id: &str) -> bool {
        self.known.facts.card(id).is_some_and(|card| {
            card.runtime == PluginRuntime::Node
                && matches!(&card.status, Status::Broken { why } if why == Status::NODE_UNAVAILABLE)
        })
    }

    fn has_node_unavailable(&self) -> bool {
        self.known.facts.cards.iter().any(|card| {
            card.runtime == PluginRuntime::Node
                && matches!(&card.status, Status::Broken { why } if why == Status::NODE_UNAVAILABLE)
        })
    }

    pub(super) fn read_node_cache(&mut self, cx: &mut Context<Self>) {
        let Some(manager) = self.source.node_manager() else { return };
        if self.node.loading_cache {
            return;
        }
        self.node.loading_cache = true;
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async move { manager.cache().await }).await;
            let _ = this.update(cx, |this, cx| {
                this.node.loading_cache = false;
                this.node.cache = Some(result);
                cx.notify();
            });
        }).detach();
    }

    pub(super) fn prepare_node(&mut self, cx: &mut Context<Self>) {
        let Some(manager) = self.source.node_manager() else { return };
        if self.node.busy || self.node_unsupported() || !app_kernel::supports_runtime(PluginRuntime::Node) {
            return;
        }
        self.node.busy = true;
        self.node.note = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async move { manager.prepare().await }).await;
            let _ = this.update(cx, |this, cx| {
                this.node.busy = false;
                let lang = Theme::of(cx).lang;
                this.node.note = Some(match result {
                    Ok(version) => (format!("{} · {version}", say(lang, ("Node 已就绪", "Node is ready"))).into(), Tone::Good),
                    Err(why) => (node_failure_text(why, lang), Tone::Warn),
                });
                this.read_node_cache(cx);
                this.reload(cx);
                cx.notify();
            });
        }).detach();
    }

    fn import_node(&mut self, cx: &mut Context<Self>) {
        let Some(manager) = self.source.node_manager() else { return };
        if self.node.busy || self.node_unsupported() || !app_kernel::supports_runtime(PluginRuntime::Node) {
            return;
        }
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        self.node.asking = Some(cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let started = this.update(cx, |this, cx| {
                if this.node.busy {
                    return false;
                }
                this.node.busy = true;
                this.node.note = None;
                cx.notify();
                true
            });
            if !matches!(started, Ok(true)) {
                return;
            }
            let result = cx.background_spawn(async move { manager.import(path).await }).await;
            let _ = this.update(cx, |this, cx| {
                this.node.busy = false;
                let lang = Theme::of(cx).lang;
                this.node.note = Some(match result {
                    Ok(version) => (format!("{} · {version}", say(lang, ("离线导入成功", "Offline import complete"))).into(), Tone::Good),
                    Err(why) => (node_failure_text(why, lang), Tone::Warn),
                });
                this.read_node_cache(cx);
                this.reload(cx);
                cx.notify();
            });
        }));
    }

    fn remove_node_cache(&mut self, cx: &mut Context<Self>) {
        let Some(manager) = self.source.node_manager() else { return };
        let Some(Ok(cache)) = self.node.cache.as_ref().copied() else { return };
        if self.node.busy || !cache.removable {
            return;
        }
        self.node.busy = true;
        self.node.note = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx.background_spawn(async move { manager.remove(&cache).await }).await;
            let _ = this.update(cx, |this, cx| {
                this.node.busy = false;
                let lang = Theme::of(cx).lang;
                this.node.note = Some(match result {
                    Ok(()) => (say(lang, ("已清理 Node 缓存", "Node cache cleared")), Tone::Good),
                    Err(why) => (node_failure_text(why, lang), Tone::Warn),
                });
                this.read_node_cache(cx);
                this.reload(cx);
                cx.notify();
            });
        }).detach();
    }

    fn node_card(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        let manager = self.source.node_manager()?;
        let lang = theme.lang;
        let snapshot = manager.snapshot();
        let unsupported = !app_kernel::supports_runtime(PluginRuntime::Node)
            || matches!(snapshot.phase, NodePhase::Failed(NodeFailure::Unsupported));
        let in_flight = matches!(
            snapshot.phase,
            NodePhase::Waiting | NodePhase::Downloading { .. } | NodePhase::Importing | NodePhase::Verifying | NodePhase::Extracting
        );
        let busy = self.node.busy || in_flight;
        let (status, tone, progress) = match snapshot.phase {
            NodePhase::Missing => (say(lang, ("尚未安装", "Not installed")), Tone::Dim, None),
            NodePhase::Waiting => (say(lang, ("正在准备", "Getting ready")), Tone::Info, None),
            NodePhase::Downloading { have, all } => {
                let ratio = have as f64 / all.max(1) as f64;
                let label = format!("{} {:.1} / {:.1} MB", say(lang, ("正在下载", "Downloading")), mb(have), mb(all));
                (label.into(), Tone::Info, Some(ratio))
            }
            NodePhase::Importing => (say(lang, ("正在导入离线包", "Importing archive")), Tone::Info, None),
            NodePhase::Verifying => (say(lang, ("正在校验", "Verifying")), Tone::Info, None),
            NodePhase::Extracting => (say(lang, ("正在解压", "Extracting")), Tone::Info, None),
            NodePhase::Ready => {
                let text = match &snapshot.active_version {
                    Some(version) => format!("{} · {version}", say(lang, ("已就绪", "Ready"))).into(),
                    None => say(lang, ("已就绪", "Ready")),
                };
                (text, Tone::Good, None)
            }
            NodePhase::Failed(why) => (node_failure_text(why, lang), Tone::Warn, None),
        };
        let package_line = snapshot.package.as_ref().map(|pin| {
            format!("{} · {} · {:.1} MB", pin.target, pin.version, mb(pin.bytes))
        });
        let waiting_hint = (self.has_node_unavailable() && !unsupported)
            .then(|| say(lang, ("有插件等待 Node 环境，准备后会自动唤醒", "Plugins are waiting for Node and will wake automatically")));
        let cache_line = self.node.cache.as_ref().map(|result| match result {
            Ok(cache) if cache.bytes == 0 => (say(lang, ("无缓存文件", "No cached files")), Tone::Dim),
            Ok(cache) if cache.removable => (
                format!("{} {:.1} MB", say(lang, ("缓存大小", "Cache size")), mb(cache.bytes)).into(),
                Tone::Dim,
            ),
            Ok(cache) if cache.installed > 0 => (
                format!(
                    "{} {:.1} MB · {}",
                    say(lang, ("缓存大小", "Cache size")),
                    mb(cache.bytes),
                    say(lang, ("仍有 Node 插件在使用", "Still in use by Node plugins"))
                ).into(),
                Tone::Dim,
            ),
            Ok(cache) => (
                format!("{} {:.1} MB", say(lang, ("缓存大小", "Cache size")), mb(cache.bytes)).into(),
                Tone::Dim,
            ),
            Err(why) => (node_failure_text(*why, lang), Tone::Warn),
        });
        let removable = matches!(self.node.cache, Some(Ok(cache)) if cache.removable);
        let prepare_word = if matches!(snapshot.phase, NodePhase::Failed(_)) {
            say(lang, ("重试准备", "Retry setup"))
        } else if snapshot.phase == NodePhase::Ready && self.has_node_unavailable() {
            say(lang, ("修复并唤醒", "Repair and wake"))
        } else {
            say(lang, ("准备 Node", "Prepare Node"))
        };
        let show_prepare = !matches!(snapshot.phase, NodePhase::Ready) || self.has_node_unavailable();
        let (to_prepare, to_import, to_remove) = (cx.weak_entity(), cx.weak_entity(), cx.weak_entity());
        let prepare_button = show_prepare.then(|| {
            Button::new("node-prepare", prepare_word)
                .style(ButtonStyle::Primary)
                .size(Size::S)
                .busy(busy)
                .disabled(unsupported)
                .on_press(move |_, cx| {
                    let _ = to_prepare.update(cx, |this, cx| this.prepare_node(cx));
                })
        });
        let import_button = Button::new("node-import", say(lang, ("离线导入…", "Import archive...")))
            .size(Size::S)
            .disabled(unsupported || busy)
            .on_press(move |_, cx| {
                let _ = to_import.update(cx, |this, cx| this.import_node(cx));
            });
        let remove_button = Button::new("node-clear", say(lang, ("清理缓存", "Clear cache")))
            .style(ButtonStyle::Ghost)
            .size(Size::S)
            .confirm(say(lang, ("再点一次清理缓存", "Press again to clear cache")))
            .disabled(busy || !removable)
            .on_press(move |_, cx| {
                let _ = to_remove.update(cx, |this, cx| this.remove_node_cache(cx));
            });
        let heading = Text::plain("node-title", say(lang, ("Node 运行环境", "Node runtime"))).bold(true);
        let state_text = Text::plain("node-state", status.clone()).size(Size::S).paint(tone).lines(3);
        let bar = progress.map(|ratio| Progress::new("node-progress", status, Amount::Value(ratio)).size(Size::S));
        let actions = div().w_full().flex().flex_wrap().gap(theme.space(Size::S))
            .children(prepare_button)
            .child(import_button)
            .child(remove_button);
        Some(
            Stack::new("node-runtime")
                .fill(Fill::Card)
                .padded(Size::L)
                .gap(Size::M)
                .child(heading)
                .child(state_text)
                .children(bar)
                .children(waiting_hint.map(|hint| Text::plain("node-waiting", hint).size(Size::Xs).paint(Tone::Warn).lines(2)))
                .children(package_line.map(|line| Text::plain("node-pkg", line).size(Size::Xs).paint(Tone::Dim)))
                .children(cache_line.map(|(line, tone)| Text::plain("node-cache", line).size(Size::Xs).paint(tone).lines(2)))
                .children(self.node.note.as_ref().map(|(note, tone)| Text::plain("node-note", note.clone()).size(Size::Xs).paint(*tone).lines(3)))
                .child(actions)
                .into_any_element(),
        )
    }

    pub(super) fn options_button(&self, name: Word, lang: Lang, cx: &Context<Self>) -> Button {
        let this = cx.weak_entity();
        let button = Button::icon_only("options", "settings", name.shared(lang)).on_press(move |_, cx| {
            let _ = this.update(cx, |this, cx| {
                this.options = true;
                this.clear_page_failure();
                this.read_node_cache(cx);
                this.read_page_files(cx);
                cx.notify();
            });
        });
        if self.options { button.tone(Tone::Accent).style(ButtonStyle::Plain) } else { button }
    }

    pub(super) fn drawer(&self, name: Word, lang: Lang, mut children: Vec<AnyElement>, cx: &Context<Self>) -> AnyElement {
        if matches!(name, Word::PluginSettings | Word::MarketOptions)
            && let Some(node) = self.node_card(&Theme::of(cx), cx)
        {
            children.push(node);
        }
        if matches!(name, Word::PluginSettings | Word::MarketOptions) {
            children.extend(self.page_card(Theme::of(cx).lang, cx));
        }
        let this = cx.weak_entity();
        let drawer = Drawer::new("page-options", name.shared(lang), Word::Close.shared(lang), self.options)
            .on_close(move |_, cx| {
                let _ = this.update(cx, |this, cx| {
                    this.options = false;
                    this.clear_page_failure();
                    cx.notify();
                });
            })
            .children(children);
        div().absolute().child(drawer).into_any_element()
    }

    pub(super) fn updates_card(&self, shop: &Shop, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let this = cx.weak_entity();
        let by_itself = Toggle::new("by-itself", Word::ShopByItself.shared(lang), shop.by_itself)
            .hint(Word::ShopByItselfHelp.shared(lang))
            .on_change(move |on, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    if let Some(shop) = &mut std::sync::Arc::make_mut(&mut this.known.facts).shop {
                        shop.by_itself = on;
                    }
                    this.changes += 1;
                    this.send(Box::new(move |source| source.update_by_itself(on).map(|()| None)), cx);
                    this.remember(market::BY_ITSELF.into(), Word::ShopByItself.shared(lang), Some(Before::Market { beta_of: None, on: !on }), cx);
                });
            });
        let checked = shop.checked.map(|at| {
            Stack::new("checked")
                .across()
                .gap(Size::Xs)
                .child(Text::plain("checked", Word::ShopChecked.shared(lang)).size(Size::S).paint(Tone::Dim))
                .child(TimeText::new("at", Clock::Ago(at)).size(Size::S).paint(Tone::Dim))
        });
        Stack::new("updates")
            .fill(Fill::Card)
            .padded(Size::L)
            .gap(Size::L)
            .child(super::body::flush(by_itself))
            .children(checked)
            .child(self.check_button(shop, lang, cx).wide(true))
            .into_any_element()
    }

    pub(super) fn check_button(&self, shop: &Shop, lang: Lang, cx: &Context<Self>) -> Button {
        let this = cx.weak_entity();
        Button::new("check", Word::ShopCheck.shared(lang)).icon("refresh-cw").busy(shop.is_checking || self.market.is_checking()).on_press(move |_, cx| {
            let _ = this.update(cx, |this, cx| this.do_in_market(None, |source| source.check_market(), cx));
        })
    }

    pub(super) fn links_card(&self, links: &[(&'static str, &'static str, Word)], lang: Lang, cx: &Context<Self>) -> AnyElement {
        let rows = links.iter().map(|&(page, icon, word)| {
            let this = cx.weak_entity();
            let open = move |window: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |this, cx| {
                    this.options = false;
                    this.enter(page.into(), window, cx);
                });
            };
            Entry::new(page, word.shared(lang)).icon(icon).after(Icon::new("chevron-right").size(Size::S).paint(Tone::Dim)).on_press(open)
        });
        Stack::new("links").fill(Fill::Card).children(rows).into_any_element()
    }
}
