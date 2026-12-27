use std::{collections::VecDeque, sync::{Mutex, PoisonError}};

use fuyu_api::{BoxFuture, Caller, Failure};

use super::{Dialog, OpenFiles, SaveFile, check_selection};

type Answer = Result<Option<Vec<String>>, Failure>;

/// 按入队顺序答复。默认和主程序一样检查用户动作。
#[derive(Default)]
#[non_exhaustive]
pub struct FakeDialog {
    answers: Mutex<VecDeque<Answer>>,
    simulate_click: bool,
}

impl FakeDialog {
    /// 给不传用户动作的假主程序用。每次调用都模拟一次点击。
    pub fn for_clicks() -> Self {
        Self { simulate_click: true, ..Self::default() }
    }

    /// 排入一次选择、取消或失败。目录和保存位置用只含一项的列表。
    pub fn push(&self, answer: Result<Option<Vec<String>>, Failure>) {
        self.answers.lock().unwrap_or_else(PoisonError::into_inner).push_back(answer);
    }

    fn next(&self, caller: Caller, multiple: bool, save: Option<SaveFile>) -> Answer {
        if !self.simulate_click && (!caller.by_user || caller.plugin().is_none()) {
            return Err(Failure::new(Failure::UNSUPPORTED, "a user action is required"));
        }
        if let Some(save) = save {
            save.validate()?;
        }
        let answer = self.answers.lock().unwrap_or_else(PoisonError::into_inner).pop_front()
            .ok_or_else(|| Failure::new(Failure::NOT_READY, "no dialog answer queued"))??;
        if let Some(paths) = &answer {
            check_selection(paths, multiple)?;
        }
        Ok(answer)
    }
}

impl Dialog for FakeDialog {
    fn open_files(&self, caller: Caller, request: OpenFiles) -> BoxFuture<'_, Answer> {
        Box::pin(async move { self.next(caller, request.multiple, None) })
    }

    fn open_folder(&self, caller: Caller, _: ()) -> BoxFuture<'_, Result<Option<String>, Failure>> {
        Box::pin(async move { Ok(self.next(caller, false, None)?.and_then(|mut paths| paths.pop())) })
    }

    fn save_file(&self, caller: Caller, request: SaveFile) -> BoxFuture<'_, Result<Option<String>, Failure>> {
        Box::pin(async move { Ok(self.next(caller, false, Some(request))?.and_then(|mut paths| paths.pop())) })
    }
}
