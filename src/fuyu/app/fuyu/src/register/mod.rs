mod win;

#[cfg(test)]
mod tests;

use std::{ffi::OsString, io, path::Path};

use app_system_base::confine::USER_HOME;

const LINKS: &str = r"Software\Classes\fuyu";
const LINKS_COMMAND: &str = r"Software\Classes\fuyu\shell\open\command";
const ACTIONS: &str = r"Software\Classes\Fuyu.ActionFile";
const ACTIONS_COMMAND: &str = r"Software\Classes\Fuyu.ActionFile\shell\open\command";
const ACTIONS_ID: &str = "Fuyu.ActionFile";
const OLD_JSON_OFFER: &str = r"Software\Classes\.json\OpenWithProgids";

pub trait Classes {
    fn read(&self, key: &str, name: &str) -> Option<String>;
    fn write(&self, key: &str, name: &str, value: &str) -> io::Result<()>;
    fn remove_value(&self, key: &str, name: &str) -> io::Result<()>;
    fn remove_key(&self, key: &str) -> io::Result<()>;
    fn announce(&self);
}

fn command(program: &Path) -> String {
    format!("\"{}\" \"%1\"", program.display())
}

fn opens(classes: &dyn Classes, key: &str, command: &str) -> bool {
    classes.read(key, "").as_deref() == Some(command)
}

pub fn offer(classes: &dyn Classes, program: &Path) -> io::Result<()> {
    if classes.read(OLD_JSON_OFFER, ACTIONS_ID).is_some() {
        classes.remove_value(OLD_JSON_OFFER, ACTIONS_ID)?;
        classes.announce();
    }
    let command = command(program);
    if !opens(classes, LINKS_COMMAND, &command) {
        classes.write(LINKS, "", "URL:Fuyu Protocol")?;
        classes.write(LINKS, "URL Protocol", "")?;
        classes.write(LINKS_COMMAND, "", &command)?;
    }
    if !opens(classes, ACTIONS_COMMAND, &command) {
        classes.write(ACTIONS, "", "Fuyu Action")?;
        classes.write(ACTIONS_COMMAND, "", &command)?;
    }
    Ok(())
}

pub fn forget(classes: &dyn Classes, program: &Path) -> io::Result<()> {
    let command = command(program);
    if opens(classes, LINKS_COMMAND, &command) {
        classes.remove_key(LINKS)?;
    }
    if opens(classes, ACTIONS_COMMAND, &command) {
        classes.remove_value(OLD_JSON_OFFER, ACTIONS_ID)?;
        classes.remove_key(ACTIONS)?;
    }
    Ok(())
}

fn pretending(read: impl Fn(&str) -> Option<OsString>) -> bool {
    read(USER_HOME).is_some_and(|home| !home.is_empty())
}

pub fn offer_later() {
    if pretending(|name| std::env::var_os(name)) {
        log::info!("a pretend home is set, so nothing is registered");
        return;
    }
    let offer = || match std::env::current_exe().and_then(|program| offer(&win::CurrentUser, &program)) {
        Ok(()) => log::info!("links and action files open with this program"),
        Err(error) => log::warn!("links and action files are not registered: {error}"),
    };
    if let Err(error) = std::thread::Builder::new().name("registration".into()).spawn(offer) {
        log::warn!("links and action files are not registered: {error}");
    }
}

pub fn forget_this_program() {
    if pretending(|name| std::env::var_os(name)) {
        return;
    }
    if let Err(error) = std::env::current_exe().and_then(|program| forget(&win::CurrentUser, &program)) {
        log::warn!("links stay registered: {error}");
    }
}
