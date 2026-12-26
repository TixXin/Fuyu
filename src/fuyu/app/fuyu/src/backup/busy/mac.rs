use std::sync::mpsc::Receiver;

use objc2_core_foundation::{
    CFDictionary, CFRetained, CFString, CFUserNotification, kCFUserNotificationAlertHeaderKey,
    kCFUserNotificationNoDefaultButtonFlag, kCFUserNotificationPlainAlertLevel,
};

const GONE_AFTER_SECONDS: f64 = 120.0;

fn card(said: &str) -> Option<CFRetained<CFUserNotification>> {
    let header = unsafe { kCFUserNotificationAlertHeaderKey }?;
    let words = CFDictionary::<CFString, CFString>::from_slices(&[header], &[&CFString::from_str(said)]);
    let flags = kCFUserNotificationPlainAlertLevel | kCFUserNotificationNoDefaultButtonFlag;
    let mut error = 0;
    let made = unsafe { CFUserNotification::new(None, GONE_AFTER_SECONDS, flags, &mut error, Some(words.as_opaque())) };
    if made.is_none() || error != 0 {
        log::warn!("it cannot be shown that a backup is being made: {error}");
    }
    made
}

pub fn show(said: &str, finished: &Receiver<()>) {
    let Some(card) = card(said) else { return };
    let _ = finished.recv();
    let status = card.cancel();
    if status != 0 {
        log::warn!("the backup card may stay for a while: {status}");
    }
}

#[cfg(test)]
mod tests {
    use std::{sync::mpsc, time::Duration};

    use super::*;

    #[test]
    #[ignore = "shows a card on screen for three seconds"]
    fn the_card_is_there_while_the_work_goes_on() {
        let (done, finished) = mpsc::channel();
        let work = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(3));
            drop(done);
        });
        show("浮屿正在备份数据，马上就好", &finished);
        work.join().unwrap();
    }
}
