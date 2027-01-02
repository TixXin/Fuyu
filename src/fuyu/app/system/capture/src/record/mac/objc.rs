use std::{
    ffi::{CStr, CString, c_char, c_void},
    mem::MaybeUninit,
    panic::AssertUnwindSafe,
    path::Path,
    sync::{Arc, Mutex, OnceLock, PoisonError, mpsc},
};

use app_system_base::{Error, Result};
use block2::RcBlock;
use objc2::exception::catch;

pub(crate) type Id = *mut c_void;
pub(crate) type Ref = *const c_void;

#[cfg(target_arch = "aarch64")]
pub(super) type ObjcBool = bool;
#[cfg(not(target_arch = "aarch64"))]
pub(super) type ObjcBool = i8;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct CGRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct CMTime {
    pub value: i64,
    pub timescale: i32,
    pub flags: u32,
    pub epoch: i64,
}

impl CMTime {
    pub const VALID: u32 = 1;

    pub const fn make(value: i64, timescale: i32) -> Self {
        Self {
            value,
            timescale,
            flags: Self::VALID,
            epoch: 0,
        }
    }

    pub const fn zero() -> Self {
        Self::make(0, 1_000_000_000)
    }

    pub fn to_nanos(self) -> Option<i64> {
        if self.flags & Self::VALID == 0 || self.timescale <= 0 {
            return None;
        }
        Some((i128::from(self.value) * 1_000_000_000 / i128::from(self.timescale)) as i64)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct CMSampleTimingInfo {
    pub duration: CMTime,
    pub presentation_time_stamp: CMTime,
    pub decode_time_stamp: CMTime,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct AudioStreamBasicDescription {
    pub sample_rate: f64,
    pub format_id: u32,
    pub format_flags: u32,
    pub bytes_per_packet: u32,
    pub frames_per_packet: u32,
    pub bytes_per_frame: u32,
    pub channels_per_frame: u32,
    pub bits_per_channel: u32,
    pub reserved: u32,
}

#[repr(C)]
pub(super) struct AudioBuffer {
    pub number_channels: u32,
    pub data_byte_size: u32,
    pub data: *mut c_void,
}

#[repr(C)]
pub(super) struct AudioBufferList {
    pub number_buffers: u32,
    pub buffers: [AudioBuffer; 1],
}

#[repr(C)]
struct ObjcSuper {
    receiver: Id,
    super_class: Id,
}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    pub(super) fn objc_getProtocol(name: *const c_char) -> Id;
    pub(super) fn objc_allocateClassPair(superclass: Id, name: *const c_char, extra: usize) -> Id;
    pub(super) fn objc_registerClassPair(cls: Id);
    pub(super) fn class_addMethod(
        cls: Id,
        name: Id,
        imp: *const c_void,
        types: *const c_char,
    ) -> ObjcBool;
    pub(super) fn class_addProtocol(cls: Id, protocol: Id) -> ObjcBool;
    fn objc_setAssociatedObject(
        object: Id,
        key: *const c_void,
        value: Id,
        policy: usize,
    );
    fn objc_getAssociatedObject(object: Id, key: *const c_void) -> Id;
    fn sel_registerName(name: *const c_char) -> Id;
    fn objc_msgSend();
    fn objc_msgSendSuper(sup: *const ObjcSuper, op: Id);
    #[cfg(target_arch = "x86_64")]
    fn objc_msgSend_stret();
    fn objc_retain(object: Id) -> Id;
    fn objc_release(object: Id);
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(object: Ref);
    pub(super) fn CFGetTypeID(object: Ref) -> usize;
    pub(super) fn CFArrayGetCount(array: Ref) -> isize;
    pub(super) fn CFArrayGetValueAtIndex(array: Ref, index: isize) -> Ref;
    pub(super) fn CFDictionaryGetTypeID() -> usize;
    pub(super) fn CFDictionaryGetValue(dictionary: Ref, key: Ref) -> Ref;
    pub(super) fn CFNumberGetTypeID() -> usize;
    pub(super) fn CFNumberGetValue(number: Ref, kind: isize, value: *mut c_void) -> u8;
    pub(super) fn CFBooleanGetTypeID() -> usize;
    pub(super) fn CFBooleanGetValue(boolean: Ref) -> u8;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    pub(super) static kCGWindowNumber: Ref;
    pub(super) static kCGWindowBounds: Ref;
    pub(super) static kCGWindowSharingState: Ref;
    pub(super) static kCGWindowIsOnscreen: Ref;
    pub(super) static kCGWindowOwnerPID: Ref;
    pub(super) fn CGPreflightScreenCaptureAccess() -> bool;
    pub(super) fn CGWindowListCopyWindowInfo(list: u32, window: u32) -> Ref;
    pub(super) fn CGRectMakeWithDictionaryRepresentation(
        dictionary: Ref,
        rect: *mut CGRect,
    ) -> bool;
    pub(super) fn CGDisplayCopyDisplayMode(display: u32) -> Ref;
    pub(super) fn CGDisplayModeGetPixelWidth(mode: Ref) -> usize;
    pub(super) fn CGDisplayModeGetWidth(mode: Ref) -> usize;
    pub(super) fn CGDisplayModeRelease(mode: Ref);
}

#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    pub(super) fn CMSampleBufferGetImageBuffer(sbuf: Ref) -> Ref;
    pub(super) fn CMSampleBufferGetSampleAttachmentsArray(sbuf: Ref, create: u8) -> Ref;
    pub(super) fn CMSampleBufferGetPresentationTimeStamp(sbuf: Ref) -> CMTime;
    pub(super) fn CMSampleBufferGetSampleTimingInfoArray(
        sbuf: Ref,
        count: isize,
        out: *mut CMSampleTimingInfo,
        needed: *mut isize,
    ) -> i32;
    pub(super) fn CMSampleBufferCreateCopyWithNewTiming(
        allocator: Ref,
        original: Ref,
        count: isize,
        timing: *const CMSampleTimingInfo,
        out: *mut Ref,
    ) -> i32;
    pub(super) fn CMSampleBufferGetFormatDescription(sbuf: Ref) -> Ref;
    pub(super) fn CMSampleBufferGetAudioBufferListWithRetainedBlockBuffer(
        sbuf: Ref,
        size_needed_out: *mut usize,
        list_out: *mut AudioBufferList,
        list_size: usize,
        bbuf_struct_alloc: Ref,
        bbuf_mem_alloc: Ref,
        flags: u32,
        block_out: *mut Ref,
    ) -> i32;
    pub(super) fn CMAudioFormatDescriptionGetStreamBasicDescription(
        desc: Ref,
    ) -> *const AudioStreamBasicDescription;
    pub(crate) fn CMAudioFormatDescriptionCreate(
        allocator: Ref,
        asbd: *const AudioStreamBasicDescription,
        layout_size: usize,
        layout: *const c_void,
        cookie_size: usize,
        cookie: *const c_void,
        extensions: Ref,
        out: *mut Ref,
    ) -> i32;
    pub(crate) fn CMBlockBufferCreateWithMemoryBlock(
        allocator: Ref,
        memory_block: *mut c_void,
        block_length: usize,
        block_allocator: Ref,
        custom_source: *const c_void,
        offset: usize,
        data_length: usize,
        flags: u32,
        out: *mut Ref,
    ) -> i32;
    pub(crate) fn CMBlockBufferReplaceDataBytes(
        source: *const c_void,
        dest: Ref,
        offset: usize,
        length: usize,
    ) -> i32;
    pub(crate) fn CMAudioSampleBufferCreateReadyWithPacketDescriptions(
        allocator: Ref,
        data_buffer: Ref,
        format_desc: Ref,
        num_samples: isize,
        stamp: CMTime,
        packets: *const c_void,
        out: *mut Ref,
    ) -> i32;
    fn CMClockGetHostTimeClock() -> Ref;
    fn CMClockGetTime(clock: Ref) -> CMTime;
}

unsafe extern "C" {
    fn dispatch_queue_create(label: *const c_char, attr: *const c_void) -> *mut c_void;
    fn dispatch_release(object: *mut c_void);
}

#[link(name = "Foundation", kind = "framework")]
unsafe extern "C" {}

#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {}

#[link(name = "UniformTypeIdentifiers", kind = "framework")]
unsafe extern "C" {}

pub(crate) struct Pool(*mut c_void);

impl Pool {
    pub fn enter() -> Self {
        Self(unsafe { objc_autoreleasePoolPush() })
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        unsafe { objc_autoreleasePoolPop(self.0) };
    }
}

pub(super) struct Obj(pub Id);

unsafe impl Send for Obj {}
unsafe impl Sync for Obj {}

impl Obj {
    pub fn retain(object: Id) -> Option<Self> {
        (!object.is_null()).then(|| Self(unsafe { objc_retain(object) }))
    }

    pub fn owned(object: Id) -> Option<Self> {
        (!object.is_null()).then_some(Self(object))
    }
}

impl Drop for Obj {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { objc_release(self.0) };
        }
    }
}

pub(crate) struct CfOwned(pub Ref);

unsafe impl Send for CfOwned {}
unsafe impl Sync for CfOwned {}

impl CfOwned {
    pub fn from_create(object: Ref) -> Option<Self> {
        (!object.is_null()).then_some(Self(object))
    }
}

impl Drop for CfOwned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

pub(super) struct GcdQueue(pub *mut c_void);

unsafe impl Send for GcdQueue {}
unsafe impl Sync for GcdQueue {}

impl GcdQueue {
    pub fn serial(label: &CStr) -> Option<Self> {
        let queue = unsafe { dispatch_queue_create(label.as_ptr(), std::ptr::null()) };
        (!queue.is_null()).then_some(Self(queue))
    }
}

impl Drop for GcdQueue {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { dispatch_release(self.0) };
        }
    }
}

pub(super) fn flag(value: bool) -> ObjcBool {
    #[cfg(target_arch = "aarch64")]
    {
        value
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        i8::from(value)
    }
}

pub(super) fn truthy(value: ObjcBool) -> bool {
    #[cfg(target_arch = "aarch64")]
    {
        value
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        value != 0
    }
}

pub(super) fn sel(name: &CStr) -> Id {
    unsafe { sel_registerName(name.as_ptr()) }
}

pub(super) fn class(name: &CStr) -> Option<Id> {
    let found = unsafe { objc_getClass(name.as_ptr()) };
    (!found.is_null()).then_some(found)
}

pub(super) unsafe fn msg_send_fn<F: Copy>() -> F {
    const { assert!(size_of::<F>() == size_of::<unsafe extern "C" fn()>()) };
    let ptr = objc_msgSend as unsafe extern "C" fn();
    unsafe { std::mem::transmute_copy::<unsafe extern "C" fn(), F>(&ptr) }
}

#[cfg(target_arch = "x86_64")]
pub(super) unsafe fn msg_send_stret_fn<F: Copy>() -> F {
    const { assert!(size_of::<F>() == size_of::<unsafe extern "C" fn()>()) };
    let ptr = objc_msgSend_stret as unsafe extern "C" fn();
    unsafe { std::mem::transmute_copy::<unsafe extern "C" fn(), F>(&ptr) }
}

pub(super) fn responds(target: Id, selector: &CStr) -> bool {
    if target.is_null() {
        return false;
    }
    let call: unsafe extern "C-unwind" fn(Id, Id, Id) -> ObjcBool = unsafe { msg_send_fn() };
    truthy(unsafe { call(target, sel(c"respondsToSelector:"), sel(selector)) })
}

pub(super) fn instances_respond(cls: Id, selector: &CStr) -> bool {
    if cls.is_null() {
        return false;
    }
    let call: unsafe extern "C-unwind" fn(Id, Id, Id) -> ObjcBool = unsafe { msg_send_fn() };
    truthy(unsafe { call(cls, sel(c"instancesRespondToSelector:"), sel(selector)) })
}

pub(super) fn send_id(target: Id, name: &CStr) -> Id {
    let call: unsafe extern "C-unwind" fn(Id, Id) -> Id = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name)) }
}

pub(super) fn send_bool(target: Id, name: &CStr) -> bool {
    let call: unsafe extern "C-unwind" fn(Id, Id) -> ObjcBool = unsafe { msg_send_fn() };
    truthy(unsafe { call(target, sel(name)) })
}

pub(super) fn send_usize(target: Id, name: &CStr) -> usize {
    let call: unsafe extern "C-unwind" fn(Id, Id) -> usize = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name)) }
}

pub(super) fn send_isize(target: Id, name: &CStr) -> isize {
    let call: unsafe extern "C-unwind" fn(Id, Id) -> isize = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name)) }
}

pub(super) fn send_u32(target: Id, name: &CStr) -> u32 {
    let call: unsafe extern "C-unwind" fn(Id, Id) -> u32 = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name)) }
}

pub(super) fn send_f32(target: Id, name: &CStr) -> f32 {
    let call: unsafe extern "C-unwind" fn(Id, Id) -> f32 = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name)) }
}

pub(super) fn send_at(target: Id, name: &CStr, index: usize) -> Id {
    let call: unsafe extern "C-unwind" fn(Id, Id, usize) -> Id = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name), index) }
}

#[cfg(target_arch = "aarch64")]
pub(super) fn send_rect(target: Id, name: &CStr) -> CGRect {
    let call: unsafe extern "C-unwind" fn(Id, Id) -> CGRect = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name)) }
}

#[cfg(target_arch = "x86_64")]
pub(super) fn send_rect(target: Id, name: &CStr) -> CGRect {
    let mut out = CGRect::default();
    let call: unsafe extern "C" fn(*mut CGRect, Id, Id) = unsafe { msg_send_stret_fn() };
    unsafe { call(&raw mut out, target, sel(name)) };
    out
}

pub(super) fn nsstring(text: &str) -> Option<Obj> {
    let cls = class(c"NSString")?;
    let cstr = CString::new(text).ok()?;
    let call: unsafe extern "C-unwind" fn(Id, Id, *const c_char) -> Id = unsafe { msg_send_fn() };
    Obj::retain(unsafe { call(cls, sel(c"stringWithUTF8String:"), cstr.as_ptr()) })
}

pub(super) fn nsnumber_i64(value: i64) -> Option<Obj> {
    let cls = class(c"NSNumber")?;
    let call: unsafe extern "C-unwind" fn(Id, Id, i64) -> Id = unsafe { msg_send_fn() };
    Obj::retain(unsafe { call(cls, sel(c"numberWithLongLong:"), value) })
}

pub(super) fn nsnumber_f64(value: f64) -> Option<Obj> {
    let cls = class(c"NSNumber")?;
    let call: unsafe extern "C-unwind" fn(Id, Id, f64) -> Id = unsafe { msg_send_fn() };
    Obj::retain(unsafe { call(cls, sel(c"numberWithDouble:"), value) })
}

pub(super) fn nsdictionary(pairs: &[(&str, &Obj)]) -> Option<Obj> {
    let cls = class(c"NSMutableDictionary")?;
    let dict = Obj::owned(send_id(cls, c"new"))?;
    let put: unsafe extern "C-unwind" fn(Id, Id, Id, Id) = unsafe { msg_send_fn() };
    for (k, v) in pairs {
        let key = nsstring(k)?;
        unsafe { put(dict.0, sel(c"setObject:forKey:"), v.0, key.0) };
    }
    Some(dict)
}

pub(super) fn error_text(err: Id) -> String {
    if err.is_null() {
        return "unknown macOS error".to_owned();
    }
    let desc = send_id(err, c"localizedDescription");
    if desc.is_null() {
        return "unknown macOS error".to_owned();
    }
    let utf8: unsafe extern "C-unwind" fn(Id, Id) -> *const c_char = unsafe { msg_send_fn() };
    let ptr = unsafe { utf8(desc, sel(c"UTF8String")) };
    if ptr.is_null() {
        "unknown macOS error".to_owned()
    } else {
        unsafe { CStr::from_ptr(ptr) }.to_string_lossy().into_owned()
    }
}

pub(super) fn guarded<T>(doing: &str, work: impl FnOnce() -> Result<T>) -> Result<T> {
    catch(AssertUnwindSafe(work)).unwrap_or_else(|exception| {
        let why = exception.map_or_else(
            || "unknown macOS exception".to_owned(),
            |exception| exception.to_string(),
        );
        Err(Error::failed(format!("{doing}: {why}")))
    })
}

pub(super) fn host_now_nanos() -> i64 {
    let clock = unsafe { CMClockGetHostTimeClock() };
    if clock.is_null() {
        return 0;
    }
    unsafe { CMClockGetTime(clock) }.to_nanos().unwrap_or(0)
}

pub(super) fn free_disk_bytes(path: &Path) -> Option<u64> {
    let folder = path.parent()?;
    let cstr = CString::new(folder.to_str()?).ok()?;
    let mut stat = MaybeUninit::<libc::statvfs>::uninit();
    if unsafe { libc::statvfs(cstr.as_ptr(), stat.as_mut_ptr()) } != 0 {
        return None;
    }
    let stat = unsafe { stat.assume_init() };
    Some(u64::from(stat.f_bavail).saturating_mul(stat.f_frsize))
}

const SCK_PATH: &CStr =
    c"/System/Library/Frameworks/ScreenCaptureKit.framework/ScreenCaptureKit";

struct SckHandle {
    frame_status_key: Ref,
}

unsafe impl Send for SckHandle {}
unsafe impl Sync for SckHandle {}

pub(super) fn load_sck() -> Option<Ref> {
    static SCK: OnceLock<Option<SckHandle>> = OnceLock::new();
    SCK.get_or_init(|| {
        let handle = unsafe { libc::dlopen(SCK_PATH.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };
        if handle.is_null() && class(c"SCStream").is_none() {
            return None;
        }
        let lookup = if handle.is_null() {
            libc::RTLD_DEFAULT
        } else {
            handle
        };
        let sym = unsafe { libc::dlsym(lookup, c"SCStreamFrameInfoStatus".as_ptr()) };
        let frame_status_key = if sym.is_null() {
            std::ptr::null()
        } else {
            unsafe { *(sym as *const Ref) }
        };
        class(c"SCStream").map(|_| SckHandle { frame_status_key })
    })
    .as_ref()
    .map(|h| h.frame_status_key)
}

pub(super) type OneArgBlock = RcBlock<dyn Fn(Id)>;
pub(super) type TwoArgBlock = RcBlock<dyn Fn(Id, Id)>;
pub(super) type ZeroArgBlock = RcBlock<dyn Fn()>;

pub(super) fn once_one<T: Send + 'static>(
    make: impl FnOnce(Id) -> T + Send + 'static,
) -> (OneArgBlock, mpsc::Receiver<T>) {
    let (tx, rx) = mpsc::sync_channel(1);
    let slot = Mutex::new(Some((tx, make)));
    let block = RcBlock::new(move |arg: Id| {
        if let Some((tx, make)) = slot.lock().unwrap_or_else(PoisonError::into_inner).take() {
            let _ = tx.send(make(arg));
        }
    });
    (block, rx)
}

pub(super) fn once_two<T: Send + 'static>(
    make: impl FnOnce(Id, Id) -> T + Send + 'static,
) -> (TwoArgBlock, mpsc::Receiver<T>) {
    let (tx, rx) = mpsc::sync_channel(1);
    let slot = Mutex::new(Some((tx, make)));
    let block = RcBlock::new(move |a: Id, b: Id| {
        if let Some((tx, make)) = slot.lock().unwrap_or_else(PoisonError::into_inner).take() {
            let _ = tx.send(make(a, b));
        }
    });
    (block, rx)
}

pub(super) fn once_zero() -> (ZeroArgBlock, mpsc::Receiver<()>) {
    let (tx, rx) = mpsc::sync_channel(1);
    let slot = Mutex::new(Some(tx));
    let block = RcBlock::new(move || {
        if let Some(tx) = slot.lock().unwrap_or_else(PoisonError::into_inner).take() {
            let _ = tx.send(());
        }
    });
    (block, rx)
}

const OBJC_ASSOCIATION_ASSIGN: usize = 0;

type SlotCell<T> = Arc<Mutex<Option<Arc<T>>>>;

pub(super) unsafe fn super_dealloc(this: Id) {
    if let Some(base) = class(c"NSObject") {
        let sup = ObjcSuper {
            receiver: this,
            super_class: base,
        };
        unsafe { objc_msgSendSuper(&raw const sup, sel(c"dealloc")) };
    }
}

pub(super) struct AssocSlot<T> {
    inner: SlotCell<T>,
}

impl<T> AssocSlot<T> {
    pub fn attach(target: Id, key: *const u8, value: T) -> Self {
        let inner: SlotCell<T> = Arc::new(Mutex::new(Some(Arc::new(value))));
        let raw = Box::into_raw(Box::new(Arc::clone(&inner)));
        unsafe {
            objc_setAssociatedObject(target, key.cast(), raw.cast(), OBJC_ASSOCIATION_ASSIGN);
        }
        Self { inner }
    }

    pub fn clear(&self) {
        *self.inner.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    pub unsafe fn get(target: Id, key: *const u8) -> Option<Arc<T>> {
        let ptr = unsafe { objc_getAssociatedObject(target, key.cast()) } as *const SlotCell<T>;
        if ptr.is_null() {
            return None;
        }
        unsafe { &*ptr }
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub unsafe fn release_in_dealloc(target: Id, key: *const u8) {
        let ptr = unsafe { objc_getAssociatedObject(target, key.cast()) } as *mut SlotCell<T>;
        if !ptr.is_null() {
            unsafe {
                objc_setAssociatedObject(
                    target,
                    key.cast(),
                    std::ptr::null_mut(),
                    OBJC_ASSOCIATION_ASSIGN,
                );
                drop(Box::from_raw(ptr));
            }
        }
    }
}
