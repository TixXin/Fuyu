use std::thread;

pub(crate) struct Bell(thread::Thread);

impl Bell {
    pub(crate) fn ring(&self) {
        self.0.unpark();
    }
}

pub(crate) fn settle() -> ((), Bell) {
    ((), Bell(thread::current()))
}

pub(crate) fn sleep() {
    thread::park();
}
