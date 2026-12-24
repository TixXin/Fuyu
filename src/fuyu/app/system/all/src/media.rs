use std::{path::PathBuf, sync::Arc};

use app_kernel::Kernel;
use app_system_base::blob::Blobs;
use app_system_sound::media::{Device, Media, MediaService, System};
use fuyu_system_sound::media_session::MediaSessionV1;

pub fn media(kernel: &Kernel, blobs: Blobs, resources: Option<PathBuf>) -> Result<(), String> {
    #[cfg(windows)]
    let device = {
        drop(resources);
        System::default()
    };
    #[cfg(not(windows))]
    let device = System::new(resources);
    register(kernel, blobs, Arc::new(device))
}

fn register(kernel: &Kernel, blobs: Blobs, device: Arc<dyn Device>) -> Result<(), String> {
    let media = Arc::new(Media::new(device));
    kernel.system(
        "media-session",
        |_| {},
        move |ctx| {
            let watched = Arc::clone(&media);
            ctx.provide::<MediaSessionV1>(Arc::new(MediaService::new(media, blobs)))
                .state(MediaSessionV1::sessions(), move |_, (), out| {
                    watched.watch(out)
                });
            Ok(())
        },
    )
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{Mutex, mpsc},
        time::Duration,
    };

    use app_system_base::{Error, place::DataDir, test_dir::TestDir};
    use app_system_sound::media::{
        Act, Found, Hear, Output, Players, Playing, Program, Signal, Song, Trouble,
    };
    use fuyu_system_base::{Caller, blob::BlobV1, blob::Id};
    use fuyu_system_sound::media_session::{Can, Key, Playback, Target, Track};

    use super::*;
    use crate::{base_tests::kernel, blob};

    #[derive(Clone, Default)]
    struct OnePlayer {
        done: Arc<Mutex<Vec<Act>>>,
        hear: Arc<Mutex<Option<Hear>>>,
    }

    impl Players for OnePlayer {
        fn list(&mut self) -> Result<Vec<Found>, Trouble> {
            Ok(vec![Found {
                key: 1,
                app: "player.exe".into(),
                current: true,
            }])
        }

        fn song(&mut self, _: u64) -> Result<Song, Trouble> {
            Ok(Song {
                track: Track {
                    title: "A made-up song".into(),
                    ..Track::default()
                },
                artwork: true,
            })
        }

        fn playing(&mut self, _: u64) -> Result<Playing, Trouble> {
            let paused = self.done.lock().unwrap().contains(&Act::PlayPause);
            Ok(Playing {
                playback: if paused {
                    Playback::Paused
                } else {
                    Playback::Playing
                },
                can: Can {
                    play_pause: true,
                    ..Can::default()
                },
                shuffle: None,
                repeat: None,
                rate: 1.0,
                timeline: None,
            })
        }

        fn picture(&mut self, _: u64) -> Result<Option<Vec<u8>>, Trouble> {
            Ok(Some(vec![1, 2, 3]))
        }

        fn act(&mut self, key: u64, act: Act) -> Result<bool, Trouble> {
            self.done.lock().unwrap().push(act);
            if let Some(hear) = &*self.hear.lock().unwrap() {
                hear(Signal::Playing(key));
            }
            Ok(true)
        }
    }

    impl Device for OnePlayer {
        fn open(&self, hear: Hear) -> Result<Box<dyn Players>, Trouble> {
            *self.hear.lock().unwrap() = Some(hear);
            Ok(Box::new(self.clone()))
        }

        fn press(&self, _: Key) -> Result<(), Error> {
            Ok(())
        }

        fn outputs(&self) -> Result<Vec<Output>, Error> {
            Ok(Vec::new())
        }

        fn programs(&self) -> Result<Vec<Program>, Error> {
            Ok(Vec::new())
        }
    }

    #[test]
    fn the_players_register_once_and_are_heard_and_controlled_through_the_kernel() {
        let dir = TestDir::new("system-all-media");
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_time()
            .build()
            .expect("a runtime");
        let kernel = kernel(&dir, &runtime);
        let root = dir.path().join("data");
        let folder = root.clone();
        let data_dir: DataDir = Arc::new(move |plugin: &str| folder.join(plugin));
        let blobs = blob(&kernel, root.join("blobs"), data_dir).expect("blobs");
        let device = OnePlayer::default();
        register(&kernel, blobs.clone(), Arc::new(device.clone())).expect("registered");
        let again = media(&kernel, blobs, None).expect_err("registered twice");
        assert!(again.ends_with("is already there"), "{again}");

        let (tell, told) = mpsc::channel();
        let listening = kernel
            .listen(MediaSessionV1::sessions(), &(), move |all| {
                let _ = tell.send(all);
            })
            .expect("listening");
        let next = || told.recv_timeout(Duration::from_secs(10)).expect("a state");
        let first = next();
        assert!(first.known);
        assert_eq!(first.sessions[0].track.title, "A made-up song");
        assert_eq!(first.sessions[0].playback, Playback::Playing);

        let service = kernel.service::<MediaSessionV1>();
        let target = || Target {
            id: "player.exe".into(),
        };
        runtime
            .block_on(service.play_pause(Caller::default(), target()))
            .expect("done");
        assert_eq!(next().sessions[0].playback, Playback::Paused);
        let refused = runtime
            .block_on(service.next(Caller::default(), target()))
            .expect_err("refused");
        assert_eq!(refused.code, "unsupported");
        let cover = runtime
            .block_on(service.artwork(Caller::default(), target()))
            .expect("asked")
            .expect("a cover");
        let size = runtime
            .block_on(
                kernel
                    .service::<BlobV1>()
                    .size(Caller::default(), Id { id: cover.blob }),
            )
            .expect("held");
        assert_eq!((cover.size, size), (3, 3));
        drop(listening);
    }
}
