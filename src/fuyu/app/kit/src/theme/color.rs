use gpui::{Hsla, Rgba, rgb};

pub fn hex(color: u32) -> Hsla {
    rgb(color & 0xff_ffff).into()
}

pub fn over(top: Hsla, under: Hsla) -> Hsla {
    let (top, under) = (Rgba::from(top), Rgba::from(under));
    let mix = |top_part: f32, under_part: f32| top_part * top.a + under_part * (1.0 - top.a);
    Hsla::from(Rgba { r: mix(top.r, under.r), g: mix(top.g, under.g), b: mix(top.b, under.b), a: 1.0 })
}

fn luminance(color: Hsla) -> f32 {
    let color = Rgba::from(color);
    let linear = |part: f32| if part <= 0.040_45 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) };
    0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
}

pub fn contrast(front: Hsla, back: Hsla) -> f32 {
    let (front, back) = (luminance(over(front, back)), luminance(back));
    (front.max(back) + 0.05) / (front.min(back) + 0.05)
}

pub fn best_on(back: Hsla) -> Hsla {
    let (white, black) = (gpui::white(), gpui::black());
    if contrast(white, back) >= contrast(black, back) { white } else { black }
}

pub fn legible(color: Hsla, back: Hsla, wanted: f32) -> Hsla {
    if contrast(color, back) >= wanted {
        return color;
    }
    let lighter = luminance(back) < 0.18;
    let moved = |share: f32| {
        let target = if lighter { 1.0 } else { 0.0 };
        Hsla { l: color.l + (target - color.l) * share, a: 1.0, ..color }
    };
    (1..=50).map(|step| moved(step as f32 / 50.0)).find(|made| contrast(*made, back) >= wanted).unwrap_or_else(|| moved(1.0))
}
