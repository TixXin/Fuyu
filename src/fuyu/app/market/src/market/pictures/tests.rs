use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use app_kernel::Which;
use app_system_net::{DataFolder, Net};
use serde_json::{Value, json};

use super::*;
use crate::{
    fake::{World, quick},
    market::{
        Place, Setup,
        index::Index,
        seal::Document,
    },
};

const ID: &str = "@fuyu/b";

fn picture(more: Value) -> Value {
    let mut all = json!({ "url": "https://example.com/a.png", "sha256": "2".repeat(64), "size": 10, "width": 640, "height": 360 });
    all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    all
}

fn index(pictures: &Value, hosts: Hosts) -> Index {
    let version = json!({
        "version": "1.0.0", "repository": "https://github.com/TixXin/fuyu", "commit": "0".repeat(40),
        "url": "https://example.com/b.fuyu", "sha256": "1".repeat(64), "size": 10,
        "publishedAt": "2026-12-01T00:00:00Z", "title": { "zh": "乙", "en": "B" },
        "summary": { "zh": "乙", "en": "B" }, "icon": "puzzle", "pictures": pictures,
    });
    let text = json!({
        "format": 4, "serial": 5, "generatedAt": "2026-12-20T00:00:00Z", "expires": "2026-12-30T00:00:00Z",
        "revokedSerial": 1,
        "plugins": [{ "id": ID, "publisher": { "github": "TixXin", "official": true }, "versions": [version] }],
    });
    Index::read(text.to_string().as_bytes(), hosts).unwrap()
}

fn read(pictures: &Value) -> Vec<Picture> {
    index(pictures, Hosts::Any).get(ID).unwrap().releases[0].pictures.clone()
}

#[test]
fn a_picture_written_wrong_is_skipped_and_the_version_stays() {
    let wrong = [
        json!(null),
        json!("a.png"),
        json!({ "url": "https://example.com/a.png" }),
        picture(json!({ "url": "http://example.com/a.png" })),
        picture(json!({ "sha256": "2" })),
        picture(json!({ "size": 0 })),
        picture(json!({ "size": FILE_MOST + 1 })),
        picture(json!({ "width": 0 })),
        picture(json!({ "width": SIDE_MOST + 1 })),
        picture(json!({ "width": 8000, "height": 8000 })),
    ];
    for one in wrong {
        assert_eq!(read(&json!([one, picture(json!({}))])).len(), 1, "{one}");
    }
    for none in [json!(null), json!({}), json!("a"), json!([])] {
        assert!(read(&none).is_empty(), "{none}");
    }
}

#[test]
fn no_more_than_three_pictures_are_listed() {
    let all: Vec<_> = (1..=5).map(|width| picture(json!({ "width": width }))).collect();
    let widths: Vec<_> = read(&json!(all)).iter().map(|one| one.width).collect();
    assert_eq!(widths, [1, 2, 3]);
}

#[test]
fn the_oldest_pictures_go_when_there_are_too_many_bytes() {
    let folder = tempfile::tempdir().unwrap();
    for (name, age) in [("old", 30), ("middle", 20), ("new", 10)] {
        let place = folder.path().join(name);
        fs::write(&place, [0; 10]).unwrap();
        let file = fs::File::options().write(true).open(&place).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(age)).unwrap();
    }
    trim(folder.path(), 25);
    let mut left: Vec<_> = fs::read_dir(folder.path()).unwrap().flatten().map(|one| one.file_name()).collect();
    left.sort();
    assert_eq!(left, ["middle", "new"]);
}

fn served(body: &'static [u8]) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/a.png", listener.local_addr().unwrap());
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            count.fetch_add(1, Ordering::SeqCst);
            let mut request = [0; 4096];
            let _ = stream.read(&mut request);
            let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            let _ = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(body));
        }
    });
    (url, asked)
}

async fn market(pictures: &Value) -> (World, Arc<Market>) {
    let world = World::at(Arc::new(tempfile::tempdir().unwrap()), Arc::default(), quick());
    world.kernel.start(Which::Nothing).await;
    let sources = Arc::new(DataFolder(Arc::new(|_| std::path::PathBuf::new())));
    let market = Market::open(Setup {
        kernel: Arc::clone(&world.kernel),
        net: Net::new("offline-test", sources, Arc::new(|_| {})),
        data: world.home.path(),
        place: Place { folder: "https://example.invalid".into(), mirrors: Vec::new(), hosts: Hosts::AlsoThisMachine, ..Place::default() },
        version: "1.0.0",
        now: || 0,
        locale: Box::new(|| "zh".into()),
        tell: Box::new(|| {}),
    })
    .unwrap();
    market.now().index = Some(Arc::new(index(pictures, Hosts::AlsoThisMachine)));
    (world, market)
}

#[tokio::test]
async fn a_picture_is_fetched_once_and_one_that_does_not_match_is_thrown_away() {
    const BODY: &[u8] = b"a picture";
    let (url, asked) = served(BODY);
    let good = picture(json!({ "url": url, "sha256": sha256(BODY), "size": BODY.len() }));
    let (world, open) = market(&json!([good])).await;
    assert_eq!(open.picture(ID, &sha256(BODY)).await.unwrap(), BODY);
    assert_eq!(open.picture(ID, &sha256(BODY)).await.unwrap(), BODY);
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    assert!(open.picture(ID, &"3".repeat(64)).await.is_err());
    assert!(open.picture("@fuyu/other", &sha256(BODY)).await.is_err());

    let wrong = picture(json!({ "url": url, "sha256": "4".repeat(64), "size": BODY.len() }));
    let (other, open) = market(&json!([wrong])).await;
    assert!(open.picture(ID, &"4".repeat(64)).await.is_err());
    let kept = open.kept.pictures();
    assert!(!kept.join("4".repeat(64)).exists());
    assert_eq!(fs::read_dir(kept).unwrap().count(), 0);
    drop((world, other));
}
