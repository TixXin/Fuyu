use super::{keychain, DataKey};

#[test]
fn keychain_test_store_saves_reads_and_deletes_data_key() {
    let key = DataKey::generate().expect("key");
    keychain::set_test_key_override(Some(None));
    assert_eq!(keychain::read_data_key().expect("read empty"), None);
    assert!(!keychain::has_data_key());

    keychain::save_data_key(&key).expect("save");
    assert_eq!(keychain::read_data_key().expect("read saved"), Some(key));
    assert!(keychain::has_data_key());

    keychain::delete_data_key().expect("delete");
    assert_eq!(keychain::read_data_key().expect("read deleted"), None);
    keychain::set_test_key_override(None);
}
