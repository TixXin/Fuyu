use webview2_com::{
    Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, ICoreWebView2Controller, ICoreWebView2ProcessFailedEventArgs, ICoreWebView2ProcessFailedEventArgs2,
        COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE, COREWEBVIEW2_PROCESS_FAILED_REASON,
        COREWEBVIEW2_PROCESS_FAILED_REASON_CRASHED, COREWEBVIEW2_PROCESS_FAILED_REASON_LAUNCH_FAILED,
        COREWEBVIEW2_PROCESS_FAILED_REASON_OUT_OF_MEMORY, COREWEBVIEW2_PROCESS_FAILED_REASON_PROFILE_DELETED,
        COREWEBVIEW2_PROCESS_FAILED_REASON_TERMINATED, COREWEBVIEW2_PROCESS_FAILED_REASON_UNEXPECTED,
        COREWEBVIEW2_PROCESS_FAILED_REASON_UNRESPONSIVE,
    },
    ProcessFailedEventHandler,
};
use windows::core::Interface;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FailureKind {
    BrowserExited,
    RendererExited,
    RendererUnresponsive,
    GpuExited,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FailureReason {
    Unexpected,
    Unresponsive,
    Terminated,
    Crashed,
    LaunchFailed,
    OutOfMemory,
    ProfileDeleted,
    Other(i32),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Failure {
    pub kind: FailureKind,
    pub reason: Option<FailureReason>,
    pub exit_code: Option<i32>,
}

pub(crate) struct Watched {
    webview: ICoreWebView2,
}

impl Watched {
    pub(crate) fn identity(&self) -> usize {
        self.webview.as_raw() as usize
    }
}

pub(crate) fn webview_of(controller: &ICoreWebView2Controller) -> Result<Watched, String> {
    let webview = unsafe { controller.CoreWebView2() }.map_err(|error| format!("Could not reach the WebView: {error}"))?;
    Ok(Watched { webview })
}

pub(crate) fn watch(watched: Watched, on_failure: impl Fn(Failure) -> bool + 'static) -> Result<(), String> {
    let handler = ProcessFailedEventHandler::create(Box::new(move |sender, args| {
        let (Some(sender), Some(args)) = (sender, args) else { return Ok(()) };
        let Some(failure) = read_failure(&args) else { return Ok(()) };
        if on_failure(failure) {
            unsafe { sender.Reload()? };
        }
        Ok(())
    }));
    let mut token = 0;
    unsafe { watched.webview.add_ProcessFailed(&handler, &mut token) }
        .map_err(|error| format!("Could not watch the WebView for crashes: {error}"))
}

fn classify_kind(kind: COREWEBVIEW2_PROCESS_FAILED_KIND) -> Option<FailureKind> {
    match kind {
        COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => Some(FailureKind::BrowserExited),
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => Some(FailureKind::RendererExited),
        COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => Some(FailureKind::RendererUnresponsive),
        COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED => Some(FailureKind::GpuExited),
        _ => None,
    }
}

fn classify_reason(reason: COREWEBVIEW2_PROCESS_FAILED_REASON) -> FailureReason {
    match reason {
        COREWEBVIEW2_PROCESS_FAILED_REASON_UNEXPECTED => FailureReason::Unexpected,
        COREWEBVIEW2_PROCESS_FAILED_REASON_UNRESPONSIVE => FailureReason::Unresponsive,
        COREWEBVIEW2_PROCESS_FAILED_REASON_TERMINATED => FailureReason::Terminated,
        COREWEBVIEW2_PROCESS_FAILED_REASON_CRASHED => FailureReason::Crashed,
        COREWEBVIEW2_PROCESS_FAILED_REASON_LAUNCH_FAILED => FailureReason::LaunchFailed,
        COREWEBVIEW2_PROCESS_FAILED_REASON_OUT_OF_MEMORY => FailureReason::OutOfMemory,
        COREWEBVIEW2_PROCESS_FAILED_REASON_PROFILE_DELETED => FailureReason::ProfileDeleted,
        other => FailureReason::Other(other.0),
    }
}

fn read_failure(args: &ICoreWebView2ProcessFailedEventArgs) -> Option<Failure> {
    let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
    unsafe { args.ProcessFailedKind(&mut kind) }.ok()?;
    let kind = classify_kind(kind)?;
    let (reason, exit_code) = match args.cast::<ICoreWebView2ProcessFailedEventArgs2>() {
        Ok(args2) => {
            let mut raw_reason = COREWEBVIEW2_PROCESS_FAILED_REASON::default();
            let reason = unsafe { args2.Reason(&mut raw_reason) }.ok().map(|()| classify_reason(raw_reason));
            let mut code = 0;
            let exit_code = unsafe { args2.ExitCode(&mut code) }.ok().map(|()| code);
            (reason, exit_code)
        }
        Err(_) => (None, None),
    };
    Some(Failure { kind, reason, exit_code })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_browser_renderer_and_gpu_failures_and_ignores_unrelated_processes() {
        assert_eq!(classify_kind(COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED), Some(FailureKind::BrowserExited));
        assert_eq!(classify_kind(COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED), Some(FailureKind::RendererExited));
        assert_eq!(classify_kind(COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE), Some(FailureKind::RendererUnresponsive));
        assert_eq!(classify_kind(COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED), Some(FailureKind::GpuExited));
        assert_eq!(classify_kind(COREWEBVIEW2_PROCESS_FAILED_KIND(4)), None);
    }

    #[test]
    fn classifies_process_failed_reasons() {
        assert_eq!(classify_reason(COREWEBVIEW2_PROCESS_FAILED_REASON_UNEXPECTED), FailureReason::Unexpected);
        assert_eq!(classify_reason(COREWEBVIEW2_PROCESS_FAILED_REASON_UNRESPONSIVE), FailureReason::Unresponsive);
        assert_eq!(classify_reason(COREWEBVIEW2_PROCESS_FAILED_REASON_TERMINATED), FailureReason::Terminated);
        assert_eq!(classify_reason(COREWEBVIEW2_PROCESS_FAILED_REASON_CRASHED), FailureReason::Crashed);
        assert_eq!(classify_reason(COREWEBVIEW2_PROCESS_FAILED_REASON_LAUNCH_FAILED), FailureReason::LaunchFailed);
        assert_eq!(classify_reason(COREWEBVIEW2_PROCESS_FAILED_REASON_OUT_OF_MEMORY), FailureReason::OutOfMemory);
        assert_eq!(classify_reason(COREWEBVIEW2_PROCESS_FAILED_REASON_PROFILE_DELETED), FailureReason::ProfileDeleted);
        assert_eq!(classify_reason(COREWEBVIEW2_PROCESS_FAILED_REASON(99)), FailureReason::Other(99));
    }
}
