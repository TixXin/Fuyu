use app_shell_settings::Phone;
use app_system_all::{Paired, Phones};

pub const OFFERED: bool = false;

pub struct Allowed(pub Phones);

fn day(ms: u64) -> String {
    let at = i64::try_from(ms).ok().and_then(|ms| jiff::Timestamp::from_millisecond(ms).ok());
    at.map(|at| at.to_zoned_datetime(jiff::tz::TimeZone::system()).strftime("%Y-%m-%d").to_string()).unwrap_or_default()
}

fn shown(phone: Paired) -> Phone {
    let (fingerprint, since) = (phone.fingerprint(), day(phone.first_ms));
    Phone { public: phone.public, name: phone.name, fingerprint, since, may_allow: phone.may_allow }
}

impl app_shell_settings::Phones for Allowed {
    fn list(&self) -> Vec<Phone> {
        let listed = self.0.list().inspect_err(|error| log::warn!("which phones may allow is not known: {error}"));
        listed.unwrap_or_default().into_iter().map(shown).collect()
    }

    fn let_allow(&self, public: &str, may: bool) -> Result<(), String> {
        self.0.let_allow(public, may)
    }
}
