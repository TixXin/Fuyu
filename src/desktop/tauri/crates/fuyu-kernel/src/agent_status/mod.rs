pub mod antigravity_focus;
pub mod background_tasks;
pub mod command_flags;
pub mod context_window;
pub mod cursor_focus;
pub mod editor_extension;
pub mod editor_terminal;
pub mod env;
pub mod git_state;
pub mod host_icon;
pub mod orca;
pub mod orca_focus;
pub mod push_detail;
pub mod remote_hosts;
pub mod reply_text;
pub mod session_mode;
pub mod sound_packs;
pub mod title;
pub mod todo_list;
pub mod tool_call;
pub mod wezterm;
pub mod window_focus;
#[cfg(windows)]
pub mod wt_focus;

pub const LAST_MESSAGE_MAX_CHARS: usize = 200;

pub fn may_change_hook_files() -> bool {
    env::dev_lane().is_none()
}
