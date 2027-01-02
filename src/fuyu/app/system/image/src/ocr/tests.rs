use std::{
    fs,
    sync::{Arc, Mutex, mpsc},
    task::{Context, Poll, Waker},
    time::Duration,
};

use app_system_base::{
    Code,
    blob::Blobs,
    contract::Caller,
    oneshot,
    place::{DataDir, Places},
    test_dir::TestDir,
    trace::silent,
};
use fuyu_system_image::{
    Bytes, Rect, Source,
    ocr::{Look, Ocr},
};
use image::{Rgba, RgbaImage, imageops};

use super::{
    Engine, OcrService, Reader, ReadLine, Reading, Word,
    layout::lay_out,
    merge::{is_latin_line, latin_recognizer, merge, reads_cjk, wants_latin},
    qr, readable_size,
    tiles::{Tile, read_in_tiles},
};
use crate::load::{Loader, decode};

const URL: &[u8] = include_bytes!("../../tests/samples/url.png");
const TEXT: &[u8] = include_bytes!("../../tests/samples/text.png");
const NONE: &[u8] = include_bytes!("../../tests/samples/none.png");

fn loader(dir: &TestDir) -> Loader {
    let data: DataDir = {
        let root = dir.join("data");
        Arc::new(move |plugin: &str| root.join(plugin))
    };
    let places = Places::new(data, silent());
    Loader::new(places.clone(), Blobs::new(dir.join("blobs"), places))
}

fn sample(bytes: &[u8]) -> RgbaImage {
    decode(&Arc::new(bytes.to_vec())).unwrap()
}

fn look(bytes: &[u8], region: Option<Rect>) -> Look {
    Look::new(Source::Bytes(Bytes(bytes.to_vec()))).with_region(region)
}

fn png(picture: &RgbaImage) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

fn word(text: &str, x: f32, y: f32, width: f32) -> Word {
    Word {
        text: text.to_string(),
        x,
        y,
        width,
        height: 20.0,
    }
}

fn row(y: f32, parts: &[(&str, f32, f32)]) -> Vec<Word> {
    parts
        .iter()
        .map(|(text, x, width)| word(text, *x, y, *width))
        .collect()
}

fn each_character(y: f32, text: &str) -> Vec<Word> {
    text.chars()
        .enumerate()
        .map(|(index, c)| word(&c.to_string(), index as f32 * 22.0, y, 20.0))
        .collect()
}

#[test]
fn recognised_lines_are_joined_into_paragraphs_only_when_they_wrap() {
    let english = vec![
        row(0.0, &[("The", 0.0, 60.0), ("quick", 70.0, 100.0), ("brown", 180.0, 100.0), ("fox", 290.0, 60.0), ("jum-", 360.0, 80.0)]),
        row(28.0, &[("ped", 0.0, 60.0), ("over", 70.0, 80.0), ("the", 160.0, 60.0), ("lazy", 230.0, 80.0), ("dog.", 320.0, 80.0)]),
        row(56.0, &[("End.", 0.0, 80.0)]),
        row(110.0, &[("Next", 0.0, 80.0), ("paragraph", 90.0, 180.0)]),
    ];
    let found = lay_out(&english);
    assert_eq!(
        found.text,
        "The quick brown fox jumped over the lazy dog. End.\nNext paragraph"
    );
    assert_eq!(found.paragraphs[0].lines.len(), 3);
    assert_eq!(found.paragraphs[0].bounds, Rect::new(0, 0, 440, 76));
    assert_eq!(found.paragraphs[1].lines[0].words[1].bounds, Rect::new(90, 110, 180, 20));
    let chinese = vec![
        each_character(0.0, "浮屿是一个悬浮岛效率工具它把常用"),
        each_character(26.0, "的东西放在一起。"),
        row(52.0, &[("1.", 0.0, 20.0), ("截", 24.0, 20.0), ("图", 46.0, 20.0)]),
        row(78.0, &[("2.", 0.0, 20.0), ("翻", 24.0, 20.0), ("译", 46.0, 20.0)]),
    ];
    assert_eq!(
        lay_out(&chinese).text,
        "浮屿是一个悬浮岛效率工具它把常用的东西放在一起。\n1.截图\n2.翻译"
    );
    let short = vec![row(0.0, &[("张三", 0.0, 40.0)]), row(26.0, &[("李四", 0.0, 40.0)])];
    assert_eq!(lay_out(&short).text, "张三\n李四");
    let columns = vec![
        row(0.0, &[("Left", 0.0, 80.0), ("column", 90.0, 120.0), ("text", 220.0, 80.0), ("goes", 310.0, 80.0)]),
        row(0.0, &[("Right", 600.0, 100.0), ("column", 710.0, 120.0), ("text", 840.0, 80.0), ("here", 930.0, 80.0)]),
    ];
    assert_eq!(
        lay_out(&columns).text,
        "Left column text goes\nRight column text here"
    );
    assert_eq!(lay_out(&[vec![word("  ", 0.0, 0.0, 9.0)]]).text, "");
    let extended = vec![each_character(0.0, "𠀀𪚥豈字")];
    assert_eq!(lay_out(&extended).text, "𠀀𪚥豈字");
}

type Seen = Arc<Mutex<Vec<(u32, u32)>>>;

struct Waiting {
    entered: mpsc::Sender<()>,
    resume: Mutex<mpsc::Receiver<()>>,
}

impl Engine for Waiting {
    fn read(&self, _: RgbaImage) -> app_system_base::Result<Reading> {
        self.entered.send(()).unwrap();
        self.resume.lock().unwrap().recv_timeout(Duration::from_secs(10)).unwrap();
        Ok(Reading::default())
    }
}

#[test]
fn concurrent_ocr_requests_queue_in_order_refuse_overflow_and_cancel_on_release() {
    let dir = TestDir::new("ocr-busy");
    let (enter, entered) = mpsc::channel();
    let (resume, wait) = mpsc::channel();
    let engine = Waiting { entered: enter, resume: Mutex::new(wait) };
    let service = OcrService(Arc::new(Reader::with_engine(loader(&dir), Box::new(engine))));
    let mut context = Context::from_waker(Waker::noop());
    let mut first = service.recognize(Caller::default(), look(NONE, None));
    assert!(first.as_mut().poll(&mut context).is_pending());
    entered.recv_timeout(Duration::from_secs(10)).unwrap();

    let queued = service.recognize(Caller::of(&Arc::from("@a/b")), look(NONE, None));
    let mut extra: Vec<_> = (1..super::MAX_QUEUED)
        .map(|_| service.recognize(Caller::of(&Arc::from("@c/d")), look(NONE, None)))
        .collect();
    let mut overflow = service.recognize(Caller::default(), look(NONE, None));
    let answer = overflow.as_mut().poll(&mut context);
    assert!(matches!(answer, Poll::Ready(Err(failure)) if failure.code == "busy"));

    service.0.release("@c/d");
    for dropped in extra.drain(..) {
        assert_eq!(oneshot::wait(dropped).unwrap_err().code, "gone");
    }

    resume.send(()).unwrap();
    assert!(oneshot::wait(first).is_ok());
    entered.recv_timeout(Duration::from_secs(10)).unwrap();
    resume.send(()).unwrap();
    assert!(oneshot::wait(queued).is_ok());

    let mut again = service.recognize(Caller::default(), look(NONE, None));
    assert!(again.as_mut().poll(&mut context).is_pending());
    entered.recv_timeout(Duration::from_secs(10)).unwrap();
    service.0.release("");
    resume.send(()).unwrap();
    assert_eq!(oneshot::wait(again).unwrap_err().code, "gone");
}

#[test]
fn read_qr_is_bounded_and_released_with_its_owner() {
    let dir = TestDir::new("ocr-qr-calls");
    let service = OcrService(Arc::new(Reader::new(loader(&dir))));
    let caller = Caller::of(&Arc::from("@a/b"));
    let answer = oneshot::wait(service.read_qr(caller, look(URL, None))).expect("qr");
    assert_eq!(answer.codes.len(), 1);
    service.0.release("@a/b");
}

struct Told(Seen, Vec<Word>);

impl Engine for Told {
    fn read(&self, picture: RgbaImage) -> app_system_base::Result<Reading> {
        self.0.lock().unwrap().push(picture.dimensions());
        Ok(Reading {
            lines: vec![self.1.clone()],
            latin_missing: true,
        })
    }
}

#[test]
fn words_come_back_where_they_are_in_the_whole_picture() {
    let dir = TestDir::new("ocr-region");
    let seen = Seen::default();
    let reader = Reader::with_engine(
        loader(&dir),
        Box::new(Told(Arc::clone(&seen), vec![word("hi", 10.0, 5.0, 30.0)])),
    );
    let picture = png(&RgbaImage::new(100, 80));
    let region = Rect::new(40, -20, 100, 70);
    let found = reader.recognize("a", look(&picture, Some(region))).unwrap();
    assert_eq!(seen.lock().unwrap()[0], (60, 50));
    assert!(found.latin_missing);
    assert_eq!(
        found.paragraphs[0].lines[0].words[0].bounds,
        Rect::new(50, 5, 30, 20)
    );
    let long = png(&RgbaImage::new(800, 20_000));
    let found = reader.recognize("a", look(&long, None)).unwrap();
    assert_eq!(seen.lock().unwrap()[1], (640, 16_000));
    assert_eq!(
        found.paragraphs[0].bounds,
        Rect::new(12, 6, 38, 26)
    );
    let outside = Rect::new(500, 0, 5, 5);
    assert_eq!(
        reader
            .recognize("a", look(&picture, Some(outside)))
            .unwrap_err()
            .code,
        Code::Invalid
    );
}

#[test]
fn a_plugin_reads_a_picture_it_keeps_in_its_own_folder_and_no_other_plugin_can() {
    let dir = TestDir::new("ocr-own-folder");
    let kept = dir.join("data").join("a").join("images");
    fs::create_dir_all(&kept).unwrap();
    fs::write(kept.join("copy.png"), png(&RgbaImage::new(40, 20))).unwrap();
    let engine = Told(Seen::default(), vec![word("hi", 1.0, 2.0, 8.0)]);
    let reader = Reader::with_engine(loader(&dir), Box::new(engine));
    let look = Look::new(Source::Path("images/copy.png".to_owned())).with_region(None);
    assert_eq!(reader.recognize("a", look.clone()).unwrap().text, "hi");
    assert_eq!(reader.recognize("b", look).unwrap_err().code, Code::NotFound);
}

#[test]
fn a_long_screenshot_keeps_its_letters_readable() {
    assert_eq!(readable_size(1080, 14_000), (1080, 14_000));
    assert_eq!(readable_size(3840, 2160), (3840, 2160));
    assert_eq!(readable_size(800, 20_000), (640, 16_000));
    let (width, height) = readable_size(12_000, 8_000);
    assert!(u64::from(width) * u64::from(height) <= 16_000_000 && width > 4_800);
    assert_eq!(readable_size(40_000, 1), (16_000, 1));
}

#[test]
fn a_code_beside_other_content_is_found_where_it_is() {
    let dir = TestDir::new("ocr-qr");
    let reader = Reader::new(loader(&dir));
    let codes = reader.read_qr("a", look(URL, None)).unwrap().codes;
    assert_eq!(codes.len(), 1);
    assert_eq!(codes[0].text, "https://github.com/TixXin/fuyu");
    let at = codes[0].bounds;
    assert!((190..230).contains(&at.x) && (30..70).contains(&at.y), "{at:?}");
    assert!(at.width > 80 && at.height > 80, "{at:?}");
    let region = Rect::new(180, 20, 200, 200);
    let inside = reader.read_qr("a", look(URL, Some(region))).unwrap().codes;
    assert!((inside[0].bounds.x - at.x).abs() <= 2 && (inside[0].bounds.y - at.y).abs() <= 2);
    let chinese = reader.read_qr("a", look(TEXT, None)).unwrap().codes;
    assert_eq!(chinese[0].text, "浮屿 Fuyu：截图里的二维码");
    assert!(reader.read_qr("a", look(NONE, None)).unwrap().codes.is_empty());
}

#[test]
fn a_huge_picture_is_scanned_smaller_and_the_spot_is_scaled_back() {
    let small = sample(URL);
    let big = imageops::resize(
        &small,
        small.width() * 6,
        small.height() * 6,
        imageops::FilterType::Nearest,
    );
    assert_eq!(qr::shrink_factor(big.width(), big.height()), 2);
    let codes = qr::read(&big);
    assert_eq!(codes.len(), 1);
    assert!((190 * 6..230 * 6).contains(&codes[0].bounds.x), "{:?}", codes[0]);

    let mut canvas = RgbaImage::from_pixel(3840, 2160, Rgba([255, 255, 255, 255]));
    imageops::overlay(&mut canvas, &small, 1001, 501);
    assert_eq!(qr::shrink_factor(canvas.width(), canvas.height()), 2);
    let found = qr::read(&canvas);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].text, "https://github.com/TixXin/fuyu");
}

#[test]
fn a_code_on_a_clear_background_still_reads() {
    let mut picture = sample(TEXT);
    for pixel in picture.pixels_mut() {
        if pixel[0] > 128 {
            *pixel = Rgba([0, 0, 0, 0]);
        }
    }
    assert_eq!(qr::read(&picture).len(), 1);
}

#[cfg(windows)]
fn glyph(c: char) -> [u8; 7] {
    match c {
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        _ => [0; 7],
    }
}

#[cfg(windows)]
#[test]
fn the_system_reads_large_letters_and_places_them() {
    let text = "HELLO HOLE";
    let cell = 10;
    let mut picture = RgbaImage::from_pixel(800, 200, Rgba([255, 255, 255, 255]));
    for (index, c) in text.chars().enumerate() {
        for (y, bits) in glyph(c).into_iter().enumerate() {
            for x in 0..5 {
                if bits & (16 >> x) == 0 {
                    continue;
                }
                let left = 60 + (index as u32 * 6 + x) * cell;
                let top = 60 + y as u32 * cell;
                for dot in 0..cell * cell {
                    picture.put_pixel(left + dot % cell, top + dot / cell, Rgba([0, 0, 0, 255]));
                }
            }
        }
    }
    let dir = TestDir::new("ocr-system");
    fs::create_dir_all(dir.join("data")).unwrap();
    let reader = Reader::with_engine(loader(&dir), Box::new(super::System));
    let found = match reader.recognize("a", look(&png(&picture), None)) {
        Err(error) if error.code == Code::Unsupported => return,
        found => found.unwrap(),
    };
    let upper = found.text.to_uppercase();
    assert!(upper.contains("HELLO") && upper.contains("HOLE"), "{found:?}");
    let first = found.paragraphs[0].lines[0].words[0].bounds;
    assert!(
        (45..75).contains(&first.x) && (45..75).contains(&first.y) && first.width > 200,
        "{first:?}"
    );
}

fn placed(text: &str, x: f32, line: f32) -> Word {
    word(text, x, line * 30.0, text.chars().count() as f32 * 10.0)
}

fn line(at: f32, x: f32, words: &[&str]) -> ReadLine {
    let mut left = x;
    let words: Vec<Word> = words
        .iter()
        .map(|text| {
            let word = placed(text, left, at);
            left += word.width + 10.0;
            word
        })
        .collect();
    let text: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
    ReadLine {
        text: text.join(" "),
        words,
    }
}

fn texts(lines: &[ReadLine]) -> Vec<&str> {
    lines.iter().map(|line| line.text.as_str()).collect()
}

#[test]
fn a_cjk_engine_asks_an_english_one_about_latin_lines() {
    assert!(reads_cjk("zh-Hans-CN") && reads_cjk("zh-TW") && reads_cjk("ja") && reads_cjk("ko-KR"));
    assert!(!reads_cjk("en-US") && !reads_cjk("ru-RU"));
    assert_eq!(latin_recognizer(["zh-Hans-CN", "fr-FR", "en-GB", "en-US"]), Some("en-GB"));
    assert_eq!(latin_recognizer(["zh-Hans-CN", "de-DE", "fr-FR"]), Some("fr-FR"));
    assert_eq!(latin_recognizer(["zh-Hans-CN", "ja-JP", "ru-RU"]), None);
    assert!(is_latin_line("The quick brown foxjumps ove r") && is_latin_line("Café 2026"));
    assert!(!is_latin_line("发票 Invoice 2026 年") && !is_latin_line("かな text"));
    assert!(!is_latin_line("2026-12-06 12:30") && !is_latin_line("A"));
    let english = [line(0.0, 0.0, &["你好"]), line(1.0, 0.0, &["hello", "wor", "ld"])];
    let chinese = [line(0.0, 0.0, &["你好", "世界"]), line(1.0, 0.0, &["发票", "Invoice"])];
    assert!(wants_latin("zh-Hans-CN", &english));
    assert!(!wants_latin("zh-Hans-CN", &chinese));
    assert!(!wants_latin("en-US", &english));
    assert!(!wants_latin("zh-Hans-CN", &[]));
}

#[test]
fn english_lines_come_from_the_english_engine_in_reading_order() {
    let first = vec![line(0.0, 0.0, &["The", "quick", "brown", "foxjumps", "ove", "r"]), line(1.0, 0.0, &["the", "lazy", "dog", "tO"])];
    let latin = vec![line(0.0, 0.0, &["The", "quick", "brown", "fox", "jumps", "over"]), line(1.0, 0.0, &["the", "lazy", "dog", "to"])];
    assert_eq!(texts(&merge(first, latin)), ["The quick brown fox jumps over", "the lazy dog to"]);
    let first = vec![line(0.0, 0.0, &["Fi", "rst"]), line(3.0, 0.0, &["Fourth"])];
    let latin = vec![line(0.0, 0.0, &["First"]), line(1.0, 0.0, &["Second"]), line(2.0, 0.0, &["Third"]), line(3.0, 0.0, &["Fourth"])];
    assert_eq!(texts(&merge(first, latin)), ["First", "Second", "Third", "Fourth"]);
    let first = vec![line(0.0, 0.0, &["Title"]), line(1.0, 0.0, &["12:30"]), line(2.0, 0.0, &["Body", "te", "xt"])];
    let latin = vec![line(2.0, 0.0, &["Body", "text"])];
    assert_eq!(texts(&merge(first, latin)), ["Title", "12:30", "Body text"]);
    let first = vec![line(0.0, 0.0, &["several", "li", "nes"]), line(0.0, 200.0, &["《"])];
    let latin = vec![line(0.0, 0.0, &["several", "lines", "that", "wrap"])];
    assert_eq!(texts(&merge(first, latin)), ["several lines that wrap"]);
    let first = vec![line(0.0, 0.0, &["hello", "wor", "ld"])];
    assert_eq!(merge(first.clone(), Vec::new()), first);
}

#[test]
fn chinese_and_mixed_lines_keep_the_first_reading() {
    let first = vec![line(0.0, 0.0, &["发", "票", "Invoice", "2026", "年"]), line(1.0, 0.0, &["Total", "amou", "nt"]), line(2.0, 0.0, &["合", "计"])];
    let latin = vec![line(0.0, 0.0, &["EJ", "Invoice", "2026", "#"]), line(1.0, 0.0, &["Total", "amount"]), line(2.0, 0.0, &["ñ", "it"])];
    assert_eq!(texts(&merge(first, latin)), ["发 票 Invoice 2026 年", "Total amount", "合 计"]);
    let first = vec![line(0.0, 0.0, &["设", "置"]), line(1.0, 0.0, &["Sett", "ings"])];
    let latin = vec![line(1.0, 0.0, &["Settings"]), line(4.0, 0.0, &["lJ", "o"])];
    assert_eq!(texts(&merge(first, latin)), ["设 置", "Settings"]);
    let first = vec![line(0.0, 0.0, &["姓", "名"]), line(0.0, 300.0, &["Jo", "hn"])];
    let latin = vec![ReadLine {
        text: "#Z John".to_string(),
        words: vec![placed("#Z", 0.0, 0.0), placed("John", 300.0, 0.0)],
    }];
    assert_eq!(texts(&merge(first, latin)), ["姓 名", "John"]);
    let first = vec![line(0.0, 0.0, &["左", "栏"]), line(0.0, 400.0, &["ri", "ght"]), line(1.0, 0.0, &["第", "二", "行"]), line(1.0, 400.0, &["co", "lumn"])];
    let latin = vec![line(0.0, 400.0, &["right"]), line(1.0, 400.0, &["column"])];
    assert_eq!(texts(&merge(first, latin)), ["左 栏", "right", "第 二 行", "column"]);
}

const MAX: u32 = 1000;

fn at(text: &str, x: u32, y: u32) -> Word {
    word(text, x as f32, y as f32, 60.0)
}

fn page(words: &[Word], tile: Tile) -> Vec<ReadLine> {
    let (left, top) = (tile.x as f32, tile.y as f32);
    let (right, bottom) = (left + tile.width as f32, top + tile.height as f32);
    words
        .iter()
        .filter(|word| word.x < right && word.x + word.width > left && word.y < bottom && word.y + word.height > top)
        .map(|word| {
            let whole = word.x >= left && word.x + word.width <= right && word.y >= top && word.y + word.height <= bottom;
            let text = if whole { word.text.clone() } else { "?".to_string() };
            let (x, y) = (word.x.max(left), word.y.max(top));
            let width = (word.x + word.width).min(right) - x;
            let height = (word.y + word.height).min(bottom) - y;
            ReadLine {
                text: text.clone(),
                words: vec![Word { text, x: x - left, y: y - top, width, height }],
            }
        })
        .collect()
}

fn tiled(width: u32, height: u32, mut read: impl FnMut(Tile) -> Vec<ReadLine>) -> Vec<ReadLine> {
    let found: Result<_, ()> = read_in_tiles(width, height, MAX, |tile| {
        assert!(tile.width <= MAX && tile.height <= MAX, "{tile:?}");
        assert!(tile.x + tile.width <= width && tile.y + tile.height <= height, "{tile:?}");
        Ok(read(tile))
    });
    found.unwrap()
}

#[test]
fn a_long_picture_is_read_whole_with_every_line_once_and_in_place() {
    for step in [23, 31, 47] {
        let words: Vec<Word> = (0..5_000 / step).map(|index| at(&format!("line{index}"), 10, index * step)).collect();
        let lines = tiled(400, 5_020, |tile| page(&words, tile));
        assert_eq!(
            texts(&lines),
            words.iter().map(|word| word.text.as_str()).collect::<Vec<_>>()
        );
        assert_eq!(lines.into_iter().flat_map(|line| line.words).collect::<Vec<_>>(), words);
    }
    let tall_words: Vec<Word> = (0..280).map(|index| at(&format!("row{index}"), 40, index * 50)).collect();
    let lines: Vec<ReadLine> = read_in_tiles::<()>(1_080, 14_000, 2_048, |tile| {
        assert!(tile.width <= 2_048 && tile.height <= 2_048);
        Ok(page(&tall_words, tile))
    })
    .unwrap();
    assert_eq!(
        texts(&lines),
        tall_words.iter().map(|word| word.text.as_str()).collect::<Vec<_>>()
    );
}

#[test]
fn a_line_on_the_seam_survives_when_the_two_reads_place_it_a_little_differently() {
    for (first, second) in [(-2.0, 2.0), (2.0, -2.0)] {
        let seam = 880.0;
        let lines = tiled(400, 1_500, |tile| {
            let y = seam - 10.0 + if tile.y == 0 { first } else { second } - tile.y as f32;
            vec![ReadLine {
                text: "seam".to_string(),
                words: vec![Word { y, ..at("seam", 10, 0) }],
            }]
        });
        assert_eq!(lines.len(), 1);
    }
}

#[test]
fn lines_across_the_tiles_of_a_wide_picture_stay_whole_and_blocks_stay_apart() {
    let words: Vec<Word> = (0..30).map(|index| at(&format!("w{index}"), index * 70, 40)).collect();
    let rows = tiled(2_100, 100, |tile| {
        let words: Vec<Word> = page(&words, tile).into_iter().flat_map(|line| line.words).collect();
        let text = words.iter().map(|word| word.text.as_str()).collect::<Vec<_>>().join(" ");
        vec![ReadLine { text, words }]
    });
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].words, words);
    let apart = [at("left", 700, 40), at("right", 1_100, 40)];
    let lines = tiled(1_500, 100, |tile| page(&apart, tile));
    assert_eq!(texts(&lines), ["left", "right"]);
    for (middle, right) in [(900, 1_200), (900, 985)] {
        let words = [at("left", 100, 40), at("middle", middle, 40), at("right", right, 40)];
        for reversed in [false, true] {
            let lines = tiled(1_500, 100, |tile| {
                let mut lines = page(&words, tile);
                if reversed {
                    lines.reverse();
                }
                lines
            });
            let mut found = texts(&lines);
            found.sort_unstable();
            assert_eq!(found, ["left", "middle", "right"], "{right} {reversed}");
        }
    }
}

#[test]
fn an_engine_without_a_language_list_says_it_cannot_instead_of_answering_an_empty_one() {
    struct Mute;
    impl Engine for Mute {
        fn read(&self, _: RgbaImage) -> app_system_base::Result<Reading> {
            Ok(Reading::default())
        }
    }
    let dir = TestDir::new("ocr-languages");
    let reader = Reader::with_engine(loader(&dir), Box::new(Mute));
    assert_eq!(reader.languages().unwrap_err().code, Code::Unsupported);
    assert_eq!(reader.open_language_settings().unwrap_err().code, Code::Unsupported);
}
