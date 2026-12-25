use devices::model::PeripheralKind;
use devices::model::hidpp::{
    BATTERY_LEVEL, BATTERY_STATUS, DEVICE_INFO, DEVICE_NAME, INFO_IDS, KnownDevice, LOGITECH_VENDOR_ID, LONG_LEN, LONG_REPORT, NAME_CHUNK,
    NAME_COUNT, NAME_TYPE, PARAMS_LEN, Params, RECEIVER_PRODUCTS, ROOT_FEATURE, ROOT_GET_FEATURE, Reply, SHORT_REPORT, SlotCache, UNIFIED_BATTERY,
    UNIFIED_STATUS, VENDOR_PAGE, ask_slot, battery_status, bluetooth_products, feature_id, is_receiver, kind_from_type, match_reply, name_chunk,
    request, unified_battery,
};

fn params(bytes: &[u8]) -> Params {
    let mut out = [0u8; PARAMS_LEN];
    out[..bytes.len()].copy_from_slice(bytes);
    out
}

fn reply_for(sent: &[u8; LONG_LEN], body: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; LONG_LEN];
    out[0] = LONG_REPORT;
    out[1] = sent[1];
    out[2] = sent[2];
    out[3] = sent[3];
    out[4..4 + body.len()].copy_from_slice(body);
    out
}

#[test]
fn identifies_all_eleven_receivers_and_frames_requests() {
    assert_eq!(RECEIVER_PRODUCTS.len(), 11);
    for &pid in RECEIVER_PRODUCTS {
        assert!(is_receiver(LOGITECH_VENDOR_ID, pid, VENDOR_PAGE, None));
    }
    assert!(is_receiver(LOGITECH_VENDOR_ID, 0x9999, VENDOR_PAGE, Some("Logi Bolt Receiver")));
    assert!(!is_receiver(0x1234, 0xC52B, VENDOR_PAGE, Some("Receiver")));
    assert!(!is_receiver(LOGITECH_VENDOR_ID, 0xC52B, 0x0001, None));

    let packet = request(2, ROOT_FEATURE, ROOT_GET_FEATURE, &feature_id(UNIFIED_BATTERY));
    assert_eq!(&packet[..6], &[0x11, 0x02, 0x00, 0x0B, 0x10, 0x04]);
    assert_eq!(request(1, 0x06, NAME_TYPE, &[])[3], 0x2B);
}

#[test]
fn matches_replies_and_parses_battery_and_bluetooth_ids() {
    let sent = request(1, 0x05, UNIFIED_STATUS, &[]);
    let ok = reply_for(&sent, &[87, 0x04]);
    assert_eq!(match_reply(&sent, &ok), Reply::Data(params(&[87, 0x04])));
    assert_eq!(match_reply(&sent, &[LONG_REPORT, 1, 5, 0x1A, 50, 0, 0]), Reply::Other);
    assert_eq!(match_reply(&sent, &[LONG_REPORT, 2, 5, 0x1B, 50, 0, 0]), Reply::Other);
    assert_eq!(match_reply(&sent, &[LONG_REPORT, 1, 0xFF, 5, 0x1B, 5, 0]), Reply::Error);
    assert_eq!(match_reply(&sent, &[SHORT_REPORT, 1, 0x8F, 5, 0x1B, 9, 0]), Reply::Error);

    assert_eq!(unified_battery(&params(&[73, 0x04])), Some(73));
    assert_eq!(unified_battery(&params(&[0, 0x08])), Some(100));
    assert_eq!(unified_battery(&params(&[0, 0x04])), Some(60));
    assert_eq!(unified_battery(&params(&[0, 0x02])), Some(20));
    assert_eq!(unified_battery(&params(&[0, 0x01])), Some(5));
    assert_eq!(unified_battery(&params(&[0, 0])), None);
    assert_eq!(battery_status(&params(&[45])), Some(45));
    assert_eq!(battery_status(&params(&[0])), None);

    let mut info = vec![3, 0x6D, 0x8E, 0xE4, 0xB0, 0, 0x07];
    info.extend([0xB0, 0x12, 0xB0, 0x23, 0x40, 0x82]);
    assert_eq!(bluetooth_products(&params(&info)), vec![0xB012, 0xB023]);

    assert_eq!(kind_from_type(0), Some(PeripheralKind::Keyboard));
    assert_eq!(kind_from_type(3), Some(PeripheralKind::Mouse));
    assert_eq!(kind_from_type(4), Some(PeripheralKind::Trackpad));
    assert_eq!(kind_from_type(6), None);
    assert_eq!(name_chunk(&params(b"MX Master 3S"), 40), b"MX Master 3S");
    assert_eq!(name_chunk(&params(b"MX Master 3S"), 2), b"MX");
}

#[test]
fn full_probe_and_read_conversation_works_for_unified_and_legacy_battery() {
    let mut responder = |sent: [u8; LONG_LEN]| -> Option<Vec<u8>> {
        let feature = sent[2];
        let function = sent[3] >> 4;
        if feature == ROOT_FEATURE && function == ROOT_GET_FEATURE {
            let asked = u16::from_be_bytes([sent[4], sent[5]]);
            let index = match asked {
                UNIFIED_BATTERY => 0x06,
                DEVICE_NAME => 0x04,
                DEVICE_INFO => 0x03,
                _ => 0,
            };
            return Some(reply_for(&sent, &[index]));
        }
        match (feature, function) {
            (0x04, NAME_TYPE) => Some(reply_for(&sent, &[3])),
            (0x04, NAME_COUNT) => Some(reply_for(&sent, &[12])),
            (0x04, NAME_CHUNK) if sent[4] == 0 => Some(reply_for(&sent, b"MX Master 3S")),
            (0x03, INFO_IDS) => Some(reply_for(&sent, &[3, 0, 0, 0, 0, 0, 0x06, 0xB0, 0x34])),
            (0x06, UNIFIED_STATUS) => Some(reply_for(&sent, &[82, 0x04])),
            _ => None,
        }
    };

    let (known, battery) = ask_slot(1, None, &mut responder).expect("probed");
    assert_eq!(known.name, "MX Master 3S");
    assert_eq!(known.kind, PeripheralKind::Mouse);
    assert_eq!(known.bluetooth, vec![0xB034]);
    assert_eq!(battery, 82);

    let mut legacy_responder = |sent: [u8; LONG_LEN]| -> Option<Vec<u8>> {
        let feature = sent[2];
        let function = sent[3] >> 4;
        if feature == ROOT_FEATURE && function == ROOT_GET_FEATURE {
            let asked = u16::from_be_bytes([sent[4], sent[5]]);
            let index = match asked {
                BATTERY_STATUS => 0x07,
                _ => 0,
            };
            return Some(reply_for(&sent, &[index]));
        }
        if feature == 0x07 && function == BATTERY_LEVEL {
            return Some(reply_for(&sent, &[55]));
        }
        None
    };
    let (legacy, level) = ask_slot(2, None, &mut legacy_responder).expect("legacy");
    assert_eq!(legacy.name, "Logitech");
    assert!(!legacy.unified);
    assert_eq!(level, 55);
}

#[test]
fn slot_cache_backs_off_retains_asleep_device_for_a_day_and_evicts_removed_receivers() {
    const MIN: u64 = 60_000;
    const HOUR: u64 = 3_600_000;

    let mouse = || KnownDevice {
        battery: 6,
        unified: true,
        name: "MX Master 3S".into(),
        kind: PeripheralKind::Mouse,
        bluetooth: vec![0xB034],
    };

    let mut cache = SlotCache::default();
    let first = cache.read_slot("rx", 1, HOUR, |known| Some((known.unwrap_or_else(mouse), 70))).unwrap();
    assert_eq!((first.battery, first.silent_for_secs), (70, None));

    let silent = cache.read_slot("rx", 1, HOUR + MIN, |_| None).unwrap();
    assert_eq!((silent.battery, silent.silent_for_secs), (70, Some(60)));

    let resting = cache.read_slot("rx", 1, HOUR + 2 * MIN, |_| panic!("asked too soon")).unwrap();
    assert_eq!((resting.battery, resting.silent_for_secs), (70, Some(120)));

    let woken = cache
        .read_slot("rx", 1, HOUR + 4 * MIN, |known| {
            assert!(known.is_none());
            Some((mouse(), 64))
        })
        .unwrap();
    assert_eq!((woken.battery, woken.silent_for_secs), (64, None));

    assert!(cache.read_slot("rx", 1, 26 * HOUR, |_| None).is_none());
    cache.read_slot("rx", 1, 27 * HOUR, |_| Some((mouse(), 50)));
    cache.retain_receivers(&[]);
    assert!(cache.read_slot("rx", 1, 27 * HOUR + MIN, |_| None).is_none());
}
