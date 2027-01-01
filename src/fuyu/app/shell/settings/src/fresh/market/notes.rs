use app_kit::{Amount, Lang, Size, Tone, progress::Progress, stack::Stack, text::Text};
use gpui::{AnyElement, IntoElement, ParentElement, SharedString};

use crate::{Word, fresh::{FreshSettings, plugins::views::say}, shop::{Going, Good, Hitch, Moved}, spec::said};

pub(super) const fn moved_to(moved: Moved) -> Word {
    match moved {
        Moved::Repository => Word::MovedRepository,
        Moved::Signer => Word::MovedSigner,
    }
}

pub(super) fn hitch_text(hitch: &Hitch, lang: Lang) -> SharedString {
    if let Hitch::Before(title, why) = hitch {
        let (title, why) = (said(title, lang), hitch_text(why, lang));
        return match lang {
            Lang::Zh => format!("要先装「{title}」，它没装上：{why}"),
            Lang::En => format!("{title} has to be there first and was not installed: {why}"),
        }.into();
    }
    let (word, detail) = match hitch {
        Hitch::Offline => (Word::HitchOffline, None),
        Hitch::NotTrusted => (Word::HitchNotTrusted, None),
        Hitch::Behind => (Word::HitchBehind, None),
        Hitch::TooOld => (Word::HitchTooOld, None),
        Hitch::Damaged => (Word::HitchDamaged, None),
        Hitch::Moved(moved) => (moved_to(*moved), None),
        Hitch::Withdrawn(why) => (Word::StateRevoked, Some(why)),
        Hitch::Before(..) => (Word::NotDone, None),
        Hitch::Other(why) => (Word::NotDone, Some(why)),
    };
    detail.map_or_else(|| word.shared(lang), |detail| format!("{}: {detail}", word.text(lang)).into())
}

pub(super) fn hitch(item: &Hitch, lang: Lang) -> AnyElement {
    Text::plain("hitch", hitch_text(item, lang)).size(Size::S).paint(Tone::Warn).lines(3).into_any_element()
}

pub(super) const fn is_barred(good: &Good) -> bool {
    matches!(good.hitch, Some(Hitch::NotTrusted | Hitch::Damaged | Hitch::Withdrawn(_)))
}

fn on_its_way(good: &Good, lang: Lang) -> Option<AnyElement> {
    let (word, part) = match good.going? {
        Going::Waiting => (Word::GoingWaiting, None),
        Going::Downloading(part) => (Word::GoingDownloading, Some(part)),
        Going::Installing => (Word::GoingInstalling, None),
    };
    let word = word.shared(lang);
    Some(match part {
        Some(part) => Stack::new("going").gap(Size::Xs)
            .child(Text::plain("part", format!("{word} {:.0}%", part * 100.0)).size(Size::S).paint(Tone::Info))
            .child(Progress::new("progress", word, Amount::Value(part)).size(Size::S)).into_any_element(),
        None => Text::plain("going", word).size(Size::S).paint(Tone::Info).into_any_element(),
    })
}

pub(in crate::fresh) fn measured(mb: Option<u32>, known: Word, unknown: Word, lang: Lang) -> SharedString {
    mb.map_or_else(|| unknown.shared(lang), |mb| known.text(lang).replace("{}", &mb.to_string()).into())
}

pub(in crate::fresh) fn web_note(mb: Option<u32>, lang: Lang) -> AnyElement {
    page_note("web-window", measured(mb, Word::WebWindowMeasured, Word::WebWindow, lang))
}

pub(in crate::fresh) fn native_note(mb: Option<u32>, lang: Lang) -> AnyElement {
    page_note("native-page", measured(mb, Word::NativePageWindowMeasured, Word::NativePageWindow, lang))
}

fn page_note(id: &'static str, words: SharedString) -> AnyElement {
    Text::plain(id, words).size(Size::S).paint(Tone::Dim).lines(3).into_any_element()
}

impl FreshSettings {
    pub(in crate::fresh) fn good_notices(good: &Good, lang: Lang) -> Vec<AnyElement> {
        let runtime = (!app_kernel::supports_runtime(good.runtime)).then(|| {
            Text::plain("runtime", say(lang, ("此系统不支持 Node 插件", "Node plugins are unavailable on this system")))
                .size(Size::S)
                .paint(Tone::Warn)
                .lines(3)
                .into_any_element()
        });
        let barred = is_barred(good).then(|| Text::plain("barred", Word::ShopBarred.shared(lang)).size(Size::S).paint(Tone::Warn).into_any_element());
        runtime
            .into_iter()
            .chain(on_its_way(good, lang))
            .chain(super::company::bundle_line(good, lang))
            .chain(super::company::still_missing(good, lang).map(|words| Text::plain("missing", words).size(Size::S).paint(Tone::Warn).lines(2).into_any_element()))
            .chain(good.moved.map(|moved| hitch(&Hitch::Moved(moved), lang)))
            .chain(barred)
            .chain(good.web_window.map(|window| web_note(window.mb, lang)))
            .chain(good.native_page.map(|page| native_note(page.mb, lang)))
            .chain(good.hitch.as_ref().filter(|_| good.moved.is_none()).map(|why| hitch(why, lang)))
            .collect()
    }

    pub(super) fn good_notices_for(&self, good: &Good, lang: Lang) -> Vec<AnyElement> {
        let mut notices = Self::good_notices(good, lang);
        if good.runtime == fuyu_api::PluginRuntime::Node
            && app_kernel::supports_runtime(good.runtime)
            && self.node_unsupported()
        {
            notices.insert(
                0,
                Text::plain("runtime", say(lang, ("此系统不支持 Node 插件", "Node plugins are unavailable on this system")))
                    .size(Size::S)
                    .paint(Tone::Warn)
                    .lines(3)
                    .into_any_element(),
            );
        } else if good.installed.is_some() && !good.can_update && self.is_node_missing_for(&good.id) {
            notices.insert(
                0,
                Text::plain("node-missing", Word::NodeUnavailable.shared(lang))
                    .size(Size::S)
                    .paint(Tone::Warn)
                    .lines(3)
                    .into_any_element(),
            );
        }
        notices
    }
}
