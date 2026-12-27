use std::{collections::BTreeMap, path::PathBuf};

use app_kernel::Preferences;
use app_kit::{
    Ground, Lang, Size, Theme, Tone,
    button::{Button, ButtonStyle},
    stack::{Fill, Stack},
    text::Text,
    unit,
};
use app_shell_core::{
    arbiter::notices::Notices,
    settings::{IslandSettings, Language, LookSettings},
    tray::TraySettings,
    wing::WingSettings,
};
use gpui::{AnyElement, AppContext, Context, IntoElement, ParentElement, PathPromptOptions, SharedString, Styled, div};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

use super::{FreshSettings, GROUND, body::headed, undo::UndoOf};
use crate::{MacSettings, Word};

const LARGEST: u64 = 4 << 20;
const FORMAT: u32 = 1;
const FILE: &str = "fuyu-settings.json";

type Parts = BTreeMap<String, Value>;
type Check = fn(&Value) -> bool;

fn reads<T: DeserializeOwned>(value: &Value) -> bool {
    T::deserialize(value).is_ok()
}

const PARTS: [(&str, Word, Check); 8] = [
    ("island", Word::CarryIsland, reads::<IslandSettings>),
    ("look", Word::TabLook, reads::<LookSettings>),
    ("language", Word::CarryLanguage, reads::<Language>),
    ("notices", Word::TabNotices, reads::<Notices>),
    ("tray", if cfg!(target_os = "macos") { Word::TabMenuBar } else { Word::TabTray }, reads::<TraySettings>),
    ("wings", Word::TabWings, reads::<WingSettings>),
    ("mac", Word::CarryMac, reads::<MacSettings>),
    (GROUND, Word::CarryGround, reads::<String>),
];

#[derive(Serialize, Deserialize)]
struct Sheet {
    fuyu_settings: u32,
    version: String,
    parts: Parts,
}

#[derive(Default)]
pub(super) struct Carry {
    pending: Option<Sheet>,
    before: Option<Vec<(String, Option<Value>)>>,
    said: Option<(Word, Tone)>,
}

impl Carry {
    pub(super) const fn has_undo(&self) -> bool {
        self.before.is_some()
    }
}

fn collect(kept: &Preferences) -> Sheet {
    let parts = PARTS.iter().filter_map(|(part, ..)| Some(((*part).to_owned(), kept.get::<Value>(part).ok().flatten()?))).collect();
    Sheet { fuyu_settings: FORMAT, version: env!("CARGO_PKG_VERSION").to_owned(), parts }
}

fn load(path: &PathBuf) -> Result<Sheet, Word> {
    let size = std::fs::metadata(path).map_err(|_| Word::CarryNotRead)?.len();
    if size > LARGEST {
        return Err(Word::CarryNotOurs);
    }
    let bytes = std::fs::read(path).map_err(|_| Word::CarryNotRead)?;
    let mut sheet: Sheet = serde_json::from_slice(&bytes).map_err(|_| Word::CarryNotOurs)?;
    if sheet.fuyu_settings > FORMAT {
        return Err(Word::CarryNewer);
    }
    sheet.parts.retain(|part, value| PARTS.iter().any(|(known, _, check)| known == part && check(value)));
    if sheet.parts.is_empty() { Err(Word::CarryNothing) } else { Ok(sheet) }
}

fn put(kept: &Preferences, parts: Vec<(String, Option<Value>)>) -> Result<Vec<(String, Option<Value>)>, String> {
    kept.edit(|now| {
        Ok(parts.into_iter().map(|(part, value)| {
            let before = match value {
                Some(value) => now.insert(part.clone(), value),
                None => now.remove(&part),
            };
            (part, before)
        }).collect())
    })
}

impl FreshSettings {
    fn say_carry(&mut self, word: Word, tone: Tone, cx: &mut Context<Self>) {
        self.carry.said = Some((word, tone));
        cx.notify();
    }

    fn carry_out(&mut self, cx: &mut Context<Self>) {
        let folder = std::env::home_dir().unwrap_or_default();
        let chosen = cx.prompt_for_new_path(&folder, Some(FILE));
        let kept = self.kept.clone();
        self.asking = cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = chosen.await else { return };
            let done = cx.background_spawn(async move {
                let bytes = serde_json::to_vec_pretty(&collect(&kept)).map_err(|error| error.to_string())?;
                std::fs::write(path, bytes).map_err(|error| error.to_string())
            }).await;
            let _ = this.update(cx, |this, cx| match done {
                Ok(()) => this.say_carry(Word::CarryWritten, Tone::Good, cx),
                Err(why) => this.say_problem(Word::NotSaved, &why, cx),
            });
        });
    }

    fn carry_in(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
        self.asking = cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let read = cx.background_spawn(async move { load(&path) }).await;
            let _ = this.update(cx, |this, cx| this.offer(read, cx));
        });
    }

    fn offer(&mut self, read: Result<Sheet, Word>, cx: &mut Context<Self>) {
        match read {
            Ok(sheet) => {
                self.carry.said = None;
                self.carry.pending = Some(sheet);
                self.scroll.scroll_to_bottom();
            }
            Err(why) => self.say_carry(why, Tone::Warn, cx),
        }
        cx.notify();
    }

    fn apply_carried(&mut self, cx: &mut Context<Self>) {
        if let Some(sheet) = self.carry.pending.take() {
            self.swap_parts(sheet.parts.into_iter().map(|(part, value)| (part, Some(value))).collect(), false, cx);
        }
    }

    pub fn capture_carry(&mut self, path: &PathBuf, is_applied: bool, cx: &mut Context<Self>) {
        self.offer(load(path), cx);
        if is_applied {
            self.apply_carried(cx);
        }
    }

    fn swap_parts(&mut self, parts: Vec<(String, Option<Value>)>, is_undo: bool, cx: &mut Context<Self>) {
        let kept = self.kept.clone();
        self.changes += 1;
        self.carry.pending = None;
        self.carry.before = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let done = cx.background_spawn(async move { put(&kept, parts) }).await;
            let _ = this.update(cx, |this, cx| {
                match done {
                    Ok(before) => {
                        this.carry.before = (!is_undo).then_some(before);
                        this.can_undo(UndoOf::Carry);
                        this.say_carry(if is_undo { Word::CarryUndone } else { Word::CarryApplied }, Tone::Good, cx);
                    }
                    Err(why) => this.say_problem(Word::NotSaved, &why, cx),
                }
                this.ground = this.kept.get::<String>(GROUND).ok().flatten().and_then(|id| Ground::find(&id)).unwrap_or_default();
                this.reload(cx);
            });
        }).detach();
    }

    fn carry_pending(&self, sheet: &Sheet, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let names = PARTS.iter().filter(|(part, ..)| sheet.parts.contains_key(*part)).map(|(_, word, _)| word.text(lang)).collect::<Vec<_>>();
        let names = names.join(if lang == Lang::Zh { "、" } else { ", " });
        let words = Word::CarryAsk.text(lang).replace("{from}", &sheet.version).replace("{parts}", &names);
        let (yes, no) = (cx.weak_entity(), cx.weak_entity());
        let apply = Button::new("apply", Word::CarryApply.shared(lang)).style(ButtonStyle::Primary).on_press(move |_, cx| {
            let _ = yes.update(cx, |this, cx| this.apply_carried(cx));
        });
        let cancel = Button::new("cancel", Word::CarryCancel.shared(lang)).style(ButtonStyle::Ghost).on_press(move |_, cx| {
            let _ = no.update(cx, |this, cx| {
                this.carry.pending = None;
                cx.notify();
            });
        });
        Stack::new("pending").fill(Fill::Sunken).padded(Size::L).gap(Size::M)
            .child(Text::plain("ask", words).lines(6))
            .child(div().flex().flex_wrap().gap(theme.space(Size::S)).child(apply).child(cancel))
            .into_any_element()
    }

    pub(super) fn carry_card(&self, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let (out, load, back) = (cx.weak_entity(), cx.weak_entity(), cx.weak_entity());
        let export = Button::new("export", Word::CarryOut.shared(lang)).icon("upload").on_press(move |_, cx| {
            let _ = out.update(cx, |this, cx| this.carry_out(cx));
        });
        let import = Button::new("import", Word::CarryIn.shared(lang)).icon("download").on_press(move |_, cx| {
            let _ = load.update(cx, |this, cx| this.carry_in(cx));
        });
        let undo = self.carry.before.is_some().then(|| Button::undo("undo-carry", Word::UndoSetting.shared(lang), self.undo_keys(UndoOf::Carry, cx)).on_press(move |_, cx| {
            let _ = back.update(cx, |this, cx| {
                if let Some(before) = this.carry.before.take() {
                    this.swap_parts(before, true, cx);
                }
            });
        }));
        let said = self.carry.said.map(|(word, tone)| {
            div().w_full().flex().items_center().gap(theme.space(Size::M))
                .child(div().flex_1().min_w_0().child(Text::plain("said", word.shared(lang)).size(Size::S).paint(tone)))
                .children(undo)
        });
        let head = div().w_full().flex().flex_wrap().items_center().gap(theme.space(Size::L))
            .child(div().flex_1().min_w(unit(220.0)).child(Text::plain("help", Word::CarryHelp.shared(lang)).size(Size::S).paint(Tone::Dim)))
            .child(div().flex_none().flex().gap(theme.space(Size::S)).child(export).child(import));
        let card = Stack::new("carry").fill(Fill::Card).padded(Size::L).gap(Size::M).child(head)
            .children(self.carry.pending.as_ref().map(|sheet| self.carry_pending(sheet, theme, cx)))
            .children(said);
        headed(SharedString::from(Word::CarryTitle.text(lang)), card, theme)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_file_only_brings_parts_that_can_be_read_and_the_old_ones_come_back() {
        let folder = tempfile::tempdir().unwrap();
        let kept = Preferences::open(folder.path().join("settings.json")).0;
        kept.set("look", &json!({"font_scale": 1.1})).unwrap();
        let path = folder.path().join("carried.json");
        let sheet = json!({"fuyu_settings": 1, "version": "1.0.0", "parts": {"look": {"font_scale": 0.9}, "island": 7, "secret": "x"}});
        std::fs::write(&path, sheet.to_string()).unwrap();
        let loaded = load(&path).unwrap_or_else(|_| panic!("the file is ours"));
        assert_eq!(loaded.parts.keys().collect::<Vec<_>>(), ["look"]);
        let before = put(&kept, loaded.parts.into_iter().map(|(part, value)| (part, Some(value))).collect()).unwrap();
        assert_eq!(kept.get::<Value>("look").unwrap().unwrap()["font_scale"], 0.9);
        put(&kept, before).unwrap();
        assert_eq!(kept.get::<Value>("look").unwrap().unwrap()["font_scale"], 1.1);
    }

    #[test]
    fn a_file_from_elsewhere_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("other.json");
        for (text, why) in [("{}", Word::CarryNotOurs), (r#"{"fuyu_settings":9,"version":"9","parts":{}}"#, Word::CarryNewer), (r#"{"fuyu_settings":1,"version":"1","parts":{}}"#, Word::CarryNothing)] {
            std::fs::write(&path, text).unwrap();
            assert_eq!(load(&path).err(), Some(why));
        }
    }
}
