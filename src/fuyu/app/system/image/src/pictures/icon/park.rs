use std::thread;

pub(crate) struct Home;

impl Drop for Home {
    fn drop(&mut self) {}
}

pub(crate) struct Bell(thread::Thread);

impl Bell {
    pub(crate) fn ring(&self) {
        self.0.unpark();
    }
}

pub(crate) fn settle() -> (Home, Bell) {
    (Home, Bell(thread::current()))
}

pub(crate) fn sleep() {
    thread::park();
}
