use app_kit::Lang;
use gpui::SharedString;

use super::{Change, GestureAction, GestureChange, GestureField, GestureStage, GestureValue, Request, Word};
use crate::{IslandAfter, IslandEdit, IslandError, IslandReceipt, IslandSnapshot, SaveRequest, Source, spec::text};

impl Change {
    pub(super) fn record(&self, field: GestureField, before: Option<&str>) -> GestureChange {
        let action = match self {
            Self::Set(_) => GestureAction::Set,
            Self::Restore(_) => GestureAction::Restore,
            Self::Undo(..) => GestureAction::Undo,
        };
        GestureChange { field, before: GestureValue::of(before), target: GestureValue::of(self.target()), action }
    }
}

impl Request {
    pub(super) fn write(
        self, source: &dyn Source, save: Option<SaveRequest>, edit: IslandEdit,
    ) -> (Self, GestureStage, IslandSnapshot) {
        let ready = match &save {
            Some(save) => save.matches_gesture(source, self.id.as_ref(), self.record),
            None => self.id.is_none(),
        };
        let receipt = ready.then(|| source.edit_island_with_receipt(&edit));
        let latest = source.island_snapshot();
        let stage = receipt.map_or(GestureStage::Rejected, |receipt| self.verify(receipt, &latest, &edit));
        if let Some(save) = save {
            save.finish_gesture(stage);
        }
        let stage = self.id.as_ref().and_then(|id| id.gesture_stage()).unwrap_or(stage);
        (self, stage, latest)
    }

    fn verify(&self, receipt: IslandReceipt, latest: &IslandSnapshot, edit: &IslandEdit) -> GestureStage {
        let field = self.record.field;
        let target = self.change.target();
        match receipt {
            IslandReceipt::Rejected(_) => GestureStage::Rejected,
            IslandReceipt::Unchanged => GestureStage::Unchanged,
            IslandReceipt::Unknown(_) => GestureStage::Unknown,
            IslandReceipt::Written(Err(IslandError::Conflict)) => GestureStage::Changed,
            IslandReceipt::Written(Err(_)) => GestureStage::Unverified,
            IslandReceipt::Written(Ok(IslandAfter::Gesture { name, before, after }))
                if self.key == field.key() && field.name() == name && self.record == self.change.record(field, self.before.as_deref())
                    && before.as_deref() == self.before.as_deref() && after.as_deref() == target
                    && before != after =>
            {
                match field.binding(latest) {
                    Ok(now) if now != target => GestureStage::Changed,
                    Ok(_) if latest.raw.as_ref().is_ok_and(|raw| edit.current(raw)) => GestureStage::Written,
                    _ => GestureStage::Unverified,
                }
            }
            IslandReceipt::Written(Ok(_)) => GestureStage::Unknown,
        }
    }
}

impl GestureField {
    pub(in crate::fresh) fn title(self) -> Word {
        match self {
            Self::Double => Word::GestureDouble,
            Self::Middle => Word::GestureMiddle,
            Self::Up => Word::GestureUp,
            Self::Down => Word::GestureDown,
        }
    }
}

impl GestureStage {
    pub(in crate::fresh) fn status(self, lang: Lang) -> SharedString {
        match self {
            Self::Rejected => text(lang, "写入前被拒绝", "Rejected before writing"),
            Self::Unchanged => text(lang, "未写入，值没变", "No change written"),
            Self::Written => Word::SavedSetting.shared(lang),
            Self::LaterRequest => text(lang, "已写入，另有新请求", "Saved · Newer request"),
            Self::Changed => text(lang, "写入后有改动", "Changed after saving"),
            Self::Unverified => text(lang, "写入后无法核实", "Could not verify after saving"),
            Self::Unknown => text(lang, "不确定是否写入", "Save result unknown"),
        }
    }
}

impl GestureValue {
    pub(in crate::fresh) fn label(self, lang: Lang) -> SharedString {
        match self {
            Self::Missing => text(lang, "未设置", "Unset"),
            Self::Nothing => text(lang, "什么都不做", "Do nothing"),
            Self::Toggle => text(lang, "展开或收起", "Open or close"),
            Self::VolumeUp => text(lang, "调高音量", "Volume up"),
            Self::VolumeDown => text(lang, "调低音量", "Volume down"),
            Self::PlayPause => text(lang, "播放或暂停", "Play or pause"),
            Self::Previous => text(lang, "上一首", "Previous track"),
            Self::Next => text(lang, "下一首", "Next track"),
            Self::Search => text(lang, "打开搜索", "Open search"),
            Self::Screenshot => text(lang, "截图", "Screenshot"),
            Self::Plugin => text(lang, "插件动作", "Plugin action"),
            Self::Unknown => text(lang, "未知动作", "Unknown action"),
            Self::Unreadable => text(lang, "读不到", "Unreadable"),
        }
    }
}

impl GestureChange {
    pub(in crate::fresh) fn title(self, lang: Lang) -> SharedString {
        let name = self.field.title().text(lang);
        let action = match self.action {
            GestureAction::Set => text(lang, "修改", "Change"),
            GestureAction::Restore => text(lang, "还原", "Reset"),
            GestureAction::Undo => text(lang, "撤销", "Undo"),
        };
        format!("{name} · {action}").into()
    }

    pub(in crate::fresh) fn values(self, now: SharedString, lang: Lang) -> SharedString {
        let before = self.before.label(lang);
        let target = self.target.label(lang);
        match lang {
            Lang::Zh => format!("原值 {before} · 目标 {target} · 现值 {now}"),
            Lang::En => format!("Was {before} · Target {target} · Now {now}"),
        }.into()
    }
}

#[cfg(test)]
mod tests {
    use app_kernel::Preferences;
    use serde_json::json;

    use super::{Change, GestureField, GestureStage, IslandAfter, IslandEdit, IslandError, IslandReceipt, Request, Source};
    use crate::Desk;

    #[test]
    fn a_matching_read_is_not_proof_of_this_write() {
        let folder = tempfile::tempdir().unwrap();
        let kept = Preferences::open(folder.path().join("settings.json")).0;
        let desk = Desk::new(kept.clone());
        let field = GestureField::Up;
        let change = Change::Set("volume-up".into());
        let request = Request {
            key: field.key().into(), before: None, record: change.record(field, None), change,
            serial: 1, visit: 1, batch: 0, id: None,
        };
        let edit = IslandEdit::gesture(&desk.island_snapshot(), field.key(), None, Some("volume-up")).unwrap();
        let actual = desk.edit_island_with_receipt(&edit);
        let now = desk.island_snapshot();
        let verify = |receipt| request.verify(receipt, &now, &edit);
        let proof = |key: &str, before: Option<&str>, after: &str| IslandReceipt::Written(Ok(IslandAfter::Gesture {
            name: key.into(), before: before.map(str::to_owned), after: Some(after.into()),
        }));
        assert_eq!(verify(actual.clone()), GestureStage::Written);
        assert_eq!(verify(proof("wheel_down", None, "volume-up")), GestureStage::Unknown);
        assert_eq!(verify(proof("wheel_up", Some("none"), "volume-up")), GestureStage::Unknown);
        assert_eq!(verify(proof("wheel_up", None, "volume-down")), GestureStage::Unknown);
        assert_eq!(verify(IslandReceipt::Unchanged), GestureStage::Unchanged);
        assert_eq!(verify(IslandReceipt::Unknown(Ok(()))), GestureStage::Unknown);
        assert_eq!(verify(IslandReceipt::Written(Err(IslandError::Unavailable))), GestureStage::Unverified);
        kept.set("island", &json!({"gestures":{"wheel_up":"volume-down"}})).unwrap();
        assert_eq!(request.verify(actual.clone(), &desk.island_snapshot(), &edit), GestureStage::Changed);
        kept.set("island", &json!({"gestures":{"wheel_up":null}})).unwrap();
        assert_eq!(request.verify(actual, &desk.island_snapshot(), &edit), GestureStage::Unverified);
    }
}
