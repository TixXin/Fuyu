use objc2::rc::Retained;
use objc2_foundation::{NSData, NSDictionary, NSString, ns_string};
use objc2_user_notifications::{UNMutableNotificationContent, UNNotificationRequest};

use super::PreparedToast;

const KEY: &str = "fuyu.toast";
const INSTANCE_BYTES: usize = 16;
const STAMP_BYTES: usize = INSTANCE_BYTES + size_of::<u64>();

#[derive(Clone, Copy)]
pub(super) struct PressSource([u8; INSTANCE_BYTES]);

impl PressSource {
    pub(super) fn new() -> Self {
        let mut bytes = [0; INSTANCE_BYTES];
        unsafe { libc::arc4random_buf(bytes.as_mut_ptr().cast(), bytes.len()) };
        Self(bytes)
    }

    pub(super) fn request(&self, toast: &PreparedToast, content: &UNMutableNotificationContent) -> Retained<UNNotificationRequest> {
        let mut stamp = [0; STAMP_BYTES];
        stamp[..INSTANCE_BYTES].copy_from_slice(&self.0);
        stamp[INSTANCE_BYTES..].copy_from_slice(&toast.turn.to_be_bytes());
        let info = NSDictionary::<NSString, NSData>::from_retained_objects(&[ns_string!(KEY)], &[NSData::with_bytes(&stamp)]);
        unsafe { content.setUserInfo(info.cast_unchecked()) };
        UNNotificationRequest::requestWithIdentifier_content_trigger(&NSString::from_str(&toast.tag), content, None)
    }

    pub(super) fn turn(&self, request: &UNNotificationRequest) -> Option<u64> {
        let info = request.content().userInfo();
        let data = info.objectForKey(ns_string!(KEY))?.downcast::<NSData>().ok()?;
        if data.len() != STAMP_BYTES {
            return None;
        }
        let bytes = data.to_vec();
        let turn = u64::from_be_bytes(bytes.strip_prefix(&self.0)?.try_into().ok()?);
        (turn != 0).then_some(turn)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use objc2::DefinedClass;

    use super::super::{
        Answer, ToastDelegate, deliver, send_waiting,
        tests::{toast, waiting},
    };
    use super::*;

    #[test]
    fn an_old_request_cannot_borrow_the_first_turn_of_another_worker() {
        let (old, _) = waiting(&[]);
        let (current, _) = waiting(&[]);
        let first = PreparedToast { turn: 1, ..toast("fuyu-same") };
        let previous = old.presses.request(&first, &UNMutableNotificationContent::new());
        let request = current.presses.request(&first, &UNMutableNotificationContent::new());
        let delegate = ToastDelegate::new(&current);
        let presses = delegate.ivars().presses;
        assert_eq!(previous.identifier(), request.identifier());
        assert_eq!(old.presses.turn(&previous), Some(1));
        assert_eq!(presses.turn(&previous), None);
        assert_eq!(presses.turn(&request), Some(1));
        assert_eq!(request.content().userInfo().count(), 1);
    }

    #[test]
    fn missing_wrong_type_zero_and_wrong_length_are_not_presses() {
        let source = PressSource::new();
        let content = UNMutableNotificationContent::new();
        let request = || UNNotificationRequest::requestWithIdentifier_content_trigger(ns_string!("fuyu-same"), &content, None);
        assert_eq!(source.turn(&request()), None);
        let wrong = NSDictionary::from_slices(&[ns_string!(KEY)], &[ns_string!("1")]);
        unsafe { content.setUserInfo(wrong.cast_unchecked()) };
        assert_eq!(source.turn(&request()), None);
        let zero = PreparedToast { turn: 0, ..toast("fuyu-same") };
        assert_eq!(source.turn(&source.request(&zero, &content)), None);
        let mut bytes = source.0.to_vec();
        bytes.extend_from_slice(&1u64.to_be_bytes());
        bytes.push(1);
        for size in [STAMP_BYTES - 1, STAMP_BYTES + 1] {
            let info = NSDictionary::from_retained_objects(&[ns_string!(KEY)], &[NSData::with_bytes(&bytes[..size])]);
            unsafe { content.setUserInfo(info.cast_unchecked()) };
            assert_eq!(source.turn(&request()), None);
        }
    }

    #[test]
    fn the_permission_queue_stamps_each_request_with_the_turn_that_actually_went_out() {
        let (shared, told) = waiting(&[]);
        let delegate = ToastDelegate::new(&shared);
        let enqueue = |tag, turn| {
            let item = PreparedToast { turn, ..toast(tag) };
            let answer = deliver(&shared, item, || panic!("checked again"), || panic!("asked again"), |_| panic!("sent early"));
            assert_eq!(answer, Answer::Waiting);
        };
        enqueue("fuyu-rust", 1);
        enqueue("fuyu-node", 2);
        enqueue("fuyu-rust", 3);
        enqueue("fuyu-node", 4);
        let sent = RefCell::new(Vec::new());
        let send = |item: &PreparedToast| {
            if item.turn == 3 {
                enqueue("fuyu-rust", 5);
            }
            sent.borrow_mut().push(shared.presses.request(item, &UNMutableNotificationContent::new()));
            Answer::Waiting
        };
        send_waiting(&shared, send, |tag| panic!("{tag} was taken back"));
        let requests = sent.into_inner();
        assert_eq!(requests.len(), 3);
        for (request, (tag, turn)) in requests.iter().zip([("fuyu-rust", 3), ("fuyu-node", 4), ("fuyu-rust", 5)]) {
            assert_eq!(request.identifier().to_string(), tag);
            assert_eq!(delegate.ivars().presses.turn(request), Some(turn));
        }
        assert!(told.try_iter().next().is_none());
    }
}
