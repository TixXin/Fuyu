use std::thread;

use super::Rgba;
use crate::screen::Picture;

const SCREEN: (u32, u32) = (6016, 3384);
const AROUND_ONE_PAGE: [usize; 6] = [1, 4095, 4096, 16_383, 16_384, 16_385];
const LARGE: usize = 1 << 20;

#[test]
fn blank_memory_is_zero_and_exactly_as_long_as_asked() {
    let lengths = AROUND_ONE_PAGE.into_iter().chain(AROUND_ONE_PAGE.map(|more| LARGE + more));
    for length in lengths.chain([0, LARGE - 1, LARGE]) {
        let mut memory = Rgba::blank(length);
        assert_eq!(memory.len(), length);
        assert!(memory.iter().all(|byte| *byte == 0), "{length}");
        memory.fill(7);
        assert_eq!(memory.iter().map(|byte| usize::from(*byte)).sum::<usize>(), length * 7);
    }
    assert!(Rgba::from(Vec::new()).is_empty());
    assert_eq!(Rgba::blank(0), Vec::new());
}

#[test]
fn a_copy_has_its_own_memory_and_the_same_bytes() {
    for length in [0, 12, LARGE + 12] {
        let mut first = Rgba::blank(length);
        for (at, byte) in first.iter_mut().enumerate() {
            *byte = (at % 251) as u8;
        }
        let second = first.clone();
        assert_eq!(second, first);
        first.fill(255);
        assert!(second.iter().enumerate().all(|(at, byte)| usize::from(*byte) == at % 251));
    }
}

#[test]
fn it_reads_and_compares_like_the_bytes_it_holds() {
    let bytes = vec![1u8, 2, 3, 255];
    let held = Rgba::from(bytes.clone());
    assert_eq!(held, bytes);
    assert_eq!(held, [1, 2, 3, 255]);
    assert_ne!(held, [1, 2, 3]);
    assert_eq!(format!("{held:?}"), format!("{bytes:?}"));
}

#[test]
fn a_picture_is_filled_on_one_thread_read_on_others_and_let_go_on_the_last() {
    let mut picture = Picture::blank(1024, 512);
    let picture = thread::spawn(move || {
        picture.rgba.fill(9);
        picture
    })
    .join()
    .unwrap();
    thread::scope(|scope| {
        for part in picture.rgba.chunks(1 << 19) {
            scope.spawn(move || assert!(part.iter().all(|byte| *byte == 9)));
        }
    });
    thread::spawn(move || drop(picture)).join().unwrap();
}

#[test]
fn a_blank_picture_has_four_bytes_for_every_dot() {
    let picture = Picture::blank(SCREEN.0, SCREEN.1);
    assert_eq!((picture.width, picture.height), SCREEN);
    assert_eq!(picture.rgba.len(), 6016 * 3384 * 4);
}

#[cfg(target_os = "macos")]
fn footprint() -> i64 {
    let mut usage = std::mem::MaybeUninit::<libc::rusage_info_v4>::zeroed();
    let pid = i32::try_from(std::process::id()).unwrap();
    let status = unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V4, usage.as_mut_ptr().cast()) };
    assert_eq!(status, 0);
    unsafe { usage.assume_init() }.ri_phys_footprint as i64
}

#[cfg(target_os = "macos")]
#[test]
fn letting_go_of_a_screen_gives_its_memory_back_at_once() {
    const TIMES: i64 = 5;
    let before = footprint();
    let mut least_held = i64::MAX;
    for _ in 0..TIMES {
        let mut picture = Picture::blank(SCREEN.0, SCREEN.1);
        std::hint::black_box(&mut picture).rgba.fill(7);
        let size = picture.rgba.len() as i64;
        let held = footprint();
        drop(picture);
        least_held = least_held.min(held - before);
        let left = footprint() - before;
        println!("{} MB held, {} MB left", (held - before) >> 20, left >> 20);
        assert!(left < size / 2, "{left} of {size} bytes are still there");
    }
    assert!(least_held > (6016 * 3384 * 4) / 2, "{least_held} bytes were never there");
}
