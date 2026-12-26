use windows::Win32::Globalization::GetUserDefaultUILanguage;

const FAMILY: u16 = 0x3ff;
const CHINESE: u16 = 0x04;

pub fn speaks_chinese() -> bool {
    unsafe { GetUserDefaultUILanguage() & FAMILY == CHINESE }
}
