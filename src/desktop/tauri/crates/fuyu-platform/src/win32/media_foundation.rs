use windows::{
    core::{w, Result, PCWSTR},
    Win32::{
        Media::MediaFoundation::{MFStartup, MFSTARTUP_FULL, MF_VERSION},
        System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
    },
};

pub(super) fn startup() -> Result<()> {
    load(w!("mfplat.dll"))?;
    load(w!("mfreadwrite.dll"))?;
    unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) }
}

fn load(name: PCWSTR) -> Result<()> {
    unsafe { LoadLibraryExW(name, None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.map(|_| ())
}
