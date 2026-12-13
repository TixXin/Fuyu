pub(crate) use fuyu_kernel::reminders::*;

#[cfg(test)]
pub(super) mod tests {
    use super::{Reminder, ReminderIcon};

    pub(crate) fn reminder(id: &str, source: &str) -> Reminder {
        Reminder {
            id: id.into(),
            source: source.into(),
            icon: ReminderIcon::Bell,
            title: id.to_uppercase(),
            detail: None,
            snoozable: true,
            completable: false,
            owner_snoozes: false,
        }
    }
}
