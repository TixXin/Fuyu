use app_system_base::{Result, subscription::Subscription};

pub type SleepCallback = Box<dyn Fn() + Send + Sync>;

pub trait SleepWatch: Send + Sync {
    fn watch(&self, on_sleep: SleepCallback) -> Result<Subscription>;
}

impl<F> SleepWatch for F
where
    F: Fn(SleepCallback) -> Result<Subscription> + Send + Sync,
{
    fn watch(&self, on_sleep: SleepCallback) -> Result<Subscription> {
        self(on_sleep)
    }
}
