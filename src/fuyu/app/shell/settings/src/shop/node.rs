use std::{collections::BTreeMap, path::PathBuf};

use futures::future::BoxFuture;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodePackage {
    pub target: String,
    pub version: String,
    pub file: String,
    pub bytes: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeFailure {
    Unsupported,
    WrongTarget,
    Unpinned,
    Revoked,
    Busy,
    Cancelled,
    Missing,
    Network,
    Archive,
    Program,
    DiskFull,
    Disk,
    Worker,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodePhase {
    Missing,
    Waiting,
    Downloading { have: u64, all: u64 },
    Importing,
    Verifying,
    Extracting,
    Ready,
    Failed(NodeFailure),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeSnapshot {
    pub package: Option<NodePackage>,
    pub phase: NodePhase,
    pub active_version: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NodePreparation {
    pub preparing: bool,
    pub retrying: bool,
    pub failure: Option<NodeFailure>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeCache {
    pub bytes: u64,
    pub installed: usize,
    pub removable: bool,
}

pub type NodeTask<T> = BoxFuture<'static, Result<T, NodeFailure>>;

pub trait NodeManager: Send + Sync + 'static {
    fn snapshot(&self) -> NodeSnapshot;

    fn preparations(&self) -> BTreeMap<String, NodePreparation>;

    fn cache(&self) -> NodeTask<NodeCache>;

    fn prepare(&self) -> NodeTask<String> {
        Box::pin(async { Err(NodeFailure::Unsupported) })
    }

    fn import(&self, archive: PathBuf) -> NodeTask<String>;

    fn remove(&self, cache: &NodeCache) -> NodeTask<()>;
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use app_kernel::Preferences;
    use futures::executor::block_on;

    use super::*;
    use crate::{Desk, Doing, Seller, Shop, Source};

    struct FakeSeller(bool);

    impl Seller for FakeSeller {
        fn shop(&self) -> Shop {
            panic!("the Node manager does not need a listing")
        }

        fn node_manager(self: Arc<Self>) -> Option<Arc<dyn NodeManager>> {
            self.0.then_some(self)
        }

        fn put(&self, _: &str, _: bool) -> Doing {
            panic!("unexpected installation")
        }

        fn check(&self) -> Doing {
            panic!("unexpected market refresh")
        }

        fn update_by_itself(&self, _: bool) -> Result<(), String> {
            unreachable!()
        }

        fn take_betas(&self, _: &str, _: bool) -> Result<(), String> {
            unreachable!()
        }

        fn turned_on(&self) {
            unreachable!()
        }
    }

    impl NodeManager for FakeSeller {
        fn snapshot(&self) -> NodeSnapshot {
            NodeSnapshot {
                package: Some(NodePackage {
                    target: "win-x64".into(),
                    version: "2.0.0".into(),
                    file: "node-v2.0.0-win-x64.zip".into(),
                    bytes: 512,
                }),
                phase: NodePhase::Ready,
                active_version: Some("1.0.0".into()),
            }
        }

        fn preparations(&self) -> BTreeMap<String, NodePreparation> {
            BTreeMap::new()
        }

        fn cache(&self) -> NodeTask<NodeCache> {
            Box::pin(async { Ok(NodeCache { bytes: 256, installed: 0, removable: true }) })
        }

        fn import(&self, archive: PathBuf) -> NodeTask<String> {
            Box::pin(async move {
                assert_eq!(archive, PathBuf::from("选好的文件.zip"));
                Ok("1.0.0".into())
            })
        }

        fn remove(&self, _: &NodeCache) -> NodeTask<()> {
            Box::pin(async { Err(NodeFailure::Busy) })
        }
    }

    #[test]
    fn desk_forwards_only_the_registered_sellers_capability_even_without_a_listing() {
        let home = tempfile::tempdir().unwrap();
        let desk = Desk::new(Preferences::open(home.path().join("settings.json")).0);
        let source: &dyn Source = &desk;
        assert!(source.node_manager().is_none());
        desk.market_ready(Arc::new(FakeSeller(false)));
        assert!(source.node_manager().is_none());
        desk.market_ready(Arc::new(FakeSeller(true)));
        let manager = source.node_manager().unwrap();
        assert_eq!(manager.snapshot().package.unwrap().bytes, 512);
        assert!(manager.preparations().is_empty());
        let active = block_on(manager.import("选好的文件.zip".into())).unwrap();
        assert_eq!(manager.snapshot().active_version, Some(active));
        let cache = block_on(manager.cache()).unwrap();
        assert!(cache.removable);
        assert_eq!(block_on(manager.remove(&cache)), Err(NodeFailure::Busy));
        desk.market_ready(Arc::new(FakeSeller(false)));
        assert!(source.node_manager().is_none());
    }
}
