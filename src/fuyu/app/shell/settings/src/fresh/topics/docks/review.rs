use app_kit::Lang;
use app_shell_core::pages::layout::Dock;
use gpui::SharedString;

use super::{Failure, place};
use crate::{
    Word, desk::save_issues::dock::{DockAction, DockReceipt},
    fresh::changes::Problem, spec::text,
};

impl DockAction {
    pub(in crate::fresh) fn name(self, lang: Lang) -> SharedString {
        match self {
            Self::Save => text(lang, "保存", "Save"),
            Self::Restore => text(lang, "还原", "Reset"),
            Self::Undo => Word::UndoSetting.shared(lang),
        }
    }
}

impl DockReceipt {
    pub(in crate::fresh) fn status(self, lang: Lang) -> SharedString {
        match self {
            Self::Rejected => text(lang, "写入前被拒绝", "Rejected before saving"),
            Self::Full => text(lang, "侧边翼已满，未写入", "Side panels full. Not saved."),
            Self::Sides => text(lang, "侧边翼开关已变，未写入", "Panel switches changed. Not saved."),
            Self::Unchanged => text(lang, "这次没有改动", "No change made"),
            Self::Saved => text(lang, "写入时已核实", "Verified when saved"),
            Self::Changed => text(lang, "写入后有改动", "Changed after saving"),
            Self::SidesChanged => text(lang, "写入后侧边翼开关有变", "Panel switches changed after saving"),
            Self::Unverified => text(lang, "写入后无法核实", "Unverified after saving"),
            Self::Unknown => text(lang, "无法确认是否写入", "Save result unknown"),
        }
    }
}

impl Failure {
    pub(super) fn receipt(&self) -> DockReceipt {
        match self {
            Self::Full => DockReceipt::Full,
            Self::Side(_) | Self::Both => DockReceipt::Sides,
            Self::Review(receipt, _) => *receipt,
            _ => DockReceipt::Rejected,
        }
    }

    pub(super) fn problem(
        self, title: &str, action: DockAction, to: Dock, lang: Lang,
    ) -> Problem {
        let verb = action.name(lang);
        let target = place(to, lang);
        let Self::Review(receipt, current) = self else {
            let why = self.message(lang);
            let status = self.receipt().status(lang);
            return Problem {
                what: format!("{title} · {status}").into(),
                why: format!("{verb} → {target} · {why}").into(),
                is_note: false,
            };
        };
        let current = current.map(|dock| place(dock, lang).into())
            .unwrap_or_else(|| text(lang, "无法核实", "Unavailable"));
        let status = receipt.status(lang);
        let why = match lang {
            Lang::Zh => format!("{status}。请先核对{verb}目标 {target}，现值 {current}。"),
            Lang::En => format!("{status}. Check first. {verb} target {target} · Now {current}"),
        };
        Problem {
            what: format!("{title} · {}", text(lang, "请核对停靠位置", "Check page position")).into(),
            why: why.into(),
            is_note: true,
        }
    }
}
