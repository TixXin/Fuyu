pub(crate) use fuyu_kernel::plugin_kernel::worker::{Stop, Waker, Worker};

impl super::builtins::Background for Worker {
    fn start(&self) -> Result<(), String> {
        Worker::start(self)
    }

    fn stop(&self) {
        Worker::stop(self);
    }

    fn running(&self) -> bool {
        Worker::running(self)
    }
}
