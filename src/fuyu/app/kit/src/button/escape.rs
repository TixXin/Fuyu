use std::rc::{Rc, Weak};

use gpui::{App, Context, ElementId, FocusHandle, Window};

use super::{Button, Pressing, Question};

pub struct ConfirmEscape {
    target: Weak<FocusHandle>,
    pub focused_question: Option<ElementId>,
}

impl ConfirmEscape {
    pub fn target(&self) -> Option<FocusHandle> {
        self.target.upgrade().map(|handle| (*handle).clone())
    }
}

pub(super) type Callback = Rc<dyn Fn(ConfirmEscape, &mut Window, &mut App)>;

pub(super) struct Target {
    id: ElementId,
    pub focus: FocusHandle,
    pub cancelled: Option<Rc<FocusHandle>>,
    callback: Callback,
}

impl Button {
    pub fn on_confirm_escape(mut self, callback: impl Fn(ConfirmEscape, &mut Window, &mut App) + 'static) -> Self {
        self.on_confirm_escape = Some(Rc::new(callback));
        self
    }
}

impl Pressing {
    pub(super) fn bind_escape(&mut self, button: &Button, live: bool, question: Option<&Question>, cx: &App) {
        let Some(callback) = button.on_confirm_escape.as_ref().filter(|_| live && question.is_some()) else {
            self.escape = None;
            return;
        };
        if let Some(target) = &mut self.escape {
            if self.question.as_ref() != question {
                target.cancelled = None;
            }
            target.callback = callback.clone();
        } else {
            self.escape = Some(Box::new(Target {
                id: button.id.clone(),
                focus: cx.focus_handle().tab_stop(true),
                cancelled: None,
                callback: callback.clone(),
            }));
        }
    }

    pub(crate) fn focused_question(&self, window: &Window) -> Option<ElementId> {
        let target = self.escape.as_ref()?;
        (self.asking() && target.focus.is_focused(window)).then(|| target.id.clone())
    }

    pub(crate) fn escape(&mut self, cx: &mut Context<Self>) -> Option<(Callback, ConfirmEscape)> {
        if !self.asking() {
            return None;
        }
        self.cancel(cx);
        let target = self.escape.as_mut()?;
        let handle = target.cancelled.insert(Rc::new(target.focus.clone()));
        Some((target.callback.clone(), ConfirmEscape { target: Rc::downgrade(handle), focused_question: None }))
    }
}
