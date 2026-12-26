use windows::Win32::{
    Foundation::EXCEPTION_STACK_OVERFLOW,
    System::{
        Diagnostics::Debug::{
            AddVectoredExceptionHandler, EXCEPTION_POINTERS, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode, SetUnhandledExceptionFilter,
        },
        Threading::{GetCurrentProcess, TerminateProcess},
    },
};

pub const FAULT: u8 = 102;
pub const OUT_OF_STACK: u8 = 103;

pub fn leave(code: u8) {
    drop(unsafe { TerminateProcess(GetCurrentProcess(), u32::from(code)) });
}

unsafe extern "system" fn fault(_: *const EXCEPTION_POINTERS) -> i32 {
    leave(FAULT);
    1
}

unsafe extern "system" fn out_of_stack(about: *mut EXCEPTION_POINTERS) -> i32 {
    if unsafe { (*(*about).ExceptionRecord).ExceptionCode } == EXCEPTION_STACK_OVERFLOW {
        leave(OUT_OF_STACK);
    }
    0
}

pub fn arm() {
    unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        SetUnhandledExceptionFilter(Some(fault));
        AddVectoredExceptionHandler(1, Some(out_of_stack));
    }
}

#[cfg(test)]
pub fn touch_nothing() {
    unsafe { std::ptr::null_mut::<u8>().write_volatile(1) }
}
