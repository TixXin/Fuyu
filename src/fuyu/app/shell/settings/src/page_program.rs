use app_kernel::Plugin;

use crate::NodeTask;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageFiles {
    pub version: Option<String>,
    pub bytes: u64,
    pub users: usize,
    pub is_running: bool,
    pub is_downloading: bool,
}

pub trait PageProgram: Send + Sync + 'static {
    fn lets(&self, plugin: &Plugin) -> bool;

    fn files(&self) -> NodeTask<PageFiles>;

    fn remove(&self) -> NodeTask<()>;
}
