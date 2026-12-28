use windows::{
    core::HSTRING,
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND},
        System::Registry::{RegDeleteKeyValueW, RegDeleteTreeW, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER},
        UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST},
    },
};

use super::registry::{subkey_names, value_names};

const CLASSES: &str = r"Software\Classes";

pub fn read_string(subkey: &str, name: &str) -> Option<String> {
    super::registry::read_string(HKEY_CURRENT_USER, subkey, name)
}

pub fn set_string(subkey: &str, name: &str, data: &str) -> Result<(), String> {
    super::url_protocol::write(subkey, name, data)
}

pub fn delete_value(subkey: &str, name: &str) -> Result<(), String> {
    let (subkey_text, name_text) = (HSTRING::from(subkey), HSTRING::from(name));
    let result = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &subkey_text, &name_text) };
    missing_is_fine(result, &format!(r"HKCU\{subkey}"))
}

pub fn delete_tree(subkey: &str) -> Result<(), String> {
    let subkey_text = HSTRING::from(subkey);
    let result = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &subkey_text) };
    missing_is_fine(result, &format!(r"HKCU\{subkey}"))
}

pub fn extension_class_keys() -> Vec<String> {
    subkey_names(HKEY_CURRENT_USER, CLASSES)
        .into_iter()
        .filter(|name| name.starts_with('.') && name.len() > 1)
        .map(|name| format!(r"{CLASSES}\{name}"))
        .collect()
}

pub fn class_default(class: &str) -> Option<String> {
    super::registry::read_string(HKEY_CLASSES_ROOT, class, "")
}

pub fn class_values(class: &str) -> Vec<String> {
    value_names(HKEY_CLASSES_ROOT, class)
}

pub fn class_subkeys(class: &str) -> Vec<String> {
    subkey_names(HKEY_CLASSES_ROOT, class)
}

pub fn announce_file_types_changed() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

fn missing_is_fine(result: windows::Win32::Foundation::WIN32_ERROR, what: &str) -> Result<(), String> {
    if result == ERROR_FILE_NOT_FOUND || result == ERROR_PATH_NOT_FOUND {
        return Ok(());
    }
    result.ok().map_err(|error| format!("Could not delete {what}: {error}"))
}
