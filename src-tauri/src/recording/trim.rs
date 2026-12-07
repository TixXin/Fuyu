use std::{fs::File, io::BufWriter, path::Path};

use gifski::{progress::NoProgress, Repeat, Settings};
use imgref::ImgVec;
use rgb::RGBA8;

use crate::{user_error::UserError, win32::video_trim};

use super::{
    control::failed,
    format,
    gif::{GifRate, GIF_MAX_WIDTH},
    pacing::TICKS_PER_SECOND,
};

const GIF_QUALITY: u8 = 90;

pub(crate) fn trim_mp4(source: &Path, destination: &Path, start_sec: f64, end_sec: f64) -> Result<(), UserError> {
    let bitrate = format::bitrate(1920, 1080, format::DEFAULT_FPS, false);
    video_trim::trim_mp4(source, destination, start_sec, end_sec, bitrate).map_err(failed)
}

pub(crate) fn export_gif_from_mp4(source: &Path, destination: &Path, start_sec: f64, end_sec: f64) -> Result<(), UserError> {
    let settings = Settings {
        width: Some(GIF_MAX_WIDTH),
        height: None,
        quality: GIF_QUALITY,
        fast: false,
        repeat: Repeat::Infinite,
    };
    let (collector, writer) = gifski::new(settings).map_err(failed)?;
    let file = File::create(destination).map_err(|error| failed(format!("Failed to create {}: {error}", destination.display())))?;
    let written = std::thread::Builder::new()
        .name("fuyu-recording-trim-gif".into())
        .spawn(move || writer.write(BufWriter::new(file), &mut NoProgress {}).map_err(|error| error.to_string()))
        .map_err(failed)?;

    let mut rate = GifRate::new(TICKS_PER_SECOND);
    let mut last = -1.0;
    let mut index = 0usize;
    let decoded = video_trim::read_mp4_rgba_frames(source, start_sec, end_sec, |width, height, rgba, stamp| {
        if !rate.take(stamp) {
            return Ok(());
        }
        let seconds = stamp as f64 / TICKS_PER_SECOND as f64;
        if seconds <= last {
            return Ok(());
        }
        let pixels = rgba.as_chunks::<4>().0.iter().map(|&[r, g, b, a]| RGBA8::new(r, g, b, a)).collect();
        collector
            .add_frame_rgba(index, ImgVec::new(pixels, width as usize, height as usize), seconds)
            .map_err(|error| error.to_string())?;
        index += 1;
        last = seconds;
        Ok(())
    });

    drop(collector);
    let finished = written.join().map_err(|_| failed("The GIF writer crashed."))?;
    let outcome = decoded
        .and_then(|_| finished)
        .and_then(|()| if index == 0 { Err("No frames were decoded for the GIF.".to_string()) } else { Ok(()) });
    if let Err(error) = outcome {
        let _ = std::fs::remove_file(destination);
        return Err(failed(error));
    }
    Ok(())
}
