use fuyu_system_sound::audio::Volume;

pub fn percent(level: f32) -> u32 {
    (level.clamp(0.0, 1.0) * 100.0).round() as u32
}

pub fn should_unmute(before: Option<Volume>, level: f32, from: Option<f32>) -> bool {
    let Some(before) = before else {
        return false;
    };
    let target = percent(level);
    let start = percent(from.filter(|from| from.is_finite()).unwrap_or(before.level));
    before.muted && (target > start || target == 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn muted(level: f32) -> Option<Volume> {
        Some(Volume {
            level,
            muted: true,
            unavailable: false,
        })
    }

    #[test]
    fn turning_the_volume_up_unmutes_only_when_it_was_muted() {
        assert!(should_unmute(muted(0.4), 0.5, None));
        assert!(!should_unmute(muted(0.4), 0.3, None), "turned down");
        assert!(!should_unmute(muted(0.4), 0.4, None), "set to what it was");
        assert!(!should_unmute(muted(0.4), 0.0, None));
        assert!(
            should_unmute(muted(1.0), 1.0, None),
            "full while muted at full"
        );
        assert!(
            !should_unmute(None, 1.0, None),
            "the earlier state is unknown"
        );
        let open = Some(Volume {
            level: 0.4,
            muted: false,
            unavailable: false,
        });
        assert!(!should_unmute(open, 0.9, None));
    }

    #[test]
    fn a_drag_is_compared_with_where_it_began() {
        assert!(
            !should_unmute(muted(0.2), 0.3, Some(0.5)),
            "down and slightly back up"
        );
        assert!(should_unmute(muted(0.6), 0.7, Some(0.5)));
        assert!(should_unmute(muted(0.4), 0.5, Some(f32::NAN)));
    }
}
