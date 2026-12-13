pub(crate) use fuyu_kernel::settings::*;

const _: [&str; 5] = [
    crate::timer::BREAK_REMINDERS_KEY,
    crate::system::update_background::UPDATE_PREFERENCES_KEY,
    crate::system::update_background::UPDATE_CHANNEL_KEY,
    crate::translation::TRANSLATION_SETTINGS_KEY,
    crate::shell_integration::SHELL_INTEGRATION_KEY,
];
