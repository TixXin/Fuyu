use std::path::Path;

use fuyu_kernel::screenshot::history_text::{self as kernel, RecognizedWord};

use crate::platform::ocr::OcrWord;

#[cfg(test)]
pub(crate) use kernel::HistoryWord;
pub(super) use kernel::{orphans, remove, set_enabled};
#[cfg(test)]
pub(super) use kernel::{read, words_file, write};

fn recognized(word: OcrWord) -> RecognizedWord {
    RecognizedWord { text: word.text, x: word.x, y: word.y, width: word.width, height: word.height }
}

#[cfg(test)]
pub(super) fn normalized(lines: Vec<Vec<OcrWord>>, width: u32, height: u32) -> Vec<Vec<HistoryWord>> {
    kernel::normalized(lines.into_iter().map(|line| line.into_iter().map(recognized).collect()).collect(), width, height)
}

pub(super) fn index(png: &Path) -> bool {
    kernel::index_with(png, |width, height, rgba| {
        crate::platform::ocr::recognize_words(width, height, rgba).map(|lines| lines.into_iter().map(|line| line.into_iter().map(recognized).collect()).collect())
    })
}
