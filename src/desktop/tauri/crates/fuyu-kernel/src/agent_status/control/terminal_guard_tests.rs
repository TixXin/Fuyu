use super::l1::SessionContext;
use super::terminal_guard::gate;

fn ctx(phase: Option<&'static str>, closed: bool) -> SessionContext {
    SessionContext {
        cwd: None,
        title: None,
        host_app: None,
        host_exe: None,
        running: true,
        chain: Vec::new(),
        tty: None,
        wezterm_pane_env: None,
        remote: false,
        antigravity_product: None,
        codex_gui: false,
        phase,
        closed,
    }
}

#[test]
fn refuses_to_type_when_the_state_is_unknown() {
    assert_eq!(gate(&ctx(None, false)).unwrap_err().0, "SESSION_BUSY");
    assert_eq!(gate(&ctx(None, true)).unwrap_err().0, "SESSION_BUSY");
}

#[test]
fn refuses_while_waiting_and_allows_running_idle_or_closed() {
    assert_eq!(gate(&ctx(Some("waiting"), false)).unwrap_err().0, "SESSION_BUSY");
    assert!(gate(&ctx(Some("running"), false)).is_ok());
    assert!(gate(&ctx(Some("idle"), false)).is_ok());
    assert!(gate(&ctx(Some("waiting"), true)).is_ok());
}
