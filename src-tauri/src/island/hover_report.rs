#[derive(Debug, Default)]
pub(super) struct HoverReport {
    inside: bool,
    on_banner: bool,
}

impl HoverReport {
    pub(super) fn inside(&mut self, inside: bool, sliding: bool) -> Option<bool> {
        if sliding || inside == self.inside {
            return None;
        }
        self.inside = inside;
        Some(inside)
    }

    pub(super) fn on_banner(&mut self, on_banner: bool, sliding: bool) -> Option<bool> {
        if sliding || on_banner == self.on_banner {
            return None;
        }
        self.on_banner = on_banner;
        Some(on_banner)
    }

    pub(super) fn hidden(&mut self) -> (Option<bool>, Option<bool>) {
        (self.inside(false, false), self.on_banner(false, false))
    }
}

#[cfg(test)]
mod tests {
    use super::HoverReport;

    #[test]
    fn hover_changes_are_reported_once() {
        let mut report = HoverReport::default();
        assert_eq!(report.inside(false, false), None);
        assert_eq!(report.inside(true, false), Some(true));
        assert_eq!(report.inside(true, false), None);
        assert_eq!(report.on_banner(true, false), Some(true));
        assert_eq!(report.inside(false, false), Some(false));
    }

    #[test]
    fn a_sliding_window_keeps_the_last_hover_until_it_stops() {
        let mut report = HoverReport::default();
        assert_eq!(report.inside(true, false), Some(true));
        assert_eq!(report.inside(false, true), None);
        assert_eq!(report.on_banner(true, true), None);
        assert_eq!(report.inside(true, false), None);
        assert_eq!(report.inside(false, false), Some(false));
    }

    #[test]
    fn hiding_the_window_reports_leaving_once() {
        let mut report = HoverReport::default();
        report.inside(true, false);
        report.on_banner(true, false);
        assert_eq!(report.hidden(), (Some(false), Some(false)));
        assert_eq!(report.hidden(), (None, None));
        assert_eq!(report.inside(true, false), Some(true));
    }
}
