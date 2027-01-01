use std::path::PathBuf;

use app_kit::{
    Lang, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    code::Code,
    empty::{Empty, EmptyKind},
    entry::{Entry, Shape},
    stack::{Fill, Stack},
    text::Text,
    time_text::{Clock, TimeText},
    toggle::Toggle,
    unit,
};
use gpui::{AnyElement, AppContext, Context, IntoElement, ParentElement, PathPromptOptions, SharedString, Styled, Task, div};

use super::{FreshSettings, body::{flush, headed}, pages, plugins::views::say, try_update::TryUpdate};
use crate::{
    Word,
    developer::{Clash, Developer, Developing, Loaded, Local, NoPackage},
    pages::DEVELOPER,
    spec::said,
};

type Said = (&'static str, &'static str);

const HINT: Said = ("打开后可以加载这台电脑上的插件文件夹。只加载你信任的", "Load plugins from folders on this computer. Only load ones you trust");
const LOCAL: Said = ("开发中的插件", "Plugins in development");
pub(super) const LOAD: Said = ("加载文件夹", "Load a folder");
const PICK: Said = ("加载", "Load");
const NONE: Said = ("还没有加载插件", "No plugins loaded yet");
const NONE_HINT: Said = ("选打包好的插件文件夹，或装着好几个插件的上一层文件夹", "Pick a built plugin folder, or a folder that holds several");
const RELOAD: Said = ("重新加载", "Reload");
const REMOVE: Said = ("移除", "Remove");
const REMOVE_SURE: Said = ("确认移除", "Remove it");
const REMOVE_MORE: Said = ("不再加载它，源码和插件数据都留着", "Stops loading it. Its source and data stay");
const WHY: Said = ("看原因", "Show why");
const FOLD: Said = ("收起原因", "Hide why");
const FAILED: Said = ("最近一次没换上，现在用的是上一份", "The last build was not loaded. The previous one is running");
const CLASHES: Said = ("和已装的同名", "Already installed");
const REPLACE: Said = ("换成这一份", "Replace");
const LEAVE: Said = ("不换", "Keep");
const TERMINAL: Said = ("边改边看", "Live reload");
const TERMINAL_HINT: Said = ("在终端里运行，保存源码就重新编译并换上。先把中间那段换成你的插件源码文件夹", "Run this in a terminal. Saving the source rebuilds and reloads it. Put your plugin's source folder in the middle");
const YOURS: Said = ("你的插件文件夹", "your-plugin-folder");
const IN_SAFE: Said = ("安全模式下不能加载，先正常打开浮屿", "Not available in safe mode. Open Fuyu normally first");
const SOURCE: Said = ("这是源码文件夹，还没打包。用下面的命令会自动编译并加载", "This folder holds source that is not built yet. The command below builds and loads it");
const MISSING: Said = ("这个文件夹里没有打包好的插件", "There is no built plugin in this folder");
const TOO_MANY: Said = ("里面的插件太多，一次最多 64 个", "Too many plugins inside. Up to 64 at once");

#[derive(Default)]
pub(super) struct Workshop {
    is_busy: bool,
    note: Option<(SharedString, Tone)>,
    open: Option<String>,
    picking: Option<Task<()>>,
}

fn short(folder: &str) -> String {
    let parts: Vec<&str> = folder.split(['/', '\\']).filter(|part| !part.is_empty()).collect();
    match parts.as_slice() {
        [.., above, last] if parts.len() > 2 => format!("…/{above}/{last}"),
        _ => folder.to_owned(),
    }
}

fn refused(why: NoPackage, lang: Lang) -> (SharedString, Tone) {
    let words = match why {
        NoPackage::Source => SOURCE,
        NoPackage::Missing => MISSING,
        NoPackage::TooMany => TOO_MANY,
    };
    (say(lang, words), Tone::Warn)
}

fn told(loaded: &Loaded, lang: Lang) -> Option<(SharedString, Tone)> {
    if let Some((name, why)) = loaded.failed.first() {
        let more = loaded.failed.len() - 1;
        let line = match (lang, more) {
            (Lang::Zh, 0) => format!("{name} 没加载上：{why}"),
            (Lang::Zh, _) => format!("{name} 和另外 {more} 个没加载上：{why}"),
            (Lang::En, 0) => format!("{name} was not loaded: {why}"),
            (Lang::En, _) => format!("{name} and {more} more were not loaded: {why}"),
        };
        return Some((line.into(), Tone::Danger));
    }
    let line = match (loaded.done.as_slice(), lang) {
        ([], _) => return None,
        ([one], Lang::Zh) => format!("加载好了：{}", said(one, lang)),
        ([one], Lang::En) => format!("Loaded {}", said(one, lang)),
        (all, Lang::Zh) => format!("加载好了 {} 个插件", all.len()),
        (all, Lang::En) => format!("Loaded {} plugins", all.len()),
    };
    Some((line.into(), Tone::Good))
}

impl FreshSettings {
    fn work_on_plugins<T: Send + 'static, F: Future<Output = T> + Send + 'static>(
        &mut self,
        work: impl FnOnce(Developer) -> F,
        done: impl FnOnce(&mut Self, T, Lang) + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(developer) = self.source.developer().filter(|_| !self.workshop.is_busy) else { return };
        self.workshop.is_busy = true;
        self.workshop.note = None;
        cx.notify();
        let working = cx.background_spawn(work(developer));
        cx.spawn(async move |this, cx| {
            let result = working.await;
            let read = this.try_update(cx, |this, cx| {
                done(this, result, Theme::of(cx).lang);
                this.read(cx)
            });
            if let Some(read) = read {
                read.await;
            }
            this.try_update(cx, |this, cx| {
                this.workshop.is_busy = false;
                cx.notify();
            });
        }).detach();
    }

    fn plainly(&mut self, result: Result<(), String>) {
        self.workshop.note = result.err().map(|why| (why.into(), Tone::Danger));
    }

    fn set_developing(&mut self, on: bool, cx: &mut Context<Self>) {
        self.work_on_plugins(async move |developer| developer.set_on(on).await, |this, result, _| this.plainly(result), cx);
    }

    fn load_folder(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.work_on_plugins(async move |developer| developer.load(folder).await, |this, result, lang| {
            this.workshop.note = match result {
                Ok(loaded) => told(&loaded, lang),
                Err(why) => Some(refused(why, lang)),
            };
        }, cx);
    }

    pub(super) fn pick_plugin_folder(&mut self, cx: &mut Context<Self>) {
        if self.workshop.is_busy {
            return;
        }
        let prompt = Some(say(Theme::of(cx).lang, PICK));
        let chosen = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt });
        self.workshop.picking = Some(cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else { return };
            let Some(folder) = paths.into_iter().next() else { return };
            this.try_update(cx, |this, cx| this.load_folder(folder, cx));
        }));
    }

    fn plugin_deed(&self, id: &'static str, words: Said, name: &SharedString, lang: Lang) -> Button {
        let label = say(lang, words);
        Button::new(id, label.clone()).size(Size::S).name(format!("{label} · {name}")).disabled(self.workshop.is_busy)
    }

    fn local_row(&self, local: &Local, is_on: bool, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let title = said(&local.title, lang);
        let is_open = self.workshop.open.as_ref() == Some(&local.id);
        let folder = short(&local.folder);
        let note = if local.failure.is_some() { say(lang, FAILED) } else { folder.into() };
        let icon = self.known.facts.card(&local.id).and_then(|card| card.icon.clone()).unwrap_or_else(|| "puzzle".into());
        let (this, id) = (cx.weak_entity(), local.id.clone());
        let mut entry = Entry::new(SharedString::from(local.id.clone()), title.clone())
            .shape(Shape::Row)
            .icon(icon)
            .note(note)
            .on_press(move |window, cx| {
                this.try_update(cx, |this, cx| this.enter(pages::plugin_page(&id).into(), window, cx));
            });
        if !local.is_on {
            entry = entry.badge(Word::StateOff.shared(lang), Tone::Dim);
        }
        if local.failure.is_some() {
            let (this, id) = (cx.weak_entity(), local.id.clone());
            let words = if is_open { FOLD } else { WHY };
            entry = entry.after(self.plugin_deed("why", words, &title, lang).tone(Tone::Danger).expanded(is_open).on_press(move |_, cx| {
                this.try_update(cx, |this, cx| {
                    this.workshop.open = (!is_open).then(|| id.clone());
                    cx.notify();
                });
            }));
        }
        if is_on {
            let (this, shown) = (cx.weak_entity(), local.clone());
            if let Some(at) = local.loaded_at {
                entry = entry.after(TimeText::new("at", Clock::Ago(at)).size(Size::S).paint(Tone::Dim));
            }
            entry = entry.after(self.plugin_deed("reload", RELOAD, &title, lang).on_press(move |_, cx| {
                    let shown = shown.clone();
                    this.try_update(cx, |this, cx| {
                        this.work_on_plugins(async move |developer| developer.reload(&shown).await, |this, result, _| this.plainly(result), cx);
                    });
                }));
        }
        let (this, shown) = (cx.weak_entity(), local.clone());
        let remove = self.plugin_deed("remove", REMOVE, &title, lang).confirm(say(lang, REMOVE_SURE)).explain(say(lang, REMOVE_MORE)).on_press(move |_, cx| {
            let shown = shown.clone();
            this.try_update(cx, |this, cx| {
                this.work_on_plugins(async move |developer| developer.remove(&shown).await, |this, result, _| this.plainly(result), cx);
            });
        });
        let why = local.failure.clone().filter(|_| is_open)
            .map(|why| div().w_full().px(theme.space(Size::M)).pb(theme.space(Size::S)).child(Code::new("said", why).lines(12)));
        Stack::new(SharedString::from(format!("local-{}", local.id))).tip(local.folder.clone())
            .child(entry.after(remove)).children(why).into_any_element()
    }

    fn clash_row(&self, clash: &Clash, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let title = said(&clash.title, lang);
        let folder = short(&clash.folder.to_string_lossy());
        let note = match lang {
            Lang::Zh => format!("已装 {}，这份是 {} · {folder}", clash.was.version, clash.version),
            Lang::En => format!("Installed {}, this one is {} · {folder}", clash.was.version, clash.version),
        };
        let (this, shown) = (cx.weak_entity(), clash.clone());
        let replace = self.plugin_deed("replace", REPLACE, &title, lang).style(ButtonStyle::Primary).on_press(move |_, cx| {
            let shown = shown.clone();
            this.try_update(cx, |this, cx| {
                this.work_on_plugins(async move |developer| developer.replace(&shown).await, |this, result, _| this.plainly(result), cx);
            });
        });
        let (this, shown) = (cx.weak_entity(), clash.clone());
        let leave = self.plugin_deed("leave", LEAVE, &title, lang).on_press(move |_, cx| {
            this.try_update(cx, |this, cx| {
                if let Some(developer) = this.source.developer() {
                    developer.leave(&shown);
                }
                this.reload(cx);
            });
        });
        Entry::new(SharedString::from(format!("clash-{}", clash.id)), title).shape(Shape::Row).icon("puzzle").note(note)
            .after(leave).after(replace).into_any_element()
    }

    fn loaded_plugins(&self, now: &Developing, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let in_safe = self.known.facts.trouble.safe.is_some();
        let this = cx.weak_entity();
        let load = Button::new("load", say(lang, LOAD)).icon("folder").busy(self.workshop.is_busy).disabled(in_safe)
            .on_press(move |_, cx| {
                this.try_update(cx, |this, cx| this.pick_plugin_folder(cx));
            });
        let head = div().w_full().px(unit(12.0)).pt(theme.space(Size::S)).flex().flex_wrap().items_center().gap(theme.space(Size::M))
            .child(div().flex_1().min_w(unit(180.0)).child(Text::plain("hint", say(lang, if in_safe { IN_SAFE } else { NONE_HINT })).size(Size::S).paint(Tone::Dim)))
            .child(load);
        let note = self.workshop.note.clone().map(|(line, tone)| div().w_full().px(unit(12.0)).child(Text::plain("note", line).size(Size::S).paint(tone).lines(4).selectable(true)));
        let mut rows: Vec<AnyElement> = now.local.iter().map(|local| self.local_row(local, now.is_on && !in_safe, theme, cx)).collect();
        if rows.is_empty() {
            rows.push(Empty::new("none", EmptyKind::Nothing, say(lang, NONE)).icon("puzzle").into_any_element());
        }
        let card = Stack::new("local").fill(Fill::Card).padded(Size::M).gap(Size::S)
            .children(now.is_on.then_some(head)).children(note).children(rows);
        headed(say(lang, LOCAL), card, theme)
    }

    pub(super) fn developer_page(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let now = &self.known.facts.developing;
        let this = cx.weak_entity();
        let toggle = Toggle::new("developer-mode", Word::DeveloperMode.shared(lang), now.is_on)
            .hint(say(lang, HINT))
            .disabled(self.workshop.is_busy || !self.known.facts.trouble.is_running)
            .on_change(move |on, _, cx| {
                this.try_update(cx, |this, cx| this.set_developing(on, cx));
            });
        let clashes = (now.is_on && !now.clashes.is_empty()).then(|| {
            let rows = now.clashes.iter().map(|clash| self.clash_row(clash, theme, cx));
            headed(say(lang, CLASHES), Stack::new("clashes").fill(Fill::Card).padded(Size::M).gap(Size::S).children(rows), theme)
        });
        let shows_local = now.is_on || !now.local.is_empty();
        let trouble = self.workshop.note.clone().filter(|_| !shows_local)
            .map(|(line, tone)| Text::plain("trouble", line).size(Size::S).paint(tone).lines(4));
        let terminal = now.is_on.then(|| {
            let [before, after] = &now.command;
            let yours = say(lang, YOURS);
            let card = Stack::new("terminal").fill(Fill::Card).padded(Size::L).gap(Size::M)
                .child(Text::plain("hint", say(lang, TERMINAL_HINT)).size(Size::S).paint(Tone::Dim))
                .child(Code::new("command", format!("{before}\"{yours}\"{after}")).language("bash"));
            headed(say(lang, TERMINAL), card, theme)
        });
        div().w_full().flex().flex_col().gap(theme.space(Size::L))
            .child(Stack::new("mode").fill(Fill::Card).padded(Size::L).gap(Size::S).child(flush(toggle)).children(trouble))
            .children(clashes)
            .children(shows_local.then(|| self.loaded_plugins(now, theme, cx)))
            .children(terminal)
            .into_any_element()
    }

    pub(super) fn load_button(&self, lang: Lang, cx: &Context<Self>) -> Option<Button> {
        let facts = &self.known.facts;
        let this = cx.weak_entity();
        (facts.developing.is_on && facts.trouble.safe.is_none()).then(|| {
            Button::new("load-folder", say(lang, LOAD)).icon("folder").on_press(move |window, cx| {
                this.try_update(cx, |this, cx| {
                    this.enter(DEVELOPER.into(), window, cx);
                    this.pick_plugin_folder(cx);
                });
            })
        })
    }
}

#[cfg(test)]
mod tests;
