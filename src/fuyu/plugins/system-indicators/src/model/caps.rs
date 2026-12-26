pub const ON_ALERT_MS: u64 = 1500;
pub const OFF_ALERT_MS: u64 = 900;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    Flash,
    Badge,
    #[default]
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Key,
    Wake,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    pub mode: Mode,
    pub off_alert: bool,
    pub badge_click: bool,
    pub password_warn: bool,
    pub num_lock: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            mode: Mode::Both,
            off_alert: true,
            badge_click: true,
            password_warn: true,
            num_lock: false,
        }
    }
}

pub fn alert_ms(on: bool) -> u64 {
    if on { ON_ALERT_MS } else { OFF_ALERT_MS }
}

pub fn flashes(on: bool, source: Source, config: Config) -> bool {
    source == Source::Key && config.mode != Mode::Badge && (on || config.off_alert)
}

pub fn flashes_num_lock(on: bool, source: Source, config: Config, mac: bool) -> bool {
    !mac && config.num_lock && source == Source::Key && (on || config.off_alert)
}

pub fn shows_badge(on: bool, config: Config) -> bool {
    on && config.mode != Mode::Flash
}

pub fn warns_password(on: bool, in_password_field: bool, config: Config, mac: bool) -> bool {
    !mac && on && in_password_field && config.password_warn
}
