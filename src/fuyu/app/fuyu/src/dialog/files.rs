use std::{
    cell::RefCell,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard, PoisonError, Weak},
};

use app_kernel::Kernel;
use app_shell_ui::file_picker::{FilePicker, PickError, Selection};
use app_system_base::path::to_slash;
use futures::channel::{mpsc::UnboundedSender, oneshot};
use fuyu_api::{BoxFuture, Caller, Failure};
use fuyu_system_base::Error;
use fuyu_system_integration::dialog::{Dialog, DialogV1, MAX_FILES, OpenFiles, SaveFile, check_selection};
use gpui::{AsyncApp, WindowId};

use crate::app::Event;

type Answer = Result<Option<Vec<PathBuf>>, Failure>;
type Paths = Result<Option<Vec<String>>, Failure>;

pub fn register(kernel: &Kernel, events: UnboundedSender<Event>) -> Result<(), String> {
    let files = Arc::new(Files::new(events));
    let released = Arc::clone(&files);
    kernel.system("dialog", move |plugin| released.stop(plugin), move |ctx| {
        let ended = Arc::clone(&files);
        ctx.run_ended(move |plugin| ended.stop(plugin));
        ctx.provide::<DialogV1>(files);
        Ok(())
    })
}

struct Files {
    events: UnboundedSender<Event>,
    active: Mutex<Weak<Pending>>,
}

struct Pending {
    plugin: Arc<str>,
    state: Mutex<State>,
}

struct State {
    shown: bool,
    reply: Option<oneshot::Sender<Answer>>,
}

pub struct Request {
    picker: FilePicker,
    pending: Arc<Pending>,
}

fn disconnected() -> Failure {
    Failure::new(Failure::NOT_READY, "the dialog window is unavailable")
}

impl State {
    fn waiting(&self) -> bool {
        self.reply.as_ref().is_some_and(|reply| !reply.is_canceled())
    }
}

impl Pending {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn busy(&self) -> bool {
        let state = self.state();
        state.shown || state.waiting()
    }

    fn begin(&self) -> bool {
        let mut state = self.state();
        if !state.waiting() {
            return false;
        }
        state.shown = true;
        true
    }

    fn cancel(&self, failure: Failure) {
        let reply = self.state().reply.take();
        if let Some(reply) = reply {
            let _ = reply.send(Err(failure));
        }
    }

    fn finish(&self, result: Selection) {
        let reply = {
            let mut state = self.state();
            state.shown = false;
            state.reply.take()
        };
        if let Some(reply) = reply {
            let _ = reply.send(result.map_err(|error| match error {
                PickError::Disconnected => disconnected(),
                PickError::Failed => Error::failed("the system file dialog failed").into(),
            }));
        }
    }
}

impl Files {
    fn new(events: UnboundedSender<Event>) -> Self {
        Self { events, active: Mutex::default() }
    }

    fn stop(&self, plugin: &str) {
        let pending = self.active.lock().unwrap_or_else(PoisonError::into_inner).upgrade();
        if let Some(pending) = pending.filter(|pending| pending.plugin.as_ref() == plugin) {
            pending.cancel(Failure::new(Failure::CANCELLED, "the plugin stopped"));
        }
    }

    fn reserve(&self, pending: &Arc<Pending>) -> Result<(), Failure> {
        let mut active = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        if active.upgrade().is_some_and(|other| other.busy()) {
            return Err(Error::busy("a file dialog is already open").into());
        }
        *active = Arc::downgrade(pending);
        Ok(())
    }

    async fn choose(&self, caller: Caller, picker: FilePicker) -> Paths {
        if !caller.by_user {
            return Err(Failure::new(Failure::UNSUPPORTED, "a user action is required"));
        }
        let plugin = caller.path.last().cloned()
            .ok_or_else(|| Failure::new(Failure::UNSUPPORTED, "a plugin caller is required"))?;
        let multiple = matches!(picker, FilePicker::Files { multiple: true });
        let (reply, answer) = oneshot::channel();
        let pending = Arc::new(Pending { plugin, state: Mutex::new(State { shown: false, reply: Some(reply) }) });
        self.reserve(&pending)?;
        self.events.unbounded_send(Event::FileDialog(Request { picker, pending }))
            .map_err(|_| disconnected())?;
        let paths = answer.await.map_err(|_| disconnected())??;
        paths.map(|paths| selected(paths, multiple)).transpose()
    }

    async fn one(&self, caller: Caller, picker: FilePicker) -> Result<Option<String>, Failure> {
        Ok(self.choose(caller, picker).await?.and_then(|mut paths| paths.pop()))
    }
}

fn selected(paths: Vec<PathBuf>, multiple: bool) -> Result<Vec<String>, Failure> {
    if paths.len() > MAX_FILES {
        return Err(Failure::new(Failure::TOO_LARGE, "too many selected files"));
    }
    let mut result = Vec::with_capacity(paths.len());
    for path in paths {
        if path.to_str().is_none() || !path.is_absolute() {
            return Err(Failure::new(Failure::BAD_RESULT, "expected an absolute UTF-8 path"));
        }
        result.push(to_slash(&path));
    }
    check_selection(&result, multiple)?;
    Ok(result)
}

impl Dialog for Files {
    fn open_files(&self, caller: Caller, request: OpenFiles) -> BoxFuture<'_, Paths> {
        Box::pin(self.choose(caller, FilePicker::Files { multiple: request.multiple }))
    }

    fn open_folder(&self, caller: Caller, _: ()) -> BoxFuture<'_, Result<Option<String>, Failure>> {
        Box::pin(self.one(caller, FilePicker::Folder))
    }

    fn save_file(&self, caller: Caller, request: SaveFile) -> BoxFuture<'_, Result<Option<String>, Failure>> {
        Box::pin(async move {
            request.validate()?;
            self.one(caller, FilePicker::Save { name: request.name }).await
        })
    }
}

#[derive(Default)]
pub struct Dialogs(RefCell<Weak<Pending>>);

fn has_window(cx: &gpui::App, relay: WindowId) -> bool {
    let windows = cx.windows();
    windows.iter().any(|window| window.window_id() == relay)
        && windows.iter().any(|window| window.window_id() != relay)
}

impl Dialogs {
    pub fn show(&self, request: Request, relay: WindowId, cx: &mut AsyncApp) {
        let Request { picker, pending } = request;
        cx.update(|cx| {
            if !has_window(cx, relay) || !pending.begin() {
                return;
            }
            let owner = cx.active_window().map(|window| window.window_id());
            let open = Arc::downgrade(&pending);
            self.0.replace(open.clone());
            let closed = cx.on_window_closed(move |cx, id| {
                if (id == relay || Some(id) == owner || !has_window(cx, relay))
                    && let Some(pending) = open.upgrade()
                {
                    pending.cancel(disconnected());
                }
            });
            let prompt = picker.prompt(cx);
            cx.spawn(async move |_| {
                let result = prompt.await;
                drop(closed);
                pending.finish(result);
            }).detach();
        });
    }

    pub fn disconnect(&self) {
        if let Some(pending) = self.0.take().upgrade() {
            pending.cancel(disconnected());
        }
    }
}

impl Drop for Dialogs {
    fn drop(&mut self) {
        self.disconnect();
    }
}

#[cfg(test)]
mod tests;
