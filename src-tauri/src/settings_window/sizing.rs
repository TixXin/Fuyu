use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SettingsLayout {
    #[default]
    Island,
    Classic,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Size {
    pub width: f64,
    pub height: f64,
}

pub(super) const SCREEN_MARGIN: f64 = 48.0;

pub(super) const ISLAND_WANTED: Size = Size {
    width: 1255.0,
    height: 1193.0,
};

pub(super) const CLASSIC_WANTED: Size = Size {
    width: 1080.0,
    height: 860.0,
};

pub(super) fn wanted_for(layout: SettingsLayout) -> Size {
    match layout {
        SettingsLayout::Island => ISLAND_WANTED,
        SettingsLayout::Classic => CLASSIC_WANTED,
    }
}

pub(super) fn fit(wanted: Size, min: Size, screen: Size) -> Size {
    let axis =
        |wanted: f64, min: f64, usable: f64| wanted.min(usable - SCREEN_MARGIN * 2.0).max(min);
    Size {
        width: axis(wanted.width, min.width, screen.width),
        height: axis(wanted.height, min.height, screen.height),
    }
}

#[cfg(test)]
mod tests {
    use super::{fit, wanted_for, SettingsLayout, Size, CLASSIC_WANTED, ISLAND_WANTED};

    const MIN: Size = Size {
        width: 580.0,
        height: 420.0,
    };

    fn size(width: f64, height: f64) -> Size {
        Size { width, height }
    }

    #[test]
    fn picks_distinct_default_sizes_for_island_and_classic_layouts() {
        assert_eq!(wanted_for(SettingsLayout::Island), size(1255.0, 1193.0));
        assert_eq!(wanted_for(SettingsLayout::Classic), size(1080.0, 860.0));
    }

    #[test]
    fn keeps_the_configured_size_on_a_large_screen() {
        assert_eq!(fit(ISLAND_WANTED, MIN, size(3840.0, 2112.0)), ISLAND_WANTED);
        assert_eq!(fit(CLASSIC_WANTED, MIN, size(1920.0, 1032.0)), CLASSIC_WANTED);
    }

    #[test]
    fn shortens_on_a_scaled_laptop_screen() {
        assert_eq!(fit(ISLAND_WANTED, MIN, size(1536.0, 824.0)), size(1255.0, 728.0));
        assert_eq!(fit(CLASSIC_WANTED, MIN, size(1536.0, 824.0)), size(1080.0, 728.0));
    }

    #[test]
    fn shrinks_to_a_small_screen() {
        assert_eq!(fit(ISLAND_WANTED, MIN, size(853.0, 680.0)), size(757.0, 584.0));
    }

    #[test]
    fn never_goes_below_the_minimum_size() {
        assert_eq!(fit(ISLAND_WANTED, MIN, size(600.0, 400.0)), MIN);
    }
}
