use super::pomodoro::PomodoroRound;
use crate::kernel::{
    reminders::{Reminder, ReminderIcon},
    Locale,
};

pub(super) const TIMER_SOURCE: &str = "@timer";
pub(super) const POMODORO_SOURCE: &str = "@pomodoro";
pub(super) const TIMER_PREFIX: &str = "timer:";

fn clock(ms: u64) -> String {
    let total = ms.div_ceil(1000);
    let (hours, minutes, seconds) = (total / 3600, total % 3600 / 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

fn island_shows_it(id: String, source: &str, title: String) -> Reminder {
    Reminder {
        id,
        source: source.into(),
        icon: ReminderIcon::Bell,
        title,
        detail: None,
        snoozable: false,
        completable: false,
        owner_snoozes: false,
    }
}

pub(super) fn time_up(id: &str, duration_ms: u64, locale: Locale) -> Reminder {
    let length = clock(duration_ms);
    let title = match locale {
        Locale::Chinese => format!("{length} 的计时到了"),
        Locale::English => format!("Your {length} timer is up"),
    };
    Reminder { snoozable: true, owner_snoozes: true, ..island_shows_it(format!("{TIMER_PREFIX}{id}"), TIMER_SOURCE, title) }
}

pub(super) fn pomodoro_done(round: &PomodoroRound, locale: Locale) -> Reminder {
    let minutes = round.minutes;
    let title = match locale {
        Locale::Chinese => format!("番茄钟结束，专注了 {minutes} 分钟"),
        Locale::English => format!("Pomodoro done, {minutes} min focused"),
    };
    island_shows_it(format!("pomodoro:{}", round.ends_at), POMODORO_SOURCE, title)
}

#[cfg(test)]
mod tests {
    use super::{clock, time_up};
    use crate::kernel::Locale;

    #[test]
    fn lengths_read_like_the_island_writes_them() {
        assert_eq!([clock(90_000), clock(500), clock(3_661_000)], ["01:30", "00:01", "1:01:01"]);
        let reminder = time_up("t1", 300_000, Locale::Chinese);
        assert_eq!((reminder.id.as_str(), reminder.title.as_str()), ("timer:t1", "05:00 的计时到了"));
        assert!(reminder.drawn_by_island() && reminder.snoozable && reminder.owner_snoozes);
    }
}
