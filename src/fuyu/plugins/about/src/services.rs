use fuyu_plugin::api::service;
use fuyu_system_base::{blob, timer};
use fuyu_system_data::fs;
use fuyu_system_image::image;
use fuyu_system_input::clipboard;
use fuyu_system_integration::shell;
use fuyu_system_legacy as legacy;
use fuyu_system_net::net;

service! {
    pub trait Net as NetV1 = "net/v1" {
        stream fn request(net::Request) -> net::Chunk, within 3600;
    }
}

service! {
    pub trait Fs as FsV1 = "fs/v1" {
        async fn read(fs::Read) -> fs::Contents;
        async fn write(fs::Put) -> ();
        async fn create_dir(fs::At) -> ();
        async fn remove(fs::Remove) -> ();
    }
}

service! {
    pub trait Image as ImageV1 = "image/v1" {
        async fn run(image::Run) -> image::Made;
    }
}

service! {
    pub trait Blob as BlobV1 = "blob/v1" {
        async fn release(blob::Id) -> bool;
    }
}

service! {
    pub trait Clipboard as ClipboardV1 = "clipboard/v1" {
        async fn write(clipboard::Write) -> ();
    }
}

service! {
    pub trait ShellIntegration as ShellIntegrationV1 = "shell-integration/v1" {
        async fn open(shell::Open) -> ();
    }
}

service! {
    pub trait Legacy as LegacyV1 = "legacy/v1" {
        async fn settings(legacy::Wanted) -> legacy::Settings;
    }
}

service! {
    pub trait Timer as TimerV1 = "timer/v1" {
        async fn wait(timer::Wait) -> (), within 3600;
    }
}

#[cfg(test)]
mod tests {
    use fuyu_plugin::api::Contract;

    fn part_of<Slim: Contract, Whole: Contract>() {
        assert_eq!(Slim::NAME, Whole::NAME);
        for method in Slim::METHODS {
            assert!(Whole::METHODS.contains(method), "{} has no method {method}", Whole::NAME);
            let waits = |all: &[(&str, u32)]| all.iter().find(|(name, _)| name == method).map(|(_, secs)| *secs);
            assert_eq!(waits(Slim::WITHIN), waits(Whole::WITHIN), "{} {method}", Whole::NAME);
        }
        for event in Slim::EVENTS {
            assert!(Whole::EVENTS.contains(event), "{} has no event {event}", Whole::NAME);
        }
    }

    #[test]
    fn every_method_listed_here_is_in_the_contract() {
        part_of::<super::NetV1, super::net::NetV1>();
        part_of::<super::FsV1, super::fs::FsV1>();
        part_of::<super::ImageV1, super::image::ImageV1>();
        part_of::<super::BlobV1, super::blob::BlobV1>();
        part_of::<super::ClipboardV1, super::clipboard::ClipboardV1>();
        part_of::<super::ShellIntegrationV1, super::shell::ShellIntegrationV1>();
        part_of::<super::LegacyV1, super::legacy::LegacyV1>();
        part_of::<super::TimerV1, super::timer::TimerV1>();
    }
}
