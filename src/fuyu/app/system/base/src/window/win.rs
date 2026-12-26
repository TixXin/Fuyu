use std::{
    collections::VecDeque,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use windows::Win32::{
    Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM},
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GWLP_USERDATA,
        GetMessageW, GetWindowLongPtrW, MSG, PostMessageW, PostQuitMessage, RegisterClassW,
        SetWindowLongPtrW, TranslateMessage, WM_APP, WM_CLOSE, WM_DESTROY, WNDCLASSW,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
    },
};
use windows::core::{PCWSTR, w};

use crate::{Error, OsResultExt, Result, subscription::Subscription};

const RUN: u32 = WM_APP + 0x3f00;
const STOP: u32 = WM_APP + 0x3f01;
const CLASS: PCWSTR = w!("FuyuSystemMessages");
const PATIENCE: Duration = Duration::from_secs(5);

pub struct Message {
    pub window: HWND,
    pub id: u32,
    pub wparam: WPARAM,
    pub lparam: LPARAM,
}

type Handler = Arc<dyn Fn(&Message) -> Option<LRESULT> + Send + Sync>;
type Work = Box<dyn FnOnce() + Send>;

#[derive(Default)]
struct Shared {
    work: Mutex<VecDeque<Work>>,
    handlers: Mutex<Vec<(u64, u32, Handler)>>,
    next: AtomicU64,
}

struct Core {
    window: isize,
    thread: u32,
    shared: Arc<Shared>,
    join: Option<thread::JoinHandle<()>>,
}

impl Drop for Core {
    fn drop(&mut self) {
        let posted =
            unsafe { PostMessageW(Some(handle(self.window)), STOP, WPARAM(0), LPARAM(0)) }.is_ok();
        let own = unsafe { GetCurrentThreadId() } == self.thread;
        if let Some(join) = self.join.take()
            && posted
            && !own
        {
            let _ = join.join();
        }
    }
}

#[derive(Default)]
pub struct Messages {
    current: Mutex<Weak<Core>>,
}

impl Messages {
    pub fn open(&self) -> Result<Window> {
        let mut current = lock(&self.current);
        if let Some(core) = current.upgrade() {
            return Ok(Window { core });
        }
        let core = Arc::new(start()?);
        *current = Arc::downgrade(&core);
        Ok(Window { core })
    }

    pub fn is_running(&self) -> bool {
        lock(&self.current).strong_count() > 0
    }
}

#[derive(Clone)]
pub struct Window {
    core: Arc<Core>,
}

impl Window {
    pub fn handle(&self) -> HWND {
        handle(self.core.window)
    }

    pub fn run<R: Send + 'static>(
        &self,
        work: impl FnOnce(HWND) -> R + Send + 'static,
    ) -> Result<R> {
        self.run_for(PATIENCE, work)
    }

    fn run_for<R: Send + 'static>(
        &self,
        patience: Duration,
        work: impl FnOnce(HWND) -> R + Send + 'static,
    ) -> Result<R> {
        let window = self.core.window;
        if unsafe { GetCurrentThreadId() } == self.core.thread {
            return Ok(work(handle(window)));
        }
        let (give, take) = mpsc::channel();
        {
            let mut queue = lock(&self.core.shared.work);
            unsafe { PostMessageW(Some(handle(window)), RUN, WPARAM(0), LPARAM(0)) }.os()?;
            queue.push_back(Box::new(move || {
                let _ = give.send(work(handle(window)));
            }));
        }
        take.recv_timeout(patience).map_err(|error| match error {
            mpsc::RecvTimeoutError::Timeout => Error::timeout("the message thread is stuck"),
            mpsc::RecvTimeoutError::Disconnected => {
                Error::failed("the work on the message thread panicked")
            }
        })
    }

    pub fn register<T: Send + 'static>(
        &self,
        acquire: impl FnOnce(HWND) -> Result<T> + Send + 'static,
        release: impl FnOnce(HWND, T) + Send + 'static,
    ) -> Result<Subscription> {
        self.register_for(PATIENCE, acquire, release)
    }

    pub(super) fn register_for<T: Send + 'static>(
        &self,
        patience: Duration,
        acquire: impl FnOnce(HWND) -> Result<T> + Send + 'static,
        release: impl FnOnce(HWND, T) + Send + 'static,
    ) -> Result<Subscription> {
        let waiting = Arc::new(());
        let wanted = Arc::downgrade(&waiting);
        let window = self.clone();
        self.run_for(patience, move |handle| {
            if wanted.strong_count() == 0 {
                return Err(Error::timeout("the registration was cancelled"));
            }
            let token = acquire(handle)?;
            Ok(Subscription::new(move || {
                let _ = window.run(move |handle| release(handle, token));
            }))
        })?
    }

    pub fn listen(
        &self,
        id: u32,
        handler: impl Fn(&Message) -> Option<LRESULT> + Send + Sync + 'static,
    ) -> Subscription {
        let key = self.core.shared.next.fetch_add(1, Ordering::SeqCst);
        lock(&self.core.shared.handlers).push((key, id, Arc::new(handler)));
        let window = self.clone();
        Subscription::new(move || {
            let removed: Vec<_> = {
                let mut handlers = lock(&window.core.shared.handlers);
                let (gone, kept) = std::mem::take(&mut *handlers)
                    .into_iter()
                    .partition(|entry| entry.0 == key);
                *handlers = kept;
                gone
            };
            drop(removed);
        })
    }
}

fn handle(window: isize) -> HWND {
    HWND(window as *mut std::ffi::c_void)
}

fn start() -> Result<Core> {
    let shared = Arc::new(Shared::default());
    let theirs = Arc::clone(&shared);
    let (ready, started) = mpsc::channel();
    let join = thread::Builder::new()
        .name("fuyu-messages".into())
        .spawn(move || serve(theirs, &ready))
        .map_err(|error| Error::failed(error.to_string()))?;
    let (window, thread) = started
        .recv()
        .map_err(|_| Error::failed("the message thread stopped while starting"))??;
    Ok(Core {
        window,
        thread,
        shared,
        join: Some(join),
    })
}

fn create() -> Result<HWND> {
    let module = unsafe { GetModuleHandleW(None) }.os()?;
    let instance = HINSTANCE(module.0);
    let class = WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        lpszClassName: CLASS,
        ..Default::default()
    };
    unsafe { RegisterClassW(&class) };
    unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            CLASS,
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )
    }
    .os()
}

fn serve(shared: Arc<Shared>, ready: &mpsc::Sender<Result<(isize, u32)>>) {
    let window = match create() {
        Ok(window) => window,
        Err(error) => {
            let _ = ready.send(Err(error));
            return;
        }
    };
    let held = Box::into_raw(Box::new(shared));
    unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, held as isize) };
    let _ = ready.send(Ok((window.0 as isize, unsafe { GetCurrentThreadId() })));
    let mut message = MSG::default();
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        let _ = unsafe { TranslateMessage(&message) };
        unsafe { DispatchMessageW(&message) };
    }
    drop(unsafe { Box::from_raw(held) });
}

unsafe extern "system" fn window_proc(
    window: HWND,
    id: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let held = unsafe { GetWindowLongPtrW(window, GWLP_USERDATA) } as *const Arc<Shared>;
    let Some(shared) = (unsafe { held.as_ref() }) else {
        return unsafe { DefWindowProcW(window, id, wparam, lparam) };
    };
    match id {
        RUN => {
            loop {
                let Some(work) = lock(&shared.work).pop_front() else {
                    break;
                };
                let _ = catch_unwind(AssertUnwindSafe(work));
            }
            LRESULT(0)
        }
        STOP => {
            let _ = unsafe { DestroyWindow(window) };
            LRESULT(0)
        }
        WM_DESTROY => {
            unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, 0) };
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        _ => {
            let handlers: Vec<Handler> = lock(&shared.handlers)
                .iter()
                .filter(|entry| entry.1 == id)
                .map(|entry| Arc::clone(&entry.2))
                .collect();
            let message = Message {
                window,
                id,
                wparam,
                lparam,
            };
            let mut answer = None;
            for handler in handlers {
                let said = catch_unwind(AssertUnwindSafe(|| handler(&message))).unwrap_or(None);
                answer = answer.or(said);
            }
            match answer {
                Some(answer) => answer,
                None if id == WM_CLOSE => LRESULT(0),
                None => unsafe { DefWindowProcW(window, id, wparam, lparam) },
            }
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
