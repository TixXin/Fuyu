use fuyu_contracts_island as island;
use fuyu_plugin::api::service;
use fuyu_system_data::fs;

service! {
    pub trait Fs as FsV1 = "fs/v1" {
        async fn list(fs::At) -> fs::Listing;
        async fn read(fs::Read) -> fs::Contents;
        async fn write(fs::Put) -> ();
        async fn create_dir(fs::At) -> ();
        async fn rename(fs::Rename) -> ();
        async fn remove(fs::Remove) -> ();
    }
}

service! {
    pub trait Island as IslandV1 = "island/v1" {
        async fn settings(island::Settings) -> ();
    }
}

#[cfg(test)]
mod tests {
    use fuyu_plugin::api::Contract;

    fn part_of<Slim: Contract, Whole: Contract>() {
        assert_eq!(Slim::NAME, Whole::NAME);
        for method in Slim::METHODS {
            assert!(Whole::METHODS.contains(method), "{} has no method {method}", Whole::NAME);
        }
    }

    #[test]
    fn every_method_listed_here_is_in_the_contract() {
        part_of::<super::FsV1, super::fs::FsV1>();
        part_of::<super::IslandV1, super::island::IslandV1>();
    }
}
