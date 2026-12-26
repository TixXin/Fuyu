use std::{
    fs,
    sync::{Arc, Mutex},
};

use app_system_base::{
    Code,
    blob::Blobs,
    path::to_slash,
    place::{DataDir, Places},
    test_dir::TestDir,
    trace::{Trace, Tracer},
};
#[cfg(windows)]
use fuyu_system_image::image::IconOf;
use fuyu_system_image::{
    Bytes, Rect, Source,
    image::{
        Axis, Blur, Color, Direction, Fill, Format, Layer, Mosaic, Output, Padding, Probe, Resize,
        Run, Step, Stitch, Thumbnail, Turn,
    },
};
use image::{Rgba, RgbaImage};

use super::{Pictures, encode::encode};
use crate::load::{Loader, decode};

const RED: [u8; 4] = [200, 30, 30, 255];
const BLUE: [u8; 4] = [30, 30, 200, 255];

struct Desk {
    dir: TestDir,
    pictures: Pictures,
    blobs: Blobs,
    traced: Arc<Mutex<Vec<String>>>,
}

fn desk() -> Desk {
    let dir = TestDir::new("image");
    let traced = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&traced);
    let data: DataDir = {
        let root = dir.join("data");
        Arc::new(move |plugin: &str| root.join(plugin))
    };
    let tracer: Tracer = Arc::new(move |trace: Trace| heard.lock().unwrap().push(trace.detail));
    let places = Places::new(Arc::clone(&data), Arc::clone(&tracer));
    let blobs = Blobs::new(dir.join("blobs"), places.clone());
    Desk {
        pictures: Pictures::new(Loader::new(places, blobs.clone()), data, tracer),
        blobs,
        traced,
        dir,
    }
}

fn png(picture: &RgbaImage) -> Vec<u8> {
    encode(picture, Format::Png, None).unwrap()
}

fn read(bytes: Vec<u8>) -> RgbaImage {
    decode(&Arc::new(bytes)).unwrap()
}

fn inline(picture: &RgbaImage) -> Source {
    Source::Bytes(Bytes(png(picture)))
}

fn two_halves(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, _| {
        Rgba(if x < width / 2 { RED } else { BLUE })
    })
}

impl Desk {
    fn run(&self, source: Source, steps: Vec<Step>) -> RgbaImage {
        let request = Run {
            source,
            steps,
            format: None,
            quality: None,
            output: Output::Blob,
        };
        let made = self.pictures.run("a", request).unwrap();
        let bytes = self.blobs.bytes("a", made.blob.unwrap()).unwrap();
        let picture = decode(&bytes).unwrap();
        assert_eq!((made.width, made.height), picture.dimensions());
        assert_eq!(made.size, bytes.len() as u64);
        picture
    }

    fn refused(&self, source: Source, steps: Vec<Step>) -> Code {
        let request = Run {
            source,
            steps,
            format: None,
            quality: None,
            output: Output::Blob,
        };
        self.pictures.run("a", request).unwrap_err().code
    }
}

fn rect(x: i32, y: i32, width: u32, height: u32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

#[test]
fn a_chain_of_steps_is_done_in_order() {
    let desk = desk();
    let out = desk.run(
        inline(&two_halves(40, 20)),
        vec![
            Step::Crop(rect(10, -5, 100, 15)),
            Step::Rotate(Turn::Right),
            Step::Flip(Axis::Vertical),
        ],
    );
    assert_eq!(out.dimensions(), (10, 30));
    assert_eq!(out.get_pixel(0, 0).0, BLUE);
    assert_eq!(out.get_pixel(0, 29).0, RED);
    let small = desk.run(
        inline(&two_halves(40, 20)),
        vec![Step::Resize(Resize {
            width: Some(10),
            height: Some(10),
            stretch: false,
        })],
    );
    assert_eq!(small.dimensions(), (10, 5));
    let wide = desk.run(
        inline(&two_halves(40, 20)),
        vec![Step::Resize(Resize {
            height: Some(40),
            ..Resize::default()
        })],
    );
    assert_eq!(wide.dimensions(), (80, 40));
    assert_eq!(
        desk.refused(
            inline(&two_halves(4, 4)),
            vec![Step::Crop(rect(9, 9, 2, 2))]
        ),
        Code::Invalid
    );
    assert_eq!(
        desk.refused(
            inline(&two_halves(4, 4)),
            vec![Step::Resize(Resize {
                width: Some(100_000),
                ..Resize::default()
            })]
        ),
        Code::Invalid
    );
}

#[test]
fn a_frame_is_round_corners_padding_shadow_and_background() {
    let desk = desk();
    let out = desk.run(
        inline(&RgbaImage::from_pixel(100, 60, Rgba(RED))),
        vec![
            Step::Round(12),
            Step::Padding(Padding {
                left: 30,
                top: 30,
                right: 30,
                bottom: 30,
                ratio: Some((1, 1)),
            }),
            Step::Shadow(vec![Layer {
                blur: 8,
                x: 0,
                y: 8,
                opacity: 0.5,
            }]),
            Step::Background(Fill::Color(Color::rgb(255, 255, 255))),
        ],
    );
    assert_eq!(out.dimensions(), (160, 160));
    assert_eq!(out.get_pixel(80, 80).0, RED);
    assert!(out.get_pixel(30, 50).0[1] > 180, "the corner is cut");
    assert_eq!(out.get_pixel(0, 0).0, [255, 255, 255, 255]);
    let below = out.get_pixel(80, 113).0;
    assert!(below[0] < 230 && below[3] == 255, "shadow below: {below:?}");
    assert!(out.get_pixel(80, 46).0[0] > below[0], "it falls downwards");
    let gradient = desk.run(
        inline(&RgbaImage::new(10, 10)),
        vec![Step::Background(Fill::Gradient {
            from: Color::rgb(0, 0, 0),
            to: Color::rgb(180, 180, 180),
        })],
    );
    assert_eq!(gradient.get_pixel(0, 0).0, [0, 0, 0, 255]);
    assert_eq!(gradient.get_pixel(9, 9).0, [180, 180, 180, 255]);
}

#[test]
fn mosaic_and_blur_change_only_their_area() {
    let desk = desk();
    let stripes = RgbaImage::from_fn(32, 16, |x, _| {
        let light = if x % 2 == 0 { 0 } else { 255 };
        Rgba([light, light, light, 255])
    });
    let out = desk.run(
        inline(&stripes),
        vec![Step::Mosaic(Mosaic {
            area: rect(0, 0, 17, 16),
            block: 8,
        })],
    );
    for x in 0..8 {
        assert!((126..=129).contains(&out.get_pixel(x, 0).0[0]), "{x}");
    }
    for x in 8..17 {
        assert_eq!(out.get_pixel(x, 15).0, [113, 113, 113, 255], "{x}");
    }
    assert_eq!(out.get_pixel(17, 0), stripes.get_pixel(17, 0));
    let blurred = desk.run(
        inline(&stripes),
        vec![Step::Blur(Blur {
            area: Some(rect(0, 0, 16, 8)),
            radius: 4,
        })],
    );
    assert!((80..=175).contains(&blurred.get_pixel(8, 4).0[0]));
    assert_eq!(blurred.get_pixel(8, 12), stripes.get_pixel(8, 12));
    assert_eq!(blurred.get_pixel(20, 4), stripes.get_pixel(20, 4));
    let mut glass = RgbaImage::from_pixel(8, 8, Rgba([255, 0, 0, 0]));
    glass.put_pixel(4, 4, Rgba([0, 0, 255, 255]));
    let soft = desk.run(
        inline(&glass),
        vec![Step::Blur(Blur {
            area: None,
            radius: 1,
        })],
    );
    let beside = soft.get_pixel(3, 4).0;
    assert!(
        beside[0] < 3 && beside[2] > 250 && beside[3] > 0,
        "{beside:?}"
    );
    assert_eq!(
        desk.refused(
            inline(&stripes),
            vec![Step::Mosaic(Mosaic {
                area: rect(0, 0, 4, 4),
                block: 1,
            })]
        ),
        Code::Invalid
    );
}

fn page(width: u32, height: u32, scroll: u32) -> RgbaImage {
    RgbaImage::from_fn(width, height, |x, y| {
        if y < 10 {
            return Rgba([(x % 250) as u8, 0, 0, 255]);
        }
        let at = y - 10 + scroll;
        let light = ((at * 37 + (x / 7) * 11 * (at % 5 + 1)) % 251) as u8;
        Rgba([light, light / 2, (at % 251) as u8, 255])
    })
}

#[test]
fn pictures_are_joined_and_scrolled_views_keep_each_row_once() {
    let desk = desk();
    let out = desk.run(
        inline(&two_halves(4, 2)),
        vec![Step::Stitch(Stitch {
            with: vec![inline(&RgbaImage::from_pixel(6, 3, Rgba(RED)))],
            direction: Direction::Down,
            overlap: false,
        })],
    );
    assert_eq!(out.dimensions(), (6, 5));
    assert_eq!(out.get_pixel(5, 0).0, [0, 0, 0, 0]);
    assert_eq!(out.get_pixel(5, 4).0, RED);

    let scrolled = |direction| {
        let turned = |scroll| {
            let view = page(120, 200, scroll);
            match direction {
                Direction::Down => view,
                Direction::Right => RgbaImage::from_fn(200, 120, |x, y| *view.get_pixel(y, x)),
            }
        };
        desk.run(
            inline(&turned(0)),
            vec![Step::Stitch(Stitch {
                with: vec![
                    inline(&turned(60)),
                    inline(&turned(60)),
                    inline(&turned(130)),
                ],
                direction,
                overlap: true,
            })],
        )
    };
    let tall = scrolled(Direction::Down);
    assert_eq!(tall, page(120, 330, 0));
    let wide = scrolled(Direction::Right);
    assert_eq!(wide.dimensions(), (330, 120));
    assert_eq!(wide.get_pixel(300, 50), tall.get_pixel(50, 300));

    let lost = desk.refused(
        inline(&page(120, 200, 0)),
        vec![Step::Stitch(Stitch {
            with: vec![inline(&page(120, 200, 5000))],
            direction: Direction::Down,
            overlap: true,
        })],
    );
    assert_eq!(lost, Code::NotFound);
}

#[test]
fn files_go_in_and_out_and_outside_ones_are_written_down() {
    let desk = desk();
    let source = desk.dir.join("in.png");
    let mut picture = two_halves(8, 8);
    picture.put_pixel(0, 0, Rgba([0, 0, 0, 0]));
    fs::write(&source, png(&picture)).unwrap();
    let request = Run {
        source: Source::Path(to_slash(&source)),
        steps: Vec::new(),
        format: None,
        quality: Some(100),
        output: Output::File("out.jpg".into()),
    };
    let made = desk.pictures.run("a", request).unwrap();
    assert_eq!(made.format, Format::Jpeg);
    let written = made.path.unwrap();
    assert!(written.ends_with("data/a/out.jpg"), "{written}");
    let white = read(fs::read(&written).unwrap());
    assert!(white.get_pixel(0, 0).0[..3].iter().all(|&c| c > 230));
    assert_eq!(
        desk.traced.lock().unwrap().len(),
        1,
        "only the file outside"
    );

    let info = desk
        .pictures
        .info(
            "a",
            Probe {
                source: Source::Path("out.jpg".into()),
            },
        )
        .unwrap();
    assert_eq!((info.width, info.height, info.format), (8, 8, Format::Jpeg));
    assert_eq!(info.size, made.size);

    let webp = Run {
        source: Source::Path(to_slash(&source)),
        steps: Vec::new(),
        format: Some(Format::Webp),
        quality: None,
        output: Output::Inline,
    };
    let made = desk.pictures.run("a", webp).unwrap();
    assert_eq!(read(made.bytes.unwrap().0), picture);
}

#[test]
fn what_is_not_a_picture_or_too_big_is_refused() {
    let desk = desk();
    let info = |source| {
        desk.pictures
            .info("a", Probe { source })
            .map_err(|e| e.code)
    };
    assert_eq!(
        info(Source::Bytes(Bytes(b"hello there".to_vec()))).unwrap_err(),
        Code::Invalid
    );
    assert_eq!(
        info(Source::Path("nothing.png".into())).unwrap_err(),
        Code::NotFound
    );
    assert_eq!(info(Source::Blob(99)).unwrap_err(), Code::NotFound);
    let theirs = desk.blobs.put("b", png(&two_halves(4, 4))).unwrap();
    assert_eq!(info(Source::Blob(theirs)).unwrap_err(), Code::NotFound);
    let mut huge = b"BM".to_vec();
    for field in [54u32, 0, 54, 40, 20_000, 20_000] {
        huge.extend_from_slice(&field.to_le_bytes());
    }
    huge.extend_from_slice(&[1, 0, 24, 0]);
    huge.extend_from_slice(&[0; 24]);
    assert_eq!(
        info(Source::Bytes(Bytes(huge.clone()))).unwrap().width,
        20_000
    );
    assert_eq!(
        desk.refused(Source::Bytes(Bytes(huge)), Vec::new()),
        Code::Invalid
    );
    let noise = RgbaImage::from_fn(600, 600, |x, y| {
        let mixed = x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(2_246_822_519);
        Rgba([
            (mixed >> 7) as u8,
            (mixed >> 13) as u8,
            (mixed >> 19) as u8,
            255,
        ])
    });
    let request = Run {
        source: inline(&noise),
        steps: Vec::new(),
        format: None,
        quality: None,
        output: Output::Inline,
    };
    assert_eq!(
        desk.pictures.run("a", request).unwrap_err().code,
        Code::Invalid
    );
    let gif = Run {
        source: inline(&noise),
        steps: Vec::new(),
        format: Some(Format::Gif),
        quality: None,
        output: Output::Blob,
    };
    assert_eq!(desk.pictures.run("a", gif).unwrap_err().code, Code::Invalid);
}

#[test]
fn a_thumbnail_fits_its_side_never_grows_and_follows_the_file() {
    let desk = desk();
    let file = desk.dir.join("data").join("a");
    fs::create_dir_all(&file).unwrap();
    fs::write(file.join("shot.png"), png(&two_halves(400, 100))).unwrap();
    let small = |side| {
        let request = Thumbnail {
            source: Source::Path("shot.png".into()),
            side,
            output: Output::Inline,
        };
        desk.pictures.thumbnail("a", request).unwrap()
    };
    assert_eq!((small(100).width, small(100).height), (100, 25));
    assert_eq!(small(1000).width, 400);
    fs::write(file.join("shot.png"), png(&two_halves(50, 100))).unwrap();
    assert_eq!((small(100).width, small(100).height), (50, 100));
    let zero = Thumbnail {
        source: Source::Path("shot.png".into()),
        side: 0,
        output: Output::Blob,
    };
    assert_eq!(
        desk.pictures.thumbnail("a", zero).unwrap_err().code,
        Code::Invalid
    );
}

#[cfg(windows)]
#[test]
fn many_icons_asked_at_once_all_come() {
    let desk = desk();
    let system = format!("{}/System32", std::env::var("WINDIR").unwrap());
    let mut programs: Vec<String> = fs::read_dir(&system)
        .unwrap()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|end| end == "exe"))
        .map(|path| to_slash(&path))
        .collect();
    programs.sort();
    programs.truncate(160);
    assert!(programs.len() > 20);
    for (round, together) in [(48, 2), (32, 2), (64, 8), (24, 16)] {
        for batch in programs.chunks(together) {
            std::thread::scope(|scope| {
                for path in batch {
                    let pictures = &desk.pictures;
                    scope.spawn(move || {
                        let request = IconOf {
                            path: path.clone(),
                            side: round,
                            output: Output::Inline,
                        };
                        let made = pictures.icon_of("a", request).expect(path);
                        assert_eq!(made.width, round, "{path}");
                    });
                }
            });
        }
    }
}

#[cfg(windows)]
#[test]
fn a_program_has_an_icon_of_the_asked_size() {
    let desk = desk();
    let explorer = format!("{}/explorer.exe", std::env::var("WINDIR").unwrap());
    let ask = |path: String| {
        let request = IconOf {
            path,
            side: 48,
            output: Output::Inline,
        };
        desk.pictures.icon_of("a", request)
    };
    let made = ask(explorer.clone()).unwrap();
    assert_eq!((made.width, made.height), (48, 48));
    let icon = read(made.bytes.unwrap().0);
    assert!(icon.pixels().any(|pixel| pixel[3] == 255));
    assert!(icon.pixels().any(|pixel| pixel[3] == 0));
    assert_eq!(ask(explorer).unwrap().width, 48);
    ask(to_slash(&std::env::current_exe().unwrap())).unwrap();
    assert_eq!(
        *desk.traced.lock().unwrap(),
        ["read icons of files outside the plugin folder"],
        "one record however many icons"
    );
    assert_eq!(
        ask("C:/does/not/exist.exe".into()).unwrap_err().code,
        Code::NotFound
    );
}
