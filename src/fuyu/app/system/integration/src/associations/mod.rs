#[cfg(target_os = "macos")]
mod mac;
#[cfg(any(windows, test))]
mod open_with;
#[cfg(windows)]
mod win;

use std::sync::{Arc, Mutex, PoisonError};

use app_system_base::{Error, Result, confine::USER_HOME, contract::Caller, reply::owner};
use fuyu_system_integration::shell::valid_types;

use crate::Shell;

pub type Declared = Arc<dyn Fn(&str, Option<&str>) -> bool + Send + Sync>;
pub type Remember = Arc<dyn Fn(&str, &str, &str) -> Result<()> + Send + Sync>;

pub(crate) struct Associations {
    declared: Declared,
    remember: Remember,
    writing: Mutex<()>,
}

pub(crate) enum Offer {
    Scheme(String),
    Types(Vec<String>),
}

impl Offer {
    fn checked(self, caller: &Caller, declared: &Declared) -> Result<Vec<String>> {
        if !caller.by_user || owner(caller).is_empty() {
            return Err(Error::unsupported("registration requires a user action"));
        }
        let types = match self {
            Self::Scheme(name) if name.eq_ignore_ascii_case("fuyu") => Vec::new(),
            Self::Scheme(_) => return Err(Error::unsupported("the host only accepts fuyu links")),
            Self::Types(mut types) => {
                if !valid_types(&types) {
                    return Err(Error::invalid("invalid file types"));
                }
                for ext in &mut types {
                    ext.make_ascii_lowercase();
                    if crate::open::executable_extension(&ext[1..]) {
                        return Err(Error::invalid("cannot register executable files"));
                    }
                    if ext == ".json" {
                        return Err(Error::invalid("cannot register .json files"));
                    }
                }
                types.sort();
                types.dedup();
                types
            }
        };
        let plugin = owner(caller);
        let matches = if types.is_empty() {
            declared(plugin, None)
        } else {
            types.iter().all(|ext| declared(plugin, Some(ext)))
        };
        if !matches {
            return Err(Error::unsupported("no active command for this association"));
        }
        Ok(types)
    }
}

fn real_desktop() -> Result<()> {
    if [USER_HOME, "FUYU_NEXT_HOME"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|v| !v.is_empty()))
    {
        return Err(Error::unsupported(
            "registration is disabled in a test home",
        ));
    }
    Ok(())
}

impl Shell {
    pub fn with_associations(mut self, declared: Declared, remember: Remember) -> Self {
        self.associations = Some(Arc::new(Associations {
            declared,
            remember,
            writing: Mutex::new(()),
        }));
        self
    }

    pub(crate) fn offer(&self, caller: Caller, offer: Offer) -> Result<()> {
        let state = self
            .associations
            .as_ref()
            .ok_or_else(|| Error::unsupported("no registration"))?;
        let _guard = state.writing.lock().unwrap_or_else(PoisonError::into_inner);
        let types = offer.checked(&caller, &state.declared)?;
        real_desktop()?;
        #[cfg(windows)]
        return win::register(owner(&caller), &types, &state.remember);
        #[cfg(target_os = "macos")]
        {
            let _ = &state.remember;
            mac::register(&types)
        }
    }

    pub fn undo_association(&self, ext: &str, command: &str) -> Result<()> {
        let state = self
            .associations
            .as_ref()
            .ok_or_else(|| Error::unsupported("no registration"))?;
        let _guard = state.writing.lock().unwrap_or_else(PoisonError::into_inner);
        real_desktop()?;
        if !valid_types(&[ext.to_owned()]) {
            return Err(Error::invalid("invalid association receipt"));
        }
        #[cfg(windows)]
        return win::undo(ext, command);
        #[cfg(target_os = "macos")]
        {
            let _ = command;
            Ok(())
        }
    }

    pub fn withdraw_unfit_association(&self, ext: &str) -> Result<bool> {
        let state = self
            .associations
            .as_ref()
            .ok_or_else(|| Error::unsupported("no registration"))?;
        let _guard = state.writing.lock().unwrap_or_else(PoisonError::into_inner);
        real_desktop()?;
        if !valid_types(&[ext.to_owned()]) {
            return Err(Error::invalid("invalid association receipt"));
        }
        #[cfg(windows)]
        return win::withdraw_unfit(ext);
        #[cfg(target_os = "macos")]
        Ok(false)
    }
}

#[cfg(test)]
mod tests;
