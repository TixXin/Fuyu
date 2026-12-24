#[cfg(test)]
pub const FAULT: u8 = 0;
#[cfg(test)]
pub const OUT_OF_STACK: u8 = 0;

pub fn leave(code: u8) {
    unsafe { libc::_exit(i32::from(code)) }
}

pub fn arm() {}

#[cfg(test)]
pub fn touch_nothing() {
    unsafe { std::ptr::null_mut::<u8>().write_volatile(1) }
}
