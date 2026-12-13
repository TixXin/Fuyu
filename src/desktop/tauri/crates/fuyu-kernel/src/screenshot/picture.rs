use image::{
    codecs::png::{CompressionType, FilterType, PngEncoder},
    ExtendedColorType, ImageEncoder,
};

pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub fn encode_png(picture: &Picture) -> Result<Vec<u8>, String> {
    let mut png = Vec::with_capacity(picture.rgba.len() / 4);
    PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Up)
        .write_image(&picture.rgba, picture.width, picture.height, ExtendedColorType::Rgba8)
        .map_err(|error| format!("Failed to encode the screenshot: {error}"))?;
    Ok(png)
}

pub fn dib(picture: &Picture) -> Vec<u8> {
    const HEADER: u32 = 40;
    let Some(row) = (picture.width as usize).checked_mul(4).filter(|&bytes| bytes > 0) else {
        return Vec::new();
    };
    let Some(expected) = row.checked_mul(picture.height as usize) else {
        return Vec::new();
    };
    if picture.height == 0 || picture.rgba.len() < expected {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(HEADER as usize + picture.rgba.len());
    for field in [HEADER, picture.width, picture.height] {
        out.extend_from_slice(&field.to_le_bytes());
    }
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&(picture.rgba.len() as u32).to_le_bytes());
    out.extend_from_slice(&[0; 16]);
    for line in picture.rgba.chunks_exact(row).rev() {
        for &[red, green, blue, alpha] in line.as_chunks::<4>().0 {
            out.extend_from_slice(&[blue, green, red, alpha]);
        }
    }
    out
}


pub fn pixels_fit(len: usize, width: u32, height: u32) -> bool {
    width > 0 && height > 0 && (width as usize).checked_mul(height as usize).and_then(|pixels| pixels.checked_mul(4)) == Some(len)
}
