use app_kit::{
    Lang, Size, Tone,
    button::{Button, ButtonStyle},
    stack::{Fill, Stack},
    text::Text,
};
use gpui::{AnyElement, AppContext, Context, IntoElement, ParentElement, SharedString, Styled, div};

use super::{FreshSettings, plugins::views::say, toolbar::MEGABYTE};
use crate::{NodeFailure, PageFiles};

#[derive(Default)]
pub(super) struct PagePanel {
    files: Option<PageFiles>,
    busy: bool,
    failure: Option<NodeFailure>,
    read_seq: u64,
}

fn kept_by(files: &PageFiles, lang: Lang) -> Option<SharedString> {
    if files.is_downloading {
        return Some(say(lang, ("正在下载原生页面程序，等下完或取消后再删", "The native page program is downloading. Wait for it to finish or cancel it before removing this")));
    }
    if files.is_running && files.users > 0 {
        return Some(match (lang, files.users) {
            (Lang::Zh, n) => format!("有插件的页面正开着，且 {n} 个插件在用。先关掉页面，再关掉它们的「用原生页面」或停用它们，才能删").into(),
            (_, 1) => "A plugin's page is open and 1 plugin uses it. Close the page and turn off its native page or the plugin before removing this".into(),
            (_, n) => format!("A plugin's page is open and {n} plugins use it. Close the page and turn off their native page or the plugins before removing this").into(),
        });
    }
    if files.is_running {
        return Some(say(lang, ("有插件的页面正开着，关掉才能删", "A plugin's page is open. Close it before removing this")));
    }
    (files.users > 0).then(|| match (lang, files.users) {
        (Lang::Zh, n) => format!("{n} 个插件在用。关掉它们的「用原生页面」或停用它们，才能删").into(),
        (_, 1) => "Used by 1 plugin. Turn off its native page or the plugin before removing this".into(),
        (_, n) => format!("Used by {n} plugins. Turn off their native page or the plugins before removing this").into(),
    })
}

fn why_not(why: NodeFailure, lang: Lang) -> SharedString {
    say(lang, match why {
        NodeFailure::Busy => ("正在用着，没有删", "It is in use and was not removed"),
        _ => ("没删掉，稍后再试", "It was not removed. Try again later"),
    })
}

impl FreshSettings {
    pub(super) fn clear_page_failure(&mut self) {
        self.page.failure = None;
    }

    pub fn refresh_page_files(&mut self, cx: &mut Context<Self>) {
        if self.options {
            self.read_page_files(cx);
        }
    }

    pub(super) fn read_page_files(&mut self, cx: &mut Context<Self>) {
        let Some(program) = self.source.page_program() else { return };
        self.page.read_seq += 1;
        let seq = self.page.read_seq;
        cx.spawn(async move |this, cx| {
            let files = cx.background_spawn(async move { program.files().await }).await;
            let _ = this.update(cx, |this, cx| {
                if this.page.read_seq != seq {
                    return;
                }
                this.page.files = files.ok().filter(|files| files.bytes > 0);
                cx.notify();
            });
        }).detach();
    }

    fn remove_page_files(&mut self, cx: &mut Context<Self>) {
        let Some(program) = self.source.page_program().filter(|_| !self.page.busy) else { return };
        self.page.busy = true;
        self.page.failure = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let removed = cx.background_spawn(async move { program.remove().await }).await;
            let failed = removed.err();
            if this.update(cx, |this, cx| {
                this.page.busy = false;
                this.page.failure = failed;
                this.read_page_files(cx);
                cx.notify();
            }).is_err() && let Some(why) = failed {
                log::warn!("settings: failed to remove native page program after window closed: {why:?}");
            }
        }).detach();
    }

    pub(super) fn page_card(&self, lang: Lang, cx: &Context<Self>) -> Option<AnyElement> {
        let files = self.page.files.as_ref();
        if files.is_none() && self.page.failure.is_none() {
            return None;
        }
        let kept = files.and_then(|files| kept_by(files, lang));
        let size_line = files.map(|files| {
            let size = files.bytes as f64 / MEGABYTE;
            let version = files.version.as_deref().map(|version| format!("{version} · ")).unwrap_or_default();
            Text::plain("page-size", format!("{version}{size:.1} MB")).size(Size::S).paint(Tone::Dim)
        });
        let this = cx.weak_entity();
        let remove = div().flex().child(
            Button::new("page-remove", say(lang, ("删除", "Remove")))
                .style(ButtonStyle::Ghost)
                .size(Size::S)
                .confirm(say(lang, ("再点一次删除", "Press again to remove")))
                .busy(self.page.busy)
                .disabled(kept.is_some())
                .on_press(move |_, cx| {
                    let _ = this.update(cx, |this, cx| this.remove_page_files(cx));
                }),
        );
        let help = say(lang, ("画插件原生页面的小程序。删掉后，再打开这种页面时会重新下载", "Draws the native pages of plugins. After removing it, opening such a page downloads it again"));
        Some(
            Stack::new("page-program")
                .fill(Fill::Card)
                .padded(Size::L)
                .gap(Size::M)
                .child(Text::plain("page-title", say(lang, ("原生页面程序", "Native page program"))).bold(true))
                .children(size_line)
                .child(Text::plain("page-help", help).size(Size::Xs).paint(Tone::Dim).lines(3))
                .children(kept.map(|why| Text::plain("page-kept", why).size(Size::Xs).paint(Tone::Dim).lines(3)))
                .children(self.page.failure.map(|why| Text::plain("page-failure", why_not(why, lang)).size(Size::Xs).paint(Tone::Warn).lines(2)))
                .child(remove)
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use app_kernel::{Plugin, Preferences};
    use app_kit::{Spec, Theme};
    use gpui::{Role, TestAppContext};

    use super::*;
    use crate::{
        NodeTask, PageProgram, Target,
        fresh::OpenFresh,
        tests::{screen::{nodes, press, press_starting, wait}, source::Told},
    };

    struct StubProgram {
        files: Mutex<PageFiles>,
        remove_error: Mutex<Option<NodeFailure>>,
    }

    impl PageProgram for StubProgram {
        fn lets(&self, _: &Plugin) -> bool { true }
        fn files(&self) -> NodeTask<PageFiles> {
            let files = self.files.lock().unwrap().clone();
            Box::pin(async move { Ok(files) })
        }
        fn remove(&self) -> NodeTask<()> {
            let err = *self.remove_error.lock().unwrap();
            Box::pin(async move { err.map_or(Ok(()), Err) })
        }
    }

    struct WithProgram {
        base: Told,
        program: Arc<StubProgram>,
    }

    impl crate::Source for WithProgram {
        fn facts(&self) -> crate::Facts { self.base.facts() }
        fn fresh_facts(&self) -> crate::FreshFacts { self.base.fresh_facts() }
        fn page_program(&self) -> Option<Arc<dyn PageProgram>> { Some(self.program.clone()) }
        fn island(&self) -> (app_shell_core::settings::IslandSettings, Option<String>) { self.base.island() }
        fn look(&self) -> (app_shell_core::settings::LookSettings, Option<String>) { self.base.look() }
        fn language(&self) -> (app_shell_core::settings::Language, Option<String>) { self.base.language() }
        fn desktop(&self) -> (app_shell_core::desktop::settings::Saved, Option<String>) { self.base.desktop() }
        fn tray(&self) -> (app_shell_core::tray::TraySettings, Option<String>) { self.base.tray() }
        fn tray_cards(&self) -> Vec<crate::Offer> { self.base.tray_cards() }
        fn proxy(&self) -> (crate::Proxy, Option<String>) { self.base.proxy() }
        fn set_island(&self, v: &app_shell_core::settings::IslandSettings) -> Result<Option<std::path::PathBuf>, String> { self.base.set_island(v) }
        fn set_look(&self, v: &app_shell_core::settings::LookSettings) -> Result<Option<std::path::PathBuf>, String> { self.base.set_look(v) }
        fn set_desktop(&self, v: &app_shell_core::desktop::settings::Saved) -> Result<Option<std::path::PathBuf>, String> { self.base.set_desktop(v) }
        fn set_language(&self, v: app_shell_core::settings::Language) -> Result<Option<std::path::PathBuf>, String> { self.base.set_language(v) }
        fn set_tray(&self, v: &app_shell_core::tray::TraySettings) -> Result<Option<std::path::PathBuf>, String> { self.base.set_tray(v) }
        fn set_proxy(&self, v: &crate::Proxy) -> Result<Option<std::path::PathBuf>, String> { self.base.set_proxy(v) }
        fn set_proxy_password(&self, v: Option<&str>) -> Result<(), String> { self.base.set_proxy_password(v) }
        fn set_at_login(&self, v: bool) -> Result<(), String> { self.base.set_at_login(v) }
        fn open_permission(&self, v: &str) -> Result<(), String> { self.base.open_permission(v) }
        fn watch_permissions(&self, v: crate::Tell) -> Option<crate::Watching> { self.base.watch_permissions(v) }
        fn set(&self, p: &str, k: &str, v: Option<serde_json::Value>) -> Result<(), String> { self.base.set(p, k, v) }
        fn choose_deputy(&self, v: Option<&str>) -> Result<(), String> { self.base.choose_deputy(v) }
        fn choose_hooks(&self, a: &str, b: &str) -> Result<(), String> { self.base.choose_hooks(a, b) }
        fn set_key(&self, a: &str, b: &str, c: Option<&str>) -> Result<(), String> { self.base.set_key(a, b, c) }
        fn act(&self, a: &str, b: crate::Act) -> crate::Doing { self.base.act(a, b) }
        fn search(&self, s: crate::Step) -> crate::Searching { self.base.search(s) }
        fn report(&self, t: bool) -> crate::Reporting { self.base.report(t) }
        fn copy_unrecorded(&self, s: &str) -> bool { self.base.copy_unrecorded(s) }
        fn reopen(&self, r: crate::Reopen) -> Result<(), String> { self.base.reopen(r) }
    }

    #[gpui::test]
    fn drawer_refreshes_page_files_on_reload_and_clears_old_failure_when_reopened(cx: &mut TestAppContext) {
        let both = kept_by(&PageFiles { version: None, bytes: 10, users: 2, is_running: true, is_downloading: false }, Lang::En).unwrap();
        assert!(both.contains("2 plugins") && both.contains("Close the page"));
        let downloading = kept_by(&PageFiles { version: None, bytes: 10, users: 0, is_running: false, is_downloading: true }, Lang::En).unwrap();
        assert!(downloading.contains("downloading"));

        let program = Arc::new(StubProgram {
            files: Mutex::new(PageFiles { version: Some("0.1.0".into()), bytes: 2_000_000, users: 0, is_running: false, is_downloading: false }),
            remove_error: Mutex::new(Some(NodeFailure::Busy)),
        });
        let source = Arc::new(WithProgram { base: Told::default(), program: program.clone() });
        let folder = tempfile::tempdir().unwrap();
        let given = OpenFresh { source: source.clone(), kept: Preferences::open(folder.path().join("settings.json")).0, island: None };
        cx.update(|cx| app_kit::install(Theme::new(&Spec { lang: Lang::En, ..Spec::default() }), cx));
        let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(given, window, cx));
        wait(cx);

        view.update_in(cx, |view, window, cx| {
            view.visit(Target::Page(crate::pages::PLUGINS), window, cx);
        });
        wait(cx);
        press_starting(cx, Role::Button, "Plugin settings");
        wait(cx);
        press(cx, Role::Button, "Remove");
        wait(cx);
        press(cx, Role::Button, "Press again to remove");
        wait(cx);
        assert!(nodes(cx).iter().any(|n| n.label() == Some("It is in use and was not removed")));

        *program.files.lock().unwrap() = PageFiles { version: Some("0.1.0".into()), bytes: 2_000_000, users: 1, is_running: true, is_downloading: false };
        view.update_in(cx, |view, _, cx| view.refresh_page_files(cx));
        wait(cx);
        assert!(nodes(cx).iter().any(|n| n.label().is_some_and(|l| l.contains("1 plugin uses it") && l.contains("Close the page"))));

        *program.files.lock().unwrap() = PageFiles { version: None, bytes: 0, users: 0, is_running: false, is_downloading: false };
        *program.remove_error.lock().unwrap() = Some(NodeFailure::Disk);
        view.update_in(cx, |view, _, cx| view.reload(cx));
        wait(cx);
        press(cx, Role::Button, "Remove");
        wait(cx);
        press(cx, Role::Button, "Press again to remove");
        wait(cx);
        assert!(nodes(cx).iter().any(|n| n.label() == Some("It was not removed. Try again later")));
        assert!(nodes(cx).iter().any(|n| n.label() == Some("Remove")));

        press(cx, Role::Button, "Close");
        wait(cx);
        *program.files.lock().unwrap() = PageFiles { version: Some("0.1.0".into()), bytes: 2_000_000, users: 0, is_running: false, is_downloading: false };
        press_starting(cx, Role::Button, "Plugin settings");
        wait(cx);
        assert!(!nodes(cx).iter().any(|n| n.label() == Some("It is in use and was not removed")));

        view.update_in(cx, |view, window, cx| {
            view.options = false;
            view.page.files = None;
            view.go(crate::pages::MARKET.into(), window, cx);
            view.wanted = Some(crate::fresh::market::BY_ITSELF.into());
            view.point_wanted(window, cx);
        });
        wait(cx);
        assert!(view.read_with(cx, |view, _| view.options && view.page.files.is_some()));
    }
}
