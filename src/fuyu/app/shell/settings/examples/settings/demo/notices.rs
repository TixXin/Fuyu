use app_kernel::Preferences;

use app_shell_core::arbiter::notices::{Mode, Notices};
use app_shell_settings::{Desk, NoticeEdit, NoticeSave, NoticeSaveError, NoticeSnapshot, Offer, Source};
use tempfile::TempDir;

use super::{clock, offer, words};

pub(super) struct Sample {
    desk: Desk,
    _folder: TempDir,
    unread: bool,
    pub(super) sources: Vec<Offer>,
}

impl Sample {
    pub(super) fn new(empty: bool) -> Self {
        let scene = std::env::var("FUYU_DEMO_NOTICES").unwrap_or_default();
        let mut values = Notices {
            paused: matches!(scene.as_str(), "paused" | "paused-panel"),
            mode: match scene.as_str() {
                "panel" | "paused-panel" => Mode::Panel,
                "line" => Mode::Line,
                _ => Mode::Banner,
            },
            ..Notices::default()
        };
        values.set_source("@pine/timer", "end", Some(false));
        values.set_source("demo/calendar", "start", Some(true));
        let sources = if empty || scene == "empty" {
            Vec::new()
        } else {
            let ended = words("倒计时结束", "Countdown finished");
            vec![
                offer("@lake/timer#end", ended.clone(), clock()),
                offer("@pine/timer#end", ended, clock()),
                offer("demo/calendar#start", words("日程开始", "Event starting"), words("日历", "Calendar")),
                offer("demo/calendar#invite", words("新邀请", "New invitation"), words("日历", "Calendar")),
            ]
        };
        let folder = tempfile::tempdir().expect("创建通知示例目录");
        let kept = Preferences::open(folder.path().join("notices.json")).0;
        kept.set("notices", &values).expect("写通知示例");
        Self { desk: Desk::new(kept), _folder: folder, unread: scene == "unread", sources }
    }

    pub(super) fn read(&self) -> (Notices, Option<String>) {
        let (values, _) = self.desk.notices();
        (values, self.unread.then(|| "notices".to_owned()))
    }

    pub(super) fn snapshot(&self) -> Option<NoticeSnapshot> {
        if self.unread { None } else { self.desk.notice_snapshot() }
    }

    pub(super) fn edit(&self, original: &NoticeSnapshot, edit: &NoticeEdit) -> Result<NoticeSave, NoticeSaveError> {
        self.desk.edit_notices_from(original, edit)
    }
}
