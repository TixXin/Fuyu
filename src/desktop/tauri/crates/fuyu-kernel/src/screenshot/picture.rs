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

pub fn thumbnail(picture: &Picture) -> Option<String> {
    use base64::Engine;
    const BOX: (u32, u32) = (192, 108);
    let row = (picture.width as usize).checked_mul(4).filter(|&bytes| bytes > 0)?;
    let expected = row.checked_mul(picture.height as usize)?;
    if picture.height == 0 || picture.rgba.len() < expected {
        return None;
    }
    let scale = (f64::from(BOX.0) / f64::from(picture.width)).min(f64::from(BOX.1) / f64::from(picture.height)).min(1.0);
    let size = (((f64::from(picture.width) * scale).round() as u32).max(1), ((f64::from(picture.height) * scale).round() as u32).max(1));
    let small = image::RgbaImage::from_fn(size.0, size.1, |x, y| {
        let sx = ((f64::from(x) + 0.5) / scale).min(f64::from(picture.width - 1)) as usize;
        let sy = ((f64::from(y) + 0.5) / scale).min(f64::from(picture.height - 1)) as usize;
        let at = sy * row + sx * 4;
        image::Rgba([picture.rgba[at], picture.rgba[at + 1], picture.rgba[at + 2], picture.rgba[at + 3]])
    });
    let png = encode_png(&Picture { width: size.0, height: size.1, rgba: small.into_raw() }).ok()?;
    Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)))
}

