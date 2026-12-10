use webview2_com::{
    Microsoft::Web::WebView2::Win32::{ICoreWebView2Controller, ICoreWebView2_3},
    TrySuspendCompletedHandler,
};
use windows::core::{Interface, BOOL};

fn webview3(controller: &ICoreWebView2Controller) -> Result<ICoreWebView2_3, String> {
    let core = unsafe { controller.CoreWebView2() }.map_err(|error| format!("Could not reach the WebView: {error}"))?;
    core.cast::<ICoreWebView2_3>().map_err(|error| format!("This WebView2 runtime does not support suspension: {error}"))
}

fn is_suspended(webview: &ICoreWebView2_3) -> Result<bool, String> {
    let mut suspended = BOOL::default();
    unsafe { webview.IsSuspended(&mut suspended) }.map_err(|error| format!("Could not query WebView2 suspension state: {error}"))?;
    Ok(suspended.as_bool())
}

pub(crate) fn resume(controller: &ICoreWebView2Controller) -> Result<bool, String> {
    let webview = webview3(controller)?;
    if !is_suspended(&webview)? {
        return Ok(false);
    }
    unsafe { webview.Resume() }.map_err(|error| format!("Could not resume the WebView: {error}"))?;
    Ok(true)
}

pub(crate) fn try_suspend(
    controller: &ICoreWebView2Controller,
    completed: impl FnOnce(Result<(), String>) + 'static,
) -> Result<(), String> {
    let mut visible = BOOL::default();
    if unsafe { controller.IsVisible(&mut visible) }.is_ok() && visible.as_bool() {
        unsafe { controller.SetIsVisible(false) }.map_err(|error| format!("Could not hide the WebView controller before suspending: {error}"))?;
    }
    let webview = webview3(controller)?;
    if is_suspended(&webview)? {
        completed(Ok(()));
        return Ok(());
    }
    let handler = TrySuspendCompletedHandler::create(Box::new(move |result, succeeded| {
        let outcome = result.map_err(|error| error.to_string()).and_then(|()| {
            succeeded
                .then_some(())
                .ok_or_else(|| "WebView2 declined TrySuspend".to_string())
        });
        completed(outcome);
        Ok(())
    }));
    unsafe { webview.TrySuspend(&handler) }.map_err(|error| format!("Could not suspend the WebView: {error}"))
}
