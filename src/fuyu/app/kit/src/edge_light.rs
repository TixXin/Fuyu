use gpui::{Hsla, IntoElement, Styled, div, linear_color_stop, linear_gradient, px};

pub const TALL: f32 = 14.0;
pub const LASTS_MS: f64 = 1_600.0;
const RISES: f32 = 0.2;
const FADES: f32 = 0.55;
const STEADY: f32 = 0.6;

pub fn glow(share: f32, still: bool) -> f32 {
    if still {
        return if (0.0..1.0).contains(&share) { STEADY } else { 0.0 };
    }
    if share < RISES {
        (share / RISES).max(0.0)
    } else if share < FADES {
        1.0
    } else {
        ((1.0 - share) / (1.0 - FADES)).clamp(0.0, 1.0)
    }
}

pub fn strip(color: Hsla) -> impl IntoElement + Styled {
    let (lit, gone) = (linear_color_stop(color, 0.0), linear_color_stop(color.opacity(0.0), 1.0));
    div().w_full().h(px(TALL)).bg(linear_gradient(180.0, lit, gone))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_comes_up_once_and_is_gone_at_the_end() {
        assert_eq!((glow(0.0, false), glow(0.3, false), glow(1.0, false)), (0.0, 1.0, 0.0));
        assert_eq!((glow(0.0, true), glow(0.9, true), glow(1.0, true)), (STEADY, STEADY, 0.0));
    }
}
