use app_system_base::{Error, Result};
use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR},
        System::Registry::{
            HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW,
            RegGetValueW, RegSetKeyValueW,
        },
        UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify},
    },
    core::HSTRING,
};

use super::Remember;

const CLASS: &str = "Fuyu.ActionFile";
const COMMAND: &str = r"Software\Classes\Fuyu.ActionFile\shell\open\command";
const LINKS: &str = r"Software\Classes\fuyu";

fn check(status: WIN32_ERROR) -> Result<()> {
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(Error::failed(
            std::io::Error::from_raw_os_error(status.0.cast_signed()).to_string(),
        ))
    }
}

fn missing(status: WIN32_ERROR) -> bool {
    status == ERROR_FILE_NOT_FOUND || status == ERROR_PATH_NOT_FOUND
}

fn read(root: HKEY, path: &str, name: &str) -> Result<Option<String>> {
    let mut text = vec![0u16; 32768];
    let mut size = (text.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(path),
            &HSTRING::from(name),
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if missing(status) {
        return Ok(None);
    }
    check(status)?;
    Ok(Some(
        String::from_utf16_lossy(&text[..size as usize / 2])
            .trim_end_matches('\0')
            .to_owned(),
    ))
}

fn write(path: &str, name: &str, value: &str) -> Result<()> {
    let wide: Vec<_> = value.encode_utf16().chain([0]).collect();
    check(unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(path),
            &HSTRING::from(name),
            REG_SZ.0,
            Some(wide.as_ptr().cast()),
            (wide.len() * 2) as u32,
        )
    })
}

fn offer(ext: &str) -> String {
    format!(r"Software\Classes\{ext}\OpenWithProgids")
}

fn changed() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
}

pub(super) fn register(owner: &str, types: &[String], remember: &Remember) -> Result<()> {
    let exe = std::env::current_exe().map_err(|e| Error::failed(e.to_string()))?;
    let command = format!(r#""{}" "%1""#, exe.display());
    if read(HKEY_CURRENT_USER, COMMAND, "")?.as_deref() != Some(command.as_str()) {
        return Err(Error::unsupported(
            "this copy is not the registered Fuyu application",
        ));
    }
    if types.is_empty() {
        let target = r"fuyu\shell\open\command";
        if read(HKEY_CLASSES_ROOT, target, "")?.is_some_and(|old| old != command) {
            return Err(Error::busy("another program handles fuyu links"));
        }
        write(&format!(r"{LINKS}\shell\open\command"), "", &command)?;
        write(LINKS, "URL Protocol", "")?;
    } else {
        let mut added = Vec::new();
        for ext in types {
            let result = add(owner, ext, &command, remember);
            match result {
                Ok(true) => added.push(ext.as_str()),
                Ok(false) => {}
                Err(error) => {
                    for ext in added {
                        let _ = undo(ext, &command);
                    }
                    return Err(error);
                }
            }
        }
    }
    changed();
    Ok(())
}

fn add(owner: &str, ext: &str, command: &str, remember: &Remember) -> Result<bool> {
    let path = offer(ext);
    if read(HKEY_CURRENT_USER, &path, CLASS)?.is_some() {
        return Ok(false);
    }
    remember(owner, ext, command)?;
    write(&path, CLASS, "")?;
    Ok(true)
}

pub(super) fn undo(ext: &str, command: &str) -> Result<()> {
    let path = offer(ext);
    if read(HKEY_CURRENT_USER, COMMAND, "")?.as_deref() != Some(command)
        || read(HKEY_CURRENT_USER, &path, CLASS)?.as_deref() != Some("")
    {
        return Ok(());
    }
    let status = unsafe {
        RegDeleteKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(path),
            &HSTRING::from(CLASS),
        )
    };
    if !missing(status) {
        check(status)?;
        changed();
    }
    Ok(())
}
