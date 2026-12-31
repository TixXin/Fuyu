use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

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
use futures::FutureExt;
use gpui::{AnyElement, AppContext, Context, InteractiveElement, IntoElement, ParentElement, PathPromptOptions, SharedString, Styled, Task, div};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

use super::{FreshSettings, GROUND, body::headed, try_update::TryUpdate, undo::UndoOf};
use crate::{MacSettings, Word};

const LARGEST: u64 = 4 << 20;
const FORMAT: u32 = 1;
const FILE: &str = "fuyu-settings.json";

type Parts = BTreeMap<String, Value>;
type Swap = (String, Option<Value>, Option<Value>);

#[derive(Clone, Copy)]
struct PartSpec {
    name: &'static str,
    word: Word,
    clean: fn(&Value) -> Option<Value>,
    merge: fn(Option<&Value>, &Value) -> Value,
}

fn clean_with<T: DeserializeOwned + Serialize>(value: &Value, tidy: fn(T) -> T) -> Option<Value> {
    let parsed = T::deserialize(value).ok()?;
    serde_json::to_value(tidy(parsed)).ok()
}

fn clean_plain<T: DeserializeOwned + Serialize>(value: &Value) -> Option<Value> {
    clean_with::<T>(value, |parsed| parsed)
}

fn clean_ground(value: &Value) -> Option<Value> {
    let id = value.as_str()?;
    Ground::find(id).map(|ground| Value::String(ground.id().to_owned()))
}

fn merge_direct(_: Option<&Value>, incoming: &Value) -> Value {
    incoming.clone()
}

fn merge_unknown(was: &Value, known: &Value, incoming: &Value) -> Value {
    let (Value::Object(was), Value::Object(known), Value::Object(incoming)) = (was, known, incoming) else {
        return incoming.clone();
    };
    let mut merged = incoming.clone();
    for (key, old_value) in was {
        match (known.get(key), merged.get(key)) {
            (Some(known_value), Some(new_value)) => {
                let value = merge_unknown(old_value, known_value, new_value);
                merged.insert(key.clone(), value);
            }
            (None, None) => {
                merged.insert(key.clone(), old_value.clone());
            }
            _ => {}
        }
    }
    Value::Object(merged)
}

fn merge_with<T: Default + Serialize + DeserializeOwned>(was: Option<&Value>, incoming: &Value) -> Value {
    let Some(was) = was else {
        return incoming.clone();
    };
    let known = T::deserialize(was)
        .ok()
        .and_then(|value| serde_json::to_value(value).ok())
        .or_else(|| serde_json::to_value(T::default()).ok());
    let Some(known) = known else {
        return incoming.clone();
    };
    merge_unknown(was, &known, incoming)
}

const PARTS: [PartSpec; 8] = [
    PartSpec {
        name: "island",
        word: Word::CarryIsland,
        clean: |value| clean_with::<IslandSettings>(value, IslandSettings::cleaned),
        merge: merge_with::<IslandSettings>,
    },
    PartSpec {
        name: "look",
        word: Word::TabLook,
        clean: |value| clean_with::<LookSettings>(value, LookSettings::cleaned),
        merge: merge_with::<LookSettings>,
    },
    PartSpec {
        name: "language",
        word: Word::CarryLanguage,
        clean: clean_plain::<Language>,
        merge: merge_direct,
    },
    PartSpec {
        name: "notices",
        word: Word::TabNotices,
        clean: |value| clean_with::<Notices>(value, Notices::cleaned),
        merge: merge_with::<Notices>,
    },
    PartSpec {
        name: "tray",
        word: if cfg!(target_os = "macos") { Word::TabMenuBar } else { Word::TabTray },
        clean: |value| clean_with::<TraySettings>(value, TraySettings::cleaned),
        merge: merge_with::<TraySettings>,
    },
    PartSpec {
        name: "wings",
        word: Word::TabWings,
        clean: |value| clean_with::<WingSettings>(value, WingSettings::cleaned),
        merge: merge_with::<WingSettings>,
    },
    PartSpec {
        name: "mac",
        word: Word::CarryMac,
        clean: clean_plain::<MacSettings>,
        merge: merge_with::<MacSettings>,
    },
    PartSpec {
        name: GROUND,
        word: Word::CarryGround,
        clean: clean_ground,
        merge: merge_direct,
    },
];

#[derive(Serialize, Deserialize)]
struct Sheet {
    fuyu_settings: u32,
    version: String,
    parts: Parts,
    #[serde(skip)]
    file: String,
}

#[derive(Default)]
pub(super) struct Carry {
    pending: Option<Sheet>,
    offers: u64,
    before: Option<Vec<Swap>>,
    said: Option<(Word, Tone)>,
    is_saving: bool,
    picking: Option<Task<()>>,
}

impl Carry {
    pub(super) const fn has_undo(&self) -> bool {
        self.before.is_some() && !self.is_saving
    }
}

fn default_part(part: &str, is_mac: bool) -> Option<Value> {
    let value = match part {
        "island" => serde_json::to_value(IslandSettings::default()),
        "look" => serde_json::to_value(LookSettings::default()),
        "language" => serde_json::to_value(Language::default()),
        "notices" => serde_json::to_value(Notices::default()),
        "tray" => serde_json::to_value(TraySettings::default()),
        "wings" => serde_json::to_value(WingSettings::default()),
        "mac" if is_mac => serde_json::to_value(MacSettings::for_system(true)),
        GROUND => serde_json::to_value(Ground::default().id()),
        _ => return None,
    };
    value.ok()
}

fn collect_for(kept: &Preferences, is_mac: bool) -> Sheet {
    let parts = PARTS.iter().filter_map(|spec| {
        if spec.name == "mac" && !is_mac {
            return None;
        }
        let value = kept
            .get::<Value>(spec.name)
            .ok()
            .flatten()
            .filter(|value| (spec.clean)(value).is_some())
            .or_else(|| default_part(spec.name, is_mac))?;
        Some((spec.name.to_owned(), value))
    }).collect();
    Sheet { fuyu_settings: FORMAT, version: env!("CARGO_PKG_VERSION").to_owned(), parts, file: String::new() }
}

fn collect(kept: &Preferences) -> Sheet {
    collect_for(kept, cfg!(target_os = "macos"))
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
    let mut cleaned = Parts::new();
    for (part, value) in std::mem::take(&mut sheet.parts) {
        let Some(spec) = PARTS.iter().find(|spec| spec.name == part) else { continue };
        if let Some(mut tidied) = (spec.clean)(&value) {
            only_what_was_said(&mut tidied, &value, default_part(&part, true));
            cleaned.insert(part, tidied);
        }
    }
    sheet.parts = cleaned;
    sheet.file = path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    if sheet.parts.is_empty() { Err(Word::CarryNothing) } else { Ok(sheet) }
}

fn only_what_was_said(tidied: &mut Value, raw: &Value, usual: Option<Value>) {
    let (Value::Object(tidied), Value::Object(raw)) = (tidied, raw) else {
        return;
    };
    tidied.retain(|key, value| raw.contains_key(key) || usual.as_ref().and_then(|usual| usual.get(key)) != Some(value));
}

fn take_back(current: Option<&Value>, was: Option<&Value>, wrote: Option<&Value>) -> Option<Value> {
    if current == wrote {
        return was.cloned();
    }
    let (Some(Value::Object(held)), Some(Value::Object(put))) = (current, wrote) else {
        return current.cloned();
    };
    let old = match was {
        Some(Value::Object(old)) => Some(old),
        None => None,
        Some(_) => return current.cloned(),
    };
    if old == Some(put) {
        return current.cloned();
    }
    let keys = held.keys().chain(put.keys()).chain(old.into_iter().flat_map(|old| old.keys())).collect::<BTreeSet<_>>();
    let back = keys.into_iter().filter_map(|key| {
        let value = take_back(held.get(key), old.and_then(|old| old.get(key)), put.get(key))?;
        Some((key.clone(), value))
    }).collect::<serde_json::Map<_, _>>();
    (old.is_some() || !back.is_empty()).then(|| Value::Object(back))
}

fn put(kept: &Preferences, swaps: Vec<Swap>, is_undo: bool) -> Result<Vec<Swap>, String> {
    kept.edit(|now| {
        let mut done = Vec::with_capacity(swaps.len());
        for (part, was, wrote) in swaps {
            let Some(spec) = PARTS.iter().find(|spec| spec.name == part) else { continue };
            let current = now.get(&part).cloned();
            let next = if is_undo {
                let back = take_back(current.as_ref(), was.as_ref(), wrote.as_ref());
                if back.as_ref().is_some_and(|value| (spec.clean)(value).is_none()) {
                    continue;
                }
                back
            } else {
                let Some(said) = wrote.as_ref() else { continue };
                let Some(cleaned) = (spec.clean)(said) else { continue };
                let mut merged = (spec.merge)(current.as_ref(), &cleaned);
                only_what_was_said(&mut merged, said, default_part(&part, true));
                Some(merged)
            };
            if next == current {
                continue;
            }
            match next.clone() {
                Some(value) => drop(now.insert(part.clone(), value)),
                None => drop(now.remove(&part)),
            }
            done.push((part, current, next));
        }
        Ok(done)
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
        self.carry.picking = Some(cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = chosen.await else { return };
            let done = cx.background_spawn(async move {
                let bytes = serde_json::to_vec_pretty(&collect(&kept)).map_err(|error| error.to_string())?;
                std::fs::write(path, bytes).map_err(|error| error.to_string())
            }).await;
            this.try_update(cx, |this, cx| match done {
                Ok(()) => this.say_carry(Word::CarryWritten, Tone::Good, cx),
                Err(why) => this.say_problem(Word::NotSaved, &why, cx),
            });
        }));
    }

    fn carry_in(&mut self, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: None });
        self.carry.picking = Some(cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            let gone = this.update(cx, |this, cx| {
                this.carry.pending = None;
                cx.notify();
            });
            if gone.is_err() {
                return;
            }
            let read = cx.background_spawn(async move { load(&path) }).await;
            this.try_update(cx, |this, cx| this.offer(read, cx));
        }));
    }

    fn offer(&mut self, read: Result<Sheet, Word>, cx: &mut Context<Self>) {
        match read {
            Ok(sheet) => {
                self.carry.said = None;
                self.carry.offers += 1;
                self.carry.pending = Some(sheet);
            }
            Err(why) => self.say_carry(why, Tone::Warn, cx),
        }
        self.scroll.scroll_to_bottom();
        cx.notify();
    }

    fn apply_carried(&mut self, cx: &mut Context<Self>) {
        if let Some(sheet) = self.carry.pending.take() {
            self.swap_parts(sheet.parts.into_iter().map(|(part, value)| (part, None, Some(value))).collect(), false, cx);
        }
    }

    pub fn capture_carry(&mut self, path: &PathBuf, is_applied: bool, cx: &mut Context<Self>) {
        self.offer(load(path), cx);
        if is_applied {
            self.apply_carried(cx);
        }
    }

    fn swap_parts(&mut self, parts: Vec<Swap>, is_undo: bool, cx: &mut Context<Self>) {
        if self.carry.is_saving {
            return;
        }
        let kept = self.kept.clone();
        self.carry.is_saving = true;
        self.changes += 1;
        if !is_undo {
            self.carry.pending = None;
        }
        let previous = self.carry.before.take();
        cx.notify();
        let (sent, answer) = futures::channel::oneshot::channel();
        self.send(Box::new(move |_| {
            let _ = sent.send(put(&kept, parts, is_undo));
            Ok(None)
        }), cx);
        let before = self.writing.clone();
        self.writing = cx.spawn(async move |this, cx| {
            before.await;
            let Ok(done) = answer.await else {
                let _ = this.update(cx, |this, cx| {
                    this.carry.is_saving = false;
                    this.carry.before = previous;
                    if this.carry.before.is_some() {
                        this.can_undo(UndoOf::Carry);
                    }
                    cx.notify();
                });
                return;
            };
            let _ = this.update(cx, |this, cx| {
                this.carry.is_saving = false;
                match done {
                    Ok(old) => {
                        if is_undo {
                            this.carry.before = None;
                            this.cannot_undo(UndoOf::Carry);
                            this.say_carry(Word::CarryUndone, Tone::Good, cx);
                        } else {
                            let word = if old.is_empty() { Word::CarrySame } else { Word::CarryApplied };
                            this.carry.before = if old.is_empty() { previous } else { Some(old) };
                            if this.carry.before.is_some() {
                                this.can_undo(UndoOf::Carry);
                            }
                            this.say_carry(word, Tone::Good, cx);
                        }
                    }
                    Err(why) => {
                        this.carry.before = previous;
                        if this.carry.before.is_some() {
                            this.can_undo(UndoOf::Carry);
                        }
                        this.say_problem(Word::NotSaved, &why, cx);
                    }
                }
                this.ground = this.kept.get::<String>(GROUND).ok().flatten().and_then(|id| Ground::find(&id)).unwrap_or_default();
                this.reload(cx);
            });
        }).shared();
    }

    fn carry_pending(&self, sheet: &Sheet, theme: &Theme, cx: &Context<Self>) -> AnyElement {
        let lang = theme.lang;
        let names = PARTS.iter().filter(|spec| sheet.parts.contains_key(spec.name)).map(|spec| spec.word.text(lang)).collect::<Vec<_>>();
        let names = names.join(if lang == Lang::Zh { "、" } else { ", " });
        let words = Word::CarryAsk.text(lang).replace("{from}", &sheet.version).replace("{parts}", &names);
        let (yes, no) = (cx.weak_entity(), cx.weak_entity());
        let apply = Button::new(("apply", self.carry.offers), Word::CarryApply.shared(lang)).style(ButtonStyle::Primary).disabled(self.carry.is_saving).on_press(move |_, cx| {
            let _ = yes.update(cx, |this, cx| this.apply_carried(cx));
        });
        let cancel = Button::new("cancel", Word::CarryCancel.shared(lang)).style(ButtonStyle::Ghost).on_press(move |_, cx| {
            let _ = no.update(cx, |this, cx| {
                this.carry.pending = None;
                cx.notify();
            });
        });
        Stack::new("pending").fill(Fill::Sunken).padded(Size::L).gap(Size::M)
            .child(Text::plain("file", sheet.file.clone()).bold(true).lines(2))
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
        let line = |word: Word, tone: Tone| {
            div().flex_1().min_w_0().child(Text::plain("said", word.shared(lang)).size(Size::S).paint(tone))
        };
        let row = || div().w_full().flex().items_center().gap(theme.space(Size::M));
        let undo = self.carry.before.is_some().then(|| {
            let button = Button::undo("undo-carry", Word::UndoSetting.shared(lang), self.undo_keys(UndoOf::Carry, cx)).disabled(self.carry.is_saving).on_press(move |_, cx| {
                let _ = back.update(cx, |this, cx| {
                    if let Some(before) = this.carry.before.clone() {
                        this.swap_parts(before, true, cx);
                    }
                });
            });
            row().id("carry-applied").child(line(Word::CarryApplied, Tone::Good)).child(button)
        });
        let said = self.carry.said
            .filter(|(word, _)| undo.is_none() || *word != Word::CarryApplied)
            .map(|(word, tone)| row().id("carry-said").child(line(word, tone)));
        let head = div().w_full().flex().flex_wrap().items_center().gap(theme.space(Size::L))
            .child(div().flex_1().min_w(unit(220.0)).child(Text::plain("help", Word::CarryHelp.shared(lang)).size(Size::S).paint(Tone::Dim)))
            .child(div().flex_none().flex().gap(theme.space(Size::S)).child(export).child(import));
        let card = Stack::new("carry").fill(Fill::Card).padded(Size::L).gap(Size::M).child(head)
            .children(self.carry.pending.as_ref().map(|sheet| self.carry_pending(sheet, theme, cx)))
            .children(said)
            .children(undo);
        headed(SharedString::from(Word::CarryTitle.text(lang)), card, theme)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use app_kit::{Spec, Theme};
    use gpui::TestAppContext;
    use serde_json::json;

    use super::*;
    use crate::{fresh::OpenFresh, tests::source::Told};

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
        let before = put(&kept, loaded.parts.into_iter().map(|(part, value)| (part, None, Some(value))).collect(), false).unwrap();
        assert_eq!(kept.get::<Value>("look").unwrap().unwrap()["font_scale"], 0.9);
        put(&kept, before, true).unwrap();
        assert_eq!(kept.get::<Value>("look").unwrap().unwrap()["font_scale"], 1.1);
    }

    #[test]
    fn default_export_is_self_importable_and_excludes_mac_off_macos() {
        let folder = tempfile::tempdir().unwrap();
        let kept = Preferences::open(folder.path().join("settings.json")).0;
        let path = folder.path().join("exported.json");
        let non_mac = collect_for(&kept, false);
        assert!(!non_mac.parts.contains_key("mac"));
        assert_eq!(non_mac.parts.len(), 7);
        std::fs::write(&path, serde_json::to_vec_pretty(&non_mac).unwrap()).unwrap();
        assert_eq!(load(&path).unwrap().parts.len(), 7);
        let mac = collect_for(&kept, true);
        assert!(mac.parts.contains_key("mac"));
        assert_eq!(mac.parts.len(), 8);
    }

    #[test]
    fn import_clamps_values_and_preserves_unknown_fields() {
        let folder = tempfile::tempdir().unwrap();
        let kept = Preferences::open(folder.path().join("settings.json")).0;
        kept.set("look", &json!({"font_scale": 1.0, "future_key": "stay"})).unwrap();
        kept.set("island", &json!({"panel": {"width": 600.0, "height": 400.0, "future_panel": 7}, "future_top": true})).unwrap();
        let path = folder.path().join("out-of-range.json");
        let sheet = json!({"fuyu_settings": 1, "version": "1.0.0", "parts": {"look": {"font_scale": 99.0}, "island": {"corner_radius": 9999.0}, "settings-ground": "unknown-ground"}});
        std::fs::write(&path, sheet.to_string()).unwrap();
        let loaded = load(&path).unwrap();
        assert!(!loaded.parts.contains_key(GROUND));
        assert_eq!(loaded.parts["look"]["font_scale"], 1.25);
        put(&kept, loaded.parts.into_iter().map(|(part, value)| (part, None, Some(value))).collect(), false).unwrap();
        let look = kept.get::<Value>("look").unwrap().unwrap();
        assert_eq!(look["font_scale"], 1.25);
        assert_eq!(look["future_key"], "stay");
        let island = kept.get::<Value>("island").unwrap().unwrap();
        assert_eq!(island["future_top"], true);
        assert_eq!(island["panel"]["future_panel"], 7);
    }

    #[test]
    fn importing_does_not_turn_untouched_settings_into_chosen_ones() {
        let folder = tempfile::tempdir().unwrap();
        let kept = Preferences::open(folder.path().join("settings.json")).0;
        let path = folder.path().join("sparse.json");
        let sheet = json!({"fuyu_settings": 1, "version": "1.0.0", "parts": {"look": {}, "island": {"form": "auto"}, "wings": {"left": {"on": true}}}});
        std::fs::write(&path, sheet.to_string()).unwrap();
        let loaded = load(&path).unwrap();
        put(&kept, loaded.parts.into_iter().map(|(part, value)| (part, None, Some(value))).collect(), false).unwrap();
        assert_eq!(kept.get::<Value>("look").unwrap().unwrap(), json!({}));
        assert_eq!(kept.get::<Value>("island").unwrap().unwrap(), json!({"form": "auto"}));
        assert_eq!(kept.get::<Value>("wings").unwrap().unwrap().as_object().unwrap().keys().collect::<Vec<_>>(), ["left"]);
    }

    #[test]
    fn undo_only_takes_back_what_the_file_wrote_and_nothing_changed_since() {
        let folder = tempfile::tempdir().unwrap();
        let kept = Preferences::open(folder.path().join("settings.json")).0;
        let swaps = vec![("look".to_owned(), None, Some(json!({"font_scale": 0.9})))];
        let done = put(&kept, swaps.clone(), false).unwrap();
        assert!(put(&kept, swaps, false).unwrap().is_empty());
        let mut later = kept.get::<Value>("look").unwrap().unwrap();
        later["shade"] = json!("light");
        kept.set("look", &later).unwrap();
        put(&kept, done, true).unwrap();
        assert_eq!(kept.get::<Value>("look").unwrap().unwrap(), json!({"shade": "light"}));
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

    #[gpui::test]
    fn undo_keeps_snapshot_on_failure_and_clears_undo_stack_on_success(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("settings.json");
        let kept = Preferences::open(file.clone()).0;
        kept.set("look", &json!({"font_scale": 1.0})).unwrap();
        cx.update(|cx| app_kit::install(Theme::new(&Spec::default()), cx));
        let opened = OpenFresh { source: Arc::new(Told::default()), kept: kept.clone(), island: None };
        let (view, cx) = cx.add_window_view(move |window, cx| FreshSettings::new(opened, window, cx));
        cx.run_until_parked();
        let sheet = folder.path().join("carry.json");
        std::fs::write(&sheet, json!({"fuyu_settings": 1, "version": "1.0.0", "parts": {"look": {"font_scale": 0.9}}}).to_string()).unwrap();
        view.update(cx, |view, cx| view.capture_carry(&sheet, true, cx));
        cx.run_until_parked();
        assert!(view.read_with(cx, |view, _| view.carry.has_undo() && view.undos.contains(&UndoOf::Carry)));
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
        view.update(cx, |view, cx| {
            let before = view.carry.before.clone().unwrap();
            view.swap_parts(before, true, cx);
        });
        cx.run_until_parked();
        assert!(view.read_with(cx, |view, _| view.carry.has_undo() && view.undos.contains(&UndoOf::Carry)));
        std::fs::remove_dir(&file).unwrap();
        std::fs::write(&file, "{}").unwrap();
        view.update(cx, |view, cx| {
            let before = view.carry.before.clone().unwrap();
            view.swap_parts(before, true, cx);
        });
        cx.run_until_parked();
        assert!(view.read_with(cx, |view, _| !view.carry.has_undo() && !view.undos.contains(&UndoOf::Carry)));
    }
}
